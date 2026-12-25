//! Camadas por cima da janela: paleta (Ctrl K), captura rápida (Ctrl Alt O) e mini-janela (Ctrl Alt Espaço).
//! Módulo filho de `ui` (usa o `Ctx` e as ações dele); regras testáveis em [`crate::palette`]; CSS `.ov-*` em `layers.css`.
use super::*;
use crate::palette::{self, CapKind, DictationEnd, Mic, NoteHit, Pick, Shortcut, CAP_KINDS};

pub const CSS: &str = include_str!("../assets/layers.css");

/// Tamanho da mini-janela e mínimo normal da janela principal (para devolver ao sair).
const MINI_W: f64 = 660.0;
const MINI_H: f64 = 360.0;
const MAIN_MIN: (f64, f64) = (1000.0, 640.0);

/// Estado das camadas. Os sinais são `Copy`: o `App` cria uma vez e passa adiante.
#[derive(Clone, Copy, PartialEq)]
pub struct Ov {
    pal_open: Signal<bool>,
    pal_q: Signal<String>,
    pal_sel: Signal<usize>,
    qcap_open: Signal<bool>,
    qcap_text: Signal<String>,
    qcap_kind: Signal<CapKind>,
    /// "Isso?" com Click to Do (Ctrl Alt I) aberto.
    isso_open: Signal<bool>,
    /// Aberto pela paleta: tira uma foto nova (a janela sai da frente antes).
    isso_fresh: Signal<bool>,
    mini: Signal<bool>,
    /// Ditado: desligado, gravando ou transcrevendo.
    mic: Signal<Mic>,
    /// A gravação atual já apareceu ativa no núcleo.
    mic_seen: Signal<bool>,
    /// Tamanho e posição da janela antes da mini-janela, para voltar.
    saved: Signal<Option<(f64, f64)>>,
}

pub fn use_ov(scene: &str) -> Ov {
    if scene == "mini" {
        use_hook(|| shrink(&dioxus::desktop::window()));
    }
    Ov {
        pal_open: use_signal(|| scene == "paleta"),
        pal_q: use_signal(String::new),
        pal_sel: use_signal(|| 0),
        qcap_open: use_signal(|| scene == "captura"),
        qcap_text: use_signal(String::new),
        qcap_kind: use_signal(|| CapKind::Tarefa),
        isso_open: use_signal(|| scene == "isso"),
        isso_fresh: use_signal(|| false),
        mini: use_signal(|| scene == "mini"),
        mic: use_signal(|| if scene == "ditado" { Mic::On } else { Mic::Off }),
        mic_seen: use_signal(|| false),
        saved: use_signal(|| None),
    }
}

impl Ov {
    fn any_open(&self) -> bool {
        *self.pal_open.peek() || *self.qcap_open.peek() || *self.isso_open.peek()
    }
}

