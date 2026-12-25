//! Estudo (F24): fila de revisão com FSRS, cartões, geração de rascunhos a partir de notas e PDFs, mapa
//! de lacunas e o modo tutor por conversa. Toda rota exige login. Nada daqui sai do computador: os
//! cartões ficam no banco, as regras rodam sem modelo e a geração pelo modelo usa só o modelo local.
//! Notas privadas e pastas bloqueadas ficam de fora (REGRAS.md: o que é bloqueado o Orion não lê).

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, Query, State};
use axum::Json;
use orion_core::study::cards::{self, Draft};
use orion_core::study::fsrs::Rating;
use orion_core::study::gaps::{self, NoteInfo};
use orion_core::study::tutor::{self, Command, Target};
use serde::Deserialize;
use serde_json::{json, Value};

const SESSAO_ID: &str = r"^[a-f0-9]{32}$";
const UPLOAD_ID: &str = r"^[a-f0-9]{32}$";
/// Espera máxima do modelo local numa geração.
const MODEL_TIMEOUT_S: u64 = 180;

fn err(e: orion_core::study::StudyError) -> ApiError {
    ApiError::new(422, e.0)
}

/// Notas que o estudo pode ler: fora as privadas, as arquivadas, os modelos e as pastas bloqueadas.
fn study_notes(st: &Estado) -> ApiResult<Vec<orion_vault::ParsedNote>> {
    study_and_hidden_notes(st).map(|(notes, _)| notes)
}

/// As notas do estudo e só os caminhos das que ficam de fora (nada de pasta bloqueada).
fn study_and_hidden_notes(st: &Estado) -> ApiResult<(Vec<orion_vault::ParsedNote>, Vec<String>)> {
    let mgr = orion_vault::VaultManager::new(st.settings.vault_dir.clone()).map_err(|e| ApiError::new(409, format!("Vault indisponível: {e}")))?.without_git();
    mgr.index_all().map_err(|e| ApiError::new(409, format!("Erro ao ler o vault: {e}")))?;
    let raiz = mgr.config().path.clone();
    let bloqueadas: Vec<std::path::PathBuf> = st.settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect();
    let raiz_norm = std::path::PathBuf::from(orion_policy::paths::norm(&raiz.to_string_lossy()));
    if bloqueadas.iter().any(|b| raiz_norm.starts_with(b)) {
        return Ok((vec![], vec![]));
    }
    let (notes, hidden): (Vec<_>, Vec<_>) = mgr
        .notes()
        .into_iter()
        .filter(|n| !bloqueadas.iter().any(|b| raiz_norm.join(n.metadata.rel_path.replace('\\', "/")).starts_with(b)))
        .partition(|n| {
            let rel = n.metadata.rel_path.replace('\\', "/");
            !n.metadata.is_private && !n.metadata.is_archive && !rel.starts_with("Templates/") && !rel.starts_with('.')
        });
    Ok((notes, hidden.into_iter().map(|n| n.metadata.rel_path.replace('\\', "/")).collect()))
}

/// Uma nota pelo caminho relativo, sem reindexar o vault: só dentro dele, sem `..`, fora de pasta
/// bloqueada e não privada.
fn read_note(st: &Estado, rel: &str) -> Option<orion_vault::ParsedNote> {
    let rel = rel.replace('\\', "/");
    let caminho = std::path::Path::new(&rel);
    let ok = rel.ends_with(".md") && !caminho.is_absolute() && caminho.components().all(|c| matches!(c, std::path::Component::Normal(p) if !p.to_string_lossy().starts_with('.')));
    if !ok || rel.starts_with("Templates/") {
        return None;
    }
    let mgr = orion_vault::VaultManager::new(st.settings.vault_dir.clone()).ok()?.without_git();
    let raiz = std::fs::canonicalize(&mgr.config().path).ok()?;
    let alvo = std::fs::canonicalize(raiz.join(caminho)).ok()?;
    if !alvo.starts_with(&raiz) {
        return None;
    }
    let alvo_norm = std::path::PathBuf::from(orion_policy::paths::norm(&alvo.to_string_lossy()));
    if st.settings.blocked_roots.iter().any(|b| alvo_norm.starts_with(orion_policy::paths::norm(&b.to_string_lossy()))) {
        return None;
    }
    let texto = std::fs::read_to_string(&alvo).ok()?;
    let n = orion_vault::VaultParser::parse(&rel, &texto);
    (!n.metadata.is_private && !n.metadata.is_archive).then_some(n)
}

