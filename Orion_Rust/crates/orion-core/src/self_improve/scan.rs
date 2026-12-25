//! A automelhoria em funcionamento (F26.01 e F26.03, ADR 0010): liga a captura, recolhe o que o app em uso
//! registrou e roda a varredura do repositório dentro da vez dada pela pausa.
//!
//! A varredura só roda com o computador livre, num repositório sem mudança pendente (o que ela acha é do
//! `HEAD`), uma vez por commit novo ou a cada 24 h. Cada comando é filho da vez e morre com a interrupção;
//! etapa interrompida não fecha sugestão nenhuma. Nada é escrito no repositório: `--locked` impede mexer
//! no `Cargo.lock`, e o que as ferramentas gravam fica na pasta `target` e no cache do Cargo.

use super::capture;
use super::evidence::{Evidence, Source};
use super::parsers::{self, Parsed};
use super::pause::{Pause, Reason, RunError, SystemSensor, Turn};
use super::queue::{Queue, Registered};
use super::{META_ENABLED, META_REPO};
use crate::preempcao::Preempcao;
use orion_store::Store;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Chave do `meta`: a última varredura (`{commit, at, steps}`).
pub const META_LAST_SCAN: &str = "automelhoria:ultima_varredura";
/// Varredura de novo no mesmo commit depois deste tempo (RustSec e versões novas mudam sem commit).
const RESCAN: f64 = 24.0 * 3600.0;
/// Etapa que falhou, foi interrompida ou achou o repositório com mudanças: tenta de novo depois disto.
const RETRY: f64 = 3600.0;
/// De quanto em quanto tempo o que o app em uso registrou vai para a fila.
const INGEST: Duration = Duration::from_secs(60);
/// De quanto em quanto tempo as medidas viram retrato.
const METRICS_EVERY: u32 = 60;

/// Etapas da varredura, na ordem.
const ETAPAS: [&str; 5] = ["ci", "clippy", "audit", "outdated", "test"];

/// Resultado de uma etapa.
#[derive(Debug, Clone, PartialEq)]
pub enum StepOutcome {
    Done { complete: bool, registered: usize, resolved: usize },
    /// A ferramenta não está instalada (ou o GitHub não está conectado).
    Unavailable(&'static str),
    Interrupted(Reason),
    Failed(String),
}

impl StepOutcome {
    fn json(&self) -> Value {
        match self {
            StepOutcome::Done { complete, registered, resolved } => json!({"state": if *complete { "complete" } else { "partial" }, "registered": registered, "resolved": resolved}),
            StepOutcome::Unavailable(m) => json!({"state": "unavailable", "detail": m}),
            StepOutcome::Interrupted(r) => json!({"state": "interrupted", "detail": r.as_str()}),
            StepOutcome::Failed(m) => json!({"state": "failed", "detail": m}),
        }
    }
}

pub struct SelfImprove {
    pub queue: Arc<Queue>,
    pub pause: Arc<Pause>,
    memory: Arc<Store>,
    pasta: PathBuf,
    parar: Arc<AtomicBool>,
    varrer: tokio::sync::Notify,
    varrendo: Mutex<Option<String>>,
    repo_padrao: Option<PathBuf>,
}

impl SelfImprove {
    /// `data_dir`: pasta de dados do Orion. `repo_padrao`: `ORION_AUTOMELHORIA_REPO`, usado se a tela não gravou outro.
    pub fn new(memory: Arc<Store>, conversa: Arc<Preempcao>, data_dir: &Path, repo_padrao: Option<PathBuf>) -> Arc<Self> {
        let sensor = Arc::new(SystemSensor::new(conversa, memory.clone()));
        let pause = Pause::new(sensor, memory.clone());
        let me = Arc::new(SelfImprove {
            queue: Arc::new(Queue::new(memory.clone())),
            pause,
            memory,
            pasta: data_dir.join("automelhoria"),
            parar: Arc::new(AtomicBool::new(false)),
            varrer: tokio::sync::Notify::new(),
            varrendo: Mutex::new(None),
            repo_padrao,
        });
        me.apply_config();
        me
    }

