//! Catálogo curado de servidores MCP (F19.05): Configurações › Conectores e Extensões.
//!
//! - `GET /mcp/catalogo` → os conectores, cada um com `adicionado` e o estado da conexão.
//! - `POST /mcp/catalogo/:id {campos}` → grava o segredo no cofre do SO, cria a conexão revisada com as
//!   classes de risco do catálogo, sobe e atualiza as ferramentas. O segredo nunca volta na resposta.
//! - `POST /mcp/catalogo/:id/oauth {campos}` → login OAuth (Slack, Notion): cria ou reaproveita a conta,
//!   guarda o app seu (Slack) no cofre, abre um ouvinte temporário só em `127.0.0.1` para o retorno do
//!   navegador e devolve a página de login, que a janela abre no navegador do sistema. Quando o login
//!   termina, a conexão revisada entra sozinha com a conta; o ouvinte fecha no fim ou em 3 minutos.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, State};
use axum::Json;
use orion_core::extensions::conectores::{catalogo, conector};
use orion_core::extensions::host::parse_config;
use orion_core::extensions::plugins::perr;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type Corpo = Json<Value>;

/// Quanto o ouvinte do retorno espera o login no navegador (o fluxo da conta vence em 180 s).
const PRAZO_LOGIN: Duration = Duration::from_secs(185);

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

pub async fn catalogo_oauth(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(b): Corpo) -> ApiResult<Corpo> {
    let c = conector(&id).filter(|c| c.oauth()).ok_or_else(|| ApiError::new(404, "conector desconhecido"))?;
    orion_ai::rede::exigir_online(&format!("o login do {}", c.nome)).map_err(|e| ApiError::new(503, e.to_string()))?; // F27.02
    let app = c.app_proprio(&b["campos"]).map_err(|m| ApiError::new(422, m))?;
    let contas = st.accounts.clone().ok_or_else(|| ApiError::new(503, "accounts_unavailable"))?;
    let m = st.extensions.clone().ok_or_else(|| ApiError::new(503, "extensions_unavailable"))?;
    {
        let _g = m.lock.lock().await;
        if m.host.contains(c.id) || m.host.len() >= 32 {
            return Err(perr("connection_id_conflict").into());
        }
    }
    let conta = contas.criar_catalogo(c.nome, c.url, &c.escopos())?;
    let conta_id = conta["id"].as_str().unwrap_or("").to_string();
    if let Some(app) = &app {
        contas.definir_app(&conta_id, &app.client_id, app.client_secret.as_deref()).await?;
    }
    let (ouvintes, porta) = ouvir(c.porta_retorno()).await.map_err(|_| ApiError::new(409, "A porta do retorno do login está ocupada; feche o outro login e tente de novo."))?;
    // porta fixa vai cadastrada no fornecedor como `localhost`; porta livre usa o IP
    let host = if c.porta_retorno() == 0 { "127.0.0.1" } else { "localhost" };
    let r = contas.autorizar(&conta_id, &format!("http://{host}:{porta}/accounts/callback/{conta_id}")).await?;
    let url = r["authorization_url"].as_str().unwrap_or("").to_string();
    if !c.login_permitido(&url) {
        let _ = contas.revogar(&conta_id, true).await;
        tracing::warn!(target: "orion.audit", "mcp_catalogo_oauth_recusado conector={id} motivo=login_inesperado");
        return Err(ApiError::new(502, format!("O {} não devolveu uma página de login válida. Confira o app e tente de novo.", c.nome)));
    }
    tracing::info!(target: "orion.audit", "mcp_catalogo_oauth_iniciado conector={id}");
    tokio::spawn(concluir(m, contas, c, conta_id, ouvintes));
    Ok(Json(json!({"id": id, "authorization_url": url})))
}

/// Ouvintes temporários só no loopback: `127.0.0.1` sempre e `[::1]` quando houver (o navegador pode
/// resolver `localhost` para o IPv6). Porta 0 = livre.
async fn ouvir(porta: u16) -> std::io::Result<(Vec<TcpListener>, u16)> {
    let v4 = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, porta)).await?;
    let p = v4.local_addr()?.port();
    let mut v = vec![v4];
    if porta != 0 {
        if let Ok(v6) = TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, p)).await {
            v.push(v6);
        }
    }
    Ok((v, p))
}

