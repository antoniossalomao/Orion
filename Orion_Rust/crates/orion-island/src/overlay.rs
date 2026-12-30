//! Janelas por cima da tela, cada uma num processo filho do `orion.exe` como a ilha (JSON por linha):
//! - **barra de voz** (F15.07): pílula preta no rodapé da tela enquanto o Orion ouve, transcreve, pensa ou
//!   fala, com a onda que segue o microfone (e a voz do Orion quando ele fala) e o botão de parar;
//! - **legendas** (F15.08): as últimas falas da legenda ao vivo sobre a tela, transparente e sem pegar o
//!   mouse, para reuniões, aulas e vídeos (com tradução para o inglês, se ligada).
//! - **modo ao vivo** (F28.10): a pílula no topo da tela enquanto a sessão está aberta (o aviso visível o tempo
//!   todo): o que o Orion ouviu, o que está fazendo ou esperando, o tempo que falta, Pausar/Continuar, Encerrar
//!   e, quando há cartão, Aprovar e Negar (aprovar é só por botão);
//! - **marcas** (F28.10): círculo, seta e legenda sobre a tela inteira, transparente e sem pegar o mouse, para
//!   mostrar onde o Orion vai agir antes de agir e apontar sem clicar no modo "me ensina".
//!
//! Protocolo. Principal → filho: `{"init":{"kind":"voz"|"legenda","english":bool}}` na primeira linha, depois
//! `{"ev":"voz","status":"recording|transcribing|thinking|speaking|starting|","parar":bool}` (sem `parar`, o botão some),
//! `{"ev":"nivel","b":[8 números]}` (faixas de frequência, ver `orion_voice::level`) e
//! `{"ev":"legenda","linhas":["…"],"traduzindo":bool}` (vazio esconde), `{"ev":"ao_vivo", …estado da sessão}`
//! (`ativa:false` esconde) e `{"ev":"marcas","marcas":[{"tipo","retangulo":[x,y,l,a],"texto"}]}` (posições em
//! pixels físicos da tela). Filho → principal: `{"op":"parar"}`; a pílula ao vivo manda `pausar`, `retomar`,
//! `encerrar`, e `aprovar`/`negar` com `{"arg":{"id":…}}`.
//!
//! Nada aqui grava ou envia: a janela só mostra números e texto que o principal manda
//! (REGRAS.md: voz por clique é canal do agente; aprovar nunca é por voz).
use dioxus::desktop::{use_window, Config, DesktopContext, LogicalPosition, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

/// Variável de ambiente que faz o `orion.exe` abrir só uma destas janelas: `voz`, `legenda`, `ao_vivo` ou `marcas`.
pub const CHILD_ENV: &str = "ORION_SOBREPOSICAO_UI";

/// Barras da onda da barra de voz.
pub const BARS: usize = 23;
/// Tamanho da janela da barra de voz (a pílula e a sombra).
pub const HUD_SIZE: (f64, f64) = (300.0, 64.0);
/// Altura da janela das legendas; a largura acompanha o monitor.
pub const CAPTION_HEIGHT: f64 = 150.0;

/// Bolinha do modo ao vivo no topo (fechada) e com a barra de controles (mouse em cima ou cartão).
pub const ORB_SIZE: (f64, f64) = (64.0, 56.0);
pub const ORB_OPEN: (f64, f64) = (380.0, 176.0);
/// Tamanho da prévia da bolinha aberta.
pub const LIVE_SIZE: (f64, f64) = ORB_OPEN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Voice,
    Captions,
    Live,
    Marks,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "voz" => Some(Self::Voice),
            "legenda" => Some(Self::Captions),
            "ao_vivo" => Some(Self::Live),
            "marcas" => Some(Self::Marks),
            _ => None,
        }
    }
}

/// Uma marca na tela (posição em pixels físicos).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub kind: String,
    pub rect: Option<[i32; 4]>,
    /// Pontos do traço livre ou da seta.
    pub points: Vec<[i32; 2]>,
    pub text: String,
}

/// O que a janela das marcas mostra: os desenhos e a legenda grande do meio da tela.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarksState {
    pub active: bool,
    pub marks: Vec<Mark>,
    /// O que o Orion ouviu, ainda pela metade (`heard_partial`) ou a frase inteira.
    pub heard: String,
    pub heard_partial: bool,
    pub phase: String,
    /// Últimos passos, do mais antigo ao mais novo, já em frase curta ("Clicou · notepad").
    pub steps: Vec<String>,
}

