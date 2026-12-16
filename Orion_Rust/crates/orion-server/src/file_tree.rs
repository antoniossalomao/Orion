//! Árvore de arquivos do projeto para a aba Arquivos do painel do chat (F11.04).
//!
//! O filtro segue o `.gitignore` do próprio projeto, lido a cada pedido (por isso é dinâmico: mudou o
//! `.gitignore`, a próxima abertura de pasta já obedece). Valem também os `.gitignore` de subpastas, o
//! `.git/info/exclude`, o arquivo de exclusão global do Git e os `.ignore`. Pasta sem `.gitignore` e sem
//! repositório usa uma lista curta de pastas geradas (`target`, `node_modules`...). `.git` nunca aparece.
//!
//! Só lê nomes de arquivo, nunca conteúdo; não segue links simbólicos e não sai da pasta do projeto
//! (REGRAS.md: ler segredo ou chave pede confirmação; aqui nenhum arquivo é aberto).
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Pastas tratadas como ignoradas quando o projeto não tem `.gitignore` nem repositório Git.
const GENERATED_DIRS: [&str; 5] = ["target", "node_modules", ".venv", "__pycache__", "dist"];
/// Teto de itens devolvidos na navegação por pastas.
pub const MAX_NODES: usize = 2000;
/// Teto de itens percorridos numa busca e de resultados devolvidos.
pub const MAX_SEARCH_VISITS: usize = 50_000;
pub const MAX_SEARCH_HITS: usize = 300;

/// O que a janela pediu: pastas abertas, texto da busca e se mostra o que o `.gitignore` esconde.
#[derive(Debug, Clone, Default)]
pub struct TreeRequest {
    pub open: HashSet<String>,
    pub query: String,
    pub show_ignored: bool,
}

