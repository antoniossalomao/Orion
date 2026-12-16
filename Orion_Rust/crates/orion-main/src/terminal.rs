//! Aba Terminal do painel do chat: o PowerShell ao vivo (F11.02) e, sem ele, o terminal de um comando.
//!
//! O estado mora em [`Vivo`] (num sinal das [`crate::extras::Extras`]), então trocar de aba não fecha o
//! shell: a leitura e a escrita correm fora do componente. Pedidos ao núcleo (ver `link.rs`): `term_abrir`,
//! `term_escrever`, `term_colar`, `term_tamanho`, `term_ler` e `term_fechar` (aviso). Só o que você digita
//! ou cola aqui chega ao shell (REGRAS.md: terminal ao vivo é você digitando; o Orion não escreve nele).
use crate::link::Link;
use crate::term::{self, Acao, Mods};
use base64::Engine;
use dioxus::prelude::*;
use futures::channel::mpsc::{unbounded, UnboundedSender};
use futures::StreamExt;
use serde_json::{json, Value};

fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

/// Em que pé está o terminal ao vivo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fase {
    /// Nenhum aberto: a aba mostra o terminal de um comando e o botão de abrir.
    Fechado,
    Abrindo,
    /// O núcleo pediu sua confirmação antes de abrir (o motivo vem dele).
    Confirmar(String),
    Aberto,
    /// Não abriu, ou caiu; o texto diz por quê.
    Erro(String),
    /// O shell saiu (ou foi cortado); a última tela continua visível.
    Fim(String),
}

/// Sessão do terminal ao vivo desta janela.
pub struct Vivo {
    pub id: Option<String>,
    pub fase: Fase,
    pub tela: vt100::Parser,
    pub cols: u16,
    pub rows: u16,
    /// Fila das teclas: uma tarefa manda em ordem, uma escrita por vez.
    tx: Option<UnboundedSender<Vec<u8>>>,
}

impl Default for Vivo {
    fn default() -> Self {
        Self { id: None, fase: Fase::Fechado, tela: term::nova_tela(80, 24), cols: 80, rows: 24, tx: None }
    }
}

impl Vivo {
    /// Já aberto com a saída de exemplo (cena de prévia `ctx-terminal-vivo`).
    pub fn previa() -> Self {
        let mut v = Self::default();
        v.tela.process(term::PREVIA.as_bytes());
        v.id = Some("previa".into());
        v.fase = Fase::Aberto;
        v
    }

    pub fn aberto(&self) -> bool {
        self.id.is_some()
    }
}

/// Pede ao núcleo para abrir o PowerShell. `confirmado` é o seu clique em "Abrir" no aviso.
pub fn abrir(mut vivo: Signal<Vivo>, link: Link, pasta: String, confirmado: bool, en: bool) {
    if vivo.peek().aberto() || vivo.peek().fase == Fase::Abrindo {
        return;
    }
    vivo.write().fase = Fase::Abrindo;
    if link.is_preview() {
        let mut v = vivo.write();
        v.tela = term::nova_tela(v.cols, v.rows);
        v.tela.process(term::PREVIA.as_bytes());
        v.id = Some("previa".into());
        v.fase = Fase::Aberto;
        return;
    }
    dioxus::core::spawn_forever(async move {
        let (cols, rows) = {
            let v = vivo.peek();
            (v.cols, v.rows)
        };
        match link.call("term_abrir", json!({"cols":cols,"rows":rows,"pasta":pasta,"confirmado":confirmado})).await {
            Ok(v) if v["confirmar"].as_bool() == Some(true) => {
                vivo.write().fase = Fase::Confirmar(v["motivo"].as_str().unwrap_or("").to_string());
            }
            Ok(v) => match v["id"].as_str() {
                Some(id) if !id.is_empty() => ligar(vivo, link, id.to_string(), en),
                _ => vivo.write().fase = Fase::Erro(tr(en, "O núcleo não abriu o terminal.", "The core did not open the terminal.").into()),
            },
            Err(e) => vivo.write().fase = Fase::Erro(e),
        }
    });
}

