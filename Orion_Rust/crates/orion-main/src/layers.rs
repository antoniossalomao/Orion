//! Camadas por cima da janela: paleta (Ctrl K), captura rápida (Ctrl Alt O) e mini-janela (Ctrl Alt Espaço).
//! Módulo filho de `ui` (usa o `Ctx` e as ações dele); regras testáveis em [`crate::palette`]; CSS `.ov-*` em `layers.css`.
use super::*;
use crate::palette::{self, CapKind, NoteHit, Pick, Shortcut, CAP_KINDS};

pub const CSS: &str = include_str!("../assets/layers.css");

/// Tamanho da mini-janela e mínimo normal da janela principal (para devolver ao sair).
const MINI_W: f64 = 660.0;
const MINI_H: f64 = 360.0;
const MAIN_MIN: (f64, f64) = (1000.0, 640.0);
const TOAST_MS: u64 = 2600;

/// Estado das camadas. Os sinais são `Copy`: o `App` cria uma vez e passa adiante.
#[derive(Clone, Copy, PartialEq)]
pub struct Ov {
    pal_open: Signal<bool>,
    pal_q: Signal<String>,
    pal_sel: Signal<usize>,
    qcap_open: Signal<bool>,
    qcap_text: Signal<String>,
    qcap_kind: Signal<CapKind>,
    /// "Isso?" (Ctrl Alt I) aberto.
    isso_open: Signal<bool>,
    mini: Signal<bool>,
    /// Voz da mini-janela: microfone aberto.
    mic: Signal<bool>,
    toast: Signal<Option<String>>,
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
        mini: use_signal(|| scene == "mini"),
        mic: use_signal(|| false),
        toast: use_signal(|| None),
        saved: use_signal(|| None),
    }
}

impl Ov {
    fn any_open(&self) -> bool {
        *self.pal_open.peek() || *self.qcap_open.peek() || *self.isso_open.peek()
    }

    fn toast(&self, msg: String) {
        let mut t = self.toast;
        t.set(Some(msg.clone()));
        let mut t2 = self.toast;
        dioxus::core::spawn_forever(async move {
            tokio::time::sleep(Duration::from_millis(TOAST_MS)).await;
            if t2.peek().as_deref() == Some(msg.as_str()) {
                t2.set(None);
            }
        });
    }
}

/// A presença na mesa (F18.05) escondeu a janela: na volta, só ela a mostra de novo. Janela que você
/// mesmo escondeu (bandeja, minimizada) continua como estava.
static HIDDEN_BY_PRESENCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Aviso da presença na mesa: `ausente` esconde a janela; `presente` a mostra de novo (se foi a presença
/// que escondeu) e mostra a saudação (REGRAS.md: presença só pausa e retoma, cumprimenta).
pub fn on_presence(ov: Ov, ev: &serde_json::Value) {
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
                ov.toast(t.to_string());
            }
        }
        _ => {}
    }
}

