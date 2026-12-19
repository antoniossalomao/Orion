//! As regras que decidem se uma mudança gerada pode virar PR. Tudo aqui é função pura sobre o diff e o
//! conteúdo dos arquivos, sem Git, sem cargo e sem modelo, para que cada regra tenha teste.
//!
//! A ordem de importância é: lugar (núcleo imutável e guardas nunca), forma (binário, link, renomeação),
//! separação teste/correção, conteúdo (o código gerado roda nos testes do seu PC) e tamanho.

use super::diff::{ArquivoDiff, Tipo};
use super::fonte::{self, FnTeste};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Pasta do workspace Cargo dentro do repositório.
pub const RAIZ_CARGO: &str = "Orion_Rust";
pub const MAX_ARQUIVOS: usize = 6;
pub const MAX_CRATES: usize = 2;
pub const MAX_LINHAS_TESTE: usize = 150;
pub const MAX_TESTES_NOVOS: usize = 3;
/// Prefixo das medições de performance.
pub const PREFIXO_MEDIDA: &str = "medida_";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Categoria {
    Codigo,
    Ferramentas,
    FrontEnd,
    Seguranca,
    Performance,
    Limpeza,
    Frameworks,
    Backend,
    Inteligencia,
}

pub const CATEGORIAS: [Categoria; 9] =
    [Categoria::Codigo, Categoria::Ferramentas, Categoria::FrontEnd, Categoria::Seguranca, Categoria::Performance, Categoria::Limpeza, Categoria::Frameworks, Categoria::Backend, Categoria::Inteligencia];

impl Categoria {
    pub fn chave(self) -> &'static str {
        match self {
            Categoria::Codigo => "codigo",
            Categoria::Ferramentas => "ferramentas",
            Categoria::FrontEnd => "front_end",
            Categoria::Seguranca => "seguranca",
            Categoria::Performance => "performance",
            Categoria::Limpeza => "limpeza",
            Categoria::Frameworks => "frameworks",
            Categoria::Backend => "backend",
            Categoria::Inteligencia => "inteligencia",
        }
    }

    /// Nome para a tela e para o título do PR, em caixa normal.
    pub fn rotulo(self) -> &'static str {
        match self {
            Categoria::Codigo => "código",
            Categoria::Ferramentas => "ferramentas",
            Categoria::FrontEnd => "front end",
            Categoria::Seguranca => "segurança",
            Categoria::Performance => "performance",
            Categoria::Limpeza => "limpeza",
            Categoria::Frameworks => "frameworks",
            Categoria::Backend => "backend",
            Categoria::Inteligencia => "inteligência",
        }
    }

    /// Aceita a chave e o rótulo, com ou sem acento.
    pub fn de(texto: &str) -> Option<Categoria> {
        let t: String = texto.trim().to_lowercase().replace(['-', ' '], "_");
        let t = t.replace('ó', "o").replace('ç', "c").replace('ê', "e").replace('ã', "a");
        CATEGORIAS.into_iter().find(|c| c.chave() == t || (t == "frontend" && *c == Categoria::FrontEnd))
    }

    pub fn politica(self) -> Politica {
        let p = |prova, max_linhas| Politica { prova, max_linhas, manifesto: false, exclusao: false, assets: false };
        match self {
            Categoria::Codigo | Categoria::Seguranca => p(Prova::TesteNovo, 80),
            Categoria::Backend | Categoria::Inteligencia => p(Prova::TesteNovo, 120),
            Categoria::Ferramentas => p(Prova::TesteNovo, 250),
            Categoria::Performance => p(Prova::Medicao, 120),
            Categoria::Limpeza => Politica { exclusao: true, ..p(Prova::Preservacao, 300) },
            Categoria::Frameworks => Politica { manifesto: true, ..p(Prova::Workspace, 120) },
            Categoria::FrontEnd => Politica { assets: true, ..p(Prova::Prints, 150) },
        }
    }
}

/// O que prova que a mudança está certa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prova {
    /// Teste novo que falha antes e passa depois.
    TesteNovo,
    /// Medição que melhora sem sobreposição.
    Medicao,
    /// Os mesmos testes passam antes e depois.
    Preservacao,
    /// Build, clippy e testes do workspace inteiro.
    Workspace,
    /// Testes dos crates tocados e prints antes e depois.
    Prints,
}

