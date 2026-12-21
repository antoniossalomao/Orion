//! Briefing matinal: o que o Antônio tem para hoje, só com o que o Orion já guarda.
//!
//! Texto determinístico, sem modelo (REGRAS.md: captura rápida e briefing não passam pelo
//! modelo): roda sem gateway, não gasta cota e não tem como ser desviado por conteúdo externo.
//! F12.07: com `ORION_BRIEFING_WEATHER` ligado, entra a previsão de hoje da cidade
//! (`ORION_WEATHER_CITY`), lida do Open-Meteo como números e código do tempo e escrita aqui.

use crate::util::local;
use chrono::{Datelike, Duration, Local, TimeZone};
use orion_store::ops::Operations;
use orion_store::Store;
use serde_json::Value;

const DIAS: [&str; 7] = ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"];
/// Por seção; o resto vira "e mais N".
pub const MAX_LINHAS: usize = 8;

fn secao(titulo: &str, linhas: &[String]) -> String {
    if linhas.is_empty() {
        return String::new();
    }
    let mut corpo: Vec<String> = linhas.iter().take(MAX_LINHAS).cloned().collect();
    if linhas.len() > MAX_LINHAS {
        corpo.push(format!("… e mais {}", linhas.len() - MAX_LINHAS));
    }
    format!("{titulo}\n{}", corpo.iter().map(|l| format!("• {l}")).collect::<Vec<_>>().join("\n"))
}

fn inicio_do_dia(agora: f64) -> f64 {
    let d = local(agora).date_naive().and_hms_opt(0, 0, 0).unwrap();
    Local.from_local_datetime(&d).earliest().map(|x| x.timestamp() as f64).unwrap_or(agora)
}

fn f(r: &Value, k: &str) -> f64 {
    r[k].as_f64().unwrap_or(0.0)
}

fn s(r: &Value, k: &str) -> String {
    r[k].as_str().unwrap_or("").to_string()
}

pub type Agenda = dyn Fn(f64) -> Option<String> + Send + Sync;

/// F12.07: a previsão de hoje já em texto (`None`: desligada ou sem resposta).
pub type Clima = dyn Fn() -> Option<String> + Send + Sync;

/// F12.07: previsão de hoje da cidade pelo Open-Meteo (sem chave, destino fixo). Sai só o nome da
/// cidade; voltam números e o código do tempo, que vira texto aqui. Nenhum texto da resposta entra
/// no briefing além do nome da cidade que o próprio geocoder devolve, cortado e sem quebra de linha.
/// Bloqueia até 10 s numa thread própria (pode ser chamada de dentro do executor assíncrono).
pub fn clima_de_hoje(cidade: &str) -> Option<String> {
    let cidade = cidade.trim().chars().take(80).collect::<String>();
    if cidade.is_empty() {
        return None;
    }
    std::thread::spawn(move || consultar_clima(&cidade)).join().ok().flatten()
}

fn consultar_clima(cidade: &str) -> Option<String> {
    use crate::tools::web::{GEOCODING, PREVISAO};
    orion_ai::rede::exigir_url(GEOCODING).ok()?; // F27.02
    let mut m = orion_ai::saidas::medir("open-meteo", "weather", "", cidade.len(), "texto");
    let c = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(10)).build().ok()?;
    let gb = c.get(GEOCODING).query(&[("name", cidade), ("count", "1"), ("language", "pt")]).send().ok()?.error_for_status().ok()?.bytes().ok()?;
    let gj: Value = serde_json::from_slice(&gb).ok()?;
    let lugar = gj["results"].as_array().and_then(|a| a.first()).cloned()?;
    let (lat, lon) = (lugar["latitude"].as_f64()?, lugar["longitude"].as_f64()?);
    let pb = c
        .get(PREVISAO)
        .query(&[
            ("latitude", lat.to_string()),
            ("longitude", lon.to_string()),
            ("current", "temperature_2m,weather_code".into()),
            ("daily", "temperature_2m_max,temperature_2m_min,precipitation_probability_max".into()),
            ("timezone", "auto".into()),
            ("forecast_days", "1".into()),
        ])
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    let d: Value = serde_json::from_slice(&pb).ok()?;
    m.ok = true;
    m.bytes_in = gb.len() + pb.len();
    let limpo = |v: &Value| v.as_str().map(|t| t.chars().filter(|c| !c.is_control()).take(60).collect::<String>()).filter(|t| !t.trim().is_empty());
    let local = [limpo(&lugar["name"]), limpo(&lugar["admin1"])].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let dia = |k: &str| d["daily"][k].as_array().and_then(|a| a.first()).and_then(Value::as_f64);
    Some(texto_clima(
        if local.is_empty() { cidade } else { &local },
        d["current"]["temperature_2m"].as_f64(),
        d["current"]["weather_code"].as_i64(),
        dia("temperature_2m_max"),
        dia("temperature_2m_min"),
        dia("precipitation_probability_max"),
    ))
}

