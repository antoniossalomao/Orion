//! Grafo de dependências e o caminho de uso real de cada pacote.
//!
//! Com o código-fonte e o Cargo, o grafo vem do `cargo metadata --filter-platform <alvo>`: só o que o
//! Cargo compila para o Windows, com o tipo de cada aresta (normal, build, dev). Sem eles, vem do
//! `Cargo.lock`, que não separa plataforma nem testes; o relatório diz qual dos dois valeu.

use crate::lockfile::Lockfile;
use crate::DepsError;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    Normal,
    Build,
    Dev,
}

#[derive(Debug, Clone)]
pub struct Edge {
    pub to: usize,
    pub kinds: Vec<EdgeKind>,
    /// Requisito escrito no `Cargo.toml` de quem depende (`"0.38"`, `"=1.2.3"`); só com `cargo metadata`.
    pub req: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub version: Version,
    pub source: Option<String>,
    pub manifest_dir: Option<PathBuf>,
    pub member: bool,
    /// Gera executável (`orion.exe`, instalador): raiz do que vai para o computador da pessoa.
    pub has_bin: bool,
    /// Macro de procedimento: roda no compilador, não vai para o executável.
    pub proc_macro: bool,
    pub deps: Vec<Edge>,
}

/// Onde o pacote entra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// Compilado dentro de um executável do Orion.
    Product,
    /// Só roda na compilação (script de build, macro).
    BuildOnly,
    /// Só em testes ou ferramentas do workspace, fora dos executáveis.
    OutsideProduct,
    /// No `Cargo.lock`, mas o Cargo não o compila para o alvo (outra plataforma).
    NotInTarget,
    /// Grafo só do `Cargo.lock`: está na compilação, sem separar testes de produto.
    InLock,
}

impl Reach {
    pub fn label(self) -> &'static str {
        match self {
            Self::Product => "Dentro do Orion",
            Self::BuildOnly => "Só na compilação",
            Self::OutsideProduct => "Só em testes e ferramentas",
            Self::NotInTarget => "Não entra no Windows",
            Self::InLock => "No Cargo.lock",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    /// `true`: veio do `cargo metadata` com o alvo filtrado.
    pub precise: bool,
    pub target: Option<String>,
}

impl Graph {
    pub fn from_lock(lock: &Lockfile) -> Self {
        let nodes = lock
            .packages
            .iter()
            .map(|p| Node {
                name: p.name.clone(),
                version: p.version.clone(),
                source: p.source.clone(),
                manifest_dir: None,
                member: p.is_local(),
                has_bin: false,
                proc_macro: false,
                deps: p.dependencies.iter().map(|&to| Edge { to, kinds: vec![EdgeKind::Normal], req: None }).collect(),
            })
            .collect();
        Graph { nodes, precise: false, target: None }
    }

    /// Lê a saída de `cargo metadata --format-version 1` (com `--filter-platform`).
    pub fn from_metadata(v: &Value, target: &str) -> Result<Self, DepsError> {
        let bad = |m: &str| DepsError::Metadata(m.to_string());
        let packages = v["packages"].as_array().ok_or_else(|| bad("sem packages"))?;
        let members: std::collections::HashSet<&str> = v["workspace_members"].as_array().ok_or_else(|| bad("sem workspace_members"))?.iter().filter_map(Value::as_str).collect();
        let mut index: HashMap<&str, usize> = HashMap::new();
        let mut nodes = Vec::with_capacity(packages.len());
        for p in packages {
            let id = p["id"].as_str().ok_or_else(|| bad("pacote sem id"))?;
            let name = p["name"].as_str().ok_or_else(|| bad("pacote sem nome"))?;
            let version = Version::parse(p["version"].as_str().unwrap_or("")).map_err(|e| bad(&format!("versão de {name}: {e}")))?;
            let has_kind = |kind: &str| p["targets"].as_array().is_some_and(|ts| ts.iter().any(|t| t["kind"].as_array().is_some_and(|k| k.iter().any(|x| x == kind))));
            let (has_bin, proc_macro) = (has_kind("bin"), has_kind("proc-macro"));
            index.insert(id, nodes.len());
            nodes.push(Node {
                name: name.to_string(),
                version,
                source: p["source"].as_str().map(str::to_string),
                manifest_dir: p["manifest_path"].as_str().map(PathBuf::from).and_then(|m| m.parent().map(PathBuf::from)),
                member: members.contains(id),
                has_bin,
                proc_macro,
                deps: vec![],
            });
        }
        let resolve = v["resolve"]["nodes"].as_array().ok_or_else(|| bad("sem resolve"))?;
        for n in resolve {
            let Some(&from) = n["id"].as_str().and_then(|id| index.get(id)) else { continue };
            let declared = packages[from]["dependencies"].as_array().cloned().unwrap_or_default();
            let mut edges = vec![];
            for d in n["deps"].as_array().into_iter().flatten() {
                let Some(&to) = d["pkg"].as_str().and_then(|id| index.get(id)) else { continue };
                let mut kinds = vec![];
                for k in d["dep_kinds"].as_array().into_iter().flatten() {
                    let kind = match k["kind"].as_str() {
                        None => EdgeKind::Normal,
                        Some("build") => EdgeKind::Build,
                        Some("dev") => EdgeKind::Dev,
                        Some(_) => continue,
                    };
                    if !kinds.contains(&kind) {
                        kinds.push(kind);
                    }
                }
                if kinds.is_empty() {
                    kinds.push(EdgeKind::Normal);
                }
                let to_name = nodes[to].name.as_str();
                let req = declared.iter().find(|x| x["name"].as_str() == Some(to_name) && kinds.iter().any(|k| kind_of(&x["kind"]) == *k)).and_then(|x| x["req"].as_str()).map(str::to_string);
                edges.push(Edge { to, kinds, req });
            }
            nodes[from].deps = edges;
        }
        Ok(Graph { nodes, precise: true, target: Some(target.to_string()) })
    }

