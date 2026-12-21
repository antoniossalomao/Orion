//! Página Web (F21.02 a F21.04): pesquisa profunda, painel ao vivo do navegador guiado e monitores de
//! páginas. Todas as rotas exigem login (REGRAS.md: toda rota da API exige login) e as que saem para a
//! internet só valem com as Ferramentas da web ligadas, fora do pânico.
//!
//! - `GET /web?ao_vivo=1` → `{ligada, panico, pesquisas, painel:{tela,passos,notas}, monitores}`; com `ao_vivo`,
//!   tira uma captura nova do navegador guiado (se ele estiver aberto).
//! - `POST /web/pesquisas {tema, profundidade}` → a pesquisa criada; `GET /web/pesquisas/:id` → com o dossiê;
//!   `POST /web/pesquisas/:id/cancelar`.
//! - `POST /web/notas/limpar`; `GET /web/notas` → `{markdown}`.
//! - `POST /web/monitores {url, nome, intervalo_min, trecho}`; `DELETE /web/monitores/:id`;
//!   `POST /web/monitores/:id/verificar`; `POST /web/monitores/:id/ligar {on}`.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

fn web_ligada(st: &Estado) -> bool {
    st.tool_permissions.lock().web_tools
}

/// Pode sair para a internet agora? Web ligada, sem pânico.
fn pode_sair(st: &Estado) -> ApiResult<()> {
    if !web_ligada(st) {
        return erro(409, "ligue as Ferramentas da web em Configurações");
    }
    if st.modos.panico() {
        return erro(409, "o modo pânico está ligado: nada sai para a internet");
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct EstadoQ {
    #[serde(default)]
    ao_vivo: Option<String>,
}

pub async fn estado(_: Admin, State(st): State<Estado>, Query(q): Query<EstadoQ>) -> ApiResult<Json<Value>> {
    let ao_vivo = matches!(q.ao_vivo.as_deref(), Some("1" | "true"));
    let painel = orion_core::painel_web::global().estado(ao_vivo).await;
    Ok(Json(json!({
        "ligada": web_ligada(&st),
        "panico": st.modos.panico(),
        "pesquisas": st.pesquisa_profunda.listar(),
        "painel": painel,
        "monitores": st.monitores_web.listar(),
    })))
}

#[derive(Deserialize)]
pub struct NovaPesquisa {
    tema: String,
    #[serde(default)]
    profundidade: String,
}

pub async fn pesquisa_nova(_: Admin, State(st): State<Estado>, Json(p): Json<NovaPesquisa>) -> ApiResult<Json<Value>> {
    pode_sair(&st)?;
    let r = st.pesquisa_profunda.iniciar(&p.tema, &p.profundidade).map_err(|e| ApiError::new(422, e))?;
    tracing::info!(target: "orion.audit", "pesquisa_profunda id={} orcamento={}", r.id, r.orcamento);
    Ok(Json(r.json(false)))
}

pub async fn pesquisa_ver(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    st.pesquisa_profunda.obter(&id).map(Json).ok_or_else(|| ApiError::new(404, "pesquisa não encontrada"))
}

pub async fn pesquisa_cancelar(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    st.pesquisa_profunda.cancelar(&id).map_err(|e| ApiError::new(404, e))?;
    Ok(Json(json!({"ok": true})))
}

pub async fn notas_limpar(_: Admin) -> ApiResult<Json<Value>> {
    orion_core::painel_web::global().limpar_notas();
    Ok(Json(json!({"ok": true})))
}

pub async fn notas_markdown(_: Admin) -> ApiResult<Json<Value>> {
    Ok(Json(json!({"markdown": orion_core::painel_web::global().notas_markdown()})))
}

#[derive(Deserialize)]
pub struct NovoMonitor {
    url: String,
    #[serde(default)]
    nome: String,
    #[serde(default)]
    intervalo_min: Option<u32>,
    #[serde(default)]
    trecho: String,
}

/// Criar pela janela é pedido seu: o endereço é o que você digitou.
pub async fn monitor_novo(_: Admin, State(st): State<Estado>, Json(m): Json<NovoMonitor>) -> ApiResult<Json<Value>> {
    pode_sair(&st)?;
    let v = st.monitores_web.criar(&m.url, &m.nome, m.intervalo_min.unwrap_or(360), &m.trecho).await.map_err(|e| ApiError::new(422, e))?;
    tracing::info!(target: "orion.audit", "monitor_web criado id={}", v["id"].as_str().unwrap_or(""));
    Ok(Json(v))
}

pub async fn monitor_remover(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    st.monitores_web.remover(&id).map_err(|e| ApiError::new(404, e))?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct Ligar {
    on: bool,
}

pub async fn monitor_ligar(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(l): Json<Ligar>) -> ApiResult<Json<Value>> {
    st.monitores_web.ligar(&id, l.on).map(Json).map_err(|e| ApiError::new(404, e))
}

/// "Verificar agora": a mudança também vira aviso, como no laço.
pub async fn monitor_verificar(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    pode_sair(&st)?;
    let ev = st.monitores_web.verificar(&id).await.map_err(|e| ApiError::new(404, e))?;
    if let Some(e) = &ev {
        let _ = st.ops.notify("monitor", &e.texto(), Some(&e.marca(st.memory.now())), false);
    }
    Ok(Json(json!({"mudou": matches!(ev, Some(orion_core::monitores_web::Evento::Mudou { .. })), "aviso": ev.map(|e| e.texto())})))
}