/// Linhas da seção de clima do briefing, só com o que veio em número.
pub fn texto_clima(local: &str, temp: Option<f64>, codigo: Option<i64>, max: Option<f64>, min: Option<f64>, chuva: Option<f64>) -> String {
    let mut linhas = vec![];
    match (temp, codigo) {
        (Some(t), Some(c)) => linhas.push(format!("Agora {t:.0} °C, {}", crate::tools::web::clima(c))),
        (Some(t), None) => linhas.push(format!("Agora {t:.0} °C")),
        (None, Some(c)) => linhas.push(format!("Agora: {}", crate::tools::web::clima(c))),
        _ => {}
    }
    if let (Some(a), Some(b)) = (max, min) {
        linhas.push(format!("Máxima {a:.0} °C, mínima {b:.0} °C"));
    }
    if let Some(p) = chuva {
        linhas.push(format!("Chance de chuva: {p:.0}%"));
    }
    if linhas.is_empty() {
        linhas.push("Sem previsão agora".into());
    }
    format!("🌤️ Tempo em {local}\n{}", linhas.iter().map(|l| format!("• {l}")).collect::<Vec<_>>().join("\n"))
}

/// O que entra no briefing do dia, já lido do banco (e da agenda e do clima, quando ligados).
/// O texto (`texto_do_briefing`) e o roteiro falado (F15.09, `crate::briefing_audio`) saem daqui.
#[derive(Debug, Clone, Default)]
pub struct DadosBriefing {
    pub agora: f64,
    /// Previsão de hoje já em texto (seção "🌤️ Tempo em …"); vazio sem clima.
    pub clima: String,
    /// Agenda do Google já em texto; `None` sem agenda.
    pub agenda: Option<String>,
    /// `(vencimento, título)` de lembretes vencidos antes de hoje.
    pub atrasados: Vec<(f64, String)>,
    /// `(vencimento, título)` de lembretes de hoje.
    pub lembretes: Vec<(f64, String)>,
    /// `(próxima execução, título)` dos agendamentos de hoje.
    pub agendados: Vec<(f64, String)>,
    /// `(título, em andamento)` das tarefas em aberto, as em andamento primeiro.
    pub tarefas: Vec<(String, bool)>,
}

impl DadosBriefing {
    /// Nada pendente: sem agenda, lembrete, agendamento nem tarefa.
    pub fn vazio(&self) -> bool {
        self.agenda.is_none() && self.atrasados.is_empty() && self.lembretes.is_empty() && self.agendados.is_empty() && self.tarefas.is_empty()
    }
}

