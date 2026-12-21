//! Janelas por cima da tela, cada uma num processo filho do `orion.exe` como a ilha (JSON por linha):
//! - **barra de voz** (F15.07): pílula preta no rodapé da tela enquanto o Orion ouve, transcreve, pensa ou
//!   fala, com a onda que segue o microfone (e a voz do Orion quando ele fala) e o botão de parar;
//! - **legendas** (F15.08): as últimas falas da legenda ao vivo sobre a tela, transparente e sem pegar o
//!   mouse, para reuniões, aulas e vídeos (com tradução para o inglês, se ligada).
//!
//! Protocolo. Principal → filho: `{"init":{"kind":"voz"|"legenda","english":bool}}` na primeira linha, depois
//! `{"ev":"voz","status":"recording|transcribing|thinking|speaking|starting|","parar":bool}` (sem `parar`, o botão some),
//! `{"ev":"nivel","b":[8 números]}` (faixas de frequência, ver `orion_voice::level`) e
//! `{"ev":"legenda","linhas":["…"],"traduzindo":bool}` (vazio esconde). Filho → principal: `{"op":"parar"}`.
//!
//! Nada aqui grava ou envia: a janela só mostra números e texto que o principal manda
//! (REGRAS.md: voz por clique é canal do agente; aprovar nunca é por voz).
use dioxus::desktop::{use_window, Config, DesktopContext, LogicalPosition, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

/// Variável de ambiente que faz o `orion.exe` abrir só uma destas janelas: `voz` ou `legenda`.
pub const CHILD_ENV: &str = "ORION_SOBREPOSICAO_UI";

/// Barras da onda da barra de voz.
pub const BARS: usize = 23;
/// Tamanho da janela da barra de voz (a pílula e a sombra).
pub const HUD_SIZE: (f64, f64) = (300.0, 64.0);
/// Altura da janela das legendas; a largura acompanha o monitor.
pub const CAPTION_HEIGHT: f64 = 150.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Voice,
    Captions,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "voz" => Some(Self::Voice),
            "legenda" => Some(Self::Captions),
            _ => None,
        }
    }
}

/// Mensagem do principal já interpretada.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Voice { status: String, stoppable: bool },
    Level([f32; 8]),
    Captions { lines: Vec<String>, translating: bool },
}

pub fn parse_incoming(v: &Value) -> Option<Incoming> {
    Some(match v["ev"].as_str()? {
        "voz" => Incoming::Voice { status: v["status"].as_str().unwrap_or("").into(), stoppable: v["parar"].as_bool().unwrap_or(true) },
        "nivel" => {
            let a = v["b"].as_array()?;
            let mut b = [0.0f32; 8];
            for (o, x) in b.iter_mut().zip(a) {
                *o = x.as_f64().filter(|f| f.is_finite()).unwrap_or(0.0).clamp(0.0, 4.0) as f32;
            }
            Incoming::Level(b)
        }
        "legenda" => Incoming::Captions {
            lines: v["linhas"].as_array().map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| crate::model::ellipsize(s, 160)).filter(|s| !s.is_empty()).take(2).collect()).unwrap_or_default(),
            translating: v["traduzindo"].as_bool().unwrap_or(false),
        },
        _ => return None,
    })
}

/// A barra aparece com o Orion ouvindo, transcrevendo, pensando ou falando.
pub fn voice_active(status: &str) -> bool {
    matches!(status, "starting" | "recording" | "transcribing" | "thinking" | "speaking")
}

/// Rótulo curto da barra.
pub fn voice_label(status: &str, en: bool) -> &'static str {
    match (status, en) {
        ("starting" | "recording", false) => "Ouvindo",
        ("starting" | "recording", true) => "Listening",
        ("transcribing", false) => "Transcrevendo",
        ("transcribing", true) => "Transcribing",
        ("thinking", false) => "Pensando",
        ("thinking", true) => "Thinking",
        ("speaking", false) => "Falando",
        ("speaking", true) => "Speaking",
        (_, false) => "Voz",
        (_, true) => "Voice",
    }
}

