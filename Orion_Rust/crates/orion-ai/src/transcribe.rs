//! Transcrição de voz por API gratuita (Whisper no Groq).
//!
//! Formato da API de transcrição da OpenAI (`POST /audio/transcriptions`, multipart). A chave vai
//! só no cabeçalho; nenhuma mensagem de erro leva a chave nem a URL. O áudio que sai fica no
//! registro de saídas.

use crate::saidas;
use std::time::Duration;

pub const GROQ: &str = "https://api.groq.com/openai/v1";
/// O limite de download de arquivo do bot do Telegram.
pub const MAX_AUDIO: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct TranscribeError(pub String);

#[derive(Clone)]
pub struct Transcriber {
    local: Option<std::sync::Arc<dyn Fn(Vec<u8>) -> Result<String, TranscribeError> + Send + Sync>>,
    warm: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    key: String,
    url: String,
    provedor: String,
    /// Serviço com API própria (`deepgram`, `assemblyai`, `gladia`, `elevenlabs`); vazio = formato da OpenAI (Groq).
    servico: String,
    model: String,
    language: String,
    timeout: Duration,
}

impl Transcriber {
    pub fn new(api_key: &str, base_url: &str, model: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(!api_key.is_empty(), "chave de transcrição vazia");
        Ok(Transcriber {
            local: None,
            warm: None,
            key: api_key.into(),
            url: format!("{}/audio/transcriptions", base_url.trim_end_matches('/')),
            provedor: saidas::provedor_da_url(base_url, ""),
            servico: String::new(),
            model: model.into(),
            language: "pt".into(),
            timeout: Duration::from_secs(90),
        })
    }

    /// Transcrição por um serviço com API própria (`crate::servicos::MOTORES_STT`).
    pub fn servico(id: &str, api_key: &str, model: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(!api_key.is_empty(), "chave de transcrição vazia");
        anyhow::ensure!(crate::servicos::MOTORES_STT.contains(&id), "serviço de transcrição desconhecido: {id}");
        let mut t = Self::new(api_key, "https://invalido.local/", model)?;
        t.servico = id.into();
        t.provedor = id.into();
        t.url = String::new();
        Ok(t)
    }

    fn remoto_proprio(&self, audio: &[u8], filename: &str, mime: &str) -> Result<String, TranscribeError> {
        crate::servicos::transcrever(&self.servico, &self.key, &self.model, audio, filename, mime, None).map_err(|e| {
            // a mensagem vem do serviço e nunca leva a chave nem a URL
            TranscribeError(format!("a transcrição falhou: {}", e.chars().take(160).collect::<String>()))
        })
    }

    pub fn with_local(local: std::sync::Arc<dyn Fn(Vec<u8>) -> Result<String, TranscribeError> + Send + Sync>, fallback: Option<Self>) -> Self {
        let mut t = fallback.unwrap_or_else(|| Self {
            local: None,
            warm: None,
            key: String::new(),
            url: String::new(),
            provedor: String::new(),
            servico: String::new(),
            model: String::new(),
            language: "pt".into(),
            timeout: Duration::from_secs(90),
        });
        t.local = Some(local);
        t
    }

    /// Quem carrega o modelo local (pesado) registra aqui como aquecê-lo antes do primeiro áudio.
    pub fn with_warm(mut self, warm: std::sync::Arc<dyn Fn() + Send + Sync>) -> Self {
        self.warm = Some(warm);
        self
    }

    /// Carrega o Whisper local em segundo plano (ex.: enquanto o usuário ainda fala), para que o
    /// texto apareça logo depois de parar a gravação. Sem Whisper local não faz nada.
    pub fn prewarm(&self) {
        if let Some(warm) = self.warm.clone() {
            let _ = std::thread::Builder::new().name("orion-stt-warm".into()).spawn(move || warm());
        }
    }

    /// Há Whisper local: transcrever nunca tira o áudio do computador.
    pub fn has_local(&self) -> bool {
        self.local.is_some()
    }

    /// Há chave de transcrição: o áudio PODE ir a um provedor, e isso exige a sua confirmação.
    pub fn has_remote(&self) -> bool {
        !self.key.is_empty()
    }

    pub fn remote_provider(&self) -> &str {
        &self.provedor
    }

    /// Só o Whisper local, sem cair no provedor se ele falhar (REGRAS.md: transcrever mídia é comando seu).
    pub async fn transcribe_local(&self, audio: Vec<u8>) -> Result<String, TranscribeError> {
        Self::checar(&audio)?;
        let Some(local) = self.local.clone() else { return Err(TranscribeError("sem Whisper local configurado".into())) };
        tokio::task::spawn_blocking(move || local(audio)).await.map_err(|_| TranscribeError("transcrição local interrompida".into()))?
    }

    fn checar(audio: &[u8]) -> Result<(), TranscribeError> {
        if audio.is_empty() {
            return Err(TranscribeError("áudio vazio".into()));
        }
        if audio.len() > MAX_AUDIO {
            return Err(TranscribeError("áudio grande demais".into()));
        }
        Ok(())
    }

