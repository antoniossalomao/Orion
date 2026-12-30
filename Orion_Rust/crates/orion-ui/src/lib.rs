//! Base visual compartilhada das janelas em Dioxus Desktop (WebView2): instalador e primeiro uso.
//!
//! Reúne o CSS (`assets/ui.css`), as fontes Geist embutidas, a constelação em canvas (`assets/sky.js`),
//! a janela sem moldura de 960×600 e os componentes comuns: barra de título, painel do céu com o
//! selo "por OBELYX", barra de etapas e rodapé.

pub mod ipc;

use dioxus::desktop::tao::window::Icon;
use dioxus::desktop::{use_window, Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;

pub const CSS: &str = include_str!("../assets/ui.css");
/// Camada final de movimento, foco, toque e rolagem: entra depois do CSS de cada tela.
pub const MOTION_CSS: &str = include_str!("../assets/motion.css");
/// Componentes da Stackyard (Obelyx) adaptados ao Orion: holofote, dica, indicador deslizante e borda de luz.
pub const STACKYARD_CSS: &str = include_str!("../assets/stackyard.css");
pub const STACKYARD_JS: &str = include_str!("../assets/stackyard.js");
/// Foco nas camadas: entra no menu ou diálogo que abre, Tab circula dentro, setas nos menus e volta ao fechar.
pub const KEYBOARD_JS: &str = include_str!("../assets/keyboard.js");
pub const SKY_JS: &str = include_str!("../assets/sky.js");
/// Pausa dos laços de animação com a janela escondida ou minimizada (veja `use_pause_when_hidden`).
pub const PAUSE_JS: &str = include_str!("../assets/pausa.js");
/// Símbolo Obelyx (assets/obelyx/favicon.svg): selo "por OBELYX".
pub const OBELYX_SVG: &str = include_str!("../../../../assets/obelyx/favicon.svg");
const GEIST: &[u8] = include_bytes!("../assets/fonts/geist-latin-wght-normal.woff2");
const GEIST_MONO: &[u8] = include_bytes!("../assets/fonts/geist-mono-latin-wght-normal.woff2");

/// O Telegram está fora por enquanto (M3 adiada em 20/12/2026): as janelas escondem o que é dele.
/// Anda junto com `orion_core::channels::TELEGRAM_LIGADO`; para religar, troque os dois para `true`.
pub const TELEGRAM_LIGADO: bool = false;

pub const WINDOW_W: f64 = 960.0;
pub const WINDOW_H: f64 = 600.0;

/// As 3 estrelas do Cinturão: marca do Orion na barra de título.
pub const BELT_SVG: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect width="24" height="24" rx="6" fill="#05080f"/><path d="M6 15.5L12 12l6 -3.5" stroke="#8fabff" stroke-opacity=".5" stroke-width=".8" fill="none"/><circle cx="6" cy="15.5" r="1.5" fill="#eef2ff"/><circle cx="12" cy="12" r="1.8" fill="#eef2ff"/><circle cx="18" cy="8.5" r="1.5" fill="#eef2ff"/></svg>"##;

/// Base64 padrão para embutir as fontes no HTML (a janela não depende de rede nem de fontes instaladas).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// `<head>` da janela: fontes embutidas, CSS base, CSS da tela (`extra_css`) e a constelação.
pub fn head_html(extra_css: &str) -> String {
    let fonts = format!(
        "@font-face{{font-family:Geist;font-weight:100 900;src:url(data:font/woff2;base64,{}) format('woff2')}}@font-face{{font-family:'Geist Mono';font-weight:100 900;src:url(data:font/woff2;base64,{}) format('woff2')}}",
        base64(GEIST),
        base64(GEIST_MONO)
    );
    format!("<meta charset=\"utf-8\"><style>{fonts}{CSS}{extra_css}{STACKYARD_CSS}{MOTION_CSS}</style><script>{PAUSE_JS}</script><script>{SKY_JS}</script><script>{STACKYARD_JS}</script><script>{KEYBOARD_JS}</script>")
}

/// Pasta única de dados do WebView2 para todas as janelas do Orion (principal, ilha, sobreposições,
/// Configurações, primeiro uso). Com a mesma pasta e as mesmas opções de ambiente, o WebView2 junta os
/// processos de todas num só grupo (um navegador, uma GPU, um utilitário de rede) em vez de um grupo por
/// janela. O nome continua o da janela principal para ela não perder o que guardou (a escolha do grafo
/// na placa de vídeo, em `localStorage`). O instalador fica de fora: pode rodar como administrador, e o
/// WebView2 recusa dividir a pasta entre níveis de permissão diferentes.
pub fn webview_data_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(SHARED_WEBVIEW_DIR)
}

