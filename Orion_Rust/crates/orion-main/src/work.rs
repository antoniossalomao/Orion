//! Aprovações, Projetos e Rotinas em Dioxus, fiéis às telas anteriores (iced `views/pages.rs`).
//! Dados vêm de `init.approvals|acts|projects_full|routines` (núcleo, fase 2) ou de exemplo na prévia.
//! Operações novas no protocolo: `aprovar {id,allow}`, `desfazer {id}`, `projeto_criar {…}`, `rotina_rodar {id}`,
//! `rotina_ativar {id,on}`, `rotinas_pasta` (abrir um projeto é local: conversa nova nele).
use crate::link::Link;
use crate::lista::{act, copy_text, failed, toast};
use crate::ui::Launch;
use dioxus::prelude::*;
use serde_json::{json, Value};

pub const CSS: &str = include_str!("../assets/work.css");

fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

// ---------- modelo (testável sem janela) ----------

/// Pendência de aprovação (conversa ou rotina).
#[derive(Clone, PartialEq, Debug)]
pub struct Approval {
    pub id: String,
    /// Cabeçalho: “Conversa · Projeto” ou “Rotina … · proposta”.
    pub head: String,
    pub time: String,
    pub text: String,
    /// “Executa no computador”, e o nome da ferramenta.
    pub scope: String,
    pub tool: String,
    pub fields: Vec<(String, String)>,
    /// Conversa de origem; vazio nas rotinas.
    pub conv: String,
    pub conv_title: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Act {
    pub id: String,
    pub when: String,
    pub text: String,
    /// `ok`, `warn` ou `err`.
    pub kind: String,
    pub label: String,
    pub undoable: bool,
    pub undone: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Project {
    pub n: String,
    pub d: String,
    pub repo: String,
    pub ci: bool,
    pub model: String,
    pub vault: bool,
    pub rot: u32,
    pub pastas: String,
    pub pend: String,
    pub up: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Routine {
    pub id: String,
    pub t: String,
    pub crit: bool,
    pub news: bool,
    pub d: String,
    pub on: bool,
    pub next: String,
    pub last: String,
    pub st: String,
    pub out: String,
    /// Sete últimas execuções: `o` ok, `f` falhou, `s` pulada.
    pub runs: String,
}

pub fn approvals_from(v: &Value) -> Vec<Approval> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| Approval {
                    id: s(x, "id"),
                    head: s(x, "head"),
                    time: s(x, "time"),
                    text: s(x, "text"),
                    scope: s(x, "scope"),
                    tool: s(x, "tool"),
                    fields: x["fields"].as_array().map(|f| f.iter().map(|p| (s(p, "k"), s(p, "v"))).collect()).unwrap_or_default(),
                    conv: s(x, "conv"),
                    conv_title: s(x, "conv_title"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn acts_from(v: &Value) -> Vec<Act> {
    v.as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .map(|(i, x)| Act {
                    id: x["id"].as_str().map(str::to_string).unwrap_or_else(|| format!("a{i}")),
                    when: s(x, "when"),
                    text: s(x, "text"),
                    kind: s(x, "kind"),
                    label: s(x, "label"),
                    undoable: x["undoable"].as_bool().unwrap_or(false),
                    undone: x["undone"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn projects_from(v: &Value) -> Vec<Project> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| Project {
                    n: s(x, "n"),
                    d: s(x, "d"),
                    repo: s(x, "repo"),
                    ci: x["ci"].as_bool().unwrap_or(false),
                    model: x["model"].as_str().unwrap_or("Auto").to_string(),
                    vault: x["vault"].as_bool().unwrap_or(false),
                    rot: x["rot"].as_u64().unwrap_or(0) as u32,
                    pastas: s(x, "pastas"),
                    pend: s(x, "pend"),
                    up: s(x, "up"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn routines_from(v: &Value) -> Vec<Routine> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| Routine {
                    id: s(x, "id"),
                    t: s(x, "t"),
                    crit: x["crit"].as_bool().unwrap_or(false),
                    news: x["news"].as_bool().unwrap_or(false),
                    d: s(x, "d"),
                    on: x["on"].as_bool().unwrap_or(true),
                    next: s(x, "next"),
                    last: s(x, "last"),
                    st: s(x, "st"),
                    out: s(x, "out"),
                    runs: s(x, "runs"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Nome do repositório para a etiqueta: o último trecho da URL (ou de `dono/repo`), sem `.git`.
pub fn repo_name(url: &str) -> String {
    let last = url.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or("");
    last.strip_suffix(".git").unwrap_or(last).to_string()
}

/// Filtro do histórico: 0 todas, 1 aguardando, 2 negadas ou com falha, 3 concluídas.
pub fn act_visible(filter: usize, kind: &str) -> bool {
    match filter {
        1 => kind == "warn",
        2 => kind == "err",
        3 => kind == "ok",
        _ => true,
    }
}

/// Projetos cujo nome ou descrição contém a busca (sem diferenciar maiúsculas).
pub fn filter_projects<'a>(list: &'a [Project], q: &str) -> Vec<&'a Project> {
    let q = q.trim().to_lowercase();
    list.iter().filter(|p| q.is_empty() || format!("{}{}", p.n, p.d).to_lowercase().contains(&q)).collect()
}

/// Divide o texto em trechos comuns e trechos `entre crases` (código).
pub fn code_spans(text: &str) -> Vec<(bool, String)> {
    text.split('`').enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, p)| (i % 2 == 1, p.to_string())).collect()
}

/// Linha de metadados da rotina: descrição · próxima · última.
pub fn routine_line(r: &Routine, en: bool) -> String {
    let mut parts: Vec<String> = vec![];
    if !r.d.is_empty() {
        parts.push(r.d.clone());
    }
    if !r.on {
        parts.push(tr(en, "pausada", "paused").into());
    } else if !r.next.is_empty() {
        parts.push(format!("{} {}", tr(en, "próxima", "next"), r.next));
    }
    if !r.last.is_empty() {
        parts.push(format!("{} {}", tr(en, "última", "last"), r.last));
    }
    parts.join(" · ")
}

/// Resultado de "Rodar agora": estado da linha e o motivo a mostrar (vazio quando deu certo).
fn run_result(r: &Result<Value, String>) -> (&'static str, String) {
    match r {
        Err(e) => ("falhou", e.clone()),
        Ok(v) => {
            let st = match v["status"].as_str().unwrap_or("concluida") {
                "concluida" => "ok",
                "aguardando_aprovacao" => "aguardando",
                "recusada" => "recusada",
                "nao_concedida" => "desligada",
                _ => "falhou",
            };
            (st, if st == "ok" { String::new() } else { s(v, "motivo") })
        }
    }
}

/// Estado da rotina em palavras.
fn routine_state(en: bool, st: &str) -> String {
    let (pt, english) = match st {
        "ok" => ("ok", "ok"),
        "falhou" => ("falhou", "failed"),
        "invalida" => ("arquivo inválido", "invalid file"),
        "rodando" => ("rodando", "running"),
        "aguardando" => ("aguardando aprovação", "waiting for approval"),
        "recusada" => ("recusada", "denied"),
        "desligada" => ("desligada", "off"),
        "pulada" => ("pulada", "skipped"),
        _ => return st.to_string(),
    };
    tr(en, pt, english).to_string()
}

fn sample_approvals() -> Value {
    json!([
        {"id":"ap-1","head":"Orion RAM otimização · Orion","time":"09:12","text":"Aplicar as três mudanças na branch `claude/funny-hamilton-jb1svh` e rodar `cargo test`. Escreve 3 arquivos no projeto Orion.",
         "scope":"Executa no computador","tool":"executar_comando","fields":[{"k":"cmd","v":"cargo test"},{"k":"pasta","v":"~/Projetos/Orion"}],"conv":"c1","conv_title":"Orion RAM otimização"},
        {"id":"ap-2","head":"Plano rodada 2 · Orion","time":"07:58","text":"Enviar `claude/quirky-dijkstra-65d6gq` para o origin e abrir o PR. É uma escrita fora deste computador.",
         "scope":"Executa no computador","tool":"executar_comando","fields":[{"k":"cmd","v":"git push origin claude/quirky-dijkstra-65d6gq"},{"k":"pasta","v":"~/Projetos/Orion"}],"conv":"c2","conv_title":"Plano rodada 2"},
        {"id":"rot-downloads","head":"Rotina “Organizar Downloads” · proposta","time":"sábado","text":"Mover 38 arquivos de `Downloads` para `Downloads\\2026-10`. Nada é apagado.","scope":"","tool":"","fields":[]}
    ])
}

fn sample_acts() -> Value {
    json!([
        {"id":"a1","when":"09:13","text":"Nota gravada no vault + commit a3f9c12","kind":"ok","label":"automático","undoable":true},
        {"id":"a2","when":"09:12","text":"Leitura de src/memory/index.rs","kind":"ok","label":"concluído"},
        {"id":"a3","when":"09:12","text":"Aplicar mudanças em 3 arquivos","kind":"warn","label":"aguardando"},
        {"id":"a4","when":"08:00","text":"Rotina “Revisar PRs do Orion”: GitHub fora do ar","kind":"err","label":"falhou"},
        {"id":"a5","when":"07:58","text":"Envio da branch para o origin","kind":"warn","label":"aguardando"},
        {"id":"a6","when":"ontem, 23:59","text":"Resumo diário em Memória/Diário/2026-10-14.md","kind":"ok","label":"automático","undoable":true},
        {"id":"a7","when":"ontem, 11:47","text":"Apagar rascunhos em Downloads/tmp","kind":"err","label":"negada"}
    ])
}

fn sample_projects() -> Value {
    json!([
        {"n":"Orion","d":"Assistente local em Rust. Fase 6: front e voz.","repo":"antoniossalomao/Orion","ci":true,"model":"Claude Sonnet","rot":1,"pastas":"C:\\Projetos\\Orion","pend":"3 pendências","up":"há 2 h"},
        {"n":"Vault","d":"Segundo cérebro, estrutura PARA","repo":"antoniossalomao/vault","ci":true,"model":"Gemini Flash","rot":2,"pastas":"C:\\Users\\Antonio\\Vault","pend":"1 PR aberto","up":"ontem"},
        {"n":"Lyra","d":"Avaliação de RAG com o vault como base.","model":"Auto","pend":"pausado","up":"set."},
        {"n":"Nortis","d":"Backup e restauração antes de trocar de PC.","model":"Auto","pastas":"D:\\Backup","pend":"concluído","up":"ago."}
    ])
}

fn sample_routines() -> Value {
    json!([
        {"id":"r1","t":"Briefing da manhã","crit":true,"d":"Dias úteis, 08:45","on":true,"next":"amanhã, 08:45","last":"hoje, 08:45","st":"ok","out":"Conversa · Telegram","runs":"oooosoo"},
        {"id":"r2","t":"Backup do vault","crit":true,"d":"Todo dia, 14:00","on":true,"next":"hoje, 14:00","last":"ontem, 14:00","st":"ok","out":"Conversa · nota no vault","runs":"ooooooo"},
        {"id":"r3","t":"Revisar PRs do Orion","d":"A cada 4 horas · projeto Orion","on":true,"next":"hoje, 12:00","last":"hoje, 08:00","st":"falhou","out":"Conversa · Telegram","runs":"ooofooo"},
        {"id":"r4","t":"Resumo diário das conversas","d":"Todo dia, 23:59","on":true,"next":"hoje, 23:59","last":"ontem, 23:59","st":"ok","out":"Nota em Memória/Diário","runs":"ooooooo"},
        {"id":"r5","t":"Organizar Downloads","d":"Sábado, 10:00 · pede aprovação","on":false,"last":"sábado passado","st":"pulada","out":"Conversa","runs":"sssssss"}
    ])
}

fn pick(init: &Value, key: &str, sample: fn() -> Value) -> Value {
    match init.get(key) {
        Some(v) if v.is_array() => v.clone(),
        _ => sample(),
    }
}

// ---------- ícones ----------

fn wk_icon(name: &str) -> Element {
    let inner = match name {
        "search" => "<circle cx='11' cy='11' r='6'/><path d='M20 20l-4.2-4.2'/>",
        "branch" => "<circle cx='6' cy='5' r='2'/><circle cx='6' cy='19' r='2'/><circle cx='18' cy='8' r='2'/><path d='M6 7v10M18 10c0 4-6 3-12 7'/>",
        "cpu" => "<rect x='7' y='7' width='10' height='10' rx='2'/><path d='M10 3v3M14 3v3M10 18v3M14 18v3M3 10h3M3 14h3M18 10h3M18 14h3'/>",
        "clock" => "<circle cx='12' cy='12' r='8'/><path d='M12 8v4l3 2'/>",
        "folder" => "<path d='M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z'/>",
        "file" => "<path d='M7 3h7l4 4v14H7z'/><path d='M14 3v4h4'/>",
        "cloud" => "<path d='M7 18a4 4 0 01-.5-7.97A5.5 5.5 0 0117 8.5 4.8 4.8 0 0117 18z'/>",
        "play" => "<path d='M8 5l11 7-11 7z'/>",
        "send" => "<path d='M20 4L10 14M20 4l-6 16-4-6-6-4z'/>",
        "undo" => "<path d='M9 14L4 9l5-5M4 9h10a6 6 0 010 12h-3'/>",
        _ => "",
    };
    let svg = format!("<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'>{inner}</svg>");
    rsx! { span { class: "wk-gi", dangerous_inner_html: svg } }
}

#[component]
fn Code(text: String) -> Element {
    rsx! { for (i, (code, t)) in code_spans(&text).into_iter().enumerate() {
        if code { code { key: "{i}", "{t}" } } else { span { key: "{i}", "{t}" } }
    } }
}

#[component]
fn Chip(icon: &'static str, label: String, tone: &'static str) -> Element {
    rsx! { span { class: "wk-chip {tone}", {wk_icon(icon)} "{label}" } }
}

// ---------- Aprovações ----------

/// Lista atual de pendências e histórico do núcleo.
async fn reload(link: Link, mut pending: Signal<Vec<Approval>>, mut acts: Signal<Vec<Act>>, mut err: Signal<Option<String>>) {
    let r = link.call("aprovacoes", Value::Null).await;
    // a página pode ter fechado enquanto o núcleo respondia
    let (Ok(mut p), Ok(mut a), Ok(mut e)) = (pending.try_write(), acts.try_write(), err.try_write()) else { return };
    match r {
        Ok(v) => {
            *p = approvals_from(&v["approvals"]);
            *a = acts_from(&v["acts"]);
            *e = None;
        }
        Err(m) => *e = Some(m),
    }
}

/// Texto da etiqueta do histórico no idioma da janela (o núcleo manda em português).
fn act_label(en: bool, label: &str) -> String {
    let t = match label {
        "aprovada" => "approved",
        "negada" => "denied",
        "aguardando" => "waiting",
        "falhou" => "failed",
        "concluído" | "concluída" => "done",
        "automático" | "automática" => "automatic",
        "desfeito" => "undone",
        "ponto de restauração" => "restore point",
        "restaurado" => "restored",
        "restaurado em parte" => "partly restored",
        "em andamento" => "in progress",
        _ => return label.to_string(),
    };
    tr(en, label, t).to_string()
}

#[component]
pub fn Approvals(link: Link, en: bool, on_open_conv: EventHandler<(String, String)>) -> Element {
    let launch = use_context::<Launch>();
    let load_err = use_signal(|| None::<String>);
    let mut pending = use_signal(|| approvals_from(&pick(&launch.init, "approvals", sample_approvals)));
    let mut acts = use_signal(|| acts_from(&pick(&launch.init, "acts", sample_acts)));
    // o `init` só traz as listas de quem já tinha entrado ao abrir a janela: a página pede as atuais ao abrir
    use_future({
        let link = link.clone();
        move || {
            let link = link.clone();
            async move {
                if link.is_preview() {
                    return;
                }
                reload(link, pending, acts, load_err).await;
            }
        }
    });
    let mut filter = use_signal(|| 0usize);
    let list = pending.read().clone();
    let shown: Vec<Act> = acts.read().iter().filter(|a| act_visible(*filter.read(), &a.kind)).cloned().collect();
    let tabs = [tr(en, "Todas", "All"), tr(en, "Aguardando", "Waiting"), tr(en, "Negadas ou com falha", "Denied or failed"), tr(en, "Concluídas", "Done")];
    let decide = {
        let link = link.clone();
        move |id: String, allow: bool| {
            let link = link.clone();
            let pos = pending.read().iter().position(|a| a.id == id);
            if let Some(i) = pos {
                let a = pending.write().remove(i);
                let (label, kind) = if allow { (tr(en, "aprovada", "approved"), "ok") } else { (tr(en, "negada", "denied"), "err") };
                acts.write().insert(0, Act { id: format!("n-{}", a.id), when: tr(en, "agora", "now").into(), text: a.text.replace('`', ""), kind: kind.into(), label: label.into(), undoable: false, undone: false });
            }
            let l = link.clone();
            link.act("aprovar", json!({"id":id,"allow":allow}), move |r| {
                if let Err(e) = r {
                    toast(e);
                }
                // recusado ou feito, o que vale é a lista do núcleo
                if !l.is_preview() {
                    dioxus::core::spawn_forever(reload(l, pending, acts, load_err));
                }
            });
        }
    };
    rsx! {
        div { class: "wk",
            div { class: "wk-col",
                h1 { class: "wk-h1", {tr(en, "Aprovações", "Approvals")} }
                p { class: "wk-sub", {tr(en, "Pendências de conversas e rotinas, e o histórico do que o Orion fez fora do chat", "Pending items from chats and routines, and a history of what Orion did outside the chat")} }
                h3 { class: "wk-h3 first", {format!("{} · {}", tr(en, "Aguardando você", "Waiting for you"), list.len())} }
                if let Some(e) = load_err.read().as_ref() {
                    {failed(en, e)}
                } else if list.is_empty() {
                    p { class: "wk-none", {tr(en, "Nada esperando você", "Nothing waiting for you")} }
                }
                div { class: "wk-cards",
                    for a in list {
                        {
                            let (id_a, id_n) = (a.id.clone(), a.id.clone());
                            let (cid, ctitle) = (a.conv.clone(), a.conv_title.clone());
                            let (mut da, mut dn) = (decide.clone(), decide.clone());
                            rsx! {
                                div { class: "wk-card", key: "{a.id}",
                                    div { class: "wk-qh", span { class: "wk-dot" } span { class: "wk-mute", "{a.head}" } span { class: "wk-grow" } span { class: "wk-mute", "{a.time}" } }
                                    p { class: "wk-qtext", Code { text: a.text.clone() } }
                                    if !a.scope.is_empty() { p { class: "wk-qscope", "{a.scope}" if !a.tool.is_empty() { span { " · " } span { class: "wk-mono", "{a.tool}" } } } }
                                    if !a.fields.is_empty() {
                                        div { class: "wk-fields", for (k, v) in a.fields.iter() { p { key: "{k}", span { class: "wk-mute wk-mono", "{k}: " } span { class: "wk-mono", "{v}" } } } }
                                    }
                                    div { class: "wk-acts",
                                        button { class: "wk-btn wk-primary", onclick: move |_| da(id_a.clone(), true), {tr(en, "Aprovar", "Approve")} }
                                        button { class: "wk-btn", onclick: move |_| dn(id_n.clone(), false), {tr(en, "Negar", "Deny")} }
                                        if !cid.is_empty() { button { class: "wk-btn wk-ghost", onclick: move |_| on_open_conv.call((cid.clone(), ctitle.clone())), {tr(en, "Abrir conversa", "Open chat")} } }
                                    }
                                }
                            }
                        }
                    }
                }
                // M3 adiada: a linha do Telegram só aparece com ele ligado (orion_ui::TELEGRAM_LIGADO)
                if orion_ui::TELEGRAM_LIGADO {
                    p { class: "wk-tg", {wk_icon("send")} {tr(en, "As mesmas pendências chegam no Telegram, com botões, só para o seu ID", "The same items arrive on Telegram, with buttons, only for your ID")} }
                }
                h3 { class: "wk-h3", {tr(en, "Histórico de atividade", "Activity history")} }
                div { class: "wk-seg", for (i, t) in tabs.iter().enumerate() { button { key: "{i}", class: if *filter.read() == i { "on" } else { "" }, onclick: move |_| filter.set(i), "{t}" } } }
                if shown.is_empty() {
                    p { class: "wk-none", {tr(en, "Nada neste filtro", "Nothing in this filter")} }
                } else {
                    div { class: "wk-list",
                        for a in shown {
                            {
                                let id = a.id.clone();
                                let link = link.clone();
                                let tone = match a.kind.as_str() { "ok" => "ok", "warn" => "warn", _ => "err" };
                                let plain = a.undone || a.label == "revert";
                                rsx! {
                                    div { class: "wk-li", key: "{a.id}",
                                        div { class: "wk-lm", p { class: "wk-lt", "{a.text}" } p { class: "wk-ld", "{a.when}" } }
                                        div { class: "wk-lr",
                                            span { class: if plain { "wk-chip" } else { "wk-chip {tone}" }, {act_label(en, &a.label)} }
                                            if a.undoable && !a.undone {
                                                button { class: "wk-btn wk-ghost sm", onclick: move |_| {
                                                    // F04.14: `c-…` é um ponto de restauração; volta tudo o que a tarefa mudou
                                                    let ponto = id.starts_with("c-");
                                                    for x in acts.write().iter_mut() { if x.id == id { x.undone = true; x.label = if ponto { "restaurado" } else { "desfeito" }.into(); } }
                                                    let (l, id) = (link.clone(), id.clone());
                                                    spawn(async move {
                                                        // o núcleo recusa quando o arquivo mudou depois: a linha volta e mostra o motivo
                                                        match l.call("desfazer", json!({"id":id})).await {
                                                            Err(e) => for x in acts.write().iter_mut() { if x.id == id { x.undone = false; x.kind = "err".into(); x.label = e.chars().take(80).collect(); } },
                                                            // restaurou só parte: o que mudou depois da tarefa ficou como estava
                                                            Ok(v) if v["parcial"].as_bool().unwrap_or(false) => for x in acts.write().iter_mut() { if x.id == id { x.kind = "warn".into(); x.label = "restaurado em parte".into(); } },
                                                            Ok(_) => {}
                                                        }
                                                    });
                                                }, {wk_icon("undo")} {if a.id.starts_with("c-") { tr(en, "Restaurar", "Restore") } else { tr(en, "Desfazer", "Undo") }} }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------- Projetos ----------

#[component]
pub fn Projects(link: Link, en: bool, on_open: EventHandler<String>) -> Element {
    let launch = use_context::<Launch>();
    let mut load_err = use_signal(|| None::<String>);
    let mut items = use_signal(|| projects_from(&pick(&launch.init, "projects_full", sample_projects)));
    use_future({
        let link = link.clone();
        move || {
            let link = link.clone();
            async move {
                if link.is_preview() {
                    return;
                }
                match link.call("projetos_cheio", Value::Null).await {
                    Ok(v) => items.set(projects_from(&v)),
                    Err(e) => load_err.set(Some(e)),
                }
            }
        }
    });
    let mut q = use_signal(String::new);
    let mut form = use_signal(|| false);
    let (mut name, mut instr, mut root, mut git) = (use_signal(String::new), use_signal(String::new), use_signal(String::new), use_signal(String::new));
    let mut busy = use_signal(|| false);
    let mut err = use_signal(String::new);
    let all = items.read().clone();
    let shown: Vec<Project> = filter_projects(&all, &q.read()).into_iter().cloned().collect();
    let create = {
        let link = link.clone();
        move |_| {
            let n = name.read().trim().to_string();
            if n.is_empty() {
                err.set(tr(en, "Dê um nome ao projeto.", "Give the project a name.").into());
                return;
            }
            busy.set(true);
            err.set(String::new());
            let link = link.clone();
            let arg = json!({"name":n,"instructions":instr.read().clone(),"root":root.read().clone(),"git_url":git.read().clone()});
            spawn(async move {
                match link.call("projeto_criar", arg).await {
                    Ok(_) => {
                        items.write().insert(0, Project { n: name.read().trim().to_string(), d: instr.read().clone(), repo: String::new(), ci: false, model: "Auto".into(), vault: true, rot: 0, pastas: root.read().clone(), pend: String::new(), up: tr(en, "agora", "now").into() });
                        for sg in [&mut name, &mut instr, &mut root, &mut git] { sg.set(String::new()); }
                        form.set(false);
                    }
                    Err(e) => err.set(e),
                }
                busy.set(false);
            });
        }
    };
    rsx! {
        div { class: "wk",
            div { class: "wk-col",
                div { class: "wk-head",
                    div { h1 { class: "wk-h1", {tr(en, "Projetos", "Projects")} } p { class: "wk-sub", {tr(en, "Conversas, instruções e pasta local de cada projeto", "Chats, instructions and local folder of each project")} } }
                    button { class: "wk-btn wk-primary", disabled: *form.read(), onclick: move |_| form.set(true), {tr(en, "Novo projeto", "New project")} }
                }
                if *form.read() {
                    div { class: "wk-form",
                        h3 { {tr(en, "Novo projeto", "New project")} }
                        input { class: "wk-inp", placeholder: tr(en, "Nome do projeto", "Project name"), value: "{name}", disabled: *busy.read(), oninput: move |e| name.set(e.value()) }
                        input { class: "wk-inp", placeholder: tr(en, "Instruções (opcional)", "Instructions (optional)"), value: "{instr}", disabled: *busy.read(), oninput: move |e| instr.set(e.value()) }
                        input { class: "wk-inp", placeholder: tr(en, "Pasta local existente (opcional)", "Existing local folder (optional)"), value: "{root}", disabled: *busy.read(), oninput: move |e| root.set(e.value()) }
                        input { class: "wk-inp", placeholder: tr(en, "Ou URL de um repositório público do GitHub (opcional)", "Or a public GitHub repository URL (optional)"), value: "{git}", disabled: *busy.read(), oninput: move |e| git.set(e.value()) }
                        p { class: "wk-mute small", {tr(en, "Cria o projeto com memória isolada e uma nota no vault. Use uma pasta existente ou a URL de um repositório público do GitHub, que será clonado.", "Creates the project with isolated memory and a vault note. Use an existing folder or a public GitHub repository URL, which will be cloned.")} }
                        if !err.read().is_empty() { p { class: "wk-bad", "{err}" } }
                        div { class: "wk-acts",
                            button { class: "wk-btn wk-primary", disabled: *busy.read(), onclick: create, {if *busy.read() { tr(en, "Criando…", "Creating…") } else { tr(en, "Criar projeto", "Create project") }} }
                            button { class: "wk-btn wk-plain", disabled: *busy.read(), onclick: move |_| { form.set(false); err.set(String::new()); }, {tr(en, "Cancelar", "Cancel")} }
                        }
                    }
                }
                label { class: "wk-search", {wk_icon("search")} input { placeholder: tr(en, "Buscar projetos", "Search projects"), value: "{q}", oninput: move |e| q.set(e.value()) } }
                if let Some(e) = load_err.read().as_ref() {
                    {failed(en, e)}
                } else if all.is_empty() {
                    p { class: "wk-none", {tr(en, "Nenhum projeto ainda. Crie um para juntar conversas, instruções e pasta.", "No projects yet. Create one to group chats, instructions and a folder.")} }
                } else if shown.is_empty() {
                    p { class: "wk-none", {tr(en, "Nenhum projeto encontrado", "No projects found")} }
                }
                div { class: "wk-grid",
                    for p in shown {
                        {
                            let n = p.n.clone();
                            let repo_name = repo_name(&p.repo);
                            let repo_tone: &'static str = if p.ci { "ok" } else { "" };
                            let rot_label = format!("{} {}", p.rot, match (en, p.rot > 1) { (true, true) => "routines", (true, false) => "routine", (false, true) => "rotinas", (false, false) => "rotina" });
                            let vault_label = tr(en, "Nota no vault", "Vault note").to_string();
                            rsx! {
                                button { class: "wk-proj", key: "{p.n}", onclick: move |_| on_open.call(n.clone()),
                                    b { "{p.n}" }
                                    span { class: "wk-pd", "{p.d}" }
                                    div { class: "wk-tags",
                                        if !p.repo.is_empty() { Chip { icon: "branch", label: repo_name.clone(), tone: repo_tone } }
                                        Chip { icon: "cpu", label: p.model.clone(), tone: "" }
                                        if p.vault { Chip { icon: "file", label: vault_label.clone(), tone: "ok" } }
                                        if p.rot > 0 { Chip { icon: "clock", label: rot_label.clone(), tone: "" } }
                                        if !p.pastas.is_empty() { Chip { icon: "folder", label: p.pastas.clone(), tone: "" } }
                                    }
                                    span { class: "wk-grow" }
                                    div { class: "wk-pf", span { "{p.pend}" } if !p.up.is_empty() { span { {format!("{} {}", tr(en, "Atualizado", "Updated"), p.up)} } } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------- Rotinas ----------

#[component]
pub fn Routines(link: Link, en: bool) -> Element {
    let launch = use_context::<Launch>();
    let mut load_err = use_signal(|| None::<String>);
    let mut items = use_signal(|| routines_from(&pick(&launch.init, "routines", sample_routines)));
    use_future({
        let link = link.clone();
        move || {
            let link = link.clone();
            async move {
                if link.is_preview() {
                    return;
                }
                match link.call("rotinas", Value::Null).await {
                    Ok(v) => items.set(routines_from(&v)),
                    Err(e) => load_err.set(Some(e)),
                }
            }
        }
    });
    let list = items.read().clone();
    let exemplo = "descricao: Briefing da manhã\ngatilhos:\n  - {tipo: horario, valor: \"08:45\"}\npassos:\n  - briefing: true\n";
    let open_folder = {
        let link = link.clone();
        move |_| {
            link.act("rotinas_pasta", Value::Null, |r| {
                if let Err(e) = r {
                    toast(e);
                }
            });
        }
    };
    rsx! {
        div { class: "wk",
            div { class: "wk-col",
                div { class: "wk-head",
                    div { h1 { class: "wk-h1", {tr(en, "Rotinas", "Routines")} }
                        p { class: "wk-sub", {tr(en, "Cada rotina é um arquivo seu na pasta de rotinas; ela só roda depois que você liga aqui.", "Each routine is a file of yours in the routines folder; it only runs after you turn it on here.")} } }
                    button { class: "wk-btn wk-primary", onclick: open_folder, {wk_icon("folder")} {tr(en, "Abrir pasta das rotinas", "Open routines folder")} }
                }
                if let Some(e) = load_err.read().as_ref() {
                    {failed(en, e)}
                } else if list.is_empty() {
                    div { class: "wk-none wk-ex",
                        p { {tr(en, "Nenhuma rotina ainda. Salve um arquivo como briefing.yaml na pasta e volte aqui para ligar.", "No routines yet. Save a file such as briefing.yaml in the folder, then come back to turn it on.")} }
                        pre { "{exemplo}" }
                        button { class: "wk-btn", onclick: move |_| { copy_text(exemplo); toast(tr(en, "Exemplo copiado", "Example copied")); }, {tr(en, "Copiar exemplo", "Copy example")} }
                    }
                }
                div { class: "wk-list top",
                    for r in list {
                        {
                            let (id_run, id_sw) = (r.id.clone(), r.id.clone());
                            let (l_run, l_sw) = (link.clone(), link.clone());
                            let tone = match r.st.as_str() { "ok" | "concedida" => "ok", "falhou" | "invalida" | "recusada" => "err", "aguardando" => "warn", _ => "" };
                            let st = routine_state(en, &r.st);
                            let invalid = r.st == "invalida";
                            let line = routine_line(&r, en);
                            let on = r.on;
                            rsx! {
                                div { class: "wk-li", key: "{r.id}",
                                    div { class: "wk-lm",
                                        p { class: "wk-lt", "{r.t}"
                                            if r.news { span { class: "wk-chip ok", {tr(en, "resultado novo", "new result")} } }
                                            if r.crit { Chip { icon: "cloud", label: tr(en, "nuvem se desligado", "cloud if off").to_string(), tone: "info" } } }
                                        p { class: "wk-ld", "{line} " if !st.is_empty() { span { class: "wk-chip {tone}", "{st}" } } }
                                        if !r.out.is_empty() { p { class: "wk-ld", {format!("{}: {}", tr(en, "Saída", "Output"), r.out)} } }
                                    }
                                    div { class: "wk-lr",
                                        div { class: "wk-runs", for (i, c) in r.runs.chars().enumerate() { i { key: "{i}", class: match c { 'f' => "f", 's' => "s", _ => "" } } } }
                                        button { class: "wk-btn", disabled: invalid || r.st == "rodando", onclick: move |_| {
                                            let id = id_run.clone();
                                            for x in items.write().iter_mut() { if x.id == id { x.st = "rodando".into(); } }
                                            l_run.act("rotina_rodar", json!({"id":id.clone()}), move |res| {
                                                let (st, why) = run_result(&res);
                                                if !why.is_empty() { toast(why); }
                                                if let Ok(mut l) = items.try_write() {
                                                    for x in l.iter_mut().filter(|x| x.id == id) { x.st = st.into(); x.last = tr(en, "agora", "now").into(); }
                                                }
                                            });
                                        }, {wk_icon("play")} {tr(en, "Rodar agora", "Run now")} }
                                        button { class: if on { "wk-sw on" } else { "wk-sw" }, role: "switch", aria_checked: "{on}", aria_label: "{r.t}", disabled: invalid && !on, onclick: move |_| {
                                            let id = id_sw.clone();
                                            let mut set = move |v: bool| if let Ok(mut l) = items.try_write() { for x in l.iter_mut().filter(|x| x.id == id) { x.on = v; } };
                                            set(!on);
                                            act(&l_sw, "rotina_ativar", json!({"id":id_sw,"on":!on}), move || set(on));
                                        } }
                                    }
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

    #[test]
    fn filtro_do_historico() {
        assert!(act_visible(0, "err") && act_visible(0, "ok"));
        assert!(act_visible(1, "warn") && !act_visible(1, "ok"));
        assert!(act_visible(2, "err") && !act_visible(2, "warn"));
        assert!(act_visible(3, "ok") && !act_visible(3, "err"));
    }

    #[test]
    fn busca_de_projetos_ignora_caixa() {
        let l = projects_from(&sample_projects());
        assert_eq!(filter_projects(&l, "").len(), 4);
        assert_eq!(filter_projects(&l, " RAG ").len(), 1);
        assert_eq!(filter_projects(&l, "zzz").len(), 0);
    }

    #[test]
    fn crases_viram_codigo() {
        let v = code_spans("rodar `cargo test`.");
        assert_eq!(v, vec![(false, "rodar ".into()), (true, "cargo test".into()), (false, ".".into())]);
    }

    #[test]
    fn repositorio_pelo_fim_da_url() {
        assert_eq!(repo_name("https://github.com/acme/app.git"), "app");
        assert_eq!(repo_name("acme/app"), "app");
        assert_eq!(repo_name(""), "");
    }

    #[test]
    fn rodar_agora_conta_o_que_houve() {
        assert_eq!(run_result(&Ok(json!({"status":"concluida","motivo":""}))), ("ok", String::new()));
        assert_eq!(run_result(&Ok(json!({"status":"falhou","motivo":"x"}))), ("falhou", "x".into()));
        assert_eq!(run_result(&Ok(json!({"status":"nao_concedida","motivo":"m"}))).0, "desligada");
        assert_eq!(run_result(&Err("fora".into())), ("falhou", "fora".into()));
    }

    #[test]
    fn linha_da_rotina() {
        let l = routines_from(&sample_routines());
        assert_eq!(routine_line(&l[0], false), "Dias úteis, 08:45 · próxima amanhã, 08:45 · última hoje, 08:45");
        assert_eq!(routine_line(&l[4], false), "Sábado, 10:00 · pede aprovação · pausada · última sábado passado");
    }

    #[test]
    fn amostras_trazem_tres_pendencias() {
        assert_eq!(approvals_from(&sample_approvals()).len(), 3);
        assert_eq!(acts_from(&sample_acts()).len(), 7);
    }
}
