//! O cruzamento: cada pacote do `Cargo.lock` contra os avisos da base, com a versão exata, a plataforma,
//! o caminho de uso real, a chamada à função afetada e a correção possível.
//!
//! Precisão primeiro: aviso só vira achado quando a versão exata cai fora das faixas corrigidas e não
//! afetadas; o que não entra no Windows, o que vale só para outro sistema e o que você aceitou com motivo
//! no `deny.toml` saem da lista de achados e ficam contados à parte, com o motivo.

use crate::advisory::{Advisory, Database, DbInfo, Informational};
use crate::cvss::{self, Severity};
use crate::graph::{Graph, Reach};
use crate::lockfile::Lockfile;
use crate::source::{Accepted, TARGET_ARCH, TARGET_OS};
use crate::usage::{self, Usage};
use crate::versions;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Vulnerability,
    Unsound,
    Unmaintained,
    Notice,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vulnerability => "Falha de segurança",
            Self::Unsound => "Uso inseguro de memória",
            Self::Unmaintained => "Sem manutenção",
            Self::Notice => "Aviso",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReqChange {
    /// Quem pede a versão (`orion-core` ou um crate de terceiros).
    pub krate: String,
    pub version: String,
    /// Requisito atual no `Cargo.toml` dele, quando conhecido.
    pub req: Option<String>,
    /// `Cargo.toml` do workspace a mudar (só para crates do Orion).
    pub manifest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Fix {
    /// Versão corrigida na mesma faixa de compatibilidade: só o `Cargo.lock` muda.
    UpdateInRange { minimum: String, command: String },
    /// A correção pede versão fora da faixa que os dependentes aceitam.
    ChangeRequirement { minimum: String, workspace: Vec<ReqChange>, upstream: Vec<ReqChange> },
    /// A base não tem versão corrigida.
    NoFixedVersion,
    /// Sem manutenção: trocar a biblioteca, ou aceitar com motivo.
    Replace,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub package: String,
    pub version: String,
    pub kind: Kind,
    pub title: String,
    pub summary: String,
    pub url: Option<String>,
    pub aliases: Vec<String>,
    pub date: String,
    pub score: Option<f64>,
    pub severity: Option<Severity>,
    pub reach: Reach,
    pub path: Vec<String>,
    pub functions: Vec<String>,
    pub usage: Usage,
    pub patched: Vec<String>,
    pub fix: Fix,
    pub accepted: Option<Accepted>,
    /// 0 a 100: ordem da fila; aceito com motivo é 0.
    pub priority: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotApplicable {
    pub id: String,
    pub package: String,
    pub version: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub generated_at: String,
    pub workspace: Option<String>,
    /// `true`: grafo do `cargo metadata` com o alvo filtrado; `false`: só o `Cargo.lock`.
    pub precise: bool,
    pub target: String,
    pub packages: usize,
    pub db: DbInfo,
    pub findings: Vec<Finding>,
    pub not_applicable: Vec<NotApplicable>,
    /// Por que a verificação foi menos precisa (sem Cargo, sem código de um crate).
    pub notes: Vec<String>,
}

impl Report {
    /// Achados que pedem ação (não aceitos), do mais urgente ao menos.
    pub fn open(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| f.accepted.is_none())
    }
}

fn kind_of(a: &Advisory) -> Kind {
    match a.informational {
        None => Kind::Vulnerability,
        Some(Informational::Unsound) => Kind::Unsound,
        Some(Informational::Unmaintained) => Kind::Unmaintained,
        Some(Informational::Notice | Informational::Other) => Kind::Notice,
    }
}

fn priority(kind: Kind, severity: Option<Severity>, reach: Reach, usage: &Usage) -> u32 {
    let base: i32 = match (kind, severity) {
        (Kind::Vulnerability, Some(Severity::Critical)) => 95,
        (Kind::Vulnerability, Some(Severity::High)) => 80,
        (Kind::Vulnerability, Some(Severity::Medium)) => 60,
        (Kind::Vulnerability, Some(Severity::Low | Severity::None)) => 40,
        (Kind::Vulnerability, None) => 55,
        (Kind::Unsound, _) => 35,
        (Kind::Unmaintained, _) => 15,
        (Kind::Notice, _) => 10,
    };
    let reach_adj = match reach {
        Reach::Product | Reach::InLock => 0,
        Reach::BuildOnly => -20,
        Reach::OutsideProduct => -30,
        Reach::NotInTarget => -100,
    };
    let usage_adj = match usage {
        Usage::Found { .. } => 5,
        Usage::NotFound { .. } => -15,
        Usage::Possible { .. } | Usage::WholePackage | Usage::Unverified { .. } => 0,
    };
    (base + reach_adj + usage_adj).clamp(1, 100) as u32
}

fn rel(ws: Option<&Path>, dir: &Path) -> String {
    let p = ws.and_then(|w| dir.strip_prefix(w).ok()).unwrap_or(dir);
    p.join("Cargo.toml").to_string_lossy().replace('\\', "/")
}

/// A correção para `name@current`, olhando o que cada dependente direto aceita.
fn fix_for(a: &Advisory, kind: Kind, graph: &Graph, node: Option<usize>, current: &Version, ws: Option<&Path>) -> Fix {
    if kind == Kind::Unmaintained && a.patched.is_empty() {
        return Fix::Replace;
    }
    let mut fixed: Vec<Version> = a.patched.iter().filter_map(versions::minimum).filter(|m| m.cmp_precedence(current).is_gt()).collect();
    fixed.sort_by(|x, y| x.cmp_precedence(y));
    let Some(lowest) = fixed.first().cloned() else {
        return if kind == Kind::Unmaintained { Fix::Replace } else { Fix::NoFixedVersion };
    };
    let dependents: Vec<ReqChange> = node
        .map(|i| {
            graph
                .dependents(i)
                .into_iter()
                .map(|(j, e)| {
                    let n = &graph.nodes[j];
                    ReqChange { krate: n.name.clone(), version: n.version.to_string(), req: e.req.clone(), manifest: n.member.then(|| n.manifest_dir.as_deref().map(|d| rel(ws, d))).flatten() }
                })
                .collect()
        })
        .unwrap_or_default();
    let accepts = |d: &ReqChange, v: &Version| d.req.as_deref().and_then(|r| semver::VersionReq::parse(r).ok()).is_none_or(|r| versions::matches(&r, v));
    if let Some(same) = fixed.iter().find(|m| versions::compat(m) == versions::compat(current)) {
        if dependents.iter().all(|d| accepts(d, same)) {
            return Fix::UpdateInRange { minimum: same.to_string(), command: format!("cargo update -p {}@{}", a.package, current) };
        }
    }
    let blockers: Vec<ReqChange> = dependents.into_iter().filter(|d| !accepts(d, &lowest) || d.req.is_none()).collect();
    let (workspace, upstream) = blockers.into_iter().partition(|d| d.manifest.is_some());
    Fix::ChangeRequirement { minimum: lowest.to_string(), workspace, upstream }
}

/// Faz a auditoria. `graph` pode ser o do `cargo metadata` (preciso) ou o do próprio `lock`.
pub fn audit(lock: &Lockfile, graph: &Graph, db: &Database, accepted: &[Accepted], ws: Option<&Path>, now: &str) -> Report {
    let classes = graph.classify();
    let mut findings = vec![];
    let mut not_applicable = vec![];
    let mut notes = vec![];
    if !graph.precise {
        notes.push("Grafo só do Cargo.lock: sem o Cargo e o código-fonte não dá para separar o que entra no Windows do que fica em testes.".to_string());
    }
    let mut seen = std::collections::HashSet::new();
    for p in &lock.packages {
        // só pacotes do crates.io: os do workspace não estão na RustSec, e um homônimo de git não é o mesmo
        if !p.is_registry() || !seen.insert((p.name.clone(), p.version.clone())) {
            continue;
        }
        for a in db.for_package(&p.name) {
            if !a.affects(&p.version) {
                continue;
            }
            let na = |reason: String| NotApplicable { id: a.id.clone(), package: p.name.clone(), version: p.version.to_string(), reason };
            if !a.applies_to(TARGET_OS, TARGET_ARCH) {
                not_applicable.push(na(format!("vale só para {}", if a.os.is_empty() { a.arch.join(", ") } else { a.os.join(", ") })));
                continue;
            }
            let node = graph.find(&p.name, &p.version);
            let (reach, path) = match node.and_then(|i| classes[i].clone()) {
                Some((r, path)) => (r, graph.path_names(&path)),
                None if graph.precise => (Reach::NotInTarget, vec![]),
                None => (Reach::InLock, vec![]),
            };
            if reach == Reach::NotInTarget {
                not_applicable.push(na("o Cargo não o compila para o Windows (dependência de outra plataforma)".into()));
                continue;
            }
            let kind = kind_of(a);
            let score = a.cvss.as_deref().and_then(cvss::base_score);
            let severity = score.map(Severity::from_score);
            let functions = a.functions_for(&p.version);
            let usage = if functions.is_empty() {
                Usage::WholePackage
            } else if !graph.precise {
                Usage::Unverified { reason: "sem o código-fonte e o Cargo".into() }
            } else {
                let callers: Vec<(String, Option<std::path::PathBuf>)> = node
                    .map(|i| graph.dependents(i).into_iter().filter(|(j, _)| classes[*j].as_ref().is_some_and(|c| c.0 != Reach::NotInTarget)).map(|(j, _)| (graph.nodes[j].name.clone(), graph.nodes[j].manifest_dir.clone())).collect())
                    .unwrap_or_default();
                usage::search(&functions, &callers)
            };
            let acc = accepted.iter().find(|x| x.id == a.id).cloned();
            let pr = if acc.is_some() { 0 } else { priority(kind, severity, reach, &usage) };
            findings.push(Finding {
                id: a.id.clone(),
                package: p.name.clone(),
                version: p.version.to_string(),
                kind,
                title: a.title.clone(),
                summary: a.summary.clone(),
                url: a.url.clone(),
                aliases: a.aliases.clone(),
                date: a.date.clone(),
                score,
                severity,
                reach,
                path,
                functions,
                usage,
                patched: a.patched_raw.clone(),
                fix: fix_for(a, kind, graph, node, &p.version, ws),
                accepted: acc,
                priority: pr,
            });
        }
    }
    findings.sort_by(|x, y| y.priority.cmp(&x.priority).then(x.kind.cmp(&y.kind)).then(x.package.cmp(&y.package)).then(x.id.cmp(&y.id)));
    not_applicable.sort_by(|x, y| x.package.cmp(&y.package).then(x.id.cmp(&y.id)));
    Report {
        generated_at: now.to_string(),
        workspace: ws.map(|w| w.display().to_string()),
        precise: graph.precise,
        target: graph.target.clone().unwrap_or_else(|| crate::source::TARGET.to_string()),
        packages: lock.packages.iter().filter(|p| p.is_registry()).count(),
        db: db.info.clone(),
        findings,
        not_applicable,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advisory::{parse, Parsed};
    use crate::graph::tests::metadata;

    fn adv(id: &str, pkg: &str, extra: &str, patched: &str) -> Advisory {
        let text = format!("```toml\n[advisory]\nid = \"{id}\"\npackage = \"{pkg}\"\ndate = \"2026-01-01\"\ncvss = \"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H\"\n{extra}\n[versions]\npatched = [{patched}]\n```\n\n# Título {id}\n\nResumo.\n");
        match parse(&text).unwrap() {
            Parsed::Advisory(a) => *a,
            _ => panic!(),
        }
    }

    fn db(list: Vec<Advisory>) -> Database {
        let mut d = Database::default();
        for a in list {
            d.by_package.entry(a.package.clone()).or_default().push(a);
        }
        d
    }

    const LOCK: &str = r#"
[[package]]
name = "app"
version = "0.1.0"
dependencies = ["libx", "cc", "testlib"]
[[package]]
name = "tool"
version = "0.1.0"
dependencies = ["onlytool"]
[[package]]
name = "libx"
version = "1.2.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["vuln"]
[[package]]
name = "vuln"
version = "0.38.4"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "cc"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "testlib"
version = "0.2.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["vuln2"]
[[package]]
name = "vuln2"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "onlytool"
version = "3.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "macos-only"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

    #[test]
    fn so_o_que_e_real_vira_achado() {
        let lock = Lockfile::parse(LOCK).unwrap();
        let g = Graph::from_metadata(&metadata(), "x86_64-pc-windows-msvc").unwrap();
        let d = db(vec![
            adv("RUSTSEC-2026-0001", "vuln", "", "\">= 0.39.0\""),
            adv("RUSTSEC-2026-0002", "vuln", "", "\">= 0.38.4\""),
            adv("RUSTSEC-2026-0003", "vuln2", "", "\">= 2.0.1\""),
            adv("RUSTSEC-2026-0004", "macos-only", "", "\">= 9\""),
            adv("RUSTSEC-2026-0005", "cc", "[affected]\nos = [\"linux\"]", "\">= 9\""),
            adv("RUSTSEC-2026-0006", "onlytool", "informational = \"unmaintained\"", ""),
        ]);
        let acc = vec![Accepted { id: "RUSTSEC-2026-0006".into(), reason: "trocar depois".into(), file: "deny.toml".into() }];
        let r = audit(&lock, &g, &d, &acc, None, "agora");
        let ids: Vec<&str> = r.findings.iter().map(|f| f.id.as_str()).collect();
        // 0002 já está corrigida na versão exata; 0004 e 0005 não valem para o Windows
        assert_eq!(ids, vec!["RUSTSEC-2026-0001", "RUSTSEC-2026-0003", "RUSTSEC-2026-0006"]);
        let f = &r.findings[0];
        assert_eq!(f.reach, Reach::Product);
        assert_eq!(f.path, vec!["app", "libx", "vuln"]);
        assert_eq!(f.severity, Some(Severity::High));
        // 0.38 → 0.39 muda a faixa e libx pede "0.38": a correção depende de libx
        let Fix::ChangeRequirement { minimum, workspace, upstream } = &f.fix else { panic!("{:?}", f.fix) };
        assert_eq!(minimum, "0.39.0");
        assert!(workspace.is_empty());
        assert_eq!(upstream[0].krate, "libx");
        assert_eq!(upstream[0].req.as_deref(), Some("0.38"));
        // vuln2 só em testes: prioridade menor; =2.0.0 trava a atualização
        let t = &r.findings[1];
        assert_eq!(t.reach, Reach::OutsideProduct);
        assert!(t.priority < f.priority);
        assert!(matches!(&t.fix, Fix::ChangeRequirement { upstream, .. } if upstream[0].krate == "testlib"));
        let u = &r.findings[2];
        assert_eq!(u.priority, 0);
        assert_eq!(u.fix, Fix::Replace);
        assert!(u.accepted.is_some());
        assert_eq!(r.open().count(), 2);
        let na: Vec<&str> = r.not_applicable.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(na, vec!["RUSTSEC-2026-0005", "RUSTSEC-2026-0004"]);
    }

    #[test]
    fn atualizacao_dentro_da_faixa() {
        let lock = Lockfile::parse(LOCK).unwrap();
        let g = Graph::from_metadata(&metadata(), "x86_64-pc-windows-msvc").unwrap();
        let d = db(vec![adv("RUSTSEC-2026-0007", "vuln", "", "\">= 0.38.5, < 0.39\", \">= 0.39.2\"")]);
        let r = audit(&lock, &g, &d, &[], None, "agora");
        assert_eq!(r.findings[0].fix, Fix::UpdateInRange { minimum: "0.38.5".into(), command: "cargo update -p vuln@0.38.4".into() });
    }

    #[test]
    fn sem_metadata_avisa_que_e_menos_preciso() {
        let lock = Lockfile::parse(LOCK).unwrap();
        let g = Graph::from_lock(&lock);
        let d = db(vec![adv("RUSTSEC-2026-0004", "macos-only", "", "\">= 9\"")]);
        let r = audit(&lock, &g, &d, &[], None, "agora");
        // sem o grafo do Cargo, o pacote de outra plataforma não tem como sair: fica, marcado como "no lock"
        assert_eq!(r.findings.len(), 1);
        assert_eq!(r.findings[0].reach, Reach::InLock);
        assert!(!r.precise && !r.notes.is_empty());
    }
}
