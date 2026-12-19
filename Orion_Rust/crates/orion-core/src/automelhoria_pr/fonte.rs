//! O que é teste num arquivo Rust. As etapas do PR automático separam teste de correção: a primeira só
//! pode mexer em teste, a segunda nunca. Para isso cada linha mudada precisa ser classificada.
//!
//! Teste é o arquivo inteiro em `tests/` e `benches/` (e um `tests.rs`), ou o bloco `#[cfg(test)] mod … { }`
//! que começa na coluna zero, até a chave que o fecha. As chaves são casadas fora de texto, caractere e
//! comentário, para um `"{"` dentro de uma string não mudar a conta. Um `#[cfg(test)]` solto numa função
//! no meio do arquivo **não** conta como teste: na dúvida, é código de produção (a regra fica mais dura,
//! nunca mais frouxa).

/// Linhas de teste de um arquivo (1 em diante, inclusivas).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Faixas {
    Tudo,
    Linhas(Vec<(u32, u32)>),
}

impl Faixas {
    pub fn contem(&self, linha: u32) -> bool {
        match self {
            Faixas::Tudo => true,
            Faixas::Linhas(v) => v.iter().any(|(a, b)| (*a..=*b).contains(&linha)),
        }
    }
}

/// O arquivo inteiro é de teste pelo lugar onde está.
pub fn arquivo_de_teste(caminho: &str) -> bool {
    let partes: Vec<&str> = caminho.split('/').collect();
    let nome = partes.last().copied().unwrap_or("");
    if !nome.ends_with(".rs") {
        return false;
    }
    // crates/<c>/tests/… ou crates/<c>/benches/…: a pasta vem logo depois do crate
    let em_pasta = partes.windows(3).any(|w| w[0] == "crates" && (w[2] == "tests" || w[2] == "benches"));
    em_pasta || nome == "tests.rs"
}