impl Prova {
    /// Tem etapa de teste separada antes da correção.
    pub fn em_duas_etapas(self) -> bool {
        matches!(self, Prova::TesteNovo | Prova::Medicao)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Politica {
    pub prova: Prova,
    /// Linhas mudadas (mais + menos) na correção, sem contar o `Cargo.lock`.
    pub max_linhas: usize,
    /// Pode mexer em `Cargo.toml` e `Cargo.lock`.
    pub manifesto: bool,
    /// Pode apagar arquivo.
    pub exclusao: bool,
    /// Pode mexer em CSS, JS e HTML dos assets dos crates.
    pub assets: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// Só o teste (ou a medição).
    Teste,
    /// A correção, sem tocar em teste.
    Correcao,
}

/// Lugares que nenhuma categoria toca. O núcleo imutável vem do REGRAS.md; as guardas são o código que
/// protege login, segredos, rede e a própria automelhoria: mudança nelas é sempre feita por você.
const PROIBIDOS_EXATOS: &[(&str, &str)] = &[
    ("docs/REGRAS.md", "núcleo imutável"),
    ("Orion_Rust/crates/orion-core/src/persona.rs", "núcleo imutável"),
    ("Orion_Rust/crates/orion-core/src/auth.rs", "guarda de login"),
    ("Orion_Rust/crates/orion-core/src/two_factor.rs", "guarda de login"),
    ("Orion_Rust/crates/orion-core/src/dbkey.rs", "guarda de segredo"),
    ("Orion_Rust/crates/orion-core/src/tool_permissions.rs", "guarda de permissão"),
    ("Orion_Rust/crates/orion-core/src/commit_review.rs", "guarda de segredo"),
    ("Orion_Rust/crates/orion-core/src/vault_guard.rs", "guarda de segredo"),
    ("Orion_Rust/crates/orion-ai/src/netguard.rs", "guarda de rede"),
    ("Orion_Rust/crates/orion-ai/src/secrets.rs", "guarda de segredo"),
    ("Orion_Rust/crates/orion-core/tests/automelhoria_pr.rs", "a própria automelhoria"),
    ("Orion_Rust/deny.toml", "configuração do projeto"),
    ("Orion_Rust/clippy.toml", "configuração do projeto"),
    ("Orion_Rust/rust-toolchain.toml", "configuração do projeto"),
];
const PROIBIDOS_PREFIXOS: &[(&str, &str)] = &[
    ("Orion_Rust/crates/orion-policy/", "núcleo imutável"),
    ("Orion_Rust/crates/orion-core/src/automelhoria_pr/", "a própria automelhoria"),
    ("Orion_Rust/.cargo/", "configuração do projeto"),
    (".github/", "CI"),
    ("scripts/", "scripts"),
    ("tools/", "scripts"),
];

/// Motivo pelo qual o caminho nunca entra num PR automático.
pub fn caminho_proibido(p: &str) -> Option<&'static str> {
    if let Some((_, m)) = PROIBIDOS_EXATOS.iter().find(|(x, _)| *x == p) {
        return Some(m);
    }
    if let Some((_, m)) = PROIBIDOS_PREFIXOS.iter().find(|(x, _)| p.starts_with(x)) {
        return Some(m);
    }
    if p.rsplit('/').next() == Some("build.rs") {
        return Some("script de build");
    }
    if !p.starts_with(&format!("{RAIZ_CARGO}/")) {
        return Some("fora do código Rust");
    }
    None
}

/// `Orion_Rust/crates/<c>/…` → `<c>`.
pub fn crate_do_caminho(p: &str) -> Option<String> {
    let r = p.strip_prefix(&format!("{RAIZ_CARGO}/crates/"))?;
    let (c, resto) = r.split_once('/')?;
    (!c.is_empty() && !resto.is_empty()).then(|| c.to_string())
}

fn eh_manifesto(p: &str) -> bool {
    p == format!("{RAIZ_CARGO}/Cargo.lock") || p.rsplit('/').next() == Some("Cargo.toml")
}

fn eh_asset(p: &str) -> bool {
    crate_do_caminho(p).is_some() && p.split('/').nth(3) == Some("assets") && [".css", ".js", ".html", ".svg"].iter().any(|e| p.ends_with(e))
}

static UNSAFE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bunsafe\b").unwrap());

/// Trechos que não entram em código gerado. O código gerado roda nos testes do seu PC antes de você
/// ver o PR; por isso processo, rede, apagar arquivo e código nativo ficam de fora em qualquer etapa.
const PROIBIDO_EM_RUST: &[(&str, &str)] = &[
    ("#[allow(", "silencia aviso"),
    ("#![allow(", "silencia aviso"),
    ("#[expect(", "silencia aviso"),
    ("dbg!(", "sobra de depuração"),
    ("todo!(", "código incompleto"),
    ("unimplemented!(", "código incompleto"),
    ("std::process", "roda processo"),
    ("Command::new", "roda processo"),
    ("std::net", "abre rede"),
    ("TcpStream", "abre rede"),
    ("UdpSocket", "abre rede"),
    ("reqwest", "abre rede"),
    ("remove_file", "apaga arquivo"),
    ("remove_dir", "apaga arquivo"),
    ("set_permissions", "muda permissão"),
    ("env::set_var", "muda o ambiente"),
    ("env::remove_var", "muda o ambiente"),
    ("include_bytes!", "embute arquivo"),
    ("include_str!", "embute arquivo"),
    ("extern \"", "código nativo"),
    ("#[link", "código nativo"),
    ("#[no_mangle", "código nativo"),
    ("asm!(", "código nativo"),
    ("libc::", "código nativo"),
    ("transmute", "código nativo"),
    ("windows::Win32", "código nativo"),
];

const PROIBIDO_EM_ASSET: &[(&str, &str)] =
    &[("http://", "recurso de fora"), ("https://", "recurso de fora"), ("eval(", "código dinâmico"), ("new Function(", "código dinâmico"), ("<script", "script novo"), ("@import", "recurso de fora")];

fn conteudo_proibido(caminho: &str, linha: &str, etapa: Etapa, cat: Categoria) -> Option<&'static str> {
    if eh_asset(caminho) {
        return PROIBIDO_EM_ASSET.iter().find(|(t, _)| linha.contains(t)).map(|(_, m)| *m);
    }
    if !caminho.ends_with(".rs") {
        return None;
    }
    if UNSAFE.is_match(linha) {
        return Some("unsafe");
    }
    if let Some((_, m)) = PROIBIDO_EM_RUST.iter().find(|(t, _)| linha.contains(t)) {
        return Some(m);
    }
    if linha.contains("#[ignore") && !(etapa == Etapa::Teste && cat.politica().prova == Prova::Medicao) {
        return Some("teste ignorado");
    }
    if etapa == Etapa::Correcao && ["#[test]", "#[tokio::test", "#[cfg(test)]"].iter().any(|t| linha.contains(t)) {
        return Some("teste na etapa da correção");
    }
    None
}

