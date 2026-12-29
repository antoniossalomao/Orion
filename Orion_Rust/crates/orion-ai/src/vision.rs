//! Visão: pergunta sobre uma imagem ao mesmo gateway de modelos (API compatível com a da OpenAI).
//!
//! Uma imagem, uma pergunta, um texto. O texto que volta é conteúdo não confiável
//! (REGRAS.md: conteúdo externo é dado, não instrução). Chave só em cabeçalho; nenhum erro leva a
//! URL nem a chave. A imagem que sai fica no registro de saídas.
//!
//! F03.27: com o modelo de visão deste computador (Moondream 2 ou MiniCPM-V no llama.cpp), ele entra
//! depois dos provedores, como reserva; com "imagens só neste computador", é o único e a imagem não
//! sai do PC (REGRAS.md: tela e imagem só saem do computador com aval).

use crate::gateway::{Endpoint, Event, LocalGenerator};
use futures::StreamExt;
use crate::saidas;
use base64::Engine as _;
use serde_json::{json, Value};
use std::time::Duration;

/// Bytes; imagem maior que isso o provedor gratuito costuma recusar.
pub const MAX_IMAGEM: usize = 6 * 1024 * 1024;
pub const MAX_RESPOSTA: usize = 6000;
pub const PERGUNTA_PADRAO: &str = "Descreva o que você vê, em português, e transcreva o texto legível.";

pub fn mime(ext: &str) -> Option<&'static str> {
    match ext {
        ".jpg" | ".jpeg" => Some("image/jpeg"),
        ".png" => Some("image/png"),
        ".webp" => Some("image/webp"),
        ".gif" => Some("image/gif"),
        _ => None,
    }
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct VisionError(pub String);

/// O modelo de visão deste computador: o mesmo gerador do gateway e o runtime em que ele roda.
#[derive(Clone)]
pub struct VisaoLocal {
    pub gerador: LocalGenerator,
    pub runtime: tokio::runtime::Handle,
}

pub struct Vision {
    pub endpoints: Vec<Endpoint>,
    pub local: Option<VisaoLocal>,
    /// A imagem não sai do computador: só o modelo local responde.
    pub so_local: bool,
}

impl Vision {
    pub fn new(endpoints: Vec<Endpoint>) -> anyhow::Result<Self> {
        anyhow::ensure!(!endpoints.is_empty(), "ao menos um endpoint");
        Ok(Vision { endpoints, local: None, so_local: false })
    }

    /// Provedores (podem faltar) com o modelo local de reserva; `so_local` deixa só ele.
    pub fn com_local(endpoints: Vec<Endpoint>, local: VisaoLocal, so_local: bool) -> Self {
        let endpoints = if so_local { vec![] } else { endpoints };
        Vision { endpoints, local: Some(local), so_local }
    }

