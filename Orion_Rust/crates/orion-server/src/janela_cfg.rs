//! Configurações da janela Dioxus que dependem do núcleo além do simples liga/desliga: interruptores que mexem
//! em mais de um recurso, listas lidas na hora (MCP, skills, voz, memória, atalhos, backup) e as ações com
//! texto ou escolha (chaves de API, servidor MCP, importar, baixar modelo, foto de perfil, exportar).
//!
//! Sem dado real a lista não vai na resposta e a tela diz que não há dados, em vez de inventar número.
use crate::janela::s;
use orion_client::net::Api;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Nomes no cofre das chaves que têm botão em Configurações › Modelos.
const CHAVES: &[(&str, &str, &str)] = &[("key.gemini", "ORION_KEY_GEMINI", "Gemini"), ("key.groq", "ORION_KEY_GROQ", "Groq"), ("key.cohere", "ORION_KEY_COHERE", "Cohere")];

/// Arquivos da foto de perfil, um por formato aceito; só um existe por vez.
const AVATARES: &[(&str, &str)] = &[("avatar.png", "image/png"), ("avatar.jpg", "image/jpeg"), ("avatar.webp", "image/webp")];
const AVATAR_MAX: usize = 10 * 1024 * 1024;

/// Opções de Configurações › Modelos › "Padrão para conversas novas", na ordem do seletor.
pub const MODELOS: usize = 4;

/// Opções de Configurações › Sistema › Maestro, na ordem do seletor (as mesmas de `/canvas-config`).
pub const MAESTROS: [&str; 3] = ["claude", "codex", "orion"];

/// Conversas criadas com Claude ou Codex como padrão: id da sessão → agente da assinatura.
const MODELOS_FILE: &str = "janela-modelos.json";
const MODELOS_MAX: usize = 500;

/// Agente da assinatura para o padrão escolhido. Auto e Orion seguem pelo agente do Orion (APIs gratuitas e
/// modelo local); Claude e Codex vão pela CLI oficial (`/chat` com `assinatura`).
pub fn agente_padrao(pick: u64) -> Option<&'static str> {
    match pick {
        1 => Some("claude"),
        2 => Some("codex"),
        _ => None,
    }
}

fn modelos_ler(dados: &Path) -> Vec<(String, String)> {
    std::fs::read(dados.join(MODELOS_FILE))
        .ok()
        .filter(|b| b.len() <= 256 * 1024)
        .and_then(|b| serde_json::from_slice::<Vec<(String, String)>>(&b).ok())
        .unwrap_or_default()
}

/// Guarda o agente da conversa nova; as mais antigas saem quando passa do limite.
pub fn modelo_guardar(dados: &Path, sessao: &str, agente: &str) {
    let mut lista = modelos_ler(dados);
    lista.retain(|(id, _)| id != sessao);
    lista.push((sessao.to_string(), agente.to_string()));
    let sobra = lista.len().saturating_sub(MODELOS_MAX);
    lista.drain(..sobra);
    if let Ok(corpo) = serde_json::to_string(&lista) {
        let _ = orion_client::uiprefs::write_atomic(&dados.join(MODELOS_FILE), &corpo);
    }
}

/// Agente da assinatura com que a conversa foi criada (nenhum: agente do Orion).
pub fn modelo_da_conversa(dados: &Path, sessao: &str) -> Option<String> {
    modelos_ler(dados).into_iter().find(|(id, _)| id == sessao).map(|(_, a)| a).filter(|a| a == "claude" || a == "codex")
}

/// Recusa de anexo ou imagem numa conversa que roda pela CLI da assinatura.
pub fn so_texto(agente: &str) -> String {
    let nome = if agente == "codex" { "Codex" } else { "Claude" };
    format!("Esta conversa usa o {nome} pela assinatura, que aceita só texto. Para anexos e imagens, mude o padrão em Configurações › Modelos para Auto ou Orion e comece uma conversa nova.")
}

/// Interruptores que viram uma mudança nas preferências de recursos (`/config/runtime`).
pub fn e_recurso(key: &str) -> bool {
    matches!(key, "auto.briefing" | "auto.weather" | "auto.briefing_audio" | "auto.research" | "auto.telegram" | "cam.presence" | "cam.objects" | "cam.desk" | "deps.auto" | "visao.offline")
}

/// Mudança nas preferências salvas para o interruptor `key`. A câmera só fica ligada enquanto algo a usa
/// (REGRAS.md: opt-in não liga sozinho; o clique é o pedido).
pub fn patch_recurso(key: &str, on: bool, saved: &Value) -> Option<Map<String, Value>> {
    let mut p = Map::new();
    let hora = |campo: &str, padrao: &str| if on { Some(s(saved, campo)).filter(|h| !h.is_empty()).unwrap_or(padrao).to_string() } else { String::new() };
    match key {
        "auto.briefing" => {
            // F12.07: briefing matinal às 7h, se você não escolheu outra hora
            p.insert("briefing_at".into(), json!(hora("briefing_at", "07:00")));
            if on {
                p.insert("jobs_enabled".into(), json!(true));
            }
        }
        "auto.weather" => {
            // F12.07: previsão do tempo no briefing (opt-in; sai o nome da cidade para o Open-Meteo)
            p.insert("briefing_weather".into(), json!(on));
        }
        "auto.briefing_audio" => {
            // F15.09: briefing em áudio depois do briefing (opt-in; voz do computador, sem rede). Ligar pede o
            // briefing junto: sem ele não há o que narrar
            p.insert("briefing_audio".into(), json!(on));
            if on {
                p.insert("briefing_at".into(), json!(hora("briefing_at", "07:00")));
                p.insert("jobs_enabled".into(), json!(true));
            }
        }
        "deps.auto" => {
            // F26.04: baixar a base RustSec de novo toda semana (opt-in; destino fixo)
            p.insert("deps_auto_update".into(), json!(on));
        }
        "auto.research" => {
            p.insert("research_at".into(), json!(hora("research_at", "03:00")));
            if on {
                p.insert("jobs_enabled".into(), json!(true));
            }
        }
        "auto.telegram" => {
            p.insert("telegram_enabled".into(), json!(on));
        }
        "visao.offline" => {
            // F03.27: imagens só neste computador (o modelo de visão local é o único)
            p.insert("vision_offline".into(), json!(on));
        }
        "cam.presence" | "cam.objects" | "cam.desk" => {
            // F18.05: presença na mesa liga junto a presença; desligar a presença desliga a da mesa
            let mesa = match key {
                "cam.desk" => on,
                "cam.presence" if !on => false,
                _ => saved["presence_camera"].as_bool().unwrap_or(false),
            };
            let presenca = match key {
                "cam.presence" => on,
                "cam.desk" if on => true,
                _ => saved["presence_enabled"].as_bool().unwrap_or(false),
            };
            let objetos = if key == "cam.objects" { on } else { saved["camera_watch"].as_bool().unwrap_or(false) };
            p.insert("presence_enabled".into(), json!(presenca));
            p.insert("presence_camera".into(), json!(mesa));
            p.insert("camera_watch".into(), json!(objetos));
            p.insert("camera".into(), json!(presenca || objetos));
        }
        _ => return None,
    }
    Some(p)
}

/// F03.14: opções de "Manter carregado" em Configurações › Modelos, em minutos (0 = descarrega ao responder).
const MANTER_MIN: [u32; 4] = [0, 5, 15, 30];

/// Minutos da opção escolhida em "Manter carregado".
pub fn minutos_manter(pick: usize) -> u32 {
    MANTER_MIN.get(pick).copied().unwrap_or(0)
}

/// Opção que mostra o valor salvo: a maior que não passa dele (um valor do `.env` fora da lista, como 10,
/// aparece como 5 min até você escolher outra).
fn indice_manter(minutos: u64) -> usize {
    MANTER_MIN.iter().rposition(|m| u64::from(*m) <= minutos).unwrap_or(0)
}

/// Valores dos interruptores de recurso a partir das preferências salvas.
pub fn valores_recurso(saved: &Value, v: &mut Map<String, Value>) {
    v.insert("local.keep".into(), json!(indice_manter(saved["local_model_keep_min"].as_u64().unwrap_or(0))));
    v.insert("auto.briefing".into(), json!(!s(saved, "briefing_at").is_empty()));
    v.insert("auto.weather".into(), json!(saved["briefing_weather"].as_bool().unwrap_or(false)));
    v.insert("auto.briefing_audio".into(), json!(saved["briefing_audio"].as_bool().unwrap_or(false)));
    v.insert("auto.research".into(), json!(!s(saved, "research_at").is_empty()));
    v.insert("deps.auto".into(), json!(saved["deps_auto_update"].as_bool().unwrap_or(false)));
    v.insert("auto.telegram".into(), json!(saved["telegram_enabled"].as_bool().unwrap_or(true)));
    v.insert("cam.presence".into(), json!(saved["presence_enabled"].as_bool().unwrap_or(false)));
    v.insert("cam.desk".into(), json!(saved["presence_enabled"].as_bool().unwrap_or(false) && saved["camera"].as_bool().unwrap_or(false) && saved["presence_camera"].as_bool().unwrap_or(false)));
    v.insert("cam.objects".into(), json!(saved["camera"].as_bool().unwrap_or(false) && saved["camera_watch"].as_bool().unwrap_or(false)));
    v.insert("visao.offline".into(), json!(saved["vision_offline"].as_bool().unwrap_or(false)));
}

