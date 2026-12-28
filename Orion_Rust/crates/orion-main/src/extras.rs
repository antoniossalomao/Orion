//! Editor de notas, menus (modelo, conta, conversa), painel de contexto do chat (contexto, arquivos,
//! diff, terminal, artefatos) e conflito do vault, no desenho do iced anterior.
//!
//! Estado em [`Extras`] (um só valor `Copy` na janela); regras sem interface em [`crate::notes`].
//! Pedidos ao núcleo (ver `link.rs`): `nota {path}`, `salvar_nota {path,text}`, `contexto {conv}`,
//! `conflito`, `conflito_salvar {path,text}`, `conflito_descartar {path}` `fixar`, `renomear`,
//! `arquivar`, `apagar` (se o núcleo recusar, a tela volta e mostra o motivo) e o aviso `sair`; `diff_decidir {id,allow,blocks?,base?}` (F11.03: aceite por bloco) e `terminal {cmd}` → `{lines}` esperam a resposta.
//! A aba Arquivos pede `arvore {conv,open,q,ignored}` → `{nodes,truncated,gitignore}` (F11.04): o núcleo
//! filtra pelo `.gitignore` do projeto a cada pedido e só desce nas pastas abertas.
//! O PowerShell ao vivo da aba Terminal fica em [`crate::terminal`].
use crate::link::Link;
use crate::lista::{act, put_back, take, toast};
use crate::model::Conv;
use crate::notes::{parse_md, step_block, toggle_dir, visible_nodes, Block, Conflict, CtxData, DiffKind, FileTree, Inline, Note, Tab, EFFORTS, MODEL_GROUPS, TABS};
use dioxus::prelude::*;
use serde_json::{json, Value};
use std::collections::HashSet;

pub const CSS: &str = concat!(include_str!("../assets/extras.css"), include_str!("../assets/github.css"));

fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

/// Cenas de prévia (`--screen=`) que abrem o chat com algo deste módulo.
pub fn is_chat_scene(s: &str) -> bool {
    matches!(s, "chat" | "chat-agente" | "chat-vault" | "menu-modelo" | "menu-conversa" | "menu-conta" | "editor" | "conflito") || Tab::from_scene(s).is_some()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    None,
    Model,
    Conv,
    Account,
}

/// Tudo o que este módulo guarda; os sinais são `Copy`.
#[derive(Clone, Copy, PartialEq)]
pub struct Extras {
    pub menu: Signal<Menu>,
    /// Aba do painel à direita do chat; `None` = painel fechado.
    pub tab: Signal<Option<Tab>>,
    pub model: Signal<String>,
    pub effort: Signal<usize>,
    pub editor: Signal<Option<Note>>,
    pub conflict: Signal<Option<Conflict>>,
    /// Primeiro clique em "Apagar conversa" só arma a confirmação.
    pub armed: Signal<bool>,
    pub renaming: Signal<Option<String>>,
    /// Pastas abertas na aba Arquivos (caminho relativo à raiz do projeto).
    pub open: Signal<HashSet<String>>,
    /// Árvore da aba Arquivos vinda do núcleo; `None` usa a do contexto (ou o exemplo na prévia).
    pub files: Signal<Option<FileTree>>,
    /// Texto do filtro da aba Arquivos (busca em todo o projeto).
    pub tree_q: Signal<String>,
    /// Mostra também o que o `.gitignore` esconde, esmaecido.
    pub show_ignored: Signal<bool>,
    /// Muda para pedir a árvore de novo (botão Recarregar).
    pub tree_rev: Signal<u32>,
    pub term: Signal<Vec<String>>,
    /// PowerShell ao vivo da aba Terminal (fica aberto ao trocar de aba).
    pub vivo: Signal<crate::terminal::Vivo>,
    pub data: Signal<CtxData>,
    /// Fechar o editor com texto novo pede um segundo clique.
    pub discard: Signal<bool>,
}

impl Extras {
    pub fn new(scene: &str) -> Self {
        let scene = scene.to_string();
        let preview = !scene.is_empty();
        let vivo_previa = scene == "ctx-terminal-vivo";
        Self {
            menu: use_signal({
                let s = scene.clone();
                move || match s.as_str() {
                    "menu-modelo" => Menu::Model,
                    "menu-conversa" => Menu::Conv,
                    "menu-conta" => Menu::Account,
                    _ => Menu::None,
                }
            }),
            tab: use_signal({
                let s = scene.clone();
                move || Tab::from_scene(&s)
            }),
            model: use_signal(|| "Auto".to_string()),
            effort: use_signal(|| 1),
            editor: use_signal({
                let s = scene.clone();
                move || (s == "editor").then(|| Note::sample(""))
            }),
            conflict: use_signal(move || (scene == "conflito").then(Conflict::sample)),
            armed: use_signal(|| false),
            renaming: use_signal(|| None),
            open: use_signal(|| ["orion", "orion/crates", "orion/crates/orion-memory", "orion/crates/orion-voice", "orion/crates/orion-embed"].iter().map(|s| s.to_string()).collect()),
            files: use_signal(|| None),
            tree_q: use_signal(String::new),
            show_ignored: use_signal(|| false),
            tree_rev: use_signal(|| 0),
            term: use_signal(Vec::new),
            vivo: use_signal(move || if vivo_previa { crate::terminal::Vivo::previa() } else { crate::terminal::Vivo::default() }),
            data: use_signal(move || if preview { CtxData::sample() } else { CtxData::default() }),
            discard: use_signal(|| false),
        }
    }

    /// Esc: fecha o que estiver aberto, do mais acima para o mais abaixo. `true` se fechou algo.
    pub fn escape(&self) -> bool {
        let (mut menu, mut conflict, mut armed, mut renaming) = (self.menu, self.conflict, self.armed, self.renaming);
        armed.set(false);
        if renaming.peek().is_some() {
            renaming.set(None);
        } else if *menu.peek() != Menu::None {
            menu.set(Menu::None);
        } else if self.editor.peek().is_some() {
            self.close_editor();
        } else if conflict.peek().is_some() {
            conflict.set(None);
        } else {
            return false;
        }
        true
    }

    /// Saiu da conta: nada da sessão (nota aberta, contexto, árvore, linhas do terminal) fica para quem entrar depois.
    pub fn reset(&self) {
        let (mut menu, mut editor, mut conflict, mut renaming, mut data, mut files) = (self.menu, self.editor, self.conflict, self.renaming, self.data, self.files);
        let (mut term, mut tree_q) = (self.term, self.tree_q);
        menu.set(Menu::None);
        editor.set(None);
        conflict.set(None);
        renaming.set(None);
        data.set(CtxData::default());
        files.set(None);
        term.set(Vec::new());
        tree_q.set(String::new());
    }