fn find_note<'a>(notas: &'a [orion_vault::ParsedNote], alvo: &str) -> Option<&'a orion_vault::ParsedNote> {
    let a = alvo.trim().replace('\\', "/");
    let k = orion_core::vida::sem_acento(a.trim_end_matches(".md"));
    let stem = |n: &orion_vault::ParsedNote| std::path::Path::new(&n.metadata.rel_path).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    notas
        .iter()
        .find(|n| n.metadata.rel_path.replace('\\', "/") == a)
        .or_else(|| notas.iter().find(|n| orion_core::vida::sem_acento(&stem(n)) == k || orion_core::vida::sem_acento(&n.metadata.title) == k))
        .or_else(|| {
            // senão, a nota cujo título contém o pedido (a mais longa: costuma ser a de estudo)
            let mut c: Vec<&orion_vault::ParsedNote> = notas.iter().filter(|n| k.chars().count() >= 3 && orion_core::vida::sem_acento(&n.metadata.title).contains(&k)).collect();
            c.sort_by_key(|x| std::cmp::Reverse(x.metadata.char_count));
            c.first().copied()
        })
}

#[derive(Deserialize, Default)]
pub struct EnQ {
    #[serde(default)]
    en: bool,
}

/// Números do topo e a fila de agora.
pub async fn resumo(_: Admin, State(st): State<Estado>, Query(q): Query<EnQ>) -> ApiResult<Json<Value>> {
    let s = st.study.clone();
    tokio::task::spawn_blocking(move || -> ApiResult<Json<Value>> { Ok(Json(json!({"stats": s.stats().map_err(err)?, "queue": s.queue(50, q.en).map_err(err)?}))) })
        .await
        .map_err(anyhow::Error::from)?
}

#[derive(Deserialize)]
pub struct Revisao {
    id: i64,
    nota: i64,
    #[serde(default)]
    en: bool,
}

pub async fn revisar(_: Admin, State(st): State<Estado>, Json(b): Json<Revisao>) -> ApiResult<Json<Value>> {
    let Some(r) = Rating::from_i64(b.nota) else { return erro(422, "nota: 1 (Esqueci), 2 (Difícil), 3 (Bom) ou 4 (Fácil)") };
    let s = st.study.clone();
    tokio::task::spawn_blocking(move || s.review(b.id, r, b.en).map(Json).map_err(err)).await.map_err(anyhow::Error::from)?
}

#[derive(Deserialize, Default)]
pub struct ListaQ {
    #[serde(default)]
    q: String,
    #[serde(default)]
    fonte: String,
    #[serde(default)]
    en: bool,
}

pub async fn cartoes(_: Admin, State(st): State<Estado>, Query(q): Query<ListaQ>) -> ApiResult<Json<Value>> {
    if q.q.chars().count() > 200 || q.fonte.chars().count() > 400 {
        return erro(422, "filtro grande demais");
    }
    let s = st.study.clone();
    tokio::task::spawn_blocking(move || s.list(&q.q, &q.fonte, 300, q.en).map(|v| Json(json!({"cards": v}))).map_err(err)).await.map_err(anyhow::Error::from)?
}

#[derive(Deserialize)]
pub struct Cartao {
    front: String,
    back: String,
}

/// Cartão escrito por você.
pub async fn criar(_: Admin, State(st): State<Estado>, Json(b): Json<Cartao>) -> ApiResult<Json<Value>> {
    let d = Draft { front: b.front, back: b.back, origin: "manual".into() };
    let s = st.study.clone();
    let n = tokio::task::spawn_blocking(move || s.add(&[d], "", "")).await.map_err(anyhow::Error::from)?.map_err(err)?;
    if n == 0 {
        return erro(422, "O cartão ficou vazio, repetido ou parece ter segredo; não foi salvo.");
    }
    Ok(Json(json!({"added": n})))
}

