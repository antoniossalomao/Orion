//! Interface do instalador em Dioxus Desktop (WebView2 no Windows).
//!
//! HTML/CSS em `assets/setup.css`, constelação em canvas 2D (`assets/sky.js`) na densidade real da tela.
//! O estado e a lógica de instalação continuam em `crate::state`.

use crate::i18n::{format_gb, install_step_texts, star_name, step_counter, texts};
use crate::state::{Effect, SetupState};
use crate::system::{ModelCategory, PcInfo, StepItemStatus};
use dioxus::desktop::tao::window::Icon;
use dioxus::desktop::{use_window, Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use std::time::{Duration, Instant};

const CSS: &str = include_str!("../../assets/setup.css");
const SKY_JS: &str = include_str!("../../assets/sky.js");
/// Símbolo Obelyx (assets/obelyx/favicon.svg): selo "por OBELYX".
const OBELYX_SVG: &str = include_str!("../../../../../assets/obelyx/favicon.svg");

const GEIST: &[u8] = include_bytes!("../../assets/fonts/geist-latin-wght-normal.woff2");
const GEIST_MONO: &[u8] = include_bytes!("../../assets/fonts/geist-mono-latin-wght-normal.woff2");

/// Base64 padrão para embutir as fontes no HTML (o instalador não depende de rede nem de fontes instaladas).
fn base64(data: &[u8]) -> String {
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

pub const WINDOW_W: f64 = 960.0;
pub const WINDOW_H: f64 = 600.0;

/// Opções de abertura (linha de comando).
#[derive(Clone)]
pub struct Launch {
    pub pc: PcInfo,
    /// `true` na prévia: nada é gravado no sistema.
    pub dry_run: bool,
    /// Etapa inicial (`--step=N`), usada para capturas de tela.
    pub start_step: usize,
    pub sound: bool,
}

/// Abre a janela do instalador e só volta quando ela fecha.
pub fn run(launch: Launch) {
    let fonts = format!(
        "@font-face{{font-family:Geist;font-weight:100 900;src:url(data:font/woff2;base64,{}) format('woff2')}}@font-face{{font-family:'Geist Mono';font-weight:100 900;src:url(data:font/woff2;base64,{}) format('woff2')}}",
        base64(GEIST),
        base64(GEIST_MONO)
    );
    let head = format!("<meta charset=\"utf-8\"><style>{fonts}{CSS}</style><script>{SKY_JS}</script>");
    let icon = {
        let rgba = crate::sky::generate_belt_icon_rgba(64);
        Icon::from_rgba(rgba, 64, 64).ok()
    };
    let window = WindowBuilder::new()
        .with_title("Orion Setup")
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(WINDOW_W, WINDOW_H))
        .with_window_icon(icon);
    let cfg = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((10, 11, 13, 255))
        .with_data_directory(std::env::temp_dir().join("orion-setup-webview"))
        .with_custom_head(head);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

fn apply(effect: Effect, window: &dioxus::desktop::DesktopContext) {
    if effect == Effect::CloseWindow {
        window.close();
    }
}

#[cfg(windows)]
fn round_corners(window: &dioxus::desktop::DesktopContext) {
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
fn round_corners(_window: &dioxus::desktop::DesktopContext) {}

fn center(window: &dioxus::desktop::DesktopContext) {
    if let Some(m) = window.current_monitor() {
        let scale = m.scale_factor();
        let size = m.size().to_logical::<f64>(scale);
        let pos = m.position().to_logical::<f64>(scale);
        let x = pos.x + (size.width - WINDOW_W) / 2.0;
        let y = pos.y + (size.height - WINDOW_H) / 2.0;
        window.set_outer_position(dioxus::desktop::LogicalPosition::new(x.max(0.0), y.max(0.0)));
    }
}

#[component]
fn App() -> Element {
    let launch = consume_context::<Launch>();
    let window = use_window();
    let mut st = use_signal(move || {
        let mut s = if launch.sound {
            SetupState::new_with_sound(launch.pc.clone(), launch.dry_run)
        } else {
            SetupState::new(launch.pc.clone(), launch.dry_run)
        };
        if launch.start_step > 1 {
            s.go_to_step(launch.start_step);
        }
        s
    });

    {
        let window = window.clone();
        use_hook(move || {
            center(&window);
            round_corners(&window);
        });
    }

    // Progresso da instalação: só acorda a interface enquanto há algo acontecendo.
    {
        let window = window.clone();
        use_future(move || {
            let window = window.clone();
            async move {
                let mut last = Instant::now();
                loop {
                    tokio::time::sleep(Duration::from_millis(33)).await;
                    let now = Instant::now();
                    let dt = now.duration_since(last).as_secs_f32().min(0.1);
                    last = now;
                    if st.peek().needs_tick() {
                        let effect = st.write().tick_dt(dt);
                        apply(effect, &window);
                    }
                }
            }
        });
    }

    // Constelação: acende as estrelas conforme as etapas.
    use_effect(move || {
        let lit = st.read().lit;
        document::eval(&format!("window.orionSky&&window.orionSky.setLit({lit});"));
    });

    let s = st.read();
    let step = s.step;

    let key_window = window.clone();
    let onkey = move |e: KeyboardEvent| match e.key() {
        Key::Enter => {
            let effect = st.write().advance();
            apply(effect, &key_window);
        }
        Key::Escape => {
            let effect = st.write().request_close();
            apply(effect, &key_window);
        }
        _ => {}
    };

    let w_min = window.clone();
    let w_drag = window.clone();
    let w_close = window.clone();

    rsx! {
        div { class: "shell", tabindex: "0", autofocus: true, onkeydown: onkey,
            div { class: "bar", onmousedown: move |_| w_drag.drag(),
                div { class: "brand",
                    span { dangerous_inner_html: BELT_SVG }
                    b { "Orion Setup" }
                    span { "v{env!(\"CARGO_PKG_VERSION\")}" }
                }
                div { class: "ctl", onmousedown: move |e| e.stop_propagation(),
                    button { aria_label: "Minimizar", onclick: move |_| w_min.set_minimized(true),
                        svg { view_box: "0 0 10 10", path { d: "M0 5h10" } }
                    }
                    button { class: "x", aria_label: "Fechar", onclick: move |_| {
                            let effect = st.write().request_close();
                            apply(effect, &w_close);
                        },
                        svg { view_box: "0 0 10 10", path { d: "M0 0l10 10M10 0L0 10" } }
                    }
                }
            }
            div { class: "body",
                div { class: "sky",
                    canvas { id: "sky" }
                    div { class: "cap" }
                    div { class: "meta",
                        div {
                            div { class: "word", "Orion" }
                            div { class: "by",
                                span { dangerous_inner_html: OBELYX_SVG }
                                match s.choices.language {
                                    crate::i18n::Language::PtBr => rsx! { "por " b { "Obelyx" } },
                                    crate::i18n::Language::En => rsx! { "by " b { "Obelyx" } },
                                }
                            }
                        }
                        div { class: "caption",
                            "{step_counter(step as u8, s.choices.language)}"
                            i { key: "{step}", "{star_name(step as u8, s.choices.language)}" }
                        }
                    }
                }
                div { class: "pane",
                    div { class: "steps",
                        for i in 1..=5usize {
                            i { class: if i < step || (i == 5 && s.is_install_completed()) { "done" } else if i == step { "now" } else { "" } }
                        }
                    }
                    div { class: "stage", key: "{step}",
                        match step {
                            1 => rsx! { Step1 { st } },
                            2 => rsx! { Step2 { st } },
                            3 => rsx! { Step3 { st } },
                            4 => rsx! { Step4 { st } },
                            _ => rsx! { Step5 { st } },
                        }
                    }
                    Footer { st }
                }
            }
            if s.confirm_cancel_modal {
                Cancel { st }
            }
        }
    }
}

#[component]
fn Footer(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let window = use_window();
    let s = st.read();
    let caption = match s.step {
        1 => t.s1_footer.to_string(),
        2 => t.s2_footer.to_string(),
        3 => s.pc.step3_footer(s.choices.language),
        4 => t.s4_footer.to_string(),
        _ if s.is_install_completed() => t.s5_footer_done.to_string(),
        _ => String::new(),
    };
    let show_back = s.step > 1 && s.step < 5;
    let label = match s.step {
        4 => t.install,
        5 => t.open_orion,
        _ => t.next,
    };
    let enabled = s.can_go_next();
    let on_step5 = s.step == 5;
    rsx! {
        div { class: "foot",
            span { class: "cap2",
                if s.step == 1 {
                    i { class: "box", svg { view_box: "0 0 10 10", path { d: "M2 5.2l2 2L8 3" } } }
                }
                "{caption}"
            }
            if show_back {
                button { class: "btn quiet", onclick: move |_| st.write().prev(), "{t.back}" }
            }
            button { class: "btn primary", disabled: !enabled, onclick: move |_| {
                    let effect = if on_step5 { st.write().open_orion() } else { st.write().advance() };
                    apply(effect, &window);
                },
                "{label}"
                svg { class: "arr", view_box: "0 0 12 12", path { d: "M2 6h8M6.5 2.5L10 6l-3.5 3.5" } }
            }
        }
    }
}

#[component]
fn Step1(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let s = st.read();
    let pc = &s.pc;
    let gpu = if pc.vram_gb == 0 {
        format!("{} · {}", pc.gpu_name, pc.gpu_api)
    } else {
        format!("{} · {} GB · {}", pc.gpu_name, pc.vram_gb, pc.gpu_api)
    };
    let ram = format!("{} GB RAM", pc.ram_gb);
    let hint = pc.amber_hint(s.choices.language);
    rsx! {
        p { class: "eyebrow", "01 / 05 · {t.s1_eyebrow}" }
        h1 { "{t.s1_title}" }
        p { class: "lead", "{t.s1_lead}" }
        div { class: "lang",
            label { class: "label", "{t.s1_lang_label}" }
            button { class: "select", onclick: move |_| st.write().toggle_language(),
                span { "{s.choices.language.label()}" }
                svg { view_box: "0 0 10 10", path { d: "M1 3.5l4 4 4-4" } }
            }
        }
        p { class: "eyebrow sub", "{t.s1_pc_eyebrow}" }
        div { class: "chks",
            Check { label: t.s1_sys_label, value: pc.os_label.clone(), warn: !pc.is_windows_11, icon: IC_SYS }
            Check { label: t.s1_ram_label, value: ram, warn: false, icon: IC_RAM }
            Check { label: t.s1_gpu_label, value: gpu, warn: false, icon: IC_GPU }
            Check { label: t.s1_disk_label, value: pc.disk_summary(), warn: pc.c_drive_low(), icon: IC_DISK }
        }
        if let Some(h) = hint {
            p { class: "hint", "{h}" }
        }
        if !pc.is_windows_11 {
            p { class: "hint bad", "{t.s1_win10_block}" }
        }
    }
}

#[component]
fn Check(label: &'static str, value: String, warn: bool, icon: &'static str) -> Element {
    rsx! {
        div { class: "chk",
            svg { class: "ic", view_box: "0 0 16 16", dangerous_inner_html: icon }
            small { "{label}" }
            span { class: "sep", "·" }
            p { "{value}" }
            i { class: if warn { "dot warn" } else { "dot" } }
        }
    }
}

const IC_SYS: &str = r#"<rect x="2" y="3" width="12" height="8" rx="1.5"/><path d="M6 14h4M8 11v3"/>"#;
const IC_RAM: &str = r#"<rect x="2" y="5" width="12" height="6" rx="1"/><path d="M5 8h.01M8 8h.01M11 8h.01M4 11v2M7 11v2M10 11v2M13 11v2"/>"#;
const IC_GPU: &str = r#"<rect x="2" y="4" width="12" height="8" rx="1.5"/><circle cx="8" cy="8" r="2"/>"#;
const IC_DISK: &str = r#"<rect x="2" y="6" width="12" height="5" rx="1.5"/><path d="M4.5 8.5h.01"/>"#;

#[component]
fn Step2(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let s = st.read();
    let models_hint = s.pc.step2_models_hint(s.choices.language);
    rsx! {
        p { class: "eyebrow", "02 / 05 · {t.s2_eyebrow}" }
        h1 { "{t.s2_title}" }
        div { style: "margin-top:24px",
            Folder { label: t.s2_app_label, value: s.choices.app_dir.display().to_string(), note: t.s2_app_hint.to_string(),
                change: Some((t.change, EventHandler::new(move |_| st.write().cycle_app_dir()))) }
            Folder { label: t.s2_models_label, value: s.choices.models_dir.display().to_string(), note: models_hint,
                change: Some((t.change, EventHandler::new(move |_| st.write().cycle_models_disk()))) }
            Folder { label: t.s2_data_label, value: r"%ProgramData%\Orion".to_string(), note: t.s2_data_hint.to_string(), change: None }
        }
    }
}

#[component]
fn Folder(label: &'static str, value: String, note: String, change: Option<(&'static str, EventHandler<()>)>) -> Element {
    rsx! {
        div { class: "folder",
            label { class: "label", "{label}" }
            div { class: "row",
                div { class: "path", title: "{value}", "{value}" }
                if let Some((text, on)) = change {
                    button { class: "btn ghost", onclick: move |_| on.call(()), "{text}" }
                }
            }
            p { class: "note", "{note}" }
        }
    }
}

#[component]
fn Step3(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let s = st.read();
    let lang = s.choices.language;
    let en = lang == crate::i18n::Language::En;
    let ram = s.pc.ram_gb;
    let visible = s.visible_models();
    let tabs: [(Option<ModelCategory>, &str); 4] = [
        (None, if en { "All" } else { "Todos" }),
        (Some(ModelCategory::Chat), if en { "Chat" } else { "Conversa" }),
        (Some(ModelCategory::Voice), if en { "Voice" } else { "Voz" }),
        (Some(ModelCategory::Vision), if en { "Vision" } else { "Visão" }),
    ];
    let query = s.model_query.clone();
    let count = visible.len();
    rsx! {
        div { class: "s3",
            p { class: "eyebrow", "03 / 05 · {t.s3_eyebrow}" }
            h1 { "{t.s3_title}" }
            div { class: "tools",
                div { class: "search",
                    svg { view_box: "0 0 12 12", circle { cx: "5", cy: "5", r: "3.6" } path { d: "M8 8l3 3" } }
                    input { r#type: "text", placeholder: if en { "Search…" } else { "Buscar…" },
                        value: "{query}", oninput: move |e| st.write().model_query = e.value(), onkeydown: move |e| e.stop_propagation() }
                    if !query.is_empty() {
                        button { class: "clear", aria_label: "Limpar", onclick: move |_| st.write().model_query.clear(), "×" }
                    }
                }
                div { class: "tabs",
                    for (cat, label) in tabs {
                        button { key: "{label}", class: if s.model_category == cat { "tab on" } else { "tab" }, onclick: move |_| st.write().model_category = cat, "{label}" }
                    }
                }
            }
            div { class: "list",
                if count == 0 {
                    p { class: "empty", if en { "No model matches your search." } else { "Nenhum modelo encontrado." } }
                }
                for m in visible {
                    {
                        let id = m.id.clone();
                        let blocked = m.min_ram_gb > ram;
                        let ram_txt = if blocked { format!("RAM ≥{} GB", m.min_ram_gb) } else { format!("RAM ~{} GB", m.ram_gb) };
                        rsx! {
                            button { key: "{m.id}", class: if m.selected { "row on" } else { "row" }, disabled: blocked,
                                onclick: move |_| st.write().toggle_model(&id),
                                span { class: "tick", svg { view_box: "0 0 10 10", path { d: "M2 5.2l2 2L8 3" } } }
                                span { class: "txt",
                                    b { "{m.name}" if m.recommended { i { class: "pill", "{t.s3_rec_badge}" } } }
                                    small { "{m.desc(lang)}" }
                                }
                                span { class: "meta", "{format_gb(m.size_gb, lang)}" br {} "{ram_txt}" }
                            }
                        }
                    }
                }
            }
            div { class: "total",
                span { "{s.choices.total_line_left()}" }
                span { "{t.s3_bg_note}" }
            }
        }
    }
}

#[component]
fn Step4(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let s = st.read();
    let c = &s.choices;
    let wake = c.wake_bundle.clone();
    rsx! {
        p { class: "eyebrow", "04 / 05 · {t.s4_eyebrow}" }
        h1 { "{t.s4_title}" }
        div { class: "opts",
            Opt { text: t.s4_opt_autostart, on: c.start_with_windows, toggle: EventHandler::new(move |_| { let v = st.read().choices.start_with_windows; st.write().choices.start_with_windows = !v; }) }
            Opt { text: t.s4_opt_voice, on: c.enable_voice, toggle: EventHandler::new(move |_| { let v = st.read().choices.enable_voice; st.write().choices.enable_voice = !v; }) }
            Opt { text: t.s4_opt_taskbar, on: c.pin_to_taskbar, toggle: EventHandler::new(move |_| { let v = st.read().choices.pin_to_taskbar; st.write().choices.pin_to_taskbar = !v; }) }
            Opt { text: t.s4_opt_crash, on: c.send_crash_reports, toggle: EventHandler::new(move |_| { let v = st.read().choices.send_crash_reports; st.write().choices.send_crash_reports = !v; }) }
        }
        input { class: "text", r#type: "text", placeholder: "{t.s4_wake_bundle}", value: "{wake}",
            oninput: move |e| st.write().choices.wake_bundle = e.value(),
            onkeydown: move |e| e.stop_propagation() }
        p { class: "hint", style: "margin-top:8px", "{t.s4_wake_hint}" }
    }
}

#[component]
fn Opt(text: (&'static str, &'static str), on: bool, toggle: EventHandler<()>) -> Element {
    rsx! {
        button { class: "opt", role: "switch", aria_checked: "{on}", onclick: move |_| toggle.call(()),
            div { b { "{text.0}" } span { "{text.1}" } }
            i { class: if on { "sw on" } else { "sw" } }
        }
    }
}

#[component]
fn Step5(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let s = st.read();
    let done = s.is_install_completed();
    let title = if s.install_error.is_some() {
        t.s5_title_error
    } else if done {
        t.s5_title_done
    } else {
        t.s5_title_installing
    };
    let pct = s.current_install_percent();
    let labels = install_step_texts(s.choices.selected_models_gb(), s.choices.language);
    rsx! {
        p { class: "eyebrow", "05 / 05 · {t.s5_eyebrow}" }
        h1 { style: if done { "-webkit-text-fill-color:#a9d3db;background:none" } else { "" }, "{title}" }
        div { class: if s.install_error.is_some() { "track err" } else { "track" }, i { style: "width:{pct}%" } }
        p { class: "pct", "{pct as u32}%" }
        div { class: "log",
            for (i, label) in labels.iter().enumerate() {
                match s.step_statuses[i] {
                    StepItemStatus::Done => rsx! { span { key: "{i}", class: "done", "✓ {label}" } },
                    StepItemStatus::Running => rsx! { span { key: "{i}", class: "run", "… {label}" } },
                    StepItemStatus::Error => rsx! { span { key: "{i}", class: "err", "✕ {label}" } },
                    StepItemStatus::Pending => rsx! {},
                }
            }
        }
        if let Some(err) = s.install_error.clone() {
            div { class: "errbox",
                "{err}"
                if s.show_error_details {
                    pre { "{err}" }
                }
                div { class: "acts",
                    button { class: "btn ghost", onclick: move |_| st.write().retry(), "{t.retry}" }
                    button { class: "btn quiet", onclick: move |_| { let v = st.read().show_error_details; st.write().show_error_details = !v; }, "{t.view_details}" }
                }
            }
        }
    }
}

#[component]
fn Cancel(st: Signal<SetupState>) -> Element {
    let t = texts(st.read().choices.language);
    let window = use_window();
    rsx! {
        div { class: "veil",
            div { class: "dlg", role: "dialog", aria_modal: "true",
                h2 { "{t.cancel_title}" }
                div { class: "acts",
                    button { class: "btn ghost", onclick: move |_| { st.write().confirm_cancel(false); }, "{t.cancel_keep}" }
                    button { class: "btn ghost danger", onclick: move |_| {
                            let effect = st.write().confirm_cancel(true);
                            apply(effect, &window);
                        },
                        "{t.cancel_confirm}"
                    }
                }
            }
        }
    }
}

/// As 3 estrelas do Cinturão: marca do Orion na barra de título.
const BELT_SVG: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect width="24" height="24" rx="6" fill="#05080f"/><path d="M6 15.5L12 12l6 -3.5" stroke="#8fabff" stroke-opacity=".5" stroke-width=".8" fill="none"/><circle cx="6" cy="15.5" r="1.5" fill="#eef2ff"/><circle cx="12" cy="12" r="1.8" fill="#eef2ff"/><circle cx="18" cy="8.5" r="1.5" fill="#eef2ff"/></svg>"##;