/// Altura de cada barra (0 a 1) a partir das 8 faixas: graves no meio, agudos nas pontas, espelhado,
/// com compressão (voz baixa ainda mexe) e um mínimo para a barra nunca sumir.
pub fn wave_bars(bands: &[f32; 8], n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    let mid = (n as f32 - 1.0) / 2.0;
    (0..n)
        .map(|i| {
            // 0 no centro, 1 nas pontas: posição contínua sobre as faixas
            let d = if mid > 0.0 { ((i as f32 - mid).abs() / mid).min(1.0) } else { 0.0 };
            let pos = d * 7.0;
            let (lo, hi) = (pos.floor() as usize, (pos.ceil() as usize).min(7));
            let t = pos - lo as f32;
            let v = bands[lo] * (1.0 - t) + bands[hi] * t;
            // as faixas vão de 0 a ~4; a fala comum fica entre 0,05 e 1
            let h = (v.max(0.0) * 2.2).sqrt().min(1.0);
            // as pontas descem um pouco, para a onda ter forma de envelope
            let envelope = 1.0 - 0.35 * d * d;
            (h * envelope).max(0.06)
        })
        .collect()
}

#[derive(Clone)]
struct Launch {
    kind: Kind,
    english: bool,
    inbox: Arc<Mutex<Option<UnboundedReceiver<Incoming>>>>,
    /// Prévia (`--overlay=voz|legenda`) sem o principal.
    preview: bool,
}

impl PartialEq for Launch {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inbox, &other.inbox) && self.kind == other.kind
    }
}

/// Lê a linha `init` e passa a entregar as mensagens seguintes por um canal.
fn connect() -> Result<(Value, UnboundedReceiver<Incoming>), String> {
    use std::io::BufRead;
    let mut first = String::new();
    std::io::stdin().lock().read_line(&mut first).map_err(|e| e.to_string())?;
    let init: Value = serde_json::from_str(first.trim()).map_err(|e| e.to_string())?;
    let init = init.get("init").cloned().ok_or("falta a linha init")?;
    let (tx, rx) = unbounded_channel();
    std::thread::spawn(move || {
        for v in orion_ui::ipc::json_lines(std::io::stdin().lock()) {
            if let Some(m) = parse_incoming(&v) {
                if tx.send(m).is_err() {
                    break;
                }
            }
        }
    });
    Ok((init, rx))
}

/// Pedido ao principal (não espera resposta).
fn notify(op: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", serde_json::json!({"id":0,"op":op,"arg":{}}));
    let _ = out.flush();
}

/// Abre a janela. Filho do principal com [`CHILD_ENV`]; prévia com `--overlay=voz|legenda [--en]`.
pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let preview_kind = args.iter().find_map(|a| a.strip_prefix("--overlay=")).and_then(Kind::parse);
    let mut launch = Launch { kind: preview_kind.unwrap_or(Kind::Voice), english: args.iter().any(|a| a == "--en"), inbox: Default::default(), preview: preview_kind.is_some() };
    if !launch.preview {
        match connect() {
            Ok((init, rx)) => {
                launch.english = init["english"].as_bool().unwrap_or(false);
                match init["kind"].as_str().and_then(Kind::parse) {
                    Some(k) => launch.kind = k,
                    None => return eprintln!("orion-sobreposicao: tipo desconhecido"),
                }
                *launch.inbox.lock().unwrap() = Some(rx);
            }
            Err(e) => return eprintln!("orion-sobreposicao: {e}"),
        }
    }
    let (w, h) = match (launch.preview, launch.kind) {
        // prévia: um pedaço de área de trabalho com a janela no rodapé
        (true, _) => (960.0, 400.0),
        (false, Kind::Voice) => HUD_SIZE,
        (false, Kind::Captions) => (900.0, CAPTION_HEIGHT),
    };
    let window = WindowBuilder::new()
        .with_title("Orion")
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(!launch.preview)
        .with_always_on_top(!launch.preview)
        .with_focused(launch.preview)
        .with_visible(launch.preview)
        .with_inner_size(LogicalSize::new(w, h));
    #[cfg(windows)]
    let window = {
        use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
        window.with_skip_taskbar(true)
    };
    let backdrop = if launch.preview { PREVIEW_CSS } else { "html,body{background:transparent!important;overflow:hidden}" };
    let head = orion_ui::head_html(&format!("{}{backdrop}", crate::CSS));
    let cfg = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color(if launch.preview { (24, 26, 30, 255) } else { (0, 0, 0, 0) })
        .with_data_directory(std::env::temp_dir().join("orion-sobreposicao-webview"))
        .with_custom_head(head);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

