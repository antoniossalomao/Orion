//! F12.01/F12.03: agendamento em linguagem natural (pt-BR), sem modelo. Entende o básico do dia a dia:
//! "todo dia às 8h", "a cada 30 minutos", "de hora em hora", "amanhã às 15h30", "hoje às 9 da noite",
//! "daqui a 2 horas", "em 45 minutos", "em 10/11 às 9h", "toda terça às 14h", "segundas e quartas às 9h",
//! "de segunda a sexta às 8h", "dias úteis às 7h30", "sexta às 18h", "terça que vem às 10h".
//! O que não entender vira erro claro, nunca um palpite.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub enum Quando {
    /// Uma vez, nesse instante (segundos UTC).
    Unico(f64),
    /// Todo dia em `HH:MM`, ou só em alguns dias da semana: `HH:MM ter,qui`
    /// (formato de `orion_store::ops::horario_com_dias`).
    Diario(String),
    /// A cada N minutos.
    Intervalo(i64),
}

static INTERVALO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bcada\s+(\d{1,4})\s*(minutos?|min|m|horas?|h)\b").unwrap());
static DAQUI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:daqui a|daqui|em|dentro de)\s+(\d{1,4})\s*(minutos?|min|horas?|h|dias?)\b").unwrap());
// "horas" vem antes de "h" na alternância: senão o "h" come o começo de "horas" e o período se perde
static HORA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:às|as|ás|a partir das|pelas)\s+(\d{1,2})(?:\s*(?:horas?|hrs?)\b|\s*(?::|h)(\d{2})?)?(?:\s+da\s+(manhã|manha|tarde|noite|madrugada))?").unwrap());
/// Datas que ainda não são entendidas: com elas, a hora sozinha cairia no dia errado.
const DATAS_DESCONHECIDAS: [&str; 5] = ["semana", "mês", "mes que vem", "fim de", "quinzena"];
/// Dia da semana, no singular ou plural, com ou sem "-feira": "terça", "terças-feiras", "sábados".
const DIA: &str = r"(segunda|terça|terca|quarta|quinta|sexta|sábado|sabado|domingo)(s?)(?:-feiras?|\s+feiras?)?";
static DIA_SEMANA: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\b{DIA}\b")).unwrap());
/// Intervalo de dias: "de segunda a sexta", "de quarta à sexta", "segunda até sábado".
/// "todo dia 5": dia do mês, que ainda não existe (sem isso viraria todo dia).
static TODO_DIA_N: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\btodo(?:s os)? dias?\s+\d{1,2}\s+(?:às|as|ás|de cada|do m[eê]s)\b|\bdia\s+\d{1,2}\s+de cada m[eê]s").unwrap());
/// Exceção de dias: "exceto domingo", "menos aos sábados", "fora fim de semana".
static EXCECAO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"\b(?:exceto|menos|salvo|tirando|fora)\s+(?:(?:n?[oa]s?|aos?)\s+)?(?:{DIA}|dias? [uú]teis|dia [uú]til|fim de semana|fins de semana|finais? de semana)")).unwrap()
});
static FAIXA: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\b(?:de\s+)?{DIA}\s+(?:a|à|até|ate)\s+{DIA}\b")).unwrap());
/// Parte de uma duração: "1 hora", "30 minutos", "2 dias" (soma todas: "1 hora e 30 minutos").
static PARTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,4})\s*(minutos?|min|horas?|h|dias?)\b").unwrap());
/// Hora sem "às" e sem "h", só com o período: "amanhã 9 da noite".
static HORA_PERIODO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})\s+da\s+(manhã|manha|tarde|noite|madrugada)\b").unwrap());
static HORA_SOLTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})(?::(\d{2})|h(\d{2})?)\b").unwrap());
/// O que vem depois da hora: "8 **e meia**", "14 **e 30**", "9h30 **da noite**".
static MINUTOS_DEPOIS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:horas?\s+)?e\s+(meia|\d{1,2})(?:\s*min(?:utos?)?)?(?:$|[\s,.;])").unwrap());
static PERIODO_DEPOIS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*da\s+(manhã|manha|tarde|noite|madrugada)\b").unwrap());
/// "15 para as 8": a hora de antes; sem isso o "15" virava 15:00.
static PARA_AS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:\d{1,2}|cinco|dez|quinze|vinte|vinte e cinco)\s+(?:min(?:utos?)?\s+)?(?:para|pra|pras)\s+(?:(?:as|às|a|à)\s+)?(?:\d|uma|meio|meia)").unwrap());
static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})/(\d{1,2})(?:/(\d{4}))?\b").unwrap());

