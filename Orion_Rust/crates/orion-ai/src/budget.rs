//! Orçamento semanal das assinaturas (REGRAS.md: custo zero (sem API paga)).
//!
//! Duas fontes: a estimativa local em chamadas (tetos de 95% na semana e 20% por tarefa, que bloqueiam a
//! delegação) e o uso oficial que as próprias CLIs informam (`cli_usage`, F13.02), que só informa: avisa em
//! 80% e 90% (F13.03) e projeta quando a cota acaba (F13.05). O uso oficial nunca bloqueia nada.
use crate::cli_usage::{self, Forecast, Window, WEEK};
use orion_store::Store;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

/// Avisos de cota semanal (F13.03).
const ALERT_LEVELS: [i64; 2] = [90, 80];
/// Intervalo mínimo entre duas leituras das sessões do Codex.
const CODEX_READ_EVERY: i64 = 60;
#[derive(Clone, Serialize, Deserialize)]
pub struct Quota {
    pub weekly_calls: i64,
    /// Referência UTC de um reset semanal (passado ou futuro).
    pub reset_at: i64,
    pub five_hour_calls: Option<i64>,
}
pub struct Budget {
    store: Arc<Store>,
    quotas: RwLock<BTreeMap<String, Quota>>,
    /// Última leitura oficial por provedor (`cli:claude`, `cli:codex`), uma janela por tipo.
    official: RwLock<BTreeMap<String, Vec<Window>>>,
    /// Pasta do Codex para ler as sessões; `None` desliga a leitura (testes, ou `ORION_CLI_USAGE_LOGS=0`).
    codex_home: Option<PathBuf>,
    codex_read_at: Mutex<i64>,
}

