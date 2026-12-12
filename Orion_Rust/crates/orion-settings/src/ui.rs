//! Janela das Configurações em Dioxus: navegação à esquerda com busca, página à direita em linhas
//! simples (título e apoio de um lado, controle do outro). Mesmo estilo base do instalador (`orion-ui`).
use crate::link::Link;
use crate::model::{self, Btn, Ctl, Item, Page, Tone, Values};
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use orion_ui::{center, round_corners, TitleBar, OBELYX_SVG};
use serde_json::{json, Value};

pub const CSS: &str = include_str!("../assets/settings.css");

/// Opções de abertura.
#[derive(Clone)]
pub struct Launch {
    /// Linha `init` do núcleo: `{"values":{…}}`.
    pub init: Value,
    pub link: Link,
    /// Página inicial (`--page=id`), usada para capturas de tela.
    pub page: Option<String>,
}

/// Abre a janela e só volta quando ela fecha.
pub fn run(launch: Launch) {
    let dir = std::env::temp_dir().join("orion-settings-webview");
    let cfg = orion_ui::window_config("Orion · Configurações", dir, CSS);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

const ICONS: [(&str, &str); 9] = [
    ("geral", "M12 8.5a3.5 3.5 0 100 7 3.5 3.5 0 000-7zM19 12l2-1.2-1.5-2.6-2.3.6a7 7 0 00-1.6-.9L15 5.5h-3l-.6 2.4a7 7 0 00-1.6.9l-2.3-.6L6 10.8 8 12l-2 1.2 1.5 2.6 2.3-.6c.5.4 1 .7 1.6.9l.6 2.4h3l.6-2.4c.6-.2 1.1-.5 1.6-.9l2.3.6L21 13.2z"),
    ("conta", "M12 12a4 4 0 100-8 4 4 0 000 8zM4.5 20a7.5 7.5 0 0115 0"),
    ("privacidade", "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.500-7-10V6z"),
    ("modelos", "M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"),
    ("uso", "M4 18a8 8 0 1116 0M12 18l4-6"),
    ("memoria", "M6 7a2 2 0 100-4 2 2 0 000 4zM18 11a2 2 0 100-4 2 2 0 000 4zM9 21a2 2 0 100-4 2 2 0 000 4zM7.500 6.500l9 2.500M16.800 10.500l-6.500 7M7 7l1.500 10"),
    ("conectores", "M9 4v4M15 4v4M7 8h10v4a5 5 0 01-10 0zM12 17v4"),
    ("voz", "M4 12v0M8 8v8M12 4v16M16 8v8M20 12v0"),
    ("sistema", "M4 5h16v11H4zM9 20h6M12 16v4"),
];

fn icon(id: &str) -> &'static str {
    ICONS.iter().find(|i| i.0 == id).map_or("", |i| i.1)
}

#[component]
fn App() -> Element {
    let launch = use_context::<Launch>();
    let window = use_window();
    use_hook({
        let w = window.clone();
        move || {
            round_corners(&w);
            center(&w);
        }
    });
    let w_close = window.clone();
    rsx! {
        div { class: "shell",
            TitleBar { title: "Configurações", version: env!("CARGO_PKG_VERSION"), on_close: {
                let w = window.clone();
                move |_| w.close()
            } }
            SettingsPane { init: launch.init.clone(), link: launch.link.clone(), page: launch.page.clone(), on_escape: move |()| w_close.close() }
        }
    }
}