/// Estado da sessão ao vivo para a pílula, já conferido.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LiveState {
    pub active: bool,
    pub phase: String,
    pub paused_reason: Option<String>,
    pub left_s: u64,
    pub heard: String,
    pub heard_partial: bool,
    pub answer: String,
    pub task: Option<String>,
    pub step: Option<String>,
    pub card: Option<(String, String)>,
    pub agent: String,
    pub cloud: Option<String>,
    pub error: Option<String>,
    /// Volume do microfone, 0 a 1: a bolinha cresce com a sua voz.
    pub level: f32,
    /// Duração da sessão, para o anel do tempo em volta da bolinha.
    pub total_s: u64,
    /// Modelo que está respondendo (agente), se houver.
    pub model: Option<String>,
    /// Últimos passos já resumidos ("Clicou · notepad"), o mais novo primeiro.
    pub steps: Vec<String>,
}

pub fn parse_live(v: &Value) -> LiveState {
    let s = |k: &str| v[k].as_str().map(|t| crate::model::ellipsize(t, 140)).unwrap_or_default();
    LiveState {
        active: v["ativa"].as_bool().unwrap_or(false),
        phase: s("fase"),
        paused_reason: v["motivo_pausa"].as_str().map(str::to_string),
        left_s: v["restante_s"].as_u64().unwrap_or(0),
        heard: s("ouvido"),
        heard_partial: v["ouvido_parcial"].as_bool().unwrap_or(false),
        answer: s("resposta"),
        task: v["tarefa"].as_str().map(|t| crate::model::ellipsize(t, 120)),
        step: v["passos"][0]["texto"].as_str().or_else(|| v["passos"][0]["acao"].as_str()).map(|t| crate::model::ellipsize(t, 100)),
        card: v["cartao"]["id"].as_str().map(|id| (id.to_string(), v["cartao"]["motivo"].as_str().map(|m| crate::model::ellipsize(m, 140)).unwrap_or_default())),
        agent: v["agente"]["estado"].as_str().unwrap_or("").to_string(),
        cloud: (v["saiu_do_pc"].as_bool().unwrap_or(false)).then(|| v["agente"]["nuvem"].as_str().unwrap_or("nuvem").to_string()),
        error: v["erro"].as_str().map(|t| crate::model::ellipsize(t, 140)),
        level: v["nivel"].as_f64().filter(|f| f.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0) as f32,
        total_s: v["duracao_s"].as_u64().unwrap_or(0),
        model: v["agente"]["modelo"].as_str().filter(|m| !m.is_empty()).map(|m| crate::model::ellipsize(m, 28)),
        steps: v["passos"].as_array().map(|a| a.iter().take(3).filter_map(passo_curto).collect()).unwrap_or_default(),
    }
}

/// Rótulo da fase na pílula.
pub fn live_label(phase: &str, en: bool) -> &'static str {
    match (phase, en) {
        ("ouvindo", false) => "Ouvindo",
        ("ouvindo", true) => "Listening",
        ("pensando", false) => "Pensando",
        ("pensando", true) => "Thinking",
        ("agindo", false) => "Agindo",
        ("agindo", true) => "Acting",
        ("esperando", false) => "Esperando o seu cartão",
        ("esperando", true) => "Waiting for your approval",
        ("pausado", false) => "Pausado",
        ("pausado", true) => "Paused",
        ("falando", false) => "Falando",
        ("falando", true) => "Speaking",
        (_, false) => "Ao vivo",
        (_, true) => "Live",
    }
}

pub fn mmss(s: u64) -> String {
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Mensagem do principal já interpretada.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Voice { status: String, stoppable: bool },
    Level([f32; 8]),
    Captions { lines: Vec<String>, translating: bool },
    Live(Box<LiveState>),
    Marks(Box<MarksState>),
}

/// Passo da sessão em frase curta: o do Orion pelo verbo e o programa; o do agente pelo resumo dele.
fn prog_de(p: &Value) -> &str {
    p["programa"].as_str().unwrap_or("")
}

/// Ação que a lista não conhece: a primeira letra maiúscula e os `_` viram espaço.
fn capitaliza(acao: &str, prog: &str) -> String {
    let t = acao.replace('_', " ");
    let mut c = t.chars();
    let t = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    if prog.is_empty() { t } else { format!("{t} · {}", crate::model::ellipsize(prog, 20)) }
}

pub fn passo_curto(p: &Value) -> Option<String> {
    if let Some(t) = p["texto"].as_str().filter(|t| !t.trim().is_empty()) {
        return Some(crate::model::ellipsize(t, 48));
    }
    let verbo = match p["acao"].as_str()? {
        "clicar" | "clicar_posicao" => "Clicou",
        "abrir" => "Abriu",
        "digitar" => "Digitou",
        "selecionar" => "Escolheu",
        "tecla" => "Apertou",
        "trocar_janela" => "Trocou de janela",
        "abrir_programa" => "Abriu o programa",
        "minimizar" => "Minimizou",
        "maximizar" => "Maximizou",
        "restaurar" => "Restaurou",
        "fechar" => "Fechou",
        "rolar" => "Rolou",
        "desenhar" => "Desenhou",
        outro => return Some(capitaliza(outro, prog_de(p))),
    };
    let prog = p["programa"].as_str().unwrap_or("");
    Some(if prog.is_empty() { verbo.to_string() } else { format!("{verbo} · {}", crate::model::ellipsize(prog, 20)) })
}