/// Aviso curto no rodapé da janela (some sozinho).
pub fn show_toast(ov: Ov, msg: String) {
    ov.toast(msg);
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
        "isso" => {
            close_all(ov);
            let mut o = ov.isso_open;
            o.set(true);
        }
        "mini" if !*ov.mini.peek() => toggle_mini(ctx, ov),
        "painel" => {
            let mut open = ctx.cfg_open;
            open.set(true);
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
    p.set(false);
    c.set(false);
    i.set(false);
    refocus();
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
    *ov.mic.read()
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
        Pick::Settings => ctx.cfg_open.clone().set(true),
        Pick::QuickCapture => open_capture(ov),
        Pick::Mini => toggle_mini(ctx, ov),
        Pick::GoMemory => page.set(Page::Memory),
        Pick::GoApprovals => page.set(Page::Approvals),
        Pick::GoProjects => page.set(Page::Projects),
        Pick::GoRoutines => page.set(Page::Routines),
        Pick::ToggleIsland => {
            let en = ctx.en;
            crate::ilha::toggle(ctx.link(), move |r| match r {
                Ok(true) => ov.toast(tr(en, "Ilha oculta. Ctrl K › Mostrar a ilha traz de volta.", "Island hidden. Ctrl K › Show the island brings it back.").into()),
                Ok(false) => ov.toast(tr(en, "Ilha de volta", "Island is back").into()),
                Err(e) => ov.toast(e),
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
        ov.toast(msg);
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
    let toast = ov.toast.read().clone();
    rsx! {
        if *ov.pal_open.read() { Palette { ctx, ov } }
        if *ov.qcap_open.read() { QuickCapture { ctx, ov } }
        if *ov.isso_open.read() { Isso { ctx, ov } }
        if *ov.mini.read() { MiniWindow { ctx, ov } }
        if let Some(t) = toast { div { class: "ov-toast", key: "{t}", "{t}" } }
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

/// "Isso?": a foto da tela que o atalho tirou e a pergunta sobre ela. A imagem só sai do computador
/// quando você envia a pergunta (e, na primeira vez, depois do aceite pedido pelo núcleo).
#[component]
fn Isso(ctx: Ctx, ov: Ov) -> Element {
    let en = ctx.en;
    let shot = use_resource(move || {
        let link = ctx.link();
        async move { link.call("isso_ultima", Value::Null).await }
    });
    let mut q = use_signal(String::new);
    let mut answer = use_signal(|| None::<String>);
    let mut consent = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let ask = move |accepted: bool| {
        let Some(Ok(v)) = shot.peek().clone() else { return };
        let id = v["id"].as_str().unwrap_or("").to_string();
        let pergunta = q.peek().trim().to_string();
        if *busy.peek() {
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
    let mut ask_k = ask;
    let mut ask_b = ask;
    let mut ask_c = ask;
    let value = q.read().clone();
    let state = shot.read().clone();
    rsx! {
        div { class: "ov-scrim light", onclick: move |_| close_all(ov),
            div { class: "ov-cap ov-isso", role: "dialog", aria_modal: "true", aria_label: "Isso?", onclick: move |e| e.stop_propagation(),
                match state {
                    None => rsx! { div { class: "ov-isso-msg", {tr(en, "Lendo a captura…", "Reading the capture…")} } },
                    Some(Err(e)) => rsx! { div { class: "ov-isso-msg err", "{e}" } },
                    Some(Ok(v)) => {
                        let img = v["img"].as_str().unwrap_or("").to_string();
                        rsx! {
                            img { class: "ov-isso-img", src: "{img}", alt: tr(en, "Captura da tela", "Screen capture") }
                            div { class: "ov-head",
                                {ico("search")}
                                input { class: "ov-q", value: "{value}", placeholder: tr(en, "O que você quer saber sobre isso?", "What do you want to know about this?"),
                                    onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                                    oninput: move |e| q.set(e.value()),
                                    onkeydown: move |e| if e.key() == Key::Enter { e.prevent_default(); ask_k(false); } }
                                button { class: "go", disabled: *busy.read(), aria_label: tr(en, "Perguntar", "Ask"), onclick: move |_| ask_b(false), {icon("send")} }
                            }
                            if *consent.read() {
                                div { class: "ov-isso-consent",
                                    span { {tr(en, "A captura vai ao provedor de visão configurado para responder. Enviar?", "The capture goes to the configured vision provider to answer. Send?")} }
                                    button { class: "btn primary sm", onclick: move |_| ask_c(true), {tr(en, "Enviar", "Send")} }
                                    button { class: "btn ghost sm", onclick: move |_| close_all(ov), {tr(en, "Cancelar", "Cancel")} }
                                }
                            }
                            div { class: "ov-isso-ans",
                                if *busy.read() { span { class: "dim", {tr(en, "Olhando…", "Looking…")} } }
                                else if let Some(a) = answer.read().clone() { span { "{a}" } }
                                else { span { class: "dim", {tr(en, "A imagem só sai do computador quando você perguntar. Esc fecha.", "The image only leaves this computer when you ask. Esc closes.")} } }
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
    let mut mic = ov.mic;
    let (link, en, mut draft) = (ctx.link(), ctx.en, ctx.draft);
    mic.set(on);
    dioxus::core::spawn_forever(async move {
        match link.call("voz_gravar", json!({"on":on})).await {
            Ok(v) if !on => {
                let text = v["text"].as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    ov.toast(tr(en, "Não ouvi nada.", "I heard nothing.").to_string());
                } else {
                    let now = draft.peek().clone();
                    draft.set(if now.trim().is_empty() { text } else { format!("{} {}", now.trim_end(), text) });
                }
            }
            Ok(_) => {}
            Err(e) => {
                mic.set(false);
                ov.toast(e);
            }
        }
    });
}

#[component]
fn MiniWindow(ctx: Ctx, ov: Ov) -> Element {
    let en = ctx.en;
    let mic = ov.mic;
    let (mut draft, busy) = (ctx.draft, *ctx.busy.read());
    let listening = *mic.read();
    let value = draft.read().clone();
    let empty = sendable(&value).is_none();
    let answer = ctx.msgs.read().iter().rev().find(|m| m.role == Role::Assistant).map(|m| m.text.replace("**", ""));
    let status = if listening { tr(en, "Ouvindo você", "Listening") } else if busy { tr(en, "Pensando…", "Thinking…") } else { tr(en, "Estou por aqui", "I'm here") };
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
                button { class: if listening { "icon-btn on" } else { "icon-btn" }, title: tr(en, "Falar (clique para gravar)", "Speak (click to record)"), aria_label: tr(en, "Falar", "Speak"),
                    onclick: move |_| record(ctx, ov, !*mic.peek()), {ico("mic")} }
                button { class: "icon-btn", title: tr(en, "Voz ao vivo", "Live voice"), aria_label: tr(en, "Voz ao vivo", "Live voice"),
                    onclick: move |_| ctx.link().notify("voz_ao_vivo", Value::Null), {ico("wave")} }
                span { class: "ov-hint", { if listening { tr(en, "Microfone em uso", "Microphone in use") } else { tr(en, "Clique no microfone para falar", "Click the microphone to speak") } } }
                span { class: "ov-sp" }
                button { class: if busy { "go stop" } else { "go" }, disabled: empty && !busy, aria_label: tr(en, "Enviar", "Send"),
                    onclick: move |_| if !busy { send(ctx) }, {icon(if busy { "stop" } else { "send" })} }
            }
            div { class: "ov-mf", span { "{shortcut}" } span { {tr(en, "Esc para voltar", "Esc to go back")} } }
        }
    }
}
