//! Achados viram sugestões para a fila de automelhoria (F26.01): uma por pacote e versão, com a chave
//! estável (`deps:quick-xml@0.38.4`), o que fazer, os comandos e os arquivos que mudam.
//!
//! A sugestão só descreve; quem aplica é a automelhoria, num branch, com os testes rodando antes do PR
//! (REGRAS.md: auto-modificação do código exige aprovação explícita). O texto que veio da base (título
//! do aviso) é dado de terceiros e vai marcado como tal.

use crate::audit::{Finding, Fix, Kind, Report};
use crate::graph::Reach;
use crate::usage::Usage;
use serde::{Deserialize, Serialize};

pub const ORIGIN: &str = "dependencias";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    /// Mesma chave a cada verificação enquanto o pacote e a versão forem os mesmos: a fila atualiza em
    /// vez de duplicar, e some quando a versão muda.
    pub key: String,
    pub origin: String,
    /// 0 a 100, maior primeiro.
    pub priority: u32,
    pub title: String,
    pub detail: String,
    /// Comandos a rodar na pasta `Orion_Rust` (só `cargo update`; troca de versão no `Cargo.toml` vai em
    /// `files`).
    pub commands: Vec<String>,
    pub files: Vec<String>,
    pub advisories: Vec<String>,
    /// Como conferir que resolveu: rodar a auditoria de novo e ela não listar mais estes avisos.
    pub check: String,
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um}")
    } else {
        format!("{n} {varios}")
    }
}

/// Uma linha sobre onde o pacote entra e se a função afetada é chamada.
pub fn where_line(f: &Finding) -> String {
    let caminho = if f.path.len() > 1 { format!(" ({})", f.path.join(" → ")) } else { String::new() };
    let uso = match &f.usage {
        Usage::WholePackage => String::new(),
        Usage::Found { hits } => format!(" Chamada encontrada em {}:{} ({}).", hits[0].file, hits[0].line, hits[0].krate),
        Usage::Possible { hits } => format!(" Possível chamada em {}:{} ({}): método com o mesmo nome, sem confirmar o tipo.", hits[0].file, hits[0].line, hits[0].krate),
        Usage::NotFound { crates } => format!(" Nenhuma chamada às funções afetadas em {} (busca no texto do código).", crates.join(", ")),
        Usage::Unverified { reason } => format!(" Chamada às funções afetadas não conferida: {reason}."),
    };
    format!("{}{caminho}.{uso}", f.reach.label())
}

/// O que fazer, em uma frase.
pub fn fix_line(f: &Finding) -> String {
    match &f.fix {
        Fix::UpdateInRange { minimum, command } => format!("Atualizar para {minimum} ou mais nova, sem mexer no Cargo.toml: {command}."),
        Fix::ChangeRequirement { minimum, workspace, upstream } => {
            let mut partes = vec![];
            if !workspace.is_empty() {
                partes.push(format!("subir para {minimum} em {}", workspace.iter().map(|w| w.manifest.clone().unwrap_or_default()).collect::<Vec<_>>().join(", ")));
            }
            if !upstream.is_empty() {
                let quem = upstream.iter().map(|u| match &u.req {
                    Some(r) => format!("{} {} (pede {r})", u.krate, u.version),
                    None => format!("{} {}", u.krate, u.version),
                });
                partes.push(format!("atualizar quem a puxa: {}", quem.collect::<Vec<_>>().join(", ")));
            }
            if partes.is_empty() {
                format!("A versão corrigida ({minimum}) muda a faixa de compatibilidade.")
            } else {
                format!("A versão corrigida ({minimum}) muda a faixa: {}.", partes.join("; "))
            }
        }
        Fix::NoFixedVersion => "Ainda sem versão corrigida: trocar a biblioteca ou aceitar com motivo no deny.toml.".into(),
        Fix::Replace => "Sem manutenção: avaliar trocar por uma biblioteca mantida, ou aceitar com motivo no deny.toml.".into(),
    }
}

/// Sugestões dos achados abertos (os aceitos com motivo ficam de fora), da mais urgente à menos.
pub fn suggestions(r: &Report) -> Vec<Suggestion> {
    let mut groups: Vec<Vec<&Finding>> = vec![];
    for f in r.open() {
        match groups.iter_mut().find(|g| g[0].package == f.package && g[0].version == f.version) {
            Some(g) => g.push(f),
            None => groups.push(vec![f]),
        }
    }
    let mut out: Vec<Suggestion> = groups
        .into_iter()
        .map(|g| {
            let top = g.iter().max_by_key(|f| f.priority).expect("grupo não vazio");
            let falhas = g.iter().filter(|f| f.kind == Kind::Vulnerability).count();
            let outros = g.len() - falhas;
            let mut resumo = vec![];
            if falhas > 0 {
                resumo.push(plural(falhas, "falha conhecida", "falhas conhecidas"));
            }
            if outros > 0 {
                resumo.push(plural(outros, "aviso", "avisos"));
            }
            // "Atualizar" só quando dá para fazer aqui (Cargo.lock ou Cargo.toml do Orion); se depende de
            // outro crate publicar versão nova, é para revisar
            let verbo = match &top.fix {
                Fix::UpdateInRange { .. } => "Atualizar",
                Fix::ChangeRequirement { workspace, .. } if !workspace.is_empty() => "Atualizar",
                _ => "Revisar",
            };
            let title = format!("{verbo} {} {} ({})", top.package, top.version, resumo.join(" e "));
            let mut detail = vec![];
            for f in &g {
                let nota = match (f.severity, f.score) {
                    (Some(s), Some(n)) => format!("{}, nota {n:.1}", s.label()),
                    _ => f.kind.label().to_string(),
                };
                detail.push(format!("{} ({nota}): título na base RustSec, texto de terceiros: \"{}\"", f.id, f.title));
            }
            detail.push(where_line(top));
            detail.push(fix_line(top));
            let mut commands = vec![];
            let mut files = vec![];
            match &top.fix {
                Fix::UpdateInRange { command, .. } => {
                    commands.push(command.clone());
                    files.push("Orion_Rust/Cargo.lock".to_string());
                }
                Fix::ChangeRequirement { workspace, .. } => {
                    for w in workspace {
                        if let Some(m) = &w.manifest {
                            files.push(format!("Orion_Rust/{m}"));
                        }
                    }
                    if !files.is_empty() {
                        files.push("Orion_Rust/Cargo.lock".to_string());
                    }
                }
                Fix::Replace | Fix::NoFixedVersion => {}
            }
            let ids: Vec<String> = g.iter().map(|f| f.id.clone()).collect();
            Suggestion {
                key: format!("deps:{}@{}", top.package, top.version),
                origin: ORIGIN.to_string(),
                priority: top.priority,
                title,
                detail: detail.join("\n"),
                commands,
                files,
                check: format!("A auditoria de dependências não lista mais {} para {} {}.", ids.join(", "), top.package, top.version),
                advisories: ids,
            }
        })
        .collect();
    out.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.key.cmp(&b.key)));
    out
}

