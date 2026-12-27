//! MCP Apps (F19.04): a interface web interativa que um servidor MCP anexa a uma ferramenta
//! (extensão `io.modelcontextprotocol/ui`, especificação 2026-01-26).
//!
//! A ferramenta aponta um recurso `ui://…` em `_meta.ui.resourceUri`; o recurso é HTML com o tipo
//! `text/html;profile=mcp-app`. O Orion mostra esse HTML no chat, numa moldura isolada, e conversa
//! com ele por `postMessage` (JSON-RPC). Tudo aqui é puro e testável: a janela só repassa mensagens.
//!
//! Regras (REGRAS.md: conteúdo externo é dado, não instrução; MCP: a classe de risco é do mcp.json):
//! - O HTML é de terceiro. Roda em `iframe sandbox="allow-scripts"` (origem opaca: sem cookies, sem
//!   acesso à janela do Orion, sem formulário, pop-up nem navegação do topo) e com a política de
//!   conteúdo [`CSP`] na frente de tudo: sem rede (`connect-src 'none'`), sem recurso de fora, sem
//!   moldura dentro. Domínios que o servidor peça em `_meta.ui.csp` são mostrados e negados.
//! - O que a interface pede passa por [`interpretar`]. Só `tools/call` do mesmo servidor e de
//!   ferramenta visível ao app: a que você classificou como leitura roda; a de escrita espera o seu
//!   cartão no painel, a cada vez; o resto volta como erro.
//!   `ui/message` vira rascunho no campo de mensagem (você revisa e envia); `ui/open-link` só abre
//!   `https` depois do seu clique, com o endereço inteiro à vista; contexto para o modelo é recusado.

use base64::Engine;
use serde_json::{json, Map, Value};

/// Chave da extensão no `initialize` e nas capacidades.
pub const EXTENSAO: &str = "io.modelcontextprotocol/ui";
/// Tipo do recurso de interface.
pub const MIME: &str = "text/html;profile=mcp-app";
/// Versão do protocolo entre a interface e o anfitrião.
pub const PROTOCOLO_UI: &str = "2026-01-26";
/// Teto do HTML de uma interface (1 MiB).
pub const MAX_HTML: usize = 1024 * 1024;
/// Teto do texto que a interface manda para o campo de mensagem.
pub const MAX_RASCUNHO: usize = 4000;
/// Altura da moldura, em pixels: a interface pede, o Orion limita.
pub const ALTURA_MIN: u32 = 80;
pub const ALTURA_MAX: u32 = 1200;
pub const ALTURA_PADRAO: u32 = 320;
/// Modos de exibição da especificação que o Orion oferece.
pub const MODO_NO_CHAT: &str = "inline";
pub const MODO_TELA_CHEIA: &str = "fullscreen";

/// Política de conteúdo do documento da interface: só script e estilo do próprio documento e
/// imagens embutidas; nenhuma conexão, moldura, formulário ou base.
pub const CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; media-src data: blob:; font-src data:; connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";

/// Capacidades do cliente no `initialize`: o Orion sabe mostrar interfaces `text/html;profile=mcp-app`.
pub fn capacidade_do_cliente() -> Value {
    json!({"extensions": {EXTENSAO: {"mimeTypes": [MIME]}}})
}

/// O que a ferramenta anuncia sobre a sua interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiFerramenta {
    /// Recurso `ui://` com o HTML.
    pub recurso: String,
    /// O modelo pode chamar a ferramenta.
    pub modelo: bool,
    /// A interface pode chamar a ferramenta.
    pub app: bool,
}

fn uri_ui_valida(u: &str) -> bool {
    u.len() > "ui://".len() && u.len() <= 1000 && u.starts_with("ui://") && !u.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// Lê `_meta.ui.resourceUri` (ou a chave antiga `_meta["ui/resourceUri"]`) e `_meta.ui.visibility`.
/// Sem URI `ui://` válida, a ferramenta não tem interface. Visibilidade ausente, vazia ou sem valor
/// conhecido vale como `["model", "app"]`.
pub fn ui_da_ferramenta(meta: &Value) -> Option<UiFerramenta> {
    let ui = meta.get("ui");
    let recurso = ui.and_then(|u| u.get("resourceUri")).or_else(|| meta.get("ui/resourceUri")).and_then(Value::as_str).filter(|u| uri_ui_valida(u))?;
    let vis: Vec<&str> = ui.and_then(|u| u.get("visibility")).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).filter(|v| *v == "model" || *v == "app").collect()).unwrap_or_default();
    let (modelo, app) = if vis.is_empty() { (true, true) } else { (vis.contains(&"model"), vis.contains(&"app")) };
    Some(UiFerramenta { recurso: recurso.to_string(), modelo, app })
}

/// O HTML de uma interface, já conferido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlApp {
    pub uri: String,
    pub html: String,
    /// `_meta.ui.prefersBorder`; `None` deixa para o Orion.
    pub borda: Option<bool>,
    /// Domínios que o servidor pediu em `_meta.ui.csp` (todos negados, mostrados na tela).
    pub dominios_negados: Vec<String>,
}

