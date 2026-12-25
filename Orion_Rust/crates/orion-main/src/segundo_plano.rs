//! Página "Segundo plano" (Nuvem): missões do Maestro e tarefas longas na nuvem, como na versão em iced.
//!
//! Operações com o núcleo: `nuvem_listar` → `{tarefas:[{id,tipo,svc,t,proj,running,at,link,
//! relatorio,propostas:[{i,texto}]}], missoes:[{id,pedido,estado,
//! resumo,erro,resultado,subtarefas:[{titulo,agente,agente_usado,esforco,estado,saida}]}], itens:[{id,t,svc,url,estado}]}`;
//! `nuvem_cancelar {id}`, `tarefa_cancelar {id}`, `tarefa_proposta {id,i,aceitar}`, `maestro_aprovar {id}`,
//! `maestro_cancelar {id}`, `maestro_apagar {id}`, `nuvem_trazer {id}`, `nuvem_descartar {id}`.
use crate::link::Link;
use crate::lista::{copy_text, failed, ic, load, s, spin, toast, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

#[derive(Clone, PartialEq)]
struct Tarefa {
    id: String,
    /// Tarefa deste computador (`/tarefa`); as outras rodam na nuvem.
    local: bool,
    svc: String,
    t: String,
    /// Projeto ou, sem ele, o estado como o núcleo escreve (`na_fila`, `falhou`, `concluida`…).
    proj: String,
    running: bool,
    at: String,
    link: String,
    relatorio: String,
    /// Propostas que esperam você: posição na tarefa e texto.
    propostas: Vec<(u64, String)>,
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
    id: String,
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
    v["tarefas"].as_array().map(|a| a.iter()
        .map(|c| Tarefa {
            id: s(c, "id"),
            local: s(c, "tipo") == "local",
            svc: s(c, "svc"),
            t: s(c, "t"),
            proj: s(c, "proj"),
            running: c["running"].as_bool().unwrap_or(false),
            at: s(c, "at"),
            link: s(c, "link"),
            relatorio: s(c, "relatorio"),
            propostas: c["propostas"].as_array().map(|p| p.iter().filter_map(|x| Some((x["i"].as_u64()?, s(x, "texto")))).collect()).unwrap_or_default(),
        })
        .collect()).unwrap_or_default()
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
    v["itens"].as_array().map(|a| a.iter().map(|c| Item { id: s(c, "id"), t: s(c, "t"), svc: s(c, "svc"), url: s(c, "url"), estado: s(c, "estado") }).collect()).unwrap_or_default()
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

/// Estado de uma tarefa em palavras; o que não é estado conhecido (nome de projeto) volta como veio.
fn estado_tarefa(en: bool, e: &str) -> String {
    let t = |pt: &str, x: &str| if en { x.to_string() } else { pt.to_string() };
    match e {
        "na_fila" | "queued" => t("na fila", "queued"),
        "rodando" | "running" => t("rodando", "running"),
        "pausada" => t("pausada", "paused"),
        "enviada" => t("enviada", "sent"),
        "concluida" | "pronta" | "ready" | "done" | "completed" => t("pronta", "ready"),
        "falhou" | "erro" | "error" | "failed" => t("falhou", "failed"),
        "cancelada" | "cancelled" => t("cancelada", "cancelled"),
        "interrompida" => t("interrompida", "interrupted"),
        "estourou_tempo" => t("tempo esgotado", "out of time"),
        "estourou_passos" => t("passos esgotados", "out of steps"),
        _ => e.replace('_', " "),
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
pub fn SegundoPlano(link: Signal<Link>, en: bool, on_pedir: EventHandler<String>) -> Element {
    let mut tarefas = use_signal(Vec::<Tarefa>::new);
    let mut missoes = use_signal(Vec::<Missao>::new);
    let mut itens = use_signal(Vec::<Item>::new);
    let mut aberta = use_signal(|| None::<String>);
    let mut erro = use_signal(|| None::<String>);
    let mut falha = use_signal(|| None::<String>);
    // relatório aberto (id da tarefa)
    let mut lendo = use_signal(|| None::<String>);
    // lê tudo de novo; mantém aberta a missão que a pessoa abriu, se ela ainda existir
    let ler = move || async move {
            let l = link.peek().clone();
            let v = match load(l, "nuvem_listar", sample).await {
                Ok(v) => v,
                Err(e) => return falha.set(Some(e)),
            };
            falha.set(None);
            tarefas.set(tarefas_de(&v));
            let m = missoes_de(&v);
            // primeira leitura abre a primeira missão; depois vale o que a pessoa abriu ou fechou
            let manter = aberta.peek().clone().filter(|id| m.iter().any(|x| &x.id == id));
            let primeira = missoes.peek().is_empty().then(|| m.first().map(|x| x.id.clone())).flatten();
            aberta.set(manter.or(primeira));
            missoes.set(m);
            itens.set(itens_de(&v));
    };
    let recarregar = move || {
        spawn(ler());
    };
    // com algo rodando a lista se atualiza sozinha; parada, só quando você faz algo aqui
    use_future(move || async move {
        ler().await;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let roda = tarefas.peek().iter().any(|t| t.running || t.proj == "na_fila") || missoes.peek().iter().any(|m| ["planejando", "rodando", "integrando"].contains(&m.estado.as_str()));
            if roda && !link.peek().is_preview() {
                ler().await;
            }
        }
    });
    // ações das missões: espera o núcleo, mostra a falha e relê o estado (antes os botões ficavam iguais)
    let agir = move |op: &'static str, arg: Value| {
        spawn(async move {
            let l = link.peek().clone();
            match l.call(op, arg).await {
                Ok(v) => {
                    erro.set(None);
                    // a nuvem só sai da lista do Orion: o núcleo diz isso no aviso
                    if let Some(a) = v["aviso"].as_str().filter(|a| !a.is_empty()) {
                        toast(a);
                    }
                }
                Err(e) => erro.set(Some(e)),
            }
            recarregar();
        });
    };
    let (ts, ms, is) = (tarefas.read().clone(), missoes.read().clone(), itens.read().clone());
    // Trazer devolve o que fazer (comando do teleporte) ou um aviso: sem mostrar, o clique parecia não funcionar
    let trazer = move |id: String| {
        spawn(async move {
            let l = link.peek().clone();
            match l.call("nuvem_trazer", json!({"id": id})).await {
                Ok(v) => {
                    erro.set(None);
                    let cmd = s(&v, "comando");
                    if !cmd.is_empty() {
                        copy_text(&cmd);
                        toast(format!("{} {cmd}", tr(en, "Comando copiado:", "Command copied:")));
                    } else {
                        toast(Some(s(&v, "aviso")).filter(|a| !a.is_empty()).unwrap_or_else(|| tr(en, "Resultado trazido", "Result brought back").to_string()));
                    }
                }
                Err(e) => erro.set(Some(e)),
            }
            recarregar();
        });
    };
    let proposta = move |id: String, i: u64, aceitar: bool| {
        spawn(async move {
            let l = link.peek().clone();
            match l.call("tarefa_proposta", json!({"id": id, "i": i, "aceitar": aceitar})).await {
                Ok(v) if aceitar => on_pedir.call(s(&v, "texto")),
                Ok(_) => recarregar(),
                Err(e) => erro.set(Some(e)),
            }
        });
    };
    let vazio = ts.is_empty() && is.is_empty();
    let acao = rsx! { button { class: "btn ghost", onclick: move |_| on_pedir.call("/tarefa ".to_string()), {ic("cloud")} {tr(en, "Nova tarefa", "New task")} } };
    rsx! {
        ListPage { title: tr(en, "Segundo plano", "Background").to_string(), desc: tr(en, "Tarefas longas que o Orion faz sozinho: só lê e propõe, dentro do tempo e dos passos que você deu. Crie com /tarefa.", "Long tasks Orion runs on its own: it only reads and proposes, within the time and steps you gave. Create one with /tarefa.").to_string(), action: Some(acao),
            if let Some(e) = erro() { p { class: "bg-err", role: "alert", "{e}" } }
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
                                                button { class: "icon-btn", title: tr(en, "Apagar", "Delete"), aria_label: tr(en, "Apagar", "Delete"), onclick: move |_| {
                                                    missoes.write().retain(|x| x.id != i3);
                                                    agir("maestro_apagar", json!({"id": i3.clone()}));
                                                }, {ic("trash")} }
                                            }
                                            button { class: "icon-btn", title: if open { tr(en, "Fechar", "Close") } else { tr(en, "Ver", "View") }, aria_label: tr(en, "Etapas", "Steps"), aria_expanded: open,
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
            if let Some(e) = falha.read().as_ref() {
                {failed(en, e)}
            } else if vazio {
                div { class: "bg-empty",
                    b { {tr(en, "Nenhuma tarefa ainda", "No tasks yet")} }
                    p { {tr(en, "Peça com /tarefa: o Orion segue sozinho, só lê e propõe, e avisa quando terminar.", "Ask with /tarefa: Orion carries on alone, only reads and proposes, and tells you when it is done.")} }
                }
            } else {
                div { class: "bg-list",
                    for c in ts.iter() {
                        {
                            let fila = c.proj == "na_fila";
                            let falha = matches!(c.proj.as_str(), "falhou" | "erro" | "estourou_tempo" | "estourou_passos");
                            let estado = estado_tarefa(en, if c.running && c.proj != "pausada" { "rodando" } else { &c.proj });
                            let cor = if c.running { "acc" } else if falha { "bad" } else { "mute" };
                            let meta = [&c.svc, &c.at, &c.link].into_iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                            let (id_c, id_l, local) = (c.id.clone(), c.id.clone(), c.local);
                            let aberto = !c.id.is_empty() && lendo.read().as_deref() == Some(c.id.as_str());
                            let cancelavel = c.running || fila;
                            rsx! {
                                div { class: "bg-row", key: "t{c.local}{c.id}{c.t}",
                                    span { class: "bg-lead", if c.running { {spin()} } else { i { class: if falha { "bg-dot bad" } else { "bg-dot dim" } } } }
                                    div { class: "bg-tx", div { class: "bg-t", "{c.t}" } div { class: "bg-meta", "{meta}" } }
                                    div { class: "bg-act",
                                        b { class: "{cor}", "{estado}" }
                                        if cancelavel {
                                            button { class: "btn ghost sm", onclick: move |_| agir(if local { "tarefa_cancelar" } else { "nuvem_cancelar" }, json!({"id": id_c.clone()})), {tr(en, "Cancelar", "Cancel")} }
                                        }
                                        if !c.relatorio.is_empty() {
                                            button { class: "icon-btn", title: tr(en, "Relatório", "Report"), aria_label: tr(en, "Relatório", "Report"), aria_expanded: aberto,
                                                onclick: move |_| lendo.set(if aberto { None } else { Some(id_l.clone()) }), if aberto { {ic("chevD")} } else { {ic("chevR")} } }
                                        }
                                    }
                                }
                                if aberto { p { class: "bg-res bg-rel", "{c.relatorio}" } }
                                for (i, texto) in c.propostas.iter().cloned() {
                                    {
                                        let (a, b) = (c.id.clone(), c.id.clone());
                                        rsx! {
                                            div { class: "bg-row", key: "p{c.id}-{i}",
                                                span { class: "bg-lead" }
                                                div { class: "bg-tx", div { class: "bg-t", "{texto}" } div { class: "bg-meta", {tr(en, "Proposta", "Proposal")} } }
                                                div { class: "bg-act",
                                                    button { class: "btn ghost sm", onclick: move |_| proposta(a.clone(), i, true), {tr(en, "Usar no chat", "Use in chat")} }
                                                    button { class: "btn ghost sm", onclick: move |_| proposta(b.clone(), i, false), {tr(en, "Descartar", "Discard")} }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for n in is.iter() {
                        {
                            let falha = matches!(n.estado.as_str(), "error" | "failed" | "erro");
                            let (id_t, id_d) = (n.id.clone(), n.id.clone());
                            let meta = if n.url.is_empty() { format!("{} · {}", n.svc, tr(en, "nuvem", "cloud")) } else { format!("{} · {}", n.svc, n.url) };
                            rsx! {
                                div { class: "bg-row", key: "n{n.id}",
                                    span { class: "bg-lead", i { class: if falha { "bg-dot bad" } else { "bg-dot dim" } } }
                                    div { class: "bg-tx", div { class: "bg-t", "{n.t}" } div { class: "bg-meta", "{meta}" } }
                                    div { class: "bg-act",
                                        b { class: if falha { "bad" } else { "mute" }, {estado_tarefa(en, &n.estado)} }
                                        button { class: "btn ghost sm", onclick: move |_| trazer(id_t.clone()), {tr(en, "Trazer", "Bring back")} }
                                        button { class: "btn ghost sm", onclick: move |_| agir("nuvem_descartar", json!({"id": id_d.clone()})), {tr(en, "Descartar", "Discard")} }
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
    fn estado_da_tarefa_em_palavras_e_projeto_intacto() {
        assert_eq!(estado_tarefa(false, "na_fila"), "na fila");
        assert_eq!(estado_tarefa(true, "estourou_passos"), "out of steps");
        assert_eq!(estado_tarefa(true, "Orion"), "Orion");
    }

    #[test]
    fn json_vazio_nao_quebra() {
        assert!(tarefas_de(&Value::Null).is_empty());
        assert!(missoes_de(&json!({})).is_empty());
    }
}
