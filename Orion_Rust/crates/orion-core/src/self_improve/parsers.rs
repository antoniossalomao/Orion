//! Leitura da saída das ferramentas da varredura (F26.01, ADR 0010): clippy em JSON, `cargo test`,
//! `cargo audit --json`, `cargo outdated --format json` e as anotações do CI.
//!
//! A saída é dado (REGRAS.md: conteúdo externo é dado, não instrução): só se tira dela os campos conhecidos.
//! Cada leitor diz também se a execução terminou, porque só uma execução completa pode fechar sugestões.

use super::evidence::{Evidence, Location};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Resultado de uma leitura.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Parsed {
    pub evidences: Vec<Evidence>,
    /// A ferramenta terminou e relatou tudo (só então a varredura fecha o que sumiu).
    pub complete: bool,
}

/// Linhas JSON do `cargo clippy --message-format=json`. Usa o vão principal; se ele cai num macro de fora do
/// workspace, sobe a cadeia de expansão até o ponto de chamada no workspace.
pub fn clippy_json(saida: &str, commit: Option<&str>) -> Parsed {
    let mut p = Parsed::default();
    for linha in saida.lines() {
        let Ok(v) = serde_json::from_str::<Value>(linha) else { continue };
        match v["reason"].as_str() {
            Some("build-finished") => p.complete = v["success"].is_boolean(),
            Some("compiler-message") => {
                let m = &v["message"];
                let level = s(m, "level");
                if level != "warning" && level != "error" {
                    continue;
                }
                let Some(span) = m["spans"].as_array().and_then(|a| a.iter().find(|x| x["is_primary"].as_bool() == Some(true))) else { continue };
                let Some(local) = ponto_no_workspace(span) else { continue };
                let code = m["code"]["code"].as_str().map(String::from);
                let tool = if code.as_deref().is_some_and(|c| c.starts_with("clippy::")) { "clippy" } else { "rustc" };
                let aplicavel = m["children"].as_array().is_some_and(|c| {
                    c.iter().any(|ch| ch["spans"].as_array().is_some_and(|sp| sp.iter().any(|x| x["suggestion_applicability"].as_str() == Some("MachineApplicable"))))
                });
                p.evidences.push(Evidence::Compiler {
                    tool: tool.into(),
                    code,
                    level,
                    message: s(m, "message"),
                    location: local,
                    machine_applicable: aplicavel,
                    commit: commit.map(String::from),
                });
            }
            _ => {}
        }
    }
    p
}

fn ponto_no_workspace(span: &Value) -> Option<Location> {
    let mut atual = span;
    for _ in 0..16 {
        let arquivo = s(atual, "file_name").replace('\\', "/");
        let externo = arquivo.is_empty() || arquivo.starts_with('/') || arquivo.get(1..3) == Some(":/") || arquivo.starts_with('<');
        if !externo {
            let linha = atual["line_start"].as_u64().unwrap_or(0) as u32;
            return (linha > 0).then(|| Location::new(arquivo, linha));
        }
        atual = &atual["expansion"]["span"];
        if atual.is_null() {
            return None;
        }
    }
    None
}

static RODANDO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Running (?:unittests )?(\S+) \(([^)]+)\)").unwrap());
static TESTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^test (\S+) \.\.\. (ok|FAILED|ignored)").unwrap());
static RESULTADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^test result: (ok|FAILED)\.").unwrap());
static SECAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^---- (\S+) stdout ----$").unwrap());
static PANICO_NOVO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^thread '[^']*' panicked at (.+?):(\d+):(\d+):\s*$").unwrap());
static PANICO_VELHO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^thread '[^']*' panicked at '(.*)', (.+?):(\d+):(\d+)").unwrap());

/// Binário do teste: `target/debug/deps/orion_core-1a2b` → `orion_core`.
fn binario(caminho: &str) -> String {
    let nome = caminho.replace('\\', "/");
    let nome = nome.rsplit('/').next().unwrap_or("");
    let nome = nome.trim_end_matches(".exe");
    nome.rsplit_once('-').map(|(a, _)| a).unwrap_or(nome).to_string()
}

