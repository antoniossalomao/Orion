//! Regras sem interface do editor de notas, do painel de contexto do chat e do conflito do vault.
//! O que vem do núcleo chega em JSON (ver `link.rs`); só as cenas de prévia usam [`CtxData::sample`] e [`Note::sample`].

use serde_json::Value;
use std::collections::HashSet;

// ---------- markdown da prévia ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Bold(String),
    Code(String),
    /// `[[Nota]]`: link para outra nota do vault.
    Link(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Cabeçalho `---` … `---` da nota, mostrado como está.
    Front(String),
    Heading(u8, Vec<Inline>),
    Quote(Vec<Inline>),
    Item(Vec<Inline>),
    Para(Vec<Inline>),
}

/// Trechos inline: `**negrito**`, `` `código` `` e `[[link]]`. Marca sem par fica como texto.
pub fn inline(s: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut rest = s;
    let flush = |buf: &mut String, out: &mut Vec<Inline>| {
        if !buf.is_empty() {
            out.push(Inline::Text(std::mem::take(buf)));
        }
    };
    while !rest.is_empty() {
        let found = [("**", "**", 0u8), ("`", "`", 1), ("[[", "]]", 2)].iter().find_map(|(open, close, kind)| {
            let inner = rest.strip_prefix(open)?;
            let end = inner.find(close).filter(|&e| e > 0)?;
            Some((inner[..end].to_string(), open.len() + end + close.len(), *kind))
        });
        match found {
            Some((t, used, kind)) => {
                flush(&mut buf, &mut out);
                out.push(match kind {
                    0 => Inline::Bold(t),
                    1 => Inline::Code(t),
                    _ => Inline::Link(t),
                });
                rest = &rest[used..];
            }
            None => {
                let c = rest.chars().next().unwrap();
                buf.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    flush(&mut buf, &mut out);
    out
}

/// Markdown da nota em blocos: front matter, títulos (`#`), citação (`>`), itens (`-`) e parágrafos.
pub fn parse_md(src: &str) -> Vec<Block> {
    let mut lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    if lines.first().map(|l| l.trim()) == Some("---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            out.push(Block::Front(lines[1..=end].join("\n")));
            lines.drain(..end + 2);
        }
    }
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(inline(&para.join(" "))));
            para.clear();
        }
    };
    for l in lines {
        let t = l.trim_end();
        let hashes = t.chars().take_while(|&c| c == '#').count();
        if t.trim().is_empty() {
            flush(&mut para, &mut out);
        } else if (1..=3).contains(&hashes) && t[hashes..].starts_with(' ') {
            flush(&mut para, &mut out);
            out.push(Block::Heading(hashes as u8, inline(t[hashes..].trim())));
        } else if let Some(q) = t.strip_prefix('>') {
            flush(&mut para, &mut out);
            out.push(Block::Quote(inline(q.trim())));
        } else if let Some(i) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            flush(&mut para, &mut out);
            out.push(Block::Item(inline(i.trim())));
        } else {
            para.push(t.trim());
        }
    }
    flush(&mut para, &mut out);
    out
}

// ---------- editor ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub path: String,
    pub text: String,
    /// Texto como veio do vault: o botão Salvar só vale quando o texto mudou.
    pub original: String,
}

impl Note {
    pub fn new(path: &str, text: &str) -> Self {
        Self { path: path.into(), text: text.into(), original: text.into() }
    }

    /// Resposta do núcleo a `nota {path}`: `{"path","text"}`. Sem texto, abre vazia no caminho pedido:
    /// o exemplo nunca entra no editor de uma nota real (Salvar gravaria o texto de exemplo no vault).
    pub fn from_json(v: &Value, asked: &str) -> Self {
        Note::new(v["path"].as_str().unwrap_or(asked), v["text"].as_str().unwrap_or(""))
    }

