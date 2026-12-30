//! Janela das Configurações em Dioxus: navegação à esquerda com busca, página à direita em linhas
//! simples (título e apoio de um lado, controle do outro). Mesmo estilo base do instalador (`orion-ui`).
use crate::en::{self, t};
use crate::link::Link;
use crate::model::{self, Ask, Btn, Ctl, Item, Page, Pick, Reply, Tone, Values};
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
    /// Textos em inglês.
    pub en: bool,
}

/// Idioma da janela, para os componentes de dentro do painel.
#[derive(Clone, Copy)]
struct En(bool);

/// Abre a janela e só volta quando ela fecha.
pub fn run(launch: Launch) {
    let dir = orion_ui::webview_data_dir();
    let cfg = orion_ui::window_config(&format!("Orion · {}", t(launch.en, "Configurações")), dir, CSS);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

const ICONS: [(&str, &str); 10] = [
    ("geral", "M12 8.5a3.5 3.5 0 100 7 3.5 3.5 0 000-7zM19 12l2-1.2-1.5-2.6-2.3.6a7 7 0 00-1.6-.9L15 5.5h-3l-.6 2.4a7 7 0 00-1.6.9l-2.3-.6L6 10.8 8 12l-2 1.2 1.5 2.6 2.3-.6c.5.4 1 .7 1.6.9l.6 2.4h3l.6-2.4c.6-.2 1.1-.5 1.6-.9l2.3.6L21 13.2z"),
    ("conta", "M12 12a4 4 0 100-8 4 4 0 000 8zM4.5 20a7.5 7.5 0 0115 0"),
    ("privacidade", "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.500-7-10V6z"),
    ("modelos", "M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"),
    ("uso", "M4 18a8 8 0 1116 0M12 18l4-6"),
    ("memoria", "M6 7a2 2 0 100-4 2 2 0 000 4zM18 11a2 2 0 100-4 2 2 0 000 4zM9 21a2 2 0 100-4 2 2 0 000 4zM7.500 6.500l9 2.500M16.800 10.500l-6.500 7M7 7l1.500 10"),
    ("conectores", "M9 4v4M15 4v4M7 8h10v4a5 5 0 01-10 0zM12 17v4"),
    ("voz", "M4 12v0M8 8v8M12 4v16M16 8v8M20 12v0"),
    ("casa", "M4 11l8-7 8 7M6 9.500V20h12V9.500M10 20v-5h4v5"),
    ("sistema", "M4 5h16v11H4zM9 20h6M12 16v4"),
];

fn icon(id: &str) -> &'static str {
    ICONS.iter().find(|i| i.0 == id).map_or("", |i| i.1)
}

#[component]
fn App() -> Element {
    let launch = use_context::<Launch>();
    orion_ui::use_pause_when_hidden();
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
            TitleBar { title: t(launch.en, "Configurações").to_string(), version: env!("CARGO_PKG_VERSION"), on_close: {
                let w = window.clone();
                move |_| w.close()
            } }
            SettingsPane { init: launch.init.clone(), link: launch.link.clone(), page: launch.page.clone(), en: launch.en, on_escape: move |()| w_close.close() }
        }
    }
}

