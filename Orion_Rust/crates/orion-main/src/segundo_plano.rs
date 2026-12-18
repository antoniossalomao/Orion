//! Página "Segundo plano" (Nuvem): missões do Maestro e tarefas longas na nuvem, como na versão em iced.
//!
//! Operações com o núcleo: `nuvem_listar` → `{tarefas:[{svc,t,proj,running,at,link}], missoes:[{id,pedido,estado,
//! resumo,erro,resultado,subtarefas:[{titulo,agente,agente_usado,esforco,estado,saida}]}], itens:[{t,svc,url,estado}]}`;
//! avisos `nuvem_cancelar {i}`, `maestro_aprovar {id}`, `maestro_cancelar {id}`, `maestro_apagar {id}`,
//! `nuvem_trazer {i}`, `nuvem_descartar {i}`, `nuvem_nova`.
use crate::link::Link;
use crate::lista::{ic, load, s, spin, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

#[derive(Clone, PartialEq)]
struct Tarefa {
    svc: String,
    t: String,
    /// Projeto, ou `na_fila` / `falhou` / `erro`.
    proj: String,
    running: bool,
    at: String,
    link: String,
}

#[derive(Clone, PartialEq)]
struct Etapa {
    titulo: String,
    quem: String,
    esforco: String,
    estado: String,
    saida: String,
}

#[derive(Clone, PartialEq)]
struct Missao {
    id: String,
    pedido: String,
    estado: String,
    resumo: String,
    erro: String,
    resultado: String,
    etapas: Vec<Etapa>,
}

#[derive(Clone, PartialEq)]
struct Item {
    t: String,
    svc: String,
    url: String,
    estado: String,
}

/// Exemplo da prévia: as mesmas linhas dos prints do iced.
pub fn sample() -> Value {
    json!({
        "tarefas":[
            {"svc":"Claude","t":"Portar o gateway de provedores para Rust","proj":"Orion","running":true,"at":"há 12 min","link":"claude.ai/code · sessão"},
            {"svc":"Codex","t":"Testes do crate orion-ai","proj":"Orion","running":false,"at":"há 1 h","link":"PR #31"},
            {"svc":"Claude","t":"Briefing (PC desligado no sábado)","proj":"Rotina","running":false,"at":"sábado, 08:45","link":"rotina na nuvem"}],
        "missoes":[
            {"id":"m1","pedido":"Pesquisar caches de resposta para o gateway e propor a implementação em Rust","estado":"rodando","resumo":"Pesquisa, proposta de código e revisão",
             "subtarefas":[
                {"titulo":"Pesquisar estratégias de cache","agente":"orion","esforco":"baixo","estado":"ok","agente_usado":"orion"},
                {"titulo":"Propor o módulo de cache","agente":"codex","esforco":"alto","estado":"rodando"},
                {"titulo":"Revisar a proposta","agente":"claude","esforco":"medio","estado":"pendente"}]},
            {"id":"m2","pedido":"Revisar a segurança das rotas novas do servidor","estado":"aguarda_aprovacao","resumo":"Duas revisões independentes e um resumo",
             "subtarefas":[{"estado":"pendente"},{"estado":"pendente"}]}],
        "itens":[]
    })
}

fn tarefas_de(v: &Value) -> Vec<Tarefa> {
    v["tarefas"].as_array().map(|a| a.iter().map(|c| Tarefa { svc: s(c, "svc"), t: s(c, "t"), proj: s(c, "proj"), running: c["running"].as_bool().unwrap_or(false), at: s(c, "at"), link: s(c, "link") }).collect()).unwrap_or_default()
}

fn missoes_de(v: &Value) -> Vec<Missao> {
    v["missoes"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|m| Missao {
                    id: s(m, "id"),
                    pedido: s(m, "pedido"),
                    estado: s(m, "estado"),
                    resumo: s(m, "resumo"),
                    erro: s(m, "erro"),
                    resultado: s(m, "resultado"),
                    etapas: m["subtarefas"]
                        .as_array()
                        .map(|x| {
                            x.iter()
                                .map(|e| {
                                    let usado = s(e, "agente_usado");
                                    Etapa { titulo: s(e, "titulo"), quem: if usado.is_empty() { s(e, "agente") } else { usado }, esforco: s(e, "esforco"), estado: s(e, "estado"), saida: s(e, "saida") }
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn itens_de(v: &Value) -> Vec<Item> {
    v["itens"].as_array().map(|a| a.iter().map(|c| Item { t: s(c, "t"), svc: s(c, "svc"), url: s(c, "url"), estado: s(c, "estado") }).collect()).unwrap_or_default()
}

/// Rótulo e classe de cor de uma missão ou etapa. Cor só no que pede atenção.
fn status(en: bool, estado: &str) -> (&'static str, &'static str) {
    let t = |pt: &'static str, e: &'static str| if en { e } else { pt };
    match estado {
        "planejando" => (t("planejando", "planning"), "acc"),
        "aguarda_aprovacao" => (t("aguarda aprovação", "needs approval"), "warn"),
        "rodando" => (t("rodando", "running"), "acc"),
        "integrando" => (t("juntando", "merging"), "acc"),
        "concluida" | "ok" => (t("concluída", "done"), "mute"),
        "falhou" => (t("falhou", "failed"), "bad"),
        "cancelada" => (t("cancelada", "cancelled"), "dim"),
        "interrompida" => (t("interrompida", "interrupted"), "warn"),
        "pulada" => (t("pulada", "skipped"), "dim"),
        _ => (t("pendente", "pending"), "dim"),
    }
}

fn esforco(en: bool, e: &str) -> &'static str {
    match (e, en) {
        ("baixo", false) => "baixo",
        ("baixo", true) => "low",
        ("alto", false) => "alto",
        ("alto", true) => "high",
        (_, false) => "médio",
        (_, true) => "medium",
    }
}

#[component]
pub fn SegundoPlano(link: Signal<Link>, en: bool) -> Element {
    let mut tarefas = use_signal(Vec::<Tarefa>::new);
    let mut missoes = use_signal(Vec::<Missao>::new);
    let mut itens = use_signal(Vec::<Item>::new);
    let mut aberta = use_signal(|| None::<String>);
    let mut erro = use_signal(|| None::<String>);
    // lê tudo de novo; mantém aberta a missão que a pessoa abriu, se ela ainda existir
    let recarregar = move || {
        spawn(async move {
            let l = link.peek().clone();
            let v = load(l, "nuvem_listar", sample).await;
            tarefas.set(tarefas_de(&v));
            let m = missoes_de(&v);
            let manter = aberta.peek().clone().filter(|id| m.iter().any(|x| &x.id == id));
            aberta.set(manter.or_else(|| m.first().map(|x| x.id.clone())));
            missoes.set(m);
            itens.set(itens_de(&v));
        });
    };
    use_hook(recarregar);
    let notify = move |op: &'static str, arg: Value| link.peek().notify(op, arg);
    // ações das missões: espera o núcleo, mostra a falha e relê o estado (antes os botões ficavam iguais)
    let agir = move |op: &'static str, arg: Value| {
        spawn(async move {
            let l = link.peek().clone();
            match l.call(op, arg).await {
                Ok(_) => erro.set(None),
                Err(e) => erro.set(Some(e)),
            }
            recarregar();
        });
    };
    let (ts, ms, is) = (tarefas.read().clone(), missoes.read().clone(), itens.read().clone());
    let vazio = ts.is_empty() && is.is_empty();
    let acao = rsx! { button { class: "btn ghost", onclick: move |_| agir("nuvem_nova", Value::Null), {ic("cloud")} {tr(en, "Nova tarefa", "New task")} } };
    rsx! {
        ListPage { title: tr(en, "Segundo plano", "Background").to_string(), desc: tr(en, "Tarefas longas que o Orion faz sozinho: só lê e propõe, dentro do tempo e dos passos que você deu. Crie com /tarefa.", "Long tasks Orion runs on its own: it only reads and proposes, within the time and steps you gave. Create one with /task.").to_string(), action: Some(acao),
            if let Some(e) = erro() { p { class: "bg-err", "{e}" } }
            if !ms.is_empty() {
                div { class: "bg-sec",
                    h2 { "Maestro" }
                    p { {tr(en, "O Maestro divide o pedido, distribui entre os agentes e junta o resultado. Plano com CLI espera sua aprovação.", "Maestro splits the request, hands it to the agents and merges the result. A CLI plan waits for your approval.")} }
                }
                div { class: "bg-cards",
                    for m in ms.iter() {
                        {
                            let m = m.clone();
                            let id = m.id.clone();
                            let (label, cor) = status(en, &m.estado);
                            let ativa = ["planejando", "rodando", "integrando"].contains(&m.estado.as_str());
                            let espera = m.estado == "aguarda_aprovacao";
                            let feitas = m.etapas.iter().filter(|e| e.estado == "ok").count();
                            let total = m.etapas.len();
                            let open = aberta.read().as_deref() == Some(m.id.as_str());
                            let pct = (feitas * 100).checked_div(total).unwrap_or(0);
                            let (i1, i2, i3, i4) = (id.clone(), id.clone(), id.clone(), id.clone());
                            rsx! {
                                div { class: if espera { "bg-card wait" } else { "bg-card" }, key: "{m.id}",
                                    div { class: "bg-top",
                                        span { class: "bg-lead", if ativa { {spin()} } else { i { class: "bg-dot {cor}" } } }
                                        div { class: "bg-tx",
                                            div { class: "bg-t", "{m.pedido}" }
                                            div { class: "bg-meta",
                                                b { class: "{cor}", "{label}" }
                                                if total > 0 { span { class: "mono", "{feitas}/{total}" } }
                                                if !m.resumo.is_empty() { span { class: "bg-sum", "{m.resumo}" } }
                                            }
                                        }
                                        div { class: "bg-act",
                                            if espera || m.estado == "interrompida" {
                                                button { class: "btn primary sm", onclick: move |_| agir("maestro_aprovar", json!({"id": i1.clone()})), {tr(en, "Aprovar", "Approve")} }
                                            }
                                            if ativa || espera {
                                                button { class: "btn ghost sm", onclick: move |_| agir("maestro_cancelar", json!({"id": i2.clone()})), {tr(en, "Cancelar", "Cancel")} }
                                            } else {
                                                button { class: "icon-btn", title: tr(en, "Apagar", "Delete"), onclick: move |_| {
                                                    missoes.write().retain(|x| x.id != i3);
                                                    agir("maestro_apagar", json!({"id": i3.clone()}));
                                                }, {ic("trash")} }
                                            }
                                            button { class: "icon-btn", title: if open { tr(en, "Fechar", "Close") } else { tr(en, "Ver", "View") },
                                                onclick: move |_| aberta.set(if open { None } else { Some(i4.clone()) }), if open { {ic("chevD")} } else { {ic("chevR")} } }
                                        }
                                    }
                                    if total > 0 && !["concluida", "cancelada"].contains(&m.estado.as_str()) {
                                        div { class: "bg-bar", i { class: if m.estado == "falhou" { "bad" } else { "" }, style: "width:{pct}%" } }
                                    }
                                    if open {
                                        div { class: "bg-tl",
                                            for (k, e) in m.etapas.iter().enumerate() {
                                                {
                                                    let (_, ecor) = status(en, &e.estado);
                                                    let mark = match e.estado.as_str() {
                                                        "ok" => rsx! { {ic("check")} },
                                                        "rodando" => rsx! { {spin()} },
                                                        "falhou" => rsx! { span { class: "bad", {ic("x")} } },
                                                        _ => rsx! { i { class: "bg-ring" } },
                                                    };
                                                    let _ = ecor;
                                                    rsx! {
                                                        div { class: if e.estado == "pendente" || e.estado == "pulada" { "bg-step dim" } else { "bg-step" }, key: "{k}",
                                                            span { class: "bg-mk", {mark} }
                                                            span { class: "bg-st", "{e.titulo}" }
                                                            if !e.quem.is_empty() { span { class: "mono bg-who", "{e.quem} · {esforco(en, &e.esforco)}" } }
                                                        }
                                                        if e.estado == "falhou" && !e.saida.is_empty() { p { class: "bg-out", "{e.saida}" } }
                                                    }
                                                }
                                            }
                                            if !m.erro.is_empty() { p { class: "bg-err", "{m.erro}" } }
                                            if !m.resultado.is_empty() { p { class: "bg-res", "{m.resultado}" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                h2 { class: "bg-h2", {tr(en, "Tarefas", "Tasks")} }
            }
            if vazio {
                div { class: "bg-empty",
                    b { {tr(en, "Nenhuma tarefa ainda", "No tasks yet")} }
                    p { {tr(en, "Peça com /tarefa: o Orion segue sozinho, só lê e propõe, e avisa quando terminar.", "Ask with /task: Orion carries on alone, only reads and proposes, and tells you when it is done.")} }
                }
            } else {
                div { class: "bg-list",
                    for (i, c) in ts.iter().enumerate() {
                        {
                            let fila = c.proj == "na_fila";
                            let falha = matches!(c.proj.as_str(), "falhou" | "erro");
                            let estado = if c.running { tr(en, "rodando", "running").to_string() } else if fila { tr(en, "na fila", "queued").to_string() } else { c.proj.clone() };
                            let cor = if c.running { "acc" } else if falha { "bad" } else { "mute" };
                            let meta = if c.link.is_empty() { format!("{} · {}", c.svc, c.at) } else { format!("{} · {} · {}", c.svc, c.at, c.link) };
                            let cancelavel = c.running || fila;
                            rsx! {
                                div { class: "bg-row", key: "{i}",
                                    span { class: "bg-lead", if c.running { {spin()} } else { i { class: if falha { "bg-dot bad" } else { "bg-dot dim" } } } }
                                    div { class: "bg-tx", div { class: "bg-t", "{c.t}" } div { class: "bg-meta", "{meta}" } }
                                    div { class: "bg-act",
                                        b { class: "{cor}", "{estado}" }
                                        if cancelavel {
                                            button { class: "btn ghost sm", onclick: move |_| {
                                                notify("nuvem_cancelar", json!({"i": i}));
                                                if let Some(t) = tarefas.write().get_mut(i) { t.running = false; t.proj = "cancelada".into(); }
                                            }, {tr(en, "Cancelar", "Cancel")} }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for (i, n) in is.iter().enumerate() {
                        {
                            let falha = matches!(n.estado.as_str(), "error" | "failed" | "erro");
                            let meta = if n.url.is_empty() { format!("{} · nuvem", n.svc) } else { format!("{} · {}", n.svc, n.url) };
                            rsx! {
                                div { class: "bg-row", key: "n{i}",
                                    span { class: "bg-lead", i { class: if falha { "bg-dot bad" } else { "bg-dot dim" } } }
                                    div { class: "bg-tx", div { class: "bg-t", "{n.t}" } div { class: "bg-meta", "{meta}" } }
                                    div { class: "bg-act",
                                        b { class: if falha { "bad" } else { "mute" }, "{n.estado}" }
                                        button { class: "btn ghost sm", onclick: move |_| notify("nuvem_trazer", json!({"i": i})), {tr(en, "Trazer", "Bring back")} }
                                        button { class: "btn ghost sm", onclick: move |_| {
                                            notify("nuvem_descartar", json!({"i": i}));
                                            // dois cliques antes do redesenho não podem tirar além do fim da lista
                                            if i < itens.peek().len() {
                                                itens.write().remove(i);
                                            }
                                        }, {tr(en, "Descartar", "Discard")} }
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
    fn exemplo_tem_missoes_e_tarefas() {
        let v = sample();
        assert_eq!(tarefas_de(&v).len(), 3);
        let m = missoes_de(&v);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].etapas.len(), 3);
        assert_eq!(m[0].etapas[0].quem, "orion");
    }

    #[test]
    fn estado_so_colore_o_que_pede_atencao() {
        assert_eq!(status(false, "rodando").1, "acc");
        assert_eq!(status(false, "aguarda_aprovacao").1, "warn");
        assert_eq!(status(false, "falhou").1, "bad");
        assert_eq!(status(false, "concluida").1, "mute");
        assert_eq!(status(true, "qualquer").0, "pending");
    }

    #[test]
    fn json_vazio_nao_quebra() {
        assert!(tarefas_de(&Value::Null).is_empty());
        assert!(missoes_de(&json!({})).is_empty());
    }
}
