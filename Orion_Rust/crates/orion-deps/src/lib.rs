//! F26.04 — Auditoria contínua das dependências do Orion.
//!
//! Confere cada biblioteca do `Cargo.lock` contra a base pública de falhas do Rust (RustSec), guardada
//! neste computador. A verificação não usa rede: lê o `Cargo.lock`, a base local e, se o Cargo estiver
//! instalado, o grafo real (`cargo metadata --offline`). Só atualizar a base sai do computador, para um
//! destino fixo (o arquivo da RustSec no GitHub), por clique seu ou com a opção semanal ligada.
//!
//! Para não gerar falso positivo: a versão exata é comparada com as faixas corrigidas; o que o Cargo não
//! compila para o Windows, o que vale para outro sistema e o que já foi aceito com motivo no `deny.toml`
//! saem dos achados; o caminho de uso (dentro do executável, só na compilação, só em testes) e a chamada
//! à função afetada ajustam a prioridade. Cada achado vira uma sugestão para a fila de automelhoria.

pub mod advisory;
pub mod audit;
pub mod cvss;
pub mod graph;
pub mod lockfile;
pub mod source;
pub mod suggest;
pub mod update;
pub mod usage;
pub mod versions;

pub use advisory::{Database, DbInfo};
pub use audit::{audit, Finding, Fix, Kind, Report};
pub use graph::{Graph, Reach};
pub use suggest::{headline, suggestions, Suggestion};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum DepsError {
    #[error("{0}")]
    Lock(String),
    #[error("{0}")]
    Db(String),
    #[error("{0}")]
    Metadata(String),
    #[error("{0}")]
    Download(String),
}

/// Pasta da base que o Orion baixa, dentro da pasta de dados.
pub fn db_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("advisory-db")
}

/// Onde procurar a base: a do Orion e a cópia do cargo-audit (`~/.cargo/advisory-db`), se houver; vale a
/// mais nova.
pub fn db_candidates(data_dir: &Path, home: Option<&Path>) -> Vec<(PathBuf, &'static str)> {
    let mut c = vec![(db_dir(data_dir), "orion")];
    if let Some(h) = home {
        c.push((h.join(".cargo").join("advisory-db"), "cargo-audit"));
    }
    c
}

/// Faz a verificação no workspace `ws`. Com `cargo`, tenta o grafo real; se o Cargo falhar (sem rede e
/// sem o índice baixado, por exemplo), segue com o grafo do `Cargo.lock` e diz isso nas notas.
pub fn check(ws: &Path, db: &Database, cargo: Option<&Path>, env: &HashMap<String, String>, now: &str) -> Result<Report, DepsError> {
    let path = ws.join("Cargo.lock");
    let meta = std::fs::metadata(&path).map_err(|e| DepsError::Lock(format!("{}: {e}", path.display())))?;
    if meta.len() > lockfile::MAX_LOCK as u64 {
        return Err(DepsError::Lock("Cargo.lock grande demais".into()));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| DepsError::Lock(e.to_string()))?;
    let lock = lockfile::Lockfile::parse(&text)?;
    let mut fallback_note = None;
    let graph = match cargo.map(|c| source::cargo_metadata(ws, c, env, Duration::from_secs(120)).and_then(|v| Graph::from_metadata(&v, source::TARGET))) {
        Some(Ok(g)) => g,
        Some(Err(e)) => {
            fallback_note = Some(format!("O cargo metadata não rodou ({e})."));
            Graph::from_lock(&lock)
        }
        None => {
            fallback_note = Some("Cargo não encontrado neste computador.".into());
            Graph::from_lock(&lock)
        }
    };
    let accepted = source::accepted(ws);
    let mut report = audit::audit(&lock, &graph, db, &accepted, Some(ws), now);
    if let Some(n) = fallback_note {
        report.notes.insert(0, n);
    }
    Ok(report)
}