    pub fn sample(path: &str) -> Self {
        let p = if path.is_empty() { "Recursos/Orion/Memória/2026-10-15 - Orion RAM otimização.md" } else { path };
        Note::new(p, "---\ntype: conversa\ndate: 2026-10-15\nfonte: orion\nprojeto: \"[[Orion]]\"\ntags: [conversa, orion, rust, memoria]\nresumo: \"RAM parada de 1,2 GB; três causas e plano para ~300 MB.\"\n---\n\n# Orion RAM otimização\n\n> Projeto: [[Orion]] · Conceito: [[Rust]]\n\n## Pergunta\nO Orion está usando 1,2 GB parado. Dá pra baixar sem perder velocidade?\n\n## Achados\n- Índice vetorial carregado inteiro: 610 MB\n- Modelo de voz residente: 280 MB\n- Cache de embeddings sem limite\n\n## Decisão\nAbrir o índice com `mmap`, carregar a voz sob demanda e limitar o cache a **64 MB** com LRU.\n")
    }

    pub fn dirty(&self) -> bool {
        self.text != self.original
    }

    /// Nome do arquivo sem a pasta nem o `.md`.
    pub fn title(&self) -> String {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        name.strip_suffix(".md").unwrap_or(name).to_string()
    }
}

// ---------- conflito do vault ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    /// A nota como está no vault (a versão do usuário).
    pub vault: String,
    /// A versão nova proposta pelo Orion.
    pub orion: String,
    /// Texto final que será gravado; começa com o do vault, nada é gravado sem o clique.
    pub fin: String,
}

impl Conflict {
    /// `{"path","vault","orion"}`; sem `path` não há conflito.
    pub fn from_json(v: &Value) -> Option<Self> {
        let path = v["path"].as_str().filter(|p| !p.is_empty())?;
        let vault = v["vault"].as_str().unwrap_or("").to_string();
        Some(Self { path: path.into(), orion: v["orion"].as_str().unwrap_or("").into(), fin: vault.clone(), vault })
    }

    pub fn sample() -> Self {
        Self {
            path: "Recursos/Claude/Conversas/x.md".into(),
            vault: "---\ntype: conversa\ndate: 2026-10-27\nfonte: orion\n---\n\n# Conversa\n\nTexto que você editou no Obsidian.\n".into(),
            orion: "---\ntype: conversa\ndate: 2026-10-27\nfonte: orion\n---\n\n# Conversa\n\n**Antônio:** oi\n\n**Orion:** olá, como posso ajudar?\n".into(),
            fin: "---\ntype: conversa\ndate: 2026-10-27\nfonte: orion\n---\n\n# Conversa\n\nTexto que você editou no Obsidian.\n".into(),
        }
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn use_vault(&mut self) {
        self.fin = self.vault.clone();
    }

    pub fn use_orion(&mut self) {
        self.fin = self.orion.clone();
    }
}

// ---------- painel de contexto ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Context,
    Files,
    Diff,
    Terminal,
    Artifacts,
    Github,
}

pub const TABS: [Tab; 6] = [Tab::Context, Tab::Files, Tab::Diff, Tab::Terminal, Tab::Artifacts, Tab::Github];