/// Listas lidas do núcleo para as Configurações.
pub async fn valores(api: &Api, dados: &Path, saved: &Value, v: &mut Map<String, Value>) {
    if let Ok(c) = api.get("/mcp/connections").await {
        v.insert("mcp.lista".into(), linhas_mcp(&c));
    }
    if let Ok(c) = api.get("/mcp/catalogo").await {
        v.insert("cat.lista".into(), linhas_catalogo(&c));
    }
    if let Ok(p) = api.get("/plugins").await {
        v.insert("plug.lista".into(), crate::janela_plugins::rows(&p));
    }
    if let Ok(t) = api.get("/mcp-export/tools").await {
        v.insert("ctx.lista".into(), crate::context_tools::rows(&t));
    }
    if let Ok(sk) = api.get("/skills").await {
        v.insert("skills.lista".into(), lista_skills(&sk));
    }
    if let Ok(voz) = api.get("/voz/estado").await {
        v.insert("voz.estado".into(), linhas_voz(&voz));
    }
    if let Ok(a) = api.get("/aprendizado").await {
        valores_aprendizado(&a, v);
    }
    valores_saude(api, v).await;
    if cfg!(windows) {
        let ativos = crate::segundo_plano::ATALHOS_ATIVOS.load(std::sync::atomic::Ordering::Relaxed);
        let combos = orion_client::keys::GLOBAL.map(|a| orion_client::keys::effective(a.id));
        v.insert("sys.atalhos".into(), json!([linha_atalhos(ativos, &combos)]));
    }
    if let Ok(d) = api.get("/deps").await {
        valores_deps(&d, v);
    }
    let app = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let baixada = app.as_deref().and_then(orion_updater::staged_version);
    v.insert("sys.atualizacao".into(), json!([linha_atualizacao(env!("CARGO_PKG_VERSION"), baixada.as_deref())]));
    if saved.is_object() {
        v.insert("modelos.visao".into(), crate::janela_uso::linhas_visao(saved));
        v.insert("pastas.confiaveis".into(), linhas_confiaveis(saved));
        v.insert("pastas.bloqueadas".into(), linhas_bloqueadas(saved));
    }
    let perfil = orion_core::onboarding::Profile::load(dados).ok().flatten();
    let pasta = saved["backup_dir"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| perfil.as_ref().and_then(|p| p.backup.clone())).or_else(|| perfil.as_ref().filter(|p| p.drive_backup).map(|_| dados.join("backups")));
    let drive = perfil.as_ref().is_some_and(|p| p.drive_backup);
    v.insert("sys.backup".into(), match pasta {
        Some(p) => json!([linha_backup(&p, drive, ultimo_arquivo(&p))]),
        None => json!([]),
    });
}

/// F26.04: Configurações › Sistema › Dependências. Verificar não usa rede; "Atualizar" baixa a base.
async fn acao_deps(api: &Api, name: &str) -> Result<Value, String> {
    let (rota, estado) = if name == "deps.base" { ("/deps/base", true) } else { ("/deps/verificar", false) };
    let r = api.post_long(rota, json!({})).await?;
    let d = if estado { r["estado"].clone() } else { r.clone() };
    let mut v = Map::new();
    valores_deps(&d, &mut v);
    let toast = if estado {
        let base = &r["base"];
        let extra = s(&r, "aviso");
        let feito = format!("Base atualizada: {} avisos, o mais novo de {}.", milhar(base["advisories"].as_u64().unwrap_or(0)), data_br(s(base, "newest")));
        if extra.is_empty() { feito } else { format!("{feito} {extra}") }
    } else {
        s(&d, "resumo").to_string()
    };
    Ok(json!({"toast": toast, "values": v}))
}

fn milhar(n: u64) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// `2026-12-17` → `17/12/2026`; outro formato passa como veio.
fn data_br(iso: &str) -> String {
    match iso.get(..10).map(|d| d.split('-').collect::<Vec<_>>()) {
        Some(p) if p.len() == 3 => format!("{}/{}/{}", p[2], p[1], p[0]),
        _ => iso.to_string(),
    }
}

/// Listas `deps.resumo` (estado, base e o que ficou de fora) e `deps.achados` (o que pede ação) a partir de
/// `GET /deps`. Texto da base RustSec não entra: só nome do pacote, versão, id e o que o Orion escreveu.
pub fn valores_deps(d: &Value, v: &mut Map<String, Value>) {
    let mut resumo = vec![];
    let rel = &d["relatorio"];
    if rel.is_object() {
        let quando = chrono::DateTime::parse_from_rfc3339(s(rel, "generated_at")).map(|t| t.format("%d/%m, %H:%M").to_string()).unwrap_or_default();
        let grafo = if rel["precise"].as_bool() == Some(true) { "caminho real no Windows (cargo metadata)" } else { "só pelo Cargo.lock" };
        let abertos = d["achados"].as_array().map_or(0, Vec::len);
        let dentro = d["achados"].as_array().map_or(0, |a| a.iter().filter(|x| x["dentro"] == json!(true)).count());
        let (badge, tone) = match (abertos, dentro) {
            (0, _) => ("em dia".to_string(), "ok"),
            (_, 0) => (format!("{abertos} para revisar"), "plain"),
            (_, n) => (if n == 1 { "1 falha".to_string() } else { format!("{n} falhas") }, "warn"),
        };
        let pacotes = rel["packages"].as_u64().unwrap_or(0);
        resumo.push(json!({"title": s(d, "resumo"), "desc": format!("Verificado em {quando} · {} bibliotecas · {grafo}", milhar(pacotes)), "badge": badge, "tone": tone}));
    } else if d["rodando"] == json!(true) {
        resumo.push(json!({"title": "Verificando agora", "desc": "Lendo o Cargo.lock e a base local", "badge": "", "tone": "plain"}));
    } else {
        resumo.push(json!({"title": "Ainda não verificado", "desc": "A primeira verificação roda sozinha alguns minutos depois de abrir o Orion", "badge": "", "tone": "plain"}));
    }
    let base = &d["base"];
    if base.is_object() {
        let origem = if s(base, "origin") == "cargo-audit" { "cópia do cargo-audit neste computador".to_string() } else {
            match chrono::DateTime::parse_from_rfc3339(s(base, "fetched_at")) {
                Ok(t) => format!("baixada pelo Orion em {}", t.format("%d/%m/%Y")),
                Err(_) => "baixada pelo Orion".into(),
            }
        };
        resumo.push(json!({"title": "Base RustSec", "desc": format!("{} avisos, o mais novo de {} · {origem}", milhar(base["advisories"].as_u64().unwrap_or(0)), data_br(s(base, "newest"))), "badge": "local", "tone": "plain"}));
    } else {
        resumo.push(json!({"title": "Base RustSec", "desc": "Nenhuma base neste computador. Use Atualizar a base.", "badge": "sem base", "tone": "warn"}));
    }
    if rel.is_object() {
        let fora: Vec<String> = rel["not_applicable"].as_array().into_iter().flatten().map(|n| format!("{} {}", s(n, "package"), s(n, "version"))).fold(vec![], |mut acc, x| {
            if !acc.contains(&x) {
                acc.push(x);
            }
            acc
        });
        if !fora.is_empty() {
            let n = rel["not_applicable"].as_array().map_or(0, Vec::len);
            resumo.push(json!({"title": "Fora do Windows", "desc": format!("{n} avisos em bibliotecas que o Windows não compila: {}", fora.join(", ")), "badge": "não se aplica", "tone": "plain"}));
        }
        let aceitos: Vec<String> = rel["findings"].as_array().into_iter().flatten().filter(|f| f["accepted"].is_object()).map(|f| format!("{} {} ({})", s(f, "package"), s(f, "id"), s(&f["accepted"], "file"))).collect();
        if !aceitos.is_empty() {
            resumo.push(json!({"title": "Aceitos com motivo", "desc": aceitos.join(", "), "badge": aceitos.len().to_string(), "tone": "plain"}));
        }
        for n in rel["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            resumo.push(json!({"title": "Verificação menos precisa", "desc": n, "badge": "", "tone": "warn"}));
        }
    }
    v.insert("deps.resumo".into(), Value::Array(resumo));
    let achados: Vec<Value> = d["achados"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let badge = match f["gravidade"].as_str() {
                Some(g) => match f["nota"].as_f64() {
                    Some(n) => format!("{g} {n:.1}"),
                    None => g.to_string(),
                },
                None => s(f, "tipo").to_string(),
            };
            let tone = if f["dentro"] == json!(true) { "warn" } else { "plain" };
            json!({"title": format!("{} {} · {}", s(f, "pacote"), s(f, "versao"), s(f, "id")), "desc": format!("{} · {} {}", s(f, "tipo"), s(f, "onde"), s(f, "correcao")), "badge": badge, "tone": tone})
        })
        .collect();
    v.insert("deps.achados".into(), Value::Array(achados));
}

/// Foto de perfil guardada, como `data:` URL para a janela (ou vazio).
pub fn avatar(dados: &Path) -> String {
    for (nome, mime) in AVATARES {
        if let Ok(b) = std::fs::read(dados.join(nome)) {
            if !b.is_empty() && b.len() <= AVATAR_MAX && crate::janela_anexos::e_imagem(&b) {
                use base64::Engine;
                return format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b));
            }
        }
    }
    String::new()
}