const SHARED_WEBVIEW_DIR: &str = "orion-main-webview";

/// Pastas de WebView2 por janela das versões anteriores, que a pasta única substituiu.
pub const OLD_WEBVIEW_DIRS: [&str; 5] = ["orion-island-webview", "orion-sobreposicao-webview", "orion-settings-webview", "orion-onboarding-webview", "orion-inicio-webview"];

/// Apaga, sem esperar e sem reclamar, as pastas antigas de WebView2 por janela. Uma que ainda esteja
/// em uso (processo antigo aberto) falha agora e sai na próxima abertura.
pub fn remove_old_webview_dirs() {
    let _ = std::thread::Builder::new().name("orion-webview-limpeza".into()).spawn(|| {
        let tmp = std::env::temp_dir();
        for name in OLD_WEBVIEW_DIRS {
            let dir = tmp.join(name);
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    });
}

/// Pausa as animações da janela (esfera, céu, constelação, grafo) enquanto ela está escondida ou
/// minimizada, e as solta quando volta. Chame uma vez no componente raiz de cada janela.
///
/// Escondida (bandeja, ilha e sobreposições recolhidas, presença na mesa): os laços em JavaScript param
/// de agendar quadros (`assets/pausa.js`). Minimizada: além disso o WebView fica invisível para o
/// WebView2, que deixa de compor a página e pode devolver memória. A conferência é feita no fim de cada
/// volta do laço de eventos, então pega também o que o próprio Dioxus esconde ou mostra; janela parada
/// não acorda o laço, e a conferência custa duas chamadas leves ao sistema.
pub fn use_pause_when_hidden() {
    let window = use_window();
    let state = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(PauseState::default())));
    // Antes do primeiro desenho a página ainda não tem o script: só avisa depois dele.
    use_effect({
        let state = state.clone();
        move || {
            let mut s = state.get();
            s.ready = true;
            s.sent = None;
            state.set(s);
        }
    });
    let id = window.id();
    dioxus::desktop::use_wry_event_handler(move |event, _| {
        use dioxus::desktop::tao::event::{Event, WindowEvent};
        let relevant = match event {
            Event::MainEventsCleared => true,
            Event::WindowEvent { window_id, event: WindowEvent::Resized(_), .. } => *window_id == id,
            _ => false,
        };
        if !relevant {
            return;
        }
        let mut s = state.get();
        if !s.ready {
            return;
        }
        let now = Visibility { hidden: !window.is_visible(), minimized: window.is_minimized() };
        if s.sent == Some(now) {
            return;
        }
        if s.webview_hidden != now.minimized {
            // O WebView nasce visível; só muda ao minimizar e volta assim que a janela sai do ícone,
            // antes do primeiro quadro restaurado, para a página não aparecer em branco.
            let _ = window.webview.set_visible(!now.minimized);
            s.webview_hidden = now.minimized;
        }
        let _ = window.webview.evaluate_script(&pause_script(now.paused()));
        s.sent = Some(now);
        state.set(s);
    });
}

#[derive(Clone, Copy, Default)]
struct PauseState {
    ready: bool,
    sent: Option<Visibility>,
    webview_hidden: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Visibility {
    hidden: bool,
    minimized: bool,
}

impl Visibility {
    fn paused(self) -> bool {
        self.hidden || self.minimized
    }
}

/// Script que liga ou solta a pausa; grava a marca também quando `pausa.js` ainda não rodou.
fn pause_script(paused: bool) -> String {
    format!("window.__orionOculta={paused};window.OrionPausa&&OrionPausa.definir({paused});")
}

/// Janela sem borda de 960×600, com o ícone do Orion, fundo escuro e dados do WebView em `data_dir`.
pub fn window_config(title: &str, data_dir: std::path::PathBuf, extra_css: &str) -> Config {
    let icon = Icon::from_rgba(orion_sky::generate_belt_icon_rgba(64), 64, 64).ok();
    let window = WindowBuilder::new()
        .with_title(title)
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(WINDOW_W, WINDOW_H))
        .with_window_icon(icon);
    Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((10, 11, 13, 255))
        .with_data_directory(data_dir)
        .with_custom_head(head_html(extra_css))
}