/// Coloca a janela no rodapé do monitor, centrada; `gap` é a distância da borda de baixo.
fn place(w: &DesktopContext, size: (f64, f64), gap: f64, click_through: bool) {
    let (mut ww, hh) = size;
    if let Some(m) = w.current_monitor().or_else(|| w.primary_monitor()) {
        let scale = m.scale_factor();
        let (msize, mpos) = (m.size().to_logical::<f64>(scale), m.position().to_logical::<f64>(scale));
        if click_through {
            // legenda: até 70% da largura do monitor, sem passar de 1100 px
            ww = (msize.width * 0.7).clamp(420.0, 1100.0);
        }
        w.set_inner_size(LogicalSize::new(ww, hh));
        w.set_outer_position(LogicalPosition::new(mpos.x + (msize.width - ww) / 2.0, mpos.y + msize.height - hh - gap));
    }
    if click_through {
        let _ = w.set_ignore_cursor_events(true);
    }
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        orion_platform::style_overlay_window(w.hwnd(), click_through);
    }
}

/// Fundo da prévia: uma janela clara qualquer sobre a área de trabalho, para ver a pílula e a legenda por cima.
const PREVIEW_CSS: &str = "html,body{overflow:hidden}.pvo{position:fixed;inset:0;background:linear-gradient(160deg,#2b3442,#1a1f27)}\
.pvo-win{position:absolute;left:60px;right:60px;top:36px;bottom:70px;border-radius:10px;background:#f3f4f6;box-shadow:0 20px 50px -20px #000;padding:28px 34px;color:#1f2937;font:14px/1.6 var(--font)}\
.pvo-win h1{font:600 18px var(--font)!important;color:#111827!important;margin:0 0 10px}.pvo-win p{margin:0 0 8px;color:#4b5563}\
.pvo-box{position:absolute;left:50%;transform:translateX(-50%) translateZ(0)}";

#[component]
fn App() -> Element {
    let launch = use_context::<Launch>();
    let body = match launch.kind {
        Kind::Voice => rsx! { VoiceOverlay { launch: launch.clone() } },
        Kind::Captions => rsx! { CaptionOverlay { launch: launch.clone() } },
    };
    if !launch.preview {
        return body;
    }
    let (w, h, bottom) = match launch.kind {
        Kind::Voice => (HUD_SIZE.0, HUD_SIZE.1, 24.0),
        Kind::Captions => (820.0, CAPTION_HEIGHT, 8.0),
    };
    rsx! {
        div { class: "pvo",
            div { class: "pvo-win",
                h1 { "Reunião de planejamento" }
                p { "Pauta: escopo da primeira versão, revisão do time de produto e datas de entrega." }
                p { "Notas da última semana, decisões em aberto e quem fica com cada parte." }
            }
            div { class: "pvo-box", style: "width:{w}px;height:{h}px;bottom:{bottom}px", {body} }
        }
    }
}

#[component]
fn VoiceOverlay(launch: Launch) -> Element {
    let window = use_window();
    let mut status = use_signal(|| if launch.preview { "recording".to_string() } else { String::new() });
    let mut can_stop = use_signal(|| true);
    let mut bands = use_signal(|| if launch.preview { [0.9f32, 0.7, 0.5, 0.35, 0.22, 0.12, 0.06, 0.03] } else { [0.0f32; 8] });
    {
        let window = window.clone();
        let inbox = launch.inbox.clone();
        use_future(move || {
            let (window, inbox) = (window.clone(), inbox.clone());
            async move {
                let Some(mut rx) = inbox.lock().unwrap().take() else { return };
                let mut shown = false;
                while let Some(m) = rx.recv().await {
                    match m {
                        Incoming::Voice { status: s, stoppable: p } => {
                            let on = voice_active(&s);
                            if on && !shown {
                                place(&window, HUD_SIZE, 96.0, false);
                            }
                            if on != shown {
                                window.set_visible(on);
                                shown = on;
                            }
                            if !on {
                                bands.set([0.0; 8]);
                            }
                            status.set(s);
                            can_stop.set(p);
                        }
                        Incoming::Level(b) => bands.set(b),
                        Incoming::Captions { .. } => {}
                    }
                }
                // o principal fechou o canal: a janela fecha junto em vez de ficar órfã
                window.close();
            }
        });
    }
    let st = status();
    let en = launch.english;
    let b = bands();
    // sem nível (transcrevendo, pensando, ou a fala do Orion sem medição) a onda respira devagar
    let waiting = matches!(st.as_str(), "transcribing" | "thinking") || (st == "speaking" && b.iter().all(|x| *x == 0.0));
    let heights = if waiting { vec![0.12; BARS] } else { wave_bars(&b, BARS) };
    let label = voice_label(&st, en);
    let drag = window.clone();
    rsx! {
        div { class: "ihud-wrap",
            div { class: if waiting { "ihud wait" } else { "ihud" }, "data-st": "{st}",
                onmousedown: move |_| drag.drag(),
                div { class: "ihud-wave", "aria-hidden": "true",
                    for (k, h) in heights.iter().enumerate() {
                        i { key: "{k}", style: "--h:{h:.3};--k:{k}" }
                    }
                }
                span { class: "ihud-txt", "{label}" }
                if can_stop() {
                    button { class: "ihud-x", title: crate::ui::tr(en, "Parar", "Stop"),
                        onmousedown: move |e| e.stop_propagation(),
                        onclick: move |_| notify("parar"),
                        svg { view_box: "0 0 16 16", width: "12", height: "12", path { d: "M4 4l8 8M12 4l-8 8" } }
                    }
                }
            }
        }
    }
}

