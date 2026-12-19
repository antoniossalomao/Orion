//! Resolve o local de uma evidência para um arquivo do repositório do Orion e lê o trecho (F26.01, ADR 0010).
//!
//! É o que faz uma sugestão ser verificável: o caminho relatado (`file!()`, compilador, CI) vira um caminho
//! relativo à raiz do Git, conferido dentro dela; o arquivo é lido no commit em que a evidência nasceu
//! (`git show <commit>:<arquivo>`) e, sem ele, no disco, marcado como aproximado. Sem arquivo ou com a linha
//! fora dele, a evidência é recusada.

use super::evidence::{valid_commit, Location};
use regex::Regex;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

/// Pasta do workspace Rust dentro do repositório.
pub const WORKSPACE: &str = "Orion_Rust";
/// Linhas de contexto de cada lado no trecho.
const CONTEXTO: u32 = 3;
/// Arquivo maior que isso não é lido.
const MAX_ARQUIVO: usize = 4 * 1024 * 1024;

/// Local resolvido: o que a fila guarda.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    /// Caminho relativo à raiz do repositório, com `/`.
    pub path: String,
    pub line: u32,
    /// Função (ou item) em volta da linha; vazio se não houver.
    pub symbol: String,
    /// Linhas em volta, numeradas.
    pub snippet: String,
    /// Commit em que o trecho foi lido.
    pub commit: String,
    /// O trecho foi lido fora do commit da evidência (no disco ou no `HEAD`).
    pub approximate: bool,
}

/// Por que um local não resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    /// Caminho de fora do repositório (biblioteca de terceiros, `std`).
    OutsideRepo,
    /// O arquivo não existe no repositório.
    FileMissing,
    /// A linha não existe no arquivo.
    LineOutOfRange,
}

/// O repositório do Orion no disco.
#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf,
    git: Option<PathBuf>,
}

impl Repo {
    /// Abre a raiz do Git que contém `Orion_Rust/Cargo.toml`. `None` se a pasta não é o repositório do Orion.
    pub fn open(root: &Path) -> Option<Repo> {
        let root = std::fs::canonicalize(root).ok()?;
        if !root.join(WORKSPACE).join("Cargo.toml").is_file() {
            return None;
        }
        Some(Repo { root, git: crate::util::which("git") })
    }

    pub fn workspace(&self) -> PathBuf {
        self.root.join(WORKSPACE)
    }

    /// Roda `git` com argumentos fixos na raiz, sem shell e com ambiente limpo (REGRAS.md: segredos nunca
    /// em processo filho). Git sem `fsmonitor` nem paginador.
    pub fn git(&self, args: &[&str]) -> Option<Vec<u8>> {
        let git = self.git.as_ref()?;
        let mut argv = vec![git.to_string_lossy().to_string(), "-c".into(), "core.fsmonitor=false".into(), "-c".into(), "core.pager=".into(), "-C".into(), self.root.to_string_lossy().to_string()];
        argv.extend(args.iter().map(|a| a.to_string()));
        let r = crate::util::rodar(&argv, Some(&self.root), Duration::from_secs(20), None).ok()?;
        (r.codigo == Some(0)).then_some(r.stdout)
    }

    /// SHA do `HEAD`.
    pub fn head(&self) -> Option<String> {
        let s = String::from_utf8(self.git(&["rev-parse", "HEAD"])?).ok()?;
        let s = s.trim().to_string();
        valid_commit(&s).then_some(s)
    }

    /// Sem mudança pendente (arquivos rastreados ou novos). A varredura só roda assim: o que ela acha é do `HEAD`.
    pub fn clean(&self) -> Option<bool> {
        Some(self.git(&["status", "--porcelain", "--untracked-files=normal"])?.iter().all(|b| b.is_ascii_whitespace()))
    }

