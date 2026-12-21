//! Interface de MCP App no chat (F19.04): a moldura isolada e a ponte de mensagens.
//!
//! O núcleo entrega o documento já com a política de conteúdo na frente (`mcp_app {id}`). Aqui ele
//! vai para um `iframe sandbox="allow-scripts"` (origem opaca, sem acesso a esta janela), e o script
//! da ponte só repassa: o que a interface pede vai inteiro ao núcleo (`mcp_app_rpc`), que decide pela
//! política; a resposta volta para a moldura. Duas coisas acontecem aqui, sempre por você:
//! - rascunho (`ui/message`): o texto entra no campo de mensagem e nunca é enviado sozinho;
//! - link (`ui/open-link`): o endereço inteiro aparece com o botão Abrir; sem clique, nada abre.
//!
//! (REGRAS.md: conteúdo externo é dado, não instrução.)

use crate::link::Link;
use dioxus::prelude::*;
use serde_json::{json, Value};

fn tr(en: bool, pt: &'static str, english: &'static str) -> &'static str {
    if en { english } else { pt }
}

/// Ponte entre a moldura e a janela. `__FRAME__`, `__MIN__` e `__MAX__` são trocados antes de rodar.
/// A moldura só recebe o documento depois que o ouvinte existe e que o `sandbox` foi conferido.
const PONTE_JS: &str = r#"
const f = document.getElementById(__FRAME__);
const dados = await dioxus.recv();
if (!f || !dados) return;
f.setAttribute('sandbox', 'allow-scripts');
f.setAttribute('referrerpolicy', 'no-referrer');
if (f.getAttribute('sandbox') !== 'allow-scripts') return;
let pronto = false;
const env = (m) => { try { if (f.contentWindow) f.contentWindow.postMessage(Object.assign({jsonrpc: '2.0'}, m), '*'); } catch (_) {} };
const ouvir = (e) => {
  if (!document.body.contains(f)) { window.removeEventListener('message', ouvir); return; }
  if (e.source !== f.contentWindow) return;
  const m = e.data;
  if (!m || typeof m !== 'object' || m.jsonrpc !== '2.0' || typeof m.method !== 'string') return;
  if (m.method === 'ui/notifications/size-changed') {
    const h = Math.round(Number(m.params && m.params.height));
    if (h > 0) f.style.height = Math.max(__MIN__, Math.min(__MAX__, h)) + 'px';
    return;
  }
  if (m.method === 'ui/notifications/initialized') {
    if (!pronto) {
      pronto = true;
      env({method: 'ui/notifications/tool-input', params: {arguments: dados.entrada}});
      env({method: 'ui/notifications/tool-result', params: dados.resultado});
    }
    return;
  }
  if (typeof m.id !== 'string' && typeof m.id !== 'number') return;
  dioxus.send({id: m.id, method: m.method, params: m.params === undefined ? {} : m.params});
};
window.addEventListener('message', ouvir);
f.srcdoc = dados.documento;
while (true) {
  const r = await dioxus.recv();
  if (!r || !document.body.contains(f)) break;
  env(r);
}
"#;

/// Script da ponte para a moldura `frame`, com a altura limitada pelo núcleo.
pub fn ponte_js(frame: &str, min: u64, max: u64) -> String {
    PONTE_JS.replace("__FRAME__", &serde_json::to_string(frame).unwrap_or_default()).replace("__MIN__", &min.to_string()).replace("__MAX__", &max.to_string())
}

/// Resposta JSON-RPC para a moldura a partir do que o núcleo devolveu a `mcp_app_rpc`.
pub fn resposta(id: &Value, r: &Result<Value, String>) -> Value {
    match r {
        Ok(v) if v.get("error").is_some_and(Value::is_object) => json!({"id": id, "error": v["error"]}),
        Ok(v) => json!({"id": id, "result": v.get("result").cloned().unwrap_or_else(|| json!({}))}),
        Err(e) => json!({"id": id, "error": {"code": -32603, "message": e}}),
    }
}

/// Texto que a interface mandou, acrescentado ao campo de mensagem (nunca enviado sozinho).
pub fn juntar_rascunho(atual: &str, texto: &str) -> String {
    let atual = atual.trim_end();
    if atual.is_empty() { texto.to_string() } else { format!("{atual}\n\n{texto}") }
}