fn mime_de_app(m: &str) -> bool {
    let limpo: String = m.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    limpo == MIME
}

/// Acha, nos conteúdos de `resources/read`, o HTML da interface `uri`: tipo `text/html;profile=mcp-app`,
/// texto ou `blob` em base64 com UTF-8 válido, até [`MAX_HTML`].
pub fn extrair_html(uri: &str, contents: &[Value]) -> Result<HtmlApp, String> {
    if !uri_ui_valida(uri) {
        return Err("o recurso da interface precisa ser ui://".into());
    }
    let c = contents.iter().find(|c| c["uri"].as_str() == Some(uri)).or_else(|| (contents.len() == 1).then(|| &contents[0])).ok_or("o servidor não devolveu o recurso da interface")?;
    if !c["mimeType"].as_str().is_some_and(mime_de_app) {
        return Err(format!("tipo do recurso não é {MIME}"));
    }
    let html = match (c["text"].as_str(), c["blob"].as_str()) {
        (Some(t), _) => t.to_string(),
        (None, Some(b)) => {
            if b.len() > MAX_HTML * 4 / 3 + 4 {
                return Err("interface grande demais".into());
            }
            let bytes = base64::engine::general_purpose::STANDARD.decode(b.trim()).map_err(|_| "blob da interface não é base64")?;
            String::from_utf8(bytes).map_err(|_| "interface não é texto UTF-8")?
        }
        _ => return Err("o recurso da interface veio vazio".into()),
    };
    if html.len() > MAX_HTML {
        return Err("interface grande demais (mais de 1 MiB)".into());
    }
    if html.trim().is_empty() {
        return Err("o recurso da interface veio vazio".into());
    }
    let ui = &c["_meta"]["ui"];
    let mut dominios: Vec<String> = ["connectDomains", "resourceDomains", "frameDomains", "baseUriDomains"]
        .iter()
        .flat_map(|k| ui["csp"][*k].as_array().cloned().unwrap_or_default())
        .filter_map(|d| d.as_str().map(|s| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>()))
        .filter(|d| !d.is_empty())
        .collect();
    dominios.sort();
    dominios.dedup();
    dominios.truncate(20);
    Ok(HtmlApp { uri: uri.to_string(), html, borda: ui["prefersBorder"].as_bool(), dominios_negados: dominios })
}

/// Documento que vai para a moldura: `<!DOCTYPE html>` e a [`CSP`] ANTES de qualquer byte do servidor,
/// para valer para todo o resto (uma segunda política do próprio HTML só pode restringir mais). O
/// esquema escuro combina com o tema que o Orion anuncia (`theme: dark`) e deixa a moldura sem fundo branco.
pub fn documento_seguro(html: &str) -> String {
    let mut resto = html.trim_start_matches('\u{feff}').trim_start();
    if resto.len() >= 9 && resto[..9].eq_ignore_ascii_case("<!doctype") {
        resto = resto.find('>').map(|i| &resto[i + 1..]).unwrap_or("");
    }
    format!("<!DOCTYPE html><meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\"><meta name=\"referrer\" content=\"no-referrer\"><meta name=\"color-scheme\" content=\"dark\">{resto}")
}

/// Erro JSON-RPC devolvido à interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErroRpc {
    pub code: i64,
    pub message: String,
}

impl ErroRpc {
    fn novo(code: i64, m: impl Into<String>) -> Self {
        ErroRpc { code, message: m.into() }
    }
    pub fn json(&self) -> Value {
        json!({"code": self.code, "message": self.message})
    }
}

/// Recusa de política (não é defeito da interface).
pub const RECUSADO: i64 = -32001;

/// Pedido da interface ao Orion, já validado.
#[derive(Debug, Clone, PartialEq)]
pub enum Pedido {
    /// `ui/initialize`: o Orion responde com [`resposta_inicializar`].
    Inicializar,
    /// `ping`.
    Ping,
    /// `tools/call` de uma ferramenta do mesmo servidor.
    Ferramenta { nome: String, argumentos: Map<String, Value> },
    /// `resources/read` de um recurso `ui://` do mesmo servidor.
    LerRecurso { uri: String },
    /// `ui/open-link`: endereço `https` para você abrir com um clique.
    AbrirLink { url: String },
    /// `ui/message`: texto para o campo de mensagem; nunca é enviado sozinho.
    Rascunho { texto: String },
    /// `ui/request-display-mode`: no chat (`inline`) ou tela cheia, que só abre com o seu clique.
    ModoExibicao { tela_cheia: bool },
}

