//! Automelhoria (F26.01 e F26.03, ADR 0010): a fila de sugestões e a pausa obrigatória, para a página da
//! janela. Toda rota exige login. Ligar é pedido seu (REGRAS.md: opt-in não liga sozinho); a fila só
//! propõe (REGRAS.md: auto-modificação do código exige aprovação explícita).

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, Query, State};
use axum::Json;
use orion_core::self_improve::queue::Filter;
use orion_core::self_improve::{Category, Status};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, Default)]
pub struct Consulta {
    /// `open` (abertas), `watching` (em observação) ou `closed` (resolvidas, descartadas e feitas).
    #[serde(default)]
    pub lista: String,
    /// Categoria (`correction`, `security`...); vazia = todas.
    #[serde(default)]
    pub categoria: String,
    #[serde(default)]
    pub en: bool,
}

fn estados(lista: &str) -> Vec<Status> {
    match lista {
        "watching" => vec![Status::Watching],
        "closed" => vec![Status::Resolved, Status::Dismissed, Status::Done],
        _ => vec![Status::Open, Status::Claimed],
    }
}

/// Estado da automelhoria e a lista pedida.
pub async fn listar(_: Admin, State(st): State<Estado>, Query(q): Query<Consulta>) -> ApiResult<Json<Value>> {
    let a = st.automelhoria.clone();
    let prs = st.automelhoria_prs.clone();
    let r = tokio::task::spawn_blocking(move || {
        let filtro = Filter { statuses: estados(&q.lista), categories: Category::parse(&q.categoria).into_iter().collect(), min_confidence: None, limit: Some(300) };
        json!({"status": a.status(q.en), "items": a.queue.list(&filtro), "prs": prs.status()})
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(Json(r))
}

pub async fn item(_: Admin, State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let a = st.automelhoria.clone();
    let r = tokio::task::spawn_blocking(move || a.queue.get(id).map(|i| (i, a.queue.reverify(id).ok()))).await.map_err(anyhow::Error::from)?;
    match r {
        Some((i, v)) => Ok(Json(json!({"item": i, "verification": v}))),
        None => erro(404, "Essa sugestão não existe mais."),
    }
}

#[derive(Deserialize)]
pub struct Ligar {
    on: bool,
}

pub async fn ligar(_: Admin, State(st): State<Estado>, Json(b): Json<Ligar>) -> ApiResult<Json<Value>> {
    let a = st.automelhoria.clone();
    tokio::task::spawn_blocking(move || a.set_enabled(b.on)).await.map_err(anyhow::Error::from)?;
    tracing::info!(target: "orion.audit", "automelhoria_{}", if b.on { "ligada" } else { "desligada" });
    Ok(Json(json!({"ok": true})))
}

/// F26.02: liga ou desliga "Abrir PRs" (pedido seu, pela tela com login). O Orion nunca faz merge.
pub async fn prs(_: Admin, State(st): State<Estado>, Json(b): Json<Ligar>) -> ApiResult<Json<Value>> {
    let a = st.automelhoria_prs.clone();
    tokio::task::spawn_blocking(move || a.set_ligada(b.on)).await.map_err(anyhow::Error::from)?;
    tracing::info!(target: "orion.audit", "automelhoria_prs_{}", if b.on { "ligados" } else { "desligados" });
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct Repo {
    path: String,
}

pub async fn repo(_: Admin, State(st): State<Estado>, Json(b): Json<Repo>) -> ApiResult<Json<Value>> {
    if b.path.trim().is_empty() || b.path.len() > 4096 {
        return erro(422, "Informe a pasta do repositório do Orion.");
    }
    let a = st.automelhoria.clone();
    match tokio::task::spawn_blocking(move || a.set_repo(&b.path)).await.map_err(anyhow::Error::from)? {
        Ok(()) => Ok(Json(json!({"ok": true}))),
        Err(e) => erro(422, e),
    }
}

#[derive(Deserialize, Default)]
pub struct Pausar {
    /// Minutos; sem valor, até você retomar.
    #[serde(default)]
    minutos: Option<u32>,
}

pub async fn pausar(_: Admin, State(st): State<Estado>, Json(b): Json<Pausar>) -> ApiResult<Json<Value>> {
    let ate = b.minutos.filter(|m| *m > 0).map(|m| st.memory.now() + f64::from(m.min(7 * 24 * 60)) * 60.0);
    st.automelhoria.pause.pause_now(ate);
    tracing::info!(target: "orion.audit", "automelhoria_pausada");
    Ok(Json(json!({"ok": true})))
}

pub async fn retomar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.automelhoria.pause.resume();
    Ok(Json(json!({"ok": true})))
}

pub async fn varrer(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.automelhoria.request_scan();
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize, Default)]
pub struct Motivo {
    #[serde(default)]
    motivo: String,
}

pub async fn descartar(_: Admin, State(st): State<Estado>, Path(id): Path<i64>, Json(b): Json<Motivo>) -> ApiResult<Json<Value>> {
    match st.automelhoria.queue.dismiss(id, &b.motivo) {
        Ok(i) => Ok(Json(json!({"item": i}))),
        Err(e) => erro(409, e),
    }
}

pub async fn reabrir(_: Admin, State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    match st.automelhoria.queue.reopen(id) {
        Ok(i) => Ok(Json(json!({"item": i}))),
        Err(e) => erro(409, e),
    }
}
