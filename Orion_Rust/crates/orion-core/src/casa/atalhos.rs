//! F22.04: Atalhos do iPhone (Apple Shortcuts) e atalhos do Android (HTTP Shortcuts, Tasker).
//!
//! O celular, ligado à mesma conta do Tailscale, chama a ponte da casa deste computador
//! (`POST http://<pc>:<porta>/v1/atalho`) com o código que você gerou em Configurações. O atalho manda
//! um JSON pequeno e recebe `{"ok", "texto"}` para mostrar ou falar.
//!
//! O que um atalho pode pedir:
//! - `perguntar`: uma pergunta ao Orion num turno só de leitura (o que pediria aprovação é negado);
//! - `capturar`: guarda um texto como nota na caixa de entrada do vault (o mesmo da captura rápida);
//! - `ligar` / `desligar`: um aparelho do Home Assistant, pela lista fechada da F22.02;
//! - `ping`: confere a ligação.
//!
//! Nada disso aprova coisa alguma (REGRAS.md: confirmação fora de banda): aprovação continua só na
//! janela do Orion.

use serde::Deserialize;
use serde_json::{json, Value};

/// Maior texto aceito num atalho.
pub const MAX_TEXTO: usize = 4000;

#[derive(Debug, Clone, Deserialize)]
pub struct Corpo {
    pub acao: String,
    #[serde(default)]
    pub texto: Option<String>,
    #[serde(default)]
    pub aparelho: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Ping,
    Perguntar(String),
    Capturar(String),
    Ligar(String),
    Desligar(String),
}

fn texto(t: &Option<String>, campo: &str, max: usize) -> Result<String, String> {
    let t = t.as_deref().unwrap_or("").trim();
    if t.is_empty() {
        return Err(format!("falta o campo \"{campo}\""));
    }
    if t.chars().count() > max {
        return Err(format!("\"{campo}\" passou de {max} caracteres"));
    }
    Ok(t.chars().filter(|c| !c.is_control() || *c == '\n').collect())
}

/// Confere o pedido do atalho.
pub fn conferir(c: &Corpo) -> Result<Acao, String> {
    match c.acao.trim().to_lowercase().as_str() {
        "ping" => Ok(Acao::Ping),
        "perguntar" => texto(&c.texto, "texto", MAX_TEXTO).map(Acao::Perguntar),
        "capturar" => texto(&c.texto, "texto", MAX_TEXTO).map(Acao::Capturar),
        "ligar" => texto(&c.aparelho, "aparelho", 120).map(Acao::Ligar),
        "desligar" => texto(&c.aparelho, "aparelho", 120).map(Acao::Desligar),
        _ => Err("ação desconhecida: use perguntar, capturar, ligar, desligar ou ping".into()),
    }
}

/// Nota de captura a partir do texto do atalho.
pub fn nota(texto: &str, agora: f64) -> String {
    let quando = crate::util::local(agora).format("%d/%m/%Y %H:%M");
    format!("{texto}\n\n— capturado pelo atalho do celular em {quando}\n")
}

/// Título da nota: a primeira linha, curta.
pub fn titulo(texto: &str) -> String {
    let primeira = texto.lines().next().unwrap_or("").trim();
    let t: String = primeira.chars().take(60).collect();
    if t.is_empty() {
        "Captura do celular".into()
    } else {
        t
    }
}

pub fn resposta(texto: &str) -> Value {
    json!({"ok": true, "texto": texto})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpo(acao: &str, texto: Option<&str>, aparelho: Option<&str>) -> Corpo {
        Corpo { acao: acao.into(), texto: texto.map(String::from), aparelho: aparelho.map(String::from) }
    }

    #[test]
    fn acoes() {
        assert_eq!(conferir(&corpo("PING", None, None)).unwrap(), Acao::Ping);
        assert_eq!(conferir(&corpo("perguntar", Some(" qual minha agenda? "), None)).unwrap(), Acao::Perguntar("qual minha agenda?".into()));
        assert_eq!(conferir(&corpo("ligar", None, Some("luz do escritório"))).unwrap(), Acao::Ligar("luz do escritório".into()));
        assert!(conferir(&corpo("perguntar", None, None)).is_err());
        assert!(conferir(&corpo("capturar", Some(&"x".repeat(MAX_TEXTO + 1)), None)).is_err());
        assert!(conferir(&corpo("aprovar", Some("tudo"), None)).is_err());
        assert!(conferir(&corpo("desligar", None, Some(""))).is_err());
    }

    #[test]
    fn nota_e_titulo() {
        assert_eq!(titulo("Comprar pão\nleite"), "Comprar pão");
        assert_eq!(titulo(""), "Captura do celular");
        assert!(nota("oi", 0.0).starts_with("oi\n\n— capturado pelo atalho do celular em"));
    }
}
