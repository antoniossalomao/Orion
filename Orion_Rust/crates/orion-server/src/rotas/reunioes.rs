//! F20.06: reuniões. Só a janela chama estas rotas, por clique seu; o modelo não as alcança e não existe
//! ferramenta de gravar reunião (REGRAS.md: captura contínua exige aprovação; tela e imagem só saem do
//! computador com aval). Gravar pede `consentimento: true`, que a janela só manda depois do seu clique, e
//! não começa no pânico. A ata no computador não tira nada dele; "com a nuvem" manda a transcrição ao
//! modelo (e, sem Whisper local, o áudio ao provedor de transcrição), e também não roda no pânico.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

/// `GET /reunioes` → estado da detecção, da gravação e da ata, e o que dá para usar na ata.
pub async fn estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let mut v = st.reunioes.estado(st.memory.now());
    let panico = st.modos.panico();
    let (local, remoto) = st.transcriber.as_ref().map(|t| (t.has_local(), t.has_remote())).unwrap_or((false, false));
    v["pode"] = json!({
        "local": local && st.gateway_local.is_some(),
        "nuvem": !panico && st.gateway.as_ref().is_some_and(|g| g.configured()) && (local || remoto),
        "transcricao_sai": !local,
        "gravar": !panico,
    });
    v["pasta"] = json!(st.reunioes.pasta().display().to_string());
    Json(v)
}

#[derive(Deserialize)]
pub struct Gravar {
    #[serde(default)]
    consentimento: bool,
}

/// `POST /reunioes/gravar {consentimento}` → começa a gravar (microfone e som do computador).
pub async fn gravar(_: Admin, State(st): State<Estado>, Json(g): Json<Gravar>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ativo: a gravação está cortada");
    }
    let (r, agora) = (st.reunioes.clone(), st.memory.now());
    match tokio::task::spawn_blocking(move || r.gravar(g.consentimento, agora)).await.map_err(anyhow::Error::from)? {
        Ok(()) => Ok(Json(st.reunioes.estado(agora))),
        Err(e) => erro(409, e),
    }
}

/// `POST /reunioes/parar` → para e guarda a gravação para a ata.
pub async fn parar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let r = st.reunioes.clone();
    match tokio::task::spawn_blocking(move || r.parar()).await.map_err(anyhow::Error::from)? {
        Ok(_) => Ok(Json(st.reunioes.estado(st.memory.now()))),
        Err(e) => erro(409, e),
    }
}

/// `POST /reunioes/dispensar` → "agora não": não pergunta de novo nesta reunião.
pub async fn dispensar(_: Admin, State(st): State<Estado>) -> Json<Value> {
    st.reunioes.dispensar();
    Json(st.reunioes.estado(st.memory.now()))
}

/// `POST /reunioes/esquecer` → tira a última gravação da janela (o arquivo fica na pasta).
pub async fn esquecer(_: Admin, State(st): State<Estado>) -> Json<Value> {
    st.reunioes.esquecer();
    Json(st.reunioes.estado(st.memory.now()))
}

#[derive(Deserialize)]
pub struct PedidoAta {
    /// `local` (nada sai do computador) ou `nuvem` (a transcrição vai ao modelo).
    onde: String,
}

/// `POST /reunioes/ata {onde}` → começa a ata em segundo plano; a janela acompanha por `GET /reunioes`.
pub async fn ata(_: Admin, State(st): State<Estado>, Json(p): Json<PedidoAta>) -> ApiResult<Json<Value>> {
    let Some(t) = st.transcriber.clone() else { return erro(409, "sem transcrição configurada: instale o Whisper local em Modelos") };
    let (modelo, remoto): (std::sync::Arc<dyn orion_core::memory::Completer>, bool) = match p.onde.as_str() {
        "local" => {
            if !t.has_local() {
                return erro(409, "sem Whisper local: instale-o em Modelos ou gere a ata com a nuvem");
            }
            match st.gateway_local.clone() {
                Some(g) => (g, false),
                None => return erro(409, "sem modelo local: instale-o em Modelos ou gere a ata com a nuvem"),
            }
        }
        "nuvem" => {
            if st.modos.panico() {
                return erro(409, "modo pânico ativo: a nuvem está cortada");
            }
            match st.gateway.clone().filter(|g| g.configured()) {
                Some(g) => (g as std::sync::Arc<dyn orion_core::memory::Completer>, true),
                None => return erro(409, "sem modelo da nuvem configurado"),
            }
        }
        _ => return erro(422, "onde: use local ou nuvem"),
    };
    // confere antes de responder: sem gravação ou já gerando, a janela fica sabendo na hora
    if st.reunioes.estado(0.0)["gravada"].is_null() {
        return erro(409, "não há gravação para gerar a ata");
    }
    let r = st.reunioes.clone();
    tokio::spawn(async move {
        if let Err(e) = orion_core::reunioes::gerar_ata(&r, &t, remoto, modelo.as_ref()).await {
            tracing::warn!("ata da reunião: {e}");
        }
    });
    Ok(Json(json!({"ok": true})))
}