    pub fn enabled(&self) -> bool {
        self.memory.meta_get(META_ENABLED).as_deref() == Some("1")
    }

    pub fn repo_path(&self) -> Option<PathBuf> {
        self.memory.meta_get(META_REPO).filter(|s| !s.is_empty()).map(PathBuf::from).or_else(|| self.repo_padrao.clone())
    }

    /// Aplica o que está gravado: captura, pausa e repositório.
    pub fn apply_config(&self) {
        let on = self.enabled();
        let repo_ok = self.queue.set_repo(self.repo_path().as_deref());
        if on {
            capture::enable(Some(self.pasta.clone()));
        } else {
            capture::disable();
        }
        self.pause.set_enabled(on && repo_ok);
    }

    /// Liga ou desliga (pedido seu, pela tela com login; REGRAS.md: opt-in não liga sozinho).
    pub fn set_enabled(&self, on: bool) {
        let _ = self.memory.meta_set(META_ENABLED, if on { Some("1") } else { None });
        self.apply_config();
        if on {
            self.varrer.notify_waiters();
        }
    }

    /// Grava a pasta do repositório. Recusa a pasta que não é o repositório do Orion.
    pub fn set_repo(&self, caminho: &str) -> Result<(), String> {
        let p = crate::util::expanduser(caminho.trim());
        if super::source::Repo::open(&p).is_none() {
            return Err("Essa pasta não é o repositório do Orion (falta Orion_Rust/Cargo.toml).".into());
        }
        let _ = self.memory.meta_set(META_REPO, Some(&p.to_string_lossy()));
        self.apply_config();
        Ok(())
    }

    /// Pede uma varredura assim que o computador ficar livre.
    pub fn request_scan(&self) {
        let _ = self.memory.meta_set(META_LAST_SCAN, None);
        self.varrer.notify_waiters();
    }

    /// Estado para a tela.
    pub fn status(&self, en: bool) -> Value {
        let ultima: Value = self.memory.meta_get(META_LAST_SCAN).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        json!({
            "enabled": self.enabled(),
            "repo": self.repo_path().map(|p| p.to_string_lossy().to_string()),
            "repo_ok": self.queue.repo().is_some(),
            "pause": self.pause.status(en),
            "scanning": *self.varrendo.lock(),
            "last_scan": ultima,
            "capture": capture::stats(),
            "summary": self.queue.summary(),
        })
    }

    /// Para tudo (Orion fechando).
    pub fn stop(&self) {
        self.parar.store(true, Ordering::SeqCst);
        self.pause.shutdown();
        self.varrer.notify_waiters();
    }

    /// Liga o monitor da pausa, a coleta e a varredura.
    pub fn start(self: &Arc<Self>) {
        self.pause.spawn_monitor(self.parar.clone());
        let me = self.clone();
        tokio::spawn(async move {
            let mut voltas = 0u32;
            while !me.parar.load(Ordering::Relaxed) {
                tokio::time::sleep(INGEST).await;
                voltas += 1;
                if me.enabled() {
                    let m2 = me.clone();
                    // banco e git bloqueiam: fora do executor
                    let _ = tokio::task::spawn_blocking(move || m2.ingest(voltas.is_multiple_of(METRICS_EVERY))).await;
                }
            }
        });
        let me = self.clone();
        tokio::spawn(async move {
            while !me.parar.load(Ordering::Relaxed) {
                let m2 = me.clone();
                let devida = tokio::task::spawn_blocking(move || m2.enabled() && m2.queue.repo().is_some() && m2.scan_due()).await.unwrap_or(false);
                if devida {
                    me.pause.wait_free(&me.parar).await;
                    if me.parar.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Ok(vez) = me.pause.request("varredura") {
                        me.scan(&vez).await;
                    }
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(300)) => {}
                    _ = me.varrer.notified() => {}
                }
            }
        });
    }