/// Ações com texto ou escolha. `None`: a ação não é daqui.
pub async fn acao(api: &Api, dados: &Path, name: &str, arg: &Value) -> Option<Result<Value, String>> {
    if let Some((_, segredo, rotulo)) = CHAVES.iter().find(|c| c.0 == name) {
        return Some(guardar_chave(api, segredo, rotulo, s(arg, "value"), s(arg, "senha")).await.map_err(senha_errada));
    }
    if let Some(i) = name.strip_prefix("liberar.tools.").and_then(|i| i.parse::<usize>().ok()) {
        let senha = zeroize::Zeroizing::new(s(arg, "senha").to_string());
        return Some(match ferramentas(api, i, true, Some(senha.as_str())).await {
            Ok(()) => Ok(json!({"toast": "Liberado.", "values": {(format!("tools.{i}")): true}})),
            Err(e) => Err(senha_errada(e)),
        });
    }
    if name == "deps.verificar" || name == "deps.base" {
        return Some(acao_deps(api, name).await);
    }
    if name.starts_with("plug.") {
        return crate::janela_plugins::action(api, name, arg).await;
    }
    if name.starts_with("ctx.") {
        return crate::context_tools::action(api, name, arg).await;
    }
    if name.starts_with("ordem.") {
        return Some(acao_ordem(api, name, s(arg, "id")).await);
    }
    if name == "saude.descarregar" || name == "saude.atualizar" {
        return Some(acao_saude(api, name).await);
    }
    Some(match name {
        // F02.17: o modo autônomo liga pelas Configurações só com a senha confirmada no diálogo
        "liberar.auto" => {
            let senha = zeroize::Zeroizing::new(s(arg, "senha").to_string());
            match api.post("/modo/autonomo", json!({"ativo": true, "senha": senha.as_str()})).await {
                Ok(_) => Ok(json!({"toast": "Modo autônomo ligado.", "values": {"auto": true}})),
                Err(e) => Err(senha_errada(e)),
            }
        }
        "mcp.add" => adicionar_mcp(api, s(arg, "id"), s(arg, "target")).await,
        "cat.github" | "cat.linear" | "cat.postgres" => adicionar_do_catalogo(api, &name["cat.".len()..], arg).await,
        "cat.slack" | "cat.notion" => login_do_catalogo(api, &name["cat.".len()..], arg).await,
        "import.scan" => importar(api).await,
        "skill.set" => {
            let on = arg["on"].as_bool().unwrap_or(false);
            match api.post("/skills/ligar", json!({"id": s(arg, "id"), "ativo": on})).await {
                Ok(_) => Ok(json!(if on { "Skill ligada." } else { "Skill desligada." })),
                Err(e) => Err(e),
            }
        }
        "local.list" => modelos_para_baixar(api).await,
        "local.get" => baixar_modelo(api, s(arg, "id")).await,
        "local.cuda" => api.post("/modelos-locais/cuda/baixar", json!({})).await.map(|_| json!("Baixando o pacote CUDA. A próxima resposta do modelo local já usa ele.")),
        "export" => exportar(api, s(arg, "senha")).await.map_err(senha_errada),
        "avatar.pick" => trocar_avatar(dados).await,
        "voz.vad" => api.post("/modelos-locais/vad/baixar", json!({})).await.map(|_| json!("Baixando o detector de fala. Vale na próxima vez que o Orion abrir.")),
        "face.enroll" => api.post("/resources/face/enroll", json!({})).await.map(|r| json!(format!("Rosto cadastrado com {} fotos.", r["samples"].as_i64().unwrap_or(0)))),
        "face.delete" => api.post("/resources/face/delete", json!({})).await.map(|_| json!("Rosto apagado deste computador.")),
        "aprendizado.rodar" => rodar_aprendizado(api).await,
        "aprendizado.versoes" => api.get("/aprendizado").await.map(|a| json!({"pick": escolha_versoes(&a)})),
        "aprendizado.voltar" => voltar_aprendizado(api, s(arg, "id")).await,
        "visao.pasta" => escolher_visao(api).await,
        "visao.tirar" => tirar_visao(api).await,
        "pastas.confiar" => adicionar_pasta(api, dados, Lista::Confiaveis).await,
        "pastas.bloquear" => adicionar_pasta(api, dados, Lista::Bloqueadas).await,
        "pastas.desconfiar" => remover_pasta(api, Lista::Confiaveis, s(arg, "id")).await,
        "pastas.desbloquear" => remover_pasta(api, Lista::Bloqueadas, s(arg, "id")).await,
        _ => return None,
    })
}

// ── ordem por tipo de pedido (F03.04) ──────────────────────────────────

/// `ordem.<tipo>` abre a escolha do provedor; `ordem.frente.<tipo>` põe o escolhido na frente;
/// `ordem.geral` lista os tipos com ordem própria e `ordem.limpar` volta um deles à ordem geral.
async fn acao_ordem(api: &Api, name: &str, id: &str) -> Result<Value, String> {
    let ordem = api.get("/config/provedores/ordem").await?;
    if ordem["fixa"].as_bool().unwrap_or(false) {
        return Err("A ordem vem de ORION_PROVEDORES no .env e não muda por aqui.".into());
    }
    let rotulo = |t: &str| crate::janela_uso::TIPOS.iter().find(|(x, _)| *x == t).map(|(_, r)| *r);
    let salvar = |tipo: String, nova: Vec<String>| async move {
        let r = api.post("/config/provedores/ordem", json!({"tipo": tipo, "ordem": nova})).await?;
        Ok::<Value, String>(json!({"modelos.ordem.tipos": crate::janela_uso::linhas_ordem_tipos(&r)}))
    };
    if let Some(tipo) = name.strip_prefix("ordem.frente.") {
        let r = rotulo(tipo).ok_or("Tipo de pedido inválido.")?;
        let nova = crate::janela_uso::com_na_frente(&ordem, tipo, id).ok_or("Esse provedor não está mais na lista.")?;
        let values = salvar(tipo.to_string(), nova).await?;
        let nome = orion_ai::provedores::catalogado(id).map_or(id, |c| c.nome);
        return Ok(json!({"toast": format!("{nome} vem primeiro nos pedidos: {r}."), "values": values}));
    }
    if name == "ordem.limpar" {
        let r = rotulo(id).ok_or("Tipo de pedido inválido.")?;
        let values = salvar(id.to_string(), vec![]).await?;
        return Ok(json!({"toast": format!("Pedidos: {r} voltaram à ordem geral."), "values": values}));
    }
    if name == "ordem.geral" {
        let pick = crate::janela_uso::escolha_geral(&ordem);
        if pick["items"].as_array().is_none_or(Vec::is_empty) {
            return Ok(json!("Nenhum tipo de pedido tem ordem própria."));
        }
        return Ok(json!({"pick": pick}));
    }
    let tipo = name.strip_prefix("ordem.").unwrap_or("");
    let r = rotulo(tipo).ok_or("Ação desconhecida.")?;
    let pick = crate::janela_uso::escolha_frente(&ordem, tipo, r);
    if pick["items"].as_array().is_none_or(Vec::is_empty) {
        return Ok(json!("Só há um provedor com chave: não há o que reordenar."));
    }
    Ok(json!({"pick": pick}))
}

// ── visão sem internet (F03.27) ─────────────────────────────────────────

/// Na pasta escolhida, o projetor é o GGUF com `mmproj` no nome e o modelo é o maior dos outros.
pub fn arquivos_de_visao(pasta: &Path) -> Result<(PathBuf, PathBuf), String> {
    let ggufs: Vec<(PathBuf, u64)> = std::fs::read_dir(pasta)
        .map_err(|_| "Não consegui ler essa pasta.".to_string())?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            p.extension().is_some_and(|x| x.eq_ignore_ascii_case("gguf")).then_some((p, meta.len()))
        })
        .collect();
    let e_projetor = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("mmproj"));
    let projetores: Vec<&PathBuf> = ggufs.iter().map(|(p, _)| p).filter(|p| e_projetor(p)).collect();
    let projetor = match projetores.as_slice() {
        [p] => (*p).clone(),
        [] => return Err("Não achei o projetor de imagem (um .gguf com mmproj no nome) nessa pasta.".into()),
        _ => return Err("Há mais de um projetor de imagem nessa pasta; deixe só o do modelo.".into()),
    };
    let modelo = ggufs.iter().filter(|(p, _)| !e_projetor(p)).max_by_key(|(_, n)| *n).map(|(p, _)| p.clone()).ok_or("Não achei o modelo (.gguf) nessa pasta.")?;
    Ok((modelo, projetor))
}

async fn escolher_visao(api: &Api) -> Result<Value, String> {
    let escolhida = tokio::task::spawn_blocking(|| orion_client::onboarding::choose(orion_client::onboarding::Field::Vault)).await.map_err(|e| e.to_string())??;
    let Some(escolhida) = escolhida else { return Ok(Value::Null) };
    let (modelo, projetor) = arquivos_de_visao(Path::new(&escolhida))?;
    let r = api.put("/config/runtime", json!({"local_vision_model": modelo, "local_vision_mmproj": projetor})).await?;
    let nome = modelo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let toast = match api.reconfigure().await {
        Ok(_) => format!("Modelo de visão: {nome}. Imagens sem nuvem passam por ele."),
        Err(e) => format!("Modelo de visão: {nome}. Ainda não valeu: {e}"),
    };
    Ok(json!({"toast": toast, "values": {"modelos.visao": crate::janela_uso::linhas_visao(&r["saved"])}}))
}

async fn tirar_visao(api: &Api) -> Result<Value, String> {
    let r = api.put("/config/runtime", json!({"local_vision_model": null, "local_vision_mmproj": null, "vision_offline": false})).await?;
    let toast = match api.reconfigure().await {
        Ok(_) => "Modelo de visão tirado. Os arquivos continuam na pasta.".to_string(),
        Err(e) => format!("Modelo de visão tirado. Ainda não valeu: {e}"),
    };
    Ok(json!({"toast": toast, "values": {"modelos.visao": crate::janela_uso::linhas_visao(&r["saved"]), "visao.offline": false}}))
}

// ── automelhoria de inteligência (F26.05) ──────────────────────────────

