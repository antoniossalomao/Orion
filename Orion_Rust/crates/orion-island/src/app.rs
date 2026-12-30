//! Ilha de desktop em Dioxus. Sem `--preview` e com `ORION_ILHA_UI` é o filho do `orion.exe`
//! (janela transparente no topo da tela, JSON por linha em stdin/stdout, ver [`crate::link`]).
//! Uso da prévia: `orion-island --screen=desktop|compact|expanded|resposta|pensando|ao-vivo-ouvindo|ao-vivo-pensando|ao-vivo-agindo|ao-vivo-pausado|ao-vivo-aberta|ao-vivo-cartao|luz|luz-compacta|face-standby|face-reading|face-success|face-error|hud-lendo|hud-ok|hud-falha|hud-cadastro|camera|voz [--en]`.
use dioxus::desktop::{use_window, Config, DesktopContext, LogicalPosition, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use crate::link::{self, CameraLight, FaceView, Incoming, State};
use crate::model::{self, Desk, Event, FacePhase, Mode, Tone, MORPH_MS, SETTLE_MS};
use crate::ui::{CameraPanel, DeskAct, DeskData, DeskIsland, Hud, VoicePill};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

type Inbox = Arc<Mutex<Option<UnboundedReceiver<Incoming>>>>;

#[derive(Clone)]
struct Launch {
    /// Prévia (`--screen=`) em vez do filho do principal.
    scene: Option<String>,
    inbox: Inbox,
    english: bool,
    shortcut: String,
}

impl PartialEq for Launch {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inbox, &other.inbox) && self.scene == other.scene
    }
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let preview = args.iter().any(|a| a == "--preview" || a.starts_with("--screen="));
    let scene = args.iter().find_map(|a| a.strip_prefix("--screen=")).map(String::from);
    let mut launch = Launch { scene: scene.clone(), inbox: Default::default(), english: args.iter().any(|a| a == "--en"), shortcut: "Ctrl Alt Espaço".into() };
    let child = !preview && std::env::var_os(crate::CHILD_ENV).is_some();
    if child {
        match link::connect() {
            Ok((init, rx)) => {
                launch.english = init["english"].as_bool().unwrap_or(false);
                if let Some(s) = init["shortcut"].as_str() {
                    launch.shortcut = s.into();
                }
                *launch.inbox.lock().unwrap() = Some(rx);
            }
            Err(e) => return eprintln!("orion-island: {e}"),
        }
    }
    let (w, h) = if child { Mode::Desktop.size() } else { (960.0, 460.0) };
    let mut window = WindowBuilder::new().with_title("Orion").with_decorations(false).with_resizable(false).with_inner_size(LogicalSize::new(w, h));
    if child {
        window = window.with_transparent(true).with_always_on_top(true).with_visible(false);
    }
    let backdrop = if child { "html,body{background:transparent!important}" } else { PREVIEW_CSS };
    let head = crate::head(backdrop);
    let cfg = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color(if child { (0, 0, 0, 0) } else { (10, 11, 13, 255) })
        .with_data_directory(orion_ui::webview_data_dir())
        .with_custom_head(head);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

/// Fundo de área de trabalho só na prévia, para ver a ilha sobre algo (a janela real é transparente).
const PREVIEW_CSS: &str = ".pv{position:absolute;inset:0;display:flex;justify-content:center;align-items:flex-start;background:radial-gradient(900px 500px at 85% 100%,rgba(105,84,200,.55),transparent 60%),linear-gradient(135deg,#102a76,#1f3f99 55%,#3a3a98)}\
.pv.dark{align-items:center;background:radial-gradient(900px 480px at 100% 0,rgba(74,140,153,.08),transparent 60%),#0a0b0d}.pv.top{align-items:flex-start;padding-top:28px}";