/// Nome de dependência numa linha de `Cargo.toml` (`nome = …` ou `nome.workspace = true`).
fn dependencia(linha: &str) -> Option<String> {
    let l = linha.trim();
    if l.is_empty() || l.starts_with('#') || l.starts_with('[') {
        return None;
    }
    let (k, v) = l.split_once('=')?;
    let nome = k.trim().split('.').next()?.trim().trim_matches('"');
    let v = v.trim();
    let valido = nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && !nome.is_empty();
    (valido && (v.starts_with('"') || v.starts_with('{') || v == "true")).then(|| nome.to_string())
}

/// Conteúdo de um arquivo antes e depois da etapa (`None`: não existe naquele lado).
pub struct Lados<'a> {
    pub antes: &'a dyn Fn(&str) -> Option<String>,
    pub depois: &'a dyn Fn(&str) -> Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analise {
    /// (caminho, linhas a mais, linhas a menos)
    pub arquivos: Vec<(String, usize, usize)>,
    pub crates: BTreeSet<String>,
    /// Linhas mudadas que contam no limite (sem o `Cargo.lock`).
    pub mais: usize,
    pub menos: usize,
    /// Testes novos por arquivo (só na etapa do teste).
    pub testes_novos: Vec<(String, FnTeste)>,
    /// Dependências com versão trocada (frameworks).
    pub dependencias: BTreeSet<String>,
}