fn data_curta(em: f64) -> String {
    chrono::DateTime::from_timestamp(em as i64, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

fn pontos(n: &Value) -> String {
    n["geral"].as_f64().map(|g| format!("{:.1}", g * 100.0).replace('.', ",")).unwrap_or_else(|| "?".into())
}

/// Interruptor, nota atual e as últimas rodadas e versões, mais novas primeiro.
pub fn valores_aprendizado(a: &Value, v: &mut Map<String, Value>) {
    v.insert("aprendizado.ligado".into(), json!(a["ligado"].as_bool().unwrap_or(true)));
    let rodadas = a["rodadas"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if let Some(ultima) = rodadas.last() {
        let nota = if ultima["aplicada"].is_null() { &ultima["antes"] } else { &ultima["candidato"] };
        v.insert("aprendizado.nota".into(), json!(pontos(nota)));
    }
    let ativa = a["ativa"].as_u64().unwrap_or(0);
    let mut linhas: Vec<Value> = vec![];
    for r in rodadas.iter().rev().take(5) {
        let (titulo, badge, tone) = match r["aplicada"].as_u64() {
            Some(n) => (format!("{}: ajuste aplicado, versão {n}", data_curta(r["em"].as_f64().unwrap_or(0.0))), format!("{} → {}", pontos(&r["antes"]), pontos(&r["candidato"])), "ok"),
            None => (format!("{}: nada mudou", data_curta(r["em"].as_f64().unwrap_or(0.0))), pontos(&r["antes"]), "plain"),
        };
        let desc = format!(
            "{} · {} casos aprendidos e {} fixos",
            s(r, "motivo"),
            r["casos_aprendidos"].as_u64().unwrap_or(0),
            r["casos_fixos"].as_u64().unwrap_or(0)
        );
        linhas.push(json!({"title": titulo, "desc": desc, "badge": badge, "tone": tone}));
    }
    if ativa > 0 {
        if let Some(ver) = a["versoes"].as_array().and_then(|l| l.iter().find(|x| x["numero"].as_u64() == Some(ativa))) {
            let mudancas: Vec<&str> = ver["mudancas"].as_array().map(|m| m.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            linhas.insert(0, json!({"title": format!("Em uso: versão {ativa}"), "desc": mudancas.join("; "), "badge": "ativa", "tone": "ok"}));
        }
    }
    v.insert("aprendizado.historico".into(), json!(linhas));
}

async fn rodar_aprendizado(api: &Api) -> Result<Value, String> {
    let r = api.post("/aprendizado/rodar", json!({})).await?;
    let toast = match r["aplicada"].as_u64() {
        Some(n) => format!("Ajuste aplicado (versão {n}): nota {} → {}.", pontos(&r["antes"]), pontos(&r["candidato"])),
        None => format!("Nada mudou: {}.", s(&r, "motivo")),
    };
    let mut values = Map::new();
    if let Ok(a) = api.get("/aprendizado").await {
        valores_aprendizado(&a, &mut values);
    }
    Ok(json!({"toast": toast, "values": values}))
}

/// Versões para escolher, mais novas primeiro, e o padrão no fim. A versão em uso não entra.
pub fn escolha_versoes(a: &Value) -> Value {
    let ativa = a["ativa"].as_u64().unwrap_or(0);
    let mut itens: Vec<Value> = a["versoes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .rev()
        .filter(|x| x["numero"].as_u64() != Some(ativa))
        .map(|x| {
            let mudancas: Vec<&str> = x["mudancas"].as_array().map(|m| m.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            json!({"id": x["numero"].to_string(), "title": format!("Versão {} ({})", x["numero"], data_curta(x["criada_em"].as_f64().unwrap_or(0.0))), "desc": mudancas.join("; ")})
        })
        .collect();
    if ativa != 0 {
        itens.push(json!({"id": "0", "title": "Padrão", "desc": "Os valores de fábrica do roteador e da busca"}));
    }
    json!({"title": "Voltar a uma versão", "then": "aprendizado.voltar", "items": itens})
}

async fn voltar_aprendizado(api: &Api, id: &str) -> Result<Value, String> {
    let versao: u32 = id.parse().map_err(|_| "Versão inválida.".to_string())?;
    let v = api.post("/aprendizado/voltar", json!({"versao": versao})).await?;
    let mut values = Map::new();
    if let Ok(a) = api.get("/aprendizado").await {
        valores_aprendizado(&a, &mut values);
    }
    let alvo = if versao == 0 { "o padrão".to_string() } else { format!("a versão {versao}") };
    Ok(json!({"toast": format!("Voltei para {alvo} (registrada como versão {}).", v["numero"]), "values": values}))
}

/// O cliente HTTP mostra 403 como "acesso negado"; aqui o 403 vem da senha confirmada no diálogo.
fn senha_errada(e: String) -> String {
    if e.starts_with("Acesso negado") {
        "Senha incorreta. Nada mudou.".into()
    } else {
        e
    }
}

/// Liga ou desliga uma das permissões de ferramenta (0 computador, 1 web, 2 sem confirmação). Ligar pede a
/// senha (F02.17); desligar vai sem ela.
pub async fn ferramentas(api: &Api, i: usize, on: bool, senha: Option<&str>) -> Result<(), String> {
    let mut t = api.get("/config/tools").await?;
    let k = ["desktop_tools", "web_tools", "without_confirmation"].get(i).ok_or("ferramenta desconhecida")?;
    t[k] = json!(on);
    let mut body = json!({"desktop_tools":t["desktop_tools"].as_bool().unwrap_or(false),"web_tools":t["web_tools"].as_bool().unwrap_or(false),
        "without_confirmation":t["without_confirmation"].as_bool().unwrap_or(false)});
    if let Some(senha) = senha {
        body["senha"] = json!(senha);
    }
    api.put("/config/tools", body).await.map(|_| ())
}

async fn guardar_chave(api: &Api, segredo: &str, rotulo: &str, valor: &str, senha: &str) -> Result<Value, String> {
    let valor = zeroize::Zeroizing::new(valor.trim().to_string());
    if valor.is_empty() {
        return Err("Cole a chave antes de guardar.".into());
    }
    let senha = zeroize::Zeroizing::new(senha.to_string());
    let r = api.post("/config/chave", json!({"nome": segredo, "valor": valor.as_str(), "senha": senha.as_str()})).await?;
    let mut toast = format!("Chave do {rotulo} guardada no cofre.");
    if r["reiniciar"].as_bool().unwrap_or(false) {
        toast.push_str(" Vale depois de reabrir o Orion.");
    }
    let mut out = json!({"toast": toast});
    if let Ok(o) = api.get("/config/provedores/ordem").await {
        let cota = api.get("/config/cota").await.unwrap_or(Value::Null);
        out["values"] = json!({"modelos.ordem": crate::janela_uso::linhas_ordem(&o, &cota), "modelos.ordem.tipos": crate::janela_uso::linhas_ordem_tipos(&o)});
    }
    Ok(out)
}

/// Comando com argumentos separados por espaço; aspas duplas juntam um trecho com espaço (caminhos do Windows).
pub fn dividir_comando(t: &str) -> Vec<String> {
    let (mut out, mut atual, mut aspas, mut tem) = (vec![], String::new(), false, false);
    for c in t.chars() {
        match c {
            '"' => {
                aspas = !aspas;
                tem = true;
            }
            c if c.is_whitespace() && !aspas => {
                if tem {
                    out.push(std::mem::take(&mut atual));
                    tem = false;
                }
            }
            c => {
                atual.push(c);
                tem = true;
            }
        }
    }
    if tem {
        out.push(atual);
    }
    out
}

/// Conexão MCP a partir do diálogo: endereço vira HTTP autorizado; comando vira stdio confiável. O envio do
/// diálogo, depois do aviso de que o comando roda neste computador, é a revisão e a confiança explícitas.
pub fn conexao_mcp(nome: &str, alvo: &str) -> Result<Value, String> {
    let id = crate::onboarding_imports::connection_id(nome.trim()).ok_or("Dê um nome com letras ou números.")?;
    let alvo = alvo.trim();
    if alvo.starts_with("https://") || alvo.starts_with("http://") {
        return Ok(json!({"id": id, "transport": "http", "url": alvo, "enabled": true, "authorized": true}));
    }
    let mut partes = dividir_comando(alvo).into_iter();
    let comando = partes.next().ok_or("Informe o comando ou o endereço.")?;
    if !Path::new(&comando).is_absolute() {
        return Err("Use o caminho completo do programa (ex.: C:\\Ferramentas\\servidor.exe).".into());
    }
    Ok(json!({"id": id, "transport": "stdio", "command": comando, "args": partes.collect::<Vec<_>>(), "enabled": true, "trusted": true}))
}

async fn adicionar_mcp(api: &Api, nome: &str, alvo: &str) -> Result<Value, String> {
    let c = conexao_mcp(nome, alvo)?;
    api.post("/mcp/connections", c.clone()).await.map_err(|e| match e.as_str() {
        x if x.contains("connection_id_conflict") => "Já existe um servidor com esse nome (ou o limite de 32 foi atingido).".to_string(),
        x if x.contains("connection_config_invalid") => "O comando ou o endereço não foi aceito. Endereço sem TLS só vale em localhost.".to_string(),
        _ => e,
    })?;
    let mut out = json!({"toast": format!("Servidor {} adicionado.", s(&c, "id"))});
    if let Ok(l) = api.get("/mcp/connections").await {
        out["values"] = json!({"mcp.lista": linhas_mcp(&l)});
    }
    Ok(out)
}

/// F19.05: adiciona um conector do catálogo. Os campos (com o segredo) vão direto ao núcleo, que grava o
/// segredo no cofre; a resposta e a tela nunca o trazem de volta.
async fn adicionar_do_catalogo(api: &Api, id: &str, arg: &Value) -> Result<Value, String> {
    let campos = json!({"token": s(arg, "token"), "programa": s(arg, "programa"), "endereco": s(arg, "endereco")});
    let r = api.post(&format!("/mcp/catalogo/{id}"), json!({"campos": campos})).await.map_err(|e| match e.as_str() {
        x if x.contains("connection_id_conflict") => "Esse conector já foi adicionado (ou o limite de 32 servidores foi atingido).".to_string(),
        x if x.contains("credential_store_unavailable") => "O cofre do sistema não respondeu; nada foi guardado.".to_string(),
        _ => e,
    })?;
    let nome = match id {
        "github" => "GitHub",
        "linear" => "Linear",
        "postgres" => "PostgreSQL",
        _ => id,
    };
    let n = r["ferramentas"].as_u64().unwrap_or(0);
    let toast = match s(&r, "state") {
        "connected" => format!("{nome} conectado: {n} ferramentas no chat."),
        "failed" => format!("{nome} foi adicionado, mas não conectou ({}). Confira a chave e teste de novo.", s(&r, "error")),
        _ => format!("{nome} adicionado."),
    };
    let mut values = Map::new();
    if let Ok(l) = api.get("/mcp/connections").await {
        values.insert("mcp.lista".into(), linhas_mcp(&l));
    }
    if let Ok(c) = api.get("/mcp/catalogo").await {
        values.insert("cat.lista".into(), linhas_catalogo(&c));
    }
    Ok(json!({"toast": toast, "values": values}))
}

/// F19.05: Slack e Notion. O núcleo abre o ouvinte do retorno em `127.0.0.1` e devolve a página de login, que só
/// abre no navegador do sistema se for `https` num domínio do próprio conector. A conexão entra sozinha quando o
/// login termina; a chave do app (Slack) vai ao cofre e não volta à tela.
async fn login_do_catalogo(api: &Api, id: &str, arg: &Value) -> Result<Value, String> {
    let c = orion_core::extensions::conectores::conector(id).filter(|c| c.oauth()).ok_or("Conector desconhecido.")?;
    let campos = json!({"client_id": s(arg, "client_id"), "client_secret": s(arg, "client_secret")});
    let r = api.post(&format!("/mcp/catalogo/{id}/oauth"), json!({"campos": campos})).await.map_err(|e| match e.as_str() {
        x if x.contains("connection_id_conflict") => "Esse conector já foi adicionado (ou o limite de 32 servidores foi atingido).".to_string(),
        x if x.contains("credential_store_unavailable") => "O cofre do sistema não respondeu; nada foi guardado.".to_string(),
        x if x.contains("oauth_discovery_failed") || x.contains("oauth_registration") => format!("O {} não aceitou o registro do Orion. Tente de novo em instantes.", c.nome),
        _ => e,
    })?;
    let url = s(&r, "authorization_url");
    if !c.login_permitido(url) {
        return Err("Endereço de login inesperado; nada foi aberto.".into());
    }
    crate::janela_extras::webbrowser_open(url).map_err(|_| "Não consegui abrir o navegador.".to_string())?;
    Ok(json!({"toast": format!("Conclua o login do {} no navegador em até 3 minutos. Ele aparece como conectado no catálogo quando terminar.", c.nome)}))
}

async fn importar(api: &Api) -> Result<Value, String> {
    let r = api.post("/importar/local", json!({})).await?;
    let (fontes, skills, servidores) = (r["fontes"].as_u64().unwrap_or(0), r["skills"].as_u64().unwrap_or(0), r["servidores"].as_u64().unwrap_or(0));
    let ignorados = r["ignorados"].as_array().map_or(0, Vec::len);
    let mut toast = if fontes == 0 {
        "Nada do Claude ou do Codex encontrado neste PC.".to_string()
    } else {
        format!("Importados {servidores} servidores MCP e {skills} skills, todos desligados.")
    };
    if ignorados > 0 {
        toast.push_str(&format!(" {ignorados} ficaram de fora (sem caminho completo ou inválidos)."));
    }
    let mut values = Map::new();
    if let Ok(l) = api.get("/mcp/connections").await {
        values.insert("mcp.lista".into(), linhas_mcp(&l));
    }
    if let Ok(sk) = api.get("/skills").await {
        values.insert("skills.lista".into(), lista_skills(&sk));
    }
    Ok(json!({"toast": toast, "values": values}))
}

async fn modelos_para_baixar(api: &Api) -> Result<Value, String> {
    let v = api.get("/modelos-locais").await?;
    Ok(json!({"pick": escolha_modelos(&v)}))
}

/// Modelos de conversa ainda não instalados, com o tamanho, para a escolha na tela. Os que cabem inteiros na
/// placa de vídeo vêm primeiro; os que não cabem aparecem depois, com o aviso de que parte roda na CPU.
pub fn escolha_modelos(v: &Value) -> Value {
    let mut itens: Vec<(bool, Value)> = v["modelos"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter(|m| s(m, "tipo") == "llm" && !m["instalado"].as_bool().unwrap_or(false))
        .map(|m| {
            let gb = m["bytes"].as_u64().unwrap_or(0) as f64 / 1e9;
            let estado = if m["baixando"].as_bool().unwrap_or(false) { " · baixando" } else if m["pausado"].as_bool().unwrap_or(false) { " · pausado" } else { "" };
            // `cabe` nulo: placa desconhecida, sem aviso
            let nao_cabe = m["cabe"] == false;
            let aviso = match m["vram_mb"].as_u64() {
                Some(mb) if nao_cabe => format!(" · não cabe na placa (pede {}): parte roda na CPU, mais devagar", gb_br(mb as f64 * 1_048_576.0 / 1e9)),
                _ => String::new(),
            };
            (nao_cabe, json!({"id": s(m, "id"), "title": s(m, "nome"), "desc": format!("{}{estado}{aviso}", gb_br(gb))}))
        })
        .collect();
    itens.sort_by_key(|(nao_cabe, _)| *nao_cabe);
    json!({"title": "Baixar modelo local", "then": "local.get", "items": itens.into_iter().map(|(_, i)| i).collect::<Vec<_>>()})
}

async fn baixar_modelo(api: &Api, id: &str) -> Result<Value, String> {
    if id.is_empty() || id.len() > 80 || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err("Modelo inválido.".into());
    }
    let r = api.post(&format!("/modelos-locais/{id}/baixar"), json!({})).await?;
    Ok(json!(if s(&r, "estado") == "instalado" { "Esse modelo já está instalado." } else { "Baixando em segundo plano. Dá para continuar usando o Orion." }))
}

async fn exportar(api: &Api, senha: &str) -> Result<Value, String> {
    let senha = zeroize::Zeroizing::new(senha.to_string());
    let pasta = tokio::task::spawn_blocking(|| orion_client::onboarding::choose(orion_client::onboarding::Field::Vault)).await.map_err(|e| e.to_string())??;
    let Some(pasta) = pasta else { return Ok(Value::Null) };
    let r = api.post("/resources/backup/export", json!({"folder": pasta, "senha": senha.as_str()})).await?;
    Ok(json!(format!("Exportado em {}", s(&r, "file"))))
}

async fn trocar_avatar(dados: &Path) -> Result<Value, String> {
    let dados = dados.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let Some(path) = orion_client::onboarding::choose(orion_client::onboarding::Field::ResourceFile)? else { return Ok(Value::Null) };
        let bytes = ler_imagem(Path::new(&path))?;
        guardar_avatar(&dados, &bytes)?;
        Ok(json!({"toast": "Foto de perfil atualizada.", "values": {"avatar": avatar(&dados)}}))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn ler_imagem(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let f = std::fs::File::open(path).map_err(|_| "Não foi possível abrir o arquivo.".to_string())?;
    let mut b = vec![];
    f.take(AVATAR_MAX as u64 + 1).read_to_end(&mut b).map_err(|e| e.to_string())?;
    if b.is_empty() || b.len() > AVATAR_MAX {
        return Err("A foto precisa ter até 10 MB.".into());
    }
    if !crate::janela_anexos::e_imagem(&b) {
        return Err("Use uma imagem PNG, JPEG ou WebP.".into());
    }
    Ok(b)
}

/// Grava a foto com a extensão do formato real e apaga a de outro formato.
pub fn guardar_avatar(dados: &Path, bytes: &[u8]) -> Result<(), String> {
    let nome = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "avatar.png" } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) { "avatar.jpg" } else { "avatar.webp" };
    std::fs::create_dir_all(dados).map_err(|e| e.to_string())?;
    let tmp = dados.join(format!("{nome}.tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dados.join(nome)).map_err(|e| e.to_string())?;
    for (outro, _) in AVATARES.iter().filter(|a| a.0 != nome) {
        let _ = std::fs::remove_file(dados.join(outro));
    }
    Ok(())
}

// ---------- pastas confiáveis e bloqueadas (F10.23, F02.23) ----------

/// Qual lista de pastas a ação muda nas preferências de recursos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lista {
    /// `extra_safe_roots`: o Orion grava sem pedir confirmação.
    Confiaveis,
    /// `blocked_roots`: nada é lido nem gravado, com ou sem autorização.
    Bloqueadas,
}

impl Lista {
    fn campo(self) -> &'static str {
        match self {
            Lista::Confiaveis => "extra_safe_roots",
            Lista::Bloqueadas => "blocked_roots",
        }
    }
    fn acao_remover(self) -> &'static str {
        match self {
            Lista::Confiaveis => "pastas.desconfiar",
            Lista::Bloqueadas => "pastas.desbloquear",
        }
    }
}

/// Lista de caminhos de um campo das preferências salvas.
fn caminhos(saved: &Value, campo: &str) -> Vec<String> {
    saved[campo].as_array().map(|a| a.iter().filter_map(Value::as_str).filter(|p| !p.trim().is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

fn mesma_pasta(a: &str, b: &str) -> bool {
    orion_policy::paths::norm(a) == orion_policy::paths::norm(b)
}

/// Confere a pasta escolhida antes de ela entrar numa lista e devolve o caminho resolvido (`~`, `..` e
/// links), que é o que a política compara. Pura: o chamador passa a pasta pessoal, a de dados e as listas.
pub fn validar_pasta(escolhida: &str, lista: Lista, saved: &Value, home: &Path, dados: &Path) -> Result<String, String> {
    let escolhida = escolhida.trim();
    if escolhida.is_empty() || !Path::new(escolhida).is_absolute() {
        return Err("Escolha uma pasta com o caminho completo.".into());
    }
    if !Path::new(escolhida).is_dir() {
        return Err("Essa pasta não existe neste computador.".into());
    }
    let resolvida = orion_policy::paths::resolved_display(escolhida);
    if Path::new(&resolvida).parent().is_none() {
        return Err("Escolha uma pasta, não a raiz de um disco.".into());
    }
    let home = home.to_string_lossy();
    if mesma_pasta(&resolvida, &home) || Path::new(home.as_ref()).parent().is_some_and(|p| mesma_pasta(&resolvida, &p.to_string_lossy())) {
        return Err("Escolha uma pasta dentro da sua pasta pessoal, não ela inteira.".into());
    }
    let atuais = caminhos(saved, lista.campo());
    if atuais.iter().any(|p| mesma_pasta(p, &resolvida)) {
        return Err("Essa pasta já está na lista.".into());
    }
    if atuais.len() >= 50 {
        return Err("A lista chegou ao limite de 50 pastas. Remova uma antes.".into());
    }
    if lista == Lista::Confiaveis {
        let guarda = orion_policy::PathGuard::default();
        if guarda.check_system(&resolvida).is_some() {
            return Err("Pastas do sistema não viram confiáveis: cada leitura ou gravação nelas pede sua aprovação.".into());
        }
        let alvo = orion_policy::paths::norm(&resolvida);
        let dentro = |raiz: &str| {
            let raiz = orion_policy::paths::norm(raiz);
            let sep = std::path::MAIN_SEPARATOR;
            alvo == raiz || alvo.starts_with(&format!("{}{sep}", raiz.trim_end_matches(['/', '\\'])))
        };
        if dentro(&dados.to_string_lossy()) {
            return Err("A pasta de dados do Orion não vira confiável: lá ficam o banco e as configurações.".into());
        }
        if caminhos(saved, "blocked_roots").iter().any(|b| dentro(b)) {
            return Err("Essa pasta está bloqueada. Desbloqueie antes de confiar nela.".into());
        }
    }
    Ok(resolvida)
}

/// Grava a lista nova nas preferências e reconstrói o núcleo, para valer sem reabrir o Orion.
async fn aplicar_lista(api: &Api, lista: Lista, nova: Vec<String>, feito: String) -> Result<Value, String> {
    let r = api.put("/config/runtime", json!({(lista.campo()): nova})).await?;
    let toast = match api.reconfigure().await {
        Ok(_) => feito,
        Err(e) => format!("{feito} Ainda não valeu: {e}"),
    };
    let saved = &r["saved"];
    Ok(json!({"toast": toast, "values": {"pastas.confiaveis": linhas_confiaveis(saved), "pastas.bloqueadas": linhas_bloqueadas(saved)}}))
}

async fn adicionar_pasta(api: &Api, dados: &Path, lista: Lista) -> Result<Value, String> {
    let escolhida = tokio::task::spawn_blocking(|| orion_client::onboarding::choose(orion_client::onboarding::Field::Vault)).await.map_err(|e| e.to_string())??;
    let Some(escolhida) = escolhida else { return Ok(Value::Null) };
    let saved = api.get("/config/runtime?only_saved=true").await?["saved"].clone();
    let home = orion_core::downloads::dirs_home();
    let pasta = validar_pasta(&escolhida, lista, &saved, &home, dados)?;
    let mut nova = caminhos(&saved, lista.campo());
    nova.push(pasta.clone());
    let feito = match lista {
        Lista::Confiaveis => format!("{pasta} agora é confiável."),
        Lista::Bloqueadas => format!("{pasta} bloqueada. Notas do vault dentro dela saem da busca na próxima indexação."),
    };
    aplicar_lista(api, lista, nova, feito).await
}

/// Sem `id`, devolve a escolha das pastas que dá para tirar; com `id`, tira essa pasta da lista.
async fn remover_pasta(api: &Api, lista: Lista, id: &str) -> Result<Value, String> {
    let saved = api.get("/config/runtime?only_saved=true").await?["saved"].clone();
    let atuais = caminhos(&saved, lista.campo());
    if id.is_empty() {
        if atuais.is_empty() {
            return Ok(json!(match lista {
                Lista::Confiaveis => "Nenhuma pasta adicionada por você. As padrão e a dos projetos ficam.",
                Lista::Bloqueadas => "Nenhuma pasta bloqueada.",
            }));
        }
        return Ok(json!({"pick": escolha_remover(lista, &atuais)}));
    }
    let nova: Vec<String> = atuais.iter().filter(|p| p.as_str() != id).cloned().collect();
    if nova.len() == atuais.len() {
        return Err("Essa pasta não está mais na lista.".into());
    }
    let feito = match lista {
        Lista::Confiaveis => format!("{id} não é mais confiável: gravar lá volta a pedir confirmação."),
        Lista::Bloqueadas => format!("{id} desbloqueada."),
    };
    aplicar_lista(api, lista, nova, feito).await
}

/// Escolha das pastas que você mesmo pôs na lista (as padrão não saem daqui).
pub fn escolha_remover(lista: Lista, atuais: &[String]) -> Value {
    let titulo = match lista {
        Lista::Confiaveis => "Remover pasta confiável",
        Lista::Bloqueadas => "Desbloquear pasta",
    };
    let itens: Vec<Value> = atuais.iter().map(|p| json!({"id": p, "title": p, "desc": ""})).collect();
    json!({"title": titulo, "then": lista.acao_remover(), "items": itens})
}

/// Pastas confiáveis para a tela: as padrão do sistema, a dos projetos e as suas, cada uma com a origem.
pub fn linhas_confiaveis(saved: &Value) -> Value {
    let projetos: Vec<PathBuf> = caminhos(saved, "repos").into_iter().map(PathBuf::from).collect();
    let suas: Vec<PathBuf> = caminhos(saved, "extra_safe_roots").into_iter().map(PathBuf::from).collect();
    let padrao = orion_policy::paths::default_safe_roots();
    let e = |lista: &[PathBuf], p: &Path| lista.iter().any(|x| mesma_pasta(&x.to_string_lossy(), &p.to_string_lossy()));
    Value::Array(
        orion_policy::paths::trusted_roots(&projetos, &suas)
            .iter()
            .map(|p| {
                let (desc, badge) = if e(&padrao, p) {
                    ("Padrão do sistema", "padrão")
                } else if e(&projetos, p) {
                    ("Pasta dos projetos, escolhida no primeiro uso", "projetos")
                } else {
                    ("Adicionada por você", "sua")
                };
                json!({"title": p.to_string_lossy(), "desc": desc, "badge": badge, "tone": "plain"})
            })
            .collect(),
    )
}

/// Pastas bloqueadas para a tela.
pub fn linhas_bloqueadas(saved: &Value) -> Value {
    Value::Array(caminhos(saved, "blocked_roots").iter().map(|p| json!({"title": p, "desc": "Nada daqui é lido nem gravado pelo Orion", "badge": "bloqueada", "tone": "warn"})).collect())
}

// ---------- linhas para a tela (puras, testáveis) ----------

/// `/mcp/connections` → linhas de estado (nome, transporte, erro e selo).
pub fn linhas_mcp(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .filter(|c| !s(c, "id").is_empty())
            .map(|c| {
                let tipo = if s(c, "transport") == "http" { "Endereço HTTP" } else { "Comando local" };
                let erro = s(c, "error");
                let (badge, tone) = match s(c, "state") {
                    "connected" => ("conectado", "ok"),
                    "failed" => ("falhou", "warn"),
                    "connecting" => ("conectando", "plain"),
                    "disabled" => ("desligado", "plain"),
                    _ => ("configurado", "plain"),
                };
                json!({"title": s(c, "id"), "desc": if erro.is_empty() { tipo.to_string() } else { format!("{tipo} · {erro}") }, "badge": badge, "tone": tone})
            })
            .collect(),
    )
}

/// `/mcp/catalogo` → uma linha por conector: o que é e se já está no Orion, disponível por chave ou por login.
pub fn linhas_catalogo(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .filter(|c| !s(c, "id").is_empty())
            .map(|c| {
                let (badge, tone) = match (c["adicionado"].as_bool() == Some(true), s(c, "estado"), c["disponivel"].as_bool() == Some(true)) {
                    (true, "connected", _) => ("conectado", "ok"),
                    (true, "failed", _) => ("falhou", "warn"),
                    (true, _, _) => ("adicionado", "plain"),
                    (false, _, _) if s(c, "acesso") == "oauth" => ("login no navegador", "plain"),
                    (false, _, true) => ("disponível", "plain"),
                    (false, _, false) => ("indisponível", "plain"),
                };
                let motivo = s(c, "motivo");
                let desc = if motivo.is_empty() || c["adicionado"].as_bool() == Some(true) { s(c, "descricao").to_string() } else { format!("{} {motivo}", s(c, "descricao")) };
                json!({"title": s(c, "nome"), "desc": desc, "badge": badge, "tone": tone})
            })
            .collect(),
    )
}

/// `/skills` → interruptores das skills que a fonte deixou ligáveis.
pub fn lista_skills(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .filter(|k| k["ligavel"].as_bool().unwrap_or(false) && !s(k, "id").is_empty())
            .map(|k| json!({"id": s(k, "id"), "title": Some(s(k, "name")).filter(|n| !n.is_empty()).unwrap_or(s(k, "id")), "desc": s(k, "description"), "on": k["enabled"].as_bool().unwrap_or(false)}))
            .collect(),
    )
}

fn reais(usd: f64) -> String {
    format!("{usd:.2}").replace('.', ",")
}

fn gb_br(gb: f64) -> String {
    format!("{gb:.1} GB").replace('.', ",")
}

/// `/voz/estado` → voz em uso e crédito do mês contra o teto.
pub fn linhas_voz(v: &Value) -> Value {
    let mut out = vec![];
    if s(v, "motor") == "gemini" {
        let voz = Some(s(v, "voz")).filter(|x| !x.is_empty()).unwrap_or("Gemini");
        let (badge, tone) = if v["chave"].as_bool().unwrap_or(false) { (voz.to_string(), "plain") } else { ("sem chave".to_string(), "warn") };
        out.push(json!({"title": "Voz do Orion", "desc": format!("{voz}, pelo Gemini. Usa a mesma chave do Gemini."), "badge": badge, "tone": tone}));
        if let Some(g) = v["gasto"].as_object() {
            let (usd, teto) = (g.get("usd").and_then(Value::as_f64).unwrap_or(0.0), g.get("teto_usd").and_then(Value::as_f64).unwrap_or(0.0));
            let tone = if teto > 0.0 && usd >= teto { "warn" } else { "plain" };
            out.push(json!({"title": "Crédito de voz do mês", "desc": "Ao chegar no teto, a voz fica indisponível até o dia 1º", "badge": format!("US$ {} de {}", reais(usd), reais(teto)), "tone": tone}));
        }
    } else if !s(v, "motor").is_empty() {
        out.push(json!({"title": "Voz do Orion", "desc": "Voz local do computador; nada sai para a rede.", "badge": "local", "tone": "plain"}));
    }
    // F15.05: o detector de fala da escuta (só aparece com a escuta ligada)
    match (s(v, "vad"), v["vad_instalado"].as_bool().unwrap_or(false)) {
        ("silero", _) => out.push(json!({"title": "Detector de fala", "desc": "Silero, no computador: separa a sua fala de música e ruído.", "badge": "Silero", "tone": "ok"})),
        ("energia", true) => out.push(json!({"title": "Detector de fala", "desc": "Silero baixado. Vale quando o Orion abrir de novo.", "badge": "volume", "tone": "plain"})),
        ("energia", false) => out.push(json!({"title": "Detector de fala", "desc": "Pelo volume do som. Baixe o Silero para não cortar a fala com barulho em volta.", "badge": "volume", "tone": "plain"})),
        _ => {}
    }
    if let Some(l) = linha_palavra(v) {
        out.push(l);
    }
    Value::Array(out)
}

/// F15.06: quem ouve o "Orion" agora e se o modelo treinado já foi homologado no seu microfone.
fn linha_palavra(v: &Value) -> Option<Value> {
    let homologado = s(&v["palavra_modelo"], "status") == "validated";
    let modelo = v["palavra_modelo"].is_object();
    Some(match (s(v, "palavra_motor"), homologado) {
        ("cascata", _) => json!({"title": "Palavra Orion", "desc": "Modelo treinado, conferido pelo Silero e pelo Whisper, tudo no computador.", "badge": "modelo Orion", "tone": "ok"}),
        ("openwakeword", _) => json!({"title": "Palavra Orion", "desc": "Modelo treinado, no computador. Baixe o Silero e o Whisper da palavra para menos falsos alarmes.", "badge": "modelo Orion", "tone": "plain"}),
        ("whisper", true) => json!({"title": "Palavra Orion", "desc": "Modelo treinado homologado no seu microfone. Vale quando o motor openwakeword for ligado.", "badge": "Whisper", "tone": "plain"}),
        ("whisper", false) if modelo => json!({"title": "Palavra Orion", "desc": "Pelo Whisper no computador. O modelo treinado espera homologação: orion wake-homologar.", "badge": "Whisper", "tone": "plain"}),
        ("whisper", false) => json!({"title": "Palavra Orion", "desc": "Pelo Whisper, no computador.", "badge": "Whisper", "tone": "plain"}),
        _ => return None,
    })
}

fn mb(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_048_576.0).round() as u64)
}

/// Memória do processo do Orion, das janelas filhas (interface, ilha) e do modelo local agora, por nome.
/// O worker do modelo local é filho do Orion, mas não é janela: fica numa parte própria.
fn memoria() -> (u64, Vec<(String, u64)>) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new().with_memory());
    let eu = Pid::from_u32(std::process::id());
    let Some(nucleo) = sys.process(eu) else { return (0, vec![]) };
    let mut partes = vec![("Núcleo".to_string(), nucleo.memory())];
    let filhos = sys.processes().values().filter(|p| p.parent() == Some(eu));
    let (modelo, janelas): (Vec<_>, Vec<_>) = filhos.partition(|p| p.name().to_string_lossy().starts_with("orion-llama"));
    let janelas: u64 = janelas.iter().map(|p| p.memory()).sum();
    let modelo: u64 = modelo.iter().map(|p| p.memory()).sum();
    if janelas > 0 {
        partes.push(("Janelas (interface e ilha)".to_string(), janelas));
    }
    if modelo > 0 {
        partes.push(("Modelo local".to_string(), modelo));
    }
    (partes.iter().map(|p| p.1).sum(), partes)
}