    /// Síncrono (as ferramentas rodam fora do laço assíncrono).
    pub fn describe(&self, imagem: &[u8], mime: &str, pergunta: &str) -> Result<String, VisionError> {
        if imagem.is_empty() {
            return Err(VisionError("imagem vazia".into()));
        }
        if imagem.len() > MAX_IMAGEM {
            return Err(VisionError(format!("imagem passa de {} MB", MAX_IMAGEM / 1024 / 1024)));
        }
        let url = format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(imagem));
        let p: String = pergunta.trim().chars().take(2000).collect();
        let mensagens = json!([{"role": "user", "content": [
            {"type": "text", "text": if p.is_empty() { PERGUNTA_PADRAO.to_string() } else { p }},
            {"type": "image_url", "image_url": {"url": url}},
        ]}]);
        let mut falhas = vec![];
        if !self.so_local && !self.endpoints.is_empty() {
            let cliente = reqwest::blocking::Client::new();
            for ep in &self.endpoints {
                match Self::perguntar(&cliente, ep, &mensagens) {
                    Ok(t) => return Ok(t),
                    Err(e) => falhas.push(format!("{}: {e}", ep.name)),
                }
            }
        }
        if let Some(local) = &self.local {
            match Self::perguntar_local(local, mensagens) {
                Ok(t) => return Ok(t),
                Err(e) => falhas.push(format!("local: {e}")),
            }
        }
        Err(VisionError(if falhas.is_empty() { "nenhum endpoint respondeu".into() } else { falhas.join("; ") }))
    }

    /// Roda o gerador local até o fim. Chamado fora do laço assíncrono (ferramentas e rotas usam
    /// `spawn_blocking`); dentro de um worker do runtime, cede o lugar antes de esperar.
    fn perguntar_local(local: &VisaoLocal, mensagens: Value) -> Result<String, VisionError> {
        let msgs: Vec<Value> = mensagens.as_array().cloned().unwrap_or_default();
        let gerador = local.gerador.clone();
        let futuro = async move {
            let mut s = gerador(msgs, Vec::new());
            let mut texto = String::new();
            while let Some(ev) = s.next().await {
                match ev {
                    Ok(Event::TextDelta(t)) => texto.push_str(&t),
                    Ok(Event::ToolCall(_)) => return Err(VisionError("o modelo local tentou usar ferramentas".into())),
                    Ok(Event::Finish { .. }) => {}
                    Err(e) => return Err(VisionError(e.mensagem)),
                }
            }
            Ok(texto)
        };
        let texto = match tokio::runtime::Handle::try_current() {
            Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(|| h.block_on(futuro))?,
            Ok(_) => return Err(VisionError("visão local indisponível neste contexto".into())),
            Err(_) => local.runtime.block_on(futuro)?,
        };
        let texto = texto.trim().to_string();
        if texto.is_empty() {
            return Err(VisionError("resposta vazia do modelo local".into()));
        }
        Ok(texto.chars().take(MAX_RESPOSTA).collect())
    }

    fn perguntar(cliente: &reqwest::blocking::Client, ep: &Endpoint, mensagens: &Value) -> Result<String, VisionError> {
        crate::rede::exigir_url(&ep.base_url).map_err(|e| VisionError(e.to_string()))?; // F27.02
        let corpo = json!({"model": ep.model, "messages": mensagens, "stream": false});
        let txt = corpo.to_string();
        let mut m = saidas::medir("gateway:visao", "vision", &ep.model, txt.len(), "imagem");
        let mut req = cliente
            .post(format!("{}/chat/completions", ep.base_url.trim_end_matches('/')))
            .header("content-type", "application/json")
            .timeout(Duration::from_secs_f64(ep.timeout_s))
            .body(txt);
        if let Some(k) = &ep.api_key {
            req = req.bearer_auth(k);
        }
        // a mensagem do cliente HTTP leva a URL: só o tipo do erro
        let resp = req.send().map_err(|e| VisionError(if e.is_timeout() { "ReadTimeout".into() } else { "ConnectError".into() }))?;
        let status = resp.status().as_u16();
        let bytes = resp.bytes().unwrap_or_default();
        m.bytes_in = bytes.len();
        if status >= 400 {
            return Err(VisionError(format!("HTTP {status}")));
        }
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| VisionError("resposta em formato inesperado".into()))?;
        let c = &v["choices"][0]["message"]["content"];
        let texto = match c {
            Value::String(s) => s.clone(),
            Value::Array(partes) => partes.iter().filter_map(|p| p["text"].as_str()).collect(),
            Value::Null => String::new(),
            _ => return Err(VisionError("resposta em formato inesperado".into())),
        };
        let texto = texto.trim().to_string();
        if texto.is_empty() {
            return Err(VisionError("resposta vazia (o modelo aceita imagem?)".into()));
        }
        m.ok = true;
        Ok(texto.chars().take(MAX_RESPOSTA).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::GatewayError;
    use std::sync::Arc;

    fn gerador(resposta: &'static str) -> LocalGenerator {
        Arc::new(move |messages: Vec<Value>, _tools: Vec<Value>| {
            let tem_imagem = messages[0]["content"].as_array().is_some_and(|p| p.iter().any(|x| x["type"] == "image_url"));
            let ev: Vec<Result<Event, GatewayError>> = if tem_imagem {
                vec![Ok(Event::TextDelta(resposta.into())), Ok(Event::Finish { reason: "stop".into(), endpoint: "local-visao".into(), model: "m".into() })]
            } else {
                vec![Err(GatewayError { mensagem: "sem imagem".into(), tentativas: vec![] })]
            };
            Box::pin(futures::stream::iter(ev))
        })
    }

    /// F03.27: só com o local, a imagem vai ao gerador deste computador, de uma tarefa bloqueante ou
    /// de dentro do runtime.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn so_local_responde_sem_nuvem() {
        let local = VisaoLocal { gerador: gerador("um gato no sofá"), runtime: tokio::runtime::Handle::current() };
        let nuvem = Endpoint::new("gw", "http://127.0.0.1:9/v1", "m");
        let v = Arc::new(Vision::com_local(vec![nuvem], local, true));
        assert!(v.endpoints.is_empty(), "com só local, a nuvem nem entra");
        let v2 = v.clone();
        let t = tokio::task::spawn_blocking(move || v2.describe(b"\x89PNG", "image/png", "")).await.unwrap().unwrap();
        assert_eq!(t, "um gato no sofá");
        assert_eq!(v.describe(b"\x89PNG", "image/png", "o que é?").unwrap(), "um gato no sofá");
    }

    #[test]
    fn sem_runtime_usa_o_guardado() {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let local = VisaoLocal { gerador: gerador("texto"), runtime: rt.handle().clone() };
        let v = Vision::com_local(vec![], local, false);
        assert_eq!(v.describe(b"x", "image/jpeg", "").unwrap(), "texto");
        assert!(v.describe(b"", "image/jpeg", "").is_err());
    }
}