    fn texto(status: u16, corpo: &[u8]) -> Result<String, TranscribeError> {
        if status >= 400 {
            return Err(TranscribeError(format!("a transcrição falhou (HTTP {status})")));
        }
        let v: serde_json::Value = serde_json::from_slice(corpo).map_err(|_| TranscribeError("resposta da transcrição inválida".into()))?;
        let t = v.get("text").and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
        if t.is_empty() {
            return Err(TranscribeError("não entendi nada neste áudio".into()));
        }
        Ok(t)
    }

    pub async fn transcribe(&self, audio: Vec<u8>, filename: &str, mime: &str) -> Result<String, TranscribeError> {
        Self::checar(&audio)?;
        if let Some(local) = self.local.clone() {
            let input = audio.clone();
            match tokio::task::spawn_blocking(move || local(input)).await.map_err(|_| TranscribeError("transcrição local interrompida".into()))? {
                Ok(t) => return Ok(t),
                Err(e) if self.key.is_empty() => return Err(e),
                Err(_) => {}
            }
        }
        if !self.servico.is_empty() {
            let (eu, nome, tipo) = (self.clone(), filename.to_string(), mime.to_string());
            return tokio::task::spawn_blocking(move || eu.remoto_proprio(&audio, &nome, &tipo)).await.map_err(|_| TranscribeError("transcrição interrompida".into()))?;
        }
        let mut m = saidas::medir(&self.provedor, "transcribe", &self.model, audio.len(), "audio");
        let parte = reqwest::multipart::Part::bytes(audio)
            .file_name(filename.to_string())
            .mime_str(mime)
            .map_err(|_| TranscribeError("tipo de áudio inválido".into()))?;
        let form = reqwest::multipart::Form::new()
            .text("model", self.model.clone())
            .text("language", self.language.clone())
            .text("response_format", "json")
            .text("temperature", "0")
            .part("file", parte);
        crate::rede::exigir_url(&self.url).map_err(|e| TranscribeError(e.to_string()))?; // F27.02
        let r = reqwest::Client::new()
            .post(&self.url)
            .bearer_auth(&self.key)
            .multipart(form)
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|e| TranscribeError(format!("a transcrição falhou: {}", if e.is_timeout() { "ReadTimeout" } else { "ConnectError" })))?;
        let status = r.status().as_u16();
        let corpo = r.bytes().await.unwrap_or_default();
        m.bytes_in = corpo.len();
        let t = Self::texto(status, &corpo)?;
        m.ok = true;
        Ok(t)
    }

    /// Mesma coisa para ferramentas síncronas.
    pub fn transcribe_sync(&self, audio: Vec<u8>, filename: &str, mime: &str) -> Result<String, TranscribeError> {
        Self::checar(&audio)?;
        if let Some(local) = &self.local {
            match local(audio.clone()) {
                Ok(t) => return Ok(t),
                Err(e) if self.key.is_empty() => return Err(e),
                Err(_) => {}
            }
        }
        if !self.servico.is_empty() {
            return self.remoto_proprio(&audio, filename, mime);
        }
        let mut m = saidas::medir(&self.provedor, "transcribe", &self.model, audio.len(), "audio");
        let parte = reqwest::blocking::multipart::Part::bytes(audio)
            .file_name(filename.to_string())
            .mime_str(mime)
            .map_err(|_| TranscribeError("tipo de áudio inválido".into()))?;
        let form = reqwest::blocking::multipart::Form::new()
            .text("model", self.model.clone())
            .text("language", self.language.clone())
            .text("response_format", "json")
            .text("temperature", "0")
            .part("file", parte);
        crate::rede::exigir_url(&self.url).map_err(|e| TranscribeError(e.to_string()))?; // F27.02
        let r = reqwest::blocking::Client::new()
            .post(&self.url)
            .bearer_auth(&self.key)
            .multipart(form)
            .timeout(self.timeout)
            .send()
            .map_err(|e| TranscribeError(format!("a transcrição falhou: {}", if e.is_timeout() { "ReadTimeout" } else { "ConnectError" })))?;
        let status = r.status().as_u16();
        let corpo = r.bytes().unwrap_or_default();
        m.bytes_in = corpo.len();
        let t = Self::texto(status, &corpo)?;
        m.ok = true;
        Ok(t)
    }
}

#[cfg(test)]
mod local_tests {
    use super::*;
    #[tokio::test]
    async fn local_sem_chave_e_sem_rede() {
        let transcriber = Transcriber::with_local(std::sync::Arc::new(|_| Ok("Orion local".into())), None);
        assert_eq!(transcriber.transcribe(vec![1], "a.wav", "audio/wav").await.unwrap(), "Orion local");
        let transcriber = Transcriber::with_local(std::sync::Arc::new(|_| Err(TranscribeError("falha local".into()))), None);
        assert_eq!(transcriber.transcribe(vec![1], "a.wav", "audio/wav").await.unwrap_err().0, "falha local");
        assert_eq!(transcriber.transcribe_sync(vec![1], "a.wav", "audio/wav").unwrap_err().0, "falha local");
    }
}