/// Painel de saúde (Configurações › Sistema): RAM do Orion por parte, VRAM por reserva e o que está
/// carregado, lidos agora.
async fn valores_saude(api: &Api, v: &mut Map<String, Value>) {
    let (total, partes) = tokio::task::spawn_blocking(memoria).await.unwrap_or_default();
    if total > 0 {
        v.insert("sys.ram".into(), json!(mb(total)));
        v.insert("sys.ram.partes".into(), barras_memoria(total, &partes));
    }
    if let Ok(saude) = api.get("/saude").await {
        v.insert("saude.vram".into(), crate::janela_uso::barras_vram(&saude));
        v.insert("saude.itens".into(), crate::janela_uso::linhas_saude(&saude));
    }
}

/// "Descarregar" e "Atualizar" do painel de saúde: a resposta já traz os números novos.
async fn acao_saude(api: &Api, name: &str) -> Result<Value, String> {
    let toast = if name == "saude.descarregar" {
        let r = api.post("/saude/descarregar", json!({})).await?;
        if r["descarregado"] == true { "Modelo local descarregado: a placa e a RAM ficaram livres." } else { "O modelo local já estava fora da memória." }
    } else {
        "Atualizado."
    };
    let mut values = Map::new();
    valores_saude(api, &mut values).await;
    Ok(json!({"toast": toast, "values": values}))
}