/// Um nível de cota semanal para aviso e projeção: oficial (por janela) ou estimado.
struct Level {
    provider: String,
    kind: String,
    percent: f64,
    reset: i64,
    forecast: Option<Forecast>,
    official: bool,
}
impl Budget {
    pub fn new(store: Arc<Store>, quotas: BTreeMap<String, Quota>) -> anyhow::Result<Self> {
        Self::validate(&quotas)?;
        store.conn().execute_batch("CREATE TABLE IF NOT EXISTS usage_budget(provider TEXT NOT NULL, task TEXT NOT NULL, at INTEGER NOT NULL, amount INTEGER NOT NULL); CREATE INDEX IF NOT EXISTS usage_budget_at ON usage_budget(provider, at);")?;
        let official = store.meta_get("budget:oficial").and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
        Ok(Self { store, quotas: RwLock::new(quotas), official: RwLock::new(official), codex_home: None, codex_read_at: Mutex::new(0) })
    }
    pub fn load(store: Arc<Store>) -> anyhow::Result<Self> {
        let raw = store.meta_get("budget:quotas").or_else(|| std::env::var("ORION_WEEKLY_BUDGETS").ok()).unwrap_or_else(|| "{}".into());
        let mut b = Self::new(store, serde_json::from_str(&raw)?)?;
        // Só números saem das sessões do Codex; `ORION_CLI_USAGE_LOGS=0` desliga a leitura.
        let off = std::env::var("ORION_CLI_USAGE_LOGS").is_ok_and(|v| matches!(v.trim().to_lowercase().as_str(), "0" | "false" | "nao" | "não" | "off"));
        if !off {
            b.codex_home = cli_usage::codex_home();
        }
        Ok(b)
    }
    fn validate(quotas: &BTreeMap<String, Quota>) -> anyhow::Result<()> {
        anyhow::ensure!(quotas.len() <= 64, "máximo de 64 provedores");
        for (provider, q) in quotas {
            anyhow::ensure!(
                !provider.is_empty()
                    && provider.len() <= 80
                    && q.weekly_calls >= 5
                    && q.weekly_calls <= 1_000_000_000
                    && q.five_hour_calls.is_none_or(|v| v > 0),
                "cota inválida"
            );
            anyhow::ensure!(q.reset_at.abs_diff(0) < 100_000_000_000, "reset inválido");
        }
        Ok(())
    }
    pub fn config(&self) -> BTreeMap<String, Quota> {
        self.quotas.read().clone()
    }
    pub fn configure(&self, quotas: BTreeMap<String, Quota>) -> anyhow::Result<()> {
        Self::validate(&quotas)?;
        let mut current = self.quotas.write();
        self.store.meta_set("budget:quotas", Some(&serde_json::to_string(&quotas)?))?;
        *current = quotas;
        Ok(())
    }
    fn start(q: &Quota, now: i64) -> i64 {
        q.reset_at + (now - q.reset_at).div_euclid(WEEK) * WEEK
    }
    pub fn reserve(&self, provider: &str, task: &str) -> anyhow::Result<()> {
        let quotas = self.quotas.read();
        let Some(q) = quotas.get(provider) else { return Ok(()) };
        let now = self.store.now() as i64;
        let start = Self::start(q, now);
        self.store.tx(|c| {
            let used: i64 =
                c.query_row("SELECT coalesce(sum(amount),0) FROM usage_budget WHERE provider=? AND at>=? AND at<=?", (provider, start, now), |r| r.get(0))?;
            let task_used: i64 = c.query_row(
                "SELECT coalesce(sum(amount),0) FROM usage_budget WHERE provider=? AND task=? AND at>=? AND at<=?",
                (provider, task, start, now),
                |r| r.get(0),
            )?;
            if used + 1 > q.weekly_calls * 95 / 100 {
                return orion_store::invalid("teto semanal de 95% atingido");
            }
            if task_used + 1 > q.weekly_calls / 5 {
                return orion_store::invalid("teto de 20% por tarefa atingido");
            }
            if let Some(limit) = q.five_hour_calls {
                let window: i64 = c.query_row(
                    "SELECT coalesce(sum(amount),0) FROM usage_budget WHERE provider=? AND at>=? AND at<=?",
                    (provider, now - 5 * 3600, now),
                    |r| r.get(0),
                )?;
                if window >= limit {
                    return orion_store::invalid("janela de cinco horas esgotada");
                }
            }
            // Reserva persistida antes da chamada; falha ou cancelamento também consome a tentativa.
            c.execute("INSERT INTO usage_budget(provider,task,at,amount) VALUES (?,?,?,1)", (provider, task, now))?;
            Ok(())
        })?;
        Ok(())
    }
    pub fn calibrate(&self, provider: &str, used: i64) -> anyhow::Result<()> {
        let quotas = self.quotas.read();
        let q = quotas.get(provider).ok_or_else(|| anyhow::anyhow!("provedor sem cota"))?;
        anyhow::ensure!(used >= 0 && used <= q.weekly_calls, "uso inválido");
        let now = self.store.now() as i64;
        let start = Self::start(q, now);
        self.store.tx(|c| {
            let counted: i64 =
                c.query_row("SELECT coalesce(sum(amount),0) FROM usage_budget WHERE provider=? AND at>=? AND at<=?", (provider, start, now), |r| r.get(0))?;
            c.execute("INSERT INTO usage_budget(provider,task,at,amount) VALUES (?,'calibragem',?,?)", (provider, now, used - counted))?;
            Ok(())
        })?;
        Ok(())
    }
    fn now(&self) -> i64 {
        self.store.now() as i64
    }

    /// Guarda o que a CLI informou (F13.02): substitui a janela do mesmo tipo e descarta as que já renovaram.
    pub fn record_official(&self, provider: &str, windows: Vec<Window>) {
        if windows.is_empty() {
            return;
        }
        let now = self.now();
        let mut all = self.official.write();
        let mut current = all.remove(provider).unwrap_or_default();
        current.extend(windows);
        let current: Vec<Window> = cli_usage::latest_by_kind(current).into_iter().filter(|w| !w.expired(now)).collect();
        if !current.is_empty() {
            all.insert(provider.to_string(), current);
        }
        if let Ok(raw) = serde_json::to_string(&*all) {
            let _ = self.store.meta_set("budget:oficial", Some(&raw));
        }
    }