/// Hora do dia citada na frase (`às 9`, `9h30`, `21:00`, `meio-dia`, `meia-noite`, `9 da noite`).
/// `Ok(None)` sem hora na frase; hora citada mas inválida (`25h`, `15h99`) é erro, nunca 09:00.
fn hora(f: &str) -> Result<Option<NaiveTime>, String> {
    if PARA_AS.is_match(f) {
        return Err("escreva a hora por inteiro: ex. '7h45' em vez de '15 para as 8'".into());
    }
    let num = |s: &str| s.parse::<u32>().map_err(|_| "hora inválida".to_string());
    // hora, minutos (se vieram), período (se veio) e onde o trecho lido termina
    let (h, mut m, mut periodo, mut fim) = if let Some((p, nome)) = ["meio-dia", "meio dia", "meia-noite", "meia noite"].iter().find_map(|n| f.find(n).map(|p| (p, *n))) {
        (if nome.starts_with("meio") { 12 } else { 0 }, None, None, p + nome.len())
    } else if let Some(c) = HORA.captures(f) {
        (num(&c[1])?, c.get(2).map(|m| num(m.as_str())).transpose()?, c.get(3).map(|p| p.as_str().to_string()), c.get(0).map_or(0, |x| x.end()))
    } else if let Some(c) = HORA_PERIODO.captures(f) {
        (num(&c[1])?, None, Some(c[2].to_string()), c.get(0).map_or(0, |x| x.end()))
    } else if let Some(c) = HORA_SOLTA.captures(f) {
        (num(&c[1])?, c.get(2).or(c.get(3)).map(|m| num(m.as_str())).transpose()?, None, c.get(0).map_or(0, |x| x.end()))
    } else {
        return Ok(None);
    };
    if m.is_none() {
        if let Some(c) = MINUTOS_DEPOIS.captures(&f[fim..]) {
            m = Some(if &c[1] == "meia" { 30 } else { num(&c[1])? });
            fim += c.get(1).map_or(0, |x| x.end());
        }
    }
    if periodo.is_none() {
        periodo = PERIODO_DEPOIS.captures(&f[fim..]).map(|c| c[1].to_string());
    }
    let m = m.unwrap_or(0);
    let h = match periodo.as_deref() {
        Some("tarde" | "noite") if h < 12 => h + 12,
        Some("manhã" | "manha" | "madrugada") if h == 12 => 0,
        _ => h,
    };
    NaiveTime::from_hms_opt(h, m, 0).map(Some).ok_or_else(|| format!("hora inválida: {h:02}:{m:02}"))
}

/// Dia da semana pelo nome (1 = segunda, 7 = domingo).
fn num_dia(nome: &str) -> u32 {
    match nome {
        "segunda" => 1,
        "terça" | "terca" => 2,
        "quarta" => 3,
        "quinta" => 4,
        "sexta" => 5,
        "sábado" | "sabado" => 6,
        _ => 7,
    }
}

/// Dias da semana citados (1 a 7, sem repetição, na ordem da semana) e se algum veio no plural.
/// Faixas valem dia a dia ("de sexta a segunda" passa pelo fim de semana); "dias úteis" e "fim de
/// semana" viram os dias deles.
fn dias_citados(f: &str) -> (Vec<u32>, bool) {
    let mut dias = vec![];
    let mut plural = false;
    for c in FAIXA.captures_iter(f) {
        let (a, b) = (num_dia(&c[1]), num_dia(&c[3]));
        let mut d = a;
        loop {
            dias.push(d);
            if d == b {
                break;
            }
            d = d % 7 + 1;
        }
        plural = true;
    }
    for c in DIA_SEMANA.captures_iter(f) {
        dias.push(num_dia(&c[1]));
        plural |= !c[2].is_empty();
    }
    if f.contains("dia útil") || f.contains("dias úteis") || f.contains("dia util") || f.contains("dias uteis") {
        dias.extend(1..=5);
        plural = true;
    }
    if f.contains("fim de semana") || f.contains("fins de semana") || f.contains("final de semana") || f.contains("finais de semana") {
        dias.extend([6, 7]);
        plural |= f.contains("fins de") || f.contains("finais de");
    }
    dias.sort_unstable();
    dias.dedup();
    (dias, plural)
}