impl TreeRequest {
    pub fn from_json(arg: &Value) -> Self {
        let open = arg["open"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(normalize).filter(|p| !p.is_empty()).collect()).unwrap_or_default();
        Self { open, query: arg["q"].as_str().unwrap_or("").trim().to_string(), show_ignored: arg["ignored"].as_bool().unwrap_or(false) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Caminho relativo à raiz do projeto, separado por `/`.
    pub path: String,
    pub dir: bool,
    pub ignored: bool,
    /// Bate com a busca (as pastas que só levam até um resultado ficam com `false`).
    pub hit: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub truncated: bool,
    /// O filtro em uso veio do `.gitignore`/repositório (e não da lista de pastas geradas).
    pub gitignore: bool,
}

fn normalize(p: &str) -> String {
    p.replace('\\', "/").trim_matches('/').to_string()
}

fn relative(root: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    (!r.is_empty()).then_some(r)
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map(|x| x.0).unwrap_or("")
}

/// O projeto traz regras próprias de ignorar (repositório Git ou `.gitignore` na raiz).
pub fn has_git_rules(root: &Path) -> bool {
    root.join(".gitignore").is_file() || root.join(".git").exists()
}

/// Quais pastas têm o conteúdo listado: todas (busca) ou só a raiz e as abertas (navegação).
#[derive(Clone)]
enum Descend {
    All,
    Open(HashSet<String>),
}

impl Descend {
    fn allows(&self, dir: &str) -> bool {
        match self {
            Descend::All => true,
            Descend::Open(o) => dir.is_empty() || o.contains(dir),
        }
    }
}

/// Percorre a pasta e devolve `(caminho, é_pasta)`. `filtered` liga o `.gitignore`; sem ele, só `.git` sai.
/// A poda é feita no próprio percurso (`filter_entry`): pasta fechada não tem o conteúdo descido.
fn walk(root: &Path, filtered: bool, fallback: bool, max_visits: usize, descend: &Descend) -> (Vec<(String, bool)>, bool) {
    let mut b = ignore::WalkBuilder::new(root);
    b.standard_filters(filtered).hidden(false).parents(false).require_git(false).follow_links(false);
    let (root_buf, rule, skip_generated) = (root.to_path_buf(), descend.clone(), filtered && fallback);
    b.filter_entry(move |e| {
        if e.depth() == 0 {
            return true;
        }
        if e.file_name() == ".git" {
            return false;
        }
        if skip_generated && e.file_type().is_some_and(|t| t.is_dir()) && GENERATED_DIRS.iter().any(|g| e.file_name() == *g) {
            return false;
        }
        relative(&root_buf, e.path()).is_some_and(|rel| rule.allows(parent_of(&rel)))
    });
    let mut out = vec![];
    let mut truncated = false;
    for r in b.build() {
        let Ok(e) = r else { continue };
        if e.depth() == 0 {
            continue;
        }
        if out.len() >= max_visits {
            truncated = true;
            break;
        }
        let Some(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if let Some(rel) = relative(root, e.path()) {
            out.push((rel, ft.is_dir()));
        }
    }
    (out, truncated)
}

/// Ordem de árvore: cada pasta seguida do que tem dentro; pastas antes dos arquivos, nome sem caixa.
fn tree_order(items: Vec<Entry>) -> Vec<Entry> {
    let mut children: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for e in items {
        children.entry(parent_of(&e.path).to_string()).or_default().push(e);
    }
    for v in children.values_mut() {
        v.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| name_of(&a.path).to_lowercase().cmp(&name_of(&b.path).to_lowercase())).then_with(|| a.path.cmp(&b.path)));
    }
    let mut out = vec![];
    let mut stack: Vec<Entry> = children.remove("").unwrap_or_default().into_iter().rev().collect();
    while let Some(e) = stack.pop() {
        if e.dir {
            if let Some(kids) = children.remove(&e.path) {
                stack.extend(kids.into_iter().rev());
            }
        }
        out.push(e);
    }
    out
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Navegação: o conteúdo da raiz e das pastas abertas (só as alcançáveis por pastas abertas).
pub fn browse(root: &Path, open: &HashSet<String>, show_ignored: bool) -> Listing {
    let fallback = !has_git_rules(root);
    let descend = Descend::Open(open.clone());
    let (visible, cut_a) = walk(root, true, fallback, MAX_NODES * 4, &descend);
    let (all, cut_b) = if show_ignored { walk(root, false, fallback, MAX_NODES * 4, &descend) } else { (vec![], false) };
    let shown: HashSet<&str> = visible.iter().map(|(p, _)| p.as_str()).collect();
    let source = if show_ignored { &all } else { &visible };
    let entries: Vec<Entry> = source.iter().map(|(p, d)| Entry { path: p.clone(), dir: *d, ignored: !shown.contains(p.as_str()), hit: false }).collect();
    let mut entries = tree_order(entries);
    let mut truncated = cut_a || cut_b;
    if entries.len() > MAX_NODES {
        entries.truncate(MAX_NODES);
        truncated = true;
    }
    Listing { entries, truncated, gitignore: !fallback }
}

/// Busca pelo caminho (sem caixa), em todo o projeto; devolve os resultados e as pastas até eles.
pub fn search(root: &Path, query: &str, show_ignored: bool) -> Listing {
    let fallback = !has_git_rules(root);
    let q = query.to_lowercase().replace('\\', "/");
    let all_dirs = Descend::All;
    let (visible, cut_a) = walk(root, true, fallback, MAX_SEARCH_VISITS, &all_dirs);
    let (all, cut_b) = if show_ignored { walk(root, false, fallback, MAX_SEARCH_VISITS, &all_dirs) } else { (vec![], false) };
    let shown: HashSet<&str> = visible.iter().map(|(p, _)| p.as_str()).collect();
    let source = if show_ignored { &all } else { &visible };
    let mut truncated = cut_a || cut_b;
    let mut hits: Vec<&(String, bool)> = source.iter().filter(|(p, _)| p.to_lowercase().contains(&q)).collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0));
    if hits.len() > MAX_SEARCH_HITS {
        hits.truncate(MAX_SEARCH_HITS);
        truncated = true;
    }
    let mut keep: BTreeMap<String, Entry> = BTreeMap::new();
    for (p, d) in hits {
        keep.insert(p.clone(), Entry { path: p.clone(), dir: *d, ignored: !shown.contains(p.as_str()), hit: true });
        let mut cur = parent_of(p);
        while !cur.is_empty() {
            keep.entry(cur.to_string()).or_insert_with(|| Entry { path: cur.to_string(), dir: true, ignored: !shown.contains(cur), hit: false });
            cur = parent_of(cur);
        }
    }
    Listing { entries: tree_order(keep.into_values().collect()), truncated, gitignore: !fallback }
}

/// Listagem pedida pela janela: busca quando há texto, navegação por pastas quando não há.
pub fn listing(root: &Path, req: &TreeRequest) -> Listing {
    if req.query.is_empty() {
        browse(root, &req.open, req.show_ignored)
    } else {
        search(root, &req.query, req.show_ignored)
    }
}

