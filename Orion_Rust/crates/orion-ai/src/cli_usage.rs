//! Uso oficial das assinaturas, lido do que as próprias CLIs informam (F13.02), e a projeção de quando
//! uma janela de cota acaba (F13.05).
//!
//! - **Claude Code:** `claude -p --output-format stream-json` manda eventos `rate_limit_event` com a
//!   fração usada da janela que limita (5 h ou semana) e quando ela renova. O Orion lê esses eventos
//!   das próprias chamadas; entre uma chamada e outra vale a última leitura.
//! - **Codex:** a CLI grava em `~/.codex/sessions/**/rollout-*.jsonl` o mesmo retrato que o `/status`
//!   mostra (`rate_limits`: percentual usado, tamanho da janela e renovação). O Orion lê só o fim do
//!   arquivo mais recente, guarda só os números e nunca abre o `auth.json` (REGRAS.md: o Orion nunca lê,
//!   copia ou guarda token OAuth das CLIs).
//!
//! Se o formato mudar, nada é lido e a tela volta à estimativa local em chamadas (decisão D03).
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const WEEK: i64 = 7 * 86400;
const FIVE_HOURS: i64 = 5 * 3600;
/// Fim do arquivo de sessão do Codex que é lido: o retrato de cota mais recente fica nas últimas linhas.
const TAIL_BYTES: u64 = 512 * 1024;

/// Uma janela de cota como a CLI informou.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Window {
    /// `5h`, `semana`, `semana_opus`, `semana_sonnet` ou o nome que a CLI mandar.
    pub kind: String,
    /// Percentual usado (0 a 100; pode passar de 100).
    pub percent: f64,
    /// Quando a janela renova (Unix, segundos).
    pub resets_at: Option<i64>,
    /// Tamanho da janela em segundos, quando conhecido.
    pub length_s: Option<i64>,
    /// Quando a CLI informou este número (Unix, segundos).
    pub read_at: i64,
}

impl Window {
    pub fn weekly(&self) -> bool {
        self.length_s.map_or(self.kind.starts_with("semana"), |l| l >= 6 * 86400)
    }

    pub fn expired(&self, now: i64) -> bool {
        self.resets_at.is_some_and(|r| r <= now)
    }

    /// Projeção desta janela (F13.05); precisa do tamanho e da renovação.
    pub fn forecast(&self, now: i64) -> Option<Forecast> {
        let (reset, len) = (self.resets_at?, self.length_s?);
        forecast(self.percent, reset - len, reset, now)
    }
}

/// Quando uma janela chega a 100% no ritmo médio desde que começou.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Forecast {
    /// Acaba antes de renovar, neste instante (Unix, segundos).
    RunsOutAt(i64),
    /// Dura até renovar.
    LastsUntilReset,
}

/// Ritmo médio desde o começo da janela. Sem ao menos uma hora de janela não há ritmo para prever.
pub fn forecast(percent: f64, start: i64, reset: i64, now: i64) -> Option<Forecast> {
    if !percent.is_finite() || now >= reset || now - start < 3600 {
        return None;
    }
    if percent >= 100.0 {
        return Some(Forecast::RunsOutAt(now));
    }
    if percent <= 0.0 {
        return Some(Forecast::LastsUntilReset);
    }
    let per_second = percent / (now - start) as f64;
    let at = now + ((100.0 - percent) / per_second).ceil() as i64;
    Some(if at < reset { Forecast::RunsOutAt(at) } else { Forecast::LastsUntilReset })
}

/// Saída de `claude -p --output-format stream-json --verbose`.
#[derive(Debug, Default)]
pub struct ClaudeStream {
    /// Alguma linha era um evento JSON da CLI (senão a saída é texto puro e fica como veio).
    pub json: bool,
    /// Texto da resposta final (`type: result`).
    pub result: Option<String>,
    /// A resposta final veio marcada como erro (`is_error`), como cota esgotada ou falta de login.
    pub is_error: bool,
    pub windows: Vec<Window>,
}

fn claude_kind(kind: &str) -> (String, Option<i64>) {
    match kind {
        "five_hour" => ("5h".into(), Some(FIVE_HOURS)),
        "seven_day" => ("semana".into(), Some(WEEK)),
        "seven_day_opus" => ("semana_opus".into(), Some(WEEK)),
        "seven_day_sonnet" => ("semana_sonnet".into(), Some(WEEK)),
        outro => (outro.to_string(), None),
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|n| n.is_finite())
}

fn int(v: &Value) -> Option<i64> {
    num(v).map(|n| n as i64)
}

/// Uma janela do Claude: `utilization` é fração da janela (0 a 1, pode passar de 1).
fn claude_window(kind: &str, v: &Value, now: i64) -> Option<Window> {
    let fraction = num(&v["utilization"])?;
    let (kind, length_s) = claude_kind(kind);
    let resets_at = int(&v["resetsAt"]).or_else(|| int(&v["resets_at"]));
    Some(Window { kind, percent: fraction * 100.0, resets_at, length_s, read_at: now })
}