/// Lê o que o briefing de hoje mostra. Agenda e clima bloqueiam (rede), quando vêm.
pub fn coletar(ops: &Operations, agora: f64, agenda: Option<&Agenda>, clima: Option<&Clima>) -> DadosBriefing {
    let inicio = inicio_do_dia(agora);
    let fim = proximo_dia(agora);
    let lembretes: Vec<Value> = ops
        .list_reminders(false)
        .unwrap_or_default()
        .into_iter()
        .map(Value::Object)
        .filter(|r| f(r, "due_at") < fim)
        .collect();
    let atrasados = lembretes.iter().filter(|r| f(r, "due_at") < inicio).map(|r| (f(r, "due_at"), s(r, "title"))).collect();
    let de_hoje = lembretes.iter().filter(|r| f(r, "due_at") >= inicio).map(|r| (f(r, "due_at"), s(r, "title"))).collect();
    let agendados = ops
        .list_schedules()
        .unwrap_or_default()
        .into_iter()
        .map(Value::Object)
        .filter(|x| x["active"].as_i64().unwrap_or(0) != 0 && x["next_run"].as_f64().is_some_and(|n| agora <= n && n < fim))
        .map(|x| (f(&x, "next_run"), s(&x, "title")))
        .collect();
    let mut tarefas: Vec<Value> = ops.list_tasks(None).unwrap_or_default().into_iter().map(Value::Object).filter(|t| s(t, "status") != "concluida").collect();
    // o que está em andamento vem primeiro (ordenação estável)
    tarefas.sort_by_key(|t| s(t, "status") != "em_andamento");
    DadosBriefing {
        agora,
        clima: clima.and_then(|c| c()).unwrap_or_default(),
        agenda: agenda.and_then(|a| a(agora)),
        atrasados,
        lembretes: de_hoje,
        agendados,
        tarefas: tarefas.iter().map(|t| (s(t, "title"), s(t, "status") == "em_andamento")).collect(),
    }
}

/// Nome do dia da semana em português, por extenso.
pub fn dia_da_semana(agora: f64) -> &'static str {
    DIAS[local(agora).weekday().num_days_from_monday() as usize]
}

/// O briefing em texto (aviso, Telegram e rotinas).
pub fn texto_do_briefing(d: &DadosBriefing, nome: &str) -> String {
    let dt = local(d.agora);
    let atrasados: Vec<String> = d.atrasados.iter().map(|(t, x)| format!("{} — {x}", local(*t).format("%d/%m %H:%M"))).collect();
    let de_hoje: Vec<String> = d.lembretes.iter().map(|(t, x)| format!("{} — {x}", local(*t).format("%H:%M"))).collect();
    let agendados: Vec<String> = d.agendados.iter().map(|(t, x)| format!("{} — {x}", local(*t).format("%H:%M"))).collect();
    let linhas_tarefas: Vec<String> = d.tarefas.iter().map(|(t, andamento)| format!("{t}{}", if *andamento { " (em andamento)" } else { "" })).collect();
    let partes = [
        format!("☀️ Bom dia, {nome}. Hoje é {}, {}.", dia_da_semana(d.agora), dt.format("%d/%m/%Y")),
        d.clima.clone(),
        d.agenda.as_ref().map(|a| format!("📅 Agenda de hoje (Google)\n{a}")).unwrap_or_default(),
        secao("⏰ Atrasados", &atrasados),
        secao("🔔 Lembretes de hoje", &de_hoje),
        secao("🗓️ Agendamentos de hoje", &agendados),
        secao("✅ Tarefas em aberto", &linhas_tarefas),
    ];
    let mut corpo: Vec<String> = partes.into_iter().filter(|p| !p.is_empty()).collect();
    // só a saudação (e talvez o tempo): nada pendente
    if corpo.iter().skip(1).all(|p| p.starts_with("🌤️")) {
        corpo.push("Nada pendente por aqui.".into());
    }
    corpo.join("\n\n")
}

pub fn build_briefing(ops: &Operations, agora: f64, nome: &str, agenda: Option<&Agenda>, clima: Option<&Clima>) -> String {
    texto_do_briefing(&coletar(ops, agora, agenda, clima), nome)
}