    /// Caminho relatado → relativo à raiz, conferido dentro dela. Caminho de biblioteca de terceiros, da
    /// `std` ou com `..` não resolve.
    pub fn relative(&self, reported: &str) -> Result<String, Miss> {
        let p = reported.trim().replace('\\', "/");
        let p = p.strip_prefix("./").unwrap_or(&p).to_string();
        if p.is_empty() || p.contains("/.cargo/registry/") || p.contains("/.cargo/git/") || p.starts_with("/rustc/") || p.contains("/rustlib/") {
            return Err(Miss::OutsideRepo);
        }
        let raiz = self.root.to_string_lossy().replace('\\', "/");
        let rel = if let Some(r) = p.strip_prefix(&format!("{raiz}/")) {
            r.to_string()
        } else if let Some(i) = p.find(&format!("/{WORKSPACE}/")) {
            p[i + 1..].to_string()
        } else if p.starts_with('/') || p.get(1..3) == Some(":/") {
            return Err(Miss::OutsideRepo);
        } else if p.starts_with(&format!("{WORKSPACE}/")) {
            p
        } else if self.root.join(WORKSPACE).join(&p).is_file() {
            // `file!()` e o compilador relatam relativo ao workspace (`crates/orion-core/src/x.rs`)
            format!("{WORKSPACE}/{p}")
        } else {
            p
        };
        let caminho = Path::new(&rel);
        if !caminho.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Miss::OutsideRepo);
        }
        Ok(rel)
    }

    /// Conteúdo de `rel` no `commit` (pelo Git) ou, sem ele ou se o Git não tem o arquivo, no disco.
    /// Devolve o texto, o commit usado e se é aproximado.
    pub fn read(&self, rel: &str, commit: Option<&str>) -> Result<(String, String, bool), Miss> {
        if let Some(c) = commit.filter(|c| valid_commit(c)) {
            if let Some(b) = self.git(&["show", &format!("{c}:{rel}")]) {
                if b.len() <= MAX_ARQUIVO {
                    if let Ok(t) = String::from_utf8(b) {
                        return Ok((t, c.to_string(), false));
                    }
                }
            }
        }
        let alvo = self.root.join(rel);
        // link simbólico para fora da raiz não conta
        let real = std::fs::canonicalize(&alvo).map_err(|_| Miss::FileMissing)?;
        if !real.starts_with(&self.root) || !real.is_file() {
            return Err(Miss::FileMissing);
        }
        if std::fs::metadata(&real).map(|m| m.len() as usize > MAX_ARQUIVO).unwrap_or(true) {
            return Err(Miss::FileMissing);
        }
        let t = std::fs::read_to_string(&real).map_err(|_| Miss::FileMissing)?;
        let head = self.head().unwrap_or_default();
        // lido do disco: exato só quando a evidência é do HEAD e não há mudança pendente
        let exato = commit.is_some_and(|c| !head.is_empty() && head.starts_with(c)) && self.clean() == Some(true);
        Ok((t, head, !exato))
    }

    /// Resolve um local relatado.
    pub fn resolve(&self, loc: &Location, commit: Option<&str>) -> Result<Resolved, Miss> {
        let rel = self.relative(&loc.path)?;
        let (texto, usado, approximate) = self.read(&rel, commit)?;
        resolve_in(&rel, &texto, loc.line, &usado, approximate)
    }

    /// Linha de `[[package]] name = "<pacote>"` com a versão dada no `Cargo.lock` do workspace.
    pub fn resolve_lockfile(&self, package: &str, version: &str, commit: Option<&str>) -> Result<Resolved, Miss> {
        let rel = format!("{WORKSPACE}/Cargo.lock");
        let (texto, usado, approximate) = self.read(&rel, commit)?;
        let linhas: Vec<&str> = texto.lines().collect();
        let nome = format!("name = \"{package}\"");
        let ver = format!("version = \"{version}\"");
        let linha = linhas.iter().enumerate().find(|(i, l)| l.trim() == nome && linhas.get(i + 1).is_some_and(|v| v.trim() == ver)).map(|(i, _)| i as u32 + 1).ok_or(Miss::LineOutOfRange)?;
        resolve_in(&rel, &texto, linha, &usado, approximate)
    }

    /// Linha que declara a dependência: primeiro o `Cargo.toml` do workspace, depois o relatado e os dos crates.
    pub fn resolve_manifest(&self, package: &str, manifest: Option<&str>, commit: Option<&str>) -> Result<Resolved, Miss> {
        // o do workspace primeiro: é lá que as versões moram (`x.workspace = true` nos crates)
        let mut candidatos = vec![format!("{WORKSPACE}/Cargo.toml")];
        if let Some(m) = manifest {
            if let Ok(r) = self.relative(m) {
                candidatos.push(r);
            }
        }
        if let Ok(rd) = std::fs::read_dir(self.workspace().join("crates")) {
            let mut crates: Vec<String> = rd.flatten().map(|e| format!("{WORKSPACE}/crates/{}/Cargo.toml", e.file_name().to_string_lossy())).collect();
            crates.sort();
            candidatos.extend(crates);
        }
        for rel in candidatos {
            let Ok((texto, usado, approximate)) = self.read(&rel, commit) else { continue };
            if let Some(linha) = dependency_line(&texto, package) {
                return resolve_in(&rel, &texto, linha, &usado, approximate);
            }
        }
        Err(Miss::FileMissing)
    }
}

