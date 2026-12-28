//! F04.26: conferência de sintaxe do código que o Orion grava.
//!
//! `escrever_arquivo` chama [`erro_de_sintaxe`] depois de gravar. Quando há erro, o aviso volta ao modelo e o
//! laço do agente ([`Pendencias`]) não deixa o turno terminar sem uma nova tentativa de corrigir, até
//! [`MAX_CORRECOES`] vezes. A correção é uma escrita como outra qualquer: passa pela política, vira recibo com
//! desfazer e aparece no Diff (REGRAS.md: o modelo propõe, a política decide).
//!
//! A conferência é local e não executa nada do arquivo: JSON, YAML, TOML e XML pelos leitores que o Orion já
//! usa, Rust pelo `syn` e as outras linguagens pelos analisadores do tree-sitter. Formato fora da lista não é
//! conferido, e arquivo que não é texto UTF-8 também não.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Rodadas extras que o agente ganha, por turno, para corrigir arquivos com erro de sintaxe.
pub const MAX_CORRECOES: usize = 2;

/// Erros listados por arquivo; o resto vira uma contagem.
const MAX_ERROS: usize = 3;

/// Acima disto não confere (o mesmo teto de escrita da ferramenta, com folga para o modo 'a').
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Formato {
    Json,
    Yaml,
    Toml,
    Xml,
    Rust,
    Arvore(Gramatica),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gramatica {
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Go,
    Java,
    C,
    Cpp,
    CSharp,
    Bash,
    Css,
}

impl Gramatica {
    fn nome(self) -> &'static str {
        match self {
            Gramatica::Python => "Python",
            Gramatica::JavaScript => "JavaScript",
            Gramatica::TypeScript => "TypeScript",
            Gramatica::Tsx => "TSX",
            Gramatica::Go => "Go",
            Gramatica::Java => "Java",
            Gramatica::C => "C",
            Gramatica::Cpp => "C++",
            Gramatica::CSharp => "C#",
            Gramatica::Bash => "Shell",
            Gramatica::Css => "CSS",
        }
    }

    fn linguagem(self) -> tree_sitter::Language {
        match self {
            Gramatica::Python => tree_sitter_python::LANGUAGE.into(),
            Gramatica::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Gramatica::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Gramatica::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Gramatica::Go => tree_sitter_go::LANGUAGE.into(),
            Gramatica::Java => tree_sitter_java::LANGUAGE.into(),
            Gramatica::C => tree_sitter_c::LANGUAGE.into(),
            Gramatica::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Gramatica::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Gramatica::Bash => tree_sitter_bash::LANGUAGE.into(),
            Gramatica::Css => tree_sitter_css::LANGUAGE.into(),
        }
    }
}

fn formato(path: &Path) -> Option<Formato> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    Some(match ext.as_str() {
        "json" => Formato::Json,
        "yaml" | "yml" => Formato::Yaml,
        "toml" => Formato::Toml,
        "xml" | "csproj" | "xaml" | "svg" | "plist" => Formato::Xml,
        "rs" => Formato::Rust,
        "py" | "pyw" => Formato::Arvore(Gramatica::Python),
        "js" | "mjs" | "cjs" | "jsx" => Formato::Arvore(Gramatica::JavaScript),
        "ts" | "mts" | "cts" => Formato::Arvore(Gramatica::TypeScript),
        "tsx" => Formato::Arvore(Gramatica::Tsx),
        "go" => Formato::Arvore(Gramatica::Go),
        "java" => Formato::Arvore(Gramatica::Java),
        "c" => Formato::Arvore(Gramatica::C),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Formato::Arvore(Gramatica::Cpp),
        "cs" => Formato::Arvore(Gramatica::CSharp),
        "sh" | "bash" => Formato::Arvore(Gramatica::Bash),
        "css" => Formato::Arvore(Gramatica::Css),
        _ => return None,
    })
}

/// Se o formato do arquivo é conferido. Os outros nem são lidos de volta.
pub fn confere(path: &Path) -> bool {
    formato(path).is_some()
}