pub async fn editar(_: Admin, State(st): State<Estado>, Path(id): Path<i64>, Json(b): Json<Cartao>) -> ApiResult<Json<Value>> {
    let s = st.study.clone();
    tokio::task::spawn_blocking(move || s.edit(id, &b.front, &b.back)).await.map_err(anyhow::Error::from)?.map_err(err)?;
    Ok(Json(json!({"ok": true})))
}

pub async fn apagar(_: Admin, State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let s = st.study.clone();
    tokio::task::spawn_blocking(move || s.delete(id)).await.map_err(anyhow::Error::from)?.map_err(err)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct Liga {
    on: bool,
}

pub async fn suspender(_: Admin, State(st): State<Estado>, Path(id): Path<i64>, Json(b): Json<Liga>) -> ApiResult<Json<Value>> {
    let s = st.study.clone();
    tokio::task::spawn_blocking(move || s.suspend(id, b.on)).await.map_err(anyhow::Error::from)?.map_err(err)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize, Default)]
pub struct NotasQ {
    #[serde(default)]
    q: String,
}

/// Notas para escolher na aba Gerar: com busca, as que casam; sem busca, as de estudo maiores primeiro.
pub async fn notas(_: Admin, State(st): State<Estado>, Query(q): Query<NotasQ>) -> ApiResult<Json<Value>> {
    if q.q.chars().count() > 200 {
        return erro(422, "q: até 200 caracteres");
    }
    tokio::task::spawn_blocking(move || -> ApiResult<Json<Value>> {
        let notas = study_notes(&st)?;
        let fontes: std::collections::HashMap<String, i64> = st.study.sources().map_err(err)?.into_iter().map(|s| (s.source, s.cards)).collect();
        let k = orion_core::vida::sem_acento(q.q.trim());
        let mut v: Vec<&orion_vault::ParsedNote> = notas
            .iter()
            .filter(|n| k.is_empty() && n.metadata.rel_path.starts_with("03 Recursos/") || !k.is_empty() && (orion_core::vida::sem_acento(&n.metadata.title).contains(&k) || orion_core::vida::sem_acento(&n.metadata.rel_path).contains(&k)))
            .collect();
        if k.is_empty() && v.is_empty() {
            v = notas.iter().collect();
        }
        v.sort_by_key(|n| std::cmp::Reverse(n.metadata.char_count));
        let itens: Vec<Value> = v
            .into_iter()
            .take(60)
            .map(|n| json!({"title": n.metadata.title, "rel": n.metadata.rel_path, "chars": n.metadata.char_count, "cards": fontes.get(&n.metadata.rel_path).copied().unwrap_or(0)}))
            .collect();
        Ok(Json(json!({"notes": itens})))
    })
    .await
    .map_err(anyhow::Error::from)?
}

#[derive(Deserialize)]
pub struct Gerar {
    /// `nota` (caminho no vault) ou `upload` (PDF ou texto anexado pela janela).
    fonte: String,
    #[serde(default)]
    rel: String,
    #[serde(default)]
    id: String,
    /// Usar o modelo local; sem ele, só as regras.
    #[serde(default)]
    modelo: bool,
}

/// Texto, fonte e título do que vai virar cartão.
fn texto_da_fonte(st: &Estado, b: &Gerar) -> ApiResult<(String, String, String)> {
    match b.fonte.as_str() {
        "nota" => {
            let n = read_note(st, &b.rel).ok_or_else(|| ApiError::new(404, "Essa nota não está no vault, é privada ou está numa pasta bloqueada."))?;
            Ok((n.raw_content, n.metadata.rel_path, n.metadata.title))
        }
        "upload" => {
            conferir(&b.id, UPLOAD_ID, "id")?;
            let rows = st.memory.query("SELECT name, status FROM uploads WHERE id=? AND project_id IS NULL", &[&b.id])?;
            let row = rows.first().ok_or_else(|| ApiError::new(404, "document_not_found"))?;
            if row["status"] != json!("ready") {
                return erro(409, "O documento ainda está sendo processado ou falhou.");
            }
            let name = row["name"].as_str().unwrap_or("").to_string();
            let source = format!("upload:{}/{name}", b.id);
            let chunks = st.memory.query("SELECT c.text FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.source=? AND d.project_id IS NULL ORDER BY c.ord LIMIT 400", &[&source])?;
            let texto = chunks.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n\n");
            if texto.trim().is_empty() {
                return erro(422, "O documento não tem texto para virar cartão (PDF escaneado precisa de OCR).");
            }
            let titulo = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or(&name).to_string();
            Ok((texto, source, titulo))
        }
        _ => erro(422, "fonte: nota ou upload"),
    }
}

