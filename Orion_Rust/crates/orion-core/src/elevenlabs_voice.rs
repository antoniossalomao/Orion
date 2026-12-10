//! Voz do Orion pelo ElevenLabs (alternativa ao Gemini TTS; `ORION_VOICE_TTS_ENGINE=elevenlabs`).
//!
//! A chave é `ORION_KEY_ELEVENLABS` (cofre do SO ou ambiente). O texto sai para o ElevenLabs e
//! entra no registro de saída sem o conteúdo (REGRAS.md: toda saída de dado fica registrada).
//! Se falhar, quem chama cai na voz local, como acontece com o Gemini.

use crate::voice::{falavel, SpeakError, Speaker, MAX_TTS_CHARS};
use futures::future::BoxFuture;

pub const SECRET_NAME: &str = "ORION_KEY_ELEVENLABS";

pub struct ElevenLabsSpeaker {
    voice: String,
    model: String,
    base: Option<String>,
    key: Box<dyn Fn() -> Option<String> + Send + Sync>,
}

impl ElevenLabsSpeaker {
    pub fn new(voice: &str) -> Self {
        Self::with_parts(voice, orion_ai::servicos::ELEVENLABS_MODELO, None, Box::new(|| orion_ai::secrets::get_secret(SECRET_NAME).filter(|k| !k.trim().is_empty())))
    }

    pub fn with_parts(voice: &str, model: &str, base: Option<String>, key: Box<dyn Fn() -> Option<String> + Send + Sync>) -> Self {
        ElevenLabsSpeaker { voice: voice.into(), model: model.into(), base, key }
    }
}

impl Speaker for ElevenLabsSpeaker {
    fn synthesize<'a>(&'a self, text: &'a str) -> BoxFuture<'a, Result<Vec<u8>, SpeakError>> {
        Box::pin(async move {
            let clean = falavel(text, MAX_TTS_CHARS);
            if clean.is_empty() {
                return Err(SpeakError("texto vazio para síntese".into()));
            }
            let Some(key) = (self.key)() else {
                return Err(SpeakError("falta a chave do ElevenLabs (ORION_KEY_ELEVENLABS).".into()));
            };
            let (voice, model, base) = (self.voice.clone(), self.model.clone(), self.base.clone());
            let pcm = tokio::task::spawn_blocking(move || orion_ai::servicos::elevenlabs_falar(&key, &voice, &model, &clean, base.as_deref()))
                .await
                .map_err(|_| SpeakError("síntese interrompida".into()))?
                .map_err(SpeakError)?;
            crate::gemini_voice::to_wav(&pcm, &format!("audio/L16;rate={}", orion_ai::servicos::ELEVENLABS_PCM_HZ)).map(|(wav, _)| wav).ok_or_else(|| SpeakError("áudio do ElevenLabs inválido".into()))
        })
    }
}