/// Erro de sintaxe do texto, com linha e coluna quando o formato informa; `None` se está válido ou se o
/// formato não é conferido.
pub fn erro_de_sintaxe(path: &Path, texto: &str) -> Option<String> {
    if texto.len() > MAX_BYTES {
        return None;
    }
    match formato(path)? {
        Formato::Json => serde_json::from_str::<Value>(texto).err().map(|e| format!("JSON inválido: {e}")),
        Formato::Yaml => {
            use serde::Deserialize;
            // vários documentos separados por `---` são válidos
            for doc in serde_yaml::Deserializer::from_str(texto) {
                if let Err(e) = serde_yaml::Value::deserialize(doc) {
                    return Some(format!("YAML inválido: {e}"));
                }
            }
            None
        }
        Formato::Toml => toml::from_str::<toml::Table>(texto).err().map(|e| format!("TOML inválido: {e}")),
        Formato::Xml => erro_xml(texto),
        Formato::Rust => syn::parse_file(texto).err().map(|e| {
            let p = e.span().start();
            format!("Rust inválido: {e} (linha {}, coluna {})", p.line, p.column + 1)
        }),
        Formato::Arvore(g) => erro_arvore(g, texto),
    }
}

fn erro_xml(texto: &str) -> Option<String> {
    let mut leitor = quick_xml::Reader::from_str(texto);
    leitor.config_mut().check_end_names = true;
    let mut abertas = 0usize;
    loop {
        match leitor.read_event() {
            Ok(quick_xml::events::Event::Start(_)) => abertas += 1,
            Ok(quick_xml::events::Event::End(_)) => abertas = abertas.saturating_sub(1),
            Ok(quick_xml::events::Event::Eof) => {
                return (abertas > 0).then(|| format!("XML inválido: {abertas} elemento(s) sem fechamento no fim do arquivo"));
            }
            Ok(_) => {}
            Err(e) => {
                let (linha, coluna) = linha_coluna(texto, leitor.error_position() as usize);
                return Some(format!("XML inválido: {e} (linha {linha}, coluna {coluna})"));
            }
        }
    }
}

fn linha_coluna(texto: &str, byte: usize) -> (usize, usize) {
    let antes = &texto.as_bytes()[..byte.min(texto.len())];
    let linha = antes.iter().filter(|b| **b == b'\n').count() + 1;
    let inicio = antes.iter().rposition(|b| *b == b'\n').map(|i| i + 1).unwrap_or(0);
    let coluna = String::from_utf8_lossy(&antes[inicio..]).chars().count() + 1;
    (linha, coluna)
}

fn erro_arvore(g: Gramatica, texto: &str) -> Option<String> {
    let mut analisador = tree_sitter::Parser::new();
    analisador.set_language(&g.linguagem()).ok()?;
    let arvore = analisador.parse(texto, None)?;
    let raiz = arvore.root_node();
    if !raiz.has_error() {
        return None;
    }
    let mut achados: Vec<String> = vec![];
    let mut total = 0usize;
    let mut cursor = raiz.walk();
    // percorre em profundidade e só desce em nó que tem erro dentro
    'fora: loop {
        let no = cursor.node();
        let erro = no.is_error() || no.is_missing();
        if erro {
            total += 1;
            if achados.len() < MAX_ERROS {
                achados.push(descrever(&no, texto));
            }
        }
        if !erro && no.has_error() && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'fora;
            }
            if !cursor.goto_parent() {
                break 'fora;
            }
        }
    }
    if achados.is_empty() {
        achados.push("erro de sintaxe".into());
        total = 1;
    }
    let mut msg = format!("{} inválido: {}", g.nome(), achados.join("; "));
    if total > achados.len() {
        msg.push_str(&format!(" (e mais {} erro(s))", total - achados.len()));
    }
    Some(msg)
}