    /// Lê agora o retrato de cota das sessões do Codex (depois de uma delegação ao Codex).
    pub fn refresh_codex_now(&self) {
        let Some(home) = &self.codex_home else { return };
        let now = self.now();
        *self.codex_read_at.lock() = now;
        self.record_official("cli:codex", cli_usage::read_codex_sessions(home, now));
    }

    /// Como [`refresh_codex_now`](Self::refresh_codex_now), no máximo uma vez por minuto.
    fn refresh_codex(&self) {
        if self.codex_home.is_none() || self.now() - *self.codex_read_at.lock() < CODEX_READ_EVERY {
            return;
        }
        self.refresh_codex_now();
    }

    /// Leituras oficiais ainda válidas (janela não renovada).
    pub fn official(&self) -> BTreeMap<String, Vec<Window>> {
        let now = self.now();
        self.official
            .read()
            .iter()
            .map(|(p, ws)| (p.clone(), ws.iter().filter(|w| !w.expired(now)).cloned().collect::<Vec<_>>()))
            .filter(|(_, ws)| !ws.is_empty())
            .collect()
    }

    fn used(&self, provider: &str, start: i64, now: i64, fallback: i64) -> i64 {
        self.store
            .conn()
            .query_row("SELECT coalesce(sum(amount),0) FROM usage_budget WHERE provider=? AND at>=? AND at<=?", (provider, start, now), |r| r.get(0))
            .unwrap_or(fallback)
    }

    fn forecast_json(f: Option<Forecast>) -> (Value, Value) {
        match f {
            Some(Forecast::RunsOutAt(t)) => (json!(t), json!(false)),
            Some(Forecast::LastsUntilReset) => (Value::Null, json!(true)),
            None => (Value::Null, Value::Null),
        }
    }

    pub fn summary(&self) -> Vec<Value> {
        self.refresh_codex();
        let now = self.now();
        let quotas = self.quotas.read().clone();
        let official = self.official();
        let providers: std::collections::BTreeSet<&String> = quotas.keys().chain(official.keys()).collect();
        providers
            .into_iter()
            .map(|p| {
                let mut item = json!({"provider": p, "source": "estimativa_local_em_chamadas"});
                if let Some(q) = quotas.get(p) {
                    let start = Self::start(q, now);
                    let used = self.used(p, start, now, q.weekly_calls);
                    let pct = used as f64 / q.weekly_calls as f64 * 100.0;
                    let projection = used as f64 * WEEK as f64 / (now - start).max(1) as f64;
                    let (runs_out_at, lasts) = Self::forecast_json(cli_usage::forecast(pct, start, start + WEEK, now));
                    item = json!({"provider":p,"used":used,"weekly_calls":q.weekly_calls,"percent":pct,"reset_at":start+WEEK,"task_cap":q.weekly_calls/5,"weekly_cap":q.weekly_calls*95/100,"five_hour_calls":q.five_hour_calls,"alert":pct>=80.0,"projected_weekly_calls":projection,"runs_out_at":runs_out_at,"lasts_until_reset":lasts,"source":"estimativa_local_em_chamadas"});
                }
                if let Some(ws) = official.get(p) {
                    let ws: Vec<Value> = ws
                        .iter()
                        .map(|w| {
                            let (runs_out_at, lasts) = Self::forecast_json(w.forecast(now));
                            json!({"kind": w.kind, "percent": w.percent, "resets_at": w.resets_at, "length_s": w.length_s,
                                   "read_at": w.read_at, "weekly": w.weekly(), "runs_out_at": runs_out_at, "lasts_until_reset": lasts})
                        })
                        .collect();
                    item["official"] = json!(ws);
                    item["source"] = json!("cli");
                }
                item
            })
            .collect()
    }