/// Tamanho e posição da janela da ilha: colada na borda superior, centrada no monitor.
fn layout(w: &DesktopContext, mode: Mode) {
    let (ww, hh) = mode.size();
    w.set_inner_size(LogicalSize::new(ww, hh));
    if let Some(m) = w.current_monitor() {
        let scale = m.scale_factor();
        let (size, pos) = (m.size().to_logical::<f64>(scale), m.position().to_logical::<f64>(scale));
        w.set_outer_position(LogicalPosition::new(pos.x + (size.width - ww) / 2.0, pos.y));
    }
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        // aberta (painel ou modo ao vivo com o campo do pedido), a ilha recebe teclado
        orion_platform::style_island_window(w.hwnd(), mode.bottom_radius().round() as i32, crate::model::SHOULDER as i32, matches!(mode, Mode::Expanded | Mode::LiveOpen));
        // F28: no modo ao vivo a ilha vira a bolinha e sai da foto da tela; fora dele, volta a aparecer em prints
        orion_platform::exclude_from_capture(w.hwnd(), matches!(mode, Mode::Live | Mode::LiveOpen));
    }
}

#[component]
fn App() -> Element {
    let launch = use_context::<Launch>();
    orion_ui::use_pause_when_hidden();
    match launch.scene.clone() {
        Some(scene) => rsx! { Preview { scene, en: launch.english, shortcut: launch.shortcut } },
        None => rsx! { Desktop { launch } },
    }
}

/// Ilha real: o principal manda eventos e estado; a ilha pede ações de volta.
#[component]
fn Desktop(launch: Launch) -> Element {
    let window = use_window();
    let mut mode = use_signal(|| Mode::Desktop);
    let mut state = use_signal(State::default);
    let mut face = use_signal(|| None::<FaceView>);
    let mut camera = use_signal(CameraLight::default);
    let mut live = use_signal(|| None::<crate::overlay::LiveState>);
    let (tx, rx_cell) = use_hook(|| {
        let (tx, rx) = unbounded_channel::<Event>();
        (tx, Rc::new(RefCell::new(Some(rx))))
    });
    {
        let (tx, rx_cell, window) = (tx.clone(), rx_cell.clone(), window.clone());
        use_future(move || {
            let (tx, rx_cell, window) = (tx.clone(), rx_cell.clone(), window.clone());
            async move {
                let Some(mut rx) = rx_cell.borrow_mut().take() else { return };
                let mut desk = Desk::default();
                while let Some(ev) = rx.recv().await {
                    let before = desk.mode;
                    let fx = desk.apply(ev);
                    if let Some(show) = fx.visibility {
                        if show {
                            layout(&window, desk.mode);
                        }
                        window.set_visible(show);
                    }
                    if fx.show_main {
                        link::notify("abrir", json!({}));
                    }
                    if let Some(g) = fx.settle {
                        let (tx, window) = (tx.clone(), window.clone());
                        spawn(async move {
                            tokio::time::sleep(Duration::from_millis(SETTLE_MS)).await;
                            let _ = tx.send(Event::Settle(g, window.is_focused()));
                        });
                    }
                    if desk.mode != before {
                        mode.set(desk.mode);
                        let (grow_w, grow_h) = (desk.mode.size().0 > before.size().0, desk.mode.size().1 > before.size().1);
                        if desk.mode == Mode::Expanded || grow_w || grow_h {
                            // crescendo, a janela abre antes para o corpo não ser cortado
                            layout(&window, desk.mode);
                        } else {
                            // primeiro o corpo encolhe pela transição, depois a janela
                            let window = window.clone();
                            let target = desk.mode;
                            spawn(async move {
                                tokio::time::sleep(Duration::from_millis(MORPH_MS + 20)).await;
                                if *mode.peek() == target {
                                    layout(&window, target);
                                }
                            });
                        }
                    }
                    if fx.focus {
                        crate::ui::focus_composer();
                    }
                }
            }
        });
    }
    {
        let (tx, window) = (tx.clone(), window.clone());
        use_future(move || {
            let (tx, inbox, window) = (tx.clone(), launch.inbox.clone(), window.clone());
            async move {
                let Some(mut rx) = inbox.lock().unwrap().take() else { return };
                while let Some(m) = rx.recv().await {
                    match m {
                        Incoming::Desk(ev) => {
                            let _ = tx.send(ev);
                        }
                        Incoming::State(s) => state.set(s),
                        Incoming::Camera(l) => camera.set(l),
                        Incoming::Face(f) => {
                            let _ = tx.send(Event::Face(f.as_ref().map(|v| v.phase)));
                            face.set(f);
                        }
                        Incoming::Live(s) => {
                            // só muda o formato quando abre, fecha ou chega cartão; o resto é só redesenho
                            let ev = Event::Live { on: s.active, card: s.card.is_some() };
                            let antes = live.peek().as_ref().map(|a| Event::Live { on: a.active, card: a.card.is_some() });
                            if antes != Some(ev) {
                                let _ = tx.send(ev);
                            }
                            let novo = s.active.then_some(*s);
                            if *live.peek() != novo {
                                live.set(novo);
                            }
                        }
                    }
                }
                // o principal fechou o canal (saiu ou caiu): a ilha fecha junto em vez de ficar órfã
                window.close();
            }
        });
    }
    let data = DeskData { mode: mode(), state: state(), face: face(), shortcut: launch_shortcut(), en: use_context::<Launch>().english, camera: camera(), live: live() };
    let esc_tx = tx.clone();
    rsx! {
        div { tabindex: "0", onkeydown: move |e| if e.key() == Key::Escape { let _ = esc_tx.send(Event::Collapse); },
            DeskIsland { data, on_act: move |a: DeskAct| match a {
                DeskAct::Wake => { let _ = tx.send(Event::Wake); }
                DeskAct::Collapse => { let _ = tx.send(Event::Collapse); }
                DeskAct::OpenMain => link::notify("abrir", json!({})),
                DeskAct::Send(text) => link::notify("enviar", json!({"text": text})),
                DeskAct::Mic => link::notify("mic", json!({})),
                DeskAct::Live => link::notify("live", json!({})),
                DeskAct::LiveMode => link::notify("ao_vivo", json!({})),
                DeskAct::Stop => link::notify("parar", json!({})),
                DeskAct::Face => link::notify("face", json!({})),
                DeskAct::LiveHover(h) => { let _ = tx.send(Event::LiveHover(h)); }
                DeskAct::LiveCmd(op) => link::notify("vivo", json!({"op": op})),
                DeskAct::LiveSay(texto) => link::notify("vivo", json!({"op": "pedido", "arg": {"texto": texto}})),
                DeskAct::LiveDecide(ok, id) => link::notify("vivo", json!({"op": if ok { "aprovar" } else { "negar" }, "arg": {"id": id}})),
            } }
        }
    }
}

