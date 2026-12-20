//! F19.07: o que a extensão do navegador manda (a página aberta ou o texto selecionado) vira nota na
//! pasta de captura do vault.
//!
//! É a captura rápida por outro caminho, com as mesmas garantias (REGRAS.md: captura do navegador só
//! grava no vault; nunca passa pelo modelo): o conteúdo da página é dado de terceiros e só vira texto de
//! nota. Nada aqui chama modelo, ferramenta ou rede. Título e endereço entram no frontmatter como texto
//! entre aspas; o corpo passa pelo `vault_guard` em `Capturer::save_markdown` (segredo ou dado pessoal
//! não vira nota).

use crate::util::local;
use serde::Deserialize;

/// Porta padrão da ponte local da extensão.
pub const PORTA_PADRAO: u16 = 47823;
/// Texto da página ou da seleção (caracteres). A extensão corta antes de mandar e avisa na nota.
pub const MAX_TEXTO: usize = 60_000;
pub const MAX_TITULO: usize = 300;
pub const MAX_URL: usize = 2048;
/// Começo do código de pareamento. Tem "token" no nome de propósito: o histórico da área de
/// transferência (que descarta o que parece segredo) nunca guarda o código copiado.
pub const PREFIXO_CODIGO: &str = "orion-token-";

/// O que a extensão manda. Campos desconhecidos são recusados.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Captura {
    /// `pagina` ou `selecao`.
    pub tipo: String,
    pub url: String,
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub texto: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Pagina,
    Selecao,
}

impl Tipo {
    fn tag(self) -> &'static str {
        match self {
            Tipo::Pagina => "pagina",
            Tipo::Selecao => "selecao",
        }
    }
}

/// Captura conferida e limpa, pronta para virar nota.
#[derive(Debug, Clone, PartialEq)]
pub struct Conferida {
    pub tipo: Tipo,
    pub url: String,
    pub titulo: String,
    pub texto: String,
}

