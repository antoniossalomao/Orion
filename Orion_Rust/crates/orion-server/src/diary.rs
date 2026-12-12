//! Diário de sessão no vault (F06.07): depois de cada resposta, a conversa vira (ou atualiza) uma note
//! em `03 Recursos/Orion/Memória/`. Opt-in (ORION_VAULT_DIARIO), determinístico (não passa pelo modelo),
//! sem commit nem push. REGRAS.md: você é o administrador; o Orion nunca sobrescreve o que você editou.

use orion_store::Store;
use orion_vault::{ConversationNote, VaultManager};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_TURN_CHARS: usize = 4_000;
const MAX_TOTAL_CHARS: usize = 200_000;
/// Valor guardado no lugar do hash quando a note foi editada por você: o diário para de atualizá-la.
const CONFLICT: &str = "conflito";

fn key(sid: &str) -> String {
    format!("vault_diario:{sid}")
}

/// A3: caminho da nota desta conversa no vault, depois que ela foi gravada de fato.
fn note_path_key(sid: &str) -> String {
    format!("vault_diario_arquivo:{sid}")
}

/// Caminho (relativo ao vault) da nota já gravada para a conversa, se houver. O app usa isso para dizer
/// "Salvo no vault" só quando a nota existe.
pub fn note_path(memory: &Store, sid: &str) -> Option<String> {
    memory.meta_get(&note_path_key(sid)).filter(|p| !p.is_empty())
}

fn one_line(t: &str, max: usize) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(max).collect()
}

/// Imagem gerada citada na resposta: `![alt](/imagens/img-….png)` (nome criado pelo código).
static IMAGEM: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"!\[([^\]\n]*)\]\(/imagens/(img-\d{9,12}-[0-9a-f]{8}\.(?:png|jpg|webp))\)").unwrap());

/// Pasta do vault que recebe as imagens geradas citadas nas notas.
const PASTA_IMAGENS: [&str; 4] = ["03 Recursos", "Orion", "Memória", "Imagens"];

/// F06.17: a imagem gerada citada na conversa é copiada para o vault,
/// para a nota não ficar com link quebrado fora do Orion. O link fica relativo à nota
/// (`Imagens/<nome>`), que o Obsidian abre, e não wikilink: a validação só aceita wikilink para nota.
/// Nunca sobrescreve um arquivo do vault;
/// imagem que já não existe no Orion fica com o link original.
fn levar_imagens(vault: &Path, imagens: &Path, texto: &str) -> String {
    if !texto.contains("](/imagens/") {
        return texto.to_string();
    }
    IMAGEM
        .replace_all(texto, |c: &regex::Captures| {
            let nome = &c[2];
            match copiar_imagem(vault, imagens, nome) {
                Ok(true) => format!("![{}](Imagens/{nome})", &c[1]),
                Ok(false) => c[0].to_string(),
                Err(e) => {
                    tracing::warn!("imagem {nome} não foi para o vault: {e}");
                    c[0].to_string()
                }
            }
        })
        .into_owned()
}

fn copiar_imagem(vault: &Path, imagens: &Path, nome: &str) -> std::io::Result<bool> {
    let raiz = vault.canonicalize()?;
    let pasta = PASTA_IMAGENS.iter().fold(raiz.clone(), |p, d| p.join(d));
    // já copiada antes: vale mesmo que o Orion tenha apagado a original (limite de 200 imagens)
    if std::fs::symlink_metadata(pasta.join(nome)).is_ok_and(|m| m.is_file()) && pasta.canonicalize().is_ok_and(|p| p.starts_with(&raiz)) {
        return Ok(true);
    }
    let origem = imagens.join(nome);
    if !origem.is_file() {
        return Ok(false);
    }
    std::fs::create_dir_all(&pasta)?;
    // a pasta não pode apontar para fora do vault (symlink)
    if !pasta.canonicalize()?.starts_with(&raiz) {
        return Err(std::io::Error::other("pasta de imagens fora do vault"));
    }
    let destino = pasta.join(nome);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&destino) {
        Ok(mut f) => {
            let r = std::io::copy(&mut std::fs::File::open(&origem)?, &mut f);
            if let Err(e) = r {
                drop(f);
                let _ = std::fs::remove_file(&destino);
                return Err(e);
            }
            Ok(true)
        }
        // mesmo nome (gerado pelo código, com carimbo e sorteio): já foi copiada antes
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(true),
        Err(e) => Err(e),
    }
}

