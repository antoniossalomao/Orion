//! Componentes Dioxus: ilha de desktop (cápsula, desktop e painel), HUD da câmera, painel do módulo
//! de câmera e pílula da voz ao vivo. Estado e regras ficam em [`crate::model`]; o que vem do núcleo
//! chega por props e o que a pessoa faz sai por `EventHandler`.
use crate::link::{CameraLight, FaceView, State};
use crate::model::{self, chain_points, corners_path, face_rect, hand_rect, FacePhase, Frame, Mode, Tone, FINGERTIPS, HAND_CHAINS, SHOULDER};
use dioxus::prelude::*;

/// Último quadro do Face ID para o HUD sob a ilha da janela principal (`None` = sem HUD).
pub static FACE_HUD: GlobalSignal<Option<Frame>> = Signal::global(|| None);

pub fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

/// Ícone de traço fino (viewBox 24), pelo nome.
fn svg_icon(name: &str) -> &'static str {
    match name {
        "mic" => r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>"#,
        "wave" => r#"<path d="M3.5 12h.01M7.5 9.5v5M11.5 6v12M15.5 9.5v5M20.5 12h.01"/>"#,
        "up" => r#"<path d="M12 19V5M5.5 11.5 12 5l6.5 6.5"/>"#,
        "out" => r#"<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        "close" => r#"<path d="M6 6l12 12M18 6 6 18"/>"#,
        "file" => r#"<path d="M7 3h7l4 4v14H7z"/><path d="M14 3v4h4"/>"#,
        "stop" => r#"<rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor"/>"#,
        "face" => r#"<path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2M9 9.5v1.5M15 9.5v1.5M12 9.5v3.5h-.8M9 16c1.7 1.2 4.3 1.2 6 0"/>"#,
        "check" => r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#,
        "pointer" => r#"<path d="M6 3.5l11.5 9-5.2.8 3 6.2-2.3 1.1-3-6.2L6 18z"/>"#,
        _ => "",
    }
}