#[cfg(windows)]
pub fn round_corners(window: &dioxus::desktop::DesktopContext) {
    use dioxus::desktop::tao::platform::windows::WindowExtWindows;
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const std::ffi::c_void, size: u32) -> i32;
    }
    // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2: cantos arredondados do Windows 11 com sombra.
    let round: u32 = 2;
    unsafe {
        let _ = DwmSetWindowAttribute(window.hwnd(), 33, &round as *const u32 as *const _, 4);
    }
}

#[cfg(not(windows))]
pub fn round_corners(_window: &dioxus::desktop::DesktopContext) {}

/// Centraliza a janela no monitor onde ela abriu.
pub fn center(window: &dioxus::desktop::DesktopContext) {
    if let Some(m) = window.current_monitor() {
        let scale = m.scale_factor();
        let size = m.size().to_logical::<f64>(scale);
        let pos = m.position().to_logical::<f64>(scale);
        let x = pos.x + (size.width - WINDOW_W) / 2.0;
        let y = pos.y + (size.height - WINDOW_H) / 2.0;
        window.set_outer_position(dioxus::desktop::LogicalPosition::new(x.max(0.0), y.max(0.0)));
    }
}

/// Barra de título própria: marca, nome, versão, minimizar, maximizar (só em janela que muda de tamanho) e fechar.
/// Com `maximizable`, dois cliques seguidos na barra também maximizam ou restauram, como no Windows.
#[component]
pub fn TitleBar(title: String, version: String, on_close: EventHandler<()>, #[props(default)] maximizable: bool) -> Element {
    let window = use_window();
    let mut maximized = use_signal({
        let w = window.clone();
        move || w.is_maximized()
    });
    // maximizar pelo sistema (Win + seta, arrastar para o topo) também troca o ícone
    let id = window.id();
    let w_ev = window.clone();
    dioxus::desktop::use_wry_event_handler(move |event, _| {
        if let dioxus::desktop::tao::event::Event::WindowEvent { window_id, event: dioxus::desktop::tao::event::WindowEvent::Resized(_), .. } = event {
            if *window_id == id {
                let now = w_ev.is_maximized();
                if *maximized.peek() != now {
                    maximized.set(now);
                }
            }
        }
    });
    let last_down = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(None::<std::time::Instant>)));
    let (w_min, w_drag, w_max) = (window.clone(), window.clone(), window);
    let w_toggle = w_max.clone();
    let mut toggle = move || {
        let now = !w_toggle.is_maximized();
        w_toggle.set_maximized(now);
        maximized.set(now);
    };
    let mut toggle_bar = toggle.clone();
    let is_max = *maximized.read();
    rsx! {
        div { class: "bar",
            onmousedown: move |e| {
                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                    return;
                }
                let agora = std::time::Instant::now();
                let duplo = maximizable && last_down.get().is_some_and(|t| agora.duration_since(t) < std::time::Duration::from_millis(450));
                if duplo {
                    last_down.set(None);
                    toggle_bar();
                } else {
                    last_down.set(Some(agora));
                    w_drag.drag();
                }
            },
            div { class: "brand",
                span { dangerous_inner_html: BELT_SVG }
                b { "{title}" }
                span { "v{version}" }
            }
            div { class: "ctl", onmousedown: move |e| e.stop_propagation(),
                button { aria_label: "Minimizar", title: "Minimizar", onclick: move |_| w_min.set_minimized(true),
                    svg { view_box: "0 0 10 10", path { d: "M0 5h10" } }
                }
                if maximizable {
                    button { aria_label: if is_max { "Restaurar" } else { "Maximizar" }, title: if is_max { "Restaurar" } else { "Maximizar" }, onclick: move |_| toggle(),
                        if is_max {
                            svg { view_box: "0 0 10 10", path { d: "M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" } }
                        } else {
                            svg { view_box: "0 0 10 10", path { d: "M.5 .5h9v9h-9z" } }
                        }
                    }
                }
                button { class: "x", aria_label: "Fechar", title: "Fechar", onclick: move |_| on_close.call(()),
                    svg { view_box: "0 0 10 10", path { d: "M0 0l10 10M10 0L0 10" } }
                }
            }
        }
    }
}

/// Painel do céu: constelação em canvas, wordmark ORION, selo "por OBELYX" e a legenda da etapa.
#[component]
pub fn SkyPane(by: String, counter: String, star: String) -> Element {
    rsx! {
        div { class: "sky",
            canvas { id: "sky" }
            div { class: "cap" }
            div { class: "meta",
                div {
                    div { class: "word", "Orion" }
                    div { class: "by",
                        span { dangerous_inner_html: OBELYX_SVG }
                        "{by} " b { "Obelyx" }
                    }
                }
                div { class: "caption",
                    "{counter}"
                    i { key: "{star}", "{star}" }
                }
            }
        }
    }
}

