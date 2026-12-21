//! Catálogo curado de servidores MCP (F19.05): Configurações › Conectores e Extensões.
//!
//! - `GET /mcp/catalogo` → os conectores, cada um com `adicionado` e o estado da conexão.
//! - `POST /mcp/catalogo/:id {campos}` → grava o segredo no cofre do SO, cria a conexão revisada com as
//!   classes de risco do catálogo, sobe e atualiza as ferramentas. O segredo nunca volta na resposta.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, State};
use axum::Json;
use orion_core::extensions::conectores::{catalogo, conector};
use orion_core::extensions::host::parse_config;
use orion_core::extensions::plugins::perr;
use serde_json::{json, Value};

type Corpo = Json<Value>;

pub async fn catalogo_listar(_: Admin, State(st): State<Estado>) -> ApiResult<Corpo> {
    let host = st.extensions.as_ref().map(|m| m.host.clone());
    let lista: Vec<Value> = catalogo()
        .iter()
        .map(|c| {
            let mut v = c.publico();
            let conexao = host.as_ref().and_then(|h| h.get(c.id));
            v["adicionado"] = json!(conexao.is_some());
            v["estado"] = json!(conexao.map(|c| c.state()));
            v
        })
        .collect();
    Ok(Json(json!(lista)))
}

pub async fn catalogo_adicionar(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(b): Corpo) -> ApiResult<Corpo> {
    let c = conector(&id).ok_or_else(|| ApiError::new(404, "conector desconhecido"))?;
    let (cfg, segredos) = c.conexao(&b["campos"]).map_err(|m| ApiError::new(422, m))?;
    let cfg = parse_config(&cfg).map_err(|_| ApiError::new(422, "connection_config_invalid"))?;
    let m = st.extensions.clone().ok_or_else(|| ApiError::new(503, "extensions_unavailable"))?;
    let _g = m.lock.lock().await;
    if m.host.contains(cfg.id()) || m.host.len() >= 32 {
        return Err(perr("connection_id_conflict").into());
    }
    let gravou = tokio::task::spawn_blocking(move || segredos.iter().try_for_each(|(nome, valor)| orion_ai::secrets::set_secret(nome, valor)))
        .await
        .map_err(|e| ApiError::from(anyhow::anyhow!(e)))?;
    if gravou.is_err() {
        return erro(503, "credential_store_unavailable");
    }
    m.save_connection(&cfg)?;
    let conexao = m.host.connection(cfg);
    m.host.insert(conexao.clone());
    conexao.start().await;
    let _ = m.catalog.refresh().await;
    let ferramentas = m.catalog.de(&id).len();
    tracing::info!(target: "orion.audit", "mcp_catalogo_adicionado conector={id} estado={}", conexao.state());
    Ok(Json(json!({"id": id, "state": conexao.state(), "error": conexao.error(), "ferramentas": ferramentas})))
}