/// Sessão aberta: liga a fila de escrita e o laço de leitura.
fn ligar(mut vivo: Signal<Vivo>, link: Link, id: String, en: bool) {
    let (tx, mut rx) = unbounded::<Vec<u8>>();
    {
        let mut v = vivo.write();
        let (cols, rows) = (v.cols, v.rows);
        v.tela = term::nova_tela(cols, rows);
        v.id = Some(id.clone());
        v.fase = Fase::Aberto;
        v.tx = Some(tx);
    }
    // escrita: junta o que se acumulou e manda numa chamada só, sempre na ordem digitada
    let (l_esc, id_esc) = (link.clone(), id.clone());
    dioxus::core::spawn_forever(async move {
        while let Some(primeiro) = rx.next().await {
            let mut buf = primeiro;
            while let Ok(mais) = rx.try_recv() {
                buf.extend(mais);
            }
            let dados = String::from_utf8_lossy(&buf).into_owned();
            if let Err(e) = l_esc.call("term_escrever", json!({"id":id_esc,"dados":dados})).await {
                if vivo.peek().id.as_deref() == Some(id_esc.as_str()) {
                    vivo.write().fase = Fase::Erro(e);
                }
                break;
            }
        }
    });
    // leitura: cada pedido espera um pouco por saída nova; o fim vem com o código do shell
    dioxus::core::spawn_forever(async move {
        loop {
            if vivo.peek().id.as_deref() != Some(id.as_str()) {
                return;
            }
            match link.call("term_ler", json!({"id":id})).await {
                Ok(v) => {
                    let dados = base64::engine::general_purpose::STANDARD.decode(v["dados"].as_str().unwrap_or("")).unwrap_or_default();
                    if vivo.peek().id.as_deref() != Some(id.as_str()) {
                        return;
                    }
                    if !dados.is_empty() {
                        vivo.write().tela.process(&dados);
                    }
                    if v["fim"].as_bool() == Some(true) {
                        encerrar(vivo, fim_texto(&v, en));
                        return;
                    }
                }
                Err(e) => {
                    encerrar(vivo, e);
                    return;
                }
            }
        }
    });
}

/// Texto do fim: o motivo do corte, ou o código com que o shell saiu.
pub fn fim_texto(v: &Value, en: bool) -> String {
    if let Some(m) = v["motivo"].as_str().filter(|m| !m.is_empty()) {
        return m.to_string();
    }
    match v["codigo"].as_i64() {
        Some(0) | None => tr(en, "O PowerShell foi encerrado.", "PowerShell exited.").to_string(),
        Some(c) => format!("{} {c}.", tr(en, "O PowerShell saiu com o código", "PowerShell exited with code")),
    }
}

fn encerrar(mut vivo: Signal<Vivo>, motivo: String) {
    let mut v = vivo.write();
    v.id = None;
    v.tx = None;
    v.fase = Fase::Fim(motivo);
}

/// Fecha o PowerShell (o núcleo mata o shell e o pseudo-console).
pub fn fechar(mut vivo: Signal<Vivo>, link: &Link) {
    let id = vivo.peek().id.clone();
    if let Some(id) = id {
        link.notify("term_fechar", json!({"id":id}));
    }
    let mut v = vivo.write();
    v.id = None;
    v.tx = None;
    v.fase = Fase::Fechado;
}

/// Bytes digitados: vão à fila (ou, na prévia, direto para a tela).
fn enviar(mut vivo: Signal<Vivo>, preview: bool, bytes: Vec<u8>) {
    if preview {
        let eco: Vec<u8> = bytes.iter().flat_map(|b| if *b == b'\r' { vec![b'\r', b'\n'] } else if *b == 0x7f { b"\x08 \x08".to_vec() } else { vec![*b] }).collect();
        vivo.write().tela.process(&eco);
        return;
    }
    let mut v = vivo.write();
    // digitar volta a tela para o fim da rolagem
    if v.tela.screen().scrollback() > 0 {
        v.tela.screen_mut().set_scrollback(0);
    }
    if let Some(tx) = v.tx.as_ref() {
        let _ = tx.unbounded_send(bytes);
    }
}