    /// Fecha o editor; com texto não salvo, o primeiro pedido só avisa.
    pub fn close_editor(&self) {
        let (mut editor, mut discard) = (self.editor, self.discard);
        let dirty = editor.peek().as_ref().is_some_and(Note::dirty);
        if dirty && !*discard.peek() {
            discard.set(true);
            return;
        }
        discard.set(false);
        editor.set(None);
    }

    pub fn toggle_menu(&self, m: Menu) {
        let mut menu = self.menu;
        let now = *menu.peek();
        menu.set(if now == m { Menu::None } else { m });
        let mut armed = self.armed;
        armed.set(false);
    }
}

/// Abre a nota do vault no editor (a janela só mostra o que o núcleo devolver); se não abrir, diz por quê.
///
/// A tarefa fica na raiz (`spawn_forever`) porque a paleta, que também abre notas, fecha antes da resposta e
/// levaria junto uma tarefa presa a ela. Os sinais são do `App`; `try_write` não entra em pânico se a janela
/// já fechou quando a resposta chega.
pub fn open_note(ex: Extras, link: Link, path: String) {
    let (mut editor, mut menu, mut discard) = (ex.editor, ex.menu, ex.discard);
    menu.set(Menu::None);
    if path.trim().is_empty() {
        return;
    }
    dioxus::core::spawn_forever(async move {
        match link.call("nota", json!({"path":path})).await {
            Ok(v) => {
                if let Ok(mut e) = editor.try_write() {
                    *e = Some(Note::from_json(&v, &path));
                }
                if let Ok(mut d) = discard.try_write() {
                    *d = false;
                }
            }
            Err(e) => toast(e),
        }
    });
}

/// "Abrir nota no vault" da conversa: o núcleo grava (ou atualiza) a nota desta conversa no vault e a
/// janela abre no editor. Antes o caminho vinha sempre vazio e o clique não fazia nada.
fn open_conv_note(ex: Extras, link: Link, en: bool, active: Signal<Option<String>>) {
    let (mut editor, mut menu, mut discard) = (ex.editor, ex.menu, ex.discard);
    menu.set(Menu::None);
    let conv = active.peek().clone().unwrap_or_default();
    dioxus::core::spawn_forever(async move {
        match link.call("nota_conversa", json!({"conv":conv})).await {
            Ok(v) if v["text"].is_string() => {
                let path = v["path"].as_str().unwrap_or("").to_string();
                discard.set(false);
                editor.set(Some(Note::from_json(&v, &path)));
            }
            Ok(_) => toast(tr(en, "A conversa ainda não tem nota no vault.", "This chat has no note in the vault yet.")),
            Err(e) => toast(e),
        }
    });
}

// ---------- ícones ----------

fn line_class(k: DiffKind) -> &'static str {
    match k {
        DiffKind::Add => "dl add",
        DiffKind::Del => "dl del",
        DiffKind::Same => "dl",
    }
}

fn xi(name: &str) -> Element {
    let inner = match name {
        "pin" => "<path d='M9 4h6l-1 6 3 3H7l3-3zM12 13v7'/>",
        "edit" => "<path d='M4 20h4L19 9l-4-4L4 16z'/>",
        "file" => "<path d='M7 3h7l5 5v13H7z'/><path d='M14 3v5h5'/>",
        "archive" => "<rect x='3' y='4' width='18' height='4' rx='1'/><path d='M5 8v11h14V8M10 12h4'/>",
        "trash" => "<path d='M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13'/>",
        "check" => "<path d='M5 12.5l4.5 4.5L19 7.5'/>",
        "x" => "<path d='M6 6l12 12M18 6L6 18'/>",
        "chev" => "<path d='M6 9l6 6 6-6'/>",
        "branch" => "<circle cx='6' cy='6' r='2'/><circle cx='6' cy='18' r='2'/><circle cx='18' cy='8' r='2'/><path d='M6 8v8M18 10c0 4-6 3-12 6'/>",
        "folder" => "<path d='M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z'/>",
        "cpu" => "<rect x='7' y='7' width='10' height='10' rx='2'/><path d='M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4'/>",
        "gear" => "<circle cx='12' cy='12' r='3'/><path d='M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1'/>",
        "shield" => "<path d='M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z'/>",
        "keys" => "<rect x='3' y='7' width='18' height='10' rx='2'/><path d='M7 11h.01M11 11h2M17 11h.01M8 14h8'/>",
        "logout" => "<path d='M10 5H6a1 1 0 00-1 1v12a1 1 0 001 1h4M14 8l4 4-4 4M18 12H9'/>",
        "side" => "<rect x='3' y='4' width='18' height='16' rx='3'/><path d='M15 4v16'/>",
        "ext" => "<path d='M14 4h6v6M20 4l-9 9M18 14v5H5V6h5'/>",
        _ => "",
    };
    let svg = format!("<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'>{inner}</svg>");
    rsx! { span { class: "gi", dangerous_inner_html: svg } }
}

// ---------- menus ----------

/// Item de menu: ícone opcional, rótulo, descrição, marca de selecionado.
#[component]
fn Mi(icon: &'static str, label: String, desc: String, danger: bool, checked: bool, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: if danger { "mi danger" } else { "mi" }, onclick: move |e| onclick.call(e),
            if !icon.is_empty() { {xi(icon)} }
            span { class: "ml", b { "{label}" } if !desc.is_empty() { small { "{desc}" } } }
            if checked { {xi("check")} }
        }
    }
}

#[component]
fn Group(label: String) -> Element {
    rsx! { div { class: "mg", "{label}" } }
}

fn select_model(ex: Extras, name: &str) {
    let (mut model, mut menu) = (ex.model, ex.menu);
    model.set(name.to_string());
    menu.set(Menu::None);
}