impl Tab {
    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Tab::Context, false) => "Contexto",
            (Tab::Context, true) => "Context",
            (Tab::Files, false) => "Arquivos",
            (Tab::Files, true) => "Files",
            (Tab::Diff, _) => "Diff",
            (Tab::Terminal, _) => "Terminal",
            (Tab::Artifacts, false) => "Artefatos",
            (Tab::Artifacts, true) => "Artifacts",
            (Tab::Github, _) => "GitHub",
        }
    }

    /// Nome usado em `--screen=` e na prévia.
    pub fn from_scene(s: &str) -> Option<Tab> {
        Some(match s {
            "ctx" => Tab::Context,
            "ctx-arquivos" => Tab::Files,
            "ctx-diff" => Tab::Diff,
            "ctx-terminal" | "ctx-terminal-vivo" => Tab::Terminal,
            "ctx-artefatos" => Tab::Artifacts,
            "ctx-github" => Tab::Github,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub path: String,
    pub depth: usize,
    pub dir: bool,
    /// `M` quando o arquivo foi alterado.
    pub modified: bool,
    /// O `.gitignore` do projeto esconde (só aparece com "Mostrar ignorados").
    pub ignored: bool,
    /// Bate com a busca da aba Arquivos.
    pub hit: bool,
}

impl TreeNode {
    pub fn name(&self) -> String {
        let n = self.path.trim_end_matches('/').rsplit('/').next().unwrap_or(&self.path);
        if self.dir {
            format!("{n}/")
        } else {
            n.to_string()
        }
    }
}

impl TreeNode {
    /// Nó como o núcleo manda: `{path, dir, modified, ignored, hit}` (caminho relativo, com `/`).
    pub fn from_json(n: &Value) -> Option<Self> {
        let p = n["path"].as_str().filter(|p| !p.is_empty())?;
        let b = |k: &str| n[k].as_bool().unwrap_or(false);
        Some(TreeNode { path: p.into(), depth: p.matches('/').count(), dir: b("dir"), modified: b("modified"), ignored: b("ignored"), hit: b("hit") })
    }
}

/// Nós visíveis: os que estão na raiz ou cujas pastas acima estão todas abertas.
pub fn visible_nodes<'a>(nodes: &'a [TreeNode], open: &HashSet<String>) -> Vec<&'a TreeNode> {
    nodes
        .iter()
        .filter(|n| {
            let mut cur = n.path.as_str();
            while let Some((pai, _)) = cur.rsplit_once('/') {
                if !open.contains(pai) {
                    return false;
                }
                cur = pai;
            }
            true
        })
        .collect()
}

/// Resposta do núcleo a `arvore` (aba Arquivos): nós já filtrados pelo `.gitignore` do projeto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileTree {
    pub nodes: Vec<TreeNode>,
    /// Passou do teto de itens: a lista mostrada está incompleta.
    pub truncated: bool,
    /// O filtro em uso é o do `.gitignore`/Git (sem ele, só pastas geradas conhecidas saem).
    pub gitignore: bool,
    /// A conversa não está ligada a um projeto com pasta.
    pub no_project: bool,
}

impl FileTree {
    pub fn from_json(v: &Value) -> Self {
        Self {
            nodes: v["nodes"].as_array().map(|a| a.iter().filter_map(TreeNode::from_json).collect()).unwrap_or_default(),
            truncated: v["truncated"].as_bool().unwrap_or(false),
            gitignore: v["gitignore"].as_bool().unwrap_or(false),
            no_project: v["no_project"].as_bool().unwrap_or(false),
        }
    }
}