    /// Leva para a fila o que o app em uso registrou (pânicos, erros, ferramentas, medidas).
    pub fn ingest(&self, com_medidas: bool) -> usize {
        let mut evs = capture::take_panics();
        evs.extend(capture::drain());
        if com_medidas {
            evs.extend(capture::metric_snapshots());
        }
        evs.into_iter().map(|e| self.queue.register(e)).filter(|r| !matches!(r, Registered::Rejected(_))).count()
    }

    /// Avaliações de uma rodada completa da automelhoria de inteligência (F26.05): registra as que vieram e
    /// fecha como resolvida a que não veio mais. Desligada ou sem repositório, não faz nada. Lê o Git: chame
    /// fora do executor.
    pub fn register_evaluations(&self, evidences: Vec<Evidence>) -> usize {
        if !self.enabled() || self.queue.repo().is_none() {
            return 0;
        }
        match registrar_em(&self.queue, Source::Evaluation, Parsed { evidences, complete: true }) {
            StepOutcome::Done { registered, .. } => registered,
            _ => 0,
        }
    }

    /// Precisa varrer: commit novo ou 24 h desde a última varredura completa.
    fn scan_due(&self) -> bool {
        let Some(repo) = self.queue.repo() else { return false };
        let Some(head) = repo.head() else { return false };
        let ultima: Value = self.memory.meta_get(META_LAST_SCAN).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        if ultima["commit"].as_str() != Some(head.as_str()) {
            return true;
        }
        let idade = ultima["at"].as_f64().map(|t| self.memory.now() - t).unwrap_or(f64::INFINITY);
        let completa = ETAPAS.iter().all(|e| matches!(ultima["steps"][*e]["state"].as_str(), Some("complete" | "unavailable" | "partial")));
        // no mesmo commit: de novo a cada 24 h; etapa que falhou ou foi interrompida tenta de novo depois de 1 h
        idade > RESCAN || (!completa && idade > RETRY)
    }

    /// Uma varredura inteira na vez dada. Devolve o que cada etapa fez.
    pub async fn scan(&self, vez: &Turn) -> Value {
        let Some(repo) = self.queue.repo() else { return json!({"error": "sem repositório"}) };
        let r2 = repo.clone();
        let (head, limpo) = tokio::task::spawn_blocking(move || (r2.head(), r2.clean())).await.unwrap_or((None, None));
        let Some(head) = head else { return json!({"error": "sem git"}) };
        let mut passos = serde_json::Map::new();
        if limpo != Some(true) {
            let r = json!({"commit": head, "at": self.memory.now(), "skipped": "mudanças pendentes no repositório", "steps": {}});
            let _ = self.memory.meta_set(META_LAST_SCAN, Some(&r.to_string()));
            return r;
        }
        for etapa in ETAPAS {
            if let Some(r) = vez.interrupted() {
                passos.insert(etapa.into(), StepOutcome::Interrupted(r).json());
                continue;
            }
            *self.varrendo.lock() = Some(etapa.to_string());
            let r = match etapa {
                "ci" => self.etapa_ci(&repo, &head).await,
                "clippy" => self.etapa_clippy(vez, &repo, &head).await,
                "audit" => self.etapa_audit(vez, &repo, &head).await,
                "outdated" => self.etapa_outdated(vez, &repo, &head).await,
                _ => self.etapa_testes(vez, &repo, &head).await,
            };
            passos.insert(etapa.into(), r.json());
            if matches!(r, StepOutcome::Interrupted(_)) {
                tracing::info!(target: "orion_core::self_improve", "varredura interrompida na etapa {etapa}");
            }
            let parcial = json!({"commit": head, "at": self.memory.now(), "steps": passos});
            let _ = self.memory.meta_set(META_LAST_SCAN, Some(&parcial.to_string()));
        }
        *self.varrendo.lock() = None;
        json!({"commit": head, "steps": passos})
    }