/// Seletor de modelo sob o compositor do chat ("Auto ▾"); o menu abre para cima.
#[component]
pub fn ModelChip(ex: Extras, en: bool) -> Element {
    let cur = ex.model.read().clone();
    let effort = *ex.effort.read();
    let open = *ex.menu.read() == Menu::Model;
    let mut menu = ex.menu;
    rsx! {
        div { class: "mchip",
            button { class: "xchip", onclick: move |_| ex.toggle_menu(Menu::Model), "{cur}" {xi("chev")} }
            if open {
                div { class: "pop-scrim", onclick: move |_| menu.set(Menu::None) }
                div { class: "pop up", role: "menu",
                    Mi { icon: "", label: "Auto", desc: tr(en, "Escolhe pelo tipo de tarefa", "Picks by kind of task"), danger: false, checked: cur == "Auto", onclick: move |_| select_model(ex, "Auto") }
                    for (prov, models) in MODEL_GROUPS {
                        Group { key: "{prov}", label: format!("{prov} · {}", tr(en, "Assinatura, pela CLI oficial", "Subscription, via the official CLI")) }
                        for m in models.iter().filter(|m| !m.is_empty()) {
                            {
                                let full = format!("{prov} {m}");
                                let on = cur == full;
                                let f2 = full.clone();
                                rsx! { Mi { key: "{full}", icon: "", label: full, desc: String::new(), danger: false, checked: on, onclick: move |_| select_model(ex, &f2) } }
                            }
                        }
                    }
                    Group { label: tr(en, "Agentes de código · mexem na pasta do projeto", "Coding agents · work in the project folder") }
                    for (label, _) in crate::model::CODE_AGENTS {
                        Mi { key: "{label}", icon: "", label: label, desc: tr(en, "Edita e roda comandos com a sua aprovação", "Edits and runs commands with your approval"), danger: false, checked: cur == label, onclick: move |_| select_model(ex, label) }
                    }
                    Group { label: "Orion" }
                    Mi { icon: "", label: "Orion", desc: tr(en, "APIs gratuitas; ordem e cotas nas configurações", "Free APIs; order and quotas in settings"), danger: false, checked: cur == "Orion", onclick: move |_| select_model(ex, "Orion") }
                    div { class: "xsep" }
                    Group { label: tr(en, "Esforço (Claude, Codex, Gemini)", "Effort (Claude, Codex, Gemini)") }
                    for (i, (pt, e)) in EFFORTS.iter().enumerate() {
                        Mi { key: "{i}", icon: "", label: tr(en, pt, e), desc: String::new(), danger: false, checked: effort == i, onclick: move |_| { let mut ef = ex.effort; ef.set(i); } }
                    }
                }
            }
        }
    }
}

fn toggle_pin(link: &Link, convs: Signal<Vec<Conv>>, active: Signal<Option<String>>) {
    let Some(id) = active.peek().clone() else { return };
    let mut convs = convs;
    let mut pinned = false;
    for c in convs.write().iter_mut().filter(|c| c.id == id) {
        c.pinned = !c.pinned;
        pinned = c.pinned;
    }
    act(link, "fixar", json!({"id":id.clone(),"pinned":pinned}), move || {
        for c in convs.write().iter_mut().filter(|c| c.id == id) {
            c.pinned = !pinned;
        }
    });
}

/// Tira a conversa ativa da lista (arquivada ou apagada) e volta ao início.
fn drop_active(link: &Link, op: &'static str, convs: Signal<Vec<Conv>>, active: Signal<Option<String>>, on_home: EventHandler<()>) {
    let Some(id) = active.peek().clone() else { return };
    let gone = take(convs, |c| c.id == id);
    act(link, op, json!({"id":id}), move || {
        if let Some((i, c)) = gone {
            put_back(convs, i, c);
        }
    });
    on_home.call(());
}

fn commit_rename(ex: Extras, link: &Link, convs: Signal<Vec<Conv>>, active: Signal<Option<String>>, title: Signal<String>) {
    let (mut renaming, mut title, mut convs) = (ex.renaming, title, convs);
    let Some(new) = renaming.peek().clone() else { return };
    renaming.set(None);
    let new = new.trim().to_string();
    let Some(id) = active.peek().clone() else { return };
    if new.is_empty() || *title.peek() == new {
        return;
    }
    let old = title.peek().clone();
    title.set(new.clone());
    for c in convs.write().iter_mut().filter(|c| c.id == id) {
        c.title = new.clone();
    }
    act(link, "renomear", json!({"id":id.clone(),"title":new.clone()}), move || {
        if *title.peek() == new {
            title.set(old.clone());
        }
        for c in convs.write().iter_mut().filter(|c| c.id == id) {
            c.title = old.clone();
        }
    });
}

/// Barra do chat: título com o menu da conversa, e o botão do painel de contexto.
#[component]
pub fn ChatHead(ex: Extras, link: Link, en: bool, convs: Signal<Vec<Conv>>, active: Signal<Option<String>>, title: Signal<String>, on_home: EventHandler<()>) -> Element {
    let open = *ex.menu.read() == Menu::Conv;
    let panel = ex.tab.read().is_some();
    let renaming = ex.renaming.read().clone();
    let armed = *ex.armed.read();
    let current = title.read().clone();
    let id = active.read().clone();
    let pinned = convs.read().iter().find(|c| Some(&c.id) == id.as_ref()).map(|c| c.pinned).unwrap_or(false);
    let (mut menu, mut renaming_sig, mut armed_sig, mut tab) = (ex.menu, ex.renaming, ex.armed, ex.tab);
    let pin_label = if pinned { tr(en, "Desafixar conversa", "Unpin chat") } else { tr(en, "Fixar conversa", "Pin chat") }.to_string();
    let (l_rn, l_pin, l_note, l_arch, l_del, l_commit) = (link.clone(), link.clone(), link.clone(), link.clone(), link.clone(), link.clone());
    rsx! {
        div { class: "chat-head",
            div { class: "ttl",
                if let Some(r) = renaming {
                    input { class: "rn", value: "{r}", autofocus: true, spellcheck: "false",
                        oninput: move |e| renaming_sig.set(Some(e.value())),
                        onkeydown: move |e| if e.key() == Key::Enter { commit_rename(ex, &l_commit, convs, active, title) } }
                } else {
                    button { class: "ttl-btn", onclick: move |_| ex.toggle_menu(Menu::Conv),
                        if pinned { span { class: "ttl-pin", title: tr(en, "Conversa fixada", "Pinned chat"), {xi("pin")} } }
                        b { "{current}" } {xi("chev")} }
                }
                if open {
                    div { class: "pop-scrim", onclick: move |_| menu.set(Menu::None) }
                    div { class: "pop down", role: "menu",
                        Mi { icon: "pin", label: pin_label, desc: String::new(), danger: false, checked: false,
                            onclick: move |_| { toggle_pin(&l_pin, convs, active); menu.set(Menu::None); } }
                        Mi { icon: "edit", label: tr(en, "Renomear", "Rename"), desc: tr(en, "Título gerado sozinho, editável", "Auto-generated title, editable"), danger: false, checked: false,
                            onclick: move |_| { renaming_sig.set(Some(title.peek().clone())); menu.set(Menu::None); let _ = &l_rn; } }
                        Mi { icon: "file", label: tr(en, "Abrir nota no vault", "Open note in vault"), desc: String::new(), danger: false, checked: false,
                            onclick: move |_| open_conv_note(ex, l_note.clone(), en, active) }
                        Mi { icon: "archive", label: tr(en, "Arquivar", "Archive"), desc: String::new(), danger: false, checked: false,
                            onclick: move |_| { menu.set(Menu::None); drop_active(&l_arch, "arquivar", convs, active, on_home); } }
                        div { class: "xsep" }
                        if armed {
                            Mi { icon: "trash", label: tr(en, "Confirmar: apagar de vez", "Confirm: delete for good"), desc: tr(en, "A conversa some e não dá para desfazer", "The chat is removed and can't be undone"), danger: true, checked: false,
                                onclick: move |_| { armed_sig.set(false); menu.set(Menu::None); drop_active(&l_del, "apagar", convs, active, on_home); } }
                        } else {
                            Mi { icon: "trash", label: tr(en, "Apagar conversa", "Delete chat"), desc: String::new(), danger: true, checked: false, onclick: move |_| armed_sig.set(true) }
                        }
                    }
                }
            }
            span { class: "sp" }
            button { class: if panel { "icon-btn on" } else { "icon-btn" }, aria_label: tr(en, "Painel de contexto", "Context panel"), title: tr(en, "Painel de contexto", "Context panel"),
                onclick: move |_| { let now = *tab.peek(); tab.set(if now.is_some() { None } else { Some(Tab::Context) }); }, {xi("side")} }
        }
    }
}