/// A presença na mesa (F18.05) escondeu a janela: na volta, só ela a mostra de novo. Janela que você
/// mesmo escondeu (bandeja, minimizada) continua como estava.
static HIDDEN_BY_PRESENCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Aviso da presença na mesa: `ausente` esconde a janela; `presente` a mostra de novo (se foi a presença
/// que escondeu) e mostra a saudação (REGRAS.md: presença só pausa e retoma, cumprimenta).
pub fn on_presence(ev: &serde_json::Value) {
    use std::sync::atomic::Ordering;
    let window = dioxus::desktop::window();
    match ev["estado"].as_str() {
        Some("ausente") => {
            if window.is_visible() && !window.is_minimized() {
                window.set_visible(false);
                HIDDEN_BY_PRESENCE.store(true, Ordering::Relaxed);
            }
        }
        Some("presente") => {
            if HIDDEN_BY_PRESENCE.swap(false, Ordering::Relaxed) {
                window.set_visible(true);
            }
            if let Some(t) = ev["texto"].as_str().filter(|t| !t.is_empty()) {
                toast(t.to_string());
            }
        }
        _ => {}
    }
}

/// Tecla pressionada na janela: atalhos das camadas e Esc. Devolve `true` se tratou.
pub fn on_key(ctx: Ctx, ov: Ov, e: &KeyboardEvent) -> bool {
    let m = e.modifiers();
    let key = match e.key() {
        Key::Character(c) => c,
        _ => String::new(),
    };
    if let Some(s) = palette::shortcut(m.ctrl(), m.alt(), m.shift(), &key) {
        e.prevent_default();
        match s {
            Shortcut::Palette => toggle_palette(ov),
            Shortcut::QuickCapture => open_capture(ov),
            Shortcut::Mini => toggle_mini(ctx, ov),
            Shortcut::Settings => open_settings(ctx, None),
        }
        return true;
    }
    if e.key() == Key::Escape {
        if ov.any_open() {
            close_all(ov);
            return true;
        }
        if *ov.mini.peek() {
            toggle_mini(ctx, ov);
            return true;
        }
    }
    false
}

/// Aviso do principal (atalho global, bandeja ou ilha): `captura`, `mini`, `mostrar`.
pub fn on_action(ctx: Ctx, ov: Ov, nome: &str) {
    let window = dioxus::desktop::window();
    if nome == "sair" {
        window.close();
        return;
    }
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
    match nome {
        "captura" => open_capture(ov),
        "isso" => open_isso(ov, false),
        "mini" if !*ov.mini.peek() => toggle_mini(ctx, ov),
        "painel" => {
            open_settings(ctx, None);
        }
        // "Ver no Orion" da notificação de aprovação; na entrada, primeiro o login
        "aprovacoes" if *ctx.screen.peek() != Screen::Login => {
            let (mut page, mut cfg) = (ctx.page, ctx.cfg_open);
            cfg.set(false);
            page.set(Page::Approvals);
        }
        // toque no Face ID da ilha de desktop: começa (na entrada) ou cancela a leitura
        "face" => {
            if ctx.face.peek().busy() {
                face_cancel(ctx);
            } else if *ctx.screen.peek() == Screen::Login && ctx.face_available {
                face_start(ctx);
            }
        }
        _ => {}
    }
}

fn close_all(ov: Ov) {
    let (mut p, mut c, mut i) = (ov.pal_open, ov.qcap_open, ov.isso_open);
    if *i.peek() {
        sair_da_tela_cheia();
    }
    p.set(false);
    c.set(false);
    i.set(false);
    refocus();
}

/// Abre o Click to Do: com a foto do atalho ou, pela paleta, com uma foto nova.
fn open_isso(ov: Ov, fresh: bool) {
    close_all(ov);
    let (mut o, mut f) = (ov.isso_open, ov.isso_fresh);
    f.set(fresh);
    o.set(true);
}

/// Fechar a paleta (Esc) tira da página o campo que tinha o foco, e o foco cai no `body`, fora do `.app`
/// que trata as teclas: Ctrl K parava de funcionar e o clique seguinte em Buscar às vezes só devolvia o
/// foco à janela. Depois do quadro seguinte, se ninguém pegou o foco, devolve-o ao `.app`.
fn refocus() {
    let _ = document::eval(
        "requestAnimationFrame(()=>{const a=document.activeElement;if(!a||a===document.body){const r=document.querySelector('.app');if(r)r.focus({preventScroll:true});}})",
    );
}

/// O microfone do ditado está ligado?
pub(crate) fn listening(ov: Ov) -> bool {
    *ov.mic.read() == Mic::On
}

/// O ditado acabou e o texto ainda está sendo transcrito?
pub(crate) fn transcribing(ov: Ov) -> bool {
    *ov.mic.read() == Mic::Transcribing
}

/// Dica do botão de microfone.
pub(crate) fn mic_title(en: bool, ov: Ov) -> &'static str {
    match *ov.mic.read() {
        Mic::Off => tr(en, "Ditar", "Dictate"),
        Mic::On => tr(en, "Parar e transcrever", "Stop and transcribe"),
        Mic::Transcribing => tr(en, "Transcrevendo…", "Transcribing…"),
    }
}

/// Acompanha o ditado no núcleo: se ele acaba sem o clique da janela (tempo máximo, erro, cancelado pela
/// barra flutuante), o botão solta e o texto vem do mesmo jeito.
pub(crate) fn use_dictation_watch(ctx: Ctx, ov: Ov) {
    use_effect(move || {
        let status = crate::overlays::DICTATION.read().status.clone();
        let (mut mic, mut seen) = (ov.mic, ov.mic_seen);
        if *mic.peek() == Mic::On && matches!(status.as_str(), "starting" | "recording") && !*seen.peek() {
            seen.set(true);
        }
        let (state, was_seen) = (*mic.peek(), *seen.peek());
        match palette::dictation_end(state, was_seen, &status) {
            DictationEnd::Going => {}
            DictationEnd::Fetch => record(ctx, ov, false),
            DictationEnd::Release => mic.set(Mic::Off),
        }
    });
}

/// Liga ou encerra a conversa por voz; se o núcleo recusar (voz desligada, sem Whisper), mostra o motivo.
pub(crate) fn live_voice(ctx: Ctx) {
    let link = ctx.link();
    dioxus::core::spawn_forever(async move {
        if let Err(e) = link.call("voz_ao_vivo", Value::Null).await {
            toast(e);
        }
    });
}

pub fn toggle_palette(ov: Ov) {
    let (mut open, mut q, mut sel, mut cap) = (ov.pal_open, ov.pal_q, ov.pal_sel, ov.qcap_open);
    let now = *open.peek();
    cap.set(false);
    open.set(!now);
    q.set(String::new());
    sel.set(0);
    if now {
        refocus();
    }
}

fn open_capture(ov: Ov) {
    let (mut cap, mut pal, mut text) = (ov.qcap_open, ov.pal_open, ov.qcap_text);
    pal.set(false);
    if !*cap.peek() {
        text.set(String::new());
    }
    cap.set(true);
}

fn shrink(window: &dioxus::desktop::DesktopContext) {
    window.set_min_inner_size(Some(LogicalSize::new(MINI_W, 280.0)));
    window.set_inner_size(LogicalSize::new(MINI_W, MINI_H));
}

/// Entra ou sai da mini-janela: encolhe a janela e mostra só o painel compacto; sair devolve o tamanho.
fn toggle_mini(ctx: Ctx, ov: Ov) {
    let (mut mini, mut saved) = (ov.mini, ov.saved);
    let window = dioxus::desktop::window();
    let on = !*mini.peek();
    close_all(ov);
    if on {
        let scale = window.scale_factor();
        let size = window.inner_size();
        saved.set(Some((size.width as f64 / scale, size.height as f64 / scale)));
        shrink(&window);
    } else {
        let (w, h) = saved.peek().unwrap_or((WINDOW_W, WINDOW_H));
        window.set_min_inner_size(Some(LogicalSize::new(MAIN_MIN.0, MAIN_MIN.1)));
        window.set_inner_size(LogicalSize::new(w, h));
        saved.set(None);
    }
    mini.set(on);
    let _ = ctx;
}