/// Espera o retorno do navegador, entrega o código à conta e, autorizada, cria a conexão revisada.
async fn concluir(m: Arc<orion_core::extensions::manager::PluginManager>, contas: Arc<orion_core::accounts::Accounts>, c: &'static orion_core::extensions::conectores::Conector, conta: String, ouvintes: Vec<TcpListener>) {
    let inicio = tokio::time::Instant::now();
    let recebido = tokio::time::timeout(PRAZO_LOGIN, retorno(&contas, &conta, ouvintes)).await.unwrap_or(false);
    if !recebido {
        let _ = contas.revogar(&conta, true).await;
        tracing::info!(target: "orion.audit", "mcp_catalogo_oauth_fim conector={} resultado=sem_retorno", c.id);
        return;
    }
    // a troca do código pelo token acontece no fluxo da conta; espera o estado final
    let autorizada = loop {
        match contas.row(&conta).ok().and_then(|r| r["state"].as_str().map(String::from)).as_deref() {
            Some("authorized") => break true,
            Some("authorizing") if inicio.elapsed() < PRAZO_LOGIN + Duration::from_secs(30) => tokio::time::sleep(Duration::from_millis(300)).await,
            _ => break false,
        }
    };
    if !autorizada {
        tracing::info!(target: "orion.audit", "mcp_catalogo_oauth_fim conector={} resultado=nao_autorizada", c.id);
        return;
    }
    let Ok(cfg) = parse_config(&c.conexao_oauth(&conta)) else { return };
    let _g = m.lock.lock().await;
    if m.host.contains(cfg.id()) || m.host.len() >= 32 {
        return;
    }
    if m.save_connection(&cfg).is_err() {
        return;
    }
    let conexao = m.host.connection(cfg);
    m.host.insert(conexao.clone());
    conexao.start().await;
    let _ = m.catalog.refresh().await;
    tracing::info!(target: "orion.audit", "mcp_catalogo_adicionado conector={} via=oauth estado={}", c.id, conexao.state());
}

/// Atende os pedidos do navegador até chegar o retorno desta conta. `true` quando a conta aceitou o código.
async fn retorno(contas: &orion_core::accounts::Accounts, conta: &str, ouvintes: Vec<TcpListener>) -> bool {
    /// Prazo vencido ou retorno recebido: os ouvintes fecham junto (a porta não fica aberta).
    struct Abortar(Vec<tokio::task::JoinHandle<()>>);
    impl Drop for Abortar {
        fn drop(&mut self) {
            self.0.iter().for_each(|t| t.abort());
        }
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let _tarefas = Abortar(ouvintes
        .into_iter()
        .map(|o| {
            let tx = tx.clone();
            tokio::spawn(async move {
                while let Ok((s, _)) = o.accept().await {
                    if tx.send(s).await.is_err() {
                        break;
                    }
                }
            })
        })
        .collect());
    drop(tx);
    let caminho = format!("/accounts/callback/{conta}");
    let mut fim = false;
    while let Some(mut s) = rx.recv().await {
        let mut buf = vec![0u8; 8192];
        // pré-conexão do navegador (não manda nada) não derruba a espera
        let n = match tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => continue,
        };
        let pedido = String::from_utf8_lossy(&buf[..n]);
        let alvo = pedido.lines().next().and_then(|l| l.strip_prefix("GET ")).and_then(|l| l.split_once(' ').map(|p| p.0)).unwrap_or("");
        let Ok(u) = url::Url::parse(&format!("http://127.0.0.1{alvo}")) else { continue };
        let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
        let (texto, ok) = if u.path() != caminho {
            ("Pedido recusado.", false)
        } else if q.contains_key("error") {
            fim = true;
            ("Login cancelado. Volte ao Orion para tentar de novo.", false)
        } else {
            match contas.callback(conta, q.get("code").map(String::as_str).unwrap_or(""), q.get("state").map(String::as_str).unwrap_or(""), q.get("iss").map(String::as_str)) {
                Ok(()) => ("Autorização recebida. Pode fechar esta aba e voltar ao Orion.", true),
                Err(_) => ("Pedido recusado.", false),
            }
        };
        let resposta = format!(
            "HTTP/1.1 {}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            if ok { "200 OK" } else { "400 Bad Request" },
            texto.len(),
            texto
        );
        // aba fechada antes da resposta não invalida o código recebido
        let _ = s.write_all(resposta.as_bytes()).await;
        if ok || fim {
            return ok;
        }
    }
    false
}