    pub fn find(&self, name: &str, version: &Version) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name && &n.version == version)
    }

    /// Quem depende diretamente de `i`, com a aresta.
    pub fn dependents(&self, i: usize) -> Vec<(usize, &Edge)> {
        let mut out = vec![];
        for (j, n) in self.nodes.iter().enumerate() {
            for e in &n.deps {
                if e.to == i {
                    out.push((j, e));
                }
            }
        }
        out
    }

    /// Onde cada pacote entra e um caminho mais curto desde a raiz (`orion-main → reqwest → h2`).
    pub fn classify(&self) -> Vec<Option<(Reach, Vec<usize>)>> {
        let n = self.nodes.len();
        let mut reach: Vec<Option<Reach>> = vec![None; n];
        let mut parent: Vec<Option<usize>> = vec![None; n];
        let members: Vec<usize> = (0..n).filter(|&i| self.nodes[i].member).collect();
        let bins: Vec<usize> = members.iter().copied().filter(|&i| self.nodes[i].has_bin).collect();
        let product_roots = if self.precise && !bins.is_empty() { bins } else { members.clone() };
        let in_product = if self.precise { Reach::Product } else { Reach::InLock };
        // 1) produto: só arestas normais desde os executáveis
        let mut q: VecDeque<usize> = VecDeque::new();
        for &r in &product_roots {
            reach[r] = Some(in_product);
            q.push_back(r);
        }
        // macro de procedimento é aresta normal no Cargo, mas roda no compilador: fica para o passo 2
        let product_edge = |to: usize, k: EdgeKind| !self.precise || (k == EdgeKind::Normal && !self.nodes[to].proc_macro);
        self.bfs(&mut q, &mut reach, &mut parent, in_product, product_edge);
        if self.precise {
            // 2) compilação: arestas de build e macros saindo do produto, e daí qualquer aresta normal ou de build
            let mut q: VecDeque<usize> = VecDeque::new();
            for i in 0..n {
                if reach[i] == Some(Reach::Product) {
                    for e in &self.nodes[i].deps {
                        let compile_time = e.kinds.contains(&EdgeKind::Build) || (self.nodes[e.to].proc_macro && e.kinds.contains(&EdgeKind::Normal));
                        if reach[e.to].is_none() && compile_time {
                            reach[e.to] = Some(Reach::BuildOnly);
                            parent[e.to] = Some(i);
                            q.push_back(e.to);
                        }
                    }
                }
            }
            self.bfs(&mut q, &mut reach, &mut parent, Reach::BuildOnly, |_, k| k != EdgeKind::Dev);
            // 3) o resto que os membros puxam (testes, ferramentas, membros sem executável)
            let mut q: VecDeque<usize> = VecDeque::new();
            for &m in &members {
                reach[m].get_or_insert(Reach::OutsideProduct);
            }
            q.extend((0..n).filter(|&i| reach[i].is_some()));
            self.bfs(&mut q, &mut reach, &mut parent, Reach::OutsideProduct, |_, _| true);
        }
        (0..n)
            .map(|i| {
                reach[i].map(|r| {
                    let mut path = vec![i];
                    let mut cur = i;
                    while let Some(p) = parent[cur] {
                        if path.contains(&p) || path.len() > 64 {
                            break;
                        }
                        path.push(p);
                        cur = p;
                    }
                    path.reverse();
                    (r, path)
                })
            })
            .collect()
    }

    fn bfs(&self, q: &mut VecDeque<usize>, reach: &mut [Option<Reach>], parent: &mut [Option<usize>], mark: Reach, allow: impl Fn(usize, EdgeKind) -> bool) {
        while let Some(i) = q.pop_front() {
            for e in &self.nodes[i].deps {
                if reach[e.to].is_none() && e.kinds.iter().any(|&k| allow(e.to, k)) {
                    reach[e.to] = Some(mark);
                    parent[e.to] = Some(i);
                    q.push_back(e.to);
                }
            }
        }
    }

    pub fn path_names(&self, path: &[usize]) -> Vec<String> {
        path.iter().map(|&i| self.nodes[i].name.clone()).collect()
    }
}