/// Partes da memória em barras proporcionais ao total.
pub fn barras_memoria(total: u64, partes: &[(String, u64)]) -> Value {
    Value::Array(
        partes
            .iter()
            .map(|(nome, b)| json!({"label": nome, "pct": (b * 100).checked_div(total).unwrap_or(0).min(100), "detail": mb(*b)}))
            .collect(),
    )
}

pub fn linha_atalhos(ativos: bool, combos: &[String; 5]) -> Value {
    let legivel = |c: &str| c.replace('+', " + ").replace("Space", "Espaço");
    let desc = format!("{} abre a mini barra · {} captura rápida · {} pânico · {} modo ao vivo", legivel(&combos[0]), legivel(&combos[1]), legivel(&combos[3]), legivel(&combos[4]));
    if ativos {
        json!({"title": "Atalhos globais", "desc": desc, "badge": "ativos", "tone": "ok"})
    } else {
        json!({"title": "Atalhos globais", "desc": format!("{desc}. Outro app já usa um deles ou a bandeja não abriu."), "badge": "indisponíveis", "tone": "warn"})
    }
}

pub fn linha_atualizacao(atual: &str, baixada: Option<&str>) -> Value {
    match baixada {
        Some(v) if v != atual => json!({"title": "Atualizações", "desc": format!("Versão {v} baixada; instala quando você fechar o Orion."), "badge": "pronta", "tone": "ok"}),
        _ => json!({"title": "Atualizações", "desc": "Baixa do GitHub Releases em segundo plano e instala ao fechar", "badge": format!("versão {atual}"), "tone": "plain"}),
    }
}