/// Monta a note a partir do que está no banco. `None` se ainda não há conversa para registrar.
fn build(memory: &Arc<Store>, vault: &Path, imagens: &Path, sid: &str) -> anyhow::Result<Option<ConversationNote>> {
    let Some(session) = memory.get_session(sid)? else { return Ok(None) };
    let turns: Vec<_> = memory
        .history(sid, 1000, 0)?
        .into_iter()
        .filter(|m| (m.role == "user" || m.role == "assistant") && !m.text.starts_with("[CONTEXTO EXTERNO"))
        .collect();
    let Some(first) = turns.iter().find(|m| m.role == "user") else { return Ok(None) };
    let started = chrono::DateTime::from_timestamp(session.created_at as i64, 0).unwrap_or_else(chrono::Utc::now).with_timezone(&chrono::Local);

    let mut dialogue = String::new();
    for m in &turns {
        let who = if m.role == "user" { "Antônio" } else { "Orion" };
        let text: String = m.text.trim().chars().take(MAX_TURN_CHARS).collect();
        let text = if m.role == "assistant" { levar_imagens(vault, imagens, &text) } else { text };
        let block = format!("**{who}:**\n\n{text}\n\n");
        if dialogue.len() + block.len() > MAX_TOTAL_CHARS {
            dialogue.push_str("> Conversa truncada neste diário; o registro completo fica no Orion.\n");
            break;
        }
        dialogue.push_str(&block);
    }

    let real_title = session.title.as_deref().map(|t| one_line(t, 100)).filter(|t| !t.is_empty()).unwrap_or_else(|| one_line(&first.text, 60));
    // O nome do arquivo sai da data e do título, então o título da nota é fixo e leva o começo do id da
    // sessão: renomear a conversa não cria outro arquivo, e duas conversas do mesmo dia não disputam um só.
    // O título editável vai no texto da nota.
    let title = format!("Conversa {}", sid.chars().take(8).collect::<String>());
    if !real_title.is_empty() {
        dialogue.insert_str(0, &format!("**Título da conversa:** {real_title}\n\n"));
    }
    let mut summary = one_line(&first.text, 200);
    // F06.11: o resumo do modelo local (feito quando a conversa pára) entra na nota; conversa privada nunca tem
    if memory.counter_get(&format!("privado:{sid}")) == 0 {
        if let Some(texto) = memory.meta_get(&format!("resumo_final:{sid}")).and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok()).and_then(|v| v["texto"].as_str().map(str::to_owned)).filter(|t| !t.trim().is_empty()) {
            let primeira = texto.lines().next().unwrap_or("").trim_start_matches("- ");
            if !primeira.is_empty() {
                summary = one_line(primeira, 200);
            }
            let citacao: String = texto.lines().map(|l| format!("> {l}\n")).collect();
            dialogue.insert_str(0, &format!("> [!note] Resumo gerado pelo modelo local (pode ter erro; o registro completo é o diálogo abaixo)\n{citacao}\n"));
        }
    }

    // A note precisa de um Projeto existente no vault; sem ele, cai no project Orion.
    let exists = |nome: &str| vault.join("01 Projetos").join(nome).join(format!("{nome}.md")).is_file();
    let project = session
        .project_id
        .as_deref()
        .and_then(|id| orion_core::projects::Projects::new(memory.clone()).get(id).ok())
        .and_then(|p| p["name"].as_str().map(str::to_owned))
        .filter(|n| exists(n))
        .unwrap_or_else(|| "Orion".into());

    Ok(Some(ConversationNote {
        date_str: started.format("%Y-%m-%d").to_string(),
        time_str: started.format("%H:%M").to_string(),
        project_name: project,
        title,
        summary: if summary.is_empty() { "Conversa do Orion".into() } else { summary },
        tags: vec!["orion".into(), "diario".into(), "conversa".into()],
        dialogue_markdown: dialogue,
        decisions: vec![],
    }))
}

fn save(memory: &Arc<Store>, vault: &Path, imagens: &Path, sid: &str) -> anyhow::Result<()> {
    let previous = memory.meta_get(&key(sid));
    if previous.as_deref() == Some(CONFLICT) {
        return Ok(());
    }
    let Some(note) = build(memory, vault, imagens, sid)? else { return Ok(()) };
    let mgr = VaultManager::new(Some(vault.to_path_buf()))?.without_git();
    let result = mgr.save_diary(&note, previous.as_deref())?;
    if result.conflict.is_some() {
        tracing::warn!("diário do vault: a note foi editada; versão nova ficou como proposta de conflito e o diário desta conversa parou");
        memory.meta_set(&key(sid), Some(CONFLICT))?;
    } else {
        memory.meta_set(&key(sid), Some(&result.content_sha256))?;
        memory.meta_set(&note_path_key(sid), Some(&result.file_path))?;
        if !result.unchanged {
            record_change(&mgr, sid, &result.file_path);
        }
    }
    Ok(())
}

/// F06.11: refaz a nota da conversa depois que o resumo final ficou pronto. Mesmas proteções do diário
/// (sem sobrescrever o que você editou, sem commit); só roda se o diário está ligado.
pub fn atualizar(memory: &Arc<Store>, vault: &Path, imagens: &Path, sid: &str) -> anyhow::Result<()> {
    save(memory, vault, imagens, sid)
}

