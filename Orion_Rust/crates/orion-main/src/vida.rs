//! Página "Vida" (F23): finanças com importação de extrato (OFX e CSV), Google Calendar, monitor de preços e
//! diário noturno.
//!
//! Operações com o núcleo (`orion-server/src/janela_vida.rs`): `vida_financas`, `vida_extrato_escolher`,
//! `vida_extrato_lancar`, `vida_precos`, `vida_preco_criar`, `vida_preco_remover`, `vida_preco_verificar`,
//! `vida_preco_ligar`, `vida_diario`, `vida_diario_salvar`, `vida_diario_apagar`, `vida_agenda`,
//! `vida_agenda_configurar`, `vida_agenda_conectar`, `vida_agenda_desconectar`, `vida_agenda_sincronizar`,
//! `vida_agenda_pausar`, `vida_agenda_criar`.
//!
//! Descrições do banco, títulos de evento e nomes de produto vêm de fora: a janela só mostra, como texto
//! (REGRAS.md: conteúdo externo é dado, não instrução).
use crate::link::Link;
use crate::lista::{ask, ic, s, spin, tr, ListPage};
use chrono::{Local, TimeZone};
use dioxus::prelude::*;
use serde_json::{json, Value};

const CSS: &str = r#"
.vd-form { display: flex; gap: 8px; align-items: center; margin: 4px 0 12px; flex-wrap: wrap; }
.vd-form .inp { flex: 1; min-width: 150px; }
.vd-form .inp.vd-curto { flex: 0 0 120px; min-width: 0; }
.vd-sel, .vd-form select, .vd-tab select { background: #0b0c0e; color: var(--ink2); border: 1px solid rgba(255,255,255,.07); border-radius: 9px; padding: 6px 8px; font: 400 12px var(--font); }
.vd-total { display: flex; align-items: baseline; gap: 12px; margin: 2px 4px 14px; }
.vd-total b { font: 300 30px/1 var(--display); color: var(--ink); letter-spacing: -.01em; }
.vd-total span { font-size: 12.5px; color: var(--mute); }
.vd-mes { display: flex; align-items: center; gap: 4px; margin-left: auto; }
.vd-cats { display: flex; flex-direction: column; gap: 7px; margin: 0 4px 18px; }
.vd-cat { display: grid; grid-template-columns: 120px 1fr 96px; align-items: center; gap: 10px; font-size: 12.5px; color: var(--ink2); }
.vd-cat i { display: block; height: 4px; border-radius: 2px; background: rgba(255,255,255,.08); overflow: hidden; }
.vd-cat i s { display: block; height: 100%; background: var(--ink2); text-decoration: none; }
.vd-cat em { font-style: normal; text-align: right; color: var(--mute); font-family: var(--mono); }
.vd-h { margin: 18px 4px 8px; font: 500 13px var(--font); color: var(--ink); display: flex; align-items: center; gap: 8px; }
.vd-h .vd-sp { flex: 1; }
.vd-lin { display: flex; align-items: center; gap: 10px; padding: 9px 12px; font-size: 12.5px; color: var(--ink2); }
.vd-lin + .vd-lin { border-top: 1px solid rgba(255,255,255,.05); }
.vd-lin .vd-d { flex: none; width: 76px; color: var(--mute); font-family: var(--mono); font-size: 11.5px; }
.vd-lin .vd-x { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vd-lin .vd-v { flex: none; font-family: var(--mono); color: var(--ink); }
.vd-lin .vd-v.in { color: var(--mute); }
.vd-lin.off { opacity: .45; }
.vd-tag { flex: none; font-size: 10.5px; padding: 1px 7px; border-radius: 99px; border: 1px solid rgba(255,255,255,.1); color: var(--mute); }
.vd-tag.acc { color: var(--acc); border-color: rgba(255,255,255,.14); }
.vd-prev { max-height: 420px; overflow: auto; }
.vd-resumo { margin: 0 4px 10px; font-size: 12.5px; color: var(--mute); line-height: 1.6; }
.vd-spark { display: block; width: 120px; height: 28px; flex: none; }
.vd-spark polyline { fill: none; stroke: var(--ink2); stroke-width: 1.4; }
.vd-humor { display: flex; gap: 4px; align-items: flex-end; height: 46px; margin: 4px 4px 14px; }
.vd-humor i { flex: 1; max-width: 14px; border-radius: 3px 3px 0 0; background: rgba(255,255,255,.16); }
.vd-humor i.pos { background: var(--ink2); }
.vd-humor i.neg { background: #4a4f57; }
.vd-texto { width: 100%; min-height: 220px; resize: vertical; background: #0b0c0e; color: var(--ink); border: 1px solid rgba(255,255,255,.07); border-radius: 12px; padding: 14px; font: 400 14px/1.6 var(--font); box-sizing: border-box; }
.vd-pergunta { margin: 4px 4px 10px; font: 400 15px var(--display); color: var(--ink2); }
.vd-ok { margin: 0 4px 12px; font-size: 12.5px; color: var(--mute); }
.vd-aviso { margin: 0 0 12px; padding: 10px 12px; border-radius: 10px; font-size: 12.5px; color: var(--ink2); border: 1px solid rgba(255,255,255,.08); line-height: 1.5; }
.vd-dia { margin: 14px 4px 6px; font: 500 11px var(--font); letter-spacing: .04em; color: var(--mute); text-transform: uppercase; }
"#;

const ABAS: [(&str, &str, &str); 4] = [("financas", "Finanças", "Money"), ("agenda", "Agenda", "Calendar"), ("precos", "Preços", "Prices"), ("diario", "Diário", "Journal")];
const CATEGORIAS: [&str; 11] = ["mercado", "transporte", "alimentação", "moradia", "saúde", "lazer", "contas", "compras", "educação", "transferências", "outros"];
const MESES: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// "R$ 1.234,56" a partir de centavos.
pub fn reais(cents: i64) -> String {
    let neg = cents < 0;
    let c = cents.abs();
    let inteiro = (c / 100).to_string();
    let mut com_pontos = String::new();
    for (k, ch) in inteiro.chars().enumerate() {
        if k > 0 && (inteiro.len() - k).is_multiple_of(3) {
            com_pontos.push('.');
        }
        com_pontos.push(ch);
    }
    format!("{}R$ {com_pontos},{:02}", if neg { "-" } else { "" }, c % 100)
}

/// Pontos da linha do histórico de preços (120 × 28).
pub fn sparkline(hist: &[i64]) -> String {
    if hist.len() < 2 {
        return String::new();
    }
    let (min, max) = (*hist.iter().min().unwrap_or(&0), *hist.iter().max().unwrap_or(&0));
    let faixa = (max - min).max(1) as f64;
    let passo = 118.0 / (hist.len() - 1) as f64;
    hist.iter().enumerate().map(|(i, v)| format!("{:.1},{:.1}", 1.0 + i as f64 * passo, 26.0 - (*v - min) as f64 / faixa * 24.0)).collect::<Vec<_>>().join(" ")
}

/// "2026-12-21" + "10:30" no fuso deste computador → RFC 3339 com fuso (o que o Google pede).
pub fn rfc3339_local(dia: &str, hora: &str) -> Option<String> {
    let d = chrono::NaiveDate::parse_from_str(dia.trim(), "%Y-%m-%d").ok()?;
    let h = chrono::NaiveTime::parse_from_str(hora.trim(), "%H:%M").ok()?;
    Local.from_local_datetime(&d.and_time(h)).earliest().map(|x| x.to_rfc3339())
}

fn data_hora(ts: f64) -> (String, String) {
    match Local.timestamp_opt(ts as i64, 0).single() {
        Some(d) => (d.format("%Y-%m-%d").to_string(), d.format("%H:%M").to_string()),
        None => (String::new(), String::new()),
    }
}

/// Rótulo da fonte da categoria na prévia.
pub fn fonte_categoria(en: bool, f: &str) -> &'static str {
    match (f, en) {
        ("aprendida", false) => "você já corrigiu",
        ("lançada", false) => "a que você lançou",
        ("regra", false) => "por palavra",
        ("modelo", false) => "modelo local",
        ("aprendida", true) => "you corrected",
        ("lançada", true) => "as you logged it",
        ("regra", true) => "by keyword",
        ("modelo", true) => "local model",
        _ => "",
    }
}

#[component]
pub fn Vida(link: Signal<Link>, en: bool) -> Element {
    let hoje = Local::now().date_naive();
    let mut aba = use_signal(|| "financas".to_string());
    let mut erro = use_signal(|| None::<String>);
    let mut aviso = use_signal(|| None::<String>);
    let mut ocupado = use_signal(|| false);
    // finanças
    let mut fin = use_signal(|| Value::Null);
    let mut mes = use_signal(|| (chrono::Datelike::year(&hoje), chrono::Datelike::month(&hoje)));
    let mut previa = use_signal(|| Value::Null);
    // preços
    let mut precos = use_signal(|| Value::Null);
    let mut p_item = use_signal(String::new);
    let mut p_url = use_signal(String::new);
    let mut p_alvo = use_signal(String::new);
    // agenda
    let mut ag = use_signal(|| Value::Null);
    let mut g_id = use_signal(String::new);
    let mut g_chave = use_signal(String::new);
    let mut e_titulo = use_signal(String::new);
    let mut e_dia = use_signal(|| hoje.to_string());
    let mut e_ini = use_signal(|| "10:00".to_string());
    let mut e_fim = use_signal(|| "11:00".to_string());
    let mut e_local = use_signal(String::new);
    let mut confirmar_evento = use_signal(|| false);
    // diário
    let mut di = use_signal(|| Value::Null);
    let mut d_dia = use_signal(|| hoje.to_string());
    let mut d_texto = use_signal(String::new);
    let mut d_caps = use_signal(|| 0i64);

    let recarregar = move || {
        spawn(async move {
            let l = link.peek().clone();
            if l.is_preview() {
                return;
            }
            match aba.peek().as_str() {
                "financas" => {
                    let (a, m) = *mes.peek();
                    if let Some(v) = ask(&l, "vida_financas", json!({"ano": a, "mes": m})).await {
                        fin.set(v);
                    }
                }
                "precos" => {
                    if let Some(v) = ask(&l, "vida_precos", json!({})).await {
                        precos.set(v);
                    }
                }
                "agenda" => {
                    if let Some(v) = ask(&l, "vida_agenda", json!({})).await {
                        ag.set(v);
                    }
                }
                "diario" => {
                    let Some(v) = ask(&l, "vida_diario", json!({"dia": d_dia.peek().clone()})).await else { return };
                    d_texto.set(v["entrada"]["texto"].as_str().unwrap_or("").to_string());
                    di.set(v);
                }
                _ => {}
            }
        });
    };
    use_hook(recarregar);
    // o login do Google termina no navegador: enquanto estiver em andamento, relê a cada 3 s
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            if *aba.peek() == "agenda" && ag.peek()["estado"]["login"].as_bool() == Some(true) {
                recarregar();
            }
        }
    });
    let agir = move |op: &'static str, arg: Value, ok: Option<&'static str>| {
        spawn(async move {
            let l = link.peek().clone();
            ocupado.set(true);
            match l.call(op, arg).await {
                Ok(_) => {
                    erro.set(None);
                    aviso.set(ok.map(String::from));
                }
                Err(e) => erro.set(Some(e)),
            }
            ocupado.set(false);
            recarregar();
        });
    };
    let escolher_extrato = move |_| {
        spawn(async move {
            let l = link.peek().clone();
            ocupado.set(true);
            match l.call("vida_extrato_escolher", json!({})).await {
                Ok(v) if !v.is_null() => {
                    erro.set(None);
                    previa.set(v);
                }
                Ok(_) => {}
                Err(e) => erro.set(Some(e)),
            }
            ocupado.set(false);
        });
    };
    let lancar = move |_| {
        spawn(async move {
            let p = previa.peek().clone();
            let linhas: Vec<Value> = arr(&p["linhas"])
                .into_iter()
                .filter(|x| x["incluir"].as_bool().unwrap_or(false))
                .map(|x| {
                    json!({"data": x["data"], "descricao": x["descricao"], "cents": x["cents"], "categoria": x["categoria"], "sugerida": x["sugerida"],
                        "ext_id": x["ext_id"], "conciliar_com": x["conciliado_com"]["id"]})
                })
                .collect();
            let l = link.peek().clone();
            ocupado.set(true);
            match l.call("vida_extrato_lancar", json!({"conta": p["conta"], "linhas": linhas, "confirmado": true})).await {
                Ok(r) => {
                    erro.set(None);
                    previa.set(Value::Null);
                    let a = r["aprendidas"].as_u64().unwrap_or(0);
                    aviso.set(Some(format!(
                        "{} {}, {} {}, {} {}{}",
                        r["lancadas"].as_u64().unwrap_or(0), tr(en, "lançados", "added"),
                        r["conciliadas"].as_u64().unwrap_or(0), tr(en, "conferidos com o que você já tinha lançado", "matched to what you had entered"),
                        r["puladas"].as_u64().unwrap_or(0), tr(en, "já estavam", "already there"),
                        if a > 0 { format!(", {a} {}", tr(en, "categorias aprendidas", "categories learned")) } else { String::new() }
                    )));
                }
                Err(e) => erro.set(Some(e)),
            }
            ocupado.set(false);
            recarregar();
        });
    };
    let salvar_diario = move |_| {
        spawn(async move {
            let l = link.peek().clone();
            ocupado.set(true);
            let caps = *d_caps.peek();
            let arg = json!({"dia": d_dia.peek().clone(), "texto": d_texto.peek().clone(), "capsula_dias": if caps > 0 { json!(caps) } else { Value::Null }});
            match l.call("vida_diario_salvar", arg).await {
                Ok(r) => {
                    erro.set(None);
                    d_caps.set(0);
                    let caps_txt = if r["capsula"].is_null() { String::new() } else { format!(" {}", tr(en, "Cápsula guardada.", "Time capsule saved.")) };
                    aviso.set(Some(format!("{} {} ({}).{caps_txt}", tr(en, "Salvo. Humor:", "Saved. Mood:"), s(&r, "rotulo"), s(&r, "fonte"))));
                }
                // sem reler: a releitura trocaria o que você escreveu pelo que está salvo
                Err(e) => {
                    erro.set(Some(e));
                    ocupado.set(false);
                    return;
                }
            }
            ocupado.set(false);
            recarregar();
        });
    };

    let aba_now = aba.read().clone();
    let ocup = *ocupado.read();
    rsx! {
        style { {CSS} }
        ListPage { title: tr(en, "Vida", "Life").to_string(), desc: tr(en, "Finanças, agenda, preços e diário. Tudo fica neste computador; extrato e diário nunca vão a provedor de nuvem.", "Money, calendar, prices and journal. Everything stays on this computer; statements and journal never go to a cloud provider.").to_string(), action: None,
            if let Some(e) = erro() { p { class: "bg-err", "{e}" } }
            if let Some(a) = aviso() { p { class: "vd-ok", "{a}" } }
            div { class: "mz-tabs au-tabs",
                for (val, pt, eng) in ABAS {
                    {
                        let on = aba_now == val;
                        rsx! { button { class: if on { "mz-tab on" } else { "mz-tab" }, key: "{val}", onclick: move |_| { aba.set(val.to_string()); erro.set(None); aviso.set(None); recarregar(); }, {tr(en, pt, eng)} } }
                    }
                }
            }
            if aba_now == "financas" {
                {
                    let v = fin.read().clone();
                    let total = v["resumo"]["total_cents"].as_i64().unwrap_or(0);
                    let cats: Vec<(String, i64)> = v["resumo"]["por_categoria"].as_object().map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_i64().unwrap_or(0))).collect()).unwrap_or_default();
                    let maior = cats.iter().map(|(_, x)| *x).max().unwrap_or(1).max(1);
                    let (ano, m) = *mes.read();
                    let p = previa.read().clone();
                    rsx! {
                        div { class: "vd-total",
                            b { {reais(total)} }
                            span { {format!("{} {} {ano}", tr(en, "gastos em", "spent in"), (if en { MONTHS } else { MESES })[(m as usize).saturating_sub(1) % 12])} }
                            div { class: "vd-mes",
                                button { class: "icon-btn", title: tr(en, "Mês anterior", "Previous month"), onclick: move |_| { let (a, m) = *mes.peek(); mes.set(if m == 1 { (a - 1, 12) } else { (a, m - 1) }); recarregar(); }, "‹" }
                                button { class: "icon-btn", title: tr(en, "Próximo mês", "Next month"), onclick: move |_| { let (a, m) = *mes.peek(); mes.set(if m == 12 { (a + 1, 1) } else { (a, m + 1) }); recarregar(); }, "›" }
                            }
                        }
                        if !cats.is_empty() {
                            div { class: "vd-cats",
                                for (c, x) in cats.iter() {
                                    div { class: "vd-cat", key: "{c}",
                                        span { "{c}" }
                                        i { s { style: "width:{x * 100 / maior}%" } }
                                        em { {reais(*x)} }
                                    }
                                }
                            }
                        }
                        div { class: "vd-h",
                            {tr(en, "Extrato do banco", "Bank statement")}
                            span { class: "vd-sp" }
                            if ocup { {spin()} }
                            if p.is_null() {
                                button { class: "btn primary sm", disabled: ocup, onclick: escolher_extrato, {tr(en, "Importar OFX ou CSV", "Import OFX or CSV")} }
                            }
                        }
                        if p.is_null() {
                            p { class: "vd-resumo", {tr(en, "O Orion lê o arquivo aqui, sugere a categoria (por palavra, pelo que você já corrigiu e, se houver, pelo modelo local), confere com o que você lançou à mão e só grava depois que você marcar as linhas e clicar em Lançar.", "Orion reads the file here, suggests a category (by keyword, by what you corrected before and, if available, by the local model), matches what you entered by hand and only saves after you tick the lines and click Add.")} }
                        } else {
                            {
                                let linhas = arr(&p["linhas"]);
                                let marcadas = linhas.iter().filter(|x| x["incluir"].as_bool().unwrap_or(false)).count();
                                let t = &p["totais"];
                                rsx! {
                                    p { class: "vd-resumo",
                                        {format!("{} · {} {} · {} {} {} · {} {} · {} {} · {} {}, {} {}, {} {}",
                                            s(&p, "arquivo"), s(&p, "banco"), s(&p, "conta"), s(&p, "de"), tr(en, "a", "to"), s(&p, "ate"),
                                            tr(en, "gastos", "spent"), reais(t["gastos_cents"].as_i64().unwrap_or(0)),
                                            tr(en, "entradas", "income"), reais(t["entradas_cents"].as_i64().unwrap_or(0)),
                                            t["novos"], tr(en, "novos", "new"), t["conciliados"], tr(en, "já lançados à mão", "entered by hand"), t["duplicados"], tr(en, "já importados", "already imported"))}
                                        if p["sinal_invertido"].as_bool() == Some(true) { {format!(" · {}", tr(en, "fatura de cartão: valor positivo lido como gasto", "card statement: positive amount read as spending"))} }
                                        if p["modelo_local"].as_bool() != Some(true) { {format!(" · {}", tr(en, "sem modelo local, o que a regra não pegou fica em outros", "no local model, what the rules miss stays as other"))} }
                                    }
                                    div { class: "bg-list vd-prev",
                                        for (k, x) in linhas.iter().enumerate() {
                                            {
                                                let gasto = s(x, "tipo") == "gasto";
                                                let incluir = x["incluir"].as_bool().unwrap_or(false);
                                                let estado = s(x, "estado");
                                                let cat = s(x, "categoria");
                                                let fonte = fonte_categoria(en, &s(x, "fonte_categoria"));
                                                rsx! {
                                                    div { class: if incluir || !gasto { "vd-lin" } else { "vd-lin off" }, key: "{k}",
                                                        input { r#type: "checkbox", checked: incluir, disabled: !gasto || estado == "duplicado",
                                                            onchange: move |e| { let on = e.checked(); previa.write()["linhas"][k]["incluir"] = json!(on); } }
                                                        span { class: "vd-d", {s(x, "data")} }
                                                        span { class: "vd-x", title: "{fonte}", {s(x, "descricao")} }
                                                        if estado == "conciliado" { span { class: "vd-tag acc", {tr(en, "já lançado", "entered")} } }
                                                        if estado == "duplicado" { span { class: "vd-tag", {tr(en, "já importado", "imported")} } }
                                                        if gasto {
                                                            select { class: "vd-sel", value: "{cat}", onchange: move |e| { previa.write()["linhas"][k]["categoria"] = json!(e.value()); },
                                                                for c in CATEGORIAS { option { value: "{c}", key: "{c}", "{c}" } }
                                                            }
                                                        } else {
                                                            span { class: "vd-tag", {tr(en, "entrada", "income")} }
                                                        }
                                                        span { class: if gasto { "vd-v" } else { "vd-v in" }, {reais(x["cents"].as_i64().unwrap_or(0))} }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    div { class: "vd-form",
                                        span { class: "vd-sp" }
                                        button { class: "btn ghost sm", onclick: move |_| previa.set(Value::Null), {tr(en, "Cancelar", "Cancel")} }
                                        button { class: "btn primary sm", disabled: marcadas == 0 || ocup, onclick: lancar, {format!("{} {marcadas}", tr(en, "Lançar", "Add"))} }
                                    }
                                }
                            }
                        }
                        div { class: "vd-h", {tr(en, "Lançamentos do mês", "This month's entries")} }
                        if arr(&v["lancamentos"]).is_empty() {
                            div { class: "pg-none", {tr(en, "Nada lançado neste mês. Diga \"gastei 30 no mercado\" na conversa ou importe o extrato.", "Nothing this month. Say \"I spent 30 at the market\" in the chat or import a statement.")} }
                        } else {
                            div { class: "bg-list",
                                for x in arr(&v["lancamentos"]).iter() {
                                    div { class: "vd-lin", key: "{x[\"id\"]}",
                                        span { class: "vd-d", {s(x, "dia")} }
                                        span { class: "vd-x", {s(x, "descricao")} }
                                        if x["conferido"].as_bool() == Some(true) { span { class: "vd-tag", title: tr(en, "Conferido com o extrato", "Matched with the statement"), {ic("check")} } }
                                        span { class: "vd-tag", {s(x, "categoria")} }
                                        span { class: "vd-v", {reais(x["cents"].as_i64().unwrap_or(0))} }
                                    }
                                }
                            }
                        }
                        if !arr(&v["contas"]).is_empty() {
                            div { class: "vd-h", {tr(en, "Contas abertas", "Open bills")} }
                            div { class: "bg-list",
                                for c in arr(&v["contas"]).iter() {
                                    div { class: "vd-lin", key: "{c[\"id\"]}",
                                        span { class: "vd-d", {s(c, "due")} }
                                        span { class: "vd-x", {s(c, "description")} }
                                        span { class: "vd-v", {reais(c["cents"].as_i64().unwrap_or(0))} }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "agenda" {
                {
                    let v = ag.read().clone();
                    let e = v["estado"].clone();
                    let configurado = e["configurado"].as_bool().unwrap_or(false);
                    let conectado = e["conectado"].as_bool().unwrap_or(false);
                    let pausado = e["pausado"].as_bool().unwrap_or(false);
                    let login = e["login"].as_bool().unwrap_or(false);
                    let eventos = arr(&v["eventos"]);
                    let ultima = e["ultima_sync"].as_f64().map(|t| data_hora(t).1).unwrap_or_default();
                    rsx! {
                        if v["panico"].as_bool() == Some(true) { p { class: "vd-aviso", {tr(en, "Modo pânico ligado: a agenda não sincroniza.", "Panic mode is on: the calendar does not sync.")} } }
                        if v["offline"].as_bool() == Some(true) { p { class: "vd-aviso", {tr(en, "Modo offline: a agenda mostra a última cópia e não sincroniza.", "Offline mode: the calendar shows the last copy and does not sync.")} } }
                        if !s(&e, "erro").is_empty() { p { class: "bg-err", {s(&e, "erro")} } }
                        if !conectado {
                            p { class: "vd-aviso", {tr(en, "Desligado até você conectar. O Orion usa a API oficial do Google Calendar com o seu próprio cliente OAuth (gratuito): crie um projeto no Google Cloud, ligue a Google Calendar API, crie uma credencial OAuth do tipo \"App para computador\" e cole o ID aqui. Só o token de renovação fica, no cofre do sistema.", "Off until you connect. Orion uses the official Google Calendar API with your own (free) OAuth client: create a Google Cloud project, enable the Google Calendar API, create a \"Desktop app\" OAuth credential and paste the ID here. Only the refresh token is kept, in the system vault.")} }
                            div { class: "vd-form",
                                input { class: "inp", value: "{g_id}", spellcheck: "false", placeholder: if configurado { tr(en, "ID do cliente salvo (cole outro para trocar)", "Client ID saved (paste another to replace)") } else { tr(en, "ID do cliente (…apps.googleusercontent.com)", "Client ID (…apps.googleusercontent.com)") }, oninput: move |ev| g_id.set(ev.value()) }
                                input { class: "inp", r#type: "password", value: "{g_chave}", placeholder: tr(en, "Chave do cliente (se o Google mostrou)", "Client secret (if Google showed one)"), oninput: move |ev| g_chave.set(ev.value()) }
                                button { class: "btn ghost sm", disabled: g_id.read().trim().is_empty(), onclick: move |_| {
                                    let arg = json!({"client_id": g_id.peek().clone(), "client_secret": g_chave.peek().clone()});
                                    g_id.set(String::new());
                                    g_chave.set(String::new());
                                    agir("vida_agenda_configurar", arg, Some(tr(en, "Cliente salvo no cofre do sistema.", "Client saved in the system vault.")));
                                }, {tr(en, "Salvar", "Save")} }
                            }
                            div { class: "vd-form",
                                button { class: "btn primary sm", disabled: !configurado || login || ocup, onclick: move |_| agir("vida_agenda_conectar", json!({}), None), {tr(en, "Conectar conta do Google", "Connect Google account")} }
                                if login { {spin()} span { class: "vd-resumo", {tr(en, "Termine o login no navegador (até 5 minutos).", "Finish signing in in the browser (up to 5 minutes).")} } }
                            }
                        } else {
                            div { class: "vd-h",
                                {format!("{} {}", tr(en, "Conectada:", "Connected:"), if s(&e, "conta").is_empty() { tr(en, "conta do Google", "Google account").to_string() } else { s(&e, "conta") })}
                                span { class: "vd-sp" }
                                if !ultima.is_empty() { span { class: "vd-tag", {format!("{} {ultima}", tr(en, "sincronizada às", "synced at"))} } }
                                if ocup { {spin()} }
                                button { class: "btn ghost sm", disabled: ocup, onclick: move |_| agir("vida_agenda_sincronizar", json!({}), None), {tr(en, "Sincronizar", "Sync")} }
                                button { class: "btn ghost sm", onclick: move |_| agir("vida_agenda_pausar", json!({"pausado": !pausado}), None), {if pausado { tr(en, "Retomar", "Resume") } else { tr(en, "Pausar", "Pause") }} }
                                button { class: "btn ghost sm", onclick: move |_| agir("vida_agenda_desconectar", json!({}), Some(tr(en, "Conta desconectada e cópia apagada.", "Account disconnected and copy deleted."))), {tr(en, "Desconectar", "Disconnect")} }
                            }
                            if pausado { p { class: "vd-aviso", {tr(en, "Sincronização pausada: a página mostra a última cópia.", "Sync paused: the page shows the last copy.")} } }
                            if eventos.is_empty() {
                                div { class: "pg-none", {tr(en, "Nenhum evento nos próximos 14 dias.", "No events in the next 14 days.")} }
                            } else {
                                {
                                    let mut dia_anterior = String::new();
                                    rsx! {
                                        for (k, ev) in eventos.iter().enumerate() {
                                            {
                                                let (dia, hora) = data_hora(ev["inicio"].as_f64().unwrap_or(0.0));
                                                let (_, fim) = data_hora(ev["fim"].as_f64().unwrap_or(0.0));
                                                let novo_dia = dia != dia_anterior;
                                                dia_anterior = dia.clone();
                                                let quando = if ev["dia_todo"].as_bool() == Some(true) { tr(en, "dia todo", "all day").to_string() } else { format!("{hora}–{fim}") };
                                                rsx! {
                                                    div { key: "{k}",
                                                        if novo_dia { div { class: "vd-dia", "{dia}" } }
                                                        div { class: "bg-list",
                                                            div { class: "vd-lin",
                                                                span { class: "vd-d", "{quando}" }
                                                                span { class: "vd-x", {s(ev, "titulo")} }
                                                                if !s(ev, "local").is_empty() { span { class: "vd-tag", {s(ev, "local")} } }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "vd-h", {tr(en, "Novo evento", "New event")} }
                            div { class: "vd-form",
                                input { class: "inp", value: "{e_titulo}", maxlength: "200", placeholder: tr(en, "Título", "Title"), oninput: move |ev| { e_titulo.set(ev.value()); confirmar_evento.set(false); } }
                                input { class: "inp vd-curto", r#type: "date", value: "{e_dia}", oninput: move |ev| { e_dia.set(ev.value()); confirmar_evento.set(false); } }
                                input { class: "inp vd-curto", r#type: "time", value: "{e_ini}", oninput: move |ev| { e_ini.set(ev.value()); confirmar_evento.set(false); } }
                                input { class: "inp vd-curto", r#type: "time", value: "{e_fim}", oninput: move |ev| { e_fim.set(ev.value()); confirmar_evento.set(false); } }
                            }
                            div { class: "vd-form",
                                input { class: "inp", value: "{e_local}", maxlength: "300", placeholder: tr(en, "Local (opcional)", "Location (optional)"), oninput: move |ev| e_local.set(ev.value()) }
                                if !*confirmar_evento.read() {
                                    button { class: "btn ghost sm", disabled: e_titulo.read().trim().is_empty(), onclick: move |_| confirmar_evento.set(true), {tr(en, "Criar", "Create")} }
                                } else {
                                    span { class: "vd-resumo", {format!("{} «{}» {} {} {}–{}?", tr(en, "Criar", "Create"), e_titulo.read(), tr(en, "em", "on"), e_dia.read(), e_ini.read(), e_fim.read())} }
                                    button { class: "btn ghost sm", onclick: move |_| confirmar_evento.set(false), {tr(en, "Não", "No")} }
                                    button { class: "btn primary sm", disabled: ocup, onclick: move |_| {
                                        let (dia, a, b) = (e_dia.peek().clone(), e_ini.peek().clone(), e_fim.peek().clone());
                                        match (rfc3339_local(&dia, &a), rfc3339_local(&dia, &b)) {
                                            (Some(ini), Some(fim)) => {
                                                let arg = json!({"titulo": e_titulo.peek().clone(), "inicio": ini, "fim": fim, "local": e_local.peek().clone()});
                                                e_titulo.set(String::new());
                                                e_local.set(String::new());
                                                confirmar_evento.set(false);
                                                agir("vida_agenda_criar", arg, Some(tr(en, "Evento criado na sua agenda do Google.", "Event created in your Google calendar.")));
                                            }
                                            _ => erro.set(Some(tr(en, "Data ou hora inválida.", "Invalid date or time.").to_string())),
                                        }
                                    }, {tr(en, "Confirmar", "Confirm")} }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "precos" {
                {
                    let itens = arr(&precos.read()["itens"]);
                    rsx! {
                        div { class: "vd-form",
                            input { class: "inp", value: "{p_item}", maxlength: "120", placeholder: tr(en, "Produto (ex.: fone XM5)", "Product (e.g. XM5 headphones)"), oninput: move |ev| p_item.set(ev.value()) }
                            input { class: "inp vd-curto", value: "{p_alvo}", inputmode: "decimal", placeholder: tr(en, "Alvo R$ (opcional)", "Target R$ (optional)"), oninput: move |ev| p_alvo.set(ev.value()) }
                        }
                        div { class: "vd-form",
                            input { class: "inp", value: "{p_url}", spellcheck: "false", placeholder: tr(en, "Página do produto (https://…) ou deixe vazio para buscar pelo nome", "Product page (https://…) or leave empty to search by name"), oninput: move |ev| p_url.set(ev.value()) }
                            button { class: "btn primary sm", disabled: p_item.read().trim().is_empty(), onclick: move |_| {
                                let alvo = p_alvo.peek().trim().replace("R$", "").replace('.', "").replace(',', ".").trim().parse::<f64>().ok();
                                let item = p_item.peek().clone();
                                let url = p_url.peek().clone();
                                let consulta = if url.trim().is_empty() { format!("{item} preço") } else { String::new() };
                                p_item.set(String::new());
                                p_url.set(String::new());
                                p_alvo.set(String::new());
                                agir("vida_preco_criar", json!({"item": item, "url": url, "consulta": consulta, "alvo_reais": alvo}), None);
                            }, {tr(en, "Vigiar", "Watch")} }
                        }
                        p { class: "vd-resumo", {tr(en, "Uma leitura por dia. O aviso vem quando o preço chega no alvo, cai 5% ou fica abaixo de tudo o que já foi visto. Com a página, o preço sai dos dados da loja (pela barreira de rede, como os monitores de páginas); sem ela, da busca na web, que usa a cota grátis.", "One reading a day. You get a notice when the price hits the target, drops 5% or goes below everything seen so far. With the page, the price comes from the store's data (through the network barrier, like page monitors); without it, from web search, which uses the free quota.")} }
                        if itens.is_empty() {
                            div { class: "pg-none", {tr(en, "Nenhum produto vigiado.", "No products watched.")} }
                        } else {
                            div { class: "bg-cards",
                                for x in itens.iter() {
                                    {
                                        let id = x["id"].as_i64().unwrap_or(0);
                                        let hist: Vec<i64> = arr(&x["historico"]).iter().filter_map(|h| h["cents"].as_i64()).collect();
                                        let pontos = sparkline(&hist);
                                        let ativo = x["ativo"].as_bool().unwrap_or(true);
                                        let tem_url = !s(x, "url").is_empty();
                                        rsx! {
                                            div { class: "bg-card", key: "{id}",
                                                div { class: "bg-top",
                                                    span { class: "bg-lead", i { class: if ativo { "bg-dot acc" } else { "bg-dot dim" } } }
                                                    div { class: "bg-tx",
                                                        div { class: "bg-t", {s(x, "item")} }
                                                        div { class: "bg-meta",
                                                            if let Some(c) = x["ultimo_cents"].as_i64() { b { {reais(c)} } }
                                                            if let Some(c) = x["minimo_cents"].as_i64() { span { {format!("{} {}", tr(en, "mínimo", "lowest"), reais(c))} } }
                                                            if let Some(c) = x["alvo_cents"].as_i64() { span { {format!("{} {}", tr(en, "alvo", "target"), reais(c))} } }
                                                            span { class: "bg-sum", {if tem_url { s(x, "url") } else { format!("{} «{}»", tr(en, "busca", "search"), s(x, "consulta")) }} }
                                                        }
                                                    }
                                                    if !pontos.is_empty() { svg { class: "vd-spark", view_box: "0 0 120 28", polyline { points: "{pontos}" } } }
                                                    div { class: "bg-act",
                                                        if tem_url { button { class: "btn ghost sm", disabled: ocup, onclick: move |_| agir("vida_preco_verificar", json!({"id": id}), None), {tr(en, "Ler agora", "Check now")} } }
                                                        button { class: "btn ghost sm", onclick: move |_| agir("vida_preco_ligar", json!({"id": id, "on": !ativo}), None), {if ativo { tr(en, "Pausar", "Pause") } else { tr(en, "Retomar", "Resume") }} }
                                                        button { class: "icon-btn", title: tr(en, "Remover", "Remove"), onclick: move |_| agir("vida_preco_remover", json!({"id": id}), None), {ic("trash")} }
                                                    }
                                                }
                                                if !s(x, "erro").is_empty() { p { class: "bg-out", {s(x, "erro")} } }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "diario" {
                {
                    let v = di.read().clone();
                    let pontos = arr(&v["tendencia"]["pontos"]);
                    let entrada = v["entrada"].clone();
                    let tem = !entrada.is_null();
                    rsx! {
                        div { class: "vd-form",
                            input { class: "inp vd-curto", r#type: "date", value: "{d_dia}", max: "{hoje}", oninput: move |ev| { d_dia.set(ev.value()); d_texto.set(String::new()); recarregar(); } }
                            span { class: "vd-sp" }
                            if let Some(m) = v["tendencia"]["media"].as_f64() {
                                span { class: "vd-tag", {format!("{} {} ({:+.2})", tr(en, "30 dias:", "30 days:"), s(&v["tendencia"], "rotulo_media"), m)} }
                            }
                        }
                        if !pontos.is_empty() {
                            div { class: "vd-humor", title: tr(en, "Humor dos últimos 30 dias", "Mood over the last 30 days"),
                                for (k, p) in pontos.iter().enumerate() {
                                    {
                                        let h = p["humor"].as_f64().unwrap_or(0.0);
                                        let alt = 8.0 + (h + 1.0) / 2.0 * 38.0;
                                        rsx! { i { key: "{k}", class: if h >= 0.15 { "pos" } else if h <= -0.15 { "neg" } else { "" }, style: "height:{alt:.0}px", title: "{s(p, \"dia\")}: {s(p, \"rotulo\")}" } }
                                    }
                                }
                            }
                        }
                        p { class: "vd-pergunta", {s(&v, "pergunta")} }
                        textarea { class: "vd-texto", value: "{d_texto}", maxlength: "20000", placeholder: tr(en, "Escreva como foi o dia. Fica só neste computador.", "Write how the day went. It stays on this computer only."), oninput: move |ev| d_texto.set(ev.value()) }
                        div { class: "vd-form",
                            select { value: "{d_caps}", onchange: move |ev| d_caps.set(ev.value().parse().unwrap_or(0)),
                                option { value: "0", {tr(en, "Sem cápsula do tempo", "No time capsule")} }
                                option { value: "30", {tr(en, "Devolver daqui a 1 mês", "Return in 1 month")} }
                                option { value: "180", {tr(en, "Devolver daqui a 6 meses", "Return in 6 months")} }
                                option { value: "365", {tr(en, "Devolver daqui a 1 ano", "Return in 1 year")} }
                            }
                            if tem && !s(&entrada, "rotulo").is_empty() { span { class: "vd-tag", {format!("{} {}", tr(en, "humor:", "mood:"), s(&entrada, "rotulo"))} } }
                            span { class: "vd-sp" }
                            if tem {
                                button { class: "btn ghost sm", onclick: move |_| agir("vida_diario_apagar", json!({"dia": d_dia.peek().clone()}), Some(tr(en, "Entrada apagada.", "Entry deleted."))), {tr(en, "Apagar", "Delete")} }
                            }
                            if ocup { {spin()} }
                            button { class: "btn primary sm", disabled: d_texto.read().trim().is_empty() || ocup, onclick: salvar_diario, {tr(en, "Salvar", "Save")} }
                        }
                        p { class: "vd-resumo",
                            {format!("{}{}",
                                if v["tem_vault"].as_bool() == Some(true) { tr(en, "Vai também para a nota do dia em Diário/ no vault, com os commits e os gastos. ", "Also goes to the day's note in Diário/ in the vault, with commits and spending. ") } else { tr(en, "Sem vault configurado: fica só no banco do Orion. ", "No vault configured: it stays only in Orion's database. ") },
                                if v["modelo_local"].as_bool() == Some(true) { tr(en, "O humor é avaliado pelo modelo local.", "Mood is rated by the local model.") } else { tr(en, "O humor é avaliado por palavras, aqui mesmo.", "Mood is rated by words, right here.") })}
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
    fn reais_com_milhar() {
        assert_eq!(reais(123456), "R$ 1.234,56");
        assert_eq!(reais(-5), "-R$ 0,05");
        assert_eq!(reais(100000000), "R$ 1.000.000,00");
    }

    #[test]
    fn linha_do_preco() {
        assert_eq!(sparkline(&[100]), "");
        let p = sparkline(&[200, 100]);
        assert_eq!(p, "1.0,2.0 119.0,26.0");
    }

    #[test]
    fn data_e_hora_com_fuso() {
        let r = rfc3339_local("2026-12-21", "10:30").unwrap();
        assert!(r.starts_with("2026-12-21T10:30:00"));
        assert!(rfc3339_local("21/12", "10:30").is_none());
    }
}