/// Abre ou fecha uma pasta da árvore. Fechar também fecha as pastas de dentro, para que reabrir mostre só um nível.
pub fn toggle_dir(open: &mut HashSet<String>, path: &str) {
    if open.remove(path) {
        let prefixo = format!("{path}/");
        open.retain(|p| !p.starts_with(&prefixo));
    } else {
        open.insert(path.to_string());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Add,
    Del,
    Same,
}

/// Um trecho alterado da escrita pendente (F11.03): aceito ou recusado por inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffBlock {
    pub lines: Vec<(DiffKind, String)>,
    pub plus: usize,
    pub minus: usize,
    /// Não coube inteiro na prévia: a escrita só pode ser aprovada inteira ou negada.
    pub cut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiffFile {
    pub path: String,
    pub lines: Vec<(DiffKind, String)>,
    /// Blocos da prévia; vazio quando o núcleo não dividiu (arquivo grande, não texto).
    pub blocks: Vec<DiffBlock>,
    /// SHA do arquivo que a prévia leu: vai junto do aceite por bloco.
    pub base: String,
    /// O núcleo aceita decidir este arquivo bloco a bloco.
    pub partial: bool,
}

impl DiffFile {
    /// Blocos de exemplo, um por trecho separado por ` …` (só as cenas de prévia usam).
    fn sample(path: &str, lines: &[&str]) -> Self {
        let blocks: Vec<DiffBlock> = lines.split(|l| *l == " …").map(|b| block(diff_lines(b))).collect();
        Self { path: path.into(), lines: diff_lines(lines), partial: blocks.len() > 1, blocks, base: "previa".into() }
    }
}

fn strs(v: &Value) -> Vec<&str> {
    v.as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

fn block(lines: Vec<(DiffKind, String)>) -> DiffBlock {
    let plus = lines.iter().filter(|l| l.0 == DiffKind::Add).count();
    let minus = lines.iter().filter(|l| l.0 == DiffKind::Del).count();
    DiffBlock { lines, plus, minus, cut: false }
}

/// Bloco seguinte (`step` = 1) ou anterior (`step` = -1), parando nas pontas.
pub fn step_block(cur: usize, total: usize, step: isize) -> usize {
    if total == 0 {
        return 0;
    }
    cur.min(total - 1).saturating_add_signed(step).min(total - 1)
}

/// Linhas do diff: `+ …` entra, `- …` sai, o resto é contexto.
pub fn diff_lines(lines: &[&str]) -> Vec<(DiffKind, String)> {
    lines
        .iter()
        .map(|l| match l.chars().next() {
            Some('+') => (DiffKind::Add, l.to_string()),
            Some('-') => (DiffKind::Del, l.to_string()),
            _ => (DiffKind::Same, l.to_string()),
        })
        .collect()
}

/// Soma de linhas acrescentadas e removidas.
pub fn diff_totals(files: &[DiffFile]) -> (usize, usize) {
    files.iter().flat_map(|f| f.lines.iter()).fold((0, 0), |(a, d), (k, _)| match k {
        DiffKind::Add => (a + 1, d),
        DiffKind::Del => (a, d + 1),
        DiffKind::Same => (a, d),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Github {
    pub repo: String,
    pub ci_ok: bool,
    pub branch: String,
    pub pr: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CtxData {
    pub project: String,
    pub branch: String,
    pub model: String,
    /// Pasta do projeto da conversa (onde o terminal ao vivo abre); vazia sem projeto.
    pub root: String,
    pub note_path: String,
    pub note_commit: String,
    /// Uso da janela de contexto, de 0 a 100.
    pub used_pct: u32,
    pub used_text: String,
    pub changes: Vec<String>,
    /// Acréscimos e remoções informados (`+176 −0`); sem eles, soma do diff.
    pub plus: usize,
    pub minus: usize,
    pub tree: Vec<TreeNode>,
    pub diff: Vec<DiffFile>,
    pub terminal: Vec<String>,
    pub github: Option<Github>,
    pub artifacts: Vec<String>,
    /// Aprovação pendente mostrada na aba Diff (vazio: nada a decidir).
    pub diff_id: String,
}

impl CtxData {
    /// Dados de exemplo (a conversa de RAM das capturas).
    pub fn sample() -> Self {
        let node = |p: &str, depth, dir, modified| TreeNode { path: p.into(), depth, dir, modified, ignored: false, hit: false };
        let diff = vec![
            DiffFile::sample(
                "src/memory/index.rs",
                &[
                    "  pub fn open(path: &Path) -> Result<Self> {",
                    "- let bytes = std::fs::read(&path)?;",
                    "- let index = VectorIndex::from_bytes(&bytes, 1024)?;",
                    "+ let file = File::open(&path)?;",
                    "+ let map = unsafe { Mmap::map(&file)? };",
                    "+ let index = VectorIndex::from_bytes(&map, 1024)?;",
                    "      Ok(Self { index })",
                    " …",
                    "  fn dims(&self) -> usize {",
                    "-     768",
                    "+     1024",
                    "  }",
                ],
            ),
            DiffFile::sample("src/embed/cache.rs", &["- cache: HashMap<u64, Vec<f32>>,", "+ cache: LruCache<u64, Vec<f32>>, // 64 MB"]),
        ];
        Self {
            project: "Orion".into(),
            branch: "claude/funny-hamilton-jb1svh".into(),
            model: "Auto".into(),
            root: "C:\\Projetos\\Orion".into(),
            note_path: "Recursos/Orion/Memória/2026-10-15 - Orion RAM otimização.md".into(),
            note_commit: "main · a3f9c12 · 09:13".into(),
            used_pct: 30,
            used_text: "60 mil de 200 mil tokens".into(),
            changes: vec!["src/memory/index.rs".into(), "src/voice/wake.rs".into(), "src/embed/cache.rs".into()],
            plus: 176,
            minus: 0,
            tree: vec![
                node("orion", 0, true, false),
                node("orion/crates", 1, true, false),
                node("orion/crates/orion-memory", 2, true, false),
                node("orion/crates/orion-memory/index.rs", 3, false, true),
                node("orion/crates/orion-memory/lib.rs", 3, false, false),
                node("orion/crates/orion-voice", 2, true, false),
                node("orion/crates/orion-voice/wake.rs", 3, false, true),
                node("orion/crates/orion-embed", 2, true, false),
                node("orion/crates/orion-embed/cache.rs", 3, false, true),
                node("orion/crates/orion-ai", 2, true, false),
                node("orion/crates/orion-ui", 2, true, false),
                node("orion/Cargo.toml", 1, false, false),
                node("orion/README.md", 1, false, false),
            ],
            diff,
            terminal: vec![
                "PS C:\\Projetos\\Orion> cargo test -p orion-memory".into(),
                "   Compiling orion-memory v0.6.0".into(),
                "    Finished test [unoptimized] in 8.41s".into(),
                "     Running unittests (target\\debug\\deps\\orion_memory)".into(),
                "test index::mmap_abre_sem_copiar ... ok".into(),
                "test cache::lru_respeita_64mb ... ok".into(),
                "test result: ok. 2 passed; 0 failed".into(),
            ],
            github: Some(Github { repo: "antoniossalomao/Orion".into(), ci_ok: true, branch: "main · 1bda05d".into(), pr: "#29 quirky-dijkstra".into() }),
            artifacts: vec![],
            diff_id: "previa".into(),
        }
    }

    /// Resposta do núcleo a `contexto {conv}`. Campo ausente fica vazio: o painel nunca mostra o exemplo
    /// como se fosse a conversa real (o exemplo é só das cenas de prévia).
    pub fn from_json(v: &Value) -> Self {
        let mut d = Self::default();
        if !v.is_object() {
            return d;
        }
        let s = |k: &str, slot: &mut String| {
            if let Some(x) = v[k].as_str() {
                *slot = x.to_string();
            }
        };
        s("project", &mut d.project);
        s("branch", &mut d.branch);
        s("root", &mut d.root);
        s("model", &mut d.model);
        s("note_path", &mut d.note_path);
        s("note_commit", &mut d.note_commit);
        s("used_text", &mut d.used_text);
        s("diff_id", &mut d.diff_id);
        if let Some(p) = v["used_pct"].as_u64() {
            d.used_pct = p.min(100) as u32;
        }
        if let Some(a) = v["changes"].as_array() {
            d.changes = a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        }
        if let Some(a) = v["terminal"].as_array() {
            d.terminal = a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        }
        if let Some(a) = v["artifacts"].as_array() {
            d.artifacts = a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        }
        if let Some(a) = v["diff"].as_array() {
            d.diff = a
                .iter()
                .map(|f| {
                    let blocks: Vec<DiffBlock> = f["blocks"]
                        .as_array()
                        .map(|b| b.iter().map(|x| DiffBlock { cut: x["cut"].as_bool().unwrap_or(false), ..block(diff_lines(&strs(&x["lines"]))) }).collect())
                        .unwrap_or_default();
                    DiffFile {
                        path: f["file"].as_str().unwrap_or("").into(),
                        lines: diff_lines(&strs(&f["lines"])),
                        partial: f["partial"].as_bool().unwrap_or(false) && blocks.len() > 1 && blocks.iter().all(|b| !b.cut),
                        blocks,
                        base: f["base"].as_str().unwrap_or("").into(),
                    }
                })
                .collect();
            let (p, m) = diff_totals(&d.diff);
            d.plus = p;
            d.minus = m;
        }
        if let Some(a) = v["tree"].as_array() {
            d.tree = a.iter().filter_map(TreeNode::from_json).collect();
        }
        match v.get("github") {
            Some(g) if g.is_object() => {
                d.github = Some(Github { repo: g["repo"].as_str().unwrap_or("").into(), ci_ok: g["ci"].as_str() == Some("ok"), branch: g["branch"].as_str().unwrap_or("").into(), pr: g["pr"].as_str().unwrap_or("").into() })
            }
            Some(Value::Null) => d.github = None,
            _ => {}
        }
        d
    }
}

// ---------- modelo e esforço ----------

/// Grupos do menu de modelo: nome do provedor e modelos (assinatura, pela CLI oficial).
pub const MODEL_GROUPS: [(&str, [&str; 4]); 3] = [
    ("Claude", ["Fable 5.2", "Opus 5.5", "Sonnet 5.5", "Haiku 5.5"]),
    ("Codex", ["GPT-6.2 Astra", "GPT-6.2 Sol", "GPT-6.1 Terra", "GPT-6 Luna"]),
    ("Antigravity", ["Neon", "Carbon", "Hydrogen", ""]),
];

pub const EFFORTS: [(&str, &str); 3] = [("Baixo", "Low"), ("Médio", "Medium"), ("Alto", "High")];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inline_reconhece_negrito_codigo_e_link() {
        assert_eq!(inline("a **b** `c` [[D]]"), vec![Inline::Text("a ".into()), Inline::Bold("b".into()), Inline::Text(" ".into()), Inline::Code("c".into()), Inline::Text(" ".into()), Inline::Link("D".into())]);
        assert_eq!(inline("sem **fim"), vec![Inline::Text("sem **fim".into())]);
        assert_eq!(inline("vazio **** ok"), vec![Inline::Text("vazio **** ok".into())]);
        assert_eq!(inline("ação · [[Nó]]"), vec![Inline::Text("ação · ".into()), Inline::Link("Nó".into())]);
    }

    #[test]
    fn markdown_em_blocos() {
        let b = parse_md(&Note::sample("").text);
        assert!(matches!(&b[0], Block::Front(f) if f.contains("type: conversa") && !f.contains("---")));
        assert!(matches!(&b[1], Block::Heading(1, _)));
        assert!(matches!(&b[2], Block::Quote(_)));
        assert!(matches!(&b[3], Block::Heading(2, _)));
        assert!(matches!(&b[4], Block::Para(_)));
        assert_eq!(b.iter().filter(|x| matches!(x, Block::Item(_))).count(), 3);
        assert!(matches!(b.last(), Some(Block::Para(p)) if p.contains(&Inline::Code("mmap".into())) && p.contains(&Inline::Bold("64 MB".into()))));
    }

    #[test]
    fn front_matter_sem_fechamento_vira_texto() {
        let b = parse_md("---\nnada\n");
        assert!(!b.iter().any(|x| matches!(x, Block::Front(_))));
    }

    #[test]
    fn titulo_da_nota_e_alteracao() {
        let mut n = Note::new("Recursos/x/2026 - A.md", "a");
        assert_eq!(n.title(), "2026 - A");
        assert!(!n.dirty());
        n.text.push('b');
        assert!(n.dirty());
        // sem texto do núcleo, abre vazia no caminho pedido e sem nada para salvar
        let vazia = Note::from_json(&Value::Null, "p/q.md");
        assert_eq!(vazia.path, "p/q.md");
        assert!(vazia.text.is_empty() && !vazia.dirty());
        assert_eq!(Note::from_json(&json!({"path":"a.md","text":"oi"}), "p").text, "oi");
    }

    #[test]
    fn conflito_comeca_com_o_texto_do_vault_e_escolhe_lado() {
        let mut c = Conflict::sample();
        assert_eq!(c.fin, c.vault);
        c.use_orion();
        assert_eq!(c.fin, c.orion);
        c.use_vault();
        assert_eq!(c.fin, c.vault);
        assert_eq!(c.name(), "x.md");
        assert!(Conflict::from_json(&json!({})).is_none());
        assert!(Conflict::from_json(&json!({"path":""})).is_none());
        assert_eq!(Conflict::from_json(&json!({"path":"a/b.md","vault":"v","orion":"o"})).unwrap().fin, "v");
    }

    #[test]
    fn arvore_so_mostra_o_que_esta_em_pasta_aberta() {
        let d = CtxData::sample();
        let mut open: HashSet<String> = d.tree.iter().filter(|n| n.dir).map(|n| n.path.clone()).collect();
        assert_eq!(visible_nodes(&d.tree, &open).len(), d.tree.len());
        toggle_dir(&mut open, "orion/crates/orion-memory");
        let v: Vec<_> = visible_nodes(&d.tree, &open).iter().map(|n| n.path.as_str()).collect();
        assert!(v.contains(&"orion/crates/orion-memory"), "a própria pasta continua à vista");
        assert!(!v.contains(&"orion/crates/orion-memory/index.rs"));
        assert!(v.contains(&"orion/crates/orion-voice/wake.rs"));
        // fechar a pasta de cima fecha as de dentro: reabrir mostra só um nível
        toggle_dir(&mut open, "orion/crates");
        assert!(!open.contains("orion/crates/orion-voice"));
        toggle_dir(&mut open, "orion/crates");
        let v: Vec<_> = visible_nodes(&d.tree, &open).iter().map(|n| n.path.as_str()).collect();
        assert!(v.contains(&"orion/crates/orion-voice") && !v.contains(&"orion/crates/orion-voice/wake.rs"));
        // pasta de nome parecido não abre a outra
        let so_v: HashSet<String> = ["orion".into(), "orion/crates".into(), "orion/crates/orion-v".into()].into();
        assert!(!visible_nodes(&d.tree, &so_v).iter().any(|n| n.path.ends_with("wake.rs")));
    }

    #[test]
    fn arvore_do_nucleo() {
        let t = FileTree::from_json(&json!({"nodes":[{"path":"src","dir":true},{"path":"src/a.rs","modified":true,"hit":true},{"path":""},{"path":"target","dir":true,"ignored":true}],"truncated":true,"gitignore":true}));
        assert_eq!(t.nodes.len(), 3, "nó sem caminho é descartado");
        assert_eq!(t.nodes[1].depth, 1);
        assert!(t.nodes[1].modified && t.nodes[1].hit && !t.nodes[1].dir);
        assert!(t.nodes[2].ignored);
        assert!(t.truncated && t.gitignore && !t.no_project);
        assert_eq!(FileTree::from_json(&Value::Null), FileTree::default());
    }

    #[test]
    fn diff_conta_e_classifica() {
        let d = CtxData::sample();
        assert_eq!(d.diff[0].lines[1].0, DiffKind::Del);
        assert_eq!(d.diff[0].lines[3].0, DiffKind::Add);
        assert_eq!(diff_totals(&d.diff), (5, 4));
        assert_eq!(d.diff[0].blocks.len(), 2);
        assert!(d.diff[0].partial && !d.diff[1].partial);
    }

    #[test]
    fn contexto_do_nucleo_nunca_mistura_o_exemplo() {
        let d = CtxData::from_json(&json!({"branch":"main","used_pct":250,"diff":[{"file":"a.rs","lines":["+ x","- y","  z"]}],"github":null}));
        assert_eq!(d.branch, "main");
        assert_eq!(d.used_pct, 100);
        assert_eq!((d.plus, d.minus), (1, 1));
        assert!(d.github.is_none());
        assert_eq!(d.project, "", "campo ausente fica vazio");
        // o servidor não manda `github`: não pode aparecer o repositório de exemplo
        assert!(CtxData::from_json(&json!({"project":"Orion"})).github.is_none());
        assert_eq!(CtxData::from_json(&Value::Null), CtxData::default());
    }

    #[test]
    fn abas_vem_do_nome_da_cena() {
        assert_eq!(Tab::from_scene("ctx-diff"), Some(Tab::Diff));
        assert_eq!(Tab::from_scene("chat"), None);
        assert_eq!(Tab::from_scene("ctx-github"), Some(Tab::Github));
        assert_eq!(TABS.len(), 6);
    }
}