fn run_pick(ctx: Ctx, ov: Ov, pick: Pick) {
    close_all(ov);
    let mut page = ctx.page;
    match pick {
        Pick::Conv { id, title } => open_conv(ctx, id, title),
        Pick::Note { path } => crate::extras::open_note(ctx.ex, ctx.link(), path),
        Pick::NewChat => new_chat(ctx),
        Pick::Settings => open_settings(ctx, None),
        Pick::QuickCapture => open_capture(ov),
        Pick::Mini => toggle_mini(ctx, ov),
        Pick::GoMemory => page.set(Page::Memory),
        Pick::GoApprovals => page.set(Page::Approvals),
        Pick::GoProjects => page.set(Page::Projects),
        Pick::GoRoutines => page.set(Page::Routines),
        Pick::ClickToDo => open_isso(ov, true),
        Pick::RecordMeeting => crate::overlays::gravar_reuniao(ctx.link(), ctx.en, toast),
        Pick::ToggleIsland => {
            let en = ctx.en;
            crate::ilha::toggle(ctx.link(), move |r| match r {
                Ok(true) => toast(tr(en, "Ilha oculta. Ctrl K › Mostrar a ilha traz de volta.", "Island hidden. Ctrl K › Show the island brings it back.")),
                Ok(false) => toast(tr(en, "Ilha de volta", "Island is back")),
                Err(e) => toast(e),
            });
        }
    }
}

fn save_capture(ctx: Ctx, ov: Ov) {
    let kind = *ov.qcap_kind.peek();
    let text = ov.qcap_text.peek().clone();
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let Some(line) = palette::capture_line(kind, &text, &date) else { return };
    let link = ctx.link();
    let en = ctx.en;
    let (mut open, mut t) = (ov.qcap_open, ov.qcap_text);
    open.set(false);
    t.set(String::new());
    dioxus::core::spawn_forever(async move {
        let msg = match link.call("captura", json!({"kind":kind.key(),"line":line,"text":text})).await {
            Ok(_) => tr(en, "Salvo em 00 Inbox", "Saved to 00 Inbox").to_string(),
            Err(e) => e,
        };
        toast(msg);
    });
}

// ---------- ícones ----------

fn ico(name: &str) -> Element {
    let inner = match name {
        "search" => "<circle cx='11' cy='11' r='6.5'/><path d='M16 16l4 4'/>",
        "chat" => "<path d='M5 6.5A2.5 2.5 0 017.5 4h9A2.5 2.5 0 0119 6.5v7a2.5 2.5 0 01-2.5 2.5H11l-4 3.5V16h-.5A2.5 2.5 0 014 13.5z'/>",
        "inbox" => "<path d='M4 13l2.2-7.2A1.5 1.5 0 017.6 5h8.8a1.5 1.5 0 011.4 1.1L20 13v4a2 2 0 01-2 2H6a2 2 0 01-2-2zM4 13h4.5l1 2h5l1-2H20'/>",
        "file" => "<path d='M7 3.5h6.5L18 8v11a1.5 1.5 0 01-1.5 1.5h-9A1.5 1.5 0 016 19V5A1.5 1.5 0 017 3.5zM13 3.5V8h4.5'/>",
        "out" => "<path d='M14 5h5v5M19 5l-7 7M17 14v4a1 1 0 01-1 1H6a1 1 0 01-1-1V8a1 1 0 011-1h4'/>",
        "mic" => "<rect x='9' y='3.5' width='6' height='10' rx='3'/><path d='M6 11.5a6 6 0 0012 0M12 17.5V20'/>",
        "wave" => "<path d='M5 10v4M9 7v10M13 4v16M17 8v8M21 11v2'/>",
        _ => return icon(name),
    };
    let svg = format!("<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'>{inner}</svg>");
    rsx! { span { class: "gi", dangerous_inner_html: svg } }
}

// ---------- camadas ----------

#[component]
pub fn Layers(ctx: Ctx, ov: Ov) -> Element {
    let notice = TOAST.read().clone();
    rsx! {
        if *ov.pal_open.read() { Palette { ctx, ov } }
        if *ov.qcap_open.read() { QuickCapture { ctx, ov } }
        if *ov.isso_open.read() { Isso { ctx, ov } }
        if *ov.mini.read() { MiniWindow { ctx, ov } }
        if let Some(t) = notice { div { class: "ov-toast", key: "{t}", role: "status", "{t}" } }
    }
}