    /// Níveis semanais por provedor: as janelas semanais oficiais ou, sem elas, a estimativa local.
    fn levels(&self, now: i64) -> Vec<Level> {
        let quotas = self.quotas.read().clone();
        let official = self.official();
        let mut out = vec![];
        let providers: std::collections::BTreeSet<&String> = quotas.keys().chain(official.keys()).collect();
        for p in providers {
            let weekly: Vec<&Window> = official.get(p).map(|ws| ws.iter().filter(|w| w.weekly() && w.resets_at.is_some()).collect()).unwrap_or_default();
            if !weekly.is_empty() {
                out.extend(weekly.into_iter().map(|w| Level {
                    provider: p.clone(),
                    kind: w.kind.clone(),
                    percent: w.percent,
                    reset: w.resets_at.unwrap_or(now),
                    forecast: w.forecast(now),
                    official: true,
                }));
            } else if let Some(q) = quotas.get(p) {
                let start = Self::start(q, now);
                let percent = self.used(p, start, now, 0) as f64 / q.weekly_calls as f64 * 100.0;
                out.push(Level {
                    provider: p.clone(),
                    kind: "estimativa".into(),
                    percent,
                    reset: start + WEEK,
                    forecast: cli_usage::forecast(percent, start, start + WEEK, now),
                    official: false,
                });
            }
        }
        out
    }

    /// Troca sugerida (F13.05): a outra assinatura com mais folga na semana, que não acaba antes de
    /// renovar. Só sugere; quem escolhe a CLI continua sendo a pessoa ou o Maestro.
    fn suggestion(levels: &[Level], provider: &str) -> String {
        let mut best: Option<(&str, f64)> = None;
        for l in levels.iter().filter(|l| l.provider != provider) {
            let worst = levels.iter().filter(|o| o.provider == l.provider).map(|o| o.percent).fold(0.0, f64::max);
            let runs_out = levels.iter().any(|o| o.provider == l.provider && matches!(o.forecast, Some(Forecast::RunsOutAt(_))));
            if worst < 80.0 && !runs_out && best.is_none_or(|(_, b)| worst < b) {
                best = Some((&l.provider, worst));
            }
        }
        match best {
            Some((p, pct)) => format!("Para poupar, deixe as tarefas pesadas com o {} ({pct:.0}% na semana).", cli_usage::display_name(p)),
            None => "Para poupar, use o modelo local ou as APIs gratuitas no que não precisa da assinatura.".into(),
        }
    }

    fn kind_label(kind: &str) -> &str {
        match kind {
            "semana_opus" => "semanal do Opus",
            "semana_sonnet" => "semanal do Sonnet",
            _ => "semanal",
        }
    }

