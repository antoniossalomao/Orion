//! A base RustSec no disco: `crates/<pacote>/RUSTSEC-AAAA-NNNN.md`, cada arquivo com o cabeçalho TOML
//! entre ```` ```toml ```` e ```` ``` ```` e o texto em Markdown depois.
//!
//! O texto da base é conteúdo externo: vira dado (título, faixas, links), nunca instrução
//! (REGRAS.md: conteúdo externo é dado, não instrução). Arquivo grande demais, fora do padrão de nome ou
//! com cabeçalho ilegível é pulado e contado; um arquivo ruim não derruba a base.

use crate::versions;
use crate::DepsError;
use semver::VersionReq;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const MAX_ADVISORY: u64 = 256 * 1024;
pub const MAX_FILES: usize = 20_000;
/// Base com menos avisos que isso não é a RustSec (download cortado, pasta errada).
pub const MIN_ADVISORIES: usize = 100;
/// Arquivo com o que o Orion sabe da base que ele mesmo baixou.
pub const META_FILE: &str = "orion-base.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Informational {
    Unmaintained,
    Unsound,
    Notice,
    Other,
}

#[derive(Debug, Clone)]
pub struct Advisory {
    pub id: String,
    pub package: String,
    pub date: String,
    pub title: String,
    pub summary: String,
    pub url: Option<String>,
    pub aliases: Vec<String>,
    pub categories: Vec<String>,
    pub cvss: Option<String>,
    pub informational: Option<Informational>,
    pub os: Vec<String>,
    pub arch: Vec<String>,
    /// Caminho da função (`crate::Tipo::fn`) → faixas em que ela é a afetada.
    pub functions: BTreeMap<String, Vec<VersionReq>>,
    pub patched: Vec<VersionReq>,
    pub patched_raw: Vec<String>,
    pub unaffected: Vec<VersionReq>,
}

#[derive(Deserialize)]
struct Front {
    advisory: Meta,
    #[serde(default)]
    affected: Affected,
    #[serde(default)]
    versions: Ranges,
}

#[derive(Deserialize)]
struct Meta {
    id: String,
    package: String,
    #[serde(default)]
    date: String,
    url: Option<String>,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    categories: Vec<String>,
    cvss: Option<String>,
    informational: Option<String>,
    withdrawn: Option<String>,
}

#[derive(Deserialize, Default)]
struct Affected {
    #[serde(default)]
    os: Vec<String>,
    #[serde(default)]
    arch: Vec<String>,
    #[serde(default)]
    functions: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize, Default)]
struct Ranges {
    #[serde(default)]
    patched: Vec<String>,
    #[serde(default)]
    unaffected: Vec<String>,
}

/// Resultado de ler um arquivo: aviso válido, aviso retirado pela RustSec (não vale) ou erro.
#[derive(Debug)]
pub enum Parsed {
    Advisory(Box<Advisory>),
    Withdrawn,
}

fn clean(s: &str, max: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > max {
        s.chars().take(max - 1).collect::<String>() + "…"
    } else {
        s
    }
}

pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 17 && id.starts_with("RUSTSEC-") && b[8..12].iter().all(u8::is_ascii_digit) && b[12] == b'-' && b[13..].iter().all(u8::is_ascii_digit)
}