#[component]
pub fn Ico(name: String) -> Element {
    let inner = svg_icon(&name);
    let html = format!(r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"#);
    rsx! { span { class: "isl-i", dangerous_inner_html: "{html}" } }
}

/// As três estrelas do cinturão de Orion (a marca), inclinadas como na mini barra.
#[component]
fn Belt() -> Element {
    rsx! { svg { class: "isl-belt", view_box: "0 0 28 28", circle { cx: "6", cy: "20", r: "1.8" } circle { cx: "14", cy: "15", r: "2.3" } circle { cx: "22", cy: "9", r: "1.8" } } }
}

/// Barras de sinal: estáticas em repouso (nenhum pulso simula microfone ligado) e verdes com o microfone em uso.
#[component]
fn Bars(active: bool) -> Element {
    let bars = [5.0, 11.0, 17.0, 9.0, 13.0, 5.0];
    rsx! {
        svg { class: if active { "isl-bars on" } else { "isl-bars" }, view_box: "0 0 28 28",
            for (i, h) in bars.iter().enumerate() { rect { key: "{i}", x: "{2.0 + i as f64 * 4.0}", y: "{14.0 - h / 2.0}", width: "2", height: "{h}" } }
        }
    }
}

/// Ação pedida pela ilha de desktop.
#[derive(Debug, Clone, PartialEq)]
pub enum DeskAct {
    /// Chamar (clique na cápsula).
    Wake,
    Collapse,
    /// Abrir a janela principal.
    OpenMain,
    Send(String),
    Mic,
    Live,
    /// F28: abre ou encerra o modo ao vivo (a pílula no topo da tela mostra que está aberto).
    LiveMode,
    Stop,
    /// Toque na ilha do Face ID: começa (pílula) ou cancela (lendo) a leitura na janela principal.
    Face,
    /// F28: mouse entrou (`true`) ou saiu da ilha no modo ao vivo.
    LiveHover(bool),
    /// F28: `pausar`, `retomar` ou `encerrar` a sessão.
    LiveCmd(&'static str),
    /// F28: aprovar (`true`) ou negar o cartão com este id (só por botão, nunca por voz).
    LiveDecide(bool, String),
    /// F28.14: pedido escrito na ilha, na mesma sessão da voz.
    LiveSay(String),
}

#[derive(Clone, PartialEq)]
pub struct DeskData {
    pub mode: Mode,
    pub state: State,
    /// Face ID mostrado no lugar da ilha de repouso (`Mode::Face`).
    pub face: Option<FaceView>,
    /// Atalho de chamar, já formatado (ex.: `Ctrl Alt Espaço`).
    pub shortcut: String,
    pub en: bool,
    /// Luz da câmera (F18.06): ponto vermelho no canto da ilha enquanto a webcam está ligada.
    pub camera: CameraLight,
    /// F28: sessão do modo ao vivo (`Mode::Live` e `Mode::LiveOpen`).
    pub live: Option<crate::overlay::LiveState>,
}

/// Id do campo de texto do painel (o principal pede foco nele ao chamar).
pub const COMPOSER_ID: &str = "isl-composer";

/// Pede foco de teclado ao campo do painel.
pub fn focus_composer() {
    let _ = document::eval(&format!("setTimeout(()=>{{const e=document.getElementById('{COMPOSER_ID}');if(e)e.focus()}},60)"));
}

/// A ilha de desktop: cápsula em repouso, texto no desktop vazio, painel de conversa ao ser chamada.
/// O corpo cresce por transição de CSS; os ombros côncavos fundem a ilha à borda da tela.
#[component]
pub fn DeskIsland(data: DeskData, on_act: EventHandler<DeskAct>) -> Element {
    let DeskData { mode, state, face, shortcut, en, camera, live } = data;
    let (w, h) = mode.size();
    let radius = mode.bottom_radius();
    let mut draft = use_signal(String::new);
    let active = state.active;
    let status = if active {
        tr(en, "Ouvindo você", "Listening")
    } else if state.streaming {
        tr(en, "Pensando…", "Thinking…")
    } else {
        tr(en, "Estou por aqui", "Here with you")
    };
    // com resposta a caminho o Enter não manda outro pedido (o botão Enviar já vira Parar)
    let streaming = state.streaming;
    let mut send = move |_: ()| {
        let text = draft.peek().trim().to_string();
        if !text.is_empty() && !streaming {
            draft.set(String::new());
            on_act.call(DeskAct::Send(text));
        }
    };
    let body = match mode {
        Mode::Face(phase) => {
            let FaceView { title, sub, .. } = face.unwrap_or(FaceView { phase, title: "Face ID".into(), sub: String::new() });
            let glyph = match phase {
                FacePhase::Success => "check",
                FacePhase::Error => "close",
                _ => "face",
            };
            let tappable = matches!(phase, FacePhase::Standby | FacePhase::Reading);
            let tip = if phase == FacePhase::Reading { tr(en, "Cancelar a leitura", "Cancel") } else { tr(en, "Entrar com o Face ID", "Sign in with Face ID") };
            rsx! {
                button { class: "isl-hit isl-face", disabled: !tappable, title: tip, aria_label: "Face ID", onclick: move |_| on_act.call(DeskAct::Face),
                    span { class: "isl-fg",
                        if phase == FacePhase::Reading {
                            svg { class: "isl-ring", view_box: "0 0 40 40", circle { cx: "20", cy: "20", r: "17" } }
                        }
                        Ico { name: glyph }
                    }
                    span { class: "isl-who", key: "{title}{sub}",
                        b { "{title}" }
                        if !sub.is_empty() { small { "{sub}" } }
                    }
                }
            }
        }
        Mode::Live | Mode::LiveOpen => rsx! { LiveIsland { s: live.unwrap_or_default(), open: mode == Mode::LiveOpen, en, on_act } },
        Mode::Compact => rsx! {
            button { class: "isl-hit isl-row", onclick: move |_| on_act.call(DeskAct::Wake), Belt {} span { class: "isl-grow" } Bars { active } }
        },
        Mode::Desktop => rsx! {
            button { class: "isl-hit isl-row isl-gap", onclick: move |_| on_act.call(DeskAct::Wake),
                Belt {}
                span { class: "isl-who", b { "Orion" } small { class: if active { "on" } else if streaming { "think" } else { "" }, i { class: "isl-dot" } "{status}" } }
                span { class: "isl-grow" }
                kbd { class: "isl-kbd", "{shortcut}" }
                Bars { active }
            }
        },
        Mode::Expanded => {
            let answer = state.answer.as_deref().map(|a| model::ellipsize(a, 130));
            let can_send = !draft.read().trim().is_empty();
            rsx! {
                div { class: "isl-panel",
                    div { class: "isl-head",
                        Belt {}
                        b { "Orion" }
                        span { class: if active { "isl-st on" } else { "isl-st" }, "{status}" }
                        span { class: "isl-grow" }
                        button { class: "isl-ib", title: tr(en, "Abrir o Orion", "Open Orion"), onclick: move |_| on_act.call(DeskAct::OpenMain), Ico { name: "out" } }
                        button { class: "isl-ib", title: tr(en, "Recolher ilha", "Collapse"), onclick: move |_| on_act.call(DeskAct::Collapse), Ico { name: "minus" } }
                    }
                    textarea { id: COMPOSER_ID, class: "isl-ed", placeholder: tr(en, "O que vamos fazer?", "What shall we do?"), value: "{draft}",
                        oninput: move |e| draft.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter && !e.modifiers().shift() {
                                e.prevent_default();
                                send(());
                            }
                        },
                    }
                    div { class: "isl-pv",
                        if let Some(n) = &state.notice { span { class: "warn", "{n}" } }
                        else if let Some(a) = &answer { span { class: "ans", key: "{a}", "{a}" } }
                        else if streaming { span { class: "isl-think", i {} i {} i {} } }
                        else { span { class: "dim", {tr(en, "Uma pergunta, uma ideia ou o próximo passo.", "A question, an idea or the next step.")} } }
                    }
                    div { class: "isl-ctl",
                        button { class: if state.mic { "isl-ib on" } else { "isl-ib" }, title: tr(en, "Falar (clique para gravar)", "Speak (click to record)"), onclick: move |_| on_act.call(DeskAct::Mic), Ico { name: "mic" } }
                        button { class: if state.live { "isl-ib on" } else { "isl-ib" }, title: tr(en, "Voz ao vivo", "Live voice"), onclick: move |_| on_act.call(DeskAct::Live), Ico { name: "wave" } }
                        button { class: "isl-ib", title: tr(en, "Modo ao vivo: o Orion vê e usa os programas (Ctrl+Alt+L)", "Live mode: Orion sees and uses your apps (Ctrl+Alt+L)"), onclick: move |_| on_act.call(DeskAct::LiveMode), Ico { name: "pointer" } }
                        span { class: if active { "isl-hint on" } else { "isl-hint" }, {if active { tr(en, "Microfone em uso", "Microphone in use") } else { tr(en, "Clique no microfone para falar", "Click the microphone to speak") }} }
                        span { class: "isl-grow" }
                        if state.streaming {
                            button { class: "isl-ib", title: tr(en, "Parar", "Stop"), onclick: move |_| on_act.call(DeskAct::Stop), Ico { name: "stop" } }
                        } else {
                            button { class: "isl-ib", disabled: !can_send, title: tr(en, "Enviar", "Send"), onclick: move |_| send(()), Ico { name: "up" } }
                        }
                    }
                    div { class: "isl-foot",
                        if state.attached.is_empty() { span { "{shortcut}" } }
                        else { button { class: "isl-att", onclick: move |_| on_act.call(DeskAct::OpenMain), Ico { name: "file" } span { {model::ellipsize(&format!("{} · {}", state.attached.len(), state.attached.join(", ")), 40)} } } }
                        span { class: "isl-grow" }
                        span { {tr(en, "Esc para recolher", "Esc to collapse")} }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "isl {mode.key()}", style: "width:{w}px;height:{h}px;--r:{radius}px;--s:{SHOULDER}px",
            i { class: "isl-sh l" }
            i { class: "isl-sh r" }
            div { class: "isl-body", {body} }
            // F18.06: a luz fica fora do botão para nunca virar alvo de clique; só avisa
            if let Some(luz) = camera.label(en) {
                i { class: if camera.video { "isl-luz" } else { "isl-luz foto" }, role: "status", aria_label: luz, title: luz }
            }
        }
    }
}

/// Fase curta para a ilha (cabe na pílula; "Esperando o seu cartão" vira "Precisa de você").
fn fase_curta(phase: &str, en: bool) -> &'static str {
    match phase {
        "esperando" => tr(en, "Precisa de você", "Needs you"),
        p => crate::overlay::live_label(p, en),
    }
}

/// Tempo que falta, em palavras: "18 min" ou, no último minuto, "45 s".
pub fn tempo_restante(left_s: u64) -> String {
    if left_s >= 60 {
        format!("{} min", left_s.div_ceil(60))
    } else {
        format!("{left_s} s")
    }
}

/// F28: o modo ao vivo dentro da ilha. Recolhida é uma pílula com a bolinha (fase, voz e anel do tempo),
/// o que está acontecendo e o tempo; aberta mostra o modelo, o que você disse, os últimos passos e os
/// botões Pausar ou Continuar e Encerrar, ou Aprovar e Negar quando há cartão. O mouse em cima abre.
#[component]
fn LiveIsland(s: crate::overlay::LiveState, open: bool, en: bool, on_act: EventHandler<DeskAct>) -> Element {
    let paused = s.phase == "pausado";
    let label = fase_curta(&s.phase, en);
    let left = tempo_restante(s.left_s);
    let lv = format!("{:.2}", s.level.clamp(0.0, 1.0));
    // a frase principal, do mais urgente ao mais calmo
    let linha = if let Some((_, motivo)) = &s.card {
        motivo.clone()
    } else if paused {
        s.paused_reason.clone().map(|r| format!("{} {r}.", tr(en, "Pausei porque", "Paused because"))).unwrap_or_else(|| tr(en, "Você tem o controle.", "You're in control.").to_string())
    } else if let Some(e) = &s.error {
        e.clone()
    } else if !s.answer.is_empty() && matches!(s.phase.as_str(), "falando" | "ouvindo") {
        s.answer.clone()
    } else if !s.heard.is_empty() {
        s.heard.clone()
    } else {
        tr(en, "Pode falar.", "Go ahead.").to_string()
    };
    // recolhida: agindo, o passo mais novo; pausado, só o motivo; o resto, a frase (o CSS corta no fim da linha)
    let curta = match (s.steps.first(), &s.paused_reason) {
        (Some(p), _) if s.phase == "agindo" && s.card.is_none() => p.clone(),
        (_, Some(r)) if paused && s.card.is_none() => r.clone(),
        _ => linha.clone(),
    };
    let voce = s.card.is_none() && !paused && s.error.is_none() && !s.heard.is_empty() && linha == s.heard;
    let card = s.card.clone();
    let tone = if s.card.is_some() { " card" } else if s.error.is_some() { " err" } else { "" };
    let estado = if open { "open" } else { "" };
    // pedido escrito: enquanto você escreve, a ilha não recolhe ao tirar o mouse
    let mut draft = use_signal(String::new);
    let mut typing = use_signal(|| false);
    let mut say = move |_: ()| {
        let t = draft.peek().trim().to_string();
        if !t.is_empty() && t.chars().count() <= 2000 {
            draft.set(String::new());
            on_act.call(DeskAct::LiveSay(t));
        }
    };
    let pode = !draft.read().trim().is_empty();
    rsx! {
        div { class: "isl-live {estado}{tone}", "data-st": "{s.phase}",
            onmouseenter: move |_| on_act.call(DeskAct::LiveHover(true)),
            onmouseleave: move |_| if !typing() && draft.peek().trim().is_empty() { on_act.call(DeskAct::LiveHover(false)) },
            div { class: "isl-lrow",
                // a esfera de pontinhos da página Início (assets/esfera.js): cor, giro e onda pela fase e pela voz
                canvas { class: "isl-esfera isl-lorb", "data-st": "{s.phase}", "data-lv": "{lv}", aria_hidden: "true" }
                div { class: "isl-lhead",
                    span { class: "isl-lst", key: "{label}", "{label}" }
                    if open {
                        if let Some(m) = &s.model { span { class: "isl-lmodel", "{m}" } }
                        if let Some(c) = &s.cloud { span { class: "isl-lmodel", title: tr(en, "O texto vai para o agente", "The text goes to the agent"), "· {c}" } }
                    } else {
                        span { class: "isl-lcap", key: "{curta}", "{curta}" }
                    }
                }
                span { class: "isl-ltime", title: tr(en, "Tempo que falta", "Time left"), "{left}" }
            }
            if open {
                div { class: "isl-lbody",
                    p { class: "isl-lsub", key: "{linha}",
                        if voce { span { class: "isl-lyou", {tr(en, "Você", "You")} } }
                        "{linha}"
                    }
                    if card.is_some() {
                        p { class: "isl-lhint", {tr(en, "Só faço isso com o seu Aprovar.", "I'll only do this if you approve.")} }
                    }
                    if card.is_none() && !s.steps.is_empty() {
                        ul { class: "isl-lsteps",
                            for (i, p) in s.steps.iter().take(2).enumerate() {
                                li { key: "{p}", class: if i == 0 { "new" } else { "" }, Ico { name: "check" } span { "{p}" } }
                            }
                        }
                    }
                }
                div { class: "isl-lfoot",
                    if let Some((id, _)) = card {
                        {
                            let id2 = id.clone();
                            rsx! {
                                button { class: "isl-lb danger", onclick: move |_| on_act.call(DeskAct::LiveCmd("encerrar")), {tr(en, "Encerrar", "End")} }
                                span { class: "isl-grow" }
                                button { class: "isl-lb", onclick: move |_| on_act.call(DeskAct::LiveDecide(false, id2.clone())), {tr(en, "Negar", "Deny")} }
                                button { class: "isl-lb ok", onclick: move |_| on_act.call(DeskAct::LiveDecide(true, id.clone())), {tr(en, "Aprovar", "Approve")} }
                            }
                        }
                    } else {
                        div { class: if typing() { "isl-lask on" } else { "isl-lask" },
                            input { class: "isl-lin", r#type: "text", maxlength: "2000", spellcheck: "false",
                                placeholder: tr(en, "Escreva um pedido", "Type a request"), value: "{draft}",
                                aria_label: tr(en, "Pedido escrito", "Typed request"),
                                onfocus: move |_| typing.set(true),
                                onblur: move |_| typing.set(false),
                                oninput: move |e| draft.set(e.value()),
                                onkeydown: move |e| {
                                    if e.key() == Key::Enter {
                                        e.prevent_default();
                                        say(());
                                    } else if e.key() == Key::Escape {
                                        draft.set(String::new());
                                    }
                                },
                            }
                            button { class: "isl-lsend", disabled: !pode, title: tr(en, "Enviar", "Send"), onclick: move |_| say(()), Ico { name: "up" } }
                        }
                        button { class: "isl-lb danger", onclick: move |_| on_act.call(DeskAct::LiveCmd("encerrar")), {tr(en, "Encerrar", "End")} }
                        if paused {
                            button { class: "isl-lb ok", onclick: move |_| on_act.call(DeskAct::LiveCmd("retomar")), {tr(en, "Continuar", "Resume")} }
                        } else {
                            button { class: "isl-lb", onclick: move |_| on_act.call(DeskAct::LiveCmd("pausar")), {tr(en, "Pausar", "Pause")} }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- HUD

/// Painel de vídeo escurecido com cantos finos em volta do rosto (nada de caixa cheia) e telemetria
/// discreta no canto inferior esquerdo. `tag` aparece sobre o rosto quando reconhecido.
#[component]
pub fn Hud(frame: Frame, tone: Tone, telemetry: Vec<(String, Tone)>, tag: Option<String>, width: f64) -> Element {
    let h = frame.height_for(width);
    let hand = frame.hand.clone().filter(|p| p.len() == 21);
    let face = frame.face.map(|f| face_rect(f, width, h));
    let tag_at = frame.face.map(|[x, y, ..]| ((f64::from(x) * width).max(6.0), (f64::from(y) * h - 22.0).max(6.0)));
    rsx! {
        div { class: "ih", style: "width:{width}px;height:{h}px",
            if let Some(src) = &frame.img { img { class: "ih-vid", src: "{src}" } } else { div { class: "ih-vid ih-ph" } }
            svg { class: "ih-ov", view_box: "0 0 {width} {h}",
                // moldura do visor: cantos bem apagados nas bordas do quadro
                path { class: "frm", d: corners_path(10.0, 10.0, width - 20.0, h - 20.0, 14.0) }
                if let Some((x, y, w, h)) = face {
                    if frame.img.is_none() {
                        // sem vídeo, um rosto de apoio (só no teste e na prévia)
                        ellipse { class: "ph-face", cx: "{x + w / 2.0}", cy: "{y + h / 2.0}", rx: "{w * 0.40}", ry: "{h * 0.46}" }
                        rect { class: "ph-eye", x: "{x + w * 0.28}", y: "{y + h * 0.36}", width: "{w * 0.16}", height: "{h * 0.06}" }
                        rect { class: "ph-eye", x: "{x + w * 0.56}", y: "{y + h * 0.36}", width: "{w * 0.16}", height: "{h * 0.06}" }
                        rect { class: "ph-eye", x: "{x + w * 0.36}", y: "{y + h * 0.68}", width: "{w * 0.28}", height: "{h * 0.03}" }
                    }
                    path { class: "face {tone.class()}", d: corners_path(x, y, w, h, w.min(h) * 0.18) }
                    // mira mínima no centro do rosto
                    path { class: "aim {tone.class()}", d: "M{x + w / 2.0 - 7.0} {y + h / 2.0}h4M{x + w / 2.0 + 3.0} {y + h / 2.0}h4M{x + w / 2.0} {y + h / 2.0 - 7.0}v4M{x + w / 2.0} {y + h / 2.0 + 3.0}v4" }
                }
                if let Some(points) = &frame.landmarks {
                    for (i, p) in points.iter().enumerate() { circle { key: "{i}", class: "lm", cx: "{f64::from(p[0]) * width}", cy: "{f64::from(p[1]) * h}", r: "2.1" } }
                }
                for o in frame.objects.iter() {
                    {
                        let (ox, oy, ow, oh) = (f64::from(o.bbox[0]) * width, f64::from(o.bbox[1]) * h, f64::from(o.bbox[2]) * width, f64::from(o.bbox[3]) * h);
                        rsx! {
                            path { class: "obj", d: corners_path(ox, oy, ow, oh, ow.min(oh) * 0.15) }
                            text { class: "objl", x: "{ox.max(2.0)}", y: "{(oy - 4.0).max(10.0)}", "{o.label} {o.confidence * 100.0:.0}%" }
                        }
                    }
                }
                if let Some(points) = &hand {
                    for (i, chain) in HAND_CHAINS.iter().enumerate() { polyline { key: "c{i}", class: "bone", points: chain_points(points, chain, width, h) } }
                    for (i, p) in points.iter().enumerate() { circle { key: "p{i}", class: "lm", cx: "{f64::from(p[0]) * width}", cy: "{f64::from(p[1]) * h}", r: if FINGERTIPS.contains(&i) { "2.6" } else { "1.8" } } }
                    if let Some((x, y, w, h)) = hand_rect(points, width, h) { path { class: "face t-acc", d: corners_path(x, y, w, h, w.min(h) * 0.16) } }
                }
            }
            div { class: "ih-tel", for (i, (text, tn)) in telemetry.iter().enumerate() { span { key: "{i}", class: "{tn.class()}", "{text}" } } }
            if let (Some(tag), Some((x, y))) = (&tag, tag_at) { span { class: "ih-tag {tone.class()}", style: "left:{x}px;top:{y}px", "{tag}" } }
        }
    }
}

/// Painel flutuante do módulo de câmera (canto inferior direito): o mesmo HUD do Face ID, com o
/// esqueleto da mão e a telemetria dos gestos. A câmera só liga por pedido seu; gesto só abre e navega.
#[component]
pub fn CameraPanel(frame: Option<Frame>, error: Option<String>, gesture: Option<String>, en: bool, on_close: EventHandler<()>, on_install: EventHandler<()>) -> Element {
    let accel = frame.as_ref().and_then(|f| f.accel.clone());
    let body = match (&frame, &error) {
        (_, Some(e)) => rsx! { div { class: "icam-err", "{e}" } },
        (Some(f), None) if f.w > 0 => {
            let tone = if gesture.is_some() { Tone::Acc } else { Tone::Dim };
            let tel = model::camera_telemetry(f, gesture.as_deref());
            let notes: Vec<String> = f.note.as_deref().map(|n| n.split(" · ").map(String::from).collect()).unwrap_or_default();
            rsx! {
                Hud { frame: f.clone(), tone, telemetry: tel, tag: None, width: 384.0 }
                for (i, n) in notes.iter().enumerate() { p { key: "{i}", class: "icam-note", "{n}" } }
                if model::needs_vision_install(f) { button { class: "icam-btn", onclick: move |_| on_install.call(()), {tr(en, "Baixar recursos de visão", "Download vision resources")} } }
            }
        }
        _ => rsx! { div { class: "icam-wait", {tr(en, "Ligando a câmera…", "Starting the camera…")} } },
    };
    rsx! {
        div { class: "icam",
            div { class: "icam-head",
                i { class: "rec" }
                b { {tr(en, "Câmera", "Camera")} }
                if let Some(a) = accel { span { class: "mono", "· {a}" } }
                span { class: "isl-grow" }
                button { class: "isl-ib", title: tr(en, "Desligar a câmera", "Turn the camera off"), onclick: move |_| on_close.call(()), Ico { name: "close" } }
            }
            {body}
        }
    }
}

// ---------------------------------------------------------------- voz ao vivo

/// Pílula da voz ao vivo no topo: esfera que respira com o nível do microfone, estado e a fala.
/// `level` vai de 0 a 1; sem animação reduzida a esfera acompanha o volume.
#[component]
pub fn VoicePill(status: String, reply: Option<String>, transcript: Option<String>, level: f64, en: bool, on_close: EventHandler<()>) -> Element {
    let line = model::voice_line(&status, reply.as_deref(), transcript.as_deref());
    let line = if en { line.replace("Gravando…", "Recording…").replace("Transcrevendo…", "Transcribing…").replace("Pensando…", "Thinking…").replace("Falando…", "Speaking…").replacen("Voz", "Voice", 1) } else { line };
    let scale = 1.0 + level.clamp(0.0, 1.0) * 0.18;
    rsx! {
        div { class: "ivoz {status}",
            span { class: "ivoz-orb", style: "--lv:{scale}", i {} }
            span { class: "ivoz-txt", "{model::ellipsize(&line, 70)}" }
            button { class: "isl-ib", title: tr(en, "Parar de ouvir", "Stop listening"), onclick: move |_| on_close.call(()), Ico { name: "close" } }
        }
    }
}
