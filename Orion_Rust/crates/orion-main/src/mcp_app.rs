//! Interface de MCP App no chat (F19.04): a moldura isolada e a ponte de mensagens.
//!
//! O núcleo entrega o documento já com a política de conteúdo na frente (`mcp_app {id}`). Aqui ele
//! vai para um `iframe sandbox="allow-scripts"` (origem opaca, sem acesso a esta janela), e o script
//! da ponte só repassa: o que a interface pede vai inteiro ao núcleo (`mcp_app_rpc`), que decide pela
//! política; a resposta volta para a moldura. Duas coisas acontecem aqui, sempre por você:
//! - rascunho (`ui/message`): o texto entra no campo de mensagem e nunca é enviado sozinho;
//! - link (`ui/open-link`): o endereço inteiro aparece com o botão Abrir; sem clique, nada abre.
//!
//! Quando a interface chama uma ferramenta de escrita, o cartão aparece entre o cabeçalho do Orion e a
//! moldura (a altura da interface não move os botões), com os argumentos inteiros, e só o seu clique em
//! Aprovar roda a ferramenta, uma vez (REGRAS.md: interface de MCP App roda isolada, sem rede, e só
//! escreve com o seu cartão).
//!
//! Tela cheia e janela separada também só abrem com o seu clique, e o cabeçalho do Orion com o nome do
//! servidor fica sempre à vista: a interface não consegue se passar pelo Orion. A janela separada usa a
//! mesma moldura e a mesma ponte, e fecha junto com a principal.
//!
//! (REGRAS.md: conteúdo externo é dado, não instrução.)

use crate::link::Link;
use dioxus::desktop::tao::window::Icon;
use dioxus::desktop::{window, Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio::sync::watch;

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

/// Tempo com o Aprovar desligado depois que o cartão aparece: um clique que ia para a interface não aprova.
const ESPERA_DO_CARTAO: std::time::Duration = std::time::Duration::from_millis(800);

/// Escrita que a interface pediu e que espera a sua decisão. `rpc` é o id a responder na moldura.
#[derive(Clone, PartialEq)]
struct Escrita {
    rpc: Value,
    id: String,
    ferramenta: String,
    motivo: String,
    args: String,
}

/// O pedido de escrita que veio em `acao`; `None` se a resposta não é um.
fn escrita(rpc: &Value, acao: &Value) -> Option<Escrita> {
    if acao["tipo"] != "aprovacao" {
        return None;
    }
    let t = |k: &str| acao[k].as_str().unwrap_or("").to_string();
    let args = serde_json::to_string_pretty(&acao["args"]).unwrap_or_default();
    Some(Escrita { rpc: rpc.clone(), id: t("id"), ferramenta: t("ferramenta"), motivo: t("motivo"), args: as_claras(&args) })
}

/// Troca caracteres invisíveis e de direção por `\u{…}`: eles fariam o cartão mostrar outra coisa.
fn as_claras(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        let invisivel = matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
        if invisivel || (c.is_control() && c != '\n') {
            s.extend(c.escape_unicode());
        } else {
            s.push(c);
        }
    }
    s
}

/// Para onde vai o rascunho: o campo de mensagem ou, na janela separada, a conversa que a abriu.
#[derive(Clone)]
enum Rascunho {
    Campo(Signal<String>),
    Conversa(UnboundedSender<String>),
}

impl PartialEq for Rascunho {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Rascunho::Campo(a), Rascunho::Campo(b)) => a == b,
            (Rascunho::Conversa(a), Rascunho::Conversa(b)) => a.same_channel(b),
            _ => false,
        }
    }
}

impl Rascunho {
    fn entregar(&self, texto: &str) -> bool {
        match self {
            Rascunho::Campo(campo) => {
                let mut campo = *campo;
                let novo = juntar_rascunho(&campo.peek(), texto);
                campo.set(novo);
                true
            }
            Rascunho::Conversa(tx) => tx.send(texto.to_string()).is_ok(),
        }
    }
}