/// Trecho e símbolo da `linha` (1 = primeira) em `texto`.
pub fn resolve_in(rel: &str, texto: &str, linha: u32, commit: &str, approximate: bool) -> Result<Resolved, Miss> {
    let linhas: Vec<&str> = texto.lines().collect();
    if linha == 0 || linha as usize > linhas.len() {
        return Err(Miss::LineOutOfRange);
    }
    Ok(Resolved { path: rel.to_string(), line: linha, symbol: enclosing_symbol(&linhas, linha, rel), snippet: snippet(&linhas, linha), commit: commit.to_string(), approximate })
}

/// Linhas `linha-3` a `linha+3`, numeradas, com `›` na da evidência.
pub fn snippet(linhas: &[&str], linha: u32) -> String {
    let ini = linha.saturating_sub(CONTEXTO).max(1);
    let fim = (linha + CONTEXTO).min(linhas.len() as u32);
    (ini..=fim)
        .map(|n| {
            let marca = if n == linha { '›' } else { ' ' };
            let texto: String = linhas[(n - 1) as usize].chars().take(200).collect();
            format!("{marca}{n:>5} │ {texto}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

static FN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:default\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+\S+\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap());
static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|mod|static|const|type|union)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap());
static IMPL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:unsafe\s+)?impl(?:<[^>]*>)?\s+(?:[A-Za-z0-9_:<>, ]+\s+for\s+)?([A-Za-z_][A-Za-z0-9_]*)").unwrap());
static SECAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\[\[?([^\]]+)\]\]?\s*$").unwrap());

/// Função em volta da linha (`fn nome`, com o `impl Tipo` quando houver); no TOML, a seção.
pub fn enclosing_symbol(linhas: &[&str], linha: u32, rel: &str) -> String {
    let ate = (linha as usize).min(linhas.len());
    let toml = rel.ends_with(".toml") || rel.ends_with(".lock");
    let mut func = None;
    for i in (0..ate).rev() {
        let l = linhas[i];
        if toml {
            if let Some(c) = SECAO.captures(l) {
                return format!("[{}]", c[1].trim());
            }
            continue;
        }
        if func.is_none() {
            if let Some(c) = FN.captures(l) {
                func = Some(c[1].to_string());
                // a função de nível zero de indentação não tem impl em volta
                if !l.starts_with(char::is_whitespace) {
                    return format!("fn {}", &c[1]);
                }
                continue;
            }
            if let Some(c) = ITEM.captures(l) {
                if !l.starts_with(char::is_whitespace) {
                    return c[1].to_string();
                }
            }
        } else if let Some(c) = IMPL.captures(l) {
            if !l.starts_with(char::is_whitespace) {
                return format!("{}::{}", &c[1], func.unwrap_or_default());
            }
        } else if !l.starts_with(char::is_whitespace) && !l.trim().is_empty() && !l.trim_start().starts_with("//") && !l.trim_start().starts_with('#') && !l.trim_start().starts_with('}') {
            // saiu do bloco sem achar impl (mod, trait): fica a função
            break;
        }
    }
    func.map(|f| format!("fn {f}")).unwrap_or_default()
}