/// Navegação, página e diálogos das Configurações, sem a moldura da janela: serve à janela própria
/// e à janela principal (`orion-main`), que a abre como página.
#[component]
pub fn SettingsPane(init: Value, link: Link, page: Option<String>, on_escape: EventHandler<()>) -> Element {
    let values = use_signal(|| Values::from_init(&init));
    let mut page = use_signal(|| page.as_deref().and_then(model::page).map_or("geral", |p| p.id));
    let mut query = use_signal(String::new);
    let mut toast = use_signal(|| None::<String>);
    let mut confirm = use_signal(|| None::<(&'static str, &'static str)>);

    let found: Vec<&'static Page> = model::search(&query.read());
    let current = model::page(page()).filter(|p| found.iter().any(|f| f.id == p.id)).or(found.first().copied());

    let act = use_callback({
        let link = link.clone();
        move |name: &'static str| {
            let link = link.clone();
            dioxus::core::spawn_forever(async move {
                let r = tokio::task::spawn_blocking(move || link.action(name)).await.unwrap_or_else(|e| Err(e.to_string()));
                toast.set(Some(r.unwrap_or_else(|e| e)));
                tokio::time::sleep(std::time::Duration::from_millis(2600)).await;
                toast.set(None);
            });
        }
    });

    let onkey = move |e: KeyboardEvent| {
        if e.key() == Key::Escape {
            if confirm.peek().is_some() {
                confirm.set(None);
            } else if !query.peek().is_empty() {
                query.set(String::new());
            } else {
                on_escape.call(());
            }
        }
    };

    rsx! {
        div { class: "setpane", tabindex: "0", autofocus: true, onkeydown: onkey,
            div { class: "cfg",
                nav { class: "snav",
                    div { class: "ssearch",
                        svg { view_box: "0 0 16 16", circle { cx: "7", cy: "7", r: "4.5" } path { d: "M10.500 10.500L14 14" } }
                        input { class: "q", placeholder: "Buscar", value: "{query}", oninput: move |e| query.set(e.value()) }
                        if !query.read().is_empty() {
                            button { class: "sclear", aria_label: "Limpar", onclick: move |_| query.set(String::new()), "×" }
                        }
                    }
                    div { class: "groups",
                        for g in model::GROUPS.iter() {
                            if g.pages.iter().any(|p| found.iter().any(|f| f.id == p.id)) {
                                div { class: "grp", key: "{g.label}",
                                    span { class: "eyebrow", "{g.label}" }
                                    for p in g.pages.iter().filter(|p| found.iter().any(|f| f.id == p.id)) {
                                        button {
                                            key: "{p.id}",
                                            class: if current.is_some_and(|c| c.id == p.id) { "ni on" } else { "ni" },
                                            onclick: move |_| page.set(p.id),
                                            svg { class: "sic", view_box: "0 0 24 24", path { d: icon(p.id) } }
                                            span { "{p.label}" }
                                        }
                                    }
                                }
                            }
                        }
                        if found.is_empty() { p { class: "snone", "Nada encontrado" } }
                    }
                    div { class: "sby",
                        span { dangerous_inner_html: OBELYX_SVG }
                        "por " b { "Obelyx" }
                    }
                }
                main { class: "page",
                    if let Some(p) = current {
                        PageView { key: "{p.id}", page: *p, values, link: link.clone(), act, confirm }
                    } else {
                        p { class: "snone big", "Nada encontrado para “{query}”" }
                    }
                }
            }
            if let Some(t) = toast() { div { class: "toast", "{t}" } }
            if let Some((name, label)) = confirm() {
                div { class: "veil", onclick: move |_| confirm.set(None),
                    div { class: "dlg", onclick: move |e| e.stop_propagation(),
                        h2 { "{label}?" }
                        p { class: "note", "Esta ação não pode ser desfeita." }
                        div { class: "acts",
                            button { class: "btn ghost", onclick: move |_| confirm.set(None), "Cancelar" }
                            button { class: "btn danger solid", onclick: move |_| { confirm.set(None); act.call(name); }, "{label}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn PageView(
    page: Page,
    values: Signal<Values>,
    link: Link,
    act: Callback<&'static str>,
    confirm: Signal<Option<(&'static str, &'static str)>>,
) -> Element {
    rsx! {
        div { class: "scroll",
            span { class: "eyebrow", "Configurações" }
            h1 { "{page.label}" }
            for (i, s) in page.sections.iter().enumerate() {
                section { class: "sec", key: "{i}", style: "animation-delay:{i * 40}ms",
                    h2 { "{s.title}" }
                    for (j, it) in s.items.iter().enumerate() {
                        ItemView { key: "{j}", item: *it, values, link: link.clone(), act, confirm }
                    }
                }
            }
        }
    }
}

#[component]
fn ItemView(
    item: Item,
    values: Signal<Values>,
    link: Link,
    act: Callback<&'static str>,
    confirm: Signal<Option<(&'static str, &'static str)>>,
) -> Element {
    match item {
        Item::Lede(t) => rsx! { p { class: "lede", "{t}" } },
        Item::Check(t) => rsx! {
            div { class: "schk",
                svg { class: "sic", view_box: "0 0 16 16", path { d: "M3.500 8.500l3 3 6-7" } }
                span { "{t}" }
            }
        },
        Item::Bar(label, pct, detail) => rsx! {
            div { class: "bar-row",
                span { class: "bl", "{label}" }
                div { class: if pct >= 100 { "meter full" } else { "meter" }, i { style: "width:{pct}%" } }
                span { class: "bd", "{detail}" }
            }
        },
        Item::Bars(k, empty) => {
            let (has, bars) = { let v = values.read(); (v.has(k), v.bars(k)) };
            if bars.is_empty() {
                let msg = if has { empty } else { "Ainda sem dados do Orion." };
                return rsx! { p { class: "lede", "{msg}" } };
            }
            rsx! {
                for (n, b) in bars.into_iter().enumerate() {
                    div { class: "bar-row", key: "{n}",
                        span { class: "bl", "{b.label}" }
                        div { class: if b.pct >= 100 { "meter full" } else { "meter" }, i { style: "width:{b.pct}%" } }
                        span { class: "bd", "{b.detail}" }
                    }
                }
            }
        }
        Item::Status(k, empty) => {
            let (has, rows) = { let v = values.read(); (v.has(k), v.status(k)) };
            if rows.is_empty() {
                let msg = if has { empty } else { "Ainda sem dados do Orion." };
                return rsx! { p { class: "lede", "{msg}" } };
            }
            rsx! {
                for (n, r) in rows.into_iter().enumerate() {
                    div { class: "srow", key: "{n}",
                        div { class: "rt",
                            b { "{r.title}" }
                            if !r.desc.is_empty() { span { "{r.desc}" } }
                        }
                        div { class: "rc",
                            if !r.badge.is_empty() {
                                span { class: match r.tone { Tone::Ok => "badge ok", Tone::Warn => "badge warn", Tone::Plain => "badge" }, "{r.badge}" }
                            }
                        }
                    }
                }
            }
        }
        Item::Stat(v, c) => rsx! { div { class: "stat", b { "{v}" } span { "{c}" } } },
        Item::Matrix(rows) => rsx! {
            div { class: "matrix",
                div { class: "mh", span { "Evento" } span { "Windows" } span { "Som" } span { "Telegram" } }
                for (label, cells) in rows.iter() {
                    div { class: "mr", key: "{label}",
                        span { class: "ml", "{label}" }
                        for (n, c) in cells.iter().enumerate() {
                            span { class: "mc", key: "{n}",
                                if let Some(k) = c {
                                    Switch { key_name: *k, default: true, values, link: link.clone() }
                                } else {
                                    em { "—" }
                                }
                            }
                        }
                    }
                }
            }
        },
        Item::Row { title, desc, ctl } => rsx! {
            div { class: "srow",
                div { class: "rt",
                    b { "{title}" }
                    if !desc.is_empty() { span { "{desc}" } }
                }
                div { class: "rc",
                    match ctl {
                        Ctl::Switch(k, d) => rsx! { Switch { key_name: k, default: d, values, link: link.clone() } },
                        Ctl::Seg(k, opts, d) => rsx! {
                            div { class: "seg", role: "radiogroup",
                                for (i, o) in opts.iter().enumerate() {
                                    button {
                                        key: "{i}", role: "radio",
                                        class: if values.read().pick(k, d) == i { "on" } else { "" },
                                        onclick: { let link = link.clone(); move |_| { values.write().set(k, json!(i)); link.set(k, json!(i)); } },
                                        "{o}"
                                    }
                                }
                            }
                        },
                        Ctl::Text(k, ph, secret) => rsx! {
                            input { class: "sinp", r#type: if secret { "password" } else { "text" }, placeholder: ph, value: "{values.read().text(k)}",
                                oninput: { let link = link.clone(); move |e: FormEvent| { values.write().set(k, json!(e.value())); link.set(k, json!(e.value())); } } }
                        },
                        Ctl::Btns(bs) => rsx! {
                            for (name, label, kind) in bs.iter() {
                                button {
                                    key: "{name}",
                                    class: if matches!(kind, Btn::Danger) { "btn ghost danger" } else { "btn ghost" },
                                    onclick: { let (name, label, kind) = (*name, *label, *kind); move |_| if matches!(kind, Btn::Danger) { confirm.set(Some((name, label))) } else { act.call(name) } },
                                    "{label}"
                                }
                            }
                        },
                        Ctl::Badge(t, tone) => rsx! {
                            span { class: match tone { Tone::Ok => "badge ok", Tone::Warn => "badge warn", Tone::Plain => "badge" }, "{t}" }
                        },
                    }
                }
            }
        },
    }
}

#[component]
fn Switch(key_name: &'static str, default: bool, values: Signal<Values>, link: Link) -> Element {
    let on = values.read().on(key_name, default);
    rsx! {
        button { class: if on { "sw on" } else { "sw" }, role: "switch", aria_checked: "{on}", aria_label: "{key_name}",
            onclick: move |_| { let n = values.write().flip(key_name, default); link.set(key_name, json!(n)); } }
    }
}
