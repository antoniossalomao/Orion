//! Página "Automelhoria" (F26.01 e F26.03, ADR 0010): a fila do que o Orion percebeu que pode melhorar nele
//! mesmo, cada sugestão com a prova (trecho do código, evidência e confiança), e o estado da pausa.
//!
//! Operações com o núcleo: `automelhoria_listar {lista,categoria,en}` → `{status, items}`;
//! `automelhoria_ligar {on}`, `automelhoria_repo {path}`, `automelhoria_pausar {minutos?}`,
//! `automelhoria_retomar`, `automelhoria_varrer`, `automelhoria_descartar {id}`, `automelhoria_reabrir {id}`.
//! A janela só mostra e pede; o núcleo decide e grava. Visual preto e sóbrio, cor só no que pede atenção.
use crate::link::Link;
use crate::lista::{ic, s, spin, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

/// Categorias na ordem dos filtros (valor do núcleo, rótulo pt, rótulo en).
const CATEGORIAS: [(&str, &str, &str); 8] = [
    ("", "Todas", "All"),
    ("correction", "Correção", "Fix"),
    ("security", "Segurança", "Security"),
    ("performance", "Desempenho", "Performance"),
    ("cleanup", "Limpeza", "Cleanup"),
    ("dependencies", "Dependências", "Dependencies"),
    ("tools", "Ferramentas", "Tools"),
    ("intelligence", "Inteligência", "Intelligence"),
];

/// Listas (valor do núcleo, rótulo pt, rótulo en).
const LISTAS: [(&str, &str, &str); 3] = [("open", "Abertas", "Open"), ("watching", "Em observação", "Watching"), ("closed", "Fechadas", "Closed")];

#[derive(Clone, PartialEq)]
struct Item {
    id: i64,
    title: String,
    category: String,
    area: String,
    source: String,
    path: String,
    line: i64,
    symbol: String,
    snippet: String,
    commit: String,
    approximate: bool,
    confidence: f64,
    occurrences: i64,
    status: String,
    result: String,
    message: String,
}

fn itens_de(v: &Value) -> Vec<Item> {
    v["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| Item {
                    id: i["id"].as_i64().unwrap_or(0),
                    title: s(i, "title"),
                    category: s(i, "category"),
                    area: s(i, "area"),
                    source: s(i, "source"),
                    path: s(i, "path"),
                    line: i["line"].as_i64().unwrap_or(0),
                    symbol: s(i, "symbol"),
                    snippet: s(i, "snippet"),
                    commit: s(i, "commit"),
                    approximate: i["approximate"].as_bool().unwrap_or(false),
                    confidence: i["confidence"].as_f64().unwrap_or(0.0),
                    occurrences: i["occurrences"].as_i64().unwrap_or(0),
                    status: s(i, "status"),
                    result: s(i, "result"),
                    message: mensagem(&i["evidence"]["latest"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// O texto da evidência que vale mostrar por inteiro (o título já tem a primeira linha).
fn mensagem(e: &Value) -> String {
    for k in ["message", "title"] {
        if let Some(m) = e[k].as_str().filter(|m| !m.trim().is_empty()) {
            return m.to_string();
        }
    }
    String::new()
}

fn categoria(en: bool, c: &str) -> &'static str {
    CATEGORIAS.iter().find(|x| x.0 == c).map(|x| if en { x.2 } else { x.1 }).unwrap_or("")
}

fn area(en: bool, a: &str) -> &'static str {
    match (a, en) {
        ("front_end", _) => "Front end",
        ("build", _) => "Build",
        _ => "Backend",
    }
}

fn fonte(en: bool, f: &str) -> &'static str {
    match (f, en) {
        ("panic", false) => "pânico",
        ("panic", true) => "panic",
        ("recurring_error", false) => "erro repetido",
        ("recurring_error", true) => "recurring error",
        ("compiler", false) => "compilador",
        ("compiler", true) => "compiler",
        ("test", false) => "teste",
        ("test", true) => "test",
        ("ci", _) => "CI",
        ("advisory", _) => "RustSec",
        ("outdated", false) => "versão nova",
        ("outdated", true) => "new version",
        ("metric", false) => "métrica",
        ("metric", true) => "metric",
        ("missing_tool", false) => "ferramenta que faltou",
        ("missing_tool", true) => "missing tool",
        ("evaluation", false) => "avaliação",
        _ => "evaluation",
    }
}

/// Estado de uma etapa da última varredura, em palavras.
fn etapa(en: bool, nome: &str, v: &Value) -> Option<String> {
    let st = v["state"].as_str()?;
    let rotulo = match nome {
        "clippy" => "clippy",
        "test" => tr(en, "testes", "tests"),
        "audit" => "RustSec",
        "outdated" => tr(en, "versões", "versions"),
        _ => "CI",
    };
    let como = match st {
        "complete" => tr(en, "completa", "complete").to_string(),
        "partial" => tr(en, "parcial", "partial").to_string(),
        "interrupted" => tr(en, "interrompida", "interrupted").to_string(),
        "unavailable" => format!("{} ({})", tr(en, "indisponível", "unavailable"), s(v, "detail")),
        _ => tr(en, "falhou", "failed").to_string(),
    };
    Some(format!("{rotulo} {como}"))
}

/// Exemplo da prévia.
/// Estado dos PRs automáticos numa linha: o que falta, o que roda agora ou o último resultado.
fn linha_dos_prs(en: bool, p: &Value) -> String {
    if !p["enabled"].as_bool().unwrap_or(false) {
        return tr(en, "Desligados: o Orion só anota, sem abrir PR.", "Off: Orion only takes notes, without opening PRs.").to_string();
    }
    if let Some(t) = p["running"].as_str() {
        return format!("{} {t}", tr(en, "Trabalhando em:", "Working on:"));
    }
    if let Some(f) = p["missing"].as_str() {
        return format!("{} {f}.", tr(en, "Esperando:", "Waiting:"));
    }
    let u = &p["last"];
    let titulo = s(u, "title");
    match u["state"].as_str() {
        Some("aberto") => format!("{} {titulo}", tr(en, "Último PR aberto:", "Last PR opened:")),
        Some("descartado") => format!("{} {}", tr(en, "Último descartado:", "Last discarded:"), s(u, "reason")),
        Some(_) => format!("{} {}", tr(en, "Última tentativa ficou para depois:", "Last attempt postponed:"), s(u, "reason")),
        None => tr(en, "Ligados: o primeiro PR sai quando o computador estiver livre.", "On: the first PR comes when the computer is free.").to_string(),
    }
}

pub fn sample() -> Value {
    json!({
        "status": {"enabled": true, "repo": "C:/Users/antonio/Orion", "repo_ok": true,
            "pause": {"enabled": true, "free": false, "reason": "input", "reason_text": "Você está usando o teclado ou o mouse.", "running": null,
                "last_interruption": {"reason": "input", "text": "Você está usando o teclado ou o mouse.", "at": 0}},
            "scanning": null, "last_scan": {"commit": "1e3a3cd0", "steps": {"ci": {"state": "complete"}, "clippy": {"state": "complete", "registered": 3}, "audit": {"state": "unavailable", "detail": "cargo-audit"}, "outdated": {"state": "complete"}, "test": {"state": "interrupted"}}},
            "summary": {"status": {"open": 2, "watching": 1}}},
        "prs": {"enabled": true, "missing": null, "running": null, "agent": "claude", "max_open": 3,
            "last": {"state": "descartado", "title": "Clone desnecessário em grafo.rs", "reason": "o teste tests::x já passa sem a correção: não prova o problema"}},
        "items": [
            {"id": 1, "title": "Pânico em Agent::run: called `Option::unwrap()` on a `None` value", "category": "correction", "area": "backend", "source": "panic",
             "path": "Orion_Rust/crates/orion-core/src/agent.rs", "line": 412, "symbol": "Agent::run", "snippet": "   410 │ let sessao = ctx.lock();\n›  412 │ let id = sessao.atual.unwrap();\n   413 │ id", "commit": "1e3a3cd0", "approximate": false,
             "confidence": 0.95, "occurrences": 3, "status": "open", "evidence": {"latest": {"message": "called `Option::unwrap()` on a `None` value"}}},
            {"id": 2, "title": "busca na memória lento em Store::search: p95 de 640 ms com limite de 300 ms (120 medições)", "category": "performance", "area": "backend", "source": "metric",
             "path": "Orion_Rust/crates/orion-store/src/search.rs", "line": 88, "symbol": "Store::search", "snippet": "›   88 │ let _m = orion_core::measure!(\"busca na memória\", 300);", "commit": "", "approximate": true,
             "confidence": 0.9, "occurrences": 1, "status": "open", "evidence": {"latest": {}}}
        ]
    })
}

#[component]
pub fn Automelhoria(link: Signal<Link>, en: bool) -> Element {
    let mut dados = use_signal(|| Value::Null);
    let mut lista = use_signal(|| "open".to_string());
    let mut cat = use_signal(String::new);
    let mut aberta = use_signal(|| None::<i64>);
    let mut erro = use_signal(|| None::<String>);
    let mut repo = use_signal(|| None::<String>);
    let recarregar = move || {
        spawn(async move {
            let l = link.peek().clone();
            let v = if l.is_preview() {
                sample()
            } else {
                l.call("automelhoria_listar", json!({"lista": lista.peek().clone(), "categoria": cat.peek().clone(), "en": en})).await.unwrap_or(Value::Null)
            };
            dados.set(v);
        });
    };
    use_hook(recarregar);
    // o estado da pausa muda sozinho (tecla, CPU): relê a cada 15 s enquanto a página está aberta
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            recarregar();
        }
    });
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
    let v = dados.read().clone();
    let st = &v["status"];
    let ligada = st["enabled"].as_bool().unwrap_or(false);
    let repo_ok = st["repo_ok"].as_bool().unwrap_or(false);
    let repo_salvo = s(st, "repo");
    let pausa = &st["pause"];
    let rodando = pausa["running"]["who"].as_str().map(String::from);
    let varrendo = st["scanning"].as_str().map(String::from);
    let livre = pausa["free"].as_bool().unwrap_or(false);
    let manual = !pausa["manual_until"].is_null();
    let itens = itens_de(&v);
    let (linha_estado, cor) = if !ligada {
        (tr(en, "Desligada. Ligue para o Orion começar a anotar o que pode melhorar.", "Off. Turn it on for Orion to start noting what it can improve.").to_string(), "dim")
    } else if !repo_ok {
        (tr(en, "Falta a pasta do repositório do Orion.", "The Orion repository folder is missing.").to_string(), "warn")
    } else if let Some(q) = rodando {
        let etapa = varrendo.map(|e| format!(" ({e})")).unwrap_or_default();
        (format!("{} {q}{etapa}", tr(en, "Rodando:", "Running:")), "acc")
    } else if livre {
        (tr(en, "Pronta: o computador está livre.", "Ready: the computer is free.").to_string(), "mute")
    } else {
        (format!("{} {}", tr(en, "Em pausa:", "Paused:"), s(pausa, "reason_text")), "mute")
    };
    let ultima = &st["last_scan"];
    let resumo_varredura: Vec<String> = ["ci", "clippy", "audit", "outdated", "test"].iter().filter_map(|e| etapa(en, e, &ultima["steps"][*e])).collect();
    let commit_varredura: String = s(ultima, "commit").chars().take(8).collect();
    let pulada = s(ultima, "skipped");
    let contagem = |k: &str| st["summary"]["status"][k].as_i64().unwrap_or(0);
    let acao = rsx! {
        button { class: if ligada { "btn ghost" } else { "btn primary" }, onclick: move |_| agir("automelhoria_ligar", json!({"on": !ligada})),
            {if ligada { tr(en, "Desligar", "Turn off") } else { tr(en, "Ligar", "Turn on") }} }
    };
    let repo_txt = repo.read().clone().unwrap_or_else(|| repo_salvo.clone());
    // F26.02: PRs automáticos (o Orion abre, você faz o merge)
    let prs = &v["prs"];
    let prs_on = prs["enabled"].as_bool().unwrap_or(false);
    let prs_linha = linha_dos_prs(en, prs);
    rsx! {
        ListPage { title: tr(en, "Automelhoria", "Self-improvement").to_string(),
            desc: tr(en, "O Orion anota o que pode melhorar nele mesmo, sempre com prova: o trecho do código, a evidência e a confiança. Só roda com o computador livre e para na hora em que você precisa dele. Nada muda no código sem você aprovar.",
                "Orion notes what it can improve in itself, always with proof: the code, the evidence and the confidence. It only runs when the computer is free and stops the moment you need it. Nothing changes in the code without your approval.").to_string(),
            action: Some(acao),
            if let Some(e) = erro() { p { class: "bg-err", "{e}" } }
            div { class: "bg-card au-st",
                div { class: "bg-top",
                    span { class: "bg-lead", if cor == "acc" { {spin()} } else { i { class: "bg-dot {cor}" } } }
                    div { class: "bg-tx",
                        div { class: "bg-t", "{linha_estado}" }
                        if !resumo_varredura.is_empty() || !pulada.is_empty() {
                            div { class: "bg-meta au-wrap",
                                span { {tr(en, "Última varredura", "Last scan")} }
                                if !commit_varredura.is_empty() { span { class: "mono", "{commit_varredura}" } }
                                if !pulada.is_empty() { span { "{pulada}" } } else { span { {resumo_varredura.join(" · ")} } }
                            }
                        }
                    }
                    if ligada && repo_ok {
                        div { class: "bg-act",
                            if manual {
                                button { class: "btn ghost sm", onclick: move |_| agir("automelhoria_retomar", json!({})), {tr(en, "Retomar", "Resume")} }
                            } else {
                                button { class: "btn ghost sm", onclick: move |_| agir("automelhoria_pausar", json!({})), {tr(en, "Pausar agora", "Pause now")} }
                            }
                            button { class: "btn ghost sm", title: tr(en, "Varre o repositório assim que o computador ficar livre", "Scans the repository as soon as the computer is free"),
                                onclick: move |_| agir("automelhoria_varrer", json!({})), {tr(en, "Varrer", "Scan")} }
                        }
                    }
                }
                div { class: "au-repo",
                    span { class: "au-lb", {tr(en, "Repositório do Orion", "Orion repository")} }
                    input { class: "inp", value: "{repo_txt}", spellcheck: "false", placeholder: tr(en, "Pasta do clone (a que tem Orion_Rust)", "Clone folder (the one with Orion_Rust)"),
                        oninput: move |e| repo.set(Some(e.value())) }
                    if repo.read().as_ref().is_some_and(|r| r != &repo_salvo) {
                        button { class: "btn ghost sm", onclick: move |_| {
                            let p = repo.peek().clone().unwrap_or_default();
                            repo.set(None);
                            agir("automelhoria_repo", json!({"path": p}));
                        }, {tr(en, "Salvar", "Save")} }
                    }
                }
                div { class: "au-repo",
                    span { class: "au-lb", {tr(en, "Pull requests", "Pull requests")} }
                    span { class: "au-prs", "{prs_linha}" }
                    button { class: "btn ghost sm", title: tr(en, "Só abre PR com prova (teste que falha antes e passa depois, medição ou build completo). O merge é sempre seu.", "Only opens a PR with proof (a test that fails before and passes after, a measurement or a full build). Merging is always yours."),
                        onclick: move |_| agir("automelhoria_prs", json!({"on": !prs_on})),
                        {if prs_on { tr(en, "Parar PRs", "Stop PRs") } else { tr(en, "Abrir PRs", "Open PRs") }} }
                }
            }
            div { class: "mz-tabs au-tabs",
                for (val, pt, eng) in LISTAS {
                    {
                        let n = match val { "open" => contagem("open") + contagem("claimed"), "watching" => contagem("watching"), _ => contagem("resolved") + contagem("dismissed") + contagem("done") };
                        let on = *lista.read() == val;
                        rsx! { button { class: if on { "mz-tab on" } else { "mz-tab" }, key: "{val}", onclick: move |_| { lista.set(val.to_string()); aberta.set(None); recarregar(); },
                            {tr(en, pt, eng)} if n > 0 { span { class: "au-n", " {n}" } } } }
                    }
                }
            }
            div { class: "mz-tabs au-tabs",
                for (val, pt, eng) in CATEGORIAS {
                    {
                        let on = *cat.read() == val;
                        rsx! { button { class: if on { "mz-tab on" } else { "mz-tab" }, key: "c{val}", onclick: move |_| { cat.set(val.to_string()); aberta.set(None); recarregar(); }, {tr(en, pt, eng)} } }
                    }
                }
            }
            if itens.is_empty() {
                div { class: "bg-empty",
                    b { {tr(en, "Nada aqui", "Nothing here")} }
                    p { {tr(en, "Só entra o que tem prova: pânico, erro repetido, aviso do compilador, teste falhando, CI, RustSec, versão nova, tempo medido acima do limite ou ferramenta que faltou.",
                        "Only what has proof gets in: panic, recurring error, compiler warning, failing test, CI, RustSec, new version, time measured above its limit or a missing tool.")} }
                }
            } else {
                div { class: "bg-cards",
                    for it in itens.iter() {
                        {
                            let it = it.clone();
                            let id = it.id;
                            let open = *aberta.read() == Some(id);
                            let pct = (it.confidence * 100.0).round() as i64;
                            let fechada = ["resolved", "dismissed", "done"].contains(&it.status.as_str());
                            let cor = if it.category == "security" || (it.category == "correction" && it.confidence >= 0.9) { "warn" } else { "dim" };
                            let local = if it.symbol.is_empty() { format!("{}:{}", it.path, it.line) } else { format!("{}:{} · {}", it.path, it.line, it.symbol) };
                            let estado = match it.status.as_str() {
                                "claimed" => tr(en, "em andamento", "in progress"),
                                "done" => tr(en, "feita", "done"),
                                "dismissed" => tr(en, "descartada", "dismissed"),
                                "resolved" => tr(en, "resolvida", "resolved"),
                                _ => "",
                            };
                            let lido = if it.commit.is_empty() { String::new() } else if it.approximate { format!("{} {} ({})", tr(en, "lido em", "read at"), it.commit.chars().take(8).collect::<String>(), tr(en, "aproximado", "approximate")) } else { format!("{} {}", tr(en, "lido em", "read at"), it.commit.chars().take(8).collect::<String>()) };
                            rsx! {
                                div { class: "bg-card", key: "{id}",
                                    div { class: "bg-top",
                                        span { class: "bg-lead", i { class: "bg-dot {cor}" } }
                                        div { class: "bg-tx",
                                            div { class: "bg-t", "{it.title}" }
                                            div { class: "bg-meta au-wrap",
                                                span { {categoria(en, &it.category)} }
                                                span { {area(en, &it.area)} }
                                                span { {fonte(en, &it.source)} }
                                                span { class: "mono", "{pct}%" }
                                                if it.occurrences > 1 { span { class: "mono", "×{it.occurrences}" } }
                                                if !estado.is_empty() { b { class: "mute", "{estado}" } }
                                            }
                                        }
                                        div { class: "bg-act",
                                            if fechada && it.status != "done" {
                                                button { class: "btn ghost sm", onclick: move |_| agir("automelhoria_reabrir", json!({"id": id})), {tr(en, "Reabrir", "Reopen")} }
                                            } else if it.status != "claimed" && it.status != "done" {
                                                button { class: "btn ghost sm", onclick: move |_| agir("automelhoria_descartar", json!({"id": id})), {tr(en, "Descartar", "Dismiss")} }
                                            }
                                            button { class: "icon-btn", title: if open { tr(en, "Fechar", "Close") } else { tr(en, "Ver a prova", "See the proof") },
                                                onclick: move |_| aberta.set(if open { None } else { Some(id) }), if open { {ic("chevD")} } else { {ic("chevR")} } }
                                        }
                                    }
                                    if open {
                                        div { class: "au-proof",
                                            div { class: "au-loc mono", "{local}" }
                                            if !it.snippet.is_empty() { pre { class: "au-code", "{it.snippet}" } }
                                            if !it.message.is_empty() && !it.title.contains(it.message.lines().next().unwrap_or("")) { p { class: "au-msg", "{it.message}" } }
                                            if !lido.is_empty() { p { class: "au-msg", "{lido}" } }
                                            if !it.result.is_empty() { p { class: "bg-res", "{it.result}" } }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exemplo_vira_itens_com_a_prova() {
        let v = sample();
        let i = itens_de(&v);
        assert_eq!(i.len(), 2);
        assert_eq!(i[0].symbol, "Agent::run");
        assert!(i[0].snippet.contains("unwrap"));
        assert_eq!(i[0].message, "called `Option::unwrap()` on a `None` value");
    }

    #[test]
    fn linha_dos_prs_diz_o_estado() {
        assert!(linha_dos_prs(false, &json!({"enabled": false})).starts_with("Desligados"));
        assert_eq!(linha_dos_prs(false, &json!({"enabled": true, "missing": "a automelhoria está desligada"})), "Esperando: a automelhoria está desligada.");
        assert_eq!(linha_dos_prs(false, &json!({"enabled": true, "running": "Clone em grafo.rs"})), "Trabalhando em: Clone em grafo.rs");
        assert_eq!(linha_dos_prs(false, &json!({"enabled": true, "last": {"state": "aberto", "title": "T"}})), "Último PR aberto: T");
        assert!(linha_dos_prs(false, &sample()["prs"]).starts_with("Último descartado: o teste"));
    }

    #[test]
    fn rotulos_em_caixa_normal() {
        for (_, pt, en) in CATEGORIAS.iter().chain(LISTAS.iter()) {
            assert!(pt.chars().skip(1).all(|c| !c.is_uppercase()), "{pt}");
            assert!(en.chars().skip(1).all(|c| !c.is_uppercase()), "{en}");
        }
        assert_eq!(etapa(false, "audit", &json!({"state": "unavailable", "detail": "cargo-audit"})).unwrap(), "RustSec indisponível (cargo-audit)");
        assert!(itens_de(&Value::Null).is_empty());
    }
}