#[component]
fn CaptionOverlay(launch: Launch) -> Element {
    let window = use_window();
    let preview = launch.preview;
    let mut lines = use_signal(move || {
        if preview {
            vec!["Então a proposta é fechar a primeira versão até sexta.".to_string(), "Isso, e a revisão fica com o time de produto na segunda.".to_string()]
        } else {
            Vec::new()
        }
    });
    let mut translating = use_signal(|| false);
    {
        let window = window.clone();
        let inbox = launch.inbox.clone();
        use_future(move || {
            let (window, inbox) = (window.clone(), inbox.clone());
            async move {
                let Some(mut rx) = inbox.lock().unwrap().take() else { return };
                let mut shown = false;
                while let Some(m) = rx.recv().await {
                    if let Incoming::Captions { lines: l, translating: t } = m {
                        let on = !l.is_empty();
                        if on && !shown {
                            place(&window, (900.0, CAPTION_HEIGHT), 64.0, true);
                        }
                        if on != shown {
                            window.set_visible(on);
                            shown = on;
                        }
                        lines.set(l);
                        translating.set(t);
                    }
                }
                window.close();
            }
        });
    }
    let l = lines();
    let n = l.len();
    let en = launch.english;
    rsx! {
        div { class: "ileg",
            if translating() {
                span { class: "ileg-tag", {crate::ui::tr(en, "Tradução para o inglês", "English translation")} }
            }
            for (k, line) in l.iter().enumerate() {
                p { key: "{k}-{line}", class: if k + 1 < n { "old" } else { "" }, "{line}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn onda_espelhada_com_graves_no_meio() {
        let b = wave_bars(&[1.0, 0.6, 0.3, 0.1, 0.05, 0.02, 0.0, 0.0], BARS);
        assert_eq!(b.len(), BARS);
        let mid = BARS / 2;
        assert!(b[mid] > b[0], "graves no meio: {b:?}");
        for i in 0..BARS {
            assert!((b[i] - b[BARS - 1 - i]).abs() < 1e-6, "espelhada");
            assert!((0.06..=1.0).contains(&b[i]));
        }
        assert!(wave_bars(&[0.0; 8], 9).iter().all(|h| (*h - 0.06).abs() < 1e-6), "silêncio fica no mínimo");
        assert!(wave_bars(&[0.0; 8], 0).is_empty());
    }

    #[test]
    fn mensagens_do_principal() {
        assert_eq!(parse_incoming(&json!({"ev":"voz","status":"recording","parar":true})), Some(Incoming::Voice { status: "recording".into(), stoppable: true }));
        let Some(Incoming::Level(b)) = parse_incoming(&json!({"ev":"nivel","b":[9.0,-1,0.5]})) else { panic!() };
        assert_eq!(b[..3], [4.0, 0.0, 0.5], "valores fora da faixa são cortados");
        let Some(Incoming::Captions { lines, translating }) = parse_incoming(&json!({"ev":"legenda","linhas":["a","","b","c"],"traduzindo":true})) else { panic!() };
        assert_eq!(lines, vec!["a", "b"], "vazias saem e ficam no máximo duas");
        assert!(translating);
        assert!(parse_incoming(&json!({"ev":"outro"})).is_none());
    }

    #[test]
    fn rotulos_e_estados() {
        assert!(voice_active("speaking") && !voice_active("idle") && !voice_active(""));
        assert_eq!(voice_label("recording", false), "Ouvindo");
        assert_eq!(voice_label("thinking", true), "Thinking");
    }
}