/// Resumo de uma linha do relatório, para avisos e para o topo da tela.
pub fn headline(r: &Report) -> String {
    let abertos: Vec<&Finding> = r.open().collect();
    let falhas = abertos.iter().filter(|f| f.kind == Kind::Vulnerability && matches!(f.reach, Reach::Product | Reach::InLock)).count();
    let resto = abertos.len() - falhas;
    // sem o grafo do Cargo não dá para dizer que está dentro do executável
    let onde = if r.precise { "dentro do Orion" } else { "no Cargo.lock" };
    match (falhas, resto) {
        (0, 0) => format!("Nenhuma falha conhecida nas {} bibliotecas do Orion.", r.packages),
        (0, n) => format!("Nenhuma falha {onde}; {}.", plural(n, "aviso para revisar", "avisos para revisar")),
        (n, 0) => format!("{} {onde}.", plural(n, "falha conhecida", "falhas conhecidas")),
        (n, m) => format!("{} {onde} e {}.", plural(n, "falha conhecida", "falhas conhecidas"), plural(m, "aviso para revisar", "avisos para revisar")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{Finding, Fix, Kind, Report};
    use crate::cvss::Severity;

    fn finding(id: &str, pkg: &str, ver: &str, kind: Kind, pr: u32, fix: Fix) -> Finding {
        Finding {
            id: id.into(),
            package: pkg.into(),
            version: ver.into(),
            kind,
            title: format!("Título {id}"),
            summary: String::new(),
            url: None,
            aliases: vec![],
            date: "2026-01-01".into(),
            score: Some(7.5),
            severity: Some(Severity::High),
            reach: Reach::Product,
            path: vec!["orion-main".into(), "plist".into(), pkg.into()],
            functions: vec![],
            usage: Usage::WholePackage,
            patched: vec![],
            fix,
            accepted: None,
            priority: pr,
        }
    }

    #[test]
    fn agrupa_por_pacote_e_ordena() {
        let up = Fix::UpdateInRange { minimum: "0.38.5".into(), command: "cargo update -p quick-xml@0.38.4".into() };
        let r = Report {
            generated_at: String::new(),
            workspace: None,
            precise: true,
            target: String::new(),
            packages: 900,
            db: Default::default(),
            findings: vec![
                finding("RUSTSEC-2026-0194", "quick-xml", "0.38.4", Kind::Vulnerability, 80, up.clone()),
                finding("RUSTSEC-2026-0195", "quick-xml", "0.38.4", Kind::Vulnerability, 60, up),
                finding("RUSTSEC-2024-0436", "paste", "1.0.15", Kind::Unmaintained, 15, Fix::Replace),
            ],
            not_applicable: vec![],
            notes: vec![],
        };
        let s = suggestions(&r);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].key, "deps:quick-xml@0.38.4");
        assert_eq!(s[0].title, "Atualizar quick-xml 0.38.4 (2 falhas conhecidas)");
        assert_eq!(s[0].commands, vec!["cargo update -p quick-xml@0.38.4"]);
        assert_eq!(s[0].advisories.len(), 2);
        assert!(s[0].detail.contains("texto de terceiros"));
        assert!(s[0].detail.contains("orion-main → plist → quick-xml"));
        assert_eq!(s[1].title, "Revisar paste 1.0.15 (1 aviso)");
        assert!(s[1].commands.is_empty());
        assert_eq!(headline(&r), "2 falhas conhecidas dentro do Orion e 1 aviso para revisar.");
        let imprecise = Report { precise: false, ..r.clone() };
        assert_eq!(headline(&imprecise), "2 falhas conhecidas no Cargo.lock e 1 aviso para revisar.");
        // correção que depende de outro crate publicar versão nova: revisar, não atualizar
        let mut up = r.clone();
        up.findings.truncate(1);
        up.findings[0].fix = Fix::ChangeRequirement { minimum: "2.0.1".into(), workspace: vec![], upstream: vec![] };
        assert!(suggestions(&up)[0].title.starts_with("Revisar quick-xml"));
    }
}
