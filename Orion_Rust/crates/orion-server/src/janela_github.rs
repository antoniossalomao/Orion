//! Aba GitHub do painel do chat (F11.05). A janela pede, o núcleo fala com o GitHub (`/github/…`).
//!
//! - `github_prs {conv}` → `{repo,url,branch,autenticado,prs}` do projeto da conversa.
//! - `github_pr {conv,n}` → o PR com `ci`, `arquivos` (diff numerado) e `conversas` por linha.
//! - `github_comentar {conv,n,corpo,responder_a}` ou `{conv,n,corpo,sha,caminho,linha,lado}` → `{comentario}`.
//!   O clique em Publicar é o pedido; o texto é o que você escreveu (REGRAS.md: o usuário é o administrador).
//! - `github_abrir {url}` (aviso): abre no navegador só endereço do próprio github.com.
use crate::janela::{s, Janela};
use serde_json::{json, Value};

fn enc(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Link que a aba pode abrir: só `https://github.com/…`, sem espaço nem caractere de controle.
pub(crate) fn url_github(u: &str) -> bool {
    u.starts_with("https://github.com/") && u.len() <= 2048 && !u.chars().any(|c| c.is_whitespace() || c.is_control())
}

impl Janela {
    pub(crate) async fn github_op(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "github_prs" => match self.github_projeto(arg).await {
                Ok(p) => self.api.get(&format!("/github/prs?projeto={}", enc(&p))).await,
                Err(e) => Err(e),
            },
            "github_pr" => match (self.github_projeto(arg).await, arg["n"].as_u64()) {
                (Ok(p), Some(n)) => self.api.get(&format!("/github/prs/{n}?projeto={}", enc(&p))).await,
                (Err(e), _) => Err(e),
                (_, None) => Err("PR inválido.".into()),
            },
            "github_comentar" => match (self.github_projeto(arg).await, arg["n"].as_u64()) {
                (Ok(p), Some(n)) => {
                    let mut corpo = json!({"projeto": p, "corpo": s(arg, "corpo")});
                    if let Some(id) = arg["responder_a"].as_u64() {
                        corpo["responder_a"] = json!(id);
                    } else {
                        corpo["sha"] = json!(s(arg, "sha"));
                        corpo["caminho"] = json!(s(arg, "caminho"));
                        corpo["linha"] = json!(arg["linha"].as_u64().unwrap_or(0));
                        corpo["lado"] = json!(s(arg, "lado"));
                    }
                    self.api.post(&format!("/github/prs/{n}/comentarios"), corpo).await
                }
                (Err(e), _) => Err(e),
                (_, None) => Err("PR inválido.".into()),
            },
            "github_abrir" => {
                let u = s(arg, "url");
                if url_github(u) {
                    let _ = crate::janela_extras::webbrowser_open(u);
                }
                Ok(Value::Null)
            }
            _ => return None,
        })
    }

    /// Projeto da conversa ativa; conversa nova ou fora de projeto não tem GitHub.
    async fn github_projeto(&self, arg: &Value) -> Result<String, String> {
        self.projeto_da(s(arg, "conv")).await.filter(|p| !p.is_empty()).ok_or_else(|| "Esta conversa não está num projeto. Abra uma conversa de projeto para ver o GitHub dele.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_abre_link_do_github() {
        assert!(url_github("https://github.com/dono/repo/pull/7"));
        assert!(!url_github("https://github.com.evil.io/x"));
        assert!(!url_github("http://github.com/dono/repo"));
        assert!(!url_github("https://github.com/a b"));
        assert!(!url_github("javascript:alert(1)"));
    }
}