/// Linha (1 = primeira) que declara `pacote` numa seção de dependências do manifesto.
pub fn dependency_line(texto: &str, pacote: &str) -> Option<u32> {
    let mut em_deps = false;
    let chave = Regex::new(&format!(r#"^\s*"?{}"?\s*(?:=|\.)"#, regex::escape(pacote))).ok()?;
    for (i, l) in texto.lines().enumerate() {
        if let Some(c) = SECAO.captures(l) {
            let s = c[1].trim();
            em_deps = s.ends_with("dependencies") || s.contains("dependencies.");
            if s.ends_with(&format!("dependencies.{pacote}")) {
                return Some(i as u32 + 1);
            }
            continue;
        }
        if em_deps && chave.is_match(l) {
            return Some(i as u32 + 1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_falso() -> (tempfile::TempDir, Repo) {
        let d = tempfile::tempdir().unwrap();
        let ws = d.path().join(WORKSPACE);
        std::fs::create_dir_all(ws.join("crates/orion-core/src")).unwrap();
        std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = []\n\n[workspace.dependencies]\ntokio = { version = \"1\" }\nserde = \"1\"\n").unwrap();
        std::fs::write(ws.join("Cargo.lock"), "[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"time\"\nversion = \"0.3.1\"\n").unwrap();
        std::fs::write(
            ws.join("crates/orion-core/src/agent.rs"),
            "use x;\n\npub struct Agent;\n\nimpl Agent {\n    pub async fn run(&self) {\n        let a = 1;\n        panic!(\"x\");\n    }\n}\n\nfn solta() {\n    todo!()\n}\n",
        )
        .unwrap();
        let r = Repo::open(d.path()).unwrap();
        (d, r)
    }

    #[test]
    fn caminho_relatado_vira_relativo_a_raiz() {
        let (_d, r) = repo_falso();
        assert_eq!(r.relative("crates/orion-core/src/agent.rs").unwrap(), "Orion_Rust/crates/orion-core/src/agent.rs");
        assert_eq!(r.relative("Orion_Rust\\crates\\orion-core\\src\\agent.rs").unwrap(), "Orion_Rust/crates/orion-core/src/agent.rs");
        assert_eq!(r.relative("C:/a/b/Orion_Rust/crates/orion-core/src/agent.rs").unwrap(), "Orion_Rust/crates/orion-core/src/agent.rs");
        assert_eq!(r.relative("/home/u/.cargo/registry/src/x/tokio/lib.rs"), Err(Miss::OutsideRepo));
        assert_eq!(r.relative("/rustc/abc/library/core/src/option.rs"), Err(Miss::OutsideRepo));
        assert_eq!(r.relative("../fora.rs"), Err(Miss::OutsideRepo));
        assert_eq!(r.relative("/etc/passwd"), Err(Miss::OutsideRepo));
    }

    #[test]
    fn resolve_trecho_e_funcao_em_volta() {
        let (_d, r) = repo_falso();
        let res = r.resolve(&Location::new("crates/orion-core/src/agent.rs", 8), None).unwrap();
        assert_eq!(res.path, "Orion_Rust/crates/orion-core/src/agent.rs");
        assert_eq!(res.symbol, "Agent::run");
        assert!(res.snippet.contains("›    8 │         panic!(\"x\");"));
        assert!(res.approximate);
        let solta = r.resolve(&Location::new("crates/orion-core/src/agent.rs", 13), None).unwrap();
        assert_eq!(solta.symbol, "fn solta");
        assert_eq!(r.resolve(&Location::new("crates/orion-core/src/agent.rs", 99), None), Err(Miss::LineOutOfRange));
        assert_eq!(r.resolve(&Location::new("crates/orion-core/src/nao.rs", 1), None), Err(Miss::FileMissing));
    }

    #[test]
    fn acha_a_linha_do_pacote_no_lock_e_no_manifesto() {
        let (_d, r) = repo_falso();
        let l = r.resolve_lockfile("time", "0.3.1", None).unwrap();
        assert_eq!((l.path.as_str(), l.line, l.symbol.as_str()), ("Orion_Rust/Cargo.lock", 6, "[package]"));
        assert_eq!(r.resolve_lockfile("time", "9.9.9", None), Err(Miss::LineOutOfRange));
        let m = r.resolve_manifest("serde", None, None).unwrap();
        assert_eq!((m.path.as_str(), m.line), ("Orion_Rust/Cargo.toml", 6));
        assert_eq!(m.symbol, "[workspace.dependencies]");
    }

    #[test]
    fn linha_da_dependencia_em_formas_diferentes() {
        let t = "[package]\nname = \"x\"\n\n[dependencies]\nserde.workspace = true\n\"tokio\" = \"1\"\n\n[dependencies.regex]\nversion = \"1\"\n";
        assert_eq!(dependency_line(t, "serde"), Some(5));
        assert_eq!(dependency_line(t, "tokio"), Some(6));
        assert_eq!(dependency_line(t, "regex"), Some(8));
        assert_eq!(dependency_line(t, "name"), None);
    }
}