/// Lê os eventos de cota e a resposta final; o que não for JSON é ignorado.
pub fn parse_claude_stream(stdout: &str, now: i64) -> ClaudeStream {
    let mut out = ClaudeStream::default();
    for line in stdout.lines() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let Some(tipo) = v["type"].as_str() else { continue };
        out.json = true;
        match tipo {
            "result" => {
                if let Some(r) = v["result"].as_str() {
                    out.result = Some(r.to_string());
                }
                out.is_error = v["is_error"] == true;
            }
            "rate_limit_event" => {
                let info = &v["rate_limit_info"];
                if let Some(w) = info["rateLimitType"].as_str().and_then(|k| claude_window(k, info, now)) {
                    out.windows.push(w);
                }
                // Janelas por tipo, quando a CLI manda todas de uma vez (objeto ou lista).
                match &info["unifiedWindows"] {
                    Value::Object(m) => out.windows.extend(m.iter().filter_map(|(k, w)| claude_window(k, w, now))),
                    Value::Array(a) => out.windows.extend(a.iter().filter_map(|w| {
                        let k = w["rateLimitType"].as_str().or_else(|| w["window"].as_str()).or_else(|| w["name"].as_str())?;
                        claude_window(k, w, now)
                    })),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out.windows = latest_by_kind(std::mem::take(&mut out.windows));
    out
}

/// Uma janela por tipo, a última informada.
pub fn latest_by_kind(windows: Vec<Window>) -> Vec<Window> {
    let mut out: Vec<Window> = vec![];
    for w in windows {
        match out.iter_mut().find(|o| o.kind == w.kind) {
            Some(o) if o.read_at <= w.read_at => *o = w,
            Some(_) => {}
            None => out.push(w),
        }
    }
    out
}

fn codex_kind(chave: &str, minutes: Option<i64>) -> (String, Option<i64>) {
    match minutes {
        Some(m) if m >= 6 * 24 * 60 => ("semana".into(), Some(m * 60)),
        Some(300) => ("5h".into(), Some(FIVE_HOURS)),
        Some(m) if m > 0 => (format!("{}h", (m as f64 / 60.0).round() as i64), Some(m * 60)),
        _ => (chave.to_string(), None),
    }
}

fn find_rate_limits(v: &Value) -> Option<&Value> {
    [&v["payload"]["rate_limits"], &v["payload"]["info"]["rate_limits"], &v["msg"]["rate_limits"], &v["rate_limits"]]
        .into_iter()
        .find(|r| r.is_object())
}

/// Último retrato `rate_limits` de um arquivo de sessão do Codex. `fallback` é a hora da leitura
/// quando a linha não traz `timestamp`.
pub fn parse_codex_rollout(text: &str, fallback: i64) -> Vec<Window> {
    for line in text.lines().rev() {
        if !line.contains("rate_limits") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let Some(limits) = find_rate_limits(&v) else { continue };
        let at = v["timestamp"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map_or(fallback, |t| t.timestamp());
        let windows: Vec<Window> = ["primary", "secondary"]
            .iter()
            .filter_map(|chave| {
                let w = &limits[*chave];
                let percent = num(&w["used_percent"])?;
                let (kind, length_s) = codex_kind(chave, int(&w["window_minutes"]));
                let resets_at = int(&w["resets_at"]).or_else(|| int(&w["resets_in_seconds"]).map(|s| at + s));
                Some(Window { kind, percent, resets_at, length_s, read_at: at })
            })
            .collect();
        if !windows.is_empty() {
            return latest_by_kind(windows);
        }
    }
    vec![]
}

/// Pasta do Codex: `CODEX_HOME` ou `~/.codex`.
pub fn codex_home() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("CODEX_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h));
    }
    let home = if cfg!(windows) { std::env::var_os("USERPROFILE") } else { std::env::var_os("HOME") };
    home.filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".codex"))
}

/// Subpastas (ano, mês, dia) em ordem decrescente de nome, sem seguir links.
fn dirs_desc(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p)
        .map(|r| r.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

fn read_tail(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    f.take(TAIL_BYTES).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Retrato de cota mais recente das sessões do Codex: olha os três dias mais novos de
/// `sessions/AAAA/MM/DD` e, dentro deles, os arquivos `rollout-*.jsonl` mais recentes primeiro.
/// Só esses arquivos são abertos, e só o fim de cada um.
pub fn read_codex_sessions(codex_home: &Path, now: i64) -> Vec<Window> {
    let sessions = codex_home.join("sessions");
    let mut days = vec![];
    'fim: for year in dirs_desc(&sessions) {
        for month in dirs_desc(&year) {
            for day in dirs_desc(&month) {
                days.push(day);
                if days.len() >= 3 {
                    break 'fim;
                }
            }
        }
    }
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = days
        .iter()
        .flat_map(|d| std::fs::read_dir(d).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("rollout-") && n.ends_with(".jsonl")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, path) in files.into_iter().take(5) {
        let windows = read_tail(&path).map(|t| parse_codex_rollout(&t, now)).unwrap_or_default();
        if !windows.is_empty() {
            return windows;
        }
    }
    vec![]
}

/// Dia e hora curtos em pt-BR, no fuso local: "qui 19/12 14:00".
pub fn when(ts: i64) -> String {
    const DIAS: [&str; 7] = ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"];
    use chrono::Datelike;
    match chrono::DateTime::from_timestamp(ts, 0) {
        Some(t) => {
            let t = t.with_timezone(&chrono::Local);
            format!("{} {}", DIAS[t.weekday().num_days_from_sunday() as usize], t.format("%d/%m %H:%M"))
        }
        None => "?".into(),
    }
}

/// Nome de tela de um provedor do orçamento semanal (`cli:claude` → "Claude").
pub fn display_name(provider: &str) -> String {
    match provider.strip_prefix("cli:").unwrap_or(provider) {
        "claude" => "Claude".into(),
        "codex" => "Codex".into(),
        "gemini" => "Gemini CLI".into(),
        outro => outro.to_string(),
    }
}