fn launch_shortcut() -> String {
    use_context::<Launch>().shortcut
}

// ---------------------------------------------------------------- prévia (cenas de captura)

#[component]
fn Preview(scene: String, en: bool, shortcut: String) -> Element {
    let noop = move |_| {};
    let hud = |tone: Tone, conf: Option<f32>, tag: Option<&str>| {
        let f = model::sample_frame(conf, false);
        let tel = model::face_telemetry(&f, tone);
        rsx! { div { class: "pv dark", Hud { frame: f, tone, telemetry: tel, tag: tag.map(String::from), width: 500.0 } } }
    };
    match scene.as_str() {
        "desktop" | "compact" | "expanded" | "resposta" | "luz" | "luz-compacta" => {
            let mode = match scene.as_str() {
                "resposta" => Mode::Expanded,
                "luz" => Mode::Desktop,
                "luz-compacta" => Mode::Compact,
                _ => Mode::parse(&scene).unwrap_or(Mode::Desktop),
            };
            let camera = if scene.starts_with("luz") { CameraLight { on: true, video: true } } else { CameraLight::default() };
            let mut state = State { status: "Estou por aqui".into(), ..Default::default() };
            if scene == "resposta" {
                state.answer = Some("Organizei o dia em três blocos: manhã para o Orion, tarde para o vault, fim do dia para revisar a memória.".into());
            }
            rsx! { div { class: "pv", DeskIsland { data: DeskData { mode, state, face: None, shortcut, en, camera, live: None }, on_act: move |_: DeskAct| {} } } }
        }
        "pensando" => {
            let state = State { status: "Pensando…".into(), streaming: true, ..Default::default() };
            rsx! { div { class: "pv", DeskIsland { data: DeskData { mode: Mode::Expanded, state, face: None, shortcut, en, camera: CameraLight::default(), live: None }, on_act: move |_: DeskAct| {} } } }
        }
        s if s.starts_with("ao-vivo-") => {
            let fase = s.trim_start_matches("ao-vivo-");
            let (phase, open) = match fase {
                "aberta" => ("agindo", true),
                "cartao" => ("esperando", true),
                f => (f, false),
            };
            let mut v = json!({"ativa": true, "fase": phase, "restante_s": 838, "duracao_s": 1200, "nivel": if phase == "ouvindo" { 0.55 } else { 0.0 },
                "ouvido": "abre o relatório e salva em PDF", "agente": {"estado": "pronto", "modelo": "gemini-2.5-flash"},
                "passos": [{"acao": "clicar", "programa": "winword", "texto": "Clicou em Arquivo · winword"}, {"acao": "digitar", "programa": "winword"}]});
            match phase {
                "pensando" => v["ouvido"] = json!("organiza esses arquivos por data"),
                "pausado" => v["motivo_pausa"] = json!("você mexeu no mouse"),
                "esperando" => v["cartao"] = json!({"id": "a1", "motivo": "Enviar o e-mail para a Marina com o PDF anexado"}),
                _ => {}
            }
            let live = Some(crate::overlay::parse_live(&v));
            let mode = if open || phase == "esperando" { Mode::LiveOpen } else { Mode::Live };
            rsx! { div { class: "pv", DeskIsland { data: DeskData { mode, state: State::default(), face: None, shortcut, en, camera: CameraLight::default(), live }, on_act: move |_: DeskAct| {} } } }
        }
        "face-standby" | "face-reading" | "face-success" | "face-error" => {
            let mode = Mode::parse(&scene).unwrap_or(Mode::Face(FacePhase::Standby));
            let Mode::Face(phase) = mode else { return rsx! {} };
            let (title, sub) = match phase {
                FacePhase::Standby => ("Face ID", ""),
                FacePhase::Reading => ("Face ID", "Olhe para a câmera"),
                FacePhase::Success => ("Olá, antonio", "Rosto reconhecido"),
                FacePhase::Error => ("Não deu certo", "Não reconheci. Use a senha."),
            };
            let face = Some(FaceView { phase, title: title.into(), sub: sub.into() });
            // Face ID lendo: a webcam está ligada, então a luz acende junto
            let camera = CameraLight { on: phase == FacePhase::Reading, video: true };
            rsx! { div { class: "pv", DeskIsland { data: DeskData { mode, state: State::default(), face, shortcut, en, camera, live: None }, on_act: move |_: DeskAct| {} } } }
        }
        "hud-lendo" => hud(Tone::Acc, Some(0.624), None),
        "hud-ok" => hud(Tone::Ok, Some(0.97), Some("[ANTONIO]")),
        "hud-falha" => hud(Tone::Danger, Some(0.31), None),
        "hud-cadastro" => hud(Tone::Acc, None, None),
        "camera" => rsx! { div { class: "pv dark", style: "align-items:flex-end;justify-content:flex-end;padding:24px",
            CameraPanel { frame: Some(model::sample_frame(None, true)), error: None, gesture: Some("OPEN PALM".to_string()), en, on_close: noop, on_install: noop } } },
        "camera-sem-visao" => {
            let mut f = model::sample_frame(None, false);
            f.note = Some("Faltam os recursos de visão · gestos e objetos parados".into());
            f.accel = None;
            rsx! { div { class: "pv dark", style: "align-items:flex-end;justify-content:flex-end;padding:24px", CameraPanel { frame: Some(f), error: None, gesture: None, en, on_close: noop, on_install: noop } } }
        }
        "voz" => rsx! { div { class: "pv dark top", VoicePill { status: "speaking".to_string(), reply: Some("Claro, vamos começar pelo vault.".to_string()), transcript: None, level: 0.5, en, on_close: noop } } },
        _ => rsx! { div { class: "pv dark", "cena desconhecida: {scene}" } },
    }
}
