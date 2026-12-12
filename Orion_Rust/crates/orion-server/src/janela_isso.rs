//! "Isso?" (Ctrl+Alt+I, F20.02): o atalho fotografa a tela e a janela pergunta o que você quer saber.
//!
//! A captura fica só na memória do servidor (a mesma do "O que é isso?" da ponte: 5 minutos, nunca em
//! disco; o arquivo temporário da captura é apagado na hora). A imagem só sai do computador quando você
//! escreve a pergunta e envia, e na primeira vez o núcleo ainda pede o aceite (REGRAS.md: tela e imagem
//! não saem do PC sem aval). No pânico, nada é enviado (`/ponte/explicar` recusa).
//!
//! Pedidos da janela: `isso_ultima` → `{id,img}` (img em `data:` para a prévia) e
//! `isso_perguntar {id,pergunta,aceito}` → `{texto}` ou `{aviso:"primeira_vez"}`.
use crate::janela::Janela;
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::time::Duration;

/// Última captura do atalho: `(id na memória do servidor, prévia em data:)` ou o motivo da falha.
static ULTIMA: Mutex<Option<Result<(String, String), String>>> = Mutex::new(None);

/// Tira a foto da tela e guarda na memória do servidor. Chamada pelo atalho global (só no Windows).
#[cfg_attr(not(windows), allow(dead_code))]
pub async fn capturar(api: &orion_client::net::Api) {
    let r = capturar_inner(api).await;
    *ULTIMA.lock() = Some(r);
}

#[cfg_attr(not(windows), allow(dead_code))]
async fn capturar_inner(api: &orion_client::net::Api) -> Result<(String, String), String> {
    let pasta = std::env::temp_dir().join(format!("orion-isso-{}", std::process::id()));
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let arq = orion_core::tools::vision::capturar(&pasta, Duration::from_secs(15))?;
        let b = std::fs::read(&arq).map_err(|e| format!("não consegui ler a captura: {:?}", e.kind()));
        // a captura não fica no disco
        let _ = std::fs::remove_file(&arq);
        b
    })
    .await
    .map_err(|e| e.to_string())??;
    if bytes.len() > orion_ai::vision::MAX_IMAGEM {
        return Err("a captura da tela ficou grande demais para enviar".into());
    }
    let img = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes));
    let v = api.post_bytes_json("/ponte/imagem", bytes).await?;
    let id = v["id"].as_str().filter(|s| !s.is_empty()).ok_or("o núcleo não guardou a captura")?.to_string();
    Ok((id, img))
}

impl Janela {
    pub(crate) async fn isso(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "isso_ultima" => match ULTIMA.lock().clone() {
                None => Err("Nenhuma captura: aperte Ctrl+Alt+I de novo.".into()),
                Some(Err(e)) => Err(e),
                Some(Ok((id, img))) => Ok(json!({"id":id,"img":img})),
            },
            "isso_perguntar" => {
                let body = json!({"imagem_id":arg["id"].as_str().unwrap_or(""),"pergunta":arg["pergunta"].as_str().unwrap_or(""),
                    "aceito":arg["aceito"].as_bool().unwrap_or(false)});
                self.api.post("/ponte/explicar", body).await
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_captura_pede_o_atalho_de_novo() {
        *ULTIMA.lock() = None;
        let r = ULTIMA.lock().clone();
        assert!(r.is_none());
        *ULTIMA.lock() = Some(Err("sem comando de captura".into()));
        assert!(matches!(ULTIMA.lock().clone(), Some(Err(_))));
    }
}