fn parse_mark(m: &Value) -> Mark {
    let n = |x: &Value| x.as_i64().unwrap_or(0).clamp(-100_000, 100_000) as i32;
    Mark {
        kind: m["tipo"].as_str().unwrap_or("acao").to_string(),
        rect: m["retangulo"].as_array().filter(|r| r.len() == 4).map(|r| std::array::from_fn(|i| n(&r[i]))),
        points: m["pontos"].as_array().map(|a| a.iter().take(200).filter_map(|p| p.as_array().filter(|p| p.len() == 2).map(|p| [n(&p[0]), n(&p[1])])).collect()).unwrap_or_default(),
        text: m["texto"].as_str().map(|t| crate::model::ellipsize(t, 160)).unwrap_or_default(),
    }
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
        "ao_vivo" => Incoming::Live(Box::new(parse_live(v))),
        "marcas" => Incoming::Marks(Box::new(MarksState {
            active: v["ativa"].as_bool().unwrap_or(true),
            marks: v["marcas"].as_array().map(|a| a.iter().take(12).map(parse_mark).collect()).unwrap_or_default(),
            heard: v["ouvido"].as_str().map(|t| crate::model::ellipsize(t, 160)).unwrap_or_default(),
            heard_partial: v["parcial"].as_bool().unwrap_or(false),
            phase: v["fase"].as_str().unwrap_or("").to_string(),
            steps: v["passos"].as_array().map(|a| a.iter().take(3).rev().filter_map(passo_curto).collect()).unwrap_or_default(),
        })),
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
    notify_arg(op, serde_json::json!({}));
}