    /// Avisos de cota semanal em 80% e 90% (F13.03), um por nível por janela, com a projeção (F13.05).
    /// Devolve `(marca, texto)` dos avisos novos e já os marca como dados: quem chama só envia.
    pub fn alerts(&self) -> Vec<(String, String)> {
        self.refresh_codex();
        let now = self.now();
        let levels = self.levels(now);
        let mut out = vec![];
        for l in &levels {
            let Some(nivel) = ALERT_LEVELS.iter().copied().find(|n| l.percent >= *n as f64) else { continue };
            // a hora da renovação, não o segundo: o Codex que grava `resets_in_seconds` dá um `reset` que varia
            // 1 ou 2 s de uma leitura para outra, e o aviso repetia a cada sessão nova acima de 80%
            let marca = |n: i64| format!("cota:semana:{}:{}:{n}:{}", l.provider, l.kind, (l.reset + 1800).div_euclid(3600) * 3600);
            // 90% já avisado vale pelo 80% também (leitura que oscila não repete o aviso)
            if ALERT_LEVELS.iter().filter(|n| **n >= nivel).any(|n| self.store.counter_get(&marca(*n)) != 0) {
                continue;
            }
            for n in ALERT_LEVELS.iter().filter(|n| **n <= nivel) {
                let _ = self.store.counter_set(&marca(*n), 1);
            }
            let fonte = if l.official { "lido da CLI" } else { "estimativa do Orion em chamadas" };
            let mut texto = format!(
                "{}: {:.0}% da cota {} usada ({fonte}).",
                cli_usage::display_name(&l.provider),
                l.percent.min(999.0),
                Self::kind_label(&l.kind)
            );
            let renova = cli_usage::when(l.reset);
            match l.forecast {
                Some(Forecast::RunsOutAt(t)) if t > now => texto.push_str(&format!(" No ritmo atual acaba {}, antes de renovar em {renova}.", cli_usage::when(t))),
                Some(Forecast::RunsOutAt(_)) => texto.push_str(&format!(" Renova em {renova}.")),
                Some(Forecast::LastsUntilReset) => texto.push_str(&format!(" No ritmo atual dura até renovar em {renova}.")),
                None => texto.push_str(&format!(" Renova em {renova}.")),
            }
            if nivel >= 90 || matches!(l.forecast, Some(Forecast::RunsOutAt(_))) {
                texto.push(' ');
                texto.push_str(&Self::suggestion(&levels, &l.provider));
            }
            out.push((marca(nivel), texto));
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tetos_persistem_e_reset_semanal() {
        use std::sync::atomic::{AtomicI64, Ordering};
        let clock = Arc::new(AtomicI64::new(1000));
        let t = clock.clone();
        let store = Arc::new(Store::open_with(":memory:", None, Arc::new(move || t.load(Ordering::SeqCst) as f64)).unwrap());
        let budget = Budget::new(store, BTreeMap::from([("cli:codex".into(), Quota { weekly_calls: 100, reset_at: 1000, five_hour_calls: None })])).unwrap();
        for _ in 0..20 {
            budget.reserve("cli:codex", "a").unwrap();
        }
        assert!(budget.reserve("cli:codex", "a").is_err());
        for n in 20..95 {
            budget.reserve("cli:codex", &n.to_string()).unwrap();
        }
        assert!(budget.reserve("cli:codex", "novo").is_err());
        clock.store(1000 + WEEK, Ordering::SeqCst);
        budget.reserve("cli:codex", "a").unwrap();
        assert_eq!(budget.summary()[0]["used"], 1);
    }
    #[test]
    fn janela_menor_que_teto_e_calibragem() {
        let store = Arc::new(Store::open(":memory:").unwrap());
        let budget = Budget::new(store, BTreeMap::from([("groq".into(), Quota { weekly_calls: 100, reset_at: 0, five_hour_calls: Some(1) })])).unwrap();
        budget.reserve("groq", "a").unwrap();
        assert!(budget.reserve("groq", "b").is_err());
        budget.calibrate("groq", 80).unwrap();
        assert_eq!(budget.summary()[0]["alert"], true);
    }
    #[test]
    fn reservas_concorrentes_nao_ultrapassam_teto() {
        let store = Arc::new(Store::open(":memory:").unwrap());
        let budget =
            Arc::new(Budget::new(store, BTreeMap::from([("cli:codex".into(), Quota { weekly_calls: 100, reset_at: 0, five_hour_calls: None })])).unwrap());
        let threads: Vec<_> = (0..10)
            .map(|n| {
                let budget = budget.clone();
                std::thread::spawn(move || (0..20).filter(|i| budget.reserve("cli:codex", &format!("{n}:{i}")).is_ok()).count())
            })
            .collect();
        assert_eq!(threads.into_iter().map(|t| t.join().unwrap()).sum::<usize>(), 95);
        assert_eq!(budget.summary()[0]["used"], 95);
    }
}