    /// Registra e, se a execução terminou, fecha o que sumiu dessa fonte (banco e git: fora do executor).
    async fn registrar(&self, fonte: Source, p: Parsed) -> StepOutcome {
        let q = self.queue.clone();
        tokio::task::spawn_blocking(move || registrar_em(&q, fonte, p)).await.unwrap_or_else(|e| StepOutcome::Failed(e.to_string()))
    }


    fn cargo(&self, repo: &super::source::Repo, args: &[&str]) -> Option<Command> {
        let cargo = crate::util::which("cargo")?;
        let mut c = Command::new(cargo);
        c.args(args).current_dir(repo.workspace()).env_clear().envs(crate::util::env_limpo()).env("CARGO_TERM_COLOR", "never");
        Some(c)
    }

    async fn rodar(&self, vez: &Turn, cmd: Command, prazo_min: u64) -> Result<String, StepOutcome> {
        match vez.run(cmd, Duration::from_secs(prazo_min * 60)).await {
            Ok(o) if o.truncated => Err(StepOutcome::Failed("saída grande demais".into())),
            Ok(o) => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
            Err(RunError::Interrupted(r)) => Err(StepOutcome::Interrupted(r)),
            Err(RunError::Timeout) => Err(StepOutcome::Failed(format!("passou de {prazo_min} min"))),
            Err(RunError::Spawn(e)) => Err(StepOutcome::Failed(crate::util::cortar(&e, 200))),
        }
    }

    async fn etapa_clippy(&self, vez: &Turn, repo: &super::source::Repo, head: &str) -> StepOutcome {
        let Some(cmd) = self.cargo(repo, &["clippy", "--locked", "--workspace", "--all-targets", "--keep-going", "--message-format=json"]) else { return StepOutcome::Unavailable("cargo") };
        match self.rodar(vez, cmd, 60).await {
            Ok(saida) => self.registrar(Source::Compiler, parsers::clippy_json(&saida, Some(head))).await,
            Err(e) => e,
        }
    }

    async fn etapa_testes(&self, vez: &Turn, repo: &super::source::Repo, head: &str) -> StepOutcome {
        let Some(cmd) = self.cargo(repo, &["test", "--locked", "--workspace", "--no-fail-fast"]) else { return StepOutcome::Unavailable("cargo") };
        match self.rodar(vez, cmd, 120).await {
            Ok(saida) => self.registrar(Source::Test, parsers::cargo_test(&saida, Some(head))).await,
            Err(e) => e,
        }
    }

    /// F26.04 primeiro: com a base RustSec no computador (a que o Orion baixa ou a do cargo-audit), o
    /// `orion-deps` verifica sem rede e só com o que vale para o Windows (versão exata, plataforma, aceitos
    /// no `deny.toml`). Sem base local, cai no `cargo audit`, que baixa a base e não separa plataforma.
    async fn etapa_audit(&self, vez: &Turn, repo: &super::source::Repo, head: &str) -> StepOutcome {
        if let Some(data) = self.pasta.parent().map(Path::to_path_buf) {
            let ws = repo.workspace();
            let commit = head.to_string();
            let local = tokio::task::spawn_blocking(move || {
                let db = orion_deps::advisory::load_best(&orion_deps::db_candidates(&data, dirs::home_dir().as_deref())).ok()?;
                let cargo = crate::util::which("cargo");
                Some(orion_deps::check(&ws, &db, cargo.as_deref(), &crate::util::env_limpo(), &chrono::Local::now().to_rfc3339()).map(|r| parsers::orion_deps(&r, Some(&commit))))
            })
            .await
            .ok()
            .flatten();
            if let Some(r) = vez.interrupted() {
                return StepOutcome::Interrupted(r);
            }
            match local {
                Some(Ok(p)) => return self.registrar(Source::Advisory, p).await,
                Some(Err(e)) => return StepOutcome::Failed(crate::util::cortar(&e.to_string(), 200)),
                None => {}
            }
        }
        // F27.02: no modo offline o `cargo audit` (que baixa a base) não roda; a verificação local acima não usa rede
        if orion_ai::rede::offline() {
            return StepOutcome::Unavailable("modo offline");
        }
        if crate::util::which("cargo-audit").is_none() {
            return StepOutcome::Unavailable("cargo-audit");
        }
        let Some(cmd) = self.cargo(repo, &["audit", "--json"]) else { return StepOutcome::Unavailable("cargo") };
        let mut m = orion_ai::saidas::medir("rustsec", "automelhoria_audit", "", 0, "");
        match self.rodar(vez, cmd, 10).await {
            Ok(saida) => {
                m.bytes_in = saida.len();
                let p = parsers::cargo_audit(&saida, Some(head));
                m.ok = p.complete;
                if !p.complete {
                    return StepOutcome::Failed("a base do RustSec não foi lida".into());
                }
                self.registrar(Source::Advisory, p).await
            }
            Err(e) => e,
        }
    }