/// Barra de etapas: `total` segmentos; os anteriores a `step` (1 a `total`) ficam preenchidos.
#[component]
pub fn Steps(step: usize, total: usize, all_done: bool) -> Element {
    rsx! {
        div { class: "steps",
            for i in 1..=total {
                i { class: if i < step || (i == total && all_done) { "done" } else if i == step { "now" } else { "" } }
            }
        }
    }
}

/// Contraste AA (WCAG 2.2, F01.27): texto comum pede 4,5:1 contra o fundo em que aparece.
#[cfg(test)]
mod contraste {
    /// Valor de um token de cor do `:root` de `ui.css` (`#rrggbb`).
    fn token(nome: &str) -> [f64; 3] {
        let chave = format!("{nome}: #");
        let i = super::CSS.find(&chave).unwrap_or_else(|| panic!("token {nome} sumiu do ui.css")) + chave.len();
        hex(&super::CSS[i..i + 6])
    }

    fn hex(h: &str) -> [f64; 3] {
        let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).expect("cor em hexadecimal") as f64;
        [c(0), c(2), c(4)]
    }

    /// Cor `cima` com opacidade `alfa` sobre `baixo`, como o navegador compõe.
    fn sobre(cima: [f64; 3], alfa: f64, baixo: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|i| cima[i] * alfa + baixo[i] * (1.0 - alfa))
    }

    fn luminancia(c: [f64; 3]) -> f64 {
        let l = |v: f64| {
            let v = v / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
    }

    fn razao(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (x, y) = (luminancia(a), luminancia(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn textos_dos_tokens_passam_no_aa_em_todas_as_superficies() {
        let superficies = ["--bg", "--surf", "--raise"];
        for texto in ["--ink", "--ink2", "--mute", "--acc", "--ok", "--warn", "--danger"] {
            for fundo in superficies {
                let r = razao(token(texto), token(fundo));
                assert!(r >= 4.5, "{texto} sobre {fundo}: {r:.2}:1, abaixo de 4,5:1");
            }
        }
    }

    #[test]
    fn texto_apagado_aguenta_hover_e_vidro() {
        // linha de lista em hover (branco 6% sobre o painel) e campo de busca da Memória
        let hover = sobre([255.0; 3], 0.06, token("--surf"));
        assert!(razao(token("--mute"), hover) >= 4.5);
        assert!(razao(token("--mute"), hex("1a1d20")) >= 4.5);
        // F01.10: a camada do Mica e do Acrylic (.76) sobre um cinza médio do sistema
        let vidro = sobre(hex("0d0f12"), 0.76, hex("5a5a5a"));
        assert!(razao(token("--mute"), vidro) >= 4.5);
    }

    #[test]
    fn acento_como_fundo_e_como_texto() {
        assert!(razao(token("--acc-ink"), token("--acc")) >= 4.5, "texto do botão principal");
        let chip = sobre(token("--acc"), 0.12, token("--raise"));
        assert!(razao(token("--acc-text"), chip) >= 4.5, "texto de acento no fundo do acento");
    }
}

#[cfg(test)]
mod pausa {
    use super::*;

    #[test]
    fn pasta_unica_nao_e_nenhuma_das_antigas() {
        let dir = webview_data_dir();
        assert!(dir.ends_with(SHARED_WEBVIEW_DIR));
        assert!(!OLD_WEBVIEW_DIRS.contains(&SHARED_WEBVIEW_DIR), "a limpeza apagaria a pasta em uso");
    }

    #[test]
    fn escondida_ou_minimizada_pausa() {
        let v = |hidden, minimized| Visibility { hidden, minimized }.paused();
        assert!(!v(false, false));
        assert!(v(true, false));
        assert!(v(false, true));
        assert!(v(true, true));
    }

    #[test]
    fn script_grava_a_marca_mesmo_sem_pausa_js() {
        assert_eq!(pause_script(true), "window.__orionOculta=true;window.OrionPausa&&OrionPausa.definir(true);");
        assert!(pause_script(false).contains("definir(false)"));
    }

    #[test]
    fn head_carrega_a_pausa_antes_dos_lacos() {
        let head = head_html("");
        let pausa = head.find("window.OrionPausa").expect("pausa.js no head");
        let sky = head.find(SKY_JS).expect("sky.js no head");
        assert!(pausa < sky);
    }
}