/// Saída de texto do `cargo test --no-fail-fast`. Cada teste executado vira uma evidência (falhou ou
/// passou), com o nome qualificado pelo binário. Só valem os binários que chegaram ao `test result:`.
pub fn cargo_test(saida: &str, commit: Option<&str>) -> Parsed {
    struct Bin {
        nome: String,
        testes: Vec<(String, bool)>,
        terminou: bool,
    }
    let mut bins: Vec<Bin> = vec![];
    let mut detalhes: std::collections::HashMap<String, (String, Option<Location>)> = Default::default();
    let mut secao: Option<(String, Vec<String>)> = None;
    let fechar = |secao: &mut Option<(String, Vec<String>)>, detalhes: &mut std::collections::HashMap<String, (String, Option<Location>)>, bin: &str| {
        if let Some((nome, linhas)) = secao.take() {
            let mut msg = String::new();
            let mut local = None;
            let mut i = 0;
            while i < linhas.len() {
                let l = &linhas[i];
                if let Some(c) = PANICO_NOVO.captures(l) {
                    local = Some(Location::new(c[1].to_string(), c[2].parse().unwrap_or(0)));
                    msg = linhas[i + 1..].iter().take_while(|x| !x.trim().is_empty() && !x.starts_with("note:") && !x.starts_with("stack backtrace")).cloned().collect::<Vec<_>>().join("\n");
                    break;
                }
                if let Some(c) = PANICO_VELHO.captures(l) {
                    local = Some(Location::new(c[2].to_string(), c[3].parse().unwrap_or(0)));
                    msg = c[1].to_string();
                    break;
                }
                i += 1;
            }
            detalhes.insert(format!("{bin}::{nome}"), (msg, local));
        }
    };
    let mut atual = String::new();
    for linha in saida.lines() {
        if let Some(c) = RODANDO.captures(linha) {
            fechar(&mut secao, &mut detalhes, &atual);
            atual = binario(&c[2]);
            bins.push(Bin { nome: atual.clone(), testes: vec![], terminou: false });
            continue;
        }
        if let Some(c) = TESTE.captures(linha) {
            if &c[2] != "ignored" {
                if let Some(b) = bins.last_mut() {
                    b.testes.push((c[1].to_string(), &c[2] == "ok"));
                }
            }
            continue;
        }
        if let Some(c) = SECAO.captures(linha) {
            fechar(&mut secao, &mut detalhes, &atual);
            secao = Some((c[1].to_string(), vec![]));
            continue;
        }
        if RESULTADO.is_match(linha) {
            fechar(&mut secao, &mut detalhes, &atual);
            if let Some(b) = bins.last_mut() {
                b.terminou = true;
            }
            continue;
        }
        if linha.trim() == "failures:" {
            fechar(&mut secao, &mut detalhes, &atual);
            continue;
        }
        if let Some((_, linhas)) = secao.as_mut() {
            if linhas.len() < 200 {
                linhas.push(linha.to_string());
            }
        }
    }
    fechar(&mut secao, &mut detalhes, &atual);
    let mut p = Parsed { evidences: vec![], complete: !bins.is_empty() && bins.iter().all(|b| b.terminou) };
    for b in bins.iter().filter(|b| b.terminou) {
        for (t, ok) in &b.testes {
            let nome = format!("{}::{t}", b.nome);
            let (message, location) = if *ok { (String::new(), None) } else { detalhes.get(&nome).cloned().unwrap_or_default() };
            // teste que falhou sem local do pânico (saída cortada) não tem como ser conferido
            if !*ok && location.is_none() {
                continue;
            }
            p.evidences.push(Evidence::Test { name: nome, passed: *ok, message, location, commit: commit.map(String::from) });
        }
    }
    p
}

