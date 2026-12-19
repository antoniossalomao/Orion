//! `Cargo.lock`: a lista exata do que entra na compilação (nome, versão, origem e dependências).

use crate::DepsError;
use semver::Version;
use serde::Deserialize;

/// Teto de tamanho lido (o do Orion tem ~350 KB).
pub const MAX_LOCK: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct LockPackage {
    pub name: String,
    pub version: Version,
    /// `None`: pacote do próprio workspace (caminho local).
    pub source: Option<String>,
    /// Índices em `Lockfile::packages`.
    pub dependencies: Vec<usize>,
}

impl LockPackage {
    pub fn is_local(&self) -> bool {
        self.source.is_none()
    }
    pub fn is_registry(&self) -> bool {
        self.source.as_deref().is_some_and(|s| s.starts_with("registry+") || s.starts_with("sparse+"))
    }
    pub fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Lockfile {
    pub packages: Vec<LockPackage>,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    package: Vec<RawPackage>,
}

#[derive(Deserialize)]
struct RawPackage {
    name: String,
    version: String,
    source: Option<String>,
    #[serde(default)]
    dependencies: Vec<String>,
}

impl Lockfile {
    pub fn parse(text: &str) -> Result<Self, DepsError> {
        if text.len() > MAX_LOCK {
            return Err(DepsError::Lock("Cargo.lock grande demais".into()));
        }
        let raw: Raw = toml::from_str(text).map_err(|e| DepsError::Lock(format!("Cargo.lock ilegível: {}", e.message())))?;
        let mut packages = Vec::with_capacity(raw.package.len());
        for p in &raw.package {
            let version = Version::parse(&p.version).map_err(|e| DepsError::Lock(format!("versão {:?} de {}: {e}", p.version, p.name)))?;
            packages.push(LockPackage { name: p.name.clone(), version, source: p.source.clone(), dependencies: vec![] });
        }
        let mut lock = Lockfile { packages };
        for (i, p) in raw.package.iter().enumerate() {
            let mut deps = vec![];
            for d in &p.dependencies {
                let j = lock.resolve(d).ok_or_else(|| DepsError::Lock(format!("dependência {d:?} de {} sem pacote no Cargo.lock", p.name)))?;
                deps.push(j);
            }
            lock.packages[i].dependencies = deps;
        }
        Ok(lock)
    }

    /// Entrada de `dependencies`: `"nome"`, `"nome versão"` ou `"nome versão (origem)"`.
    fn resolve(&self, spec: &str) -> Option<usize> {
        let mut parts = spec.splitn(3, ' ');
        let name = parts.next()?;
        let version = parts.next().and_then(|v| Version::parse(v).ok());
        let source = parts.next().map(|s| s.trim_start_matches('(').trim_end_matches(')'));
        let mut found = self.packages.iter().enumerate().filter(|(_, p)| p.name == name && version.as_ref().is_none_or(|v| &p.version == v) && source.is_none_or(|s| p.source.as_deref() == Some(s)));
        let first = found.next()?.0;
        // nome solto que casa com mais de um pacote seria ambíguo; o Cargo nunca escreve assim
        found.next().is_none().then_some(first)
    }

    pub fn find(&self, name: &str, version: &Version) -> Option<usize> {
        self.packages.iter().position(|p| p.name == name && &p.version == version)
    }

    pub fn local_members(&self) -> Vec<usize> {
        (0..self.packages.len()).filter(|&i| self.packages[i].is_local()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK: &str = r#"
version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = [
 "foo 1.0.0",
 "foo 2.1.0",
 "bar",
]

[[package]]
name = "foo"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "foo"
version = "2.1.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "bar"
version = "0.3.0-rc.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["foo 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)"]
"#;

    #[test]
    fn le_pacotes_e_arestas() {
        let l = Lockfile::parse(LOCK).unwrap();
        assert_eq!(l.packages.len(), 4);
        assert_eq!(l.local_members(), vec![0]);
        assert_eq!(l.packages[0].dependencies, vec![1, 2, 3]);
        assert_eq!(l.packages[3].dependencies, vec![1]);
        assert_eq!(l.packages[3].version.pre.as_str(), "rc.1");
        assert!(l.packages[1].is_registry());
        assert_eq!(l.find("foo", &Version::parse("2.1.0").unwrap()), Some(2));
    }

    #[test]
    fn recusa_lock_quebrado() {
        assert!(Lockfile::parse("[[package]]\nname = \"a\"\nversion = \"x\"\n").is_err());
        assert!(Lockfile::parse("[[package]]\nname = \"a\"\nversion = \"1.0.0\"\ndependencies = [\"sumiu\"]\n").is_err());
    }
}