/// Formato da janela: `{path, dir, modified, ignored, hit}`; pasta fica marcada se algo dentro mudou.
pub fn to_json(l: &Listing, changed: &[String]) -> Value {
    let nodes: Vec<Value> = l
        .entries
        .iter()
        .map(|e| {
            let modified = if e.dir { changed.iter().any(|m| m.starts_with(&format!("{}/", e.path))) } else { changed.contains(&e.path) };
            json!({"path":e.path,"dir":e.dir,"modified":modified,"ignored":e.ignored,"hit":e.hit})
        })
        .collect();
    json!({"nodes":nodes,"truncated":l.truncated,"gitignore":l.gitignore})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn paths(l: &Listing) -> Vec<&str> {
        l.entries.iter().map(|e| e.path.as_str()).collect()
    }

    fn project() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        fs::create_dir_all(r.join("src/sub")).unwrap();
        fs::create_dir_all(r.join("target/debug")).unwrap();
        fs::create_dir_all(r.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(r.join("logs")).unwrap();
        fs::write(r.join("src/a.rs"), "").unwrap();
        fs::write(r.join("src/sub/b.rs"), "").unwrap();
        fs::write(r.join("src/gerado.tmp"), "").unwrap();
        fs::write(r.join("target/debug/x"), "").unwrap();
        fs::write(r.join("node_modules/pkg/index.js"), "").unwrap();
        fs::write(r.join("logs/hoje.log"), "").unwrap();
        fs::write(r.join("README.md"), "").unwrap();
        fs::write(r.join(".gitignore"), "target/\nnode_modules/\n*.tmp\n").unwrap();
        d
    }

    #[test]
    fn navegacao_obedece_o_gitignore_e_so_abre_pastas_abertas() {
        let d = project();
        let l = browse(d.path(), &HashSet::new(), false);
        assert!(l.gitignore);
        assert_eq!(paths(&l), ["logs", "src", ".gitignore", "README.md"]);
        let open: HashSet<String> = ["src".to_string(), "src/sub".to_string()].into();
        let l = browse(d.path(), &open, false);
        assert_eq!(paths(&l), ["logs", "src", "src/sub", "src/sub/b.rs", "src/a.rs", ".gitignore", "README.md"]);
        // pasta aberta dentro de pasta fechada não aparece
        let open: HashSet<String> = ["src/sub".to_string()].into();
        assert!(!paths(&browse(d.path(), &open, false)).contains(&"src/sub/b.rs"));
    }

    #[test]
    fn filtro_e_dinamico_e_mostra_ignorados_quando_pedido() {
        let d = project();
        let l = browse(d.path(), &HashSet::new(), true);
        let ign: Vec<&str> = l.entries.iter().filter(|e| e.ignored).map(|e| e.path.as_str()).collect();
        assert_eq!(ign, ["node_modules", "target"]);
        let open: HashSet<String> = ["target".to_string()].into();
        let l = browse(d.path(), &open, true);
        assert!(l.entries.iter().any(|e| e.path == "target/debug" && e.ignored));
        // mudou o .gitignore: o próximo pedido já segue a regra nova
        fs::write(d.path().join(".gitignore"), "logs/\n").unwrap();
        let l = browse(d.path(), &HashSet::new(), false);
        assert_eq!(paths(&l), ["node_modules", "src", "target", ".gitignore", "README.md"]);
    }

    #[test]
    fn sem_gitignore_usa_a_lista_de_pastas_geradas_e_nunca_mostra_git() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("target")).unwrap();
        fs::create_dir_all(d.path().join("app")).unwrap();
        fs::write(d.path().join("app/main.py"), "").unwrap();
        let l = browse(d.path(), &HashSet::new(), false);
        assert!(!l.gitignore);
        assert_eq!(paths(&l), ["app"]);
        fs::create_dir_all(d.path().join(".git")).unwrap();
        let l = browse(d.path(), &HashSet::new(), true);
        assert!(l.gitignore, "com repositório, o filtro é o do Git");
        assert_eq!(paths(&l), ["app", "target"]);
    }

    #[test]
    fn busca_acha_em_qualquer_nivel_e_traz_as_pastas_do_caminho() {
        let d = project();
        let l = search(d.path(), "B.RS", false);
        assert_eq!(paths(&l), ["src", "src/sub", "src/sub/b.rs"]);
        assert_eq!(l.entries.iter().filter(|e| e.hit).count(), 1);
        assert!(search(d.path(), "index.js", false).entries.is_empty(), "o ignorado fica fora da busca");
        let l = search(d.path(), "index.js", true);
        assert_eq!(paths(&l), ["node_modules", "node_modules/pkg", "node_modules/pkg/index.js"]);
        assert!(l.entries.iter().all(|e| e.ignored));
    }

    #[test]
    fn pedido_da_janela_e_formato() {
        let req = TreeRequest::from_json(&json!({"open":["src\\sub/","", "x"],"q":"  a ","ignored":true}));
        assert!(req.open.contains("src/sub") && req.open.contains("x") && req.open.len() == 2);
        assert_eq!(req.query, "a");
        assert!(req.show_ignored);
        let l = Listing { entries: vec![Entry { path: "src".into(), dir: true, ignored: false, hit: false }, Entry { path: "src/a.rs".into(), dir: false, ignored: false, hit: true }], truncated: false, gitignore: true };
        let v = to_json(&l, &["src/a.rs".to_string()]);
        assert_eq!(v["nodes"][0]["modified"], true);
        assert_eq!(v["nodes"][1]["hit"], true);
        assert_eq!(v["gitignore"], true);
    }

    #[cfg(unix)]
    #[test]
    fn link_simbolico_nao_aparece() {
        let d = project();
        std::os::unix::fs::symlink("/etc", d.path().join("fora")).unwrap();
        assert!(!paths(&browse(d.path(), &HashSet::new(), true)).contains(&"fora"));
    }
}
