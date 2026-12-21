//! F22 (M8): o Orion na casa e nos outros aparelhos.
//!
//! - `tailscale`: os seus aparelhos na rede do Tailscale (F22.01);
//! - `sincronia`: fatos da memória pessoal entre os seus PCs (F22.01);
//! - `home_assistant`: luzes, tomadas e sensores (F22.02);
//! - `alexa`: skill privada da Alexa (F22.03);
//! - `atalhos`: Atalhos do iPhone e atalhos do Android (F22.04);
//! - `phone_link`: notificações do celular pelo Phone Link (F22.05).
//!
//! Tudo começa desligado e nada depende do Telegram. A parte que escuta na rede fica no servidor
//! (`orion-server/src/ponte_casa.rs`).

pub mod alexa;
pub mod atalhos;
pub mod home_assistant;
pub mod phone_link;
pub mod sincronia;
pub mod tailscale;

use serde_json::json;

/// Porta padrão da ponte da casa (no IP do Tailscale).
pub const PORTA_PONTE: u16 = 47824;
/// Porta padrão do gateway da Alexa (em 127.0.0.1, atrás do Tailscale Funnel).
pub const PORTA_ALEXA: u16 = 47825;
use unicode_normalization::UnicodeNormalization;

/// Sem acento, sem caixa e com espaços simples: para comparar nomes ditos em voz alta.
pub fn sem_acento(t: &str) -> String {
    let s: String = t.nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tira o artigo do começo ("a luz", "o ventilador") que a fala costuma trazer.
pub fn sem_artigo(t: &str) -> String {
    let t = t.trim();
    for a in ["a ", "o ", "as ", "os ", "the "] {
        if t.get(..a.len()).is_some_and(|p| p.eq_ignore_ascii_case(a)) {
            return t[a.len()..].trim().to_string();
        }
    }
    t.to_string()
}

use crate::tools::registry::{obj, Tool};

/// `aparelhos_tailscale` (leitura): os seus aparelhos na rede do Tailscale, pela CLI instalada.
pub fn ferramenta_tailscale() -> Tool {
    Tool::new(
        "aparelhos_tailscale",
        "Lista os aparelhos da sua rede do Tailscale (computadores e celulares), com o nome, o sistema, o IP do Tailscale e se estão online agora. Usa o Tailscale instalado neste computador; não mexe na rede.",
        obj(json!({}), &[]),
        |_| async move {
            let r = tokio::task::spawn_blocking(tailscale::status).await.map_err(|e| crate::tools::ToolError::exec("RuntimeError", e))?;
            Ok(match r {
                Ok(s) => {
                    let mut v = s.json();
                    v["ok"] = json!(true);
                    v
                }
                Err(e) => json!({"ok": false, "erro": e}),
            })
        },
    )
}

pub fn spec_tailscale() -> orion_policy::ToolSpec {
    // nomes de aparelhos são escolhidos por quem os configurou: texto de terceiros
    orion_policy::ToolSpec::new("aparelhos_tailscale", orion_policy::Risk::Read).external()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza() {
        assert_eq!(sem_acento("  Luz do  ESCRITÓRIO "), "luz do escritorio");
        assert_eq!(sem_artigo("a luz da sala"), "luz da sala");
        assert_eq!(sem_artigo("A Luz"), "Luz");
        assert_eq!(sem_artigo("abajur"), "abajur");
    }
}