fn notify_arg(op: &str, arg: Value) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", serde_json::json!({"id":0,"op":op,"arg":arg}));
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
        (false, Kind::Live) => ORB_SIZE,
        (false, Kind::Marks) => (800.0, 600.0),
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
    let head = crate::head(backdrop);
    let cfg = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color(if launch.preview { (24, 26, 30, 255) } else { (0, 0, 0, 0) })
        .with_data_directory(orion_ui::webview_data_dir())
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
    orion_ui::use_pause_when_hidden();
    let body = match launch.kind {
        Kind::Voice => rsx! { VoiceOverlay { launch: launch.clone() } },
        Kind::Captions => rsx! { CaptionOverlay { launch: launch.clone() } },
        Kind::Live => rsx! { LiveOverlay { launch: launch.clone() } },
        Kind::Marks => rsx! { MarksOverlay { launch: launch.clone() } },
    };
    if !launch.preview {
        return body;
    }
    let (w, h, bottom) = match launch.kind {
        Kind::Voice => (HUD_SIZE.0, HUD_SIZE.1, 24.0),
        Kind::Captions => (820.0, CAPTION_HEIGHT, 8.0),
        Kind::Live => (LIVE_SIZE.0, LIVE_SIZE.1, 220.0),
        Kind::Marks => (900.0, 340.0, 20.0),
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
                        Incoming::Captions { .. } | Incoming::Live(_) | Incoming::Marks(_) => {}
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


/// Coloca a bolinha ao vivo no topo do monitor, centrada.
fn place_top(w: &DesktopContext, size: (f64, f64), gap: f64) {
    if let Some(m) = w.current_monitor().or_else(|| w.primary_monitor()) {
        let scale = m.scale_factor();
        let (msize, mpos) = (m.size().to_logical::<f64>(scale), m.position().to_logical::<f64>(scale));
        w.set_inner_size(LogicalSize::new(size.0, size.1));
        w.set_outer_position(LogicalPosition::new(mpos.x + (msize.width - size.0) / 2.0, mpos.y + gap));
    }
    #[cfg(windows)]
    {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        orion_platform::style_overlay_window(w.hwnd(), false);
        // F28: a bolinha fica fora da foto que o Orion tira da tela
        orion_platform::exclude_from_capture(w.hwnd(), true);
    }
}

/// A bolinha do modo ao vivo: um ponto no topo da tela que cresce com a sua voz e muda com o estado
/// (ouvindo, pensando, agindo, pausado). Fechada, a janela é do tamanho dela, para não tampar a barra de
/// título de ninguém; com o mouse em cima ou com um cartão, abre a barra com o tempo e os botões.
#[component]
fn LiveOverlay(launch: Launch) -> Element {
    let window = use_window();
    let preview = launch.preview;
    let mut st = use_signal(move || {
        if preview {
            LiveState { active: true, phase: "agindo".into(), left_s: 840, total_s: 1200, heard: "clica em Salvar".into(), step: Some("Vou clicar em «Salvar»".into()), agent: "pronto".into(), level: 0.5, model: Some("gemini-2.5-flash".into()), ..Default::default() }
        } else {
            LiveState::default()
        }
    });
    let mut hover = use_signal(move || preview);
    // F28.14: pedido escrito; enquanto você escreve, a barra não fecha ao tirar o mouse
    let mut draft = use_signal(String::new);
    let mut typing = use_signal(|| false);
    let mut shown = use_signal(|| false);
    {
        let window = window.clone();
        let inbox = launch.inbox.clone();
        use_future(move || {
            let (window, inbox) = (window.clone(), inbox.clone());
            async move {
                let Some(mut rx) = inbox.lock().unwrap().take() else { return };
                while let Some(m) = rx.recv().await {
                    if let Incoming::Live(s) = m {
                        let on = s.active;
                        if on && !shown() {
                            place_top(&window, if s.card.is_some() { ORB_OPEN } else { ORB_SIZE }, 6.0);
                        }
                        if on != shown() {
                            window.set_visible(on);
                            shown.set(on);
                        }
                        st.set(*s);
                    }
                }
                window.close();
            }
        });
    }
    let s = st();
    let open = hover() || s.card.is_some();
    {
        // abre e fecha a janela junto com a barra
        let window = window.clone();
        use_effect(move || {
            let aberto = hover() || st.read().card.is_some();
            if shown() && !preview {
                place_top(&window, if aberto { ORB_OPEN } else { ORB_SIZE }, 6.0);
            }
        });
    }
    let en = launch.english;
    let paused = s.phase == "pausado";
    let label = live_label(&s.phase, en);
    let left = crate::ui::tempo_restante(s.left_s);
    // a bolinha cresce até 45% com a voz; parada, respira devagar pelo CSS
    let lv = format!("{:.2}", s.level.clamp(0.0, 1.0));
    let card = s.card.clone();
    let card_id = card.as_ref().map(|c| c.0.clone()).unwrap_or_default();
    let sub = if let Some((_, motivo)) = &s.card {
        motivo.clone()
    } else if paused {
        s.paused_reason.clone().map(|r| format!("{} {r}", crate::ui::tr(en, "Pausado porque", "Paused because"))).unwrap_or_default()
    } else if let Some(e) = &s.error {
        e.clone()
    } else {
        crate::ui::tr(en, "Mexer no mouse ou Esc duas vezes pausa", "Moving the mouse or Esc twice pauses").to_string()
    };
    let drag = window.clone();
    let (kb, kb2) = (window.clone(), window.clone());
    let _ = (&kb, &kb2);
    rsx! {
        div { class: if open { "iorb-wrap open" } else { "iorb-wrap" },
            onmouseenter: move |_| hover.set(true),
            onmouseleave: move |_| if !preview && !typing() && draft.peek().trim().is_empty() { hover.set(false) },
            div { class: "iorb", "data-st": "{s.phase}", title: "{label}", onmousedown: move |_| drag.drag(),
                canvas { class: "isl-esfera", "data-st": "{s.phase}", "data-lv": "{lv}", "aria-hidden": "true" }
            }
            if open {
                div { class: "iorb-bar", onmousedown: move |e| e.stop_propagation(),
                    div { class: "iorb-top",
                        span { class: "iorb-st", "{label}" }
                        if let Some(m) = &s.model {
                            span { class: "iorb-model", "{m}" }
                        }
                        if let Some(c) = &s.cloud {
                            span { class: "iorb-tag", title: crate::ui::tr(en, "O texto vai para o agente", "The text goes to the agent"), "{c}" }
                        }
                        span { class: "iorb-time", "{left}" }
                    }
                    p { class: "iorb-sub", "{sub}" }
                    if s.card.is_none() {
                        div { class: if typing() { "isl-lask on" } else { "isl-lask" },
                            input { class: "isl-lin", r#type: "text", maxlength: "2000", spellcheck: "false",
                                placeholder: crate::ui::tr(en, "Escreva um pedido", "Type a request"), value: "{draft}",
                                // a bolinha não rouba o foco; o clique no campo deixa ela receber teclado até sair dele
                                onmousedown: move |_| {
                                    #[cfg(windows)]
                                    {
                                        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
                                        orion_platform::overlay_keyboard(kb.hwnd(), true);
                                    }
                                },
                                onfocus: move |_| typing.set(true),
                                onblur: move |_| {
                                    typing.set(false);
                                    #[cfg(windows)]
                                    {
                                        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
                                        orion_platform::overlay_keyboard(kb2.hwnd(), false);
                                    }
                                },
                                oninput: move |e| draft.set(e.value()),
                                onkeydown: move |e| {
                                    if e.key() == Key::Enter {
                                        e.prevent_default();
                                        let t = draft.peek().trim().to_string();
                                        if !t.is_empty() {
                                            draft.set(String::new());
                                            notify_arg("pedido", serde_json::json!({"texto": t}));
                                        }
                                    }
                                },
                            }
                        }
                    }
                    div { class: "iorb-btns",
                        if let Some((id, _)) = card {
                            button { class: "iorb-b ok", onclick: move |_| notify_arg("aprovar", serde_json::json!({"id": id.clone()})), {crate::ui::tr(en, "Aprovar", "Approve")} }
                            button { class: "iorb-b", onclick: move |_| notify_arg("negar", serde_json::json!({"id": card_id.clone()})), {crate::ui::tr(en, "Negar", "Deny")} }
                        } else if paused {
                            button { class: "iorb-b ok", onclick: move |_| notify("retomar"), {crate::ui::tr(en, "Continuar", "Resume")} }
                        } else {
                            button { class: "iorb-b", onclick: move |_| notify("pausar"), {crate::ui::tr(en, "Pausar", "Pause")} }
                        }
                        button { class: "iorb-b danger", onclick: move |_| notify("encerrar"), {crate::ui::tr(en, "Encerrar", "End")} }
                    }
                }
            }
        }
    }
}

/// Elipse em volta do item, já em coordenadas da janela das marcas.
#[derive(Debug, Clone, PartialEq)]
pub struct Anel {
    pub key: usize,
    pub class: String,
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
}

/// Seta: a linha e o triângulo da ponta (`points` do SVG).
#[derive(Debug, Clone, PartialEq)]
pub struct Seta {
    pub key: usize,
    pub class: String,
    pub sx: f64,
    pub sy: f64,
    pub ex: f64,
    pub ey: f64,
    pub ponta: String,
}

/// Destaque de área (retângulo de cantos redondos).
#[derive(Debug, Clone, PartialEq)]
pub struct Caixa {
    pub key: usize,
    pub class: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Traço livre (`points` da polyline).
#[derive(Debug, Clone, PartialEq)]
pub struct Traco {
    pub key: usize,
    pub class: String,
    pub pontos: String,
}

/// O que se desenha para as marcas, separado por forma.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Desenho {
    pub aneis: Vec<Anel>,
    pub setas: Vec<Seta>,
    pub caixas: Vec<Caixa>,
    pub tracos: Vec<Traco>,
}

fn ponta(sx: f64, sy: f64, ex: f64, ey: f64) -> String {
    let (dx, dy) = (ex - sx, ey - sy);
    let n = (dx * dx + dy * dy).sqrt().max(1.0);
    let (ux, uy) = (dx / n, dy / n);
    let (bx, by) = (ex - ux * 14.0, ey - uy * 14.0);
    format!("{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}", ex, ey, bx - uy * 7.0, by + ux * 7.0, bx + uy * 7.0, by - ux * 7.0)
}

/// Seta que chega no item vindo de fora dele (de cima à esquerda; perto da borda, de baixo à direita).
fn seta_ate(key: usize, class: &str, cx: f64, cy: f64, rx: f64, ry: f64) -> Seta {
    let (sx, sy) = if cx - rx - 56.0 > 4.0 && cy - ry - 44.0 > 4.0 { (cx - rx - 56.0, cy - ry - 44.0) } else { (cx + rx + 56.0, cy + ry + 44.0) };
    let (ex, ey) = (cx + (sx - cx).signum() * rx * 0.72, cy + (sy - cy).signum() * ry * 0.72);
    Seta { key, class: class.to_string(), sx, sy, ex, ey, ponta: ponta(sx, sy, ex, ey) }
}

/// Converte as marcas em formas na janela que começa em `origin` (pixels físicos), com a escala do monitor.
pub fn desenho(marks: &[Mark], origin: (i32, i32), scale: f64) -> Desenho {
    let mut d = Desenho::default();
    let ponto = |p: [i32; 2]| {
        let s = if scale > 0.0 { scale } else { 1.0 };
        (((p[0] - origin.0) as f64) / s, ((p[1] - origin.1) as f64) / s)
    };
    for (k, m) in marks.iter().enumerate() {
        let class = format!("imk imk-{}", m.kind);
        let anel = m.rect.map(|r| {
            let (x, y, w, h) = to_local(r, origin, scale);
            (x, y, w, h, x + w / 2.0, y + h / 2.0, w / 2.0 + 12.0, h / 2.0 + 10.0)
        });
        match m.kind.as_str() {
            "acao" | "ensino" | "feito" => {
                if let Some((_, _, _, _, cx, cy, rx, ry)) = anel {
                    d.aneis.push(Anel { key: k, class: class.clone(), cx, cy, rx, ry });
                    if m.kind != "feito" {
                        d.setas.push(seta_ate(k, &class, cx, cy, rx, ry));
                    }
                }
            }
            "circulo" => {
                if let Some((_, _, _, _, cx, cy, rx, ry)) = anel {
                    d.aneis.push(Anel { key: k, class, cx, cy, rx, ry });
                }
            }
            "destaque" => {
                if let Some((x, y, w, h, ..)) = anel {
                    d.caixas.push(Caixa { key: k, class, x: x - 6.0, y: y - 4.0, w: w + 12.0, h: h + 8.0 });
                }
            }
            "seta" => {
                if let [a, b] = m.points[..] {
                    let ((sx, sy), (ex, ey)) = (ponto(a), ponto(b));
                    d.setas.push(Seta { key: k, class, sx, sy, ex, ey, ponta: ponta(sx, sy, ex, ey) });
                } else if let Some((_, _, _, _, cx, cy, rx, ry)) = anel {
                    d.setas.push(seta_ate(k, &class, cx, cy, rx, ry));
                }
            }
            "traco" if m.points.len() >= 2 => {
                let pontos = m.points.iter().map(|p| ponto(*p)).map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ");
                d.tracos.push(Traco { key: k, class, pontos });
            }
            _ => {}
        }
    }
    d
}

/// Retângulo em pixels físicos → posição lógica dentro da janela das marcas.
/// Retângulo `[x, y, largura, altura]` que cobre todos os monitores, em pixels físicos da área de trabalho.
pub fn uniao(monitores: &[[i32; 4]]) -> Option<[i32; 4]> {
    let x0 = monitores.iter().map(|m| m[0]).min()?;
    let y0 = monitores.iter().map(|m| m[1]).min()?;
    let x1 = monitores.iter().map(|m| m[0] + m[2]).max()?;
    let y1 = monitores.iter().map(|m| m[1] + m[3]).max()?;
    Some([x0, y0, x1 - x0, y1 - y0])
}

/// O monitor que contém o ponto (em pixels físicos), se algum.
pub fn monitor_de(monitores: &[[i32; 4]], (x, y): (i32, i32)) -> Option<[i32; 4]> {
    monitores.iter().copied().find(|m| x >= m[0] && y >= m[1] && x < m[0] + m[2] && y < m[1] + m[3])
}

pub fn to_local(rect: [i32; 4], origin: (i32, i32), scale: f64) -> (f64, f64, f64, f64) {
    let s = if scale > 0.0 { scale } else { 1.0 };
    (((rect[0] - origin.0) as f64) / s, ((rect[1] - origin.1) as f64) / s, rect[2].max(1) as f64 / s, rect[3].max(1) as f64 / s)
}

/// A legenda grande do meio da tela: o que você disse (em cima, apagado) e o que o Orion vai fazer ou
/// responde (embaixo, maior). A frase do Orion é a legenda mais nova, ou a da ação em andamento.
pub fn legenda_central(st: &MarksState) -> (String, String) {
    let principal = st
        .marks
        .iter()
        .rev()
        .find(|m| m.rect.is_none() && m.kind == "legenda" && !m.text.is_empty())
        .or_else(|| st.marks.iter().rev().find(|m| matches!(m.kind.as_str(), "acao" | "feito") && !m.text.is_empty()))
        .map(|m| m.text.clone())
        .unwrap_or_default();
    let ouvido = if st.heard.is_empty() { String::new() } else { format!("{}{}", st.heard, if st.heard_partial { "…" } else { "" }) };
    (ouvido, principal)
}

/// A camada transparente sobre a tela, do tamanho do monitor e sem pegar o mouse: desenhos, rótulos perto
/// dos itens e a legenda grande do meio.
#[component]
fn MarksOverlay(launch: Launch) -> Element {
    let window = use_window();
    let preview = launch.preview;
    let mut st = use_signal(move || {
        if preview {
            MarksState {
                active: true,
                heard: "me mostra onde salvo esse arquivo".into(),
                steps: vec!["Trocou de janela · winword".into(), "Leu a janela".into()],
                marks: vec![
                    Mark { kind: "ensino".into(), rect: Some([120, 40, 96, 30]), points: vec![], text: "Salvar".into() },
                    Mark { kind: "destaque".into(), rect: Some([560, 46, 250, 24]), points: vec![], text: String::new() },
                    Mark { kind: "traco".into(), rect: None, points: vec![[560, 82], [620, 86], [690, 80], [760, 85], [810, 81]], text: String::new() },
                    Mark { kind: "legenda".into(), rect: None, points: vec![], text: "É aqui, em «Salvar». Quer que eu clique?".into() },
                ],
                ..Default::default()
            }
        } else {
            MarksState::default()
        }
    });
    // a janela cobre todos os monitores (F28.14): origem física dela e o monitor da legenda do meio
    let mut frame = use_signal(|| ((0i32, 0i32), 1.0f64));
    let mut alvo = use_signal(|| None::<[i32; 4]>);
    {
        let window = window.clone();
        let inbox = launch.inbox.clone();
        use_future(move || {
            let (window, inbox) = (window.clone(), inbox.clone());
            async move {
                let Some(mut rx) = inbox.lock().unwrap().take() else { return };
                let mut shown = false;
                while let Some(m) = rx.recv().await {
                    if let Incoming::Marks(v) = m {
                        let on = v.active;
                        if on {
                            // F28.14: uma janela só cobre todos os monitores, em pixels físicos. A janela é uma
                            // superfície única, então converter pela escala dela vale em qualquer monitor, mesmo
                            // com DPI diferente em cada um. A legenda do meio vai para o monitor da primeira marca
                            // com posição (ou o principal).
                            use dioxus::desktop::tao::dpi::{PhysicalPosition, PhysicalSize};
                            let rect = |mo: &dioxus::desktop::tao::monitor::MonitorHandle| {
                                let (p, sz) = (mo.position(), mo.size());
                                [p.x, p.y, sz.width as i32, sz.height as i32]
                            };
                            let mons: Vec<[i32; 4]> = window.available_monitors().map(|m| rect(&m)).collect();
                            if let Some(u) = uniao(&mons) {
                                // o Windows pode redimensionar a janela ao trocar de DPI: confere a cada atualização
                                let (pos, tam) = (window.outer_position().ok(), window.inner_size());
                                if !shown || pos.map(|p| (p.x, p.y)) != Some((u[0], u[1])) || (tam.width as i32, tam.height as i32) != (u[2], u[3]) {
                                    window.set_outer_position(PhysicalPosition::new(u[0], u[1]));
                                    window.set_inner_size(PhysicalSize::new(u[2] as u32, u[3] as u32));
                                }
                                frame.set(((u[0], u[1]), window.scale_factor()));
                            }
                            let centro = v.marks.iter().find_map(|m| m.rect).map(|r| (r[0] + r[2] / 2, r[1] + r[3] / 2));
                            let principal = window.primary_monitor().map(|m| rect(&m));
                            alvo.set(centro.and_then(|c| monitor_de(&mons, c)).or(principal).or_else(|| mons.first().copied()));
                            if !shown {
                                let _ = window.set_ignore_cursor_events(true);
                                #[cfg(windows)]
                                {
                                    use dioxus::desktop::tao::platform::windows::WindowExtWindows;
                                    orion_platform::style_overlay_window(window.hwnd(), true);
                                    // F28: marcas, desenhos e a legenda do meio ficam fora da foto da tela
                                    orion_platform::exclude_from_capture(window.hwnd(), true);
                                }
                            }
                        }
                        if on != shown {
                            window.set_visible(on);
                            shown = on;
                        }
                        st.set(*v);
                    }
                }
                window.close();
            }
        });
    }
    let (origin, scale) = frame();
    // área da legenda do meio: o monitor escolhido, em pixels da janela (na prévia, a janela inteira)
    let area = alvo().map(|m| {
        let (x, y, w, h) = to_local(m, origin, scale);
        format!("left:{x:.0}px;top:{y:.0}px;width:{w:.0}px;height:{h:.0}px")
    });
    let area = area.unwrap_or_else(|| "inset:0".into());
    let estado = st();
    let d = desenho(&estado.marks, origin, scale);
    let (ouvido, principal) = legenda_central(&estado);
    // rótulos perto dos itens: só os desenhos com texto (a ação já está na legenda do meio)
    let rotulos: Vec<(usize, String, String)> = estado
        .marks
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.text.is_empty() && matches!(m.kind.as_str(), "ensino" | "circulo" | "destaque" | "seta" | "traco"))
        .filter_map(|(k, m)| {
            let (x, y, h) = match (m.rect, m.points.first()) {
                (Some(r), _) => {
                    let (x, y, _, h) = to_local(r, origin, scale);
                    (x, y, h)
                }
                (None, Some(p)) => {
                    let (x, y, _, _) = to_local([p[0], p[1], 1, 1], origin, scale);
                    (x, y, 0.0)
                }
                _ => return None,
            };
            let top = if y > 80.0 { y - 62.0 } else { y + h + 20.0 };
            Some((k, format!("left:{:.0}px;top:{:.0}px", (x - 40.0).max(8.0), top), m.text.clone()))
        })
        .collect();
    let pensando = estado.phase == "pensando";
    rsx! {
        div { class: "imarks",
            svg { class: "imarks-svg", width: "100%", height: "100%",
                // cada forma vai duas vezes: um contorno escuro largo por baixo e o traço branco por cima, para
                // aparecer em janela clara e escura
                for c in d.caixas.iter() {
                    g { key: "c{c.key}", class: "{c.class}",
                        rect { class: "imk-sob", x: "{c.x:.1}", y: "{c.y:.1}", width: "{c.w:.1}", height: "{c.h:.1}", rx: "8" }
                        rect { class: "imk-tr", x: "{c.x:.1}", y: "{c.y:.1}", width: "{c.w:.1}", height: "{c.h:.1}", rx: "8" }
                    }
                }
                for a in d.aneis.iter() {
                    g { key: "a{a.key}", class: "{a.class}",
                        ellipse { class: "imk-sob", cx: "{a.cx:.1}", cy: "{a.cy:.1}", rx: "{a.rx:.1}", ry: "{a.ry:.1}" }
                        ellipse { class: "imk-tr", cx: "{a.cx:.1}", cy: "{a.cy:.1}", rx: "{a.rx:.1}", ry: "{a.ry:.1}" }
                    }
                }
                for t in d.tracos.iter() {
                    g { key: "t{t.key}", class: "{t.class}",
                        polyline { class: "imk-sob", points: "{t.pontos}" }
                        polyline { class: "imk-tr", points: "{t.pontos}" }
                    }
                }
                for f in d.setas.iter() {
                    g { key: "s{f.key}", class: "{f.class} imk-arrow",
                        line { class: "imk-sob", x1: "{f.sx:.1}", y1: "{f.sy:.1}", x2: "{f.ex:.1}", y2: "{f.ey:.1}" }
                        polygon { class: "imk-sob", points: "{f.ponta}" }
                        line { class: "imk-tr", x1: "{f.sx:.1}", y1: "{f.sy:.1}", x2: "{f.ex:.1}", y2: "{f.ey:.1}" }
                        polygon { class: "imk-tr", points: "{f.ponta}" }
                    }
                }
            }
            for (k, style, text) in rotulos.iter() {
                span { key: "r{k}", class: "imk-txt", style: "{style}", "{text}" }
            }
            if !ouvido.is_empty() || !principal.is_empty() || pensando || (!estado.steps.is_empty() && estado.phase != "ouvindo") {
                div { class: "icap-area", style: "{area}",
                div { class: "icap",
                    if !ouvido.is_empty() {
                        p { class: if estado.heard_partial { "icap-heard partial" } else { "icap-heard" }, "{ouvido}" }
                    }
                    if !principal.is_empty() {
                        p { class: "icap-main", "{principal}" }
                    } else if pensando {
                        p { class: "icap-main icap-dots", span {} span {} span {} }
                    }
                    if !estado.steps.is_empty() {
                        div { class: "icap-steps",
                            for (i, passo) in estado.steps.iter().enumerate() {
                                span { key: "{i}-{passo}", class: if i + 1 == estado.steps.len() { "icap-step new" } else { "icap-step" }, "{passo}" }
                            }
                        }
                    }
                }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn marcas_cobrem_todos_os_monitores() {
        // principal 1920x1080 a 100% e um 4K à esquerda, um pouco mais alto
        let mons = [[0, 0, 1920, 1080], [-3840, -300, 3840, 2160]];
        assert_eq!(uniao(&mons), Some([-3840, -300, 5760, 2160]));
        assert_eq!(monitor_de(&mons, (-100, 500)), Some(mons[1]));
        assert_eq!(monitor_de(&mons, (100, 500)), Some(mons[0]));
        assert_eq!(monitor_de(&mons, (100, 1500)), None);
        assert_eq!(uniao(&[]), None);
        // um item no 4K, em pixels físicos, cai no lugar certo da janela com a escala dela
        let (x, y, _, _) = to_local([-3000, 200, 100, 40], (-3840, -300), 1.5);
        assert_eq!((x.round(), y.round()), (560.0, 333.0));
    }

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
    fn ao_vivo_e_marcas_do_principal() {
        let Some(Incoming::Live(s)) = parse_incoming(&json!({"ev":"ao_vivo","ativa":true,"fase":"esperando","restante_s":75,"cartao":{"id":"a1","motivo":"ação para enviar"},"saiu_do_pc":true,"agente":{"estado":"pronto","nuvem":"Anthropic"}})) else { panic!() };
        assert!(s.active && s.card == Some(("a1".into(), "ação para enviar".into())));
        assert_eq!((mmss(s.left_s), s.cloud.as_deref()), ("01:15".into(), Some("Anthropic")));
        assert_eq!(live_label("pausado", false), "Pausado");
        let Some(Incoming::Marks(m)) = parse_incoming(&json!({"ev":"marcas","ouvido":"clica em Salvar","parcial":false,"marcas":[{"tipo":"acao","retangulo":[10,20,30,40],"texto":"x"},{"tipo":"legenda","retangulo":null,"texto":"y"},{"tipo":"traco","pontos":[[0,0],[5,5]],"texto":""}]})) else { panic!() };
        assert_eq!((m.marks[0].rect, m.marks[1].rect), (Some([10, 20, 30, 40]), None));
        assert_eq!(legenda_central(&m), ("clica em Salvar".to_string(), "y".to_string()), "a legenda nova ganha da ação");
        let d = desenho(&m.marks, (0, 0), 1.0);
        assert_eq!((d.aneis.len(), d.setas.len(), d.tracos.len()), (1, 1, 1));
        assert_eq!(to_local([150, 250, 40, 20], (100, 200), 2.0), (25.0, 25.0, 20.0, 10.0));
    }

    #[test]
    fn rotulos_e_estados() {
        assert!(voice_active("speaking") && !voice_active("idle") && !voice_active(""));
        assert_eq!(voice_label("recording", false), "Ouvindo");
        assert_eq!(voice_label("thinking", true), "Thinking");
    }
}