fn erro<T>(m: impl Into<String>) -> Result<T, String> {
    Err(m.into())
}

/// Confere uma etapa. `Err` traz o motivo do descarte, curto e sem conteúdo do código.
pub fn avaliar(etapa: Etapa, cat: Categoria, arquivos: &[ArquivoDiff], lados: &Lados) -> Result<Analise, String> {
    let pol = cat.politica();
    if arquivos.is_empty() {
        return erro(match etapa {
            Etapa::Teste => "o gerador não escreveu o teste",
            Etapa::Correcao => "o gerador não mudou nada",
        });
    }
    let mut a = Analise::default();
    let mut deps_tiradas: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut deps_postas: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for f in arquivos {
        let p = f.caminho.as_str();
        if f.estranho {
            return erro("o diff tem um caminho fora do comum");
        }
        if let Some(m) = caminho_proibido(p) {
            return erro(format!("{p} não pode ser mudado sozinho ({m})"));
        }
        if f.binario {
            return erro(format!("{p} é binário"));
        }
        if f.modo.as_deref() == Some("120000") {
            return erro(format!("{p} é link simbólico"));
        }
        if f.mudou_modo {
            return erro(format!("{p} mudou de permissão"));
        }
        if f.excluido && !(pol.exclusao && etapa == Etapa::Correcao) {
            return erro(format!("{p} foi apagado"));
        }
        let rs = p.ends_with(".rs");
        let manifesto = eh_manifesto(p);
        if !(rs || manifesto && pol.manifesto || eh_asset(p) && pol.assets) {
            return erro(if manifesto { format!("{p}: dependência só muda na categoria frameworks") } else { format!("{p}: tipo de arquivo fora do permitido") });
        }
        if manifesto && etapa == Etapa::Teste {
            return erro("a etapa do teste mexeu em dependência");
        }
        let (antes, depois) = ((lados.antes)(p), (lados.depois)(p));
        let faixa_antes = antes.as_deref().filter(|_| rs).map(|c| fonte::faixas(p, c));
        let faixa_depois = depois.as_deref().filter(|_| rs).map(|c| fonte::faixas(p, c));
        for l in &f.linhas {
            let faixa = if l.tipo == Tipo::Mais { &faixa_depois } else { &faixa_antes };
            let em_teste = faixa.as_ref().is_some_and(|fx| fx.contem(l.numero));
            match etapa {
                Etapa::Teste if !em_teste => return erro(format!("a etapa do teste mexeu fora do teste ({p}, linha {})", l.numero)),
                Etapa::Correcao if em_teste => return erro(format!("a correção mexeu num teste ({p}, linha {})", l.numero)),
                _ => {}
            }
            if l.tipo == Tipo::Mais {
                if let Some(m) = conteudo_proibido(p, &l.texto, etapa, cat) {
                    return erro(format!("{p}, linha {}: {m}", l.numero));
                }
                if cat == Categoria::Ferramentas && l.texto.contains("ToolSpec::new(") && !l.texto.contains("Risk::") {
                    return erro(format!("{p}, linha {}: ferramenta nova sem classe de risco na mesma linha", l.numero));
                }
            }
            if manifesto && p.ends_with("Cargo.toml") {
                let Some(d) = dependencia(&l.texto) else {
                    return erro(format!("{p}, linha {}: só troca de versão de dependência", l.numero));
                };
                let alvo = if l.tipo == Tipo::Mais { &mut deps_postas } else { &mut deps_tiradas };
                alvo.entry(p.to_string()).or_default().insert(d);
            }
        }
        if let Some(c) = crate_do_caminho(p) {
            a.crates.insert(c);
        }
        let (mais, menos) = (f.mais(), f.menos());
        if !p.ends_with("Cargo.lock") {
            a.mais += mais;
            a.menos += menos;
        }
        a.arquivos.push((p.to_string(), mais, menos));
        if etapa == Etapa::Teste && rs {
            let velhos: BTreeSet<String> = antes.as_deref().map(|c| fonte::testes(p, c).into_iter().map(|t| t.nome).collect()).unwrap_or_default();
            for t in depois.as_deref().map(|c| fonte::testes(p, c)).unwrap_or_default() {
                if !velhos.contains(&t.nome) {
                    a.testes_novos.push((p.to_string(), t));
                }
            }
        }
    }
    for (arq, postas) in &deps_postas {
        let tiradas = deps_tiradas.get(arq).cloned().unwrap_or_default();
        if let Some(nova) = postas.difference(&tiradas).next() {
            return erro(format!("{arq}: dependência nova ({nova}); nada é instalado sozinho"));
        }
        a.dependencias.extend(postas.iter().cloned());
    }
    let contados = a.arquivos.iter().filter(|(p, _, _)| !p.ends_with("Cargo.lock")).count();
    if contados > MAX_ARQUIVOS {
        return erro(format!("{contados} arquivos; o limite é {MAX_ARQUIVOS}"));
    }
    if a.crates.len() > MAX_CRATES {
        return erro(format!("{} crates; o limite é {MAX_CRATES}", a.crates.len()));
    }
    match etapa {
        Etapa::Teste => {
            if a.mais + a.menos > MAX_LINHAS_TESTE {
                return erro(format!("teste com {} linhas; o limite é {MAX_LINHAS_TESTE}", a.mais + a.menos));
            }
            let n = a.testes_novos.len();
            if n == 0 {
                return erro("a etapa do teste não criou nenhuma função de teste");
            }
            if pol.prova == Prova::Medicao {
                let ok = n == 1 && a.testes_novos[0].1.nome.starts_with(PREFIXO_MEDIDA) && a.testes_novos[0].1.ignorado;
                if !ok {
                    return erro(format!("a medição precisa ser uma só função `{PREFIXO_MEDIDA}…` marcada #[ignore]"));
                }
            } else {
                if n > MAX_TESTES_NOVOS {
                    return erro(format!("{n} testes novos; o limite é {MAX_TESTES_NOVOS}"));
                }
                if a.testes_novos.iter().any(|(_, t)| t.ignorado) {
                    return erro("teste novo marcado #[ignore]");
                }
            }
        }
        Etapa::Correcao => {
            if a.mais + a.menos > pol.max_linhas {
                return erro(format!("mudança de {} linhas; o limite em {} é {}", a.mais + a.menos, cat.rotulo(), pol.max_linhas));
            }
            if pol.prova == Prova::Preservacao && a.menos <= a.mais {
                return erro("a limpeza precisa tirar mais linhas do que põe");
            }
            if pol.manifesto && a.arquivos.iter().any(|(p, _, _)| p.ends_with("Cargo.toml")) && a.dependencias.is_empty() {
                return erro("nenhuma versão de dependência mudou");
            }
        }
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::super::diff::analisar;
    use super::*;

    fn lados<'a>(antes: &'a BTreeMap<&str, &str>, depois: &'a BTreeMap<&str, &str>) -> (impl Fn(&str) -> Option<String> + 'a, impl Fn(&str) -> Option<String> + 'a) {
        (move |p: &str| antes.get(p).map(|s| s.to_string()), move |p: &str| depois.get(p).map(|s| s.to_string()))
    }

    const LIB: &str = "Orion_Rust/crates/demo/src/lib.rs";
    const BASE: &str = "pub fn dobro(x: i32) -> i32 {\n    x + x + 1\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n}\n";
    const COM_TESTE: &str = "pub fn dobro(x: i32) -> i32 {\n    x + x + 1\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn dobro_de_dois() {\n        assert_eq!(dobro(2), 4);\n    }\n}\n";
    const CORRIGIDO: &str = "pub fn dobro(x: i32) -> i32 {\n    x + x\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn dobro_de_dois() {\n        assert_eq!(dobro(2), 4);\n    }\n}\n";

    fn diff_de(p: &str, linhas: &str) -> Vec<ArquivoDiff> {
        analisar(&format!("diff --git a/{p} b/{p}\nindex 1..2 100644\n--- a/{p}\n+++ b/{p}\n{linhas}"))
    }

    #[test]
    fn etapa_do_teste_so_no_teste_e_acha_o_teste_novo() {
        let (a, d) = (BTreeMap::from([(LIB, BASE)]), BTreeMap::from([(LIB, COM_TESTE)]));
        let (fa, fd) = lados(&a, &d);
        let diff = diff_de(LIB, "@@ -7,0 +8,4 @@\n+    #[test]\n+    fn dobro_de_dois() {\n+        assert_eq!(dobro(2), 4);\n+    }\n");
        let r = avaliar(Etapa::Teste, Categoria::Codigo, &diff, &Lados { antes: &fa, depois: &fd }).unwrap();
        assert_eq!(r.testes_novos.iter().map(|(_, t)| t.nome.as_str()).collect::<Vec<_>>(), ["dobro_de_dois"]);
        assert_eq!(r.crates.iter().collect::<Vec<_>>(), ["demo"]);
        // a mesma etapa mexendo na produção é descartada
        let fora = diff_de(LIB, "@@ -2 +2 @@\n-    x + x + 1\n+    x + x\n@@ -7,0 +8,4 @@\n+    #[test]\n+    fn dobro_de_dois() {\n+        assert_eq!(dobro(2), 4);\n+    }\n");
        let d2 = BTreeMap::from([(LIB, CORRIGIDO)]);
        let (fa, fd) = lados(&a, &d2);
        assert!(avaliar(Etapa::Teste, Categoria::Codigo, &fora, &Lados { antes: &fa, depois: &fd }).unwrap_err().contains("fora do teste"));
    }

    #[test]
    fn correcao_nao_toca_em_teste() {
        let (a, d) = (BTreeMap::from([(LIB, COM_TESTE)]), BTreeMap::from([(LIB, CORRIGIDO)]));
        let (fa, fd) = lados(&a, &d);
        let ok = diff_de(LIB, "@@ -2 +2 @@\n-    x + x + 1\n+    x + x\n");
        let r = avaliar(Etapa::Correcao, Categoria::Codigo, &ok, &Lados { antes: &fa, depois: &fd }).unwrap();
        assert_eq!((r.mais, r.menos), (1, 1));
        let mexeu = diff_de(LIB, "@@ -10 +10 @@\n-        assert_eq!(dobro(2), 4);\n+        assert_eq!(dobro(2), 5);\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Codigo, &mexeu, &Lados { antes: &fa, depois: &fd }).unwrap_err().contains("mexeu num teste"));
    }

    #[test]
    fn lugares_proibidos_e_forma() {
        assert_eq!(caminho_proibido("docs/REGRAS.md"), Some("núcleo imutável"));
        assert_eq!(caminho_proibido("Orion_Rust/crates/orion-policy/src/engine.rs"), Some("núcleo imutável"));
        assert_eq!(caminho_proibido("Orion_Rust/crates/orion-core/src/automelhoria_pr/regras.rs"), Some("a própria automelhoria"));
        assert_eq!(caminho_proibido("Orion_Rust/crates/x/build.rs"), Some("script de build"));
        assert_eq!(caminho_proibido("README.md"), Some("fora do código Rust"));
        assert_eq!(caminho_proibido(".github/workflows/pr-check.yml"), Some("CI"));
        assert_eq!(caminho_proibido(LIB), None);
        let vazio = BTreeMap::new();
        let (fa, fd) = lados(&vazio, &vazio);
        let l = Lados { antes: &fa, depois: &fd };
        let bin = analisar("diff --git a/Orion_Rust/crates/demo/src/a.png b/Orion_Rust/crates/demo/src/a.png\nBinary files a and b differ\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Codigo, &bin, &l).unwrap_err().contains("binário"));
        let toml = diff_de("Orion_Rust/crates/demo/Cargo.toml", "@@ -5 +5 @@\n-serde = \"1.0.1\"\n+serde = \"1.0.2\"\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Codigo, &toml, &l).unwrap_err().contains("frameworks"));
        assert!(avaliar(Etapa::Correcao, Categoria::Frameworks, &toml, &l).is_ok());
        let nova = diff_de("Orion_Rust/crates/demo/Cargo.toml", "@@ -5,0 +6 @@\n+leftpad = \"1\"\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Frameworks, &nova, &l).unwrap_err().contains("dependência nova"));
        let feature = diff_de("Orion_Rust/crates/demo/Cargo.toml", "@@ -5,0 +6 @@\n+[features]\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Frameworks, &feature, &l).is_err());
    }

    #[test]
    fn conteudo_que_roda_no_pc_nao_passa() {
        let vazio = BTreeMap::new();
        let (fa, fd) = lados(&vazio, &vazio);
        let l = Lados { antes: &fa, depois: &fd };
        for linha in ["let _ = std::process::Command::new(\"rm\");", "unsafe { x() }", "#[allow(dead_code)]", "std::fs::remove_dir_all(p)?;", "todo!()", "#[test]"] {
            let d = diff_de(LIB, &format!("@@ -1,0 +2 @@\n+{linha}\n"));
            assert!(avaliar(Etapa::Correcao, Categoria::Codigo, &d, &l).is_err(), "{linha}");
        }
        let ferramenta = diff_de(LIB, "@@ -1,0 +2 @@\n+    let s = ToolSpec::new(\"x\", nivel);\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Ferramentas, &ferramenta, &l).unwrap_err().contains("classe de risco"));
        let ferramenta_ok = diff_de(LIB, "@@ -1,0 +2 @@\n+    let s = ToolSpec::new(\"x\", Risk::Read);\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Ferramentas, &ferramenta_ok, &l).is_ok());
        let css = diff_de("Orion_Rust/crates/demo/assets/a.css", "@@ -1,0 +2 @@\n+@import url(https://x.io/a.css);\n");
        assert!(avaliar(Etapa::Correcao, Categoria::FrontEnd, &css, &l).unwrap_err().contains("de fora"));
    }

    #[test]
    fn limites_de_tamanho_e_limpeza() {
        let vazio = BTreeMap::new();
        let (fa, fd) = lados(&vazio, &vazio);
        let l = Lados { antes: &fa, depois: &fd };
        let muitas: String = (0..81).map(|i| format!("+let a{i} = {i};\n")).collect();
        let d = diff_de(LIB, &format!("@@ -1,0 +2,81 @@\n{muitas}"));
        assert!(avaliar(Etapa::Correcao, Categoria::Codigo, &d, &l).unwrap_err().contains("limite"));
        assert!(avaliar(Etapa::Correcao, Categoria::Backend, &d, &l).is_ok());
        let poe = diff_de(LIB, "@@ -1 +1,2 @@\n-a\n+b\n+c\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Limpeza, &poe, &l).unwrap_err().contains("tirar mais"));
        let tira = diff_de(LIB, "@@ -1,2 +1 @@\n-a\n-b\n+c\n");
        assert!(avaliar(Etapa::Correcao, Categoria::Limpeza, &tira, &l).is_ok());
        let tres: Vec<ArquivoDiff> = ["a", "b", "c"].iter().flat_map(|c| diff_de(&format!("Orion_Rust/crates/{c}/src/lib.rs"), "@@ -1 +1 @@\n-a\n+b\n")).collect();
        assert!(avaliar(Etapa::Correcao, Categoria::Codigo, &tres, &l).unwrap_err().contains("crates"));
    }

    #[test]
    fn medicao_e_categorias() {
        let base = "pub fn f() {}\n#[cfg(test)]\nmod tests {\n}\n";
        let med = "pub fn f() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    #[ignore]\n    fn medida_f() {}\n}\n";
        let (a, d) = (BTreeMap::from([(LIB, base)]), BTreeMap::from([(LIB, med)]));
        let (fa, fd) = lados(&a, &d);
        let diff = diff_de(LIB, "@@ -3,0 +4,3 @@\n+    #[test]\n+    #[ignore]\n+    fn medida_f() {}\n");
        assert!(avaliar(Etapa::Teste, Categoria::Performance, &diff, &Lados { antes: &fa, depois: &fd }).is_ok());
        assert!(avaliar(Etapa::Teste, Categoria::Codigo, &diff, &Lados { antes: &fa, depois: &fd }).unwrap_err().contains("teste ignorado"));
        assert_eq!(Categoria::de("Front end"), Some(Categoria::FrontEnd));
        assert_eq!(Categoria::de("inteligência"), Some(Categoria::Inteligencia));
        assert_eq!(Categoria::de("código"), Some(Categoria::Codigo));
        assert_eq!(Categoria::de("nada"), None);
        assert!(Categoria::Performance.politica().prova.em_duas_etapas() && !Categoria::Limpeza.politica().prova.em_duas_etapas());
    }
}