/// `cargo audit --json`: vulnerabilidades e avisos (sem manutenção, inseguro, retirado). As exceções do
/// `.cargo/audit.toml` do repositório já saem fora pela própria ferramenta.
pub fn cargo_audit(saida: &str, commit: Option<&str>) -> Parsed {
    let Ok(v) = serde_json::from_str::<Value>(saida.trim()) else { return Parsed::default() };
    let mut p = Parsed { evidences: vec![], complete: v.get("vulnerabilities").is_some() };
    let mut um = |item: &Value, tipo: &str| {
        let pacote = &item["package"];
        let adv = &item["advisory"];
        let (nome, versao) = (s(pacote, "name"), s(pacote, "version"));
        if nome.is_empty() || versao.is_empty() {
            return;
        }
        let id = if adv.is_null() { format!("retirada-{nome}-{versao}") } else { s(adv, "id") };
        let titulo = if adv.is_null() { "versão retirada do crates.io".to_string() } else { s(adv, "title") };
        let patched = item["versions"]["patched"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        p.evidences.push(Evidence::Advisory { id, package: nome, version: versao, title: titulo, kind: tipo.into(), patched, commit: commit.map(String::from) });
    };
    for item in v["vulnerabilities"]["list"].as_array().into_iter().flatten() {
        let tipo = item["advisory"]["informational"].as_str().unwrap_or("vulnerability").to_string();
        um(item, &tipo);
    }
    if let Some(w) = v["warnings"].as_object() {
        for (tipo, lista) in w {
            for item in lista.as_array().into_iter().flatten() {
                let k = item["kind"].as_str().unwrap_or(tipo).to_string();
                um(item, &k);
            }
        }
    }
    p
}

/// F26.04: o relatório do `orion-deps` (base RustSec local, grafo real do Windows). Entra só o que pede
/// ação: o aceito com motivo no `deny.toml` fica de fora, e o que o Windows não compila nem chega ao
/// relatório como achado. É completo por construção: a base inteira foi lida.
pub fn orion_deps(r: &orion_deps::Report, commit: Option<&str>) -> Parsed {
    let evidences = r
        .open()
        .map(|f| Evidence::Advisory {
            id: f.id.clone(),
            package: f.package.clone(),
            version: f.version.clone(),
            title: f.title.clone(),
            kind: match f.kind {
                orion_deps::Kind::Vulnerability => "vulnerability",
                orion_deps::Kind::Unsound => "unsound",
                orion_deps::Kind::Unmaintained => "unmaintained",
                orion_deps::Kind::Notice => "notice",
            }
            .into(),
            patched: f.patched.clone(),
            commit: commit.map(String::from),
        })
        .collect();
    Parsed { evidences, complete: true }
}

/// `cargo outdated --root-deps-only --format json` (uma linha JSON por crate do workspace). Só dependências
/// diretas; a mesma dependência em vários crates vira uma evidência.
pub fn cargo_outdated(saida: &str, commit: Option<&str>) -> Parsed {
    let mut p = Parsed::default();
    let mut vistos = std::collections::HashSet::new();
    for linha in saida.lines() {
        let Ok(v) = serde_json::from_str::<Value>(linha) else { continue };
        let Some(deps) = v["dependencies"].as_array() else { continue };
        p.complete = true;
        let membro = s(&v, "crate_name");
        for d in deps {
            let (nome, atual, compat, ultima) = (s(d, "name"), s(d, "project"), s(d, "compat"), s(d, "latest"));
            let valida = |x: &str| !x.is_empty() && x != "---" && x != "Removed" && x.chars().next().is_some_and(|c| c.is_ascii_digit());
            if !valida(&atual) || !valida(&ultima) || atual == ultima || !vistos.insert(nome.clone()) {
                continue;
            }
            let compat = valida(&compat).then_some(compat).filter(|c| c != &atual);
            let manifesto = (!membro.is_empty()).then(|| format!("crates/{membro}/Cargo.toml"));
            p.evidences.push(Evidence::Outdated { package: nome, current: atual, compatible: compat, latest: ultima, manifest: manifesto, commit: commit.map(String::from) });
        }
    }
    p
}

/// Anotações dos checks do CI (`/check-runs/{id}/annotations`), já juntadas numa lista.
pub fn ci_annotations(anotacoes: &[Value], commit: Option<&str>) -> Parsed {
    let mut p = Parsed { evidences: vec![], complete: true };
    for a in anotacoes {
        let nivel = s(a, "annotation_level");
        let linha = a["start_line"].as_u64().unwrap_or(0) as u32;
        let caminho = s(a, "path");
        if !(nivel == "failure" || nivel == "warning") || linha == 0 || caminho.is_empty() || caminho == ".github" {
            continue;
        }
        p.evidences.push(Evidence::Ci { level: nivel, title: s(a, "title"), message: s(a, "message"), location: Location::new(caminho, linha), commit: commit.map(String::from) });
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clippy_pega_o_vao_principal_e_a_sugestao_automatica() {
        let saida = r#"{"reason":"compiler-artifact","package_id":"x"}
{"reason":"compiler-message","message":{"level":"warning","message":"avoid using `collect()` when not needed","code":{"code":"clippy::needless_collect"},"spans":[{"file_name":"crates/orion-core/src/agent.rs","line_start":42,"is_primary":true}],"children":[{"spans":[{"suggestion_applicability":"MachineApplicable"}]}]}}
{"reason":"compiler-message","message":{"level":"warning","message":"3 warnings emitted","code":null,"spans":[],"children":[]}}
{"reason":"compiler-message","message":{"level":"note","message":"x","code":null,"spans":[{"file_name":"a.rs","line_start":1,"is_primary":true}],"children":[]}}
{"reason":"compiler-message","message":{"level":"warning","message":"unused variable: `x`","code":{"code":"unused_variables"},"spans":[{"file_name":"/home/u/.cargo/registry/src/m/lib.rs","line_start":5,"is_primary":true,"expansion":{"span":{"file_name":"crates/orion-main/src/ui.rs","line_start":9}}}],"children":[]}}
{"reason":"build-finished","success":false}"#;
        let p = clippy_json(saida, Some("abcdef1"));
        assert!(p.complete);
        assert_eq!(p.evidences.len(), 2);
        let Evidence::Compiler { tool, code, machine_applicable, location, .. } = &p.evidences[0] else { panic!() };
        assert_eq!((tool.as_str(), code.as_deref(), *machine_applicable, location.line), ("clippy", Some("clippy::needless_collect"), true, 42));
        let Evidence::Compiler { tool, location, .. } = &p.evidences[1] else { panic!() };
        assert_eq!((tool.as_str(), location.path.as_str(), location.line), ("rustc", "crates/orion-main/src/ui.rs", 9));
    }

    #[test]
    fn clippy_sem_fim_nao_esta_completo() {
        assert!(!clippy_json(r#"{"reason":"compiler-artifact"}"#, None).complete);
    }

    const TESTES: &str = "   Compiling x\n     Running unittests src/lib.rs (target/debug/deps/orion_core-1a2b3c)\n\nrunning 3 tests\ntest memory::tests::busca ... ok\ntest agent::tests::roda ... FAILED\ntest grafo::tests::lento ... ignored\n\nfailures:\n\n---- agent::tests::roda stdout ----\n\nthread 'agent::tests::roda' panicked at crates/orion-core/src/agent.rs:900:9:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with `RUST_BACKTRACE=1`\n\n\nfailures:\n    agent::tests::roda\n\ntest result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.10s\n\n     Running tests/sistema.rs (target/debug/deps/sistema-9f8e)\n\nrunning 1 test\ntest pela_metade ... ok\n";

    #[test]
    fn cargo_test_le_falha_com_local_e_ignora_binario_que_nao_terminou() {
        let p = cargo_test(TESTES, None);
        assert!(!p.complete, "o segundo binário não chegou ao test result");
        assert_eq!(p.evidences.len(), 2);
        let Evidence::Test { name, passed, message, location, .. } = &p.evidences[1] else { panic!() };
        assert_eq!(name, "orion_core::agent::tests::roda");
        assert!(!passed);
        assert!(message.starts_with("assertion `left == right` failed"));
        assert_eq!(location.as_ref().unwrap(), &Location::new("crates/orion-core/src/agent.rs", 900));
        let Evidence::Test { name, passed, .. } = &p.evidences[0] else { panic!() };
        assert_eq!((name.as_str(), *passed), ("orion_core::memory::tests::busca", true));
    }

    #[test]
    fn cargo_test_formato_antigo_do_panico() {
        let t = "     Running unittests src/lib.rs (target/debug/deps/a-1)\ntest x ... FAILED\nfailures:\n---- x stdout ----\nthread 'x' panicked at 'deu ruim', crates/a/src/lib.rs:3:5\n\ntest result: FAILED. 0 passed; 1 failed\n";
        let p = cargo_test(t, None);
        assert!(p.complete);
        let Evidence::Test { message, location, .. } = &p.evidences[0] else { panic!() };
        assert_eq!((message.as_str(), location.as_ref().unwrap().line), ("deu ruim", 3));
    }

    #[test]
    fn relatorio_do_orion_deps_vira_evidencia_so_do_que_pede_acao() {
        let f = |id: &str, kind: orion_deps::Kind, aceito: bool| orion_deps::Finding {
            id: id.into(),
            package: "atty".into(),
            version: "0.2.14".into(),
            kind,
            title: "t".into(),
            summary: String::new(),
            url: None,
            aliases: vec![],
            date: String::new(),
            score: None,
            severity: None,
            reach: orion_deps::Reach::Product,
            path: vec![],
            functions: vec![],
            usage: orion_deps::usage::Usage::WholePackage,
            patched: vec![">= 1.0.0".into()],
            fix: orion_deps::Fix::NoFixedVersion,
            accepted: aceito.then(|| orion_deps::source::Accepted { id: id.into(), reason: "r".into(), file: "deny.toml".into() }),
            priority: 30,
        };
        let r = orion_deps::Report {
            generated_at: String::new(),
            workspace: None,
            precise: true,
            target: String::new(),
            packages: 1,
            db: Default::default(),
            findings: vec![f("RUSTSEC-2021-0145", orion_deps::Kind::Unsound, false), f("RUSTSEC-2024-0375", orion_deps::Kind::Unmaintained, true)],
            not_applicable: vec![],
            notes: vec![],
        };
        let p = orion_deps(&r, Some("abc"));
        assert!(p.complete);
        assert_eq!(p.evidences.len(), 1);
        let Evidence::Advisory { id, kind, patched, commit, .. } = &p.evidences[0] else { panic!() };
        assert_eq!((id.as_str(), kind.as_str(), commit.as_deref()), ("RUSTSEC-2021-0145", "unsound", Some("abc")));
        assert_eq!(patched, &vec![">= 1.0.0".to_string()]);
    }

    #[test]
    fn audit_le_vulnerabilidade_e_avisos() {
        let j = r#"{"database":{},"lockfile":{},"vulnerabilities":{"found":true,"count":1,"list":[{"advisory":{"id":"RUSTSEC-2024-0001","title":"Falha","informational":null},"versions":{"patched":[">=1.2.3"]},"package":{"name":"abc","version":"1.2.0"}}]},"warnings":{"unmaintained":[{"kind":"unmaintained","advisory":{"id":"RUSTSEC-2024-0002","title":"Sem dono"},"versions":{"patched":[]},"package":{"name":"velho","version":"0.1.0"}}],"yanked":[{"kind":"yanked","advisory":null,"package":{"name":"tirado","version":"2.0.0"}}]}}"#;
        let p = cargo_audit(j, Some("abcdef12"));
        assert!(p.complete);
        assert_eq!(p.evidences.len(), 3);
        let Evidence::Advisory { kind, patched, .. } = &p.evidences[0] else { panic!() };
        assert_eq!((kind.as_str(), patched.len()), ("vulnerability", 1));
        assert!(p.evidences.iter().any(|e| matches!(e, Evidence::Advisory { kind, id, .. } if kind == "yanked" && id == "retirada-tirado-2.0.0")));
        assert!(!cargo_audit("erro: sem rede", None).complete);
    }

    #[test]
    fn outdated_so_o_que_tem_versao_nova_e_sem_repetir() {
        let j = "{\"crate_name\":\"orion-core\",\"dependencies\":[{\"name\":\"tokio\",\"project\":\"1.40.0\",\"compat\":\"1.41.0\",\"latest\":\"1.41.0\",\"kind\":\"Normal\"},{\"name\":\"regex\",\"project\":\"1.10.0\",\"compat\":\"---\",\"latest\":\"1.10.0\",\"kind\":\"Normal\"},{\"name\":\"rand\",\"project\":\"0.8.5\",\"compat\":\"---\",\"latest\":\"0.9.0\",\"kind\":\"Normal\"}]}\n{\"crate_name\":\"orion-ai\",\"dependencies\":[{\"name\":\"tokio\",\"project\":\"1.40.0\",\"compat\":\"1.41.0\",\"latest\":\"1.41.0\"}]}";
        let p = cargo_outdated(j, None);
        assert!(p.complete);
        assert_eq!(p.evidences.len(), 2);
        let Evidence::Outdated { package, compatible, .. } = &p.evidences[1] else { panic!() };
        assert_eq!((package.as_str(), compatible.as_deref()), ("rand", None));
    }

    #[test]
    fn ci_so_falha_e_aviso_com_linha() {
        let a = serde_json::json!([
            {"path":"Orion_Rust/crates/orion-core/src/a.rs","start_line":3,"annotation_level":"failure","message":"erro","title":"clippy"},
            {"path":"Orion_Rust/crates/orion-core/src/a.rs","start_line":3,"annotation_level":"notice","message":"info"},
            {"path":".github","start_line":1,"annotation_level":"failure","message":"Process completed with exit code 1."}
        ]);
        let p = ci_annotations(a.as_array().unwrap(), None);
        assert_eq!(p.evidences.len(), 1);
    }
}