/// Rascunhos para você escolher; nada é salvo aqui.
pub async fn gerar(_: Admin, State(st): State<Estado>, Json(b): Json<Gerar>) -> ApiResult<Json<Value>> {
    if b.rel.chars().count() > 600 {
        return erro(422, "rel: até 600 caracteres");
    }
    let st2 = st.clone();
    let (texto, source, titulo, b) = tokio::task::spawn_blocking(move || texto_da_fonte(&st2, &b).map(|(t, s, ti)| (t, s, ti, b))).await.map_err(anyhow::Error::from)??;
    let regras = cards::from_text(&texto, &titulo);
    let mut aviso = None;
    let mut rascunhos = vec![];
    let mut usou_modelo = false;
    if b.modelo {
        match st.gateway_local.clone() {
            Some(local) => {
                let msgs = cards::model_messages(&texto, &titulo);
                match tokio::time::timeout(std::time::Duration::from_secs(MODEL_TIMEOUT_S), local.complete(msgs)).await {
                    Ok(Ok(resp)) => {
                        rascunhos = cards::parse_model(&resp);
                        usou_modelo = true;
                        if rascunhos.is_empty() {
                            aviso = Some("O modelo local não devolveu cartões legíveis; ficaram os da regra.".to_string());
                        }
                    }
                    Ok(Err(e)) => aviso = Some(format!("O modelo local falhou ({e}); ficaram os cartões da regra.")),
                    Err(_) => aviso = Some("O modelo local demorou demais; ficaram os cartões da regra.".to_string()),
                }
            }
            None => aviso = Some("Sem modelo local configurado: os cartões saíram só pelas regras.".to_string()),
        }
    }
    // os da regra completam os do modelo, sem repetir a pergunta
    let vistos: std::collections::HashSet<String> = rascunhos.iter().map(|d: &Draft| orion_core::vida::sem_acento(&d.front)).collect();
    rascunhos.extend(regras.into_iter().filter(|d| !vistos.contains(&orion_core::vida::sem_acento(&d.front))));
    rascunhos.truncate(cards::MAX_DRAFTS);
    if rascunhos.is_empty() && aviso.is_none() {
        aviso = Some("As regras não acharam pares nesta fonte. Tente com o modelo local ou escreva os cartões à mão.".to_string());
    }
    tracing::info!(target: "orion.audit", "estudo_gerar fonte={} rascunhos={} modelo_local={}", if source.starts_with("upload:") { "upload" } else { "nota" }, rascunhos.len(), usou_modelo);
    Ok(Json(json!({"source": source, "source_title": titulo, "drafts": rascunhos, "model_used": usou_modelo, "notice": aviso})))
}

#[derive(Deserialize)]
pub struct Salvar {
    #[serde(default)]
    source: String,
    #[serde(default)]
    source_title: String,
    drafts: Vec<Draft>,
}

/// Guarda os rascunhos que você marcou.
pub async fn salvar(_: Admin, State(st): State<Estado>, Json(b): Json<Salvar>) -> ApiResult<Json<Value>> {
    if b.drafts.is_empty() || b.drafts.len() > 200 || b.source.chars().count() > 400 {
        return erro(422, "escolha de 1 a 200 cartões");
    }
    let s = st.study.clone();
    let n = tokio::task::spawn_blocking(move || s.add(&b.drafts, &b.source, &b.source_title)).await.map_err(anyhow::Error::from)?.map_err(err)?;
    Ok(Json(json!({"added": n})))
}