/// Menu da conta (rodapé da barra lateral).
#[component]
pub fn AccountMenu(ex: Extras, en: bool, name: String, on_settings: EventHandler<Option<&'static str>>, on_logout: EventHandler<()>) -> Element {
    if *ex.menu.read() != Menu::Account {
        return rsx! {};
    }
    let mut menu = ex.menu;
    rsx! {
        div { class: "pop-scrim", onclick: move |_| menu.set(Menu::None) }
        div { class: "pop acct", role: "menu",
            div { class: "mhead", b { "{name}" } small { {tr(en, "PC principal", "Main PC")} } }
            div { class: "xsep" }
            Mi { icon: "gear", label: tr(en, "Configurações", "Settings"), desc: String::new(), danger: false, checked: false, onclick: move |_| { menu.set(Menu::None); on_settings.call(None); } }
            Mi { icon: "shield", label: tr(en, "Privacidade e autonomia", "Privacy and autonomy"), desc: String::new(), danger: false, checked: false, onclick: move |_| { menu.set(Menu::None); on_settings.call(Some("privacidade")); } }
            Mi { icon: "keys", label: tr(en, "Atalhos", "Shortcuts"), desc: String::new(), danger: false, checked: false, onclick: move |_| { menu.set(Menu::None); on_settings.call(Some("sistema")); } }
            div { class: "xsep" }
            Mi { icon: "logout", label: tr(en, "Sair", "Sign out"), desc: String::new(), danger: false, checked: false, onclick: move |_| { menu.set(Menu::None); on_logout.call(()); } }
        }
    }
}

// ---------- painel de contexto ----------

#[component]
fn Card(title: String, aside: String, tone: String, children: Element) -> Element {
    rsx! {
        div { class: "xc",
            div { class: "xch", b { "{title}" } if !aside.is_empty() { span { class: "{tone}", "{aside}" } } }
            {children}
        }
    }
}

#[component]
fn Row(icon: &'static str, text: String, mono: bool) -> Element {
    rsx! { div { class: if mono { "xr mono" } else { "xr" }, {xi(icon)} span { "{text}" } } }
}

/// Decide a escrita pendente inteira; se o núcleo recusar, os botões voltam com o motivo.
fn decide_diff(link: &Link, id: &str, allow: bool, mut decided: Signal<Option<bool>>, mut err: Signal<Option<String>>) {
    link.act("diff_decidir", json!({"allow":allow,"id":id}), move |r| {
        if let Err(e) = r {
            if let (Ok(mut d), Ok(mut w)) = (decided.try_write(), err.try_write()) {
                *d = None;
                *w = Some(e);
            }
        }
    });
}

