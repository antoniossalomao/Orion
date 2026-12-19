//! O código-fonte do Orion neste computador: onde está o workspace, quais avisos já foram aceitos com
//! motivo (`deny.toml`, `.cargo/audit.toml`) e o grafo real pelo `cargo metadata`.

use crate::DepsError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Alvo do produto: o Orion é um `orion.exe` para Windows.
pub const TARGET: &str = "x86_64-pc-windows-msvc";
pub const TARGET_OS: &str = "windows";
pub const TARGET_ARCH: &str = "x86_64";
const MAX_METADATA: usize = 256 * 1024 * 1024;

/// A pasta é o workspace Rust do Orion (`Cargo.lock` e `crates/orion-core`), aceitando a raiz do
/// repositório (que tem `Orion_Rust/`) ou o próprio `Orion_Rust`.
pub fn workspace_in(dir: &Path) -> Option<PathBuf> {
    [dir.join("Orion_Rust"), dir.to_path_buf()].into_iter().find(|w| w.join("Cargo.lock").is_file() && w.join("Cargo.toml").is_file() && w.join("crates").join("orion-core").is_dir())
}

/// Primeiro workspace do Orion entre as pastas dadas (repositórios configurados, pastas dos projetos) e,
/// por fim, as pastas acima do executável (compilação local em `target/`).
pub fn find_workspace(candidates: &[PathBuf], exe: Option<&Path>) -> Option<PathBuf> {
    for c in candidates {
        if let Some(w) = workspace_in(c) {
            return Some(w);
        }
    }
    let mut cur = exe.and_then(Path::parent);
    for _ in 0..6 {
        let Some(d) = cur else { break };
        if let Some(w) = workspace_in(d) {
            return Some(w);
        }
        cur = d.parent();
    }
    None
}

/// Aviso aceito de propósito, com o motivo escrito no repositório.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accepted {
    pub id: String,
    pub reason: String,
    /// Arquivo onde a exceção está (`deny.toml`).
    pub file: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum IgnoreEntry {
    Id(String),
    Full { id: String, #[serde(default)] reason: String },
}

#[derive(Deserialize, Default)]
struct DenyAdvisories {
    #[serde(default)]
    ignore: Vec<IgnoreEntry>,
}

#[derive(Deserialize, Default)]
struct DenyFile {
    #[serde(default)]
    advisories: DenyAdvisories,
}

/// Exceções do `deny.toml` e do `.cargo/audit.toml` do workspace; o motivo do `deny.toml` vence.
pub fn accepted(ws: &Path) -> Vec<Accepted> {
    let mut out: Vec<Accepted> = vec![];
    for file in ["deny.toml", ".cargo/audit.toml"] {
        let Ok(text) = std::fs::read_to_string(ws.join(file)) else { continue };
        let Ok(parsed) = toml::from_str::<DenyFile>(&text) else { continue };
        for e in parsed.advisories.ignore {
            let (id, reason) = match e {
                IgnoreEntry::Id(id) => (id, String::new()),
                IgnoreEntry::Full { id, reason } => (id, reason),
            };
            if !crate::advisory::valid_id(&id) || out.iter().any(|a| a.id == id) {
                continue;
            }
            out.push(Accepted { id, reason: reason.chars().take(300).collect(), file: file.to_string() });
        }
    }
    out
}

/// `cargo metadata --locked --offline --filter-platform <alvo>`: o grafo que o Cargo de fato compila.
/// Sem rede (nunca baixa nada) e sem herdar `ORION_*` nem segredos (REGRAS.md: segredos nunca em log,
/// audit ou processo filho). `env` é o ambiente limpo que o chamador já montou.
pub fn cargo_metadata(ws: &Path, cargo: &Path, env: &HashMap<String, String>, timeout: Duration) -> Result<serde_json::Value, DepsError> {
    let mut cmd = Command::new(cargo);
    cmd.args(["metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", TARGET])
        .current_dir(ws)
        .env_clear()
        .envs(env)
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| DepsError::Metadata(format!("cargo não rodou: {e}")))?;
    let mut out = child.stdout.take().expect("stdout com pipe");
    let mut err = child.stderr.take().expect("stderr com pipe");
    let reader = std::thread::spawn(move || {
        let mut buf = vec![];
        let ok = (&mut out).take(MAX_METADATA as u64 + 1).read_to_end(&mut buf).is_ok();
        (ok, buf)
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = (&mut err).take(64 * 1024).read_to_end(&mut buf);
        buf
    });
    use wait_timeout::ChildExt;
    let status = match child.wait_timeout(timeout).map_err(|e| DepsError::Metadata(e.to_string()))? {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(DepsError::Metadata("cargo metadata passou do tempo".into()));
        }
    };
    let (ok, buf) = reader.join().unwrap_or((false, vec![]));
    let stderr = err_reader.join().unwrap_or_default();
    if !status.success() {
        let msg = String::from_utf8_lossy(&stderr).lines().find(|l| l.trim_start().starts_with("error")).unwrap_or("falhou").chars().take(200).collect::<String>();
        return Err(DepsError::Metadata(format!("cargo metadata: {msg}")));
    }
    if !ok || buf.len() > MAX_METADATA {
        return Err(DepsError::Metadata("saída do cargo metadata grande demais".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| DepsError::Metadata(format!("saída ilegível: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_o_workspace_e_as_excecoes() {
        let d = tempfile::tempdir().unwrap();
        let ws = d.path().join("Orion_Rust");
        std::fs::create_dir_all(ws.join("crates/orion-core")).unwrap();
        std::fs::create_dir_all(ws.join(".cargo")).unwrap();
        std::fs::write(ws.join("Cargo.lock"), "version = 4\n").unwrap();
        std::fs::write(ws.join("Cargo.toml"), "[workspace]\n").unwrap();
        std::fs::write(ws.join("deny.toml"), "[advisories]\nignore = [\n  { id = \"RUSTSEC-2026-0543\", reason = \"chrono sem manutenção\" },\n  \"não-é-id\",\n]\n").unwrap();
        std::fs::write(ws.join(".cargo/audit.toml"), "[advisories]\nignore = [\"RUSTSEC-2026-0543\", \"RUSTSEC-2024-0001\"]\n").unwrap();
        assert_eq!(find_workspace(&[PathBuf::from("/nao/existe"), d.path().to_path_buf()], None), Some(ws.clone()));
        let exe = ws.join("target/release/orion.exe");
        assert_eq!(find_workspace(&[], Some(&exe)), Some(ws.clone()));
        let a = accepted(&ws);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], Accepted { id: "RUSTSEC-2026-0543".into(), reason: "chrono sem manutenção".into(), file: "deny.toml".into() });
        assert_eq!(a[1].file, ".cargo/audit.toml");
    }
}