/// A tela do PowerShell ao vivo: recebe teclas, rola com a roda e acompanha o tamanho do painel.
#[component]
pub fn Tela(vivo: Signal<Vivo>, link: Link, en: bool) -> Element {
    let preview = link.is_preview();
    let (l_tam, l_key) = (link.clone(), link.clone());
    let linhas = term::linhas(vivo.read().tela.screen());
    rsx! {
        div { class: "vt", tabindex: "0", role: "textbox", aria_label: tr(en, "Terminal PowerShell ao vivo", "Live PowerShell terminal"),
            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            onresize: move |e| {
                let Ok(t) = e.get_content_box_size() else { return };
                let (cols, rows) = term::cabe(t.width, t.height);
                let mut v = vivo.write();
                if (cols, rows) == (v.cols, v.rows) {
                    return;
                }
                v.cols = cols;
                v.rows = rows;
                term::redimensionar(&mut v.tela, cols, rows);
                if let Some(id) = v.id.clone().filter(|_| !preview) {
                    let l = l_tam.clone();
                    spawn(async move { let _ = l.call("term_tamanho", json!({"id":id,"cols":cols,"rows":rows})).await; });
                }
            },
            onwheel: move |e| {
                let d = e.delta().strip_units().y;
                let passo = if d.abs() < 4.0 { d.signum() * 3.0 } else { (d / term::LINHA_PX).round() };
                let mut v = vivo.write();
                let atual = v.tela.screen().scrollback() as f64;
                let novo = (atual - passo).max(0.0) as usize;
                v.tela.screen_mut().set_scrollback(novo);
            },
            onkeydown: move |e| {
                let m = e.modifiers();
                let key = e.key().to_string();
                // atalhos do Orion (paleta, captura, mini) continuam valendo com o terminal em foco
                if crate::palette::shortcut(m.ctrl(), m.alt(), m.shift(), &key).is_some() || m.meta() {
                    return;
                }
                let app_cursor = vivo.peek().tela.screen().application_cursor();
                match term::tecla(&key, Mods { ctrl: m.ctrl(), alt: m.alt(), shift: m.shift() }, app_cursor) {
                    Acao::Ignorar => {}
                    Acao::Enviar(b) => {
                        e.prevent_default();
                        e.stop_propagation();
                        enviar(vivo, preview, b);
                    }
                    Acao::Copiar => {
                        e.prevent_default();
                        e.stop_propagation();
                        let _ = document::eval("document.execCommand('copy')");
                    }
                    Acao::Colar => {
                        e.prevent_default();
                        e.stop_propagation();
                        if preview {
                            return;
                        }
                        let (id, bracketed) = {
                            let v = vivo.peek();
                            (v.id.clone(), v.tela.screen().bracketed_paste())
                        };
                        if let Some(id) = id {
                            let l = l_key.clone();
                            spawn(async move {
                                if let Err(err) = l.call("term_colar", json!({"id":id,"bracketed":bracketed})).await {
                                    vivo.write().fase = Fase::Erro(err);
                                }
                            });
                        }
                    }
                }
            },
            for (i, linha) in linhas.iter().enumerate() {
                div { key: "{i}", class: "vl",
                    for (j, t) in linha.iter().enumerate() {
                        span { key: "{j}", class: if t.cursor { "vc" } else { "" }, style: "{t.estilo}", "{t.texto}" }
                    }
                }
            }
        }
    }
}

/// Barra do terminal ao vivo e os avisos de abrir (confirmação, erro, fim).
#[component]
pub fn Controle(vivo: Signal<Vivo>, link: Link, en: bool, pasta: String) -> Element {
    let fase = vivo.read().fase.clone();
    let aberto = vivo.read().aberto();
    let (l_abrir, l_conf, l_fechar) = (link.clone(), link.clone(), link.clone());
    let (p_abrir, p_conf) = (pasta.clone(), pasta.clone());
    let onde = if pasta.is_empty() { tr(en, "pasta pessoal", "home folder").to_string() } else { pasta.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(&pasta).to_string() };
    rsx! {
        if aberto {
            div { class: "vbar",
                span { class: "vdot" }
                b { "PowerShell" }
                span { class: "xs", "{onde}" }
                span { class: "sp" }
                button { class: "xbtn", onclick: move |_| fechar(vivo, &l_fechar), {tr(en, "Fechar", "Close")} }
            }
        } else {
            match fase {
                Fase::Confirmar(motivo) => rsx! {
                    div { class: "vconf",
                        b { {tr(en, "Abrir o PowerShell ao vivo?", "Open live PowerShell?")} }
                        p { class: "xs", "{motivo}" }
                        div { class: "dact",
                            button { class: "xbtn primary", onclick: move |_| abrir(vivo, l_conf.clone(), p_conf.clone(), true, en), {tr(en, "Abrir", "Open")} }
                            button { class: "xbtn", onclick: move |_| vivo.write().fase = Fase::Fechado, {tr(en, "Agora não", "Not now")} }
                        }
                    }
                },
                Fase::Abrindo => rsx! { div { class: "vbar", span { class: "xs", {tr(en, "Abrindo o PowerShell…", "Opening PowerShell…")} } } },
                outra => rsx! {
                    div { class: "vbar",
                        button { class: "xbtn primary", onclick: move |_| abrir(vivo, l_abrir.clone(), p_abrir.clone(), false, en), {tr(en, "Abrir PowerShell ao vivo", "Open live PowerShell")} }
                        span { class: "xs", "{onde}" }
                    }
                    match outra {
                        Fase::Erro(e) => rsx! { p { class: "verr", "{e}" } },
                        Fase::Fim(m) => rsx! { p { class: "xs vfim", "{m}" } },
                        _ => rsx! {},
                    }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fim_diz_o_motivo_ou_o_codigo() {
        assert_eq!(fim_texto(&json!({"fim":true,"codigo":0}), false), "O PowerShell foi encerrado.");
        assert_eq!(fim_texto(&json!({"fim":true,"codigo":2}), false), "O PowerShell saiu com o código 2.");
        assert_eq!(fim_texto(&json!({"fim":true,"codigo":null,"motivo":"modo pânico: o terminal ao vivo fica fechado"}), true), "modo pânico: o terminal ao vivo fica fechado");
    }
}