/// Resumo dos últimos 7 dias, só com contagens do que o Orion guarda (sem modelo).
pub fn build_weekly(memory: &Store, agora: f64, nome: &str) -> String {
    let desde = agora - 7.0 * 86400.0;
    let q = |sql: &str| -> Vec<String> {
        memory
            .query(sql, &[&desde])
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.values().next().and_then(|v| v.as_str().map(String::from)))
            .collect()
    };
    let n = |sql: &str, com_desde: bool| -> i64 {
        let p: Vec<&dyn orion_store::rusqlite::ToSql> = if com_desde { vec![&desde] } else { vec![] };
        memory.query(sql, &p).ok().and_then(|r| r.first().and_then(|x| x.values().next().and_then(Value::as_i64))).unwrap_or(0)
    };
    let concluidas = q("SELECT title FROM tasks WHERE status='concluida' AND updated_at>=? ORDER BY updated_at DESC");
    let criadas = n("SELECT COUNT(*) FROM tasks WHERE created_at>=?", true);
    let abertas = n("SELECT COUNT(*) FROM tasks WHERE status!='concluida'", false);
    let fatos = q("SELECT text FROM facts WHERE created_at>=? ORDER BY created_at DESC");
    let pedidos = n("SELECT COUNT(*) FROM messages WHERE role='user' AND created_at>=?", true);
    let conversas = n("SELECT COUNT(DISTINCT session_id) FROM messages WHERE role='user' AND created_at>=?", true);
    let para_ler: Vec<String> = memory
        .query("SELECT title, url FROM read_later WHERE status IN ('pendente','erro') ORDER BY created_at LIMIT 10", &[])
        .unwrap_or_default()
        .iter()
        .map(|r| r["title"].as_str().filter(|t| !t.is_empty()).or(r["url"].as_str()).unwrap_or("").to_string())
        .collect();
    let partes = [
        format!("🗓️ Semana de {} a {}, {nome}.", local(desde).format("%d/%m"), local(agora).format("%d/%m")),
        format!("Você conversou {pedidos} vez(es) com o Orion, em {conversas} conversa(s)."),
        format!("Tarefas: {} concluída(s), {criadas} criada(s), {abertas} em aberto.", concluidas.len()),
        secao("✅ Concluídas", &concluidas),
        secao("🧠 Fatos novos na memória", &fatos),
        secao("📚 Para ler (ler depois)", &para_ler),
    ];
    partes.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}

pub fn proximo_dia(agora: f64) -> f64 {
    let d = local(agora).date_naive() + Duration::days(1);
    Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).earliest().map(|x| x.timestamp() as f64).unwrap_or(agora + 86400.0)
}