/// Troca caracteres de controle por espaço (no título, até a quebra de linha) e junta os espaços.
fn linha_unica(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Mantém quebra de linha e tabulação; tira o resto dos caracteres de controle (inclusive o NUL).
fn texto_limpo(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let s: String = s.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect();
    // no máximo uma linha em branco seguida
    let mut out = String::with_capacity(s.len());
    let mut brancas = 0;
    for linha in s.lines() {
        let linha = linha.trim_end();
        if linha.trim().is_empty() {
            brancas += 1;
            if brancas > 1 {
                continue;
            }
        } else {
            brancas = 0;
        }
        out.push_str(linha);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Confere tipo, endereço e tamanhos. O endereço precisa ser `http` ou `https`, sem usuário nem senha
/// embutidos; o fragmento (`#...`) sai.
pub fn conferir(c: &Captura) -> Result<Conferida, String> {
    let tipo = match c.tipo.as_str() {
        "pagina" => Tipo::Pagina,
        "selecao" => Tipo::Selecao,
        _ => return Err("tipo de captura desconhecido (use pagina ou selecao)".into()),
    };
    if c.url.len() > MAX_URL {
        return Err(format!("endereço passa de {MAX_URL} caracteres"));
    }
    let mut url = url::Url::parse(c.url.trim()).map_err(|_| "endereço inválido".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err("só páginas http ou https".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("endereço com usuário ou senha embutidos não é guardado".into());
    }
    url.set_fragment(None);
    let texto = texto_limpo(&c.texto);
    if texto.chars().count() > MAX_TEXTO {
        return Err(format!("texto passa de {MAX_TEXTO} caracteres"));
    }
    if tipo == Tipo::Selecao && texto.is_empty() {
        return Err("nada selecionado".into());
    }
    let mut titulo: String = linha_unica(&c.titulo).chars().take(MAX_TITULO).collect();
    if titulo.is_empty() {
        titulo = url.host_str().unwrap_or("página").to_string();
    }
    Ok(Conferida { tipo, url: url.to_string(), titulo, texto })
}

/// Texto entre aspas duplas válido em YAML (o mesmo escape do JSON).
fn aspas(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// A nota inteira (frontmatter e corpo) na hora `ts`. A seleção vai como citação; a página, como texto.
pub fn nota(c: &Conferida, ts: f64) -> String {
    let dt = local(ts);
    let corpo = match c.tipo {
        Tipo::Selecao => c.texto.lines().map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") }).collect::<Vec<_>>().join("\n"),
        Tipo::Pagina => c.texto.clone(),
    };
    let corpo = if corpo.is_empty() { String::new() } else { format!("\n{corpo}\n") };
    format!(
        "---\ndate: {}\nhora: {}\nfonte: navegador\nurl: {}\ntitulo: {}\ntags: [captura, {}]\n---\n\n# {}\n\nFonte: <{}>\n{corpo}",
        dt.format("%Y-%m-%d"),
        dt.format("%H:%M"),
        aspas(&c.url),
        aspas(&c.titulo),
        c.tipo.tag(),
        c.titulo,
        c.url,
    )
}

/// O código digitado nas opções da extensão → o token do dispositivo guardado no `auth.db`.
pub fn token_do_codigo(codigo: &str) -> Option<&str> {
    codigo.trim().strip_prefix(PREFIXO_CODIGO).filter(|t| !t.is_empty() && t.len() <= 200)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(tipo: &str, url: &str, titulo: &str, texto: &str) -> Captura {
        Captura { tipo: tipo.into(), url: url.into(), titulo: titulo.into(), texto: texto.into() }
    }

    #[test]
    fn pagina_vira_nota_com_frontmatter_entre_aspas() {
        let c = conferir(&cap("pagina", "https://exemplo.com/artigo#parte", "Título: \"bom\"\n---\nfonte: falsa", "Linha 1\r\n\r\n\r\n\r\nLinha 2\u{0}")).unwrap();
        assert_eq!(c.url, "https://exemplo.com/artigo");
        assert_eq!(c.titulo, "Título: \"bom\" --- fonte: falsa");
        assert_eq!(c.texto, "Linha 1\n\nLinha 2");
        let n = nota(&c, 1_700_000_000.0);
        assert!(n.starts_with("---\ndate: "));
        assert!(n.contains("\nurl: \"https://exemplo.com/artigo\"\n"));
        assert!(n.contains("\ntitulo: \"Título: \\\"bom\\\" --- fonte: falsa\"\n"));
        assert!(n.contains("tags: [captura, pagina]"));
        // o título da página não abre um frontmatter novo nem troca a fonte
        assert_eq!(n.matches("\nfonte: ").count(), 1);
        assert!(n.ends_with("Fonte: <https://exemplo.com/artigo>\n\nLinha 1\n\nLinha 2\n"));
    }

    #[test]
    fn selecao_vai_como_citacao() {
        let c = conferir(&cap("selecao", "http://a.b/x", "", "um\n\ndois")).unwrap();
        assert_eq!(c.titulo, "a.b");
        let n = nota(&c, 1_700_000_000.0);
        assert!(n.contains("tags: [captura, selecao]"));
        assert!(n.ends_with("\n> um\n>\n> dois\n"));
    }

    #[test]
    fn recusa_o_que_nao_e_pagina_web_ou_passa_do_limite() {
        for url in ["javascript:alert(1)", "file:///C:/Windows/win.ini", "chrome://settings", "data:text/html,oi", "nada"] {
            assert!(conferir(&cap("pagina", url, "t", "x")).is_err(), "{url}");
        }
        assert!(conferir(&cap("pagina", "https://user:senha@site.com/", "t", "x")).is_err());
        assert!(conferir(&cap("outro", "https://site.com/", "t", "x")).is_err());
        assert!(conferir(&cap("selecao", "https://site.com/", "t", "  \n ")).is_err());
        assert!(conferir(&cap("pagina", "https://site.com/", "t", &"a".repeat(MAX_TEXTO + 1))).is_err());
        assert!(conferir(&cap("pagina", &format!("https://site.com/{}", "a".repeat(MAX_URL)), "t", "x")).is_err());
        // página sem texto ainda guarda o link
        assert!(conferir(&cap("pagina", "https://site.com/", "t", "")).is_ok());
    }

    #[test]
    fn campos_desconhecidos_sao_recusados() {
        let r: Result<Captura, _> = serde_json::from_str(r#"{"tipo":"pagina","url":"https://a.b/","caminho":"../../x"}"#);
        assert!(r.is_err());
    }

    #[test]
    fn codigo_de_pareamento() {
        assert_eq!(token_do_codigo(" orion-token-abc "), Some("abc"));
        assert_eq!(token_do_codigo("abc"), None);
        assert_eq!(token_do_codigo("orion-token-"), None);
        // o código copiado tem cara de segredo para o histórico da área de transferência
        assert!(crate::historicos::parece_segredo(&format!("{PREFIXO_CODIGO}abc")));
    }
}