fn instante(dia: NaiveDate, h: NaiveTime) -> Option<f64> {
    Local.from_local_datetime(&dia.and_time(h)).earliest().map(|d| d.timestamp() as f64)
}

/// Interpreta a frase a partir de `agora` (segundos UTC).
pub fn interpretar(frase: &str, agora: f64) -> Result<Quando, String> {
    let f = frase.trim().to_lowercase();
    let f = f.as_str();
    if f.is_empty() {
        return Err("diga quando: ex. 'todo dia às 8h', 'a cada 30 minutos', 'amanhã às 15h'".into());
    }
    if f.contains("de hora em hora") {
        return Ok(Quando::Intervalo(60));
    }
    if f.contains("cada meia hora") || f.contains("cada meia-hora") {
        return Ok(Quando::Intervalo(30));
    }
    if let Some(c) = INTERVALO.captures(f) {
        // soma as partes: "a cada 1 hora e 30 minutos" são 90 min
        let resto = &f[c.get(0).map_or(0, |m| m.start())..];
        let mut min: i64 = 0;
        for p in PARTE.captures_iter(resto) {
            let n: i64 = p[1].parse().map_err(|_| "intervalo inválido")?;
            min += match &p[2] {
                u if u.starts_with('h') => n * 60,
                u if u.starts_with('d') => n * 1440,
                _ => n,
            };
        }
        if resto.contains(" e meia") {
            min += 30;
        }
        if !(1..=10_080).contains(&min) {
            return Err("intervalo de 1 minuto a 7 dias".into());
        }
        return Ok(Quando::Intervalo(min));
    }
    // F12.03: dias da semana. Repete com "toda/todo", plural ("terças"), faixa ou dias úteis;
    // sem isso, um dia só é a próxima vez que ele chega ("sexta às 18h").
    // "todo dia às 8h exceto domingo": os dias depois da exceção saem dos de antes (sem isso a frase
    // virava "só domingo", o contrário do pedido)
    if let Some(m) = EXCECAO.find(f) {
        let (antes, depois) = f.split_at(m.start());
        let (base, _) = dias_citados(antes);
        let todo_dia = ["todo dia", "todos os dias", "diariamente", "toda manhã", "toda noite", "toda tarde"].iter().any(|d| antes.contains(d));
        if base.is_empty() && !todo_dia {
            return Err("não entendi os dias: use 'todo dia às 8h exceto domingo' ou 'de segunda a sexta'".into());
        }
        let base: Vec<u32> = if base.is_empty() { (1..=7).collect() } else { base };
        let (tirar, _) = dias_citados(depois);
        let dias: Vec<u32> = base.into_iter().filter(|d| !tirar.contains(d)).collect();
        if dias.is_empty() {
            return Err("a exceção tirou todos os dias".into());
        }
        let h = hora(f)?.ok_or("diga o horário: ex. 'todo dia às 8h exceto domingo'")?;
        return Ok(Quando::Diario(orion_store::ops::horario_com_dias(&h.format("%H:%M").to_string(), &dias)));
    }
    let (dias, plural) = dias_citados(f);
    let repete = plural || ["toda", "todo", "todas", "todos", "semanal"].iter().any(|d| f.contains(d));
    if !dias.is_empty() && repete {
        if f.contains("todo mês") || f.contains("todo mes") {
            return Err("repetição por mês ainda não existe: use 'toda terça', 'todo dia' ou 'a cada N horas'".into());
        }
        let h = hora(f)?.ok_or("diga o horário: ex. 'toda terça às 14h'")?;
        return Ok(Quando::Diario(orion_store::ops::horario_com_dias(&h.format("%H:%M").to_string(), &dias)));
    }
    if ["toda semana", "todas as semanas", "semanalmente"].iter().any(|d| f.contains(d)) {
        return Err("diga o dia da semana: ex. 'toda segunda às 9h'".into());
    }
    if ["todo mês", "todo mes", "todos os meses", "mensalmente"].iter().any(|d| f.contains(d)) || TODO_DIA_N.is_match(f) {
        return Err("repetição por mês ainda não existe: use 'toda terça', 'todo dia' ou 'a cada N horas'".into());
    }
    let diario = ["todo dia", "todos os dias", "diariamente", "toda manhã", "toda noite", "toda tarde"].iter().any(|d| f.contains(d));
    if diario {
        if DATAS_DESCONHECIDAS.iter().any(|d| f.contains(d)) {
            return Err("não entendi os dias: use 'todo dia', 'toda terça', 'de segunda a sexta' ou 'dias úteis'".into());
        }
        let h = hora(f)?.ok_or("diga o horário: ex. 'todo dia às 8h'")?;
        return Ok(Quando::Diario(h.format("%H:%M").to_string()));
    }
    if let Some(c) = DAQUI.captures(f) {
        // "daqui a 3 dias às 9h": o dia vem daí e a hora é a citada (sem isso o "9h" somava 9 horas)
        if c[2].starts_with('d') && HORA.is_match(f) {
            let n: i64 = c[1].parse().map_err(|_| "tempo inválido")?;
            let hoje = chrono::DateTime::from_timestamp(agora as i64, 0).ok_or("relógio inválido")?.with_timezone(&Local).date_naive();
            let h = hora(f)?.ok_or("hora inválida")?;
            let t = instante(hoje + Duration::days(n.min(400)), h).ok_or("hora local inexistente")?;
            return if n <= 366 && t > agora { Ok(Quando::Unico(t)) } else { Err("tempo de 1 minuto a 1 ano".into()) };
        }
        // soma todas as partes a partir daqui: "daqui a 1 hora e 30 minutos" são 90 min
        let resto = &f[c.get(0).map_or(0, |m| m.start())..];
        let mut seg: i64 = 0;
        for p in PARTE.captures_iter(resto) {
            let n: i64 = p[1].parse().map_err(|_| "tempo inválido")?;
            seg += match &p[2] {
                u if u.starts_with('h') => n * 3600,
                u if u.starts_with('d') => n * 86_400,
                _ => n * 60,
            };
        }
        if resto.contains(" e meia") {
            seg += 1800;
        }
        if seg <= 0 || seg > 366 * 86_400 {
            return Err("tempo de 1 minuto a 1 ano".into());
        }
        return Ok(Quando::Unico(agora + seg as f64));
    }
    let hoje = chrono::DateTime::from_timestamp(agora as i64, 0).ok_or("relógio inválido")?.with_timezone(&Local).date_naive();
    let dia = if f.contains("depois de amanhã") {
        Some(hoje + Duration::days(2))
    } else if f.contains("amanhã") || f.contains("amanha") {
        Some(hoje + Duration::days(1))
    } else if f.contains("hoje") {
        Some(hoje)
    } else if let Some(c) = DATA.captures(f) {
        let (d, m): (u32, u32) = (c[1].parse().map_err(|_| "data inválida")?, c[2].parse().map_err(|_| "data inválida")?);
        let ano = c.get(3).and_then(|a| a.as_str().parse().ok()).unwrap_or(hoje.year());
        let data = NaiveDate::from_ymd_opt(ano, m, d).ok_or("data inválida")?;
        // sem ano e já passou: é o do ano que vem
        Some(if c.get(3).is_none() && data < hoje { NaiveDate::from_ymd_opt(ano + 1, m, d).ok_or("data inválida")? } else { data })
    } else if let [d] = dias[..] {
        // próxima vez que o dia chega; hoje só se a hora ainda não passou (conferido abaixo),
        // e "que vem"/"próxima" pula o dia de hoje
        let hj = hoje.weekday().number_from_monday();
        let falta = if ["semana que vem", "próxima semana", "proxima semana"].iter().any(|p| f.contains(p)) {
            // a terça da semana que vem: até a segunda seguinte e mais os dias até a terça
            8 - hj + d - 1
        } else {
            let falta = (d + 7 - hj) % 7;
            let pula = falta == 0 && ["que vem", "próxima", "proxima", "próximo", "proximo"].iter().any(|p| f.contains(p));
            if pula { 7 } else { falta }
        };
        Some(hoje + Duration::days(falta as i64))
    } else if dias.len() > 1 {
        return Err("mais de um dia: para repetir, diga 'toda segunda e quarta às 9h'; para uma vez, um dia só".into());
    } else {
        None
    };
    if dia.is_none() && DATAS_DESCONHECIDAS.iter().any(|d| f.contains(d)) {
        return Err("'semana/mês que vem' ainda não é entendido: diga o dia ('terça às 10h'), 'amanhã' ou a data (10/11)".into());
    }
    let h = hora(f)?;
    let (dia, h) = match (dia, h) {
        (Some(d), Some(h)) => (d, h),
        (Some(d), None) => (d, NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
        // só a hora: hoje, ou amanhã se já passou
        (None, Some(h)) => (hoje, h),
        (None, None) => return Err("não entendi quando; ex.: 'todo dia às 8h', 'a cada 2 horas', 'amanhã às 15h', 'daqui a 20 minutos'".into()),
    };
    let mut t = instante(dia, h).ok_or("hora local inexistente")?;
    if t <= agora {
        if f.contains("hoje") || DATA.is_match(f) {
            return Err("esse horário já passou".into());
        }
        // dia da semana que é hoje, com a hora já passada: a mesma hora na semana que vem
        let pulo = if dias.len() == 1 { 7 } else { 1 };
        t = instante(dia + Duration::days(pulo), h).ok_or("hora local inexistente")?;
    }
    Ok(Quando::Unico(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agora() -> f64 {
        // 25/12/2026 06:00 no fuso local
        instante(NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(), NaiveTime::from_hms_opt(6, 0, 0).unwrap()).unwrap()
    }

    fn unico(frase: &str) -> String {
        match interpretar(frase, agora()) {
            Ok(Quando::Unico(t)) => Local.timestamp_opt(t as i64, 0).unwrap().format("%d/%m %H:%M").to_string(),
            outro => format!("{outro:?}"),
        }
    }

    #[test]
    fn minutos_ditos_depois_da_hora_nao_se_perdem() {
        assert_eq!(unico("amanhã às 8 e meia"), "26/12 08:30");
        assert_eq!(unico("amanhã às 14 e 30"), "26/12 14:30");
        assert_eq!(unico("amanhã às 8 e meia da noite"), "26/12 20:30");
        assert_eq!(unico("amanhã ao meio-dia e meia"), "26/12 12:30");
        assert_eq!(unico("amanhã 9h30 da noite"), "26/12 21:30");
        assert_eq!(interpretar("todo dia às 7 e 15", agora()), Ok(Quando::Diario("07:15".into())));
    }

    #[test]
    fn hora_contada_para_tras_pede_a_hora_por_inteiro() {
        assert!(interpretar("amanhã às 15 para as 8", agora()).is_err());
        assert!(interpretar("amanhã 15 para as 8h", agora()).is_err());
    }

    #[test]
    fn daqui_a_dias_com_hora_marca_a_hora_citada() {
        assert_eq!(unico("daqui a 3 dias às 9h"), "28/12 09:00");
        assert_eq!(unico("daqui a 3 dias"), "28/12 06:00");
        assert_eq!(unico("daqui a 1 hora e 30 minutos"), "25/12 07:30");
    }

    #[test]
    fn frases_de_sempre_continuam_iguais() {
        assert_eq!(unico("amanhã às 15h30"), "26/12 15:30");
        assert_eq!(unico("hoje às 9 da noite"), "25/12 21:00");
        assert_eq!(unico("amanhã à meia-noite"), "26/12 00:00");
        assert_eq!(interpretar("segundas e quartas às 9h", agora()), Ok(Quando::Diario("09:00 seg,qua".into())));
    }
}