    /// `cargo outdated` lê o índice público do crates.io; nada do Antônio sobe. A saída fica registrada.
    async fn etapa_outdated(&self, vez: &Turn, repo: &super::source::Repo, head: &str) -> StepOutcome {
        // F27.02: no modo offline nada sai do computador
        if orion_ai::rede::offline() {
            return StepOutcome::Unavailable("modo offline");
        }
        if crate::util::which("cargo-outdated").is_none() {
            return StepOutcome::Unavailable("cargo-outdated");
        }
        let Some(cmd) = self.cargo(repo, &["outdated", "--workspace", "--root-deps-only", "--format", "json"]) else { return StepOutcome::Unavailable("cargo") };
        let mut m = orion_ai::saidas::medir("crates.io", "automelhoria_outdated", "", 0, "");
        match self.rodar(vez, cmd, 20).await {
            Ok(saida) => {
                m.bytes_in = saida.len();
                let p = parsers::cargo_outdated(&saida, Some(head));
                m.ok = p.complete;
                self.registrar(Source::Outdated, p).await
            }
            Err(e) => e,
        }
    }

    /// Anotações do CI do `HEAD` pelo GitHub já conectado (só leitura).
    async fn etapa_ci(&self, repo: &super::source::Repo, head: &str) -> StepOutcome {
        // F27.02: no modo offline nada sai do computador
        if orion_ai::rede::offline() {
            return StepOutcome::Unavailable("modo offline");
        }
        let Some(slug) = crate::github::repo_do_projeto(&repo.root) else { return StepOutcome::Unavailable("repositório sem origem no GitHub") };
        let gh = crate::github::Github::novo();
        match gh.anotacoes(&slug, head).await {
            Ok(None) => StepOutcome::Unavailable("CI ainda rodando ou sem checks"),
            Ok(Some(a)) => self.registrar(Source::Ci, parsers::ci_annotations(&a, Some(head))).await,
            Err(e) => StepOutcome::Failed(e.to_string()),
        }
    }
}

/// Registra as evidências de uma etapa; com a execução completa, fecha o que sumiu dessa fonte.
fn registrar_em(q: &Queue, fonte: Source, p: Parsed) -> StepOutcome {
    let mut vistas = HashSet::new();
    let mut n = 0;
    for e in p.evidences {
        let r = q.register(e);
        if let Some(fp) = r.fingerprint() {
            vistas.insert(fp.to_string());
            if !matches!(r, Registered::Resolved { .. }) {
                n += 1;
            }
        }
    }
    // os testes que passaram fecham a si mesmos (três seguidas); o resto fecha o que não apareceu
    let fechadas = if p.complete && fonte != Source::Test { q.resolve_missing(fonte, &vistas) } else { 0 };
    StepOutcome::Done { complete: p.complete, registered: n, resolved: fechadas }
}
