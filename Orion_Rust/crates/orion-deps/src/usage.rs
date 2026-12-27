//! A função afetada é chamada? Quando o aviso lista funções (`aes_gcm::AesGcm::decrypt_in_place_detached`),
//! o Orion procura chamadas a elas no código de quem depende diretamente do pacote: os crates do workspace
//! e o código dos crates de terceiros que o Cargo já baixou.
//!
//! É busca de texto, sem compilar. Conta como chamada `Tipo::funcao` e `x.funcao(` quando `x` foi declarado
//! com o tipo no mesmo arquivo; `.funcao(` em outro receptor, num arquivo que usa o tipo, fica como
//! "possível" (nome comum como `clear` existe em `Vec` também). Receptor que o arquivo só declara com outro
//! tipo (`let mut input = Vec::with_capacity(n)`, `let v: Vec<f32> = ..`, `vec![..]`) não conta nem como
//! possível. Pode não ver chamada por reexportação ou macro, por isso "não achei" só baixa a prioridade e diz
//! que é verificação de texto; nunca esconde o aviso.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_FILES_PER_CRATE: usize = 3_000;
pub const MAX_FILE: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// Crate que chama.
    pub krate: String,
    /// Caminho relativo à pasta do crate.
    pub file: String,
    pub line: usize,
    pub function: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum Usage {
    /// O aviso não lista funções: vale o pacote inteiro.
    WholePackage,
    /// Achou chamada (qualificada ou num valor declarado com o tipo); as primeiras ocorrências.
    Found { hits: Vec<Hit> },
    /// Achou método com o mesmo nome num arquivo que usa o tipo, sem saber o tipo do receptor.
    Possible { hits: Vec<Hit> },
    /// Procurou no código de todos os dependentes diretos e não achou.
    NotFound { crates: Vec<String> },
    /// Não deu para procurar (sem código-fonte ou sem a pasta do crate).
    Unverified { reason: String },
}

struct Pattern {
    function: String,
    owner: String,
    name: String,
    qualified: Regex,
    /// Chamada de método com esse nome (`.f(`), em qualquer receptor.
    method: Option<Regex>,
}

fn pattern(path: &str) -> Option<Pattern> {
    let segs: Vec<&str> = path.split("::").filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 || !segs.iter().all(|s| s.chars().all(|c| c.is_alphanumeric() || c == '_')) {
        return None;
    }
    let (owner, name) = (segs[segs.len() - 2], segs[segs.len() - 1]);
    let qualified = Regex::new(&format!(r"\b{}\s*::\s*{}\b", regex::escape(owner), regex::escape(name))).ok()?;
    // função solta do crate (`crate::f`) não é método
    let method = (segs.len() >= 3).then(|| Regex::new(&format!(r"\.\s*{}\s*(::\s*<[^>]*>\s*)?\(", regex::escape(name))).ok()).flatten();
    Some(Pattern { function: path.to_string(), owner: owner.to_string(), name: name.to_string(), qualified, method })
}