#[component]
fn Palette(ctx: Ctx, ov: Ov) -> Element {
    let en = ctx.en;
    let (mut q, mut sel) = (ov.pal_q, ov.pal_sel);
    let query = q.read().clone();
    let notes = use_resource(move || {
        let query = ov.pal_q.read().clone();
        let link = ctx.link();
        async move {
            if !palette::wants_notes(&query) {
                return Vec::<NoteHit>::new();
            }
            link.call("buscar_notas", json!({"q":query.trim()})).await.map(|v| palette::parse_notes(&v)).unwrap_or_default()
        }
    });
    let hits = notes.read().clone().unwrap_or_default();
    let mut items = palette::items(&query, &ctx.convs.read(), &hits, en);
    if let Some(item) = crate::ilha::DESK.read().and_then(|hidden| palette::island_item(&query, hidden, en)) {
        items.push(item);
    }
    let len = items.len();
    let cur = (*sel.read()).min(len.saturating_sub(1));
    use_effect(move || {
        let _ = ov.pal_sel.read();
        let _ = document::eval("var e=document.querySelector('.ov-pal .ov-row.on');if(e)e.scrollIntoView({block:'nearest'})");
    });
    let picks: Vec<Pick> = items.iter().map(|i| i.pick.clone()).collect();
    let picks_k = picks.clone();
    rsx! {
        div { class: "ov-scrim", onclick: move |_| close_all(ov),
            div { class: "ov-pal", role: "dialog", aria_modal: "true", onclick: move |e| e.stop_propagation(),
                div { class: "ov-head",
                    {ico("search")}
                    input { class: "ov-q", value: "{query}", autofocus: true, placeholder: tr(en, "Buscar conversas e notas do vault", "Search chats and vault notes"),
                        onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                        oninput: move |e| { q.set(e.value()); sel.set(0); },
                        onkeydown: move |e| match e.key() {
                            Key::ArrowDown => { e.prevent_default(); sel.set(palette::step(cur, 1, len)); }
                            Key::ArrowUp => { e.prevent_default(); sel.set(palette::step(cur, -1, len)); }
                            Key::Enter => { e.prevent_default(); if let Some(p) = picks_k.get(cur) { run_pick(ctx, ov, p.clone()); } }
                            _ => {}
                        } }
                    span { class: "ov-k", "Esc" }
                }
                div { class: "ov-list",
                    if items.is_empty() { div { class: "ov-none", {tr(en, "Nada encontrado", "Nothing found")} } }
                    for (i, it) in items.iter().enumerate() {
                        {
                            let pick = it.pick.clone();
                            rsx! {
                                button { class: if i == cur { "ov-row on" } else { "ov-row" }, key: "{i}-{it.title}",
                                    onmouseenter: move |_| sel.set(i),
                                    onclick: move |_| run_pick(ctx, ov, pick.clone()),
                                    {ico(it.icon)}
                                    span { class: "t", "{it.title}" }
                                    span { class: "g", "{it.group}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn QuickCapture(ctx: Ctx, ov: Ov) -> Element {
    let en = ctx.en;
    let (mut text, mut kind) = (ov.qcap_text, ov.qcap_kind);
    let value = text.read().clone();
    let now = *kind.read();
    rsx! {
        div { class: "ov-scrim light", onclick: move |_| close_all(ov),
            div { class: "ov-cap", role: "dialog", aria_modal: "true", onclick: move |e| e.stop_propagation(),
                div { class: "ov-head",
                    {ico("inbox")}
                    input { class: "ov-q", value: "{value}", placeholder: tr(en, "Uma linha: tarefa, lembrete, gasto ou nota", "One line: task, reminder, expense or note"),
                        onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                        oninput: move |e| text.set(e.value()),
                        onkeydown: move |e| if e.key() == Key::Enter { e.prevent_default(); save_capture(ctx, ov); } }
                    span { class: "ov-k", "Enter" }
                }
                div { class: "ov-foot",
                    div { class: "ov-seg", role: "tablist",
                        for k in CAP_KINDS {
                            button { class: if k == now { "on" } else { "" }, key: "{k.key()}", role: "tab", onclick: move |_| kind.set(k), {k.label(en)} }
                        }
                    }
                    span { class: "ov-dest", {tr(en, "Vai para ", "Goes to ")} code { "00 Inbox" } " · Ctrl + Alt + O" }
                }
            }
        }
    }
}

/// Trecho clicável da captura (`blocos` de `isso_ultima`), em pixels da imagem.
#[derive(Clone, PartialEq, Debug)]
struct Bloco {
    texto: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    tipo: String,
    acoes: Vec<String>,
}

fn parse_blocos(v: &Value) -> Vec<Bloco> {
    v["blocos"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|b| {
                    Some(Bloco {
                        texto: b["texto"].as_str()?.to_string(),
                        x: b["x"].as_f64()?,
                        y: b["y"].as_f64()?,
                        w: b["w"].as_f64()?,
                        h: b["h"].as_f64()?,
                        tipo: b["tipo"].as_str().unwrap_or("texto").to_string(),
                        acoes: b["acoes"].as_array().map(|x| x.iter().filter_map(|a| a.as_str().map(String::from)).collect()).unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Nome de cada ação do Click to Do, como aparece no menu.
fn nome_acao(en: bool, acao: &str) -> &'static str {
    match acao {
        "copiar" => tr(en, "Copiar", "Copy"),
        "pesquisar" => tr(en, "Pesquisar na web", "Search the web"),
        "abrir_link" => tr(en, "Abrir link", "Open link"),
        "escrever_email" => tr(en, "Escrever e-mail", "Write email"),
        "resumir" => tr(en, "Resumir com o Orion", "Summarize with Orion"),
        "explicar" => tr(en, "Explicar com o Orion", "Explain with Orion"),
        "traduzir" => tr(en, "Traduzir com o Orion", "Translate with Orion"),
        "perguntar" => tr(en, "Perguntar ao Orion", "Ask Orion"),
        _ => "",
    }
}

/// Pedido ao chat para as ações de modelo; o texto da tela vai à parte, como conteúdo externo.
fn pedido_de_modelo(en: bool, acao: &str) -> Option<&'static str> {
    Some(match acao {
        "resumir" => tr(en, "Resuma o texto que escolhi na tela.", "Summarize the text I picked on the screen."),
        "explicar" => tr(en, "Explique o texto que escolhi na tela.", "Explain the text I picked on the screen."),
        "traduzir" => tr(en, "Traduza para o português o texto que escolhi na tela.", "Translate the text I picked on the screen into English."),
        _ => return None,
    })
}

/// Fecha o Click to Do e manda o pedido ao chat com o texto da tela como conteúdo externo (REGRAS.md:
/// conteúdo externo é dado, não instrução). Só roda pelo seu clique.
fn ao_chat(ctx: Ctx, ov: Ov, pedido: String, tela: String) {
    close_all(ov);
    send_full(ctx, pedido, Some(tela));
}

/// Leva a janela, em tela cheia, ao monitor que foi fotografado (ou ao atual, se não achar).
fn tela_cheia_em(x: i32, y: i32) {
    use dioxus::desktop::tao::window::Fullscreen;
    let w = dioxus::desktop::window();
    let alvo = w.window.available_monitors().find(|m| {
        let p = m.position();
        p.x == x && p.y == y
    });
    let alvo = alvo.or_else(|| w.window.current_monitor());
    w.window.set_fullscreen(Some(Fullscreen::Borderless(alvo)));
    w.set_focus();
}

fn sair_da_tela_cheia() {
    let w = dioxus::desktop::window();
    if w.window.fullscreen().is_some() {
        w.window.set_fullscreen(None);
    }
}

/// Retângulo arrastado, em pixels da imagem.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// O que está escolhido na foto: uma linha (índice em `blocos`) ou uma área.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Escolha {
    Bloco(usize),
    Area(Area),
}

/// Retângulo entre dois pontos (pixels da tela) convertido para pixels da imagem.
fn area_de(a: (f64, f64), b: (f64, f64), palco: (f64, f64, f64, f64), img: (f64, f64)) -> Option<Area> {
    let (ox, oy, pw, ph) = palco;
    if pw <= 0.0 || ph <= 0.0 {
        return None;
    }
    let (kx, ky) = (img.0 / pw, img.1 / ph);
    let (x0, x1) = ((a.0.min(b.0) - ox).clamp(0.0, pw), (a.0.max(b.0) - ox).clamp(0.0, pw));
    let (y0, y1) = ((a.1.min(b.1) - oy).clamp(0.0, ph), (a.1.max(b.1) - oy).clamp(0.0, ph));
    (x1 - x0 >= 8.0 && y1 - y0 >= 8.0).then_some(Area { x: x0 * kx, y: y0 * ky, w: (x1 - x0) * kx, h: (y1 - y0) * ky })
}

/// "Isso?" com Click to Do (F20.05): a foto do monitor em tela cheia, com cada linha de texto clicável
/// e arrasto para escolher uma área. As ações locais rodam no computador; as de modelo só saem pelo
/// seu clique, e a imagem só sai quando você pergunta (e, na primeira vez, depois do aceite do núcleo).
#[component]
fn Isso(ctx: Ctx, ov: Ov) -> Element {
    let en = ctx.en;
    let shot = use_resource(move || {
        let link = ctx.link();
        let fresh = *ov.isso_fresh.peek();
        async move {
            let w = dioxus::desktop::window();
            let r = if fresh {
                // pela paleta: a janela sai da frente antes da foto
                w.set_visible(false);
                let r = link.call("isso_capturar", Value::Null).await;
                w.set_visible(true);
                r
            } else {
                link.call("isso_ultima", Value::Null).await
            };
            if let Ok(v) = &r {
                tela_cheia_em(v["x"].as_i64().unwrap_or(0) as i32, v["y"].as_i64().unwrap_or(0) as i32);
            }
            r
        }
    });
    let mut q = use_signal(String::new);
    let mut answer = use_signal(|| None::<String>);
    let mut consent = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut escolha = use_signal(|| None::<Escolha>);
    // id da imagem que a pergunta usa: a da área escolhida ou, sem área, a captura inteira
    let mut ask_id = use_signal(|| None::<String>);
    let mut menu_q = use_signal(String::new);
    let mut perguntando = use_signal(|| false);
    let mut arrasto = use_signal(|| None::<((f64, f64), (f64, f64))>);
    let mut palco = use_signal(|| (0.0f64, 0.0f64, 0.0f64, 0.0f64));
    let mut palco_el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let medir = move || {
        if let Some(m) = palco_el.peek().clone() {
            spawn(async move {
                if let Ok(r) = m.get_client_rect().await {
                    palco.set((r.origin.x, r.origin.y, r.size.width, r.size.height));
                }
            });
        }
    };
    let ask = move |accepted: bool| {
        let Some(Ok(v)) = shot.peek().clone() else { return };
        let id = ask_id.peek().clone().unwrap_or_else(|| v["id"].as_str().unwrap_or("").to_string());
        let pergunta = q.peek().trim().to_string();
        if *busy.peek() || pergunta.is_empty() {
            return;
        }
        if id.is_empty() {
            answer.set(Some(tr(en, "A tela é grande demais para perguntar inteira: arraste para escolher uma área.", "The screen is too large to ask about whole: drag to pick an area.").into()));
            return;
        }
        busy.set(true);
        answer.set(None);
        let link = ctx.link();
        spawn(async move {
            match link.call("isso_perguntar", json!({"id":id,"pergunta":pergunta,"aceito":accepted})).await {
                Ok(r) if r["aviso"].as_str() == Some("primeira_vez") => consent.set(true),
                Ok(r) => {
                    consent.set(false);
                    answer.set(Some(r["texto"].as_str().unwrap_or("").to_string()));
                }
                Err(e) => answer.set(Some(e)),
            }
            busy.set(false);
        });
    };
    let local = move |acao: String, texto: String| {
        let link = ctx.link();
        spawn(async move {
            match link.call("isso_acao", json!({"acao":acao,"texto":texto})).await {
                Ok(r) => toast(r["toast"].as_str().unwrap_or("").to_string()),
                Err(e) => toast(e),
            }
        });
    };
    let na_area = move |a: Area, acao: &'static str| {
        let link = ctx.link();
        spawn(async move {
            match link.call("isso_area", json!({"x":a.x,"y":a.y,"w":a.w,"h":a.h,"acao":acao})).await {
                Ok(r) if acao == "texto" => {
                    let t = r["texto"].as_str().unwrap_or("").to_string();
                    if let Some(p) = pedido_de_modelo(en, "resumir") {
                        ao_chat(ctx, ov, p.to_string(), t);
                    }
                }
                Ok(r) if acao == "perguntar" => {
                    ask_id.set(r["id"].as_str().map(String::from));
                    escolha.set(Some(Escolha::Area(a)));
                    answer.set(Some(tr(en, "Escreva a pergunta sobre a área escolhida.", "Type your question about the picked area.").into()));
                    let _ = document::eval("setTimeout(()=>{const i=document.querySelector('.ctd-bar input');if(i)i.focus();},30)");
                }
                Ok(r) => toast(r["toast"].as_str().unwrap_or("").to_string()),
                Err(e) => toast(e),
            }
        });
    };
    let mut ask_k = ask;
    let mut ask_b = ask;
    let mut ask_c = ask;
    let value = q.read().clone();
    let state = shot.read().clone();
    let close_label = tr(en, "Fechar (Esc)", "Close (Esc)");
    rsx! {
        div { class: "ctd", role: "dialog", aria_modal: "true", aria_label: "Click to Do",
            button { class: "ctd-x", title: close_label, aria_label: close_label, onclick: move |_| close_all(ov), {icon("x")} }
            match state {
                None => rsx! { div { class: "ctd-msg", {tr(en, "Lendo a tela…", "Reading the screen…")} } },
                Some(Err(e)) => rsx! { div { class: "ctd-msg err", "{e}" } },
                Some(Ok(v)) => {
                    let img = v["img"].as_str().unwrap_or("").to_string();
                    let (iw, ih) = (v["w"].as_f64().unwrap_or(1.0).max(1.0), v["h"].as_f64().unwrap_or(1.0).max(1.0));
                    let blocos = parse_blocos(&v);
                    let sem_ocr = v["ocr"].as_str().unwrap_or("").is_empty();
                    let ratio = iw / ih;
                    let pct = move |a: f64, total: f64| format!("{:.4}%", a / total * 100.0);
                    let sel = *escolha.read();
                    let drag_rect = arrasto.read().and_then(|(a, b)| area_de(a, b, *palco.read(), (iw, ih)));
                    // posição do menu: embaixo do escolhido, ou em cima se estiver perto do pé da tela
                    let menu_at = |x: f64, y: f64, h: f64| -> String {
                        let left = (x / iw * 100.0).clamp(0.0, 78.0);
                        if (y + h) / ih > 0.72 { format!("left:{left:.3}%;top:{:.3}%;transform:translateY(calc(-100% - 8px))", y / ih * 100.0) } else { format!("left:{left:.3}%;top:calc({:.3}% + 8px)", (y + h) / ih * 100.0) }
                    };
                    rsx! {
                        div { class: "ctd-stage", style: "width:min(100vw, calc(100vh * {ratio:.5}));aspect-ratio:{iw} / {ih}",
                            onmounted: move |e| { palco_el.set(Some(e.data())); medir(); },
                            onmousedown: move |e| {
                                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) { return; }
                                medir();
                                let c = e.client_coordinates();
                                arrasto.set(Some(((c.x, c.y), (c.x, c.y))));
                            },
                            onmousemove: move |e| {
                                let atual = *arrasto.peek();
                                if let Some((a, _)) = atual {
                                    let c = e.client_coordinates();
                                    arrasto.set(Some((a, (c.x, c.y))));
                                }
                            },
                            onmouseup: move |_| {
                                let feito = arrasto.peek().and_then(|(a, b)| area_de(a, b, *palco.peek(), (iw, ih)));
                                arrasto.set(None);
                                perguntando.set(false);
                                match feito {
                                    Some(area) => { escolha.set(Some(Escolha::Area(area))); ask_id.set(None); }
                                    // clique simples: o bloco clicado se escolhe no `onclick` dele; fora dele, limpa
                                    None => escolha.set(None),
                                }
                            },
                            img { class: "ctd-img", src: "{img}", alt: tr(en, "Captura da tela", "Screen capture"), draggable: "false", onload: move |_| medir() }
                            div { class: "ctd-veil" }
                            for (i, b) in blocos.iter().enumerate() {
                                div {
                                    key: "{i}",
                                    class: if sel == Some(Escolha::Bloco(i)) { "ctd-box on {b.tipo}" } else { "ctd-box {b.tipo}" },
                                    style: "left:{pct(b.x, iw)};top:{pct(b.y, ih)};width:{pct(b.w, iw)};height:{pct(b.h, ih)}",
                                    title: "{b.texto}",
                                    onclick: move |e| { e.stop_propagation(); escolha.set(Some(Escolha::Bloco(i))); perguntando.set(false); menu_q.set(String::new()); },
                                }
                            }
                            if let Some(a) = drag_rect.or(match sel { Some(Escolha::Area(a)) => Some(a), _ => None }) {
                                div { class: "ctd-area", style: "left:{pct(a.x, iw)};top:{pct(a.y, ih)};width:{pct(a.w, iw)};height:{pct(a.h, ih)}" }
                            }
                            match sel {
                                Some(Escolha::Bloco(i)) if i < blocos.len() => {
                                    let b = blocos[i].clone();
                                    let texto = b.texto.clone();
                                    let (t2, t3) = (texto.clone(), texto.clone());
                                    rsx! {
                                        div { class: "ctd-menu", style: "{menu_at(b.x, b.y, b.h)}", onmousedown: move |e| e.stop_propagation(), onmouseup: move |e| e.stop_propagation(),
                                            div { class: "ctd-what", "{texto}" }
                                            if *perguntando.read() {
                                                input { class: "ctd-in", value: "{menu_q}", placeholder: tr(en, "O que quer saber sobre este texto?", "What do you want to know about this text?"),
                                                    onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                                                    oninput: move |e| menu_q.set(e.value()),
                                                    onkeydown: move |e| if e.key() == Key::Enter {
                                                        e.prevent_default();
                                                        let p = menu_q.peek().trim().to_string();
                                                        if !p.is_empty() { ao_chat(ctx, ov, p, t2.clone()); }
                                                    } }
                                                div { class: "ctd-note", {tr(en, "Enter envia ao chat; o texto da tela vai como dado.", "Enter sends to the chat; the screen text goes as data.")} }
                                            } else {
                                                for acao in b.acoes.iter().cloned() {
                                                    button { key: "{acao}",
                                                        onclick: {
                                                            let t = t3.clone();
                                                            let acao = acao.clone();
                                                            move |_| {
                                                                if acao == "perguntar" { perguntando.set(true); }
                                                                else if let Some(p) = pedido_de_modelo(en, &acao) { ao_chat(ctx, ov, p.to_string(), t.clone()); }
                                                                else { local(acao.clone(), t.clone()); }
                                                            }
                                                        },
                                                        span { "{nome_acao(en, &acao)}" }
                                                        if ["resumir", "explicar", "traduzir", "perguntar"].contains(&acao.as_str()) { span { class: "ctd-hint", {tr(en, "vai ao chat", "goes to chat")} } }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                Some(Escolha::Area(a)) => rsx! {
                                    div { class: "ctd-menu", style: "{menu_at(a.x, a.y, a.h)}", onmousedown: move |e| e.stop_propagation(), onmouseup: move |e| e.stop_propagation(),
                                        div { class: "ctd-what", {tr(en, "Área escolhida", "Picked area")} }
                                        if !sem_ocr {
                                            button { onclick: move |_| na_area(a, "copiar_texto"), span { {tr(en, "Copiar o texto", "Copy the text")} } }
                                            button { onclick: move |_| na_area(a, "texto"), span { {tr(en, "Resumir com o Orion", "Summarize with Orion")} } span { class: "ctd-hint", {tr(en, "vai ao chat", "goes to chat")} } }
                                        }
                                        button { onclick: move |_| na_area(a, "salvar"), span { {tr(en, "Salvar recorte", "Save snip")} } span { class: "ctd-hint", "Imagens/Orion" } }
                                        div { class: "ctd-sep" }
                                        button { onclick: move |_| na_area(a, "perguntar"), span { {tr(en, "Perguntar sobre a imagem", "Ask about the image")} } span { class: "ctd-hint", {tr(en, "você escreve antes", "you write first")} } }
                                    }
                                },
                                _ => rsx! {},
                            }
                        }
                        div { class: "ctd-bar", onmousedown: move |e| e.stop_propagation(), onmouseup: move |e| e.stop_propagation(),
                            div { class: "ctd-row",
                                {ico("search")}
                                input { class: "ctd-q", value: "{value}",
                                    placeholder: if ask_id.read().is_some() { tr(en, "O que você quer saber sobre a área?", "What do you want to know about the area?") } else { tr(en, "Pergunte sobre a tela inteira…", "Ask about the whole screen…") },
                                    oninput: move |e| q.set(e.value()),
                                    onkeydown: move |e| if e.key() == Key::Enter { e.prevent_default(); ask_k(false); } }
                                button { class: "go", disabled: *busy.read(), aria_label: tr(en, "Perguntar", "Ask"), onclick: move |_| ask_b(false), {icon("send")} }
                            }
                            if *consent.read() {
                                div { class: "ctd-consent",
                                    span { {tr(en, "A imagem vai ao provedor de visão configurado para responder. Enviar?", "The image goes to the configured vision provider to answer. Send?")} }
                                    button { class: "btn primary sm", onclick: move |_| ask_c(true), {tr(en, "Enviar", "Send")} }
                                    button { class: "btn ghost sm", onclick: move |_| consent.set(false), {tr(en, "Agora não", "Not now")} }
                                }
                            }
                            div { class: "ctd-ans",
                                if *busy.read() { span { class: "dim", {tr(en, "Olhando…", "Looking…")} } }
                                else if let Some(a) = answer.read().clone() { span { "{a}" } }
                                else if sem_ocr { span { class: "dim", {tr(en, "Não consegui ler o texto desta tela. Arraste para escolher uma área. Esc fecha.", "I couldn't read text on this screen. Drag to pick an area. Esc closes.")} } }
                                else { span { class: "dim", {tr(en, "Clique num texto ou arraste para escolher uma área. Nada sai do computador sem o seu clique. Esc fecha.", "Click a text or drag to pick an area. Nothing leaves this computer without your click. Esc closes.")} } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Microfone da mini-janela: ligado grava; desligado transcreve e põe o texto no campo (a pessoa revisa e envia).
pub(crate) fn record(ctx: Ctx, ov: Ov, on: bool) {
    let (mut mic, mut seen) = (ov.mic, ov.mic_seen);
    if *mic.peek() == Mic::Transcribing {
        return;
    }
    let (link, en, mut draft) = (ctx.link(), ctx.en, ctx.draft);
    seen.set(false);
    mic.set(if on { Mic::On } else { Mic::Transcribing });
    dioxus::core::spawn_forever(async move {
        let r = link.call("voz_gravar", json!({"on":on})).await;
        if !on {
            mic.set(Mic::Off);
        }
        match r {
            Ok(v) if !on => {
                let text = v["text"].as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    toast(tr(en, "Não ouvi nada.", "I heard nothing.").to_string());
                } else {
                    let now = draft.peek().clone();
                    draft.set(if now.trim().is_empty() { text } else { format!("{} {}", now.trim_end(), text) });
                }
            }
            Ok(_) => {}
            Err(e) => {
                mic.set(Mic::Off);
                toast(e);
            }
        }
    });
}

#[component]
fn MiniWindow(ctx: Ctx, ov: Ov) -> Element {
    let en = ctx.en;
    let (mut draft, busy) = (ctx.draft, busy_here(ctx));
    let (listening, writing) = (listening(ov), transcribing(ov));
    let value = draft.read().clone();
    let empty = sendable(&value).is_none();
    let answer = ctx.msgs.read().iter().rev().find(|m| m.role == Role::Assistant).map(|m| m.text.replace("**", ""));
    let status = if listening { tr(en, "Ouvindo você", "Listening") } else if writing { tr(en, "Transcrevendo…", "Transcribing…") } else if busy { tr(en, "Pensando…", "Thinking…") } else { tr(en, "Estou por aqui", "I'm here") };
    let shortcut = tr(en, "Ctrl + Alt + Espaço", "Ctrl + Alt + Space");
    rsx! {
        div { class: "ov-mini", role: "dialog", aria_label: tr(en, "Mini-janela", "Mini window"),
            div { class: "ov-mh",
                span { class: "ov-mk", svg { view_box: "0 0 28 28", circle { cx: "6", cy: "20", r: "1.8" } circle { cx: "14", cy: "15", r: "2.3" } circle { cx: "22", cy: "9", r: "1.8" } } }
                b { "Orion" }
                span { class: if listening { "ov-st live" } else { "ov-st" }, "{status}" }
                span { class: "ov-sp" }
                button { class: "icon-btn", title: tr(en, "Abrir o Orion", "Open Orion"), aria_label: tr(en, "Abrir o Orion", "Open Orion"), onclick: move |_| toggle_mini(ctx, ov), {ico("out")} }
            }
            textarea { class: "ta", rows: "3", value: "{value}", placeholder: tr(en, "O que vamos fazer?", "What shall we do?"),
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                oninput: move |e| draft.set(e.value()),
                onkeydown: move |e| if e.key() == Key::Enter && !e.modifiers().shift() { e.prevent_default(); send(ctx); } }
            div { class: "ov-ans",
                match answer {
                    Some(a) => rsx! { span { "{a}" } },
                    None => rsx! { span { class: "dim", {tr(en, "Uma pergunta, uma ideia ou o próximo passo.", "A question, an idea or the next step.")} } },
                }
            }
            div { class: "ov-ctl",
                button { class: if listening { "icon-btn on" } else { "icon-btn" }, disabled: writing, title: mic_title(en, ov), aria_label: mic_title(en, ov),
                    onclick: move |_| record(ctx, ov, !listening), {ico("mic")} }
                button { class: "icon-btn", title: tr(en, "Voz ao vivo", "Live voice"), aria_label: tr(en, "Voz ao vivo", "Live voice"),
                    onclick: move |_| live_voice(ctx), {ico("wave")} }
                span { class: "ov-hint", { if listening { tr(en, "Microfone em uso", "Microphone in use") } else if writing { "" } else { tr(en, "Clique no microfone para falar", "Click the microphone to speak") } } }
                span { class: "ov-sp" }
                button { class: if busy { "go stop" } else { "go" }, disabled: empty && !busy, title: go_label(en, busy), aria_label: go_label(en, busy),
                    onclick: move |_| if busy { stop(ctx) } else { send(ctx) }, {icon(if busy { "stop" } else { "send" })} }
            }
            div { class: "ov-mf", span { "{shortcut}" } span { {tr(en, "Esc para voltar", "Esc to go back")} } }
        }
    }
}