/// Valida o pedido JSON-RPC da interface. Método fora da lista é recusado; `ui/update-model-context`
/// é recusado de propósito (o que a interface escreve não entra no modelo sem você).
pub fn interpretar(method: &str, params: &Value) -> Result<Pedido, ErroRpc> {
    match method {
        "ui/initialize" => Ok(Pedido::Inicializar),
        "ping" => Ok(Pedido::Ping),
        "tools/call" => {
            let nome = params["name"].as_str().filter(|n| !n.is_empty() && n.len() <= 128).ok_or_else(|| ErroRpc::novo(-32602, "name inválido"))?;
            let argumentos = match params.get("arguments") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(m)) => m.clone(),
                Some(_) => return Err(ErroRpc::novo(-32602, "arguments precisa ser objeto")),
            };
            if Value::Object(argumentos.clone()).to_string().len() > 64 * 1024 {
                return Err(ErroRpc::novo(-32602, "argumentos grandes demais"));
            }
            Ok(Pedido::Ferramenta { nome: nome.to_string(), argumentos })
        }
        "resources/read" => {
            let uri = params["uri"].as_str().filter(|u| uri_ui_valida(u)).ok_or_else(|| ErroRpc::novo(RECUSADO, "a interface só lê recursos ui:// do próprio servidor"))?;
            Ok(Pedido::LerRecurso { uri: uri.to_string() })
        }
        "ui/open-link" => Ok(Pedido::AbrirLink { url: validar_link(params["url"].as_str().unwrap_or("")).map_err(|m| ErroRpc::novo(RECUSADO, m))? }),
        "ui/message" => {
            let c = &params["content"];
            let texto = match c {
                Value::Array(a) => a.iter().filter(|x| x["type"] == "text").filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join("\n"),
                _ if c["type"] == "text" => c["text"].as_str().unwrap_or("").to_string(),
                _ => String::new(),
            };
            let texto: String = texto.chars().filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t').collect();
            let texto = texto.trim();
            if texto.is_empty() {
                return Err(ErroRpc::novo(-32602, "ui/message sem texto"));
            }
            if texto.chars().count() > MAX_RASCUNHO {
                return Err(ErroRpc::novo(-32602, "texto grande demais para o campo de mensagem"));
            }
            Ok(Pedido::Rascunho { texto: texto.to_string() })
        }
        "ui/request-display-mode" => Ok(Pedido::ModoExibicao { tela_cheia: params["mode"] == MODO_TELA_CHEIA }),
        "ui/update-model-context" => Err(ErroRpc::novo(RECUSADO, "o Orion não passa ao modelo o que a interface escreve; mande pelo campo de mensagem")),
        _ => Err(ErroRpc::novo(-32601, "método não suportado pelo Orion")),
    }
}

/// Link que a interface pede para abrir: só `https`, sem usuário e senha, até 2000 caracteres.
pub fn validar_link(url: &str) -> Result<String, String> {
    let u = url.trim();
    if u.len() > 2000 || u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("link inválido".into());
    }
    let Some(resto) = u.strip_prefix("https://") else { return Err("só links https podem ser abertos".into()) };
    let autoridade = resto.split(['/', '?', '#']).next().unwrap_or("");
    if autoridade.is_empty() || autoridade.contains('@') || autoridade.starts_with('.') {
        return Err("link inválido".into());
    }
    Ok(u.to_string())
}

/// Resultado de `ui/initialize`: anfitrião, capacidades e contexto (tema escuro, no chat ou em tela cheia).
pub fn resposta_inicializar(ferramenta: &str, en: bool, tela_cheia: bool) -> Value {
    json!({
        "protocolVersion": PROTOCOLO_UI,
        "hostInfo": {"name": "Orion", "version": env!("CARGO_PKG_VERSION")},
        "hostCapabilities": {
            "openLinks": {},
            "serverTools": {},
            "serverResources": {},
            "logging": {},
            "sandbox": {"permissions": {}, "csp": {"connectDomains": [], "resourceDomains": [], "frameDomains": [], "baseUriDomains": []}},
        },
        "hostContext": {
            "toolInfo": {"tool": {"name": ferramenta}},
            "theme": "dark",
            "displayMode": if tela_cheia { MODO_TELA_CHEIA } else { MODO_NO_CHAT },
            "availableDisplayModes": [MODO_NO_CHAT, MODO_TELA_CHEIA],
            "locale": if en { "en" } else { "pt-BR" },
            "platform": "desktop",
            "deviceCapabilities": {"touch": false, "hover": true},
        },
    })
}

/// `CallToolResult` para `ui/notifications/tool-result` (e para a resposta de `tools/call`).
pub fn resultado_para_app(content: &[Value], structured: Option<&Value>, is_error: bool, meta: &Value) -> Value {
    let mut r = json!({"content": content, "isError": is_error});
    if let Some(s) = structured {
        r["structuredContent"] = s.clone();
    }
    if meta.is_object() {
        r["_meta"] = meta.clone();
    }
    r
}

/// Altura pedida em `ui/notifications/size-changed`, dentro de [`ALTURA_MIN`]..[`ALTURA_MAX`].
pub fn limitar_altura(pedida: f64) -> u32 {
    if !pedida.is_finite() || pedida <= 0.0 {
        return ALTURA_PADRAO;
    }
    (pedida.ceil() as u32).clamp(ALTURA_MIN, ALTURA_MAX)
}
