//! MCP Apps (F19.04): a janela busca a interface de uma ferramenta MCP pelo id e repassa o que ela
//! pede. Cada pedido passa por `orion_mcp::apps::interpretar` e, se chama ferramenta, pela política
//! com a classe de risco que você deu (REGRAS.md: MCP: a classe de risco é do mcp.json, não do
//! servidor). A interface só roda ferramenta de leitura do mesmo servidor; o resto volta como erro e
//! você pede pelo chat, onde há cartão de aprovação.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, State};
use axum::Json;
use orion_core::mcp_apps::{Instancia, Origem};
use orion_mcp::apps::{interpretar, resposta_inicializar, ErroRpc, Pedido, MODO_NO_CHAT, MODO_TELA_CHEIA, RECUSADO};
use orion_policy::{Action, Context, Risk, ToolCall};
use serde_json::{json, Map, Value};
use std::sync::Arc;

type Corpo = Json<Value>;

fn instancia(st: &Estado, id: &str) -> ApiResult<Arc<Instancia>> {
    conferir(id, r"^[a-f0-9]{32}$", "id")?;
    orion_core::mcp_apps::obter(&st.memory, id).ok_or_else(|| ApiError::new(404, "A interface não está mais disponível. Peça a ferramenta de novo."))
}

/// `GET /mcp/apps/:id`: documento isolado, argumentos e resultado.
pub async fn app_obter(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Corpo> {
    Ok(Json(instancia(&st, &id)?.publico()))
}

fn recusa(m: impl Into<String>) -> Value {
    json!({"error": {"code": RECUSADO, "message": m.into()}})
}

/// `POST /mcp/apps/:id/rpc {method, params, en?, cheia?}` → `{result}`, `{error}` ou `{result, acao}` (a
/// janela põe o rascunho no campo de mensagem ou mostra o link ou o pedido de tela cheia para você decidir).
pub async fn app_rpc(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(b): Corpo) -> ApiResult<Corpo> {
    let inst = instancia(&st, &id)?;
    let method = b["method"].as_str().unwrap_or("");
    let cheia = b["cheia"].as_bool().unwrap_or(false);
    let pedido = match interpretar(method, &b["params"]) {
        Ok(p) => p,
        Err(e) => return Ok(Json(json!({"error": e.json()}))),
    };
    tracing::info!(target: "orion.audit", "mcp_app_pedido servidor={} ferramenta={} metodo={method}", inst.origem.rotulo(), inst.ferramenta);
    Ok(Json(match pedido {
        Pedido::Inicializar => json!({"result": resposta_inicializar(&inst.ferramenta, b["en"].as_bool().unwrap_or(false), cheia)}),
        Pedido::Ping => json!({"result": {}}),
        // a resposta diz o modo de agora; a troca para tela cheia espera o clique e chega por notificação
        Pedido::ModoExibicao { tela_cheia } => json!({"result": {"mode": if cheia { MODO_TELA_CHEIA } else { MODO_NO_CHAT }}, "acao": if tela_cheia != cheia { json!({"tipo": "modo", "cheia": tela_cheia}) } else { Value::Null }}),
        Pedido::Rascunho { texto } => json!({"result": {}, "acao": {"tipo": "rascunho", "texto": texto}}),
        Pedido::AbrirLink { url } => json!({"result": {}, "acao": {"tipo": "link", "url": url}}),
        Pedido::LerRecurso { uri } => match ler(&st, &inst, &uri).await {
            Ok(r) => json!({"result": r}),
            Err(e) => recusa(e),
        },
        Pedido::Ferramenta { nome, argumentos } => match chamar(&st, &inst, &nome, argumentos).await {
            Ok(r) => json!({"result": r}),
            Err(e) => json!({"error": e.json()}),
        },
    }))
}

async fn ler(st: &Estado, inst: &Instancia, uri: &str) -> Result<Value, String> {
    if st.modos.panico() {
        return Err("modo pânico ativo".into());
    }
    match &inst.origem {
        Origem::McpJson { servidor } => st.mcp.as_ref().ok_or("servidores MCP desligados")?.ler_ui(servidor, uri).await,
        Origem::Conexao { id } => {
            let c = st.extensions.as_ref().ok_or("extensões desligadas")?.host.get(id).ok_or("conexão desconhecida")?;
            let cliente = c.client().ok_or("a conexão não está ativa")?;
            let contents = tokio::time::timeout(std::time::Duration::from_secs(20), cliente.read_resource_contents(uri)).await.map_err(|_| "tempo esgotado".to_string())?.map_err(|e| e.to_string())?;
            orion_core::mcp_client::conteudos_para_app(contents)
        }
    }
}

fn erro_rpc(m: impl Into<String>) -> ErroRpc {
    ErroRpc { code: RECUSADO, message: m.into() }
}

/// Chamada pedida pela interface: mesmo servidor, visível ao app, classe de leitura e política deixando
/// passar sem confirmação. Pedido que precisaria de cartão é negado (e o cartão, se nasceu, é desfeito).
async fn chamar(st: &Estado, inst: &Instancia, remota: &str, args: Map<String, Value>) -> Result<Value, ErroRpc> {
    if st.modos.panico() {
        return Err(erro_rpc("modo pânico ativo"));
    }
    let exposta = match &inst.origem {
        Origem::McpJson { servidor } => st.mcp.as_ref().ok_or_else(|| erro_rpc("servidores MCP desligados"))?.nome_para_app(servidor, remota).map_err(erro_rpc)?,
        Origem::Conexao { id } => st.extensions.as_ref().ok_or_else(|| erro_rpc("extensões desligadas"))?.catalog.nome_para_app(id, remota).map_err(erro_rpc)?.0,
    };
    if !st.policy.tool_enabled(&exposta) {
        return Err(erro_rpc("ferramenta desligada"));
    }
    let leitura = st.policy.spec(&exposta).is_some_and(|s| s.risk == Some(Risk::Read));
    let chamada = ToolCall::new(exposta.clone(), Value::Object(args.clone()));
    let d = st.policy.evaluate(&chamada, &Context::new(format!("mcp-app:{}", inst.id)));
    if let (Action::Confirm, Some(aid)) = (d.action, d.approval_id.as_ref()) {
        let _ = st.policy.approvals.decide(aid, false, "interface de MCP App", "sistema");
    }
    if d.action != Action::Allow || !leitura {
        return Err(erro_rpc(if leitura { format!("negado pela política: {}", d.reason) } else { "pela interface só rodam ferramentas de leitura; peça esta pelo chat, que mostra o cartão de aprovação".to_string() }));
    }
    match &inst.origem {
        Origem::McpJson { .. } => st.mcp.as_ref().ok_or_else(|| erro_rpc("servidores MCP desligados"))?.chamar_pelo_app(&exposta, args).await.map_err(erro_rpc),
        Origem::Conexao { id } => {
            let (_, conn) = st.extensions.as_ref().ok_or_else(|| erro_rpc("extensões desligadas"))?.catalog.nome_para_app(id, remota).map_err(erro_rpc)?;
            let r = conn.call(remota, args).await.map_err(|e| erro_rpc(format!("servidor MCP '{id}': {}", e.code)))?;
            Ok(orion_mcp::apps::resultado_para_app(&r.content, r.structured.as_ref(), r.is_error, &r.meta))
        }
    }
}