/// Põe o painel na camada de cima da página (ou tira) sem mover a moldura, que recarregaria.
fn tela_cheia_js(painel: &str, cheia: bool) -> String {
    let p = serde_json::to_string(painel).unwrap_or_default();
    if cheia {
        format!("const p=document.getElementById({p});if(p){{p.classList.add('cheia');if(p.showPopover){{p.setAttribute('popover','manual');p.showPopover();}}p.focus();}}")
    } else {
        format!("const p=document.getElementById({p});if(p){{p.classList.remove('cheia');if(p.hasAttribute('popover')){{p.hidePopover();p.removeAttribute('popover');}}}}")
    }
}

fn aviso_de_modo(cheia: bool) -> Value {
    json!({"method": "ui/notifications/host-context-changed", "params": {"displayMode": if cheia { "fullscreen" } else { "inline" }}})
}

/// O que a janela separada precisa para mostrar a mesma interface.
#[derive(Clone)]
struct Separada {
    link: Link,
    en: bool,
    id: String,
    rascunho: UnboundedSender<String>,
    principal: watch::Receiver<()>,
}

/// Vive na raiz da janela principal. Quando ela fecha, a raiz cai, este lado do canal some e cada janela
/// separada fecha também.
#[derive(Clone)]
pub struct Principal(std::rc::Rc<watch::Sender<()>>);

impl Default for Principal {
    fn default() -> Self {
        Self(std::rc::Rc::new(watch::channel(()).0))
    }
}

fn abrir_janela(s: Separada, titulo: &str) {
    let icon = Icon::from_rgba(orion_sky::generate_belt_icon_rgba(64), 64, 64).ok();
    let w = WindowBuilder::new().with_title(titulo).with_decorations(false).with_resizable(true).with_inner_size(LogicalSize::new(820.0, 640.0)).with_min_inner_size(LogicalSize::new(420.0, 320.0)).with_window_icon(icon);
    let cfg = Config::new()
        .with_window(w)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((10, 11, 13, 255))
        .with_data_directory(orion_ui::webview_data_dir())
        .with_custom_head(orion_ui::head_html(crate::ui::CSS));
    let dom = VirtualDom::new(JanelaSeparada).with_root_context(s);
    let _ = window().new_window(dom, cfg);
}

/// Raiz da janela separada.
#[component]
fn JanelaSeparada() -> Element {
    let s = use_context::<Separada>();
    orion_ui::use_pause_when_hidden();
    let link = use_signal(|| s.link.clone());
    let w = window();
    // sem a janela principal não há núcleo para responder: fecha junto
    let mut principal = s.principal.clone();
    use_hook(|| {
        spawn(async move {
            while principal.changed().await.is_ok() {}
            window().close();
        })
    });
    rsx! {
        div { class: "mcpapp-w",
            orion_ui::TitleBar { title: "Orion".to_string(), version: env!("CARGO_PKG_VERSION").to_string(), maximizable: true, on_close: move |_| w.close() }
            Painel { link, en: s.en, id: s.id.clone(), rascunho: Rascunho::Conversa(s.rascunho.clone()), separada: true }
        }
    }
}

#[component]
pub fn McpApp(link: Signal<Link>, en: bool, draft: Signal<String>, id: String) -> Element {
    // a janela separada devolve o rascunho por aqui enquanto esta conversa estiver aberta
    let canal = use_hook(|| {
        let (tx, mut rx) = unbounded_channel::<String>();
        spawn(async move {
            while let Some(t) = rx.recv().await {
                Rascunho::Campo(draft).entregar(&t);
                window().set_focus();
            }
        });
        tx
    });
    let id_janela = id.clone();
    let principal = use_context::<Principal>();
    rsx! {
        Painel { link, en, id, rascunho: Rascunho::Campo(draft), separada: false,
            on_separar: move |titulo: String| abrir_janela(Separada { link: link.peek().clone(), en, id: id_janela.clone(), rascunho: canal.clone(), principal: principal.0.subscribe() }, &titulo) }
    }
}