/// Navegação, página e diálogos das Configurações, sem a moldura da janela: serve à janela própria
/// e à janela principal (`orion-main`), que a abre como página.
#[component]
pub fn SettingsPane(init: Value, link: Link, page: Option<String>, #[props(default)] en: bool, on_escape: EventHandler<()>) -> Element {
    use_context_provider(|| En(en));
    let mut values = use_signal(|| Values::from_init(&init));
    let mut page = use_signal(|| page.as_deref().and_then(model::page).map_or("geral", |p| p.id));
    let mut query = use_signal(String::new);
    let mut toast = use_signal(|| None::<String>);
    // cada aviso tem um número: o temporizador de um aviso antigo não apaga o aviso novo
    let mut toast_seq = use_signal(|| 0u64);
    let mut confirm = use_signal(|| None::<(&'static str, &'static str)>);
    // diálogo que pede texto antes da ação (chave, servidor MCP) e o que já foi digitado nele
    let mut asking = use_signal(|| None::<(&'static str, Ask)>);
    let mut form = use_signal(std::collections::HashMap::<&'static str, String>::new);
    // escolha que o principal devolveu (ex.: modelos locais que cabem na placa)
    let mut picking = use_signal(|| None::<Pick>);
    // diálogo de permissões de um plugin (F19.03) e o que foi digitado nele
    let mut reviewing = use_signal(|| None::<model::Review>);
    let mut review_form = use_signal(std::collections::HashMap::<String, String>::new);

    let found: Vec<&'static Page> = en::search(en, &query.read());
    let current = model::page(page()).filter(|p| found.iter().any(|f| f.id == p.id)).or(found.first().copied());

    let act = use_callback({
        let link = link.clone();
        move |(name, arg): (String, Value)| {
            let link = link.clone();
            // tarefa presa a este painel (o `Callback` roda no escopo dele): se a página fecha, a ação no
            // principal termina sozinha e ninguém escreve em sinal já descartado
            spawn(async move {
                let r = tokio::task::spawn_blocking(move || link.action(&name, arg)).await.unwrap_or_else(|e| Err(e.to_string()));
                let reply = match r {
                    Ok(v) => Reply::parse(&v),
                    Err(e) => Reply { toast: Some(e), ..Default::default() },
                };
                for (k, v) in reply.values {
                    values.write().set(&k, v);
                }
                if reply.pick.is_some() {
                    picking.set(reply.pick);
                }
                if reply.review.is_some() {
                    review_form.write().clear();
                    reviewing.set(reply.review);
                }
                if let Some(t) = reply.toast {
                    let n = *toast_seq.peek() + 1;
                    toast_seq.set(n);
                    toast.set(Some(t));
                    tokio::time::sleep(std::time::Duration::from_millis(2600)).await;
                    if *toast_seq.peek() == n {
                        toast.set(None);
                    }
                }
            });
        }
    });

    let onkey = move |e: KeyboardEvent| {
        if e.key() == Key::Escape {
            if confirm.peek().is_some() {
                confirm.set(None);
            } else if asking.peek().is_some() {
                asking.set(None);
                form.write().clear();
            } else if reviewing.peek().is_some() {
                reviewing.set(None);
                review_form.write().clear();
            } else if picking.peek().is_some() {
                picking.set(None);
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
                        input { class: "q", placeholder: t(en, "Buscar"), aria_label: t(en, "Buscar"), value: "{query}", oninput: move |e| query.set(e.value()) }
                        if !query.read().is_empty() {
                            button { class: "sclear", aria_label: t(en, "Limpar"), onclick: move |_| query.set(String::new()), "×" }
                        }
                    }
                    div { class: "groups",
                        for g in model::GROUPS.iter() {
                            if g.pages.iter().any(|p| found.iter().any(|f| f.id == p.id)) {
                                div { class: "grp", key: "{g.label}",
                                    span { class: "eyebrow", {t(en, g.label)} }
                                    for p in g.pages.iter().filter(|p| found.iter().any(|f| f.id == p.id)) {
                                        button {
                                            key: "{p.id}",
                                            class: if current.is_some_and(|c| c.id == p.id) { "ni on" } else { "ni" },
                                            onclick: move |_| page.set(p.id),
                                            svg { class: "sic", view_box: "0 0 24 24", path { d: icon(p.id) } }
                                            span { {t(en, p.label)} }
                                        }
                                    }
                                }
                            }
                        }
                        if found.is_empty() { p { class: "snone", {t(en, "Nada encontrado")} } }
                    }
                    div { class: "sby",
                        span { dangerous_inner_html: OBELYX_SVG }
                        {t(en, "por")} " " b { "Obelyx" }
                    }
                }
                main { class: "page",
                    if let Some(p) = current {
                        PageView { key: "{p.id}", page: *p, values, link: link.clone(), act, confirm, asking }
                    } else {
                        p { class: "snone big", {t(en, "Nada encontrado para")} " “{query}”" }
                    }
                }
            }
            if let Some(msg) = toast() { div { class: "toast", role: "status", {t(en, &msg)} } }
            if let Some((name, label)) = confirm() {
                div { class: "veil", onclick: move |_| confirm.set(None),
                    div { class: "dlg", role: "dialog", aria_modal: "true", onclick: move |e| e.stop_propagation(),
                        h2 { {t(en, label)} "?" }
                        p { class: "note", {t(en, "Esta ação não pode ser desfeita.")} }
                        div { class: "acts",
                            button { class: "btn ghost", onclick: move |_| confirm.set(None), {t(en, "Cancelar")} }
                            button { class: "btn danger solid", onclick: move |_| { confirm.set(None); act.call((name.to_string(), Value::Null)); }, {t(en, label)} }
                        }
                    }
                }
            }
            if let Some((name, a)) = asking() {
                div { class: "veil", onclick: move |_| { asking.set(None); form.write().clear(); },
                    div { class: "dlg", role: "dialog", aria_modal: "true", onclick: move |e| e.stop_propagation(),
                        h2 { {t(en, a.title)} }
                        p { class: "note", {t(en, a.note)} }
                        for f in a.fields.iter() {
                            label { class: "fld", key: "{f.key}",
                                span { {t(en, f.label)} }
                                input { class: "sinp", r#type: if f.secret { "password" } else { "text" }, placeholder: t(en, f.placeholder), autocomplete: "off",
                                    value: "{form.read().get(f.key).cloned().unwrap_or_default()}",
                                    oninput: { let k = f.key; move |e: FormEvent| { form.write().insert(k, e.value()); } } }
                            }
                        }
                        div { class: "acts",
                            button { class: "btn ghost", onclick: move |_| { asking.set(None); form.write().clear(); }, {t(en, "Cancelar")} }
                            button { class: "btn primary",
                                disabled: a.fields.iter().filter(|f| f.required()).any(|f| form.read().get(f.key).is_none_or(|v| v.trim().is_empty())),
                                onclick: move |_| {
                                    let arg = json!(form.read().iter().map(|(k, v)| (k.to_string(), json!(v.trim()))).collect::<serde_json::Map<_, _>>());
                                    asking.set(None);
                                    form.write().clear();
                                    act.call((name.to_string(), arg));
                                },
                                {t(en, a.ok)}
                            }
                        }
                    }
                }
            }
            if let Some(rv) = reviewing() {
                div { class: "veil",
                    div { class: "dlg review", role: "dialog", aria_modal: "true",
                        h2 { "{rv.title}" }
                        p { class: "note", "{rv.note}" }
                        div { class: "perms",
                            for (n, p) in rv.permissions.iter().enumerate() {
                                div { class: "srow", key: "{p.key}",
                                    div { class: "rt", b { "{p.title}" } if !p.desc.is_empty() { span { "{p.desc}" } } }
                                    div { class: "rc",
                                        button { class: if p.on { "sw on" } else { "sw" }, role: "switch", aria_checked: "{p.on}", aria_label: "{p.title}",
                                            onclick: move |_| if let Some(r) = reviewing.write().as_mut() { r.permissions[n].on = !r.permissions[n].on; } }
                                    }
                                }
                            }
                            for f in rv.fields.iter().filter(|f| rv.shows(f)) {
                                label { class: "fld", key: "{f.key}",
                                    span { "{f.label}" }
                                    input { class: "sinp", r#type: if f.secret { "password" } else { "text" }, placeholder: "{f.placeholder}", autocomplete: "off",
                                        value: "{review_form.read().get(&f.key).cloned().unwrap_or_default()}",
                                        oninput: { let k = f.key.clone(); move |e: FormEvent| { review_form.write().insert(k.clone(), e.value()); } } }
                                }
                            }
                        }
                        div { class: "acts",
                            button { class: "btn ghost", onclick: move |_| { reviewing.set(None); review_form.write().clear(); }, {t(en, "Cancelar")} }
                            button { class: "btn primary", disabled: !rv.ready(&review_form.read()),
                                onclick: { let rv = rv.clone(); move |_| {
                                    let arg = rv.arg(&review_form.peek());
                                    reviewing.set(None);
                                    review_form.write().clear();
                                    act.call((rv.then.clone(), arg));
                                } },
                                "{rv.ok}"
                            }
                        }
                    }
                }
            }
            if let Some(pk) = picking() {
                div { class: "veil", onclick: move |_| picking.set(None),
                    div { class: "dlg", role: "dialog", aria_modal: "true", onclick: move |e| e.stop_propagation(),
                        h2 { {t(en, &pk.title)} }
                        if pk.items.is_empty() { p { class: "note", {t(en, "Nada para escolher agora.")} } }
                        for it in pk.items.iter() {
                            div { class: "srow", key: "{it.id}",
                                div { class: "rt", b { "{it.title}" } if !it.desc.is_empty() { span { "{it.desc}" } } }
                                div { class: "rc",
                                    button { class: "btn ghost", onclick: { let (then, id) = (pk.then.clone(), it.id.clone()); move |_| { picking.set(None); act.call((then.clone(), json!({"id": id}))); } }, {t(en, "Escolher")} }
                                }
                            }
                        }
                        div { class: "acts", button { class: "btn ghost", onclick: move |_| picking.set(None), {t(en, "Fechar")} } }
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
    act: Callback<(String, Value)>,
    confirm: Signal<Option<(&'static str, &'static str)>>,
    asking: Signal<Option<(&'static str, Ask)>>,
) -> Element {
    let En(en) = use_context();
    rsx! {
        div { class: "scroll",
            span { class: "eyebrow", {t(en, "Configurações")} }
            h1 { {t(en, page.label)} }
            for (i, s) in page.sections.iter().enumerate() {
                section { class: "sec", key: "{i}", style: "animation-delay:{i * 40}ms",
                    h2 { {t(en, s.title)} }
                    for (j, it) in s.items.iter().enumerate() {
                        ItemView { key: "{j}", item: *it, values, link: link.clone(), act, confirm, asking }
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
    act: Callback<(String, Value)>,
    confirm: Signal<Option<(&'static str, &'static str)>>,
    mut asking: Signal<Option<(&'static str, Ask)>>,
) -> Element {
    let En(en) = use_context();
    match item {
        Item::Lede(text) => rsx! { p { class: "lede", {t(en, text)} } },
        Item::Check(text) => rsx! {
            div { class: "schk",
                svg { class: "sic", view_box: "0 0 16 16", path { d: "M3.500 8.500l3 3 6-7" } }
                span { {t(en, text)} }
            }
        },
        Item::Bars(k, empty) => {
            let (has, bars) = { let v = values.read(); (v.has(k), v.bars(k)) };
            if bars.is_empty() {
                let msg = t(en, if has { empty } else { "Ainda sem dados do Orion." });
                return rsx! { p { class: "lede", "{msg}" } };
            }
            rsx! {
                for (n, b) in bars.into_iter().enumerate() {
                    div { class: "bar-row", key: "{n}",
                        span { class: "bl", {t(en, &b.label)} }
                        div { class: if b.pct >= 100 { "meter full" } else if b.pct >= 80 { "meter hot" } else { "meter" }, i { style: "width:{b.pct}%" } }
                        span { class: "bd", "{b.detail}" }
                    }
                }
            }
        }
        Item::Status(k, empty) => {
            let (has, rows) = { let v = values.read(); (v.has(k), v.status(k)) };
            if rows.is_empty() {
                let msg = t(en, if has { empty } else { "Ainda sem dados do Orion." });
                return rsx! { p { class: "lede", "{msg}" } };
            }
            rsx! {
                for (n, r) in rows.into_iter().enumerate() {
                    div { class: "srow", key: "{n}",
                        div { class: "rt",
                            b { {t(en, &r.title)} }
                            if !r.desc.is_empty() { span { {t(en, &r.desc)} } }
                        }
                        div { class: "rc",
                            if !r.badge.is_empty() {
                                span { class: match r.tone { Tone::Ok => "badge ok", Tone::Warn => "badge warn", Tone::Plain => "badge" }, {t(en, &r.badge)} }
                            }
                        }
                    }
                }
            }
        }
        Item::Num(k, c) => {
            let n = values.read().text(k);
            if n.is_empty() {
                return rsx! {};
            }
            rsx! { div { class: "stat", b { "{n}" } span { {t(en, c)} } } }
        }
        Item::Toggles(k, action, empty) => {
            let (has, list) = { let v = values.read(); (v.has(k), v.toggles(k)) };
            if list.is_empty() {
                let msg = t(en, if has { empty } else { "Ainda sem dados do Orion." });
                return rsx! { p { class: "lede", "{msg}" } };
            }
            rsx! {
                for it in list.into_iter() {
                    div { class: "srow", key: "{it.id}",
                        div { class: "rt",
                            b { "{it.title}" }
                            if !it.desc.is_empty() { span { "{it.desc}" } }
                        }
                        div { class: "rc",
                            button { class: if it.on { "sw on" } else { "sw" }, role: "switch", aria_checked: "{it.on}", aria_label: "{it.title}",
                                onclick: { let id = it.id.clone(); let on = !it.on; move |_| { values.write().set_toggle(k, &id, on); act.call((action.to_string(), json!({"id": id, "on": on}))); } } }
                        }
                    }
                }
            }
        }
        Item::Adv(inner) => {
            if !values.read().on("sys.advanced", false) {
                return rsx! {};
            }
            rsx! { ItemView { item: *inner, values, link, act, confirm, asking } }
        }
        Item::Matrix(rows) => rsx! {
            // M3 adiada: sem o Telegram a matriz mostra só Windows e Som (crate::model::TELEGRAM_LIGADO)
            div { class: if crate::model::TELEGRAM_LIGADO { "matrix" } else { "matrix sem-tg" },
                div { class: "mh", span { {t(en, "Evento")} } span { "Windows" } span { {t(en, "Som")} } if crate::model::TELEGRAM_LIGADO { span { "Telegram" } } }
                for (label, cells) in rows.iter() {
                    div { class: "mr", key: "{label}",
                        span { class: "ml", {t(en, label)} }
                        for (n, c) in cells.iter().enumerate().take(if crate::model::TELEGRAM_LIGADO { 3 } else { 2 }) {
                            span { class: "mc", key: "{n}",
                                if let Some(k) = c {
                                    Switch { key_name: *k, label: format!("{}, {}", t(en, label), t(en, ["Windows", "Som", "Telegram"][n])), default: true, values, link: link.clone() }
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
                    b { {t(en, title)} }
                    if !desc.is_empty() { span { {t(en, desc)} } }
                }
                div { class: "rc",
                    match ctl {
                        Ctl::Switch(k, d) => rsx! { Switch { key_name: k, label: t(en, title).to_string(), default: d, values, link: link.clone(), asking: Some(asking) } },
                        Ctl::Seg(k, opts, d) => rsx! {
                            div { class: "seg", role: "radiogroup", aria_label: t(en, title),
                                for (i, o) in opts.iter().enumerate() {
                                    button {
                                        key: "{i}", role: "radio", aria_checked: values.read().pick(k, d) == i,
                                        class: if values.read().pick(k, d) == i { "on" } else { "" },
                                        onclick: { let link = link.clone(); move |_| { values.write().set(k, json!(i)); link.set(k, json!(i)); } },
                                        {t(en, o)}
                                    }
                                }
                            }
                        },
                        Ctl::Text(k, ph, secret) => rsx! {
                            // o principal recebe o texto ao sair do campo, não a cada tecla (instruções extras reconfiguram o núcleo)
                            input { class: "sinp", r#type: if secret { "password" } else { "text" }, placeholder: t(en, ph), aria_label: t(en, title), value: "{values.read().text(k)}",
                                oninput: move |e: FormEvent| values.write().set(k, json!(e.value())),
                                onchange: { let link = link.clone(); move |e: FormEvent| link.set(k, json!(e.value())) },
                                // Esc fecha as Configurações antes do campo perder o foco: manda o texto já, para não se perder
                                onkeydown: { let link = link.clone(); move |e: KeyboardEvent| if matches!(e.key(), Key::Escape | Key::Enter) { link.set(k, json!(values.peek().text(k))) } } }
                        },
                        Ctl::Btns(bs) => rsx! {
                            for (name, label, kind) in bs.iter() {
                                button {
                                    key: "{name}",
                                    class: if matches!(kind, Btn::Danger) { "btn ghost danger" } else { "btn ghost" },
                                    onclick: { let (name, label, kind) = (*name, *label, *kind); move |_| if matches!(kind, Btn::Danger) { confirm.set(Some((name, label))) } else if let Some(a) = model::ask(name) { asking.set(Some((name, a))) } else { act.call((name.to_string(), Value::Null)) } },
                                    {t(en, label)}
                                }
                            }
                        },
                        Ctl::Badge(text, tone) => rsx! {
                            span { class: match tone { Tone::Ok => "badge ok", Tone::Warn => "badge warn", Tone::Plain => "badge" }, {t(en, text)} }
                        },
                    }
                }
            }
        },
    }
}

/// `asking`: onde abrir o diálogo da senha quando ligar o interruptor pede confirmação (F02.17, `model::ask_on`);
/// o interruptor só fica ligado quando o principal devolve o valor novo.
#[component]
fn Switch(key_name: &'static str, label: String, default: bool, values: Signal<Values>, link: Link, #[props(default)] asking: Option<Signal<Option<(&'static str, Ask)>>>) -> Element {
    let on = values.read().on(key_name, default);
    rsx! {
        button { class: if on { "sw on" } else { "sw" }, role: "switch", aria_checked: "{on}", aria_label: "{label}",
            onclick: move |_| {
                if !on {
                    if let (Some(mut dlg), Some(pedido)) = (asking, model::ask_on(key_name)) {
                        dlg.set(Some(pedido));
                        return;
                    }
                }
                let n = values.write().flip(key_name, default);
                link.set(key_name, json!(n));
            } }
    }
}
