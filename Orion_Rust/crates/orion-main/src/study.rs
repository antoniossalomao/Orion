//! Página "Estudo" (F24): revisão espaçada com FSRS, cartões, geração a partir de notas e PDFs e o mapa
//! de lacunas. O modo tutor fica no chat (`/tutor <nota>`).
//!
//! Operações com o núcleo: `estudo_resumo {en}` → `{stats, queue}`; `estudo_revisar {id,nota,en}`;
//! `estudo_cartoes {q,fonte,en}`; `estudo_criar {front,back}`; `estudo_editar {id,front,back}`;
//! `estudo_apagar {id}`; `estudo_suspender {id,on}`; `estudo_notas {q}`; `estudo_gerar_nota {rel,modelo}`;
//! `estudo_gerar_pdf {modelo}`; `estudo_salvar {source,source_title,drafts}`; `estudo_lacunas`.
//! A janela só mostra e pede; o núcleo decide e grava. Preto e sóbrio, cor só no que pede atenção.
use crate::link::Link;
use crate::lista::{ask, copy_text, ic, s, spin, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

const ABAS: [(&str, &str, &str); 4] = [("revisar", "Revisar", "Review"), ("cartoes", "Cartões", "Cards"), ("gerar", "Gerar", "Generate"), ("lacunas", "Lacunas", "Gaps")];
const NOTAS: [(i64, &str, &str); 4] = [(1, "Esqueci", "Again"), (2, "Difícil", "Hard"), (3, "Bom", "Good"), (4, "Fácil", "Easy")];

fn sample() -> Value {
    json!({
        "stats": {"total": 42, "new": 12, "due": 9, "review": 26, "suspended": 1, "reviewed_today": 14, "retention_30d": 0.88, "reviews_30d": 210},
        "queue": {"new_left": 8, "next_due": null, "cards": [
            {"id": 1, "front": "O que é estabilidade no FSRS?", "back": "Os dias até a lembrança prevista cair para 90%.", "source": "03 Recursos/Conceitos/FSRS.md", "source_title": "FSRS", "phase": 2, "reps": 3, "lapses": 0, "next": ["10 min", "4 d", "9 d", "21 d"]},
            {"id": 2, "front": "Explique: Modelo OSI (Redes)", "back": "Divide a comunicação em sete camadas, da física à de aplicação.", "source": "03 Recursos/Conceitos/Redes.md", "source_title": "Redes", "phase": 0, "reps": 0, "lapses": 0, "next": ["10 min", "1 d", "3 d", "16 d"]}
        ]}
    })
}

fn sample_gaps() -> Value {
    json!({
        "summary": {"notes": 128, "missing_notes": 9, "sources_with_cards": 6, "suggestions": 14},
        "areas": [{"area": "03 Recursos/Conceitos", "notes": 41, "with_cards": 6, "retention": 0.86, "notes_with_gaps": 7}, {"area": "01 Projetos/Orion", "notes": 30, "with_cards": 0, "retention": null, "notes_with_gaps": 3}],
        "suggestions": [
            {"kind": "missing_note", "title": "Roteamento", "count": 3, "notes": ["Redes", "TCP", "Orion"], "weight": 8.0},
            {"kind": "weak", "title": "TCP", "rel": "03 Recursos/Conceitos/TCP.md", "cards": 4, "lapses": 3, "retention": 0.7, "weight": 6.0},
            {"kind": "no_cards", "title": "Sistemas Operacionais", "rel": "03 Recursos/Conceitos/Sistemas Operacionais.md", "chars": 4200, "weight": 3.1},
            {"kind": "tag_hub", "title": "protocolos", "count": 5, "weight": 3.5}
        ]
    })
}

fn pct(v: &Value) -> Option<String> {
    v.as_f64().map(|r| format!("{:.0}%", r * 100.0))
}

/// Uma linha do mapa de lacunas em palavras.
fn sugestao_texto(en: bool, v: &Value) -> (String, String) {
    let t = s(v, "title");
    let n = v["count"].as_i64().unwrap_or(0);
    match v["kind"].as_str().unwrap_or("") {
        "missing_note" => {
            let notas: Vec<String> = v["notes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            (format!("{} [[{t}]]", tr(en, "Escrever a nota", "Write the note")), format!("{} {n} {}: {}", tr(en, "Citada em", "Linked from"), tr(en, "nota(s) e nunca escrita", "note(s) and never written"), notas.join(", ")))
        }
        "weak" => (
            format!("{} {t}", tr(en, "Reforçar", "Reinforce")),
            format!("{} {} · {} {} · {} {}", v["cards"].as_i64().unwrap_or(0), tr(en, "cartões", "cards"), v["lapses"].as_i64().unwrap_or(0), tr(en, "esquecimentos", "lapses"), tr(en, "lembrança", "recall"), pct(&v["retention"]).unwrap_or_else(|| "—".into())),
        ),
        "shallow_note" => (format!("{} [[{t}]]", tr(en, "Aprofundar", "Expand")), format!("{} {n} {} · {} {}", tr(en, "Citada por", "Linked by"), tr(en, "notas, mas curta", "notes, but short"), v["chars"].as_i64().unwrap_or(0), tr(en, "caracteres", "characters"))),
        "no_cards" => (format!("{} {t}", tr(en, "Fazer cartões de", "Make cards for")), format!("{} {} {}", tr(en, "Nota de estudo sem cartões ·", "Study note with no cards ·"), v["chars"].as_i64().unwrap_or(0), tr(en, "caracteres", "characters"))),
        _ => (format!("{} #{t}", tr(en, "Criar a nota-hub de", "Create the hub note for")), format!("{} {n} {}", tr(en, "Tag em", "Tag on"), tr(en, "notas, sem nota que as reúna", "notes, with no note gathering them"))),
    }
}

#[component]
pub fn Estudo(link: Signal<Link>, en: bool) -> Element {
    let mut aba = use_signal(|| "revisar".to_string());
    let mut dados = use_signal(|| Value::Null);
    let mut virado = use_signal(|| false);
    let mut erro = use_signal(|| None::<String>);
    let mut aviso = use_signal(|| None::<String>);
    let mut ocupado = use_signal(|| false);
    // cartões
    let mut lista = use_signal(Vec::<Value>::new);
    let mut busca = use_signal(String::new);
    let mut editando = use_signal(|| None::<(i64, String, String)>);
    let mut novo = use_signal(|| (String::new(), String::new()));
    // gerar
    let mut notas = use_signal(Vec::<Value>::new);
    let mut busca_nota = use_signal(String::new);
    let mut modelo = use_signal(|| false);
    let mut gerado = use_signal(|| Value::Null);
    let mut marcados = use_signal(Vec::<bool>::new);
    // lacunas
    let mut lacunas = use_signal(|| Value::Null);

    let recarregar = move || {
        spawn(async move {
            let l = link.peek().clone();
            let Some(v) = (if l.is_preview() { Some(sample()) } else { ask(&l, "estudo_resumo", json!({"en": en})).await }) else { return };
            dados.set(v);
            virado.set(false);
        });
    };
    let carregar_lista = move || {
        spawn(async move {
            let l = link.peek().clone();
            if l.is_preview() {
                lista.set(sample()["queue"]["cards"].as_array().cloned().unwrap_or_default());
                return;
            }
            let Some(v) = ask(&l, "estudo_cartoes", json!({"q": busca.peek().clone(), "en": en})).await else { return };
            lista.set(v["cards"].as_array().cloned().unwrap_or_default());
        });
    };
    let carregar_notas = move || {
        spawn(async move {
            let l = link.peek().clone();
            if l.is_preview() {
                notas.set(vec![json!({"title": "Redes", "rel": "03 Recursos/Conceitos/Redes.md", "chars": 2500, "cards": 3})]);
                return;
            }
            match l.call("estudo_notas", json!({"q": busca_nota.peek().clone()})).await {
                Ok(v) => notas.set(v["notes"].as_array().cloned().unwrap_or_default()),
                Err(e) => erro.set(Some(e)),
            }
        });
    };
    let carregar_lacunas = move || {
        spawn(async move {
            let l = link.peek().clone();
            let v = if l.is_preview() { sample_gaps() } else {
                match l.call("estudo_lacunas", json!({})).await {
                    Ok(v) => v,
                    Err(e) => { erro.set(Some(e)); Value::Null }
                }
            };
            lacunas.set(v);
        });
    };
    use_hook(recarregar);
    let mut trocar = move |a: &str| {
        aba.set(a.to_string());
        erro.set(None);
        aviso.set(None);
        match a {
            "cartoes" => carregar_lista(),
            "gerar" => carregar_notas(),
            "lacunas" => carregar_lacunas(),
            _ => recarregar(),
        }
    };
    let revisar = move |id: i64, nota: i64| {
        spawn(async move {
            let l = link.peek().clone();
            if !l.is_preview() {
                if let Err(e) = l.call("estudo_revisar", json!({"id": id, "nota": nota, "en": en})).await {
                    erro.set(Some(e));
                }
            }
            recarregar();
        });
    };
    let gerar = move |op: &'static str, arg: Value| {
        spawn(async move {
            ocupado.set(true);
            aviso.set(None);
            erro.set(None);
            let l = link.peek().clone();
            let r = if l.is_preview() { Ok(json!({"source": "x.md", "source_title": "X", "drafts": [{"front": "O que é FSRS?", "back": "Agendador de repetição espaçada.", "origin": "rule"}], "notice": null})) } else { l.call(op, arg).await };
            match r {
                Ok(Value::Null) => {}
                Ok(v) => {
                    let n = v["drafts"].as_array().map(|a| a.len()).unwrap_or(0);
                    marcados.set(vec![true; n]);
                    aviso.set(v["notice"].as_str().map(String::from));
                    gerado.set(v);
                }
                Err(e) => erro.set(Some(e)),
            }
            ocupado.set(false);
        });
    };
    let salvar = move || {
        let g = gerado.peek().clone();
        let m = marcados.peek().clone();
        let escolhidos: Vec<Value> = g["drafts"].as_array().map(|a| a.iter().zip(m.iter()).filter(|(_, on)| **on).map(|(d, _)| d.clone()).collect()).unwrap_or_default();
        if escolhidos.is_empty() {
            return;
        }
        spawn(async move {
            let l = link.peek().clone();
            let r = if l.is_preview() { Ok(json!({"added": escolhidos.len()})) } else {
                l.call("estudo_salvar", json!({"source": s(&g, "source"), "source_title": s(&g, "source_title"), "drafts": escolhidos})).await
            };
            match r {
                Ok(v) => {
                    let n = v["added"].as_i64().unwrap_or(0);
                    aviso.set(Some(format!("{n} {}", tr(en, "cartão(ões) salvo(s). Eles entram na fila de Revisar.", "card(s) saved. They join the Review queue."))));
                    gerado.set(Value::Null);
                    carregar_notas();
                }
                Err(e) => erro.set(Some(e)),
            }
        });
    };
    let agir = move |op: &'static str, arg: Value| {
        spawn(async move {
            let l = link.peek().clone();
            if !l.is_preview() {
                if let Err(e) = l.call(op, arg).await {
                    erro.set(Some(e));
                }
            }
            carregar_lista();
        });
    };

    let v = dados.read().clone();
    let st = &v["stats"];
    let cards = v["queue"]["cards"].as_array().cloned().unwrap_or_default();
    let atual = cards.first().cloned();
    let aba_now = aba.read().clone();
    let (novo_f, novo_b) = novo.read().clone();
    let linha_stats = format!(
        "{} {} · {} {} · {} {}{}",
        st["due"].as_i64().unwrap_or(0),
        tr(en, "para hoje", "due today"),
        st["reviewed_today"].as_i64().unwrap_or(0),
        tr(en, "revisados hoje", "reviewed today"),
        st["total"].as_i64().unwrap_or(0),
        tr(en, "cartões", "cards"),
        pct(&st["retention_30d"]).map(|p| format!(" · {} {p}", tr(en, "lembrou em 30 dias:", "recalled in 30 days:"))).unwrap_or_default()
    );
    rsx! {
        ListPage { title: tr(en, "Estudo", "Study").to_string(),
            desc: tr(en, "Revisão espaçada (FSRS) dos seus cartões, cartões tirados das notas e de PDFs, e o que falta estudar. Tudo fica neste computador. Para estudar conversando, escreva /tutor <nota> no chat.",
                "Spaced repetition (FSRS) of your cards, cards drawn from notes and PDFs, and what is left to study. Everything stays on this computer. To study by talking, type /tutor <note> in the chat.").to_string(),
            action: None,
            if let Some(e) = erro() { p { class: "bg-err", "{e}" } }
            div { class: "mz-tabs au-tabs",
                for (val, pt, eng) in ABAS {
                    button { class: if aba_now == val { "mz-tab on" } else { "mz-tab" }, key: "{val}", onclick: move |_| trocar(val), {tr(en, pt, eng)} }
                }
            }
            if let Some(a) = aviso() { p { class: "es-note", "{a}" } }
            if aba_now == "revisar" {
                p { class: "es-stats", "{linha_stats}" }
                if let Some(c) = atual {
                    {
                        let id = c["id"].as_i64().unwrap_or(0);
                        let prox: Vec<String> = c["next"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                        let fonte = s(&c, "source_title");
                        let mostrar = *virado.read();
                        rsx! {
                            div { class: "es-card", tabindex: "0", key: "{id}",
                                onkeydown: move |e| {
                                    let k = e.key().to_string();
                                    if !*virado.peek() && (k == " " || k == "Enter") { virado.set(true); }
                                    else if *virado.peek() { if let Some(n) = k.parse::<i64>().ok().filter(|n| (1..=4).contains(n)) { revisar(id, n); } }
                                },
                                div { class: "es-front", {s(&c, "front")} }
                                if mostrar {
                                    div { class: "es-back", {s(&c, "back")} }
                                }
                                if !fonte.is_empty() { div { class: "es-src", "[[{fonte}]]" } }
                            }
                            if mostrar {
                                div { class: "es-rate",
                                    for (n, pt, eng) in NOTAS {
                                        {
                                            let rot = prox.get(n as usize - 1).cloned().unwrap_or_default();
                                            rsx! { button { class: if n == 1 { "btn ghost es-again" } else { "btn ghost" }, key: "{n}", title: format!("{} {n}", tr(en, "Tecla", "Key")), onclick: move |_| revisar(id, n),
                                                span { {tr(en, pt, eng)} } span { class: "es-ivl", "{rot}" } } }
                                        }
                                    }
                                }
                            } else {
                                div { class: "es-rate",
                                    button { class: "btn primary", onclick: move |_| virado.set(true), {tr(en, "Mostrar resposta", "Show answer")} }
                                }
                            }
                            p { class: "es-hint", {tr(en, "Espaço mostra a resposta; 1 a 4 dão a nota. O próximo prazo de cada nota aparece no botão.", "Space shows the answer; 1 to 4 rate it. Each button shows the next interval.")} }
                        }
                    }
                } else {
                    div { class: "bg-empty",
                        b { {tr(en, "Nada para revisar agora", "Nothing to review now")} }
                        p { {if st["total"].as_i64().unwrap_or(0) == 0 { tr(en, "Ainda não há cartões. Gere a partir de uma nota ou de um PDF na aba Gerar.", "No cards yet. Generate them from a note or a PDF in the Generate tab.") } else { tr(en, "Os próximos cartões voltam no prazo que o FSRS calculou.", "The next cards come back when FSRS scheduled them.") }} }
                    }
                }
            }
            if aba_now == "cartoes" {
                div { class: "es-bar",
                    input { class: "inp", value: "{busca}", placeholder: tr(en, "Buscar nos cartões", "Search cards"), oninput: move |e| busca.set(e.value()),
                        onkeydown: move |e| { if e.key() == Key::Enter { carregar_lista(); } } }
                }
                div { class: "es-new",
                    input { class: "inp", value: "{novo_f}", placeholder: tr(en, "Pergunta", "Question"), oninput: move |e| { let b = novo.peek().1.clone(); novo.set((e.value(), b)); } }
                    input { class: "inp", value: "{novo_b}", placeholder: tr(en, "Resposta", "Answer"), oninput: move |e| { let f = novo.peek().0.clone(); novo.set((f, e.value())); } }
                    button { class: "btn ghost sm", onclick: move |_| {
                        let (f, b) = novo.peek().clone();
                        if !f.trim().is_empty() && !b.trim().is_empty() {
                            novo.set((String::new(), String::new()));
                            agir("estudo_criar", json!({"front": f, "back": b}));
                        }
                    }, {tr(en, "Adicionar", "Add")} }
                }
                if lista.read().is_empty() { p { class: "pg-none", {tr(en, "Nenhum cartão", "No cards")} } }
                div { class: "pg-rows",
                    for c in lista.read().iter().cloned() {
                        {
                            let id = c["id"].as_i64().unwrap_or(0);
                            let susp = c["suspended"].as_bool().unwrap_or(false);
                            let ed = editando.read().clone().filter(|e| e.0 == id);
                            let (f0, b0) = (s(&c, "front"), s(&c, "back"));
                            let meta = format!("{}{}{} {}", if s(&c, "source_title").is_empty() { String::new() } else { format!("[[{}]] · ", s(&c, "source_title")) },
                                if c["phase"].as_i64() == Some(0) { tr(en, "novo · ", "new · ").to_string() } else { format!("{} {} · ", c["reps"].as_i64().unwrap_or(0), tr(en, "revisões", "reviews")) },
                                if susp { tr(en, "suspenso", "suspended") } else { "" },
                                pct(&c["retrievability"]).map(|p| format!("{} {p}", tr(en, "lembrança", "recall"))).unwrap_or_default());
                            rsx! {
                                div { class: if susp { "pg-li es-off" } else { "pg-li" }, key: "{id}",
                                    div { class: "pg-lx",
                                        if let Some((_, fe, be)) = ed {
                                            input { class: "inp es-ed", value: "{fe}", oninput: move |e| { if let Some(x) = editando.write().as_mut() { x.1 = e.value(); } } }
                                            input { class: "inp es-ed", value: "{be}", oninput: move |e| { if let Some(x) = editando.write().as_mut() { x.2 = e.value(); } } }
                                        } else {
                                            div { class: "pg-lt", "{f0}" }
                                            div { class: "pg-ld", "{b0}" }
                                        }
                                        div { class: "pg-ld es-meta", "{meta}" }
                                    }
                                    div { class: "pg-lr",
                                        if editando.read().as_ref().is_some_and(|e| e.0 == id) {
                                            button { class: "btn primary sm", onclick: move |_| {
                                                let atual = editando.peek().clone();
                                                if let Some((i, f, b)) = atual { editando.set(None); agir("estudo_editar", json!({"id": i, "front": f, "back": b})); }
                                            }, {tr(en, "Salvar", "Save")} }
                                        } else {
                                            button { class: "icon-btn", title: tr(en, "Editar", "Edit"), onclick: move |_| editando.set(Some((id, f0.clone(), b0.clone()))), {ic("edit")} }
                                            button { class: "icon-btn", title: if susp { tr(en, "Voltar à fila", "Back to the queue") } else { tr(en, "Suspender", "Suspend") }, onclick: move |_| agir("estudo_suspender", json!({"id": id, "on": !susp})), {ic(if susp { "redo" } else { "minus" })} }
                                            button { class: "icon-btn", title: tr(en, "Apagar", "Delete"), onclick: move |_| agir("estudo_apagar", json!({"id": id})), {ic("trash")} }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "gerar" {
                if gerado.read().is_null() {
                    div { class: "es-bar",
                        input { class: "inp", value: "{busca_nota}", placeholder: tr(en, "Buscar nota do vault", "Search a vault note"), oninput: move |e| busca_nota.set(e.value()),
                            onkeydown: move |e| { if e.key() == Key::Enter { carregar_notas(); } } }
                        label { class: "es-chk", title: tr(en, "O texto vai só ao modelo deste computador; sem ele, ficam os cartões da regra.", "The text goes only to this computer's model; without it, the rule-based cards stay."),
                            input { r#type: "checkbox", checked: *modelo.read(), onchange: move |e| modelo.set(e.checked()) }
                            {tr(en, "Modelo local", "Local model")} }
                        button { class: "btn ghost sm", disabled: *ocupado.read(), onclick: move |_| gerar("estudo_gerar_pdf", json!({"modelo": *modelo.peek()})), {ic("note")} {tr(en, "De um PDF…", "From a PDF…")} }
                    }
                    if *ocupado.read() { p { class: "es-stats", {spin()} " " {tr(en, "Gerando rascunhos…", "Generating drafts…")} } }
                    if notas.read().is_empty() && !*ocupado.read() { p { class: "pg-none", {tr(en, "Nenhuma nota de estudo encontrada. Busque pelo nome.", "No study notes found. Search by name.")} } }
                    div { class: "pg-rows",
                        for n in notas.read().iter().cloned() {
                            {
                                let rel = s(&n, "rel");
                                let k = rel.clone();
                                let info = format!("{rel} · {} {}{}", n["chars"].as_i64().unwrap_or(0), tr(en, "caracteres", "characters"),
                                    match n["cards"].as_i64().unwrap_or(0) { 0 => String::new(), c => format!(" · {c} {}", tr(en, "cartões", "cards")) });
                                rsx! {
                                    div { class: "pg-li", key: "{k}",
                                        div { class: "pg-lx", div { class: "pg-lt", {s(&n, "title")} } div { class: "pg-ld", "{info}" } }
                                        div { class: "pg-lr", button { class: "btn ghost sm", disabled: *ocupado.read(), onclick: move |_| gerar("estudo_gerar_nota", json!({"rel": rel.clone(), "modelo": *modelo.peek()})), {tr(en, "Gerar", "Generate")} } }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    {
                        let g = gerado.read().clone();
                        let drafts = g["drafts"].as_array().cloned().unwrap_or_default();
                        let n_on = marcados.read().iter().filter(|m| **m).count();
                        let n_drafts = drafts.len();
                        let fonte_g = s(&g, "source_title");
                        rsx! {
                            div { class: "es-bar",
                                span { class: "es-stats", "{n_drafts} " {tr(en, "rascunhos de", "drafts from")} " [[{fonte_g}]]" }
                                button { class: "btn ghost sm", onclick: move |_| gerado.set(Value::Null), {tr(en, "Descartar", "Discard")} }
                                button { class: "btn primary sm", disabled: n_on == 0, onclick: move |_| salvar(), {format!("{} {n_on}", tr(en, "Salvar", "Save"))} }
                            }
                            div { class: "pg-rows",
                                for (i, d) in drafts.iter().enumerate() {
                                    {
                                        let on = marcados.read().get(i).copied().unwrap_or(false);
                                        let origem = if s(d, "origin") == "model" { tr(en, "modelo local", "local model") } else { tr(en, "regra", "rule") };
                                        rsx! {
                                            label { class: if on { "pg-li es-draft" } else { "pg-li es-draft es-off" }, key: "{i}",
                                                input { r#type: "checkbox", checked: on, onchange: move |e| { if let Some(m) = marcados.write().get_mut(i) { *m = e.checked(); } } }
                                                div { class: "pg-lx", div { class: "pg-lt", {s(d, "front")} } div { class: "pg-ld", {s(d, "back")} } div { class: "pg-ld es-meta", "{origem}" } }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "lacunas" {
                {
                    let g = lacunas.read().clone();
                    let areas = g["areas"].as_array().cloned().unwrap_or_default();
                    let sug = g["suggestions"].as_array().cloned().unwrap_or_default();
                    let resumo = format!("{} {} · {} {} · {} {}", g["summary"]["notes"].as_i64().unwrap_or(0), tr(en, "notas lidas", "notes read"),
                        g["summary"]["missing_notes"].as_i64().unwrap_or(0), tr(en, "tópicos citados sem nota", "linked topics with no note"),
                        g["summary"]["sources_with_cards"].as_i64().unwrap_or(0), tr(en, "fontes com cartões", "sources with cards"));
                    rsx! {
                        if g.is_null() { p { class: "es-stats", {spin()} } } else {
                            p { class: "es-stats", "{resumo}" }
                            div { class: "es-areas",
                                for a in areas.iter() {
                                    {
                                        let notas_n = a["notes"].as_i64().unwrap_or(0).max(1);
                                        let com = a["with_cards"].as_i64().unwrap_or(0);
                                        let largura = (com as f64 / notas_n as f64 * 100.0).round();
                                        let nome = s(a, "area");
                                        let det = format!("{com}/{notas_n} {}{}", tr(en, "com cartões", "with cards"), pct(&a["retention"]).map(|p| format!(" · {} {p}", tr(en, "lembrança", "recall"))).unwrap_or_default());
                                        rsx! {
                                            div { class: "es-area", key: "{nome}",
                                                div { class: "es-an", "{nome}" }
                                                div { class: "es-track", div { class: "es-fill", style: "width: {largura}%" } }
                                                div { class: "es-ad", "{det}" }
                                            }
                                        }
                                    }
                                }
                            }
                            if sug.is_empty() { p { class: "pg-none", {tr(en, "Nenhuma lacuna visível no vault agora.", "No visible gaps in the vault right now.")} } }
                            div { class: "pg-rows",
                                for (i, x) in sug.iter().enumerate() {
                                    {
                                        let (t, d) = sugestao_texto(en, x);
                                        let kind = s(x, "kind");
                                        let (rel, titulo) = (s(x, "rel"), s(x, "title"));
                                        rsx! {
                                            div { class: "pg-li", key: "{i}",
                                                div { class: "pg-lx", div { class: "pg-lt", "{t}" } div { class: "pg-ld", "{d}" } }
                                                div { class: "pg-lr",
                                                    if (kind == "no_cards" || kind == "shallow_note") && !rel.is_empty() {
                                                        button { class: "btn ghost sm", onclick: move |_| { aba.set("gerar".into()); gerar("estudo_gerar_nota", json!({"rel": rel.clone(), "modelo": *modelo.peek()})); }, {tr(en, "Gerar cartões", "Generate cards")} }
                                                    }
                                                    if kind == "weak" {
                                                        button { class: "btn ghost sm", title: tr(en, "Copia o comando para colar no chat", "Copies the command to paste in the chat"),
                                                            onclick: move |_| { copy_text(&format!("/tutor {titulo}")); aviso.set(Some(tr(en, "Comando copiado: cole no chat para estudar com o tutor.", "Command copied: paste it in the chat to study with the tutor.").to_string())); },
                                                            {ic("copy")} {tr(en, "/tutor", "/tutor")} }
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
    }
}