fn kind_of(v: &Value) -> EdgeKind {
    match v.as_str() {
        Some("build") => EdgeKind::Build,
        Some("dev") => EdgeKind::Dev,
        _ => EdgeKind::Normal,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    fn pkg(id: &str, name: &str, version: &str, bin: bool, deps: Value) -> Value {
        let kind = if bin { json!(["bin"]) } else if name == "pmacro" { json!(["proc-macro"]) } else { json!(["lib"]) };
        json!({"id": id, "name": name, "version": version, "source": if id.starts_with("path") { Value::Null } else { json!("registry+https://github.com/rust-lang/crates.io-index") },
            "manifest_path": format!("/src/{name}/Cargo.toml"), "targets": [{"kind": kind}], "dependencies": deps})
    }

    /// app (bin) → libx → vuln; app -build→ cc; app -dev→ testlib → vuln2; tool (lib, membro) → onlytool
    pub fn metadata() -> Value {
        json!({
            "packages": [
                pkg("path+app", "app", "0.1.0", true, json!([{"name": "libx", "req": "^1", "kind": null}, {"name": "cc", "req": "1.0", "kind": "build"}, {"name": "testlib", "req": "0.2", "kind": "dev"}])),
                pkg("path+tool", "tool", "0.1.0", false, json!([{"name": "onlytool", "req": "3", "kind": null}])),
                pkg("libx", "libx", "1.2.0", false, json!([{"name": "vuln", "req": "0.38", "kind": null}, {"name": "pmacro", "req": "1", "kind": null}])),
                pkg("pmacro", "pmacro", "1.0.15", false, json!([{"name": "pdep", "req": "1", "kind": null}])),
                pkg("pdep", "pdep", "1.0.0", false, json!([])),
                pkg("vuln", "vuln", "0.38.4", false, json!([])),
                pkg("cc", "cc", "1.0.0", false, json!([])),
                pkg("testlib", "testlib", "0.2.0", false, json!([{"name": "vuln2", "req": "=2.0.0", "kind": null}])),
                pkg("vuln2", "vuln2", "2.0.0", false, json!([])),
                pkg("onlytool", "onlytool", "3.0.0", false, json!([])),
            ],
            "workspace_members": ["path+app", "path+tool"],
            "resolve": {"nodes": [
                {"id": "path+app", "deps": [
                    {"name": "libx", "pkg": "libx", "dep_kinds": [{"kind": null, "target": null}]},
                    {"name": "cc", "pkg": "cc", "dep_kinds": [{"kind": "build", "target": null}]},
                    {"name": "testlib", "pkg": "testlib", "dep_kinds": [{"kind": "dev", "target": null}]}]},
                {"id": "path+tool", "deps": [{"name": "onlytool", "pkg": "onlytool", "dep_kinds": [{"kind": null, "target": null}]}]},
                {"id": "libx", "deps": [{"name": "vuln", "pkg": "vuln", "dep_kinds": [{"kind": null, "target": null}]}, {"name": "pmacro", "pkg": "pmacro", "dep_kinds": [{"kind": null, "target": null}]}]},
                {"id": "pmacro", "deps": [{"name": "pdep", "pkg": "pdep", "dep_kinds": [{"kind": null, "target": null}]}]}, {"id": "pdep", "deps": []},
                {"id": "vuln", "deps": []}, {"id": "cc", "deps": []},
                {"id": "testlib", "deps": [{"name": "vuln2", "pkg": "vuln2", "dep_kinds": [{"kind": null, "target": null}]}]},
                {"id": "vuln2", "deps": []}, {"id": "onlytool", "deps": []}
            ]}
        })
    }

    #[test]
    fn classifica_pelo_caminho_real() {
        let g = Graph::from_metadata(&metadata(), "x86_64-pc-windows-msvc").unwrap();
        let c = g.classify();
        let r = |name: &str| {
            let i = g.nodes.iter().position(|n| n.name == name).unwrap();
            c[i].clone().unwrap()
        };
        assert_eq!(r("vuln").0, Reach::Product);
        assert_eq!(g.path_names(&r("vuln").1), vec!["app", "libx", "vuln"]);
        assert_eq!(r("cc").0, Reach::BuildOnly);
        assert_eq!(r("pmacro").0, Reach::BuildOnly);
        assert_eq!(r("pdep").0, Reach::BuildOnly);
        assert_eq!(g.path_names(&r("pdep").1), vec!["app", "libx", "pmacro", "pdep"]);
        assert_eq!(r("testlib").0, Reach::OutsideProduct);
        assert_eq!(r("vuln2").0, Reach::OutsideProduct);
        assert_eq!(r("onlytool").0, Reach::OutsideProduct);
        let vuln = g.nodes.iter().position(|n| n.name == "vuln").unwrap();
        let deps = g.dependents(vuln);
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].1.req.as_deref(), Some("0.38"));
    }

    #[test]
    fn sem_metadata_tudo_conta_como_no_lock() {
        let lock = Lockfile::parse("[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\"x\"]\n\n[[package]]\nname = \"x\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n").unwrap();
        let g = Graph::from_lock(&lock);
        let c = g.classify();
        assert_eq!(c[1].clone().unwrap().0, Reach::InLock);
        assert!(!g.precise);
    }
}