/// F06.18: `/nota` grava (ou atualiza) agora a nota desta conversa, por comando seu, mesmo com o
/// diário automático desligado. Mesmas proteções do diário: sem sobrescrever o que você editou.
/// Devolve o caminho da nota, ou `None` se ainda não há conversa para registrar.
pub fn save_now(memory: &Arc<Store>, vault: &Path, imagens: &Path, sid: &str) -> anyhow::Result<Option<String>> {
    anyhow::ensure!(memory.meta_get(&key(sid)).as_deref() != Some(CONFLICT), "a nota desta conversa foi editada no vault; resolva o conflito antes de gravar de novo");
    let Some(note) = build(memory, vault, imagens, sid)? else { return Ok(None) };
    let previous = memory.meta_get(&key(sid));
    let mgr = VaultManager::new(Some(vault.to_path_buf()))?.without_git();
    let result = mgr.save_diary(&note, previous.as_deref())?;
    if result.conflict.is_some() {
        memory.meta_set(&key(sid), Some(CONFLICT))?;
        anyhow::bail!("a nota foi editada no vault; a versão nova ficou como proposta de conflito");
    }
    memory.meta_set(&key(sid), Some(&result.content_sha256))?;
    memory.meta_set(&note_path_key(sid), Some(&result.file_path))?;
    if !result.unchanged {
        record_change(&mgr, sid, &result.file_path);
    }
    Ok(Some(result.file_path))
}

/// Mudanças feitas pelo Orion nesta execução: (conversa, hora, caminho da nota). Vira o relatório ao fechar.
static CHANGES: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

/// F06.15: anota a mudança no relatório da sessão da conversa, em `03 Recursos/Relatórios de Mudanças`.
fn record_change(mgr: &VaultManager, sid: &str, path: &str) {
    let now = chrono::Local::now();
    let (date, time) = (now.format("%Y-%m-%d").to_string(), now.format("%H:%M").to_string());
    let short: String = sid.chars().filter(|c| c.is_alphanumeric()).take(8).collect();
    let name = format!("{date} - Orion - Mudanças {short}");
    let header = format!("---\ntype: relatorio\ndate: {date}\nhora: \"{time}\"\nagente: orion\nprojeto: \"[[Orion]]\"\ntags: [orion, relatorio, mudancas]\nresumo: Mudanças do Orion nesta conversa\n---\n\n# Mudanças do Orion — {date}\n\n");
    CHANGES.lock().push((sid.to_string(), time.clone(), path.to_string()));
    if let Err(e) = mgr.append_report(&name, &header, &format!("- {time} · `{path}`")) {
        tracing::warn!("relatório de mudanças do vault adiado: {e}");
    }
}

/// F06.15: ao fechar o Orion, grava o relatório da sessão (só se houve mudanças nesta execução).
pub fn session_report(vault: &Path) {
    let changes = std::mem::take(&mut *CHANGES.lock());
    if changes.is_empty() {
        return;
    }
    let now = chrono::Local::now();
    let (date, time) = (now.format("%Y-%m-%d").to_string(), now.format("%H:%M").to_string());
    let mut md = format!("---\ntype: relatorio\ndate: {date}\nhora: \"{time}\"\nagente: orion\nprojeto: \"[[Orion]]\"\ntags: [orion, relatorio, sessao]\nresumo: Sessão do Orion com {} nota(s) alterada(s)\n---\n\n# Sessão do Orion — {date} {time}\n\n## Notas alteradas\n", changes.len());
    for (sid, hour, path) in &changes {
        let short: String = sid.chars().filter(|c| c.is_alphanumeric()).take(8).collect();
        md.push_str(&format!("- {hour} · `{path}` (conversa {short})\n"));
    }
    match VaultManager::new(Some(vault.to_path_buf()))
        .and_then(|m| m.publish_report(&format!("{date} - Orion - Sessão {}", time.replace(':', "-")), &md))
    {
        Ok(path) => tracing::info!("relatório da sessão gravado em {path}"),
        Err(e) => tracing::warn!("relatório da sessão não gravado: {e}"),
    }
}

/// Gancho do agente: roda em segundo plano, uma conversa de cada vez; chamadas que chegam durante a
/// gravação são descartadas e a próxima resposta atualiza a note por inteiro.
pub fn hook(memory: Arc<Store>, vault: PathBuf, imagens: PathBuf, enabled: Arc<std::sync::atomic::AtomicBool>) -> Arc<dyn Fn(&str) + Send + Sync> {
    let running = Arc::new(Mutex::new(HashSet::<String>::new()));
    Arc::new(move |sid: &str| {
        if !enabled.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if !running.lock().insert(sid.to_string()) {
            return;
        }
        let (memory, vault, imagens, running, sid) = (memory.clone(), vault.clone(), imagens.clone(), running.clone(), sid.to_string());
        tokio::task::spawn_blocking(move || {
            // libera a conversa mesmo se `save` entrar em pânico; senão ela ficaria marcada para sempre
            struct Libera(Arc<Mutex<HashSet<String>>>, String);
            impl Drop for Libera {
                fn drop(&mut self) {
                    self.0.lock().remove(&self.1);
                }
            }
            let _libera = Libera(running, sid.clone());
            if let Err(e) = save(&memory, &vault, &imagens, &sid) {
                tracing::warn!("diário do vault adiado: {e}");
            }
        });
    })
}