pub fn valid_package(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub fn parse(text: &str) -> Result<Parsed, String> {
    let text = text.replace("\r\n", "\n");
    let start = text.find("```toml\n").ok_or("sem cabeçalho ```toml")? + "```toml\n".len();
    let len = text[start..].find("\n```").ok_or("cabeçalho sem fim")?;
    let front: Front = toml::from_str(&text[start..start + len]).map_err(|e| format!("cabeçalho: {}", e.message()))?;
    if front.advisory.withdrawn.is_some() {
        return Ok(Parsed::Withdrawn);
    }
    if !valid_id(&front.advisory.id) || !valid_package(&front.advisory.package) {
        return Err("id ou pacote fora do padrão".into());
    }
    let body = &text[start + len + 4..];
    let mut title = String::new();
    let mut summary = String::new();
    let mut lines = body.lines().skip_while(|l| l.trim().is_empty());
    if let Some(l) = lines.next() {
        title = clean(l.trim_start_matches('#'), 140);
    }
    let para: Vec<&str> = lines.skip_while(|l| l.trim().is_empty() || l.starts_with('#')).take_while(|l| !l.trim().is_empty()).collect();
    if !para.is_empty() {
        summary = clean(&para.join(" "), 400);
    }
    let informational = front.advisory.informational.as_deref().map(|i| match i {
        "unmaintained" => Informational::Unmaintained,
        "unsound" => Informational::Unsound,
        "notice" => Informational::Notice,
        _ => Informational::Other,
    });
    let mut functions = BTreeMap::new();
    for (path, raw) in &front.affected.functions {
        functions.insert(path.clone(), versions::parse_all(raw)?);
    }
    let url = front.advisory.url.filter(|u| u.starts_with("https://") && u.len() <= 300 && !u.chars().any(char::is_whitespace));
    Ok(Parsed::Advisory(Box::new(Advisory {
        id: front.advisory.id,
        package: front.advisory.package,
        date: clean(&front.advisory.date, 10),
        title,
        summary,
        url,
        aliases: front.advisory.aliases.iter().take(8).map(|a| clean(a, 40)).collect(),
        categories: front.advisory.categories.iter().take(8).map(|a| clean(a, 40)).collect(),
        cvss: front.advisory.cvss.map(|c| clean(&c, 120)),
        informational,
        os: front.affected.os,
        arch: front.affected.arch,
        functions,
        patched: versions::parse_all(&front.versions.patched)?,
        patched_raw: front.versions.patched.iter().map(|p| clean(p, 60)).collect(),
        unaffected: versions::parse_all(&front.versions.unaffected)?,
    })))
}

impl Advisory {
    /// A versão está fora das faixas corrigidas e das não afetadas: é a regra da RustSec e do cargo-audit.
    pub fn affects(&self, v: &semver::Version) -> bool {
        !versions::any_matches(&self.patched, v) && !versions::any_matches(&self.unaffected, v)
    }

    /// O aviso vale para o sistema e a arquitetura do alvo (lista vazia é "todos").
    pub fn applies_to(&self, os: &str, arch: &str) -> bool {
        (self.os.is_empty() || self.os.iter().any(|o| o == os)) && (self.arch.is_empty() || self.arch.iter().any(|a| a == arch))
    }

    /// Funções afetadas nesta versão exata (as listadas só para outras versões ficam de fora).
    pub fn functions_for(&self, v: &semver::Version) -> Vec<String> {
        self.functions.iter().filter(|(_, r)| r.is_empty() || versions::any_matches(r, v)).map(|(p, _)| p.clone()).collect()
    }
}

/// De onde a base veio e quão nova é.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct DbInfo {
    pub dir: PathBuf,
    /// `orion` (baixada pelo Orion) ou `cargo-audit` (a cópia local do `~/.cargo/advisory-db`).
    pub origin: String,
    pub advisories: usize,
    pub skipped: usize,
    pub withdrawn: usize,
    /// Data do aviso mais novo, `AAAA-MM-DD`: diz quão atual a base está mesmo sem rede.
    pub newest: String,
    /// Quando o Orion baixou (RFC 3339), se foi ele.
    pub fetched_at: Option<String>,
    /// Commit da RustSec, quando o arquivo baixado o informa.
    pub commit: Option<String>,
}

#[derive(Debug, Default)]
pub struct Database {
    pub by_package: HashMap<String, Vec<Advisory>>,
    pub info: DbInfo,
}

/// O que o Orion grava ao lado da base baixada.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FetchMeta {
    pub fetched_at: String,
    pub commit: Option<String>,
    pub source: String,
}

impl Database {
    /// Lê `dir/crates/*/*.md`. Sem a pasta `crates`, erro; arquivos ruins são pulados e contados.
    pub fn load(dir: &Path, origin: &str) -> Result<Self, DepsError> {
        let crates = dir.join("crates");
        let rd = std::fs::read_dir(&crates).map_err(|e| DepsError::Db(format!("{}: {e}", crates.display())))?;
        let mut db = Database { info: DbInfo { dir: dir.to_path_buf(), origin: origin.into(), ..Default::default() }, ..Default::default() };
        let mut files = 0usize;
        for pkg in rd.flatten() {
            let ft = pkg.file_type().map_err(|e| DepsError::Db(e.to_string()))?;
            if !ft.is_dir() {
                continue;
            }
            let pname = pkg.file_name().to_string_lossy().to_string();
            if !valid_package(&pname) {
                db.info.skipped += 1;
                continue;
            }
            let Ok(entries) = std::fs::read_dir(pkg.path()) else { continue };
            for f in entries.flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                let Some(id) = name.strip_suffix(".md") else { continue };
                files += 1;
                if files > MAX_FILES {
                    return Err(DepsError::Db("base com arquivos demais".into()));
                }
                if !f.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_ADVISORY) {
                    db.info.skipped += 1;
                    continue;
                }
                let parsed = std::fs::read_to_string(f.path()).map_err(|e| e.to_string()).and_then(|t| parse(&t));
                match parsed {
                    Ok(Parsed::Advisory(a)) if a.id == id && a.package == pname => {
                        if a.date.as_str() > db.info.newest.as_str() {
                            db.info.newest = a.date.clone();
                        }
                        db.info.advisories += 1;
                        db.by_package.entry(a.package.clone()).or_default().push(*a);
                    }
                    Ok(Parsed::Withdrawn) => db.info.withdrawn += 1,
                    _ => db.info.skipped += 1,
                }
            }
        }
        if db.info.advisories < MIN_ADVISORIES {
            return Err(DepsError::Db(format!("base incompleta: só {} avisos em {}", db.info.advisories, dir.display())));
        }
        if let Ok(b) = std::fs::read(dir.join(META_FILE)) {
            if let Ok(m) = serde_json::from_slice::<FetchMeta>(&b) {
                db.info.fetched_at = Some(m.fetched_at);
                db.info.commit = m.commit;
            }
        }
        for v in db.by_package.values_mut() {
            v.sort_by(|a, b| a.id.cmp(&b.id));
        }
        Ok(db)
    }

    pub fn for_package(&self, name: &str) -> &[Advisory] {
        self.by_package.get(name).map_or(&[], Vec::as_slice)
    }
}

