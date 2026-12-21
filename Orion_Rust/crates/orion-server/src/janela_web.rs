//! Página Web da janela Dioxus (F21.02 a F21.04). A janela só mostra e pede; o núcleo decide, lê a
//! internet e grava (`/web/…`).
//!
//! - `web_estado {ao_vivo}` → `{ligada,panico,pesquisas,painel:{tela,passos,notas},monitores}`.
//! - `web_pesquisar {tema,profundidade}`, `web_pesquisa {id}` (com o dossiê), `web_pesquisa_cancelar {id}`.
//! - `web_notas` → `{markdown}`; `web_notas_limpar`.
//! - `web_monitor_criar {url,nome,intervalo_min,trecho}`, `web_monitor_remover {id}`,
//!   `web_monitor_verificar {id}`, `web_monitor_ligar {id,on}`.
use crate::janela::{s, Janela};
use crate::janela_extras::enc;
use serde_json::{json, Value};

/// Id que vem da janela: só letras e números (os ids do núcleo são hexadecimais).
fn id_de(arg: &Value) -> Result<String, String> {
    let id = s(arg, "id");
    if id.is_empty() || id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Item inválido: abra a página de novo.".into());
    }
    Ok(enc(id))
}

impl Janela {
    pub(crate) async fn web_op(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "web_estado" => {
                let ao_vivo = arg["ao_vivo"].as_bool().unwrap_or(false);
                self.api.get(if ao_vivo { "/web?ao_vivo=1" } else { "/web" }).await
            }
            "web_pesquisar" => self.api.post("/web/pesquisas", json!({"tema": s(arg, "tema"), "profundidade": s(arg, "profundidade")})).await,
            "web_pesquisa" => match id_de(arg) {
                Ok(id) => self.api.get(&format!("/web/pesquisas/{id}")).await,
                Err(e) => Err(e),
            },
            "web_pesquisa_cancelar" => match id_de(arg) {
                Ok(id) => self.api.post(&format!("/web/pesquisas/{id}/cancelar"), json!({})).await,
                Err(e) => Err(e),
            },
            "web_notas" => self.api.get("/web/notas").await,
            "web_notas_limpar" => self.api.post("/web/notas/limpar", json!({})).await,
            "web_monitor_criar" => {
                let corpo = json!({"url": s(arg, "url").trim(), "nome": s(arg, "nome"), "intervalo_min": arg["intervalo_min"].as_u64().unwrap_or(360), "trecho": s(arg, "trecho")});
                self.api.post("/web/monitores", corpo).await
            }
            "web_monitor_remover" => match id_de(arg) {
                Ok(id) => self.api.delete(&format!("/web/monitores/{id}")).await,
                Err(e) => Err(e),
            },
            "web_monitor_verificar" => match id_de(arg) {
                Ok(id) => self.api.post(&format!("/web/monitores/{id}/verificar"), json!({})).await,
                Err(e) => Err(e),
            },
            "web_monitor_ligar" => match id_de(arg) {
                Ok(id) => self.api.post(&format!("/web/monitores/{id}/ligar"), json!({"on": arg["on"].as_bool().unwrap_or(true)})).await,
                Err(e) => Err(e),
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_so_alfanumerico() {
        assert_eq!(id_de(&json!({"id": "a1b2c3"})).unwrap(), "a1b2c3");
        assert!(id_de(&json!({"id": "../x"})).is_err());
        assert!(id_de(&json!({"id": ""})).is_err());
        assert!(id_de(&json!({})).is_err());
    }
}