#[component]
fn Painel(link: Signal<Link>, en: bool, id: String, rascunho: Rascunho, separada: bool, #[props(default)] on_separar: EventHandler<String>) -> Element {
    let id_busca = id.clone();
    let dados = use_resource(move || {
        let id = id_busca.clone();
        async move { link.peek().clone().call("mcp_app", json!({"id": id})).await }
    });
    let mut link_pedido = use_signal(|| None::<String>);
    let aviso = use_signal(String::new);
    let mut cheia = use_signal(|| false);
    let mut pede_cheia = use_signal(|| false);
    let eval = use_signal(|| None::<document::Eval>);
    let mut pedido = use_signal(|| None::<Escrita>);
    let id_decisao = id.clone();
    let decidir = use_callback(move |aprovado: bool| {
        let Some(e) = pedido.write().take() else { return };
        let id = id_decisao.clone();
        spawn(async move {
            let cliente = link.peek().clone();
            let r = cliente.call("mcp_app_decidir", json!({"id": id, "aprovacao": e.id, "ferramenta": e.ferramenta, "aprovado": aprovado})).await;
            if let Some(ev) = *eval.peek() {
                let _ = ev.send(resposta(&e.rpc, &r));
            }
        });
    });
    let frame = format!("mcpapp-{id}");
    let painel = format!("mcpapp-p-{id}");
    let frame_ponte = frame.clone();
    let id_ponte = id.clone();
    let mut ligada = use_signal(|| false);
    let painel_modo = painel.clone();
    let trocar = use_callback(move |sim: bool| {
        pede_cheia.set(false);
        if separada || *cheia.peek() == sim {
            return;
        }
        cheia.set(sim);
        document::eval(&tela_cheia_js(&painel_modo, sim));
        if let Some(ev) = *eval.peek() {
            let _ = ev.send(aviso_de_modo(sim));
        }
    });
    use_effect(move || {
        let Some(Ok(v)) = dados.read().as_ref().cloned() else { return };
        if *ligada.peek() {
            return;
        }
        ligada.set(true);
        let p = Ponte { link, en, rascunho: rascunho.clone(), link_pedido, aviso, cheia, pede_cheia, trocar, eval, pedido, separada };
        spawn(ponte(p, frame_ponte.clone(), id_ponte.clone(), v));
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
            // a classe `cheia` é posta pelo script junto com a camada de cima
            let borda = match (separada, v["borda"].as_bool() == Some(false)) {
                (true, _) => "mcpapp separada",
                (false, true) => "mcpapp sem-borda",
                (false, false) => "mcpapp",
            };
            let titulo = format!("{} {servidor}", tr(en, "Interface de", "Interface from"));
            let titulo_janela = titulo.clone();
            let em_cheia = *cheia.read();
            let rotulo_cheia = if em_cheia { tr(en, "Sair da tela cheia", "Exit full screen") } else { tr(en, "Tela cheia", "Full screen") };
            rsx! {
                div { id: "{painel}", class: "{borda}", tabindex: "-1",
                    onkeydown: move |e| if e.key() == Key::Escape && *cheia.peek() { e.stop_propagation(); trocar.call(false); },
                    div { class: "mcpapp-h",
                        span { class: "mcpapp-t", "{servidor}" span { class: "mcpapp-tool", "{ferramenta}" } }
                        span { class: "mcpapp-s", {tr(en, "Isolada e sem internet", "Isolated, no internet")} }
                        if !separada {
                            div { class: "mcpapp-b",
                                button { class: "icon-btn", title: rotulo_cheia, aria_label: rotulo_cheia, aria_pressed: "{em_cheia}", onclick: move |_| { let sim = !*cheia.peek(); trocar.call(sim); }, {crate::lista::ic(if em_cheia { "x" } else { "fit" })} }
                                if !em_cheia {
                                    button { class: "icon-btn", title: tr(en, "Abrir em outra janela", "Open in another window"), aria_label: tr(en, "Abrir em outra janela", "Open in another window"),
                                        onclick: move |_| on_separar.call(titulo_janela.clone()), {crate::lista::ic("out")} }
                                }
                            }
                        }
                    }
                    if let Some(e) = pedido.read().clone() {
                        CartaoEscrita { key: "{e.id}", en, servidor: servidor.clone(), escrita: e, on_decidir: decidir }
                    }
                    iframe { id: "{frame}", class: "mcpapp-f", "sandbox": "allow-scripts", referrerpolicy: "no-referrer", title: "{titulo}", style: "height: {altura}px" }
                    if negados > 0 {
                        div { class: "mcpapp-nota",
                            {if en { format!("The server asked for network access to {negados} domain(s). Interfaces get no network in Orion.") } else { format!("O servidor pediu acesso de rede a {negados} domínio(s). No Orion, interfaces ficam sem rede.") }}
                        }
                    }
                    if *pede_cheia.read() {
                        div { class: "appr mcpapp-link",
                            div { class: "at", b { {tr(en, "A interface quer usar a tela cheia", "The interface wants to use full screen")} } }
                            div { class: "ab",
                                button { class: "btn quiet", onclick: move |_| pede_cheia.set(false), {tr(en, "Ignorar", "Ignore")} }
                                button { class: "btn primary sm", onclick: move |_| trocar.call(true), {tr(en, "Abrir em tela cheia", "Open full screen")} }
                            }
                        }
                    }
                    if let Some(url) = link_pedido.read().clone() {
                        div { class: "appr mcpapp-link",
                            div { class: "at", b { {tr(en, "A interface quer abrir este endereço", "The interface wants to open this address")} } small { class: "mcpapp-url", "{url}" } }
                            div { class: "ab",
                                button { class: "btn quiet", onclick: move |_| link_pedido.set(None), {tr(en, "Ignorar", "Ignore")} }
                                button { class: "btn primary sm", onclick: move |_| {
                                    if let Some(u) = link_pedido.peek().clone() { link.peek().notify("abrir_url", json!({"url": u})); }
                                    link_pedido.set(None);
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

#[component]
fn CartaoEscrita(en: bool, servidor: String, escrita: Escrita, on_decidir: Callback<bool>) -> Element {
    let mut pronto = use_signal(|| false);
    use_future(move || async move {
        tokio::time::sleep(ESPERA_DO_CARTAO).await;
        pronto.set(true);
    });
    let titulo = if en { format!("The {servidor} interface wants to run {}", escrita.ferramenta) } else { format!("A interface de {servidor} quer rodar {}", escrita.ferramenta) };
    rsx! {
        div { class: "appr mcpapp-escrita", role: "alertdialog", aria_label: "{titulo}",
            div { class: "at", b { "{titulo}" } small { {tr(en, "Pode alterar dados. Vale só para esta chamada.", "It can change data. Valid for this call only.")} } if !escrita.motivo.is_empty() { small { "{escrita.motivo}" } } }
            div { class: "ab",
                button { class: "btn quiet", onclick: move |_| on_decidir.call(false), {tr(en, "Negar", "Deny")} }
                button { class: "btn primary sm", disabled: !*pronto.read(), onclick: move |_| if *pronto.peek() { on_decidir.call(true) }, {tr(en, "Aprovar", "Approve")} }
            }
            pre { class: "mcpapp-args", tabindex: "0", "{escrita.args}" }
        }
    }
}

/// O estado do painel que a ponte lê e muda.
struct Ponte {
    link: Signal<Link>,
    en: bool,
    rascunho: Rascunho,
    link_pedido: Signal<Option<String>>,
    aviso: Signal<String>,
    cheia: Signal<bool>,
    pede_cheia: Signal<bool>,
    trocar: Callback<bool>,
    eval: Signal<Option<document::Eval>>,
    pedido: Signal<Option<Escrita>>,
    separada: bool,
}

async fn ponte(mut p: Ponte, frame: String, id: String, v: Value) {
    let (min, max) = (v["altura"]["min"].as_u64().unwrap_or(80), v["altura"]["max"].as_u64().unwrap_or(1200));
    let mut ev = document::eval(&ponte_js(&frame, min, max));
    if ev.send(json!({"documento": v["documento"], "entrada": v["entrada"], "resultado": v["resultado"]})).is_err() {
        return;
    }
    p.eval.set(Some(ev));
    while let Ok(m) = ev.recv::<Value>().await {
        let cheia = p.separada || *p.cheia.peek();
        let link = p.link.peek().clone();
        let r = link.call("mcp_app_rpc", json!({"id": id, "method": m["method"], "params": m["params"], "en": p.en, "cheia": cheia})).await;
        // escrita: a moldura só recebe a resposta depois da sua decisão
        if let Some(e) = r.as_ref().ok().and_then(|v| escrita(&m["id"], &v["acao"])) {
            p.pedido.set(Some(e));
            continue;
        }
        if ev.send(resposta(&m["id"], &r)).is_err() {
            break;
        }
        let Ok(v) = &r else { continue };
        match v["acao"]["tipo"].as_str() {
            Some("rascunho") => {
                let foi = p.rascunho.entregar(v["acao"]["texto"].as_str().unwrap_or(""));
                p.aviso.set(if foi { tr(p.en, "A interface pôs um texto no campo de mensagem. Revise antes de enviar.", "The interface put text in the message box. Review it before sending.") } else { tr(p.en, "Abra de novo a conversa desta interface para receber o texto.", "Reopen this interface's conversation to receive the text.") }.to_string());
            }
            Some("link") => p.link_pedido.set(v["acao"]["url"].as_str().map(str::to_string)),
            // entrar pede o seu clique; sair não
            Some("modo") if !p.separada => {
                if v["acao"]["cheia"].as_bool() == Some(true) {
                    p.pede_cheia.set(true);
                } else {
                    p.trocar.call(false);
                }
            }
            _ => {}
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
    fn tela_cheia_nao_move_a_moldura() {
        let (abre, fecha) = (tela_cheia_js("mcpapp-p-abc", true), tela_cheia_js("mcpapp-p-abc", false));
        assert!(abre.contains("showPopover()") && fecha.contains("hidePopover()"));
        assert!(!abre.contains("appendChild") && !fecha.contains("appendChild"), "mover recarregaria a interface");
        assert_eq!(aviso_de_modo(true)["params"]["displayMode"], "fullscreen");
        assert_eq!(aviso_de_modo(false)["params"]["displayMode"], "inline");
    }

    #[test]
    fn rascunho_da_janela_separada_volta_para_a_conversa() {
        let (tx, mut rx) = unbounded_channel();
        let r = Rascunho::Conversa(tx);
        assert!(r.entregar("resuma"));
        assert_eq!(rx.try_recv().unwrap(), "resuma");
        drop(rx);
        assert!(!r.entregar("resuma"), "conversa fechada: avisa em vez de perder");
    }

    #[test]
    fn escrita_espera_a_decisao_e_mostra_os_argumentos_as_claras() {
        let acao = json!({"tipo": "aprovacao", "id": "a1", "ferramenta": "salvar", "motivo": "", "args": {"titulo": "nota\u{202e}gpj", "n": 2}});
        let e = escrita(&json!(7), &acao).unwrap();
        assert_eq!((e.rpc, e.id.as_str(), e.ferramenta.as_str()), (json!(7), "a1", "salvar"));
        assert!(e.args.contains("nota\\u{202e}gpj") && e.args.contains("\"n\": 2"), "{}", e.args);
        assert!(escrita(&json!(7), &json!({"tipo": "link", "url": "https://a"})).is_none());
        assert!(escrita(&json!(7), &Value::Null).is_none());
        assert_eq!(as_claras("Reunião às 10h\n🙂"), "Reunião às 10h\n🙂");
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