/// Escolhe a base mais nova entre as pastas candidatas (a do Orion e a do cargo-audit), pela data do
/// aviso mais recente. Nenhuma válida: erro com o motivo de cada uma.
pub fn load_best(candidates: &[(PathBuf, &str)]) -> Result<Database, DepsError> {
    let mut best: Option<Database> = None;
    let mut errors = vec![];
    for (dir, origin) in candidates {
        if !dir.join("crates").is_dir() {
            continue;
        }
        match Database::load(dir, origin) {
            Ok(db) => {
                if best.as_ref().is_none_or(|b| db.info.newest > b.info.newest) {
                    best = Some(db);
                }
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    best.ok_or_else(|| DepsError::Db(if errors.is_empty() { "nenhuma base de avisos neste computador".into() } else { errors.join("; ") }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const AES: &str = r#"```toml
[advisory]
id = "RUSTSEC-2023-0096"
package = "aes-gcm"
date = "2023-11-22"
url = "https://github.com/RustCrypto/AEADs/pull/551"
categories = ["crypto-failure"]
cvss = "CVSS:3.1/AV:L/AC:H/PR:H/UI:N/S:U/C:L/I:H/A:N"
aliases = ["CVE-2023-42811"]

[affected.functions]
"aes_gcm::AesGcm::decrypt_in_place_detached" = [">= 0.10.0, < 0.10.3"]

[versions]
patched = [">= 0.10.3"]
unaffected = ["< 0.10.0"]
```

# Plaintext exposed in decrypt_in_place_detached

In the AES GCM implementation of decrypt_in_place_detached,
the decrypted ciphertext is exposed.

## Impact
more
"#;

    #[test]
    fn le_aviso_completo() {
        let Parsed::Advisory(a) = parse(AES).unwrap() else { panic!() };
        assert_eq!(a.id, "RUSTSEC-2023-0096");
        assert_eq!(a.title, "Plaintext exposed in decrypt_in_place_detached");
        assert!(a.summary.starts_with("In the AES GCM implementation"));
        assert!(a.summary.ends_with("exposed."));
        let v = |s| semver::Version::parse(s).unwrap();
        assert!(a.affects(&v("0.10.2")));
        assert!(!a.affects(&v("0.10.3")));
        assert!(!a.affects(&v("0.9.4")));
        assert_eq!(a.functions_for(&v("0.10.1")).len(), 1);
        assert!(a.functions_for(&v("0.9.0")).is_empty());
        assert!(a.applies_to("windows", "x86_64"));
    }

    #[test]
    fn retirado_e_lixo() {
        let w = AES.replace("date = \"2023-11-22\"", "date = \"2023-11-22\"\nwithdrawn = \"2024-01-01\"");
        assert!(matches!(parse(&w).unwrap(), Parsed::Withdrawn));
        assert!(parse("sem nada").is_err());
        assert!(parse(&AES.replace("RUSTSEC-2023-0096", "../../etc")).is_err());
        assert!(parse(&AES.replace(">= 0.10.3", ">= banana")).is_err());
        let os = AES.replace("[affected.functions]", "[affected]\nos = [\"macos\"]\n[affected.functions]");
        let Parsed::Advisory(a) = parse(&os).unwrap() else { panic!() };
        assert!(!a.applies_to("windows", "x86_64"));
    }

    #[test]
    fn ids_e_nomes() {
        assert!(valid_id("RUSTSEC-2026-0194"));
        assert!(!valid_id("RUSTSEC-2026-019"));
        assert!(!valid_id("GHSA-xxxx-xxxx-xxxx"));
        assert!(valid_package("quick-xml"));
        assert!(!valid_package("../x"));
    }
}