/// Nomes de variável, parâmetro ou campo declarados com o tipo dono da função no arquivo
/// (`buf: Box<CircularBuffer<..>>`, `let mut buf = CircularBuffer::new()`).
fn typed_receivers(text: &str, owner: &str) -> Vec<String> {
    let o = regex::escape(owner);
    let decl = Regex::new(&format!(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*:\s*[^=;{{}}()]*?\b{o}\b")).expect("regex fixa");
    let bind = Regex::new(&format!(r"\blet\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\b[^=;]*=\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*{o}\b")).expect("regex fixa");
    let mut names: Vec<String> = vec![];
    for re in [&decl, &bind] {
        for c in re.captures_iter(text) {
            let n = c[1].to_string();
            if n != "self" && n != "Self" && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 12 || out.len() >= MAX_FILES_PER_CRATE {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Ok(ft) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().to_string();
        if ft.is_symlink() || name.starts_with('.') || name == "target" {
            continue;
        }
        if ft.is_dir() {
            rust_files(&e.path(), out, depth + 1);
        } else if ft.is_file() && name.ends_with(".rs") && out.len() < MAX_FILES_PER_CRATE {
            out.push(e.path());
        }
    }
}

/// Linhas fora de código de teste: o corpo de `#[cfg(test)] mod … { }` e de `#[test] fn … { }` não entra
/// no executável, então chamada ali não conta. Contagem de chaves simples (ignora as de strings e
/// comentários de linha); na dúvida a linha conta como código vivo.
fn non_test_lines(text: &str) -> Vec<bool> {
    let mut live = Vec::new();
    let mut depth: i64 = 0;
    let mut pending = false;
    let mut skip_from: Option<i64> = None;
    for line in text.lines() {
        let code = line.split("//").next().unwrap_or("");
        let code: String = {
            // tira o conteúdo de strings simples para as chaves delas não contarem
            let mut out = String::new();
            let mut in_str = false;
            let mut prev = ' ';
            for c in code.chars() {
                if c == '"' && prev != '\\' {
                    in_str = !in_str;
                } else if !in_str {
                    out.push(c);
                }
                prev = c;
            }
            out
        };
        let t = code.trim();
        if skip_from.is_none() && (t.starts_with("#[cfg(test)]") || t.starts_with("#[test]") || t.starts_with("#[tokio::test")) {
            pending = true;
        }
        let start = depth;
        for c in code.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
        if pending && skip_from.is_none() && depth > start {
            skip_from = Some(start);
            pending = false;
        }
        live.push(skip_from.is_none());
        if skip_from.is_some_and(|s| depth <= s) {
            skip_from = None;
        }
    }
    live
}

/// Coleções da biblioteca padrão com métodos de nome comum (`clear`, `extend_from_slice`, `truncate`).
/// Só elas contam como "outro tipo": um tipo do próprio crate pode chegar ao tipo do aviso por `Deref`.
const STD_TYPES: &str = r"(?:Vec|VecDeque|String|HashMap|HashSet|BTreeMap|BTreeSet|BinaryHeap)";

/// Variáveis que o arquivo só cria como coleção da biblioteca padrão, numa ligação `let` com o tipo escrito
/// ou com o construtor à vista (`let mut input = Vec::with_capacity(n)`, `let v: Vec<f32> = ..`,
/// `let b = vec![..]`). Quem aparece também em `typed_receivers` fica de fora: na dúvida, a chamada conta.
fn other_receivers(text: &str, owner: &str, typed: &[String]) -> Vec<String> {
    let owner_word = Regex::new(&format!(r"\b{}\b", regex::escape(owner))).expect("regex fixa");
    let bind = Regex::new(r"\blet\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*(?::\s*([^=;]+?))?\s*=\s*([^;]*)").expect("regex fixa");
    let ann_std = Regex::new(&format!(r"^\s*(?:(?:std|alloc)\s*::\s*(?:[a-z_]+\s*::\s*)*)?{STD_TYPES}\s*(?:<|$)")).expect("regex fixa");
    let ctor_std = Regex::new(&format!(r"^\s*(?:vec\s*!|(?:(?:std|alloc)\s*::\s*(?:[a-z_]+\s*::\s*)*)?{STD_TYPES}\s*(?:::\s*<[^>]*>\s*)?::\s*(?:new|with_capacity|from|default)\b)")).expect("regex fixa");
    let mut names: Vec<String> = vec![];
    for c in bind.captures_iter(text) {
        let n = c[1].to_string();
        let other = match c.get(2) {
            Some(ann) => ann_std.is_match(ann.as_str()) && !owner_word.is_match(ann.as_str()),
            None => ctor_std.is_match(&c[3]) && !owner_word.is_match(&c[3]),
        };
        if other && n != "self" && !typed.contains(&n) && !names.contains(&n) {
            names.push(n);
        }
    }
    names
}


/// Procura as funções nos crates dados (`(nome, pasta)`); para cada um, `src/` e o que mais houver de `.rs`
/// fora de `tests/`, `benches/` e `examples/` (que não entram no executável).
pub fn search(functions: &[String], crates: &[(String, Option<PathBuf>)]) -> Usage {
    if functions.is_empty() {
        return Usage::WholePackage;
    }
    let patterns: Vec<Pattern> = functions.iter().filter_map(|f| pattern(f)).collect();
    if patterns.is_empty() {
        return Usage::Unverified { reason: "nomes de função fora do padrão".into() };
    }
    if crates.is_empty() {
        return Usage::Unverified { reason: "nenhum dependente direto conhecido".into() };
    }
    let mut hits = vec![];
    let mut possible = vec![];
    let mut scanned = vec![];
    for (name, dir) in crates {
        let Some(dir) = dir.as_ref().filter(|d| d.is_dir()) else {
            return Usage::Unverified { reason: format!("código de {name} não está neste computador") };
        };
        let mut files = vec![];
        rust_files(dir, &mut files, 0);
        for file in files {
            let rel = file.strip_prefix(dir).unwrap_or(&file);
            let top = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
            if matches!(top.as_str(), "tests" | "benches" | "examples") {
                continue;
            }
            if !std::fs::metadata(&file).is_ok_and(|m| m.len() <= MAX_FILE) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let live = non_test_lines(&text);
            for p in &patterns {
                let owner_here = Regex::new(&format!(r"\b{}\b", regex::escape(&p.owner))).is_ok_and(|r| r.is_match(&text));
                let typed = if owner_here { typed_receivers(&text, &p.owner) } else { vec![] };
                let typed_call = (!typed.is_empty())
                    .then(|| Regex::new(&format!(r"\b(?:{})\s*\.\s*{}\s*(::\s*<[^>]*>\s*)?\(", typed.iter().map(|t| regex::escape(t)).collect::<Vec<_>>().join("|"), regex::escape(&p.name))).ok())
                    .flatten();
                let others = if owner_here { other_receivers(&text, &p.owner, &typed) } else { vec![] };
                let receiver = Regex::new(&format!(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*\.\s*{}\s*(::\s*<[^>]*>\s*)?\(", regex::escape(&p.name))).ok();
                // `.f(` só em receptores que o arquivo declara com outro tipo: não é o método do aviso
                let only_others = |code: &str| {
                    let Some(re) = receiver.as_ref() else { return false };
                    let mut any = false;
                    for c in re.captures_iter(code) {
                        if !others.iter().any(|o| o == &c[1]) {
                            return false;
                        }
                        any = true;
                    }
                    any && p.method.as_ref().is_some_and(|m| m.find_iter(code).count() == re.find_iter(code).count())
                };
                for (n, line) in text.lines().enumerate() {
                    if !live[n] {
                        continue;
                    }
                    let code = line.split("//").next().unwrap_or("");
                    let sure = p.qualified.is_match(code) || typed_call.as_ref().is_some_and(|r| r.is_match(code));
                    let maybe = !sure && owner_here && p.method.as_ref().is_some_and(|m| m.is_match(code)) && !only_others(code);
                    let hit = || Hit { krate: name.clone(), file: rel.to_string_lossy().replace('\\', "/"), line: n + 1, function: p.function.clone() };
                    if sure && hits.len() < 8 {
                        hits.push(hit());
                    } else if maybe && possible.len() < 8 {
                        possible.push(hit());
                    }
                }
            }
        }
        scanned.push(name.clone());
    }
    if !hits.is_empty() {
        Usage::Found { hits }
    } else if !possible.is_empty() {
        Usage::Possible { hits: possible }
    } else {
        Usage::NotFound { crates: scanned }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_chamada_qualificada_e_metodo() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("a.rs"), "use aes_gcm::AesGcm;\nfn x(c: AesGcm) {\n    c.decrypt_in_place_detached(n, a, b, t);\n}\n").unwrap();
        std::fs::write(src.join("b.rs"), "// AesGcm::decrypt_in_place_detached só no comentário\nfn y() {}\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn t() {\n        let s = \"{\";\n        AesGcm::decrypt_in_place_detached();\n    }\n}\nfn z() { AesGcm::decrypt_in_place_detached() }\n").unwrap();
        std::fs::create_dir_all(d.path().join("tests")).unwrap();
        std::fs::write(d.path().join("tests/t.rs"), "AesGcm::decrypt_in_place_detached();").unwrap();
        let u = search(&["aes_gcm::AesGcm::decrypt_in_place_detached".into()], &[("meu".into(), Some(d.path().to_path_buf()))]);
        let Usage::Found { hits } = u else { panic!("{u:?}") };
        // a do módulo de testes fica de fora; a de `z`, depois dele, conta
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!((hits[0].file.as_str(), hits[0].line), ("src/a.rs", 3));
        assert_eq!((hits[1].file.as_str(), hits[1].line), ("src/b.rs", 12));
    }

    #[test]
    fn metodo_sem_o_tipo_no_arquivo_nao_conta() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src")).unwrap();
        std::fs::write(d.path().join("src/lib.rs"), "fn z(o: Outro) { o.decrypt_in_place_detached(); }\n").unwrap();
        let u = search(&["aes_gcm::AesGcm::decrypt_in_place_detached".into()], &[("meu".into(), Some(d.path().to_path_buf()))]);
        assert_eq!(u, Usage::NotFound { crates: vec!["meu".into()] });
    }

    #[test]
    fn receptor_de_outro_tipo_e_so_possivel() {
        // o caso real do oww-rs: `Vec::extend_from_slice` num arquivo que também usa CircularBuffer
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src")).unwrap();
        let code = "use circular_buffer::CircularBuffer;\nstruct S { pub feature_buffer: Box<CircularBuffer<4, f32>> }\nfn f(s: &mut S, data: &[f32]) {\n    let mut input = Vec::new();\n    input.extend_from_slice(data);\n}\n";
        std::fs::write(d.path().join("src/lib.rs"), code).unwrap();
        let alvo = ["circular_buffer::CircularBuffer::extend_from_slice".to_string()];
        let crates = [("oww".to_string(), Some(d.path().to_path_buf()))];
        // `input` é um Vec criado à vista: não conta nem como possível
        assert_eq!(search(&alvo, &crates), Usage::NotFound { crates: vec!["oww".into()] });
        // receptor sem tipo conhecido no arquivo continua possível
        std::fs::write(d.path().join("src/lib.rs"), format!("{code}fn k(b: &mut Buf) {{ b.extend_from_slice(&[1.0]); }}\n")).unwrap();
        assert!(matches!(search(&alvo, &crates), Usage::Possible { .. }));
        std::fs::write(d.path().join("src/lib.rs"), format!("{code}fn g(s: &mut S) {{ s.feature_buffer.extend_from_slice(&[1.0]); }}\nfn h() {{ let mut ring = CircularBuffer::<4, u8>::boxed(); ring.clear(); }}\n")).unwrap();
        let Usage::Found { hits } = search(&alvo, &crates) else { panic!() };
        assert_eq!(hits[0].line, 7);
        let Usage::Found { hits } = search(&["circular_buffer::CircularBuffer::clear".to_string()], &crates) else { panic!() };
        assert_eq!(hits[0].line, 8);
    }

    #[test]
    fn sem_funcoes_ou_sem_codigo() {
        assert_eq!(search(&[], &[]), Usage::WholePackage);
        let u = search(&["a::b::c".into()], &[("x".into(), None)]);
        assert!(matches!(u, Usage::Unverified { .. }));
    }
}