#[component]
pub fn McpApp(link: Signal<Link>, en: bool, draft: Signal<String>, id: String) -> Element {
    let id_busca = id.clone();
    let dados = use_resource(move || {
        let id = id_busca.clone();
        async move { link.peek().clone().call("mcp_app", json!({"id": id})).await }
    });
    let link_pedido = use_signal(|| None::<String>);
    let aviso = use_signal(String::new);
    let frame = format!("mcpapp-{id}");
    let frame_ponte = frame.clone();
    let id_ponte = id.clone();
    let mut ligada = use_signal(|| false);
    use_effect(move || {
        let Some(Ok(v)) = dados.read().as_ref().cloned() else { return };
        if *ligada.peek() {
            return;
        }
        ligada.set(true);
        let (frame, id) = (frame_ponte.clone(), id_ponte.clone());
        spawn(ponte(link, en, draft, link_pedido, aviso, frame, id, v));
    });
    let estado = dados.read().as_ref().cloned();
    match estado {
        None => rsx! { div { class: "mcpapp carregando", span { class: "mcpapp-s", {tr(en, "Carregando a interface…", "Loading the interface…")} } } },
        Some(Err(e)) => rsx! { div { class: "mcpapp falhou", span { class: "mcpapp-s", "{e}" } } },
        Some(Ok(v)) => {
            let servidor = v["servidor"].as_str().unwrap_or("").to_string();
            let ferramenta = v["ferramenta"].as_str().unwrap_or("").to_string();
            let altura = v["altura"]["inicial"].as_u64().unwrap_or(320);
            let negados = v["dominios_negados"].as_array().map_or(0, Vec::len);
            let borda = if v["borda"].as_bool() == Some(false) { "mcpapp sem-borda" } else { "mcpapp" };
            let titulo = format!("{} {servidor}", tr(en, "Interface de", "Interface from"));
            rsx! {
                div { class: "{borda}",
                    div { class: "mcpapp-h",
                        span { class: "mcpapp-t", "{servidor}" span { class: "mcpapp-tool", "{ferramenta}" } }
                        span { class: "mcpapp-s", {tr(en, "Isolada e sem internet", "Isolated, no internet")} }
                    }
                    iframe { id: "{frame}", class: "mcpapp-f", "sandbox": "allow-scripts", referrerpolicy: "no-referrer", title: "{titulo}", style: "height: {altura}px" }
                    if negados > 0 {
                        div { class: "mcpapp-nota",
                            {if en { format!("The server asked for network access to {negados} domain(s). Interfaces get no network in Orion.") } else { format!("O servidor pediu acesso de rede a {negados} domínio(s). No Orion, interfaces ficam sem rede.") }}
                        }
                    }
                    if let Some(url) = link_pedido.read().clone() {
                        div { class: "appr mcpapp-link",
                            div { class: "at", b { {tr(en, "A interface quer abrir este endereço", "The interface wants to open this address")} } small { class: "mcpapp-url", "{url}" } }
                            div { class: "ab",
                                button { class: "btn quiet", onclick: move |_| { let mut l = link_pedido; l.set(None); }, {tr(en, "Ignorar", "Ignore")} }
                                button { class: "btn primary sm", onclick: move |_| {
                                    let mut l = link_pedido;
                                    if let Some(u) = l.peek().clone() { link.peek().notify("abrir_url", json!({"url": u})); }
                                    l.set(None);
                                }, {tr(en, "Abrir no navegador", "Open in browser")} }
                            }
                        }
                    }
                    if !aviso.read().is_empty() {
                        div { class: "mcpapp-nota", "{aviso}" }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn ponte(link: Signal<Link>, en: bool, mut draft: Signal<String>, mut link_pedido: Signal<Option<String>>, mut aviso: Signal<String>, frame: String, id: String, v: Value) {
    let (min, max) = (v["altura"]["min"].as_u64().unwrap_or(80), v["altura"]["max"].as_u64().unwrap_or(1200));
    let mut ev = document::eval(&ponte_js(&frame, min, max));
    if ev.send(json!({"documento": v["documento"], "entrada": v["entrada"], "resultado": v["resultado"]})).is_err() {
        return;
    }
    while let Ok(m) = ev.recv::<Value>().await {
        let r = link.peek().clone().call("mcp_app_rpc", json!({"id": id, "method": m["method"], "params": m["params"], "en": en})).await;
        if let Ok(v) = &r {
            match v["acao"]["tipo"].as_str() {
                Some("rascunho") => {
                    let texto = v["acao"]["texto"].as_str().unwrap_or("").to_string();
                    let novo = juntar_rascunho(&draft.peek(), &texto);
                    draft.set(novo);
                    aviso.set(tr(en, "A interface pôs um texto no campo de mensagem. Revise antes de enviar.", "The interface put text in the message box. Review it before sending.").to_string());
                }
                Some("link") => link_pedido.set(v["acao"]["url"].as_str().map(str::to_string)),
                _ => {}
            }
        }
        if ev.send(resposta(&m["id"], &r)).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ponte_confere_o_sandbox_e_so_repassa() {
        let js = ponte_js("mcpapp-abc", 80, 1200);
        assert!(js.contains("document.getElementById(\"mcpapp-abc\")"));
        assert!(js.contains("Math.max(80, Math.min(1200, h))"));
        assert!(js.find("setAttribute('sandbox', 'allow-scripts')").unwrap() < js.find("f.srcdoc").unwrap(), "sandbox antes do documento");
        assert!(js.find("addEventListener('message'").unwrap() < js.find("f.srcdoc").unwrap(), "ouvinte antes do documento");
        assert!(js.contains("e.source !== f.contentWindow"), "só a própria moldura fala");
        assert!(!js.contains("allow-same-origin") && !js.contains("eval("), "nada de mesma origem nem eval");
    }

    #[test]
    fn resposta_e_rascunho() {
        assert_eq!(resposta(&json!(3), &Ok(json!({"result": {"ok": 1}}))), json!({"id": 3, "result": {"ok": 1}}));
        assert_eq!(resposta(&json!("a"), &Ok(json!({"error": {"code": -32001, "message": "não"}}))), json!({"id": "a", "error": {"code": -32001, "message": "não"}}));
        assert_eq!(resposta(&json!(1), &Ok(json!({"acao": {}}))), json!({"id": 1, "result": {}}));
        assert_eq!(resposta(&json!(1), &Err("caiu".into()))["error"]["code"], -32603);
        assert_eq!(juntar_rascunho("", "resuma"), "resuma");
        assert_eq!(juntar_rascunho("oi  ", "resuma"), "oi\n\nresuma");
    }
}