/// Mapa de lacunas (F24.04).
pub async fn lacunas(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || -> ApiResult<Json<Value>> {
        let (visiveis, escondidas) = study_and_hidden_notes(&st)?;
        let notas: Vec<NoteInfo> = visiveis
            .into_iter()
            .map(|n| NoteInfo { rel: n.metadata.rel_path.replace('\\', "/"), title: n.metadata.title, wikilinks: n.metadata.wikilinks, tags: n.metadata.tags, chars: n.metadata.char_count })
            .collect();
        let fontes = st.study.sources().map_err(err)?;
        Ok(Json(gaps::analyze(&notas, &escondidas, &fontes)))
    })
    .await
    .map_err(anyhow::Error::from)?
}

#[derive(Deserialize)]
pub struct TutorReq {
    sessao_id: String,
    /// O que veio depois de `/tutor`: nota, tema, `sair` ou vazio (estado).
    #[serde(default)]
    pedido: String,
}

/// `/tutor <nota ou tema>` liga o modo nesta conversa; `/tutor sair` desliga.
pub async fn tutor_cmd(_: Admin, State(st): State<Estado>, Json(b): Json<TutorReq>) -> ApiResult<Json<Value>> {
    conferir(&b.sessao_id, SESSAO_ID, "sessao_id")?;
    if b.pedido.chars().count() > 300 {
        return erro(422, "pedido: até 300 caracteres");
    }
    tokio::task::spawn_blocking(move || -> ApiResult<Json<Value>> {
        let s = st.study.clone();
        let atual = s.tutor_get(&b.sessao_id);
        let texto = match tutor::parse_command(&b.pedido) {
            Command::Status => match atual {
                Some(t) => format!("Modo tutor ligado nesta conversa: «{}». Para sair, /tutor sair.", t.label()),
                None => "Modo tutor desligado. Use /tutor <nota ou tema>, por exemplo /tutor Redes.".into(),
            },
            Command::Stop => {
                s.tutor_set(&b.sessao_id, None).map_err(err)?;
                tracing::info!(target: "orion.audit", "estudo_tutor desligado");
                match atual {
                    Some(t) => format!("Modo tutor encerrado («{}»).", t.label()),
                    None => "O modo tutor já estava desligado.".into(),
                }
            }
            Command::Start(pedido) => {
                // vault indisponível não impede o tutor: vira tema
                let notas = study_notes(&st).unwrap_or_default();
                let alvo = match find_note(&notas, &pedido) {
                    Some(n) => Target::Note { rel: n.metadata.rel_path.replace('\\', "/"), title: n.metadata.title.clone() },
                    None => Target::Topic { topic: pedido.clone() },
                };
                s.tutor_set(&b.sessao_id, Some(&alvo)).map_err(err)?;
                tracing::info!(target: "orion.audit", "estudo_tutor ligado tipo={}", if matches!(alvo, Target::Note { .. }) { "nota" } else { "tema" });
                match &alvo {
                    Target::Note { title, rel } => format!("Modo tutor ligado com a nota «{title}» ({rel}). Escreva \"pode começar\" e eu faço a primeira pergunta. Para sair, /tutor sair."),
                    Target::Topic { topic } => format!("Não achei uma nota com esse nome; o tutor vai usar o tema «{topic}». Escreva \"pode começar\" e eu faço a primeira pergunta. Para sair, /tutor sair."),
                }
            }
        };
        Ok(Json(json!({"text": texto, "target": s.tutor_get(&b.sessao_id)})))
    })
    .await
    .map_err(anyhow::Error::from)?
}

/// A nota do tutor desta conversa, como dado, para o turno do chat. `None` sem modo tutor ou sem a nota.
pub fn tutor_external(st: &Estado, sessao: &str) -> Option<orion_core::extensions::context::ExternalData> {
    let Target::Note { rel, .. } = st.study.tutor_get(sessao)? else { return None };
    let n = read_note(st, &rel)?;
    Some(tutor::note_data(&rel, &n.body_content))
}