/// Máscara de código: `true` no byte que é código, `false` em string, caractere e comentário.
fn mascara(fonte: &[u8]) -> Vec<bool> {
    let n = fonte.len();
    let mut m = vec![true; n];
    let mut i = 0;
    while i < n {
        let c = fonte[i];
        // comentário de linha
        if c == b'/' && fonte.get(i + 1) == Some(&b'/') {
            while i < n && fonte[i] != b'\n' {
                m[i] = false;
                i += 1;
            }
            continue;
        }
        // comentário de bloco (aninhado, como no Rust)
        if c == b'/' && fonte.get(i + 1) == Some(&b'*') {
            let mut nivel = 0;
            while i < n {
                if fonte[i] == b'/' && fonte.get(i + 1) == Some(&b'*') {
                    nivel += 1;
                    m[i] = false;
                    m[i + 1] = false;
                    i += 2;
                } else if fonte[i] == b'*' && fonte.get(i + 1) == Some(&b'/') {
                    nivel -= 1;
                    m[i] = false;
                    m[i + 1] = false;
                    i += 2;
                    if nivel == 0 {
                        break;
                    }
                } else {
                    m[i] = false;
                    i += 1;
                }
            }
            continue;
        }
        // string crua: r"…", r#"…"#, br"…"
        let cru = if c == b'r' { Some(i + 1) } else if c == b'b' && fonte.get(i + 1) == Some(&b'r') { Some(i + 2) } else { None };
        if let Some(mut j) = cru {
            let ident_antes = i > 0 && (fonte[i - 1].is_ascii_alphanumeric() || fonte[i - 1] == b'_');
            let mut hashes = 0;
            while j < n && fonte[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if !ident_antes && j < n && fonte[j] == b'"' {
                for k in m.iter_mut().take(j + 1).skip(i) {
                    *k = false;
                }
                j += 1;
                loop {
                    if j >= n {
                        break;
                    }
                    if fonte[j] == b'"' && (0..hashes).all(|h| fonte.get(j + 1 + h) == Some(&b'#')) {
                        for k in m.iter_mut().take((j + hashes + 1).min(n)).skip(j) {
                            *k = false;
                        }
                        j += hashes + 1;
                        break;
                    }
                    m[j] = false;
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        // string comum (e b"…")
        if c == b'"' {
            m[i] = false;
            i += 1;
            while i < n {
                m[i] = false;
                if fonte[i] == b'\\' {
                    if i + 1 < n {
                        m[i + 1] = false;
                    }
                    i += 2;
                    continue;
                }
                if fonte[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // caractere: 'x', '\n', '\u{7b}'; sem o fecho logo adiante é tempo de vida ('a)
        if c == b'\'' {
            let fim = if fonte.get(i + 1) == Some(&b'\\') {
                (i + 2..n.min(i + 12)).find(|&j| fonte[j] == b'\'')
            } else {
                // um caractere UTF-8 de até 4 bytes
                (i + 2..n.min(i + 6)).find(|&j| fonte[j] == b'\'').filter(|&j| std::str::from_utf8(&fonte[i + 1..j]).is_ok_and(|s| s.chars().count() == 1))
            };
            if let Some(f) = fim {
                for k in m.iter_mut().take(f + 1).skip(i) {
                    *k = false;
                }
                i = f + 1;
                continue;
            }
        }
        i += 1;
    }
    m
}

/// Início (byte) de cada linha.
fn inicios(fonte: &str) -> Vec<usize> {
    std::iter::once(0).chain(fonte.match_indices('\n').map(|(i, _)| i + 1)).collect()
}

fn linha_de(inicios: &[usize], byte: usize) -> u32 {
    (inicios.partition_point(|&s| s <= byte)) as u32
}

/// Pula espaço e atributos `#[…]` em código, a partir de `i`.
fn pular_atributos(b: &[u8], m: &[bool], mut i: usize) -> usize {
    loop {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        if i + 1 < b.len() && m[i] && b[i] == b'#' && b[i + 1] == b'[' {
            let mut nivel = 0;
            while i < b.len() {
                if m[i] && b[i] == b'[' {
                    nivel += 1;
                } else if m[i] && b[i] == b']' {
                    nivel -= 1;
                    if nivel == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }
            continue;
        }
        return i;
    }
}

/// Faixas de teste de um arquivo `.rs`.
pub fn faixas(caminho: &str, fonte: &str) -> Faixas {
    if arquivo_de_teste(caminho) {
        return Faixas::Tudo;
    }
    let b = fonte.as_bytes();
    let m = mascara(b);
    let ini = inicios(fonte);
    let mut v = vec![];
    for &s in &ini {
        if !fonte[s..].starts_with("#[cfg(test)]") || !m[s] {
            continue;
        }
        let mut j = pular_atributos(b, &m, s);
        let resto = &fonte[j..];
        let depois_vis = ["pub(crate) ", "pub(super) ", "pub "].iter().find_map(|p| resto.strip_prefix(p)).unwrap_or(resto);
        j += resto.len() - depois_vis.len();
        let Some(r) = depois_vis.strip_prefix("mod ") else { continue };
        let nome_len = r.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
        if nome_len == 0 {
            continue;
        }
        let mut k = j + 4 + nome_len;
        while k < b.len() && (b[k] as char).is_whitespace() {
            k += 1;
        }
        if k >= b.len() || b[k] != b'{' || !m[k] {
            continue; // `mod tests;` aponta para outro arquivo (tests.rs), que já é teste inteiro
        }
        let mut nivel = 0i32;
        let mut fecho = None;
        for (p, &c) in b.iter().enumerate().skip(k) {
            if !m[p] {
                continue;
            }
            if c == b'{' {
                nivel += 1;
            } else if c == b'}' {
                nivel -= 1;
                if nivel == 0 {
                    fecho = Some(p);
                    break;
                }
            }
        }
        // sem fecho, nada conta como teste (arquivo quebrado não vira passe livre)
        if let Some(f) = fecho {
            v.push((linha_de(&ini, s), linha_de(&ini, f)));
        }
    }
    Faixas::Linhas(v)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnTeste {
    pub nome: String,
    pub ignorado: bool,
    pub linha: u32,
}

/// Funções de teste (`#[test]`, `#[tokio::test]`) dentro das faixas de teste.
pub fn testes(caminho: &str, fonte: &str) -> Vec<FnTeste> {
    let f = faixas(caminho, fonte);
    let b = fonte.as_bytes();
    let m = mascara(b);
    let ini = inicios(fonte);
    let mut v = vec![];
    let mut i = 0;
    while let Some(p) = fonte[i..].find("#[") {
        let s = i + p;
        i = s + 2;
        if !m[s] {
            continue;
        }
        let attr = &fonte[s..];
        let eh_teste = attr.starts_with("#[test]") || attr.starts_with("#[tokio::test]") || attr.starts_with("#[tokio::test(");
        if !eh_teste || !f.contem(linha_de(&ini, s)) {
            continue;
        }
        // os atributos seguintes, até o `fn`
        let mut j = s;
        let mut ignorado = false;
        loop {
            let k = pular_atributos(b, &m, j);
            if k == j {
                break;
            }
            if fonte[j..k].contains("#[ignore") {
                ignorado = true;
            }
            j = k;
        }
        let resto = &fonte[j..];
        let resto = ["pub(crate) ", "pub "].iter().find_map(|p| resto.strip_prefix(p)).unwrap_or(resto);
        let resto = resto.strip_prefix("async ").unwrap_or(resto);
        let Some(r) = resto.strip_prefix("fn ") else { continue };
        let nome: String = r.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if !nome.is_empty() {
            v.push(FnTeste { nome, ignorado, linha: linha_de(&ini, j) });
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONTE: &str = r##"pub fn soma(a: i32, b: i32) -> i32 {
    let s = "}{ não conta";
    let c = '{';
    a + b
}

#[cfg(test)]
pub fn ajuda() {}

#[cfg(test)]
#[allow(dead_code)]
mod tests {
    use super::*;
    // } comentário com chave
    /* { bloco } */
    #[test]
    fn soma_dois() {
        assert_eq!(soma(1, 1), 2, "{}", r#"}"#);
    }

    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn medida_soma() {}
}

fn depois<'a>(x: &'a str) -> &'a str { x }
"##;

    #[test]
    fn faixa_vai_do_cfg_ao_fecho_do_mod() {
        let f = faixas("Orion_Rust/crates/x/src/lib.rs", FONTE);
        assert_eq!(f, Faixas::Linhas(vec![(10, 24)]));
        assert!(!f.contem(7), "#[cfg(test)] solto numa função não é teste");
        assert!(!f.contem(26), "código depois do mod de teste é produção");
        assert!(f.contem(18));
    }

    #[test]
    fn acha_os_testes_e_o_ignore() {
        let t = testes("Orion_Rust/crates/x/src/lib.rs", FONTE);
        assert_eq!(t.iter().map(|t| (t.nome.as_str(), t.ignorado)).collect::<Vec<_>>(), [("soma_dois", false), ("medida_soma", true)]);
    }

    #[test]
    fn arquivo_inteiro_de_teste_pelo_lugar() {
        assert!(arquivo_de_teste("Orion_Rust/crates/orion-core/tests/memoria.rs"));
        assert!(arquivo_de_teste("Orion_Rust/crates/orion-core/src/memory/tests.rs"));
        assert!(!arquivo_de_teste("Orion_Rust/crates/orion-core/src/tests_helpers/a.rs"));
        assert!(!arquivo_de_teste("Orion_Rust/crates/orion-core/src/lib.rs"));
        assert_eq!(faixas("Orion_Rust/crates/c/tests/a.rs", "fn x() {}"), Faixas::Tudo);
    }

    #[test]
    fn mod_sem_fecho_nao_vira_teste() {
        assert_eq!(faixas("a/src/lib.rs", "#[cfg(test)]\nmod tests {\n fn x() {\n"), Faixas::Linhas(vec![]));
    }
}