fn descrever(no: &tree_sitter::Node, texto: &str) -> String {
    let p = no.start_position();
    let linha = p.row + 1;
    let inicio = texto.lines().nth(p.row).unwrap_or("");
    let coluna = inicio.get(..p.column.min(inicio.len())).map(|s| s.chars().count()).unwrap_or(p.column) + 1;
    if no.is_missing() {
        return format!("falta `{}` na linha {linha}, coluna {coluna}", no.kind());
    }
    let trecho: String = inicio.trim().chars().take(60).collect();
    let fim = no.end_position().row + 1;
    let onde = if fim > linha { format!("entre a linha {linha} (coluna {coluna}) e a linha {fim}") } else { format!("na linha {linha}, coluna {coluna}") };
    if trecho.is_empty() {
        format!("trecho inválido {onde}")
    } else {
        format!("trecho inválido {onde}, a partir de `{trecho}`")
    }
}

/// Se a conferência do formato é exata (o leitor de referência do formato) ou aproximada (tree-sitter, que às
/// vezes recusa sintaxe muito nova, macros de pré-processador ou extensões de shell).
pub fn exata(path: &Path) -> bool {
    matches!(formato(path), Some(Formato::Json | Formato::Yaml | Formato::Toml | Formato::Xml | Formato::Rust))
}

#[derive(Debug)]
struct Pendente {
    erro: String,
    pedidos: usize,
    /// regravado com erro depois do último pedido de correção (ou nunca pedido)
    novo: bool,
}

/// Arquivos gravados neste turno que ainda estão com erro de sintaxe. O laço do agente anota cada resultado
/// de `escrever_arquivo` e, quando o modelo quer encerrar com algo pendente, ganha uma rodada para corrigir.
/// Cada arquivo recebe no máximo [`MAX_CORRECOES`] pedidos, e só volta a ser pedido se o modelo regravou o
/// arquivo depois do pedido anterior: se ele achou que o aviso era engano e não regravou, o turno termina.
#[derive(Debug, Default)]
pub struct Pendencias {
    arquivos: BTreeMap<String, Pendente>,
}

impl Pendencias {
    /// Anota o resultado de uma chamada de ferramenta. Só `escrever_arquivo` que gravou de fato conta.
    pub fn anotar(&mut self, ferramenta: &str, resultado: &str) {
        if ferramenta != "escrever_arquivo" {
            return;
        }
        // o resultado pode chegar com aviso antes ou moldura em volta: vale o objeto JSON dentro dele
        let corpo = match (resultado.find('{'), resultado.rfind('}')) {
            (Some(a), Some(b)) if a < b => &resultado[a..=b],
            _ => return,
        };
        let Ok(v) = serde_json::from_str::<Value>(corpo) else { return };
        let Some(path) = v["path"].as_str() else { return };
        if v["ok"] != Value::Bool(true) {
            return;
        }
        match v["aviso_sintaxe"].as_str() {
            Some(erro) => {
                let p = self.arquivos.entry(path.to_string()).or_insert(Pendente { erro: String::new(), pedidos: 0, novo: true });
                p.erro = erro.to_string();
                p.novo = true;
            }
            None => {
                self.arquivos.remove(path);
            }
        }
    }

    pub fn vazia(&self) -> bool {
        self.arquivos.is_empty()
    }

    /// Arquivos que terminam o turno ainda com erro.
    pub fn arquivos(&self) -> Vec<String> {
        self.arquivos.keys().cloned().collect()
    }