/// Resumo semanal em Markdown para o vault: atividade, pendências, decisões, agenda e foco sugerido.
/// Determinístico (sem modelo): só o que o Orion já guarda (REGRAS.md: resumo nunca substitui o registro).
pub fn build_weekly_md(ops: &Operations, memory: &Store, agora: f64, nome: &str, agenda: Option<&Agenda>) -> String {
    let desde = agora - 7.0 * 86400.0;
    let ate = agora + 7.0 * 86400.0;
    let col = |sql: &str, p: &[&dyn orion_store::rusqlite::ToSql]| -> Vec<String> {
        memory
            .query(sql, p)
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.values().next().and_then(|v| v.as_str().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))))
            .collect()
    };
    let num = |sql: &str| -> i64 {
        memory.query(sql, &[&desde]).ok().and_then(|r| r.first().and_then(|x| x.values().next().and_then(Value::as_i64))).unwrap_or(0)
    };
    let pedidos = num("SELECT COUNT(*) FROM messages m JOIN sessions s ON s.id=m.session_id WHERE s.project_id IS NULL AND m.role='user' AND m.created_at>=?");
    let conversas = num("SELECT COUNT(DISTINCT m.session_id) FROM messages m JOIN sessions s ON s.id=m.session_id WHERE s.project_id IS NULL AND m.role='user' AND m.created_at>=?");
    let concluidas = col("SELECT title FROM tasks WHERE project_id IS NULL AND status='concluida' AND updated_at>=? ORDER BY updated_at DESC", &[&desde]);
    let decisoes = col("SELECT text FROM facts WHERE project_id IS NULL AND created_at>=? ORDER BY created_at DESC", &[&desde]);

    let mut abertas: Vec<Value> = ops.list_tasks(None).unwrap_or_default().into_iter().map(Value::Object).filter(|t| s(t, "status") != "concluida").collect();
    abertas.sort_by_key(|t| s(t, "status") != "em_andamento");
    let pendencias: Vec<String> = abertas.iter().map(|t| format!("{}{}", s(t, "title"), if s(t, "status") == "em_andamento" { " (em andamento)" } else { "" })).collect();

    let lembretes: Vec<Value> = ops.list_reminders(false).unwrap_or_default().into_iter().map(Value::Object).collect();
    let atrasados: Vec<String> = lembretes.iter().filter(|r| f(r, "due_at") < agora).map(|r| format!("{} — {}", local(f(r, "due_at")).format("%d/%m %H:%M"), s(r, "title"))).collect();
    let proximos: Vec<String> = lembretes.iter().filter(|r| f(r, "due_at") >= agora && f(r, "due_at") <= ate).map(|r| format!("{} — {}", local(f(r, "due_at")).format("%d/%m %H:%M"), s(r, "title"))).collect();
    let agendados: Vec<String> = ops
        .list_schedules()
        .unwrap_or_default()
        .into_iter()
        .map(Value::Object)
        .filter(|x| x["active"].as_i64().unwrap_or(0) != 0 && x["next_run"].as_f64().is_some_and(|n| agora <= n && n <= ate))
        .map(|x| format!("{} — {}", local(f(&x, "next_run")).format("%d/%m %H:%M"), s(&x, "title")))
        .collect();

    // Foco: o que já está em andamento, depois o que atrasou, depois o que está parado há mais tempo.
    let mut foco: Vec<String> = abertas.iter().filter(|t| s(t, "status") == "em_andamento").map(|t| s(t, "title")).collect();
    foco.extend(atrasados.iter().cloned());
    foco.extend(abertas.iter().filter(|t| s(t, "status") != "em_andamento").map(|t| s(t, "title")));
    foco.truncate(3);

    let lista = |titulo: &str, itens: &[String], vazio: &str| -> String {
        if itens.is_empty() {
            format!("## {titulo}\n\n{vazio}\n")
        } else {
            let mut linhas: Vec<String> = itens.iter().take(15).map(|i| format!("- {i}")).collect();
            if itens.len() > 15 {
                linhas.push(format!("- … e mais {}", itens.len() - 15));
            }
            format!("## {titulo}\n\n{}\n", linhas.join("\n"))
        }
    };
    let mut md = format!("# Resumo semanal · {} a {}\n\n{nome}, esta é a sua semana, só com o que o Orion guarda.\n\n", local(desde).format("%d/%m"), local(agora).format("%d/%m"));
    md += &format!("## Atividade\n\n- {pedidos} pedido(s) em {conversas} conversa(s)\n- {} tarefa(s) concluída(s), {} em aberto\n\n", concluidas.len(), pendencias.len());
    md += &lista("Concluídas", &concluidas, "Nada concluído.");
    md += "\n";
    let mut todas_pendencias = atrasados.iter().map(|a| format!("Atrasado: {a}")).collect::<Vec<_>>();
    todas_pendencias.extend(pendencias);
    md += &lista("Pendências", &todas_pendencias, "Nada pendente.");
    md += "\n";
    md += &lista("Decisões e fatos novos", &decisoes, "Nenhum fato novo na memória.");
    md += "\n";
    let mut agenda_itens = proximos;
    agenda_itens.extend(agendados);
    if let Some(de_hoje) = agenda.and_then(|a| a(agora)) {
        agenda_itens.insert(0, format!("Hoje (Google): {}", de_hoje.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    md += &lista("Agenda dos próximos 7 dias", &agenda_itens, "Nada agendado.");
    md += "\n";
    md += &lista("Foco sugerido", &foco, "Sem sugestão: nada em aberto.");
    md
}
