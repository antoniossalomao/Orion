//! Datas e listas do núcleo no formato que as janelas mostram (horário local, grupos de recentes, decisões).
use serde_json::{json, Value};

/// Diferença do fuso local para UTC, em segundos.
pub fn tz_offset() -> f64 {
    chrono::Local::now().offset().local_minus_utc() as f64
}

/// `2026-10-19T14:47:44.69+00:00` → segundos desde 1970 (UTC).
pub fn iso_to_secs(iso: &str) -> Option<f64> {
    let (d, t) = iso.split_once('T')?;
    let mut dp = d.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, dd) = (dp.next()??, dp.next()??, dp.next()??);
    let t = t.split(['+', 'Z']).next()?;
    let mut tp = t.split(':');
    let h: f64 = tp.next()?.parse().ok()?;
    let mi: f64 = tp.next()?.parse().ok()?;
    let sec: f64 = tp.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    // dias desde 1970 (algoritmo civil de Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days as f64 * 86400.0 + h * 3600.0 + mi * 60.0 + sec)
}

/// "Hoje", "Ontem", "7 dias" ou "Mais antigos", pelo dia local.
pub fn day_group(secs: f64, now: f64) -> &'static str {
    let day = |t: f64| ((t + tz_offset()) / 86400.0).floor();
    let d = day(now) - day(secs);
    if d <= 0.0 {
        "Hoje"
    } else if d <= 1.0 {
        "Ontem"
    } else if d <= 7.0 {
        "7 dias"
    } else {
        "Mais antigos"
    }
}

/// HH:MM no fuso local de um instante em segundos.
pub fn hm(secs: f64) -> String {
    let s = (secs + tz_offset()).rem_euclid(86400.0) as i64;
    format!("{:02}:{:02}", s / 3600, (s % 3600) / 60)
}

/// Decisões recentes do `/painel` como linhas `{when,text,kind,label}` (`kind`: ok, warn ou err).
pub fn map_decisions(v: &Value) -> Vec<Value> {
    v["decisoes"]["recentes"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|d| {
            let tool = ["tool", "ferramenta", "action", "acao"].iter().find_map(|k| d.get(*k).and_then(Value::as_str)).unwrap_or("ação");
            let dec = ["decision", "decisao", "action", "status"].iter().find_map(|k| d.get(*k).and_then(Value::as_str)).unwrap_or("");
            let when = d.get("ts").or(d.get("at")).and_then(Value::as_f64).map(hm).unwrap_or_default();
            let (kind, label) = match dec {
                "allow" | "approved" | "aprovada" => ("ok", "concluído"),
                "deny" | "denied" | "negada" => ("err", "negada"),
                "confirm" | "pending" => ("warn", "aguardando"),
                o => ("ok", if o.is_empty() { "registrado" } else { o }),
            };
            json!({"when": when, "text": tool, "kind": kind, "label": label})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_vira_segundos_utc() {
        assert_eq!(iso_to_secs("1970-01-02T00:00:00+00:00"), Some(86400.0));
        assert_eq!(iso_to_secs("2026-12-10T12:00:00Z"), Some(1_796_904_000.0));
        assert!(iso_to_secs("ontem").is_none());
    }

    #[test]
    fn decisoes_viram_linhas() {
        let v = json!({"decisoes":{"recentes":[{"tool":"escrever_arquivo","decision":"deny"},{"ferramenta":"ler","status":"pending"}]}});
        let l = map_decisions(&v);
        assert_eq!(l[0]["kind"], "err");
        assert_eq!(l[1]["label"], "aguardando");
        assert!(map_decisions(&Value::Null).is_empty());
    }
}