    /// Pedido de correção para mais uma rodada, ou `None` quando nada pede correção agora.
    pub fn pedido_de_correcao(&mut self) -> Option<String> {
        let mut linhas = vec![];
        let mut aproximada = false;
        for (path, p) in self.arquivos.iter_mut().filter(|(_, p)| p.novo && p.pedidos < MAX_CORRECOES) {
            p.pedidos += 1;
            p.novo = false;
            aproximada |= !exata(Path::new(path));
            linhas.push(format!("- {path} (tentativa {}/{MAX_CORRECOES}): {}", p.pedidos, p.erro));
        }
        if linhas.is_empty() {
            return None;
        }
        let mut pedido = format!(
            "[Orion, correção automática] Estes arquivos que você gravou têm erro de sintaxe:\n{}\n\
             Corrija cada um gravando o arquivo inteiro de novo com escrever_arquivo (modo 'w'), sem mudar o que o \
             pedido não pediu. Depois diga em uma linha o que corrigiu.",
            linhas.join("\n")
        );
        if aproximada {
            pedido.push_str(
                " A conferência de Python, JavaScript, TypeScript, Go, Java, C, C++, C#, Shell e CSS é aproximada: se o \
                 código está certo e o aviso é engano (sintaxe nova, macro de pré-processador, extensão do shell), não \
                 regrave e diga isso em uma linha.",
            );
        }
        Some(pedido)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn erro(nome: &str, texto: &str) -> Option<String> {
        erro_de_sintaxe(&PathBuf::from(nome), texto)
    }

    #[test]
    fn codigo_valido_passa_em_todas_as_linguagens() {
        let casos = [
            ("a.py", "def soma(a, b):\n    return a + b\n\nprint(soma(1, 2))\n"),
            ("a.js", "const r = /a\\/b/g;\nfunction f(x) { return `v=${x}`; }\nexport default f;\n"),
            ("a.jsx", "export const A = () => <div className=\"x\">{1}</div>;\n"),
            ("a.ts", "interface P { n: number }\nexport function f(p: P): number { return p.n as number; }\n"),
            ("a.tsx", "export const A = (p: { n: number }) => <span>{p.n}</span>;\n"),
            ("a.go", "package main\n\nimport \"fmt\"\n\nfunc main() { fmt.Println(\"oi\") }\n"),
            ("A.java", "public class A { public static void main(String[] a) { System.out.println(1); } }\n"),
            ("a.c", "#include <stdio.h>\nint main(void) { printf(\"%d\\n\", 1); return 0; }\n"),
            ("a.cpp", "#include <vector>\ntemplate <typename T> T id(T x) { return x; }\nint main() { std::vector<int> v{1}; return id(v[0]); }\n"),
            ("a.cs", "using System;\nclass A { static void Main() { var s = @\"c:\\x\"; Console.WriteLine($\"{s}\"); } }\n"),
            ("a.sh", "#!/bin/sh\nfor f in *.txt; do\n  echo \"$f\"\ndone\n"),
            ("a.css", "body { color: red; }\n@media (max-width: 600px) { .a { margin: 0 } }\n"),
            ("a.rs", "fn main() {\n    let s = r#\"x\"#;\n    println!(\"{s}\");\n}\n"),
            ("a.xml", "<?xml version=\"1.0\"?>\n<a><b x=\"1\"/></a>\n"),
            ("a.json", "{\"a\": [1, 2]}"),
            ("a.yaml", "a: 1\n---\nb: 2\n"),
            ("a.toml", "[a]\nb = 1\n"),
        ];
        for (nome, texto) in casos {
            assert_eq!(erro(nome, texto), None, "{nome}");
        }
    }

    #[test]
    fn erro_em_cada_linguagem_vem_com_a_linha() {
        let casos = [
            ("a.py", "def soma(a, b)\n    return a + b\n", "Python inválido"),
            ("a.js", "function f(x) {\n  return x +;\n}\n", "JavaScript inválido"),
            ("a.ts", "function f(x: number {\n  return x;\n}\n", "TypeScript inválido"),
            ("a.go", "package main\n\nfunc main() {\n  x := \n}\n", "Go inválido"),
            ("A.java", "class A { void f() { int x = ; } }\n", "Java inválido"),
            ("a.c", "int main(void) { return 0\n", "C inválido"),
            ("a.cpp", "int main() { int x = (1 + 2; }\n", "C++ inválido"),
            ("a.cs", "class A { void F() { var x = ; } }\n", "C# inválido"),
            ("a.sh", "if [ -f x ]; then\n  echo oi\n", "Shell inválido"),
            ("a.css", "body { color: red;\n", "CSS inválido"),
            ("a.rs", "fn main() {\n    let x = ;\n}\n", "Rust inválido"),
            ("a.xml", "<a><b></a>\n", "XML inválido"),
        ];
        for (nome, texto, prefixo) in casos {
            let e = erro(nome, texto).unwrap_or_else(|| panic!("{nome} deveria ter erro"));
            assert!(e.starts_with(prefixo), "{nome}: {e}");
            assert!(e.contains("linha") || e.contains("fechamento"), "{nome}: {e}");
        }
    }

    #[test]
    fn codigo_cortado_no_meio_e_pego() {
        let e = erro("a.py", "def f():\n    x = [1, 2,\n").unwrap();
        assert!(e.starts_with("Python inválido"), "{e}");
        let e = erro("a.rs", "fn main() {\n    println!(\"oi\");\n").unwrap();
        assert!(e.contains("Rust inválido"), "{e}");
    }

    #[test]
    fn formato_fora_da_lista_nao_e_conferido() {
        assert!(!confere(Path::new("notas.md")));
        assert!(!confere(Path::new("sem_extensao")));
        assert_eq!(erro("notas.md", "{{{ ((("), None);
        assert!(confere(Path::new("A.PY")));
    }

    #[test]
    fn pendencia_sai_quando_o_arquivo_e_regravado_certo() {
        let mut p = Pendencias::default();
        p.anotar("escrever_arquivo", r#"{"ok": true, "path": "/t/a.py", "aviso_sintaxe": "Python inválido: x"}"#);
        p.anotar("ler_arquivo", r#"{"ok": true, "path": "/t/b.py", "aviso_sintaxe": "x"}"#);
        assert_eq!(p.arquivos(), vec!["/t/a.py".to_string()]);
        let pedido = p.pedido_de_correcao().unwrap();
        assert!(pedido.contains("/t/a.py") && pedido.contains("Python inválido: x"), "{pedido}");
        assert!(pedido.contains("aproximada"), "{pedido}");
        p.anotar("escrever_arquivo", r#"{"ok": true, "path": "/t/a.py"}"#);
        assert!(p.vazia());
        assert_eq!(p.pedido_de_correcao(), None);
    }

    #[test]
    fn correcao_automatica_para_depois_do_limite() {
        let mut p = Pendencias::default();
        let ruim = r#"{"ok": true, "path": "/t/a.rs", "aviso_sintaxe": "Rust inválido"}"#;
        p.anotar("escrever_arquivo", ruim);
        for _ in 0..MAX_CORRECOES {
            let pedido = p.pedido_de_correcao().unwrap();
            assert!(!pedido.contains("aproximada"), "{pedido}");
            // o modelo regrava, ainda com erro
            p.anotar("escrever_arquivo", ruim);
        }
        assert_eq!(p.pedido_de_correcao(), None);
        assert!(!p.vazia());
    }

    #[test]
    fn sem_regravar_depois_do_pedido_nao_pede_de_novo() {
        let mut p = Pendencias::default();
        p.anotar("escrever_arquivo", r#"{"ok": true, "path": "/t/a.c", "aviso_sintaxe": "C inválido"}"#);
        assert!(p.pedido_de_correcao().is_some());
        // o modelo achou que era engano do verificador e não regravou
        assert_eq!(p.pedido_de_correcao(), None);
        assert_eq!(p.arquivos(), vec!["/t/a.c".to_string()]);
    }

    #[test]
    fn escrita_recusada_nao_conta_como_correcao() {
        let mut p = Pendencias::default();
        p.anotar("escrever_arquivo", r#"{"ok": true, "path": "/t/a.go", "aviso_sintaxe": "Go inválido"}"#);
        p.anotar("escrever_arquivo", r#"{"erro": "fora das pastas seguras", "path": "/t/a.go"}"#);
        p.anotar("escrever_arquivo", "texto que não é JSON");
        p.anotar("escrever_arquivo", "[AVISO: x]\n{\"ok\": true, \"path\": \"/t/b.go\", \"aviso_sintaxe\": \"Go inválido\"}\n[FIM]");
        assert_eq!(p.arquivos(), vec!["/t/a.go".to_string(), "/t/b.go".to_string()]);
        p.anotar("escrever_arquivo", r#"{"ok": true, "path": "/t/b.go"}"#);
        assert_eq!(p.arquivos(), vec!["/t/a.go".to_string()]);
    }
}