/// Painel à direita do chat: Contexto, Arquivos, Diff, Terminal e Artefatos.
#[component]
pub fn Panel(ex: Extras, link: Link, en: bool, active: Signal<Option<String>>) -> Element {
    let Some(tab) = *ex.tab.read() else { return rsx! {} };
    let d = ex.data.read().clone();
    let mut tab_sig = ex.tab;
    let mut open = ex.open;
    let (mut tree_q, mut show_ignored, mut tree_rev) = (ex.tree_q, ex.show_ignored, ex.tree_rev);
    let mut decided = use_signal(|| None::<bool>);
    // F11.03: blocos recusados da escrita pendente, bloco em foco e resultado do aceite parcial
    let mut rejected = use_signal(HashSet::<usize>::new);
    let focus = use_signal(|| 0usize);
    let mut partial_done = use_signal(|| None::<(usize, usize)>);
    let mut diff_err = use_signal(|| None::<String>);
    let mut seen = use_signal(String::new);
    // outra escrita pendente: as escolhas da anterior não valem para ela
    use_effect(move || {
        let id = ex.data.read().diff_id.clone();
        if *seen.peek() != id {
            seen.set(id);
            rejected.write().clear();
            let mut f = focus;
            f.set(0);
            decided.set(None);
            partial_done.set(None);
            diff_err.set(None);
        }
    });
    let mut cmd = use_signal(String::new);
    // comando que o núcleo pediu para confirmar: Enter de novo com o mesmo texto roda
    let mut pending_cmd = use_signal(String::new);
    let (l_note, l_diff, l_term, l_part, l_vivo, l_gh) = (link.clone(), link.clone(), link.clone(), link.clone(), link.clone(), link.clone());
    let vivo_aberto = ex.vivo.read().aberto();
    let open_now = open.read().clone();
    let q_now = tree_q.read().clone();
    let searching = !q_now.trim().is_empty();
    let ign_now = *show_ignored.read();
    // árvore do núcleo quando já veio; senão a do contexto (primeiro nível) ou o exemplo da prévia
    let ft = ex.files.read().clone().unwrap_or_else(|| FileTree { nodes: d.tree.clone(), no_project: d.tree.is_empty() && d.project.is_empty(), ..Default::default() });
    let shown_nodes: Vec<crate::notes::TreeNode> = if searching { ft.nodes.clone() } else { visible_nodes(&ft.nodes, &open_now).into_iter().cloned().collect() };
    let note_name = d.note_path.rsplit('/').next().unwrap_or("").to_string();
    let used = d.used_pct.min(100);
    // o núcleo não informa uso da janela de contexto nem alterações: sem dado, o cartão não aparece
    let has_usage = used > 0 || !d.used_text.is_empty();
    let has_changes = !d.changes.is_empty() || d.plus > 0 || d.minus > 0;
    rsx! {
        aside { class: if tab == Tab::Terminal && vivo_aberto { "xp wide" } else { "xp" },
            div { class: "xtabs", role: "tablist",
                for t in TABS {
                    button { key: "{t.label(false)}", class: if t == tab { "xtab on" } else { "xtab" }, role: "tab", onclick: move |_| tab_sig.set(Some(t)), {t.label(en)} }
                }
            }
            div { class: "xbody",
                match tab {
                    Tab::Context => rsx! {
                        Card { title: tr(en, "Ambiente", "Environment"), aside: String::new(), tone: String::new(),
                            if d.project.is_empty() {
                                Row { icon: "folder", text: tr(en, "Sem projeto", "No project").to_string(), mono: false }
                            } else {
                                Row { icon: "folder", text: d.project.clone(), mono: false }
                            }
                            if !d.branch.is_empty() { Row { icon: "branch", text: d.branch.clone(), mono: true } }
                            if !d.model.is_empty() { Row { icon: "cpu", text: d.model.clone(), mono: false } }
                        }
                        if !d.note_path.is_empty() {
                            Card { title: "Vault", aside: d.note_commit.rsplit(" · ").next().unwrap_or("").to_string(), tone: String::new(),
                                Row { icon: "file", text: note_name.clone(), mono: false }
                                if !d.note_commit.is_empty() { Row { icon: "branch", text: d.note_commit.clone(), mono: true } }
                                button { class: "xbtn", onclick: move |_| open_note(ex, l_note.clone(), ex.data.peek().note_path.clone()), {xi("edit")} {tr(en, "Abrir nota", "Open note")} }
                            }
                        }
                        if has_usage {
                            Card { title: tr(en, "Contexto", "Context"), aside: format!("{used}%"), tone: String::new(),
                                div { class: "xbar", i { style: "width:{used}%" } }
                                div { class: "xs", "{d.used_text}" }
                            }
                        }
                        if has_changes {
                            Card { title: tr(en, "Alterações", "Changes"), aside: format!("+{} −{}", d.plus, d.minus), tone: "delta".to_string(),
                                for c in d.changes.iter() { Row { key: "{c}", icon: "file", text: c.clone(), mono: true } }
                                button { class: "xbtn", onclick: move |_| tab_sig.set(Some(Tab::Diff)), {tr(en, "Ver o diff", "View diff")} }
                            }
                        }
                    },
                    Tab::Files => rsx! {
                        div { class: "ftools",
                            input { class: "fq", r#type: "search", value: "{q_now}", spellcheck: "false",
                                placeholder: tr(en, "Filtrar arquivos do projeto", "Filter project files"),
                                aria_label: tr(en, "Filtrar arquivos do projeto", "Filter project files"),
                                oninput: move |e| tree_q.set(e.value()),
                                onkeydown: move |e| if e.key() == Key::Escape && !tree_q.peek().is_empty() { e.stop_propagation(); tree_q.set(String::new()); } }
                            button { class: if ign_now { "ftog on" } else { "ftog" }, aria_pressed: if ign_now { "true" } else { "false" },
                                title: tr(en, "Mostrar o que o .gitignore esconde", "Show what .gitignore hides"),
                                onclick: move |_| { let v = !*show_ignored.peek(); show_ignored.set(v); }, {tr(en, "Ignorados", "Ignored")} }
                            button { class: "ftog", title: tr(en, "Ler a pasta de novo", "Read the folder again"), aria_label: tr(en, "Recarregar", "Reload"),
                                onclick: move |_| { let n = *tree_rev.peek(); tree_rev.set(n.wrapping_add(1)); }, "↻" }
                        }
                        if ft.no_project {
                            div { class: "xs xnone", {tr(en, "Esta conversa não está num projeto com pasta.", "This chat isn't in a project with a folder.")} }
                        } else if shown_nodes.is_empty() && searching {
                            div { class: "xs xnone", {tr(en, "Nenhum arquivo com esse nome.", "No file with that name.")} }
                        } else if shown_nodes.is_empty() {
                            div { class: "xs xnone", {tr(en, "Pasta vazia.", "Empty folder.")} }
                        }
                        div { class: "tree", role: "tree",
                            for n in shown_nodes.iter() {
                                {
                                    let (path, dir, shut) = (n.path.clone(), n.dir, !searching && !open_now.contains(&n.path));
                                    let path_k = path.clone();
                                    let row = match (dir, n.ignored) { (true, true) => "xt dir ign", (true, false) => "xt dir", (false, true) => "xt ign", (false, false) => "xt" };
                                    let name = match (n.modified, n.hit) { (true, _) => "xnm mod", (false, true) => "nm hit", _ => "nm" };
                                    rsx! {
                                        div { key: "{n.path}", class: row, role: "treeitem", title: "{n.path}", style: "padding-left:{n.depth * 14}px",
                                            tabindex: if dir && !searching { "0" } else { "-1" },
                                            aria_expanded: if dir && !searching { Some(!shut) } else { None },
                                            onkeydown: move |e| if dir && !searching && matches!(e.key(), Key::Enter) { e.prevent_default(); toggle_dir(&mut open.write(), &path_k); },
                                            onclick: move |_| if dir && !searching { toggle_dir(&mut open.write(), &path); },
                                            span { class: "ar", if dir && !searching { if shut { "▸" } else { "▾" } } }
                                            span { class: name, "{n.name()}" }
                                            if n.modified { span { class: "mk", "M" } }
                                        }
                                    }
                                }
                            }
                        }
                        if !ft.no_project {
                            div { class: "xs fnote",
                                if ft.truncated { span { class: "cut", {tr(en, "Lista cortada no limite do painel. Use o filtro.", "List cut at the panel limit. Use the filter.")} } }
                                if ft.gitignore { span { {tr(en, "Seguindo o .gitignore do projeto", "Following the project's .gitignore")} } }
                                else if ex.files.read().is_some() { span { {tr(en, "Sem .gitignore: só pastas geradas ficam escondidas", "No .gitignore: only generated folders are hidden")} } }
                            }
                        }
                    },
                    Tab::Diff => {
                        // F11.03: blocos de todos os arquivos, na ordem, para navegar; só o primeiro arquivo
                        // (a escrita pendente) decide por bloco
                        let flat: Vec<(usize, usize)> = d.diff.iter().enumerate().flat_map(|(fi, f)| (0..f.blocks.len()).map(move |bi| (fi, bi))).collect();
                        let nav = flat.len();
                        let cur = (*focus.read()).min(nav.saturating_sub(1));
                        let alvo = d.diff.first().cloned().unwrap_or_default();
                        let n = alvo.blocks.len();
                        let por_bloco = alvo.partial && decided.read().is_none();
                        let rej = rejected.read().clone();
                        let aceitos: Vec<usize> = (0..n).filter(|i| !rej.contains(i)).collect();
                        let k = aceitos.len();
                        let ir = move |i: usize, flat: &[(usize, usize)]| {
                            let mut f = focus;
                            f.set(i);
                            if let Some((fi, bi)) = flat.get(i) {
                                let _ = document::eval(&format!("var e=document.getElementById('dblk-{fi}-{bi}');if(e)e.scrollIntoView({{block:'nearest'}})"));
                            }
                        };
                        let (flat_k, flat_p, flat_n) = (flat.clone(), flat.clone(), flat.clone());
                        rsx! {
                            if nav > 1 {
                                div { class: "dnav",
                                    button { class: "xbtn", title: tr(en, "Bloco anterior (k)", "Previous block (k)"), disabled: cur == 0,
                                        onclick: move |_| ir(step_block(cur, nav, -1), &flat_p), "‹" }
                                    span { class: "xs", {format!("{} {}/{nav}", tr(en, "Bloco", "Block"), cur + 1)} }
                                    button { class: "xbtn", title: tr(en, "Próximo bloco (j)", "Next block (j)"), disabled: cur + 1 >= nav,
                                        onclick: move |_| ir(step_block(cur, nav, 1), &flat_n), "›" }
                                    span { class: "sp" }
                                    if por_bloco {
                                        button { class: "dlink", onclick: move |_| rejected.write().clear(), {tr(en, "Aceitar todos", "Accept all")} }
                                        button { class: "dlink", onclick: move |_| { let mut r = rejected.write(); r.extend(0..n); }, {tr(en, "Recusar todos", "Reject all")} }
                                    }
                                }
                            }
                            div { class: "diff", tabindex: "0",
                                onkeydown: move |e| {
                                    let tecla = e.key();
                                    match tecla {
                                        Key::Character(c) if c == "j" => ir(step_block(cur, nav, 1), &flat_k),
                                        Key::Character(c) if c == "k" => ir(step_block(cur, nav, -1), &flat_k),
                                        Key::Character(c) if (c == "a" || c == "r") && por_bloco => {
                                            if let Some((0, bi)) = flat_k.get(cur).copied() {
                                                let mut r = rejected.write();
                                                if c == "a" { r.remove(&bi); } else { r.insert(bi); }
                                            }
                                        }
                                        _ => {}
                                    }
                                },
                                for (fi, f) in d.diff.iter().enumerate() {
                                    div { key: "{f.path}", class: "df", "{f.path}" }
                                    if f.blocks.is_empty() {
                                        for (i, (kind, line)) in f.lines.iter().enumerate() {
                                            div { key: "{i}", class: line_class(*kind), "{line}" }
                                        }
                                    }
                                    for (bi, b) in f.blocks.iter().enumerate() {
                                        {
                                            let idx = flat.iter().position(|x| *x == (fi, bi)).unwrap_or(0);
                                            let recusado = fi == 0 && rej.contains(&bi);
                                            let decide_aqui = fi == 0 && por_bloco;
                                            let nb = f.blocks.len();
                                            let mut cls = String::from("dblk");
                                            if idx == cur && nav > 1 { cls.push_str(" cur"); }
                                            if recusado { cls.push_str(" off"); }
                                            rsx! {
                                                div { key: "{fi}-{bi}", id: "dblk-{fi}-{bi}", class: "{cls}", onclick: move |_| { let mut f = focus; f.set(idx); },
                                                    div { class: "dbh",
                                                        span { {format!("{} {}/{nb}", tr(en, "Bloco", "Block"), bi + 1)} }
                                                        span { class: "p", "+{b.plus}" }
                                                        span { class: "m", "−{b.minus}" }
                                                        span { class: "sp" }
                                                        if b.cut {
                                                            span { class: "xs", {tr(en, "cortado", "cut")} }
                                                        } else if decide_aqui {
                                                            div { class: "seg",
                                                                button { class: if recusado { "" } else { "on" }, onclick: move |e| { e.stop_propagation(); rejected.write().remove(&bi); }, {tr(en, "Aceitar", "Accept")} }
                                                                button { class: if recusado { "on no" } else { "" }, onclick: move |e| { e.stop_propagation(); rejected.write().insert(bi); }, {tr(en, "Recusar", "Reject")} }
                                                            }
                                                        }
                                                    }
                                                    for (i, (kind, line)) in b.lines.iter().enumerate() {
                                                        div { key: "{i}", class: line_class(*kind), "{line}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if alvo.partial && n > 1 && decided.read().is_none() {
                                div { class: "xs", {tr(en, "j/k navega entre blocos · a aceita · r recusa", "j/k moves between blocks · a accepts · r rejects")} }
                            } else if !alvo.blocks.is_empty() && !alvo.partial && n > 0 && decided.read().is_none() {
                                div { class: "xs", {tr(en, "Esta alteração só pode ser aprovada inteira ou negada.", "This change can only be approved whole or denied.")} }
                            }
                            div { class: "dact",
                                match *decided.read() {
                                    None if d.diff.is_empty() => rsx! { span { class: "xs", {tr(en, "Nada aguardando aprovação nesta conversa.", "Nothing waiting for approval in this chat.")} } },
                                    None => rsx! {
                                        if !por_bloco || k == n {
                                            button { class: "xbtn primary", onclick: { let id = d.diff_id.clone(); move |_| { decided.set(Some(true)); diff_err.set(None); decide_diff(&l_diff, &id, true, decided, diff_err); } },
                                                if por_bloco { {tr(en, "Aprovar tudo", "Approve all")} } else { {tr(en, "Aprovar", "Approve")} } }
                                        } else if k > 0 {
                                            button { class: "xbtn primary", onclick: {
                                                    let (id, base, blocos, l) = (d.diff_id.clone(), alvo.base.clone(), aceitos.clone(), l_part.clone());
                                                    move |_| {
                                                        decided.set(Some(true));
                                                        partial_done.set(Some((blocos.len(), n)));
                                                        diff_err.set(None);
                                                        let (id, base, blocos, l) = (id.clone(), base.clone(), blocos.clone(), l.clone());
                                                        spawn(async move {
                                                            if let Err(e) = l.call("diff_decidir", json!({"allow":true,"id":id,"blocks":blocos,"base":base})).await {
                                                                decided.set(None);
                                                                partial_done.set(None);
                                                                diff_err.set(Some(e));
                                                            }
                                                        });
                                                    }
                                                },
                                                {format!("{} {k} {} {n} {}", tr(en, "Aplicar", "Apply"), tr(en, "de", "of"), tr(en, "blocos", "blocks"))} }
                                        }
                                        button { class: "xbtn", onclick: { let id = d.diff_id.clone(); move |_| { decided.set(Some(false)); diff_err.set(None); decide_diff(&link, &id, false, decided, diff_err); } }, {tr(en, "Negar", "Deny")} }
                                        if let Some(e) = diff_err.read().clone() { span { class: "res no", "{e}" } }
                                    },
                                    Some(true) => match *partial_done.read() {
                                        Some((a, t)) => rsx! { span { class: "res ok", {xi("check")} {format!("{} {a} {} {t} {}", tr(en, "Aplicados", "Applied"), tr(en, "de", "of"), tr(en, "blocos", "blocks"))} } },
                                        None => rsx! { span { class: "res ok", {xi("check")} {tr(en, "Aprovado", "Approved")} } },
                                    },
                                    Some(false) => rsx! { span { class: "res no", {xi("x")} {tr(en, "Negado", "Denied")} } },
                                }
                            }
                        }
                    }
                    Tab::Terminal if vivo_aberto => rsx! {
                        crate::terminal::Controle { vivo: ex.vivo, link: l_vivo.clone(), en, pasta: d.root.clone() }
                        crate::terminal::Tela { vivo: ex.vivo, link: l_vivo.clone(), en }
                    },
                    Tab::Terminal => rsx! {
                        crate::terminal::Controle { vivo: ex.vivo, link: l_vivo.clone(), en, pasta: d.root.clone() }
                        div { class: "term",
                            div { class: "tout",
                                for (i, l) in d.terminal.iter().chain(ex.term.read().iter()).enumerate() { div { key: "{i}", "{l}" } }
                            }
                            div { class: "tin", span { "PS>" }
                                input { value: "{cmd}", placeholder: "PowerShell", spellcheck: "false",
                                    oninput: move |e| cmd.set(e.value()),
                                    onkeydown: move |e| if e.key() == Key::Enter {
                                        let c = cmd.peek().trim().to_string();
                                        if !c.is_empty() {
                                            let mut t = ex.term;
                                            let confirmed = *pending_cmd.peek() == c;
                                            if !confirmed {
                                                t.write().push(format!("PS> {c}"));
                                            }
                                            pending_cmd.set(String::new());
                                            let l = l_term.clone();
                                            spawn(async move {
                                                match l.call("terminal", json!({"cmd":c,"confirmed":confirmed})).await {
                                                    Ok(v) => {
                                                        let lines: Vec<String> = v["lines"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                                                        t.write().extend(lines);
                                                        if v["confirm"].as_bool() == Some(true) {
                                                            // o texto fica no campo: Enter de novo confirma
                                                            pending_cmd.set(c.clone());
                                                            cmd.set(c);
                                                        }
                                                    }
                                                    Err(e) => t.write().push(e),
                                                }
                                            });
                                            cmd.set(String::new());
                                        }
                                    } }
                            }
                        }
                    },
                    Tab::Github => rsx! { crate::github::GithubTab { link: l_gh.clone(), en, active } },
                    Tab::Artifacts => rsx! {
                        if d.artifacts.is_empty() {
                            p { class: "xs xnone", {tr(en, "Nenhum artefato nesta conversa.", "No artifacts in this chat.")} }
                        }
                        for a in d.artifacts.iter() { Row { key: "{a}", icon: "file", text: a.clone(), mono: true } }
                    },
                }
            }
        }
    }
}

// ---------- editor de notas ----------

fn inl(spans: &[Inline]) -> Element {
    rsx! {
        for (i, s) in spans.iter().enumerate() {
            match s {
                Inline::Text(t) => rsx! { span { key: "{i}", "{t}" } },
                Inline::Bold(t) => rsx! { b { key: "{i}", "{t}" } },
                Inline::Code(t) => rsx! { code { key: "{i}", "{t}" } },
                Inline::Link(t) => rsx! { a { key: "{i}", class: "wl", "{t}" } },
            }
        }
    }
}

/// Prévia do markdown, ao lado do texto.
#[component]
fn Preview(text: String) -> Element {
    let blocks = parse_md(&text);
    rsx! {
        div { class: "pv",
            for (i, b) in blocks.iter().enumerate() {
                match b {
                    Block::Front(f) => rsx! { pre { key: "{i}", class: "fm", "{f}" } },
                    Block::Heading(l, s) => match l {
                        1 => rsx! { h1 { key: "{i}", {inl(s)} } },
                        2 => rsx! { h2 { key: "{i}", {inl(s)} } },
                        _ => rsx! { h3 { key: "{i}", {inl(s)} } },
                    },
                    Block::Quote(s) => rsx! { blockquote { key: "{i}", {inl(s)} } },
                    Block::Item(s) => rsx! { div { key: "{i}", class: "li", i { class: "bul" } span { {inl(s)} } } },
                    Block::Para(s) => rsx! { p { key: "{i}", {inl(s)} } },
                }
            }
        }
    }
}

/// Editor em modal: texto à esquerda, prévia à direita, "Salvar e commit".
#[component]
pub fn Editor(ex: Extras, link: Link, en: bool) -> Element {
    let mut err = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut editor = ex.editor;
    let Some(note) = ex.editor.read().clone() else { return rsx! {} };
    let discarding = *ex.discard.read() && note.dirty();
    let title = note.title();
    let save = move |_| {
        if *busy.peek() {
            return;
        }
        let Some(n) = editor.peek().clone() else { return };
        busy.set(true);
        err.set(String::new());
        let l = link.clone();
        spawn(async move {
            match l.call("salvar_nota", json!({"path":n.path,"text":n.text})).await {
                Ok(_) => editor.set(None),
                Err(e) => err.set(e),
            }
            busy.set(false);
        });
    };
    let e = err.read().clone();
    rsx! {
        div { class: "xscrim",
            div { class: "xmodal", role: "dialog", aria_modal: "true",
                div { class: "xhead",
                    {xi("file")}
                    h2 { "{title}" }
                    span { class: "xpath", "{note.path}" }
                    span { class: "sp" }
                    if !e.is_empty() { span { class: "xerr", "{e}" } }
                    button { class: "btn primary sm", disabled: *busy.read(), onclick: save, {tr(en, "Salvar e commit", "Save and commit")} }
                    if discarding {
                        span { class: "xerr", role: "alert", {tr(en, "Há texto não salvo.", "There is unsaved text.")} }
                        button { class: "btn ghost sm", onclick: move |_| ex.close_editor(), {tr(en, "Descartar", "Discard")} }
                    } else {
                        button { class: "icon-btn", aria_label: tr(en, "Fechar", "Close"), title: tr(en, "Fechar (Esc)", "Close (Esc)"), onclick: move |_| ex.close_editor(), {xi("x")} }
                    }
                }
                div { class: "xsplit",
                    textarea { class: "src", spellcheck: "false", value: "{note.text}", autofocus: true,
                        oninput: move |ev| { let mut d = ex.discard; d.set(false); if let Some(n) = editor.write().as_mut() { n.text = ev.value(); } } }
                    Preview { text: note.text.clone() }
                }
            }
        }
    }
}

// ---------- conflito do vault ----------

/// Conflito do vault: a nota como está lá ao lado da versão nova do Orion, e o texto final.
/// Nada é gravado sem o clique (REGRAS.md: o usuário é o administrador).
#[component]
pub fn VaultConflict(ex: Extras, link: Link, en: bool) -> Element {
    let mut busy = use_signal(|| false);
    let mut err = use_signal(String::new);
    let mut conflict = ex.conflict;
    let Some(c) = ex.conflict.read().clone() else { return rsx! {} };
    let (l_save, l_drop) = (link.clone(), link);
    let save = move |_| {
        if *busy.peek() {
            return;
        }
        let Some(c) = conflict.peek().clone() else { return };
        busy.set(true);
        err.set(String::new());
        let l = l_save.clone();
        spawn(async move {
            match l.call("conflito_salvar", json!({"path":c.path,"text":c.fin})).await {
                Ok(_) => conflict.set(None),
                Err(e) => err.set(e),
            }
            busy.set(false);
        });
    };
    let drop_it = move |_| {
        let path = conflict.peek().as_ref().map(|c| c.path.clone()).unwrap_or_default();
        let was = conflict.write().take();
        act(&l_drop, "conflito_descartar", json!({"path":path}), move || conflict.set(was));
    };
    let (b, e) = (*busy.read(), err.read().clone());
    rsx! {
        div { class: "xscrim",
            div { class: "xmodal conflict", role: "dialog", aria_modal: "true",
                div { class: "xhead",
                    {xi("file")}
                    h2 { "{c.name()}" }
                    span { class: "xsub", {tr(en, "Sua nota no vault e a versão nova do Orion diferem", "Your note in the vault and Orion's new version differ")} }
                    span { class: "sp" }
                    button { class: "icon-btn", aria_label: tr(en, "Fechar", "Close"), onclick: move |_| conflict.set(None), {xi("x")} }
                }
                div { class: "xsides",
                    div { class: "side1", div { class: "ph", {tr(en, "No vault (sua versão)", "In the vault (your version)")} } pre { "{c.vault}" } }
                    div { class: "side1", div { class: "ph", {tr(en, "Versão nova do Orion", "Orion's new version")} } pre { "{c.orion}" } }
                }
                div { class: "xacts",
                    span { class: "lbl", {tr(en, "Texto final", "Final text")} }
                    span { class: "sp" }
                    if !e.is_empty() { span { class: "xerr", "{e}" } }
                    button { class: "btn quiet", disabled: b, onclick: move |_| { if let Some(c) = conflict.write().as_mut() { c.use_vault(); } }, {tr(en, "Usar a do vault", "Use the vault's")} }
                    button { class: "btn quiet", disabled: b, onclick: move |_| { if let Some(c) = conflict.write().as_mut() { c.use_orion(); } }, {tr(en, "Usar a do Orion", "Use Orion's")} }
                    button { class: "btn ghost", disabled: b, onclick: drop_it, {tr(en, "Descartar proposta", "Discard proposal")} }
                    button { class: "btn primary sm", disabled: b, onclick: save, {tr(en, "Salvar texto final", "Save final text")} }
                }
                textarea { class: "src fin", spellcheck: "false", value: "{c.fin}",
                    oninput: move |ev| { if let Some(c) = conflict.write().as_mut() { c.fin = ev.value(); } } }
            }
        }
    }
}

/// Carrega o contexto da conversa ativa e pergunta ao núcleo se há conflito do vault pendente.
#[component]
pub fn Host(ex: Extras, link: Link, active: Signal<Option<String>>) -> Element {
    let l_ctx = link.clone();
    let res = use_resource(move || {
        let l = l_ctx.clone();
        let id = active.read().clone().unwrap_or_default();
        async move { l.call("contexto", json!({"conv":id})).await.ok() }
    });
    use_effect(move || {
        let v = res.read().clone();
        // sem resposta do núcleo, o painel fica como está (vazio na janela real, exemplo na prévia)
        if let Some(Some(v)) = v.filter(|x| x.as_ref().is_some_and(Value::is_object)) {
            let mut data = ex.data;
            data.set(CtxData::from_json(&v));
        }
    });
    // aba Arquivos: pede a árvore de novo quando muda a conversa, as pastas abertas, o filtro ou "Ignorados"
    let l_tree = link.clone();
    let tree = use_resource(move || {
        let l = l_tree.clone();
        let on_files = *ex.tab.read() == Some(Tab::Files);
        let id = active.read().clone().unwrap_or_default();
        let open: Vec<String> = ex.open.read().iter().cloned().collect();
        let q = ex.tree_q.read().trim().to_string();
        let ignored = *ex.show_ignored.read();
        let _rev = *ex.tree_rev.read();
        async move {
            if !on_files || id.is_empty() {
                return None;
            }
            if !q.is_empty() {
                // espera a digitação parar antes de varrer o projeto
                tokio::time::sleep(std::time::Duration::from_millis(220)).await;
            }
            l.call("arvore", json!({"conv":id,"open":open,"q":q,"ignored":ignored})).await.ok()
        }
    });
    use_effect(move || {
        if let Some(Some(v)) = tree.read().clone() {
            let mut files = ex.files;
            files.set(Some(FileTree::from_json(&v)));
        }
    });
    // outra conversa pode ser outro projeto: pastas abertas, filtro e árvore recomeçam
    let mut last_conv = use_signal(|| None::<Option<String>>);
    use_effect(move || {
        let now = active.read().clone();
        let before = last_conv.peek().clone();
        if before.as_ref().is_some_and(|b| *b != now) {
            let (mut open, mut files, mut q) = (ex.open, ex.files, ex.tree_q);
            open.set(HashSet::new());
            files.set(None);
            q.set(String::new());
        }
        last_conv.set(Some(now));
    });
    use_future(move || {
        let l = link.clone();
        async move {
            if let Ok(v) = l.call("conflito", Value::Null).await {
                if let Some(c) = Conflict::from_json(&v) {
                    let mut s = ex.conflict;
                    s.set(Some(c));
                }
            }
        }
    });
    rsx! {}
}