/// Arquivo mais recente da pasta de backups (data de modificação).
fn ultimo_arquivo(pasta: &Path) -> Option<std::time::SystemTime> {
    std::fs::read_dir(pasta).ok()?.filter_map(Result::ok).filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).filter_map(|m| m.modified().ok()).max()
}

pub fn linha_backup(pasta: &Path, drive: bool, ultimo: Option<std::time::SystemTime>) -> Value {
    let desc = if drive { "Banco e configurações, criptografados, também no Google Drive".to_string() } else { format!("Banco e configurações, criptografados, em {}", pasta.display()) };
    match ultimo {
        Some(t) => {
            let quando = chrono::DateTime::<chrono::Local>::from(t).format("%d/%m, %H:%M").to_string();
            json!({"title": "Backup automático", "desc": desc, "badge": quando, "tone": "ok"})
        }
        None => json!({"title": "Backup automático", "desc": desc, "badge": "nenhum ainda", "tone": "plain"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F03.27: na pasta, o projetor é o GGUF com mmproj no nome e o modelo é o maior dos outros.
    #[test]
    fn arquivos_de_visao_acha_modelo_e_projetor() {
        let d = tempfile::tempdir().unwrap();
        assert!(arquivos_de_visao(d.path()).is_err(), "pasta vazia");
        std::fs::write(d.path().join("moondream2-text-model-f16.gguf"), vec![0u8; 30]).unwrap();
        std::fs::write(d.path().join("leia-me.txt"), vec![0u8; 90]).unwrap();
        assert!(arquivos_de_visao(d.path()).unwrap_err().contains("projetor"));
        std::fs::write(d.path().join("moondream2-MMPROJ-f16.gguf"), vec![0u8; 50]).unwrap();
        std::fs::write(d.path().join("menor.gguf"), vec![0u8; 10]).unwrap();
        let (m, p) = arquivos_de_visao(d.path()).unwrap();
        assert!(m.ends_with("moondream2-text-model-f16.gguf"));
        assert!(p.ends_with("moondream2-MMPROJ-f16.gguf"));
        std::fs::write(d.path().join("outro-mmproj.gguf"), b"x").unwrap();
        assert!(arquivos_de_visao(d.path()).unwrap_err().contains("mais de um"));
    }

    #[test]
    fn imagens_so_neste_computador_e_preferencia() {
        assert!(e_recurso("visao.offline"));
        let p = patch_recurso("visao.offline", true, &serde_json::json!({})).unwrap();
        assert_eq!(p["vision_offline"], true);
        let mut v = Map::new();
        valores_recurso(&serde_json::json!({"vision_offline": true}), &mut v);
        assert_eq!(v["visao.offline"], true);
    }

    #[test]
    fn dependencias_na_tela() {
        let d = json!({
            "resumo": "Nenhuma falha dentro do Orion; 1 aviso para revisar.",
            "achados": [{"id": "RUSTSEC-2024-0436", "pacote": "paste", "versao": "1.0.15", "tipo": "Sem manutenção", "gravidade": null, "nota": null, "dentro": false, "onde": "Só na compilação.", "correcao": "Sem manutenção: avaliar trocar."}],
            "relatorio": {"generated_at": "2026-12-19T01:30:00-03:00", "precise": true, "packages": 912, "findings": [
                {"id": "RUSTSEC-2026-0543", "package": "chrono", "accepted": {"id": "RUSTSEC-2026-0543", "reason": "x", "file": "deny.toml"}}],
                "not_applicable": [{"id": "RUSTSEC-2026-0194", "package": "quick-xml", "version": "0.38.4"}, {"id": "RUSTSEC-2026-0195", "package": "quick-xml", "version": "0.38.4"}], "notes": []},
            "base": {"origin": "orion", "advisories": 1615, "newest": "2026-12-17", "fetched_at": "2026-12-18T10:00:00Z"},
        });
        let mut v = Map::new();
        valores_deps(&d, &mut v);
        let r = v["deps.resumo"].as_array().unwrap();
        assert_eq!(r[0]["badge"], "1 para revisar");
        assert_eq!(r[0]["desc"], "Verificado em 19/12, 01:30 · 912 bibliotecas · caminho real no Windows (cargo metadata)");
        assert_eq!(r[1]["desc"], "1.615 avisos, o mais novo de 17/12/2026 · baixada pelo Orion em 18/12/2026");
        assert_eq!(r[2]["desc"], "2 avisos em bibliotecas que o Windows não compila: quick-xml 0.38.4");
        assert_eq!(r[3]["desc"], "chrono RUSTSEC-2026-0543 (deny.toml)");
        let a = v["deps.achados"].as_array().unwrap();
        assert_eq!(a[0]["title"], "paste 1.0.15 · RUSTSEC-2024-0436");
        assert_eq!(a[0]["badge"], "Sem manutenção");
        assert_eq!(a[0]["tone"], "plain");
        let mut vazio = Map::new();
        valores_deps(&json!({"relatorio": null, "base": null, "achados": []}), &mut vazio);
        assert_eq!(vazio["deps.resumo"][1]["badge"], "sem base");
        assert!(vazio["deps.achados"].as_array().unwrap().is_empty());
    }

    #[test]
    fn telegram_liga_e_desliga_junto_no_nucleo_e_na_janela() {
        // M3 adiada: o bot (núcleo) e as opções dele (janela) usam chaves separadas; trocar só uma deixaria
        // o bot rodando sem tela para configurar, ou a tela mostrando um bot que não sobe
        assert_eq!(orion_core::channels::TELEGRAM_LIGADO, orion_settings::model::TELEGRAM_LIGADO);
        let chaves: Vec<&str> = orion_settings::model::pages()
            .flat_map(|p| p.sections.iter().flat_map(|s| s.items.iter()))
            .filter_map(|i| match i {
                orion_settings::model::Item::Row { ctl: orion_settings::model::Ctl::Switch(k, _), .. } => Some(*k),
                _ => None,
            })
            .collect();
        assert_eq!(chaves.contains(&"auto.telegram"), orion_core::channels::TELEGRAM_LIGADO);
    }

    #[test]
    fn interruptores_de_recurso_viram_preferencias() {
        let saved = json!({"briefing_at":"","research_at":"02:00","presence_enabled":false,"camera_watch":true,"camera":true,"telegram_enabled":true});
        let p = patch_recurso("auto.briefing", true, &saved).unwrap();
        assert_eq!(p["briefing_at"], "07:00");
        assert_eq!(p["jobs_enabled"], true);
        assert_eq!(patch_recurso("auto.research", true, &saved).unwrap()["research_at"], "02:00", "mantém o horário escolhido");
        assert_eq!(patch_recurso("auto.research", false, &saved).unwrap()["research_at"], "");
        // desligar o último uso da câmera desliga a câmera
        let p = patch_recurso("cam.objects", false, &saved).unwrap();
        assert_eq!(p["camera"], false);
        let p = patch_recurso("cam.presence", true, &saved).unwrap();
        assert_eq!((p["camera"].as_bool(), p["camera_watch"].as_bool()), (Some(true), Some(true)));
        assert_eq!(patch_recurso("auto.telegram", false, &saved).unwrap()["telegram_enabled"], false);
        // F18.05: presença na mesa liga presença e câmera; desligar a presença desliga a da mesa
        let p = patch_recurso("cam.desk", true, &saved).unwrap();
        assert_eq!((p["presence_camera"].as_bool(), p["presence_enabled"].as_bool(), p["camera"].as_bool()), (Some(true), Some(true), Some(true)));
        let com_mesa = json!({"presence_enabled":true,"presence_camera":true,"camera_watch":false,"camera":true});
        let p = patch_recurso("cam.presence", false, &com_mesa).unwrap();
        assert_eq!((p["presence_camera"].as_bool(), p["camera"].as_bool()), (Some(false), Some(false)));
        let p = patch_recurso("cam.desk", false, &com_mesa).unwrap();
        assert_eq!((p["presence_camera"].as_bool(), p["presence_enabled"].as_bool()), (Some(false), Some(true)));
        assert!(patch_recurso("tone", true, &saved).is_none());
        let mut v = Map::new();
        valores_recurso(&saved, &mut v);
        assert_eq!((v["auto.briefing"].as_bool(), v["auto.research"].as_bool(), v["cam.objects"].as_bool()), (Some(false), Some(true), Some(true)));
        // `local.keep` não é interruptor: tem plano próprio (Manter carregado) em `janela::plano_cfg`
        for k in v.keys().filter(|k| *k != "local.keep") {
            assert!(e_recurso(k), "{k} sem plano");
        }
    }

    #[test]
    fn catalogo_vira_linhas_sem_segredo() {
        let l = linhas_catalogo(&json!([
            {"id":"github","nome":"GitHub","descricao":"Repos.","disponivel":true,"adicionado":true,"estado":"connected","motivo":""},
            {"id":"linear","nome":"Linear","descricao":"Issues.","disponivel":true,"adicionado":false,"estado":null,"motivo":""},
            {"id":"slack","nome":"Slack","descricao":"Canais.","acesso":"oauth","disponivel":true,"adicionado":false,"motivo":""},
            {"id":"","nome":"?"}]));
        let a = l.as_array().unwrap();
        assert_eq!(a.len(), 3);
        assert_eq!((a[0]["badge"].as_str(), a[0]["tone"].as_str()), (Some("conectado"), Some("ok")));
        assert_eq!(a[1]["badge"], "disponível");
        assert_eq!(a[2]["badge"], "login no navegador");
        assert_eq!(a[2]["desc"], "Canais.");
        // cada conector do catálogo tem o seu botão e diálogo nas Configurações
        for c in orion_core::extensions::conectores::catalogo() {
            assert!(c.disponivel(), "{}", c.id);
            assert!(orion_settings::model::ask(&format!("cat.{}", c.id)).is_some(), "{} sem diálogo", c.id);
        }
    }

    #[test]
    fn servidor_mcp_do_dialogo() {
        assert_eq!(dividir_comando(r#""C:\Program Files\x\srv.exe" --porta 1  "a b""#), ["C:\\Program Files\\x\\srv.exe", "--porta", "1", "a b"]);
        let h = conexao_mcp("GitHub", "https://api.exemplo.com/mcp").unwrap();
        assert_eq!((h["id"].as_str(), h["transport"].as_str(), h["authorized"].as_bool()), (Some("github"), Some("http"), Some(true)));
        assert!(conexao_mcp("x", "npx servidor").is_err(), "comando relativo não entra");
        assert!(conexao_mcp("!!", "https://a.b").is_err());
        let abs = if cfg!(windows) { "C:\\srv.exe" } else { "/usr/bin/srv" };
        let c = conexao_mcp("Meu", &format!("{abs} --stdio")).unwrap();
        assert_eq!(c["args"], json!(["--stdio"]));
        orion_core::extensions::host::parse_config(&c).unwrap();
        orion_core::extensions::host::parse_config(&h).unwrap();
    }

    #[test]
    fn listas_para_a_tela() {
        let m = linhas_mcp(&json!([{"id":"gh","transport":"stdio","state":"failed","error":"saiu"},{"id":"","state":"x"},{"id":"web","transport":"http","state":"connected"}]));
        assert_eq!(m.as_array().unwrap().len(), 2);
        assert_eq!(m[0]["desc"], "Comando local · saiu");
        assert_eq!(m[0]["tone"], "warn");
        assert_eq!(m[1]["badge"], "conectado");
        let k = lista_skills(&json!([{"id":"a","name":"Auditoria","enabled":true,"ligavel":true},{"id":"b","ligavel":false}]));
        assert_eq!(k, json!([{"id":"a","title":"Auditoria","desc":"","on":true}]));
        let v = linhas_voz(&json!({"motor":"gemini","voz":"Charon","chave":true,"gasto":{"usd":0.4,"teto_usd":10.0}}));
        assert_eq!(v[1]["badge"], "US$ 0,40 de 10,00");
        assert_eq!(linhas_voz(&json!({"motor":"gemini","chave":false}))[0]["badge"], "sem chave");
        assert_eq!(linhas_voz(&json!({"motor":"edge"}))[0]["badge"], "local");
        assert_eq!(linhas_voz(&json!({"motor":"edge","vad":"silero"}))[1]["badge"], "Silero");
        assert!(s(&linhas_voz(&json!({"motor":"edge","vad":"energia","vad_instalado":true}))[1], "desc").contains("abrir de novo"));
        assert_eq!(linhas_voz(&json!({"motor":"edge","vad":null})).as_array().unwrap().len(), 1);
        // F15.06: motor da palavra e estado do modelo treinado
        assert_eq!(linhas_voz(&json!({"motor":"edge","palavra_motor":"cascata"}))[1]["badge"], "modelo Orion");
        assert!(s(&linhas_voz(&json!({"motor":"edge","palavra_motor":"whisper","palavra_modelo":{"status":"candidate"}}))[1], "desc").contains("wake-homologar"));
        assert!(s(&linhas_voz(&json!({"motor":"edge","palavra_motor":"whisper","palavra_modelo":{"status":"validated"}}))[1], "desc").contains("homologado"));
        assert_eq!(linhas_voz(&json!({"motor":"edge","palavra_motor":null})).as_array().unwrap().len(), 1);
        let b = barras_memoria(300 * 1_048_576, &[("Núcleo".into(), 200 * 1_048_576), ("Janelas".into(), 100 * 1_048_576)]);
        assert_eq!((b[0]["pct"].as_u64(), b[0]["detail"].as_str()), (Some(66), Some("200 MB")));
        let modelos = escolha_modelos(&json!({"modelos":[{"id":"q","nome":"Qwen","tipo":"llm","bytes":4_700_000_000u64,"instalado":false},{"id":"w","tipo":"stt","instalado":false},{"id":"z","tipo":"llm","instalado":true}]}));
        assert_eq!(modelos["items"], json!([{"id":"q","title":"Qwen","desc":"4,7 GB"}]));
        assert_eq!(modelos["then"], "local.get");
        // gerente de VRAM: o que não cabe na placa vai para o fim, com aviso; placa desconhecida não avisa
        let modelos = escolha_modelos(&json!({"modelos":[
            {"id":"g","nome":"Grande","tipo":"llm","bytes":9_000_000_000u64,"vram_mb":9664,"cabe":false,"instalado":false},
            {"id":"p","nome":"Pequeno","tipo":"llm","bytes":2_000_000_000u64,"vram_mb":2560,"cabe":true,"instalado":false},
            {"id":"d","nome":"Sem placa","tipo":"llm","bytes":1_000_000_000u64,"vram_mb":1344,"cabe":null,"instalado":false}
        ]}));
        let itens = modelos["items"].as_array().unwrap();
        assert_eq!(itens.iter().map(|i| s(i, "id")).collect::<Vec<_>>(), ["p", "d", "g"]);
        assert_eq!(s(&itens[0], "desc"), "2,0 GB");
        assert_eq!(s(&itens[1], "desc"), "1,0 GB");
        assert_eq!(s(&itens[2], "desc"), "9,0 GB · não cabe na placa (pede 10,1 GB): parte roda na CPU, mais devagar");
        let combos = ["Ctrl+Alt+Space".to_string(), "Ctrl+Alt+O".into(), "Ctrl+Alt+I".into(), "Ctrl+Alt+P".into(), "Ctrl+Alt+L".into()];
        assert_eq!(linha_atalhos(true, &combos)["desc"], "Ctrl + Alt + Espaço abre a mini barra · Ctrl + Alt + O captura rápida · Ctrl + Alt + P pânico · Ctrl + Alt + L modo ao vivo");
        assert_eq!(linha_atalhos(false, &combos)["tone"], "warn");
        assert_eq!(linha_atualizacao("0.1.0", Some("0.2.0"))["badge"], "pronta");
        assert_eq!(linha_atualizacao("0.1.0", None)["badge"], "versão 0.1.0");
        assert_eq!(linha_backup(Path::new("/b"), false, None)["badge"], "nenhum ainda");
    }

    #[test]
    fn foto_de_perfil_fica_num_arquivo_so() {
        let d = tempfile::tempdir().unwrap();
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];
        guardar_avatar(d.path(), &png).unwrap();
        assert!(avatar(d.path()).starts_with("data:image/png;base64,"));
        guardar_avatar(d.path(), &[0xFF, 0xD8, 0xFF, 0xE0]).unwrap();
        assert!(!d.path().join("avatar.png").exists());
        assert!(avatar(d.path()).starts_with("data:image/jpeg;base64,"));
    }
}
