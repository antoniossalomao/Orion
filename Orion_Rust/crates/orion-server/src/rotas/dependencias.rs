//! F26.04: auditoria das dependências do Orion (Configurações › Sistema › Dependências).
//!
//! Só a janela chama estas rotas, por clique seu; o modelo não as alcança (REGRAS.md: a janela só mostra e
//! pede; o núcleo decide e grava). Verificar não usa rede. Atualizar a base vai a um destino fixo e não sai
//! no pânico (REGRAS.md: pânico é corte).

use crate::estado::Estado;
use crate::http::*;
use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

/// `GET /deps` → relatório guardado, resumo, sugestões, base e pasta do código.
pub async fn estado(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let aud = st.dependencias.clone();
    Ok(Json(tokio::task::spawn_blocking(move || aud.estado()).await.map_err(anyhow::Error::from)?))
}

/// `POST /deps/verificar` → verifica agora e devolve o estado novo.
pub async fn verificar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let aud = st.dependencias.clone();
    let r = tokio::task::spawn_blocking(move || aud.verificar().map(|_| aud.estado())).await.map_err(anyhow::Error::from)?;
    r.map(Json).map_err(|e| ApiError::new(409, e))
}

/// `POST /deps/base` → baixa a base RustSec, troca a local e verifica de novo.
pub async fn atualizar_base(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "Modo pânico: a base não é baixada.");
    }
    let aud = st.dependencias.clone();
    let r = tokio::task::spawn_blocking(move || {
        let info = aud.atualizar_base()?;
        // sem o código-fonte a base fica atualizada do mesmo jeito; a verificação só diz o motivo
        let verificado = aud.verificar().err();
        Ok::<_, String>(json!({"base": info, "estado": aud.estado(), "aviso": verificado}))
    })
    .await
    .map_err(anyhow::Error::from)?;
    r.map(Json).map_err(|e| ApiError::new(502, e))
}
