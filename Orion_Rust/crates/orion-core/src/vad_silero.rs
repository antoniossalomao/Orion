//! VAD neural Silero na escuta (F15.05; REGRAS.md: palavra de ativação só abre o microfone; detecção
//! local). O modelo é conferido pelo SHA-256 do catálogo antes da carga e roda na CPU, no próprio
//! computador; sem modelo ou sem motor ONNX, a escuta segue com o VAD de energia.
use crate::wake::{SpeechVad, FRAME_BYTES};
use std::path::Path;

/// Nome do arquivo do modelo no catálogo fixado (`orion-local`).
pub const MODEL_FILE: &str = "silero_vad.onnx";

pub struct Silero {
    vad: orion_voice::SileroVad,
    gate: orion_voice::SpeechGate,
}

impl Silero {
    /// CPU de propósito: o modelo tem ~2 MB e roda em ~1 ms por quadro; a GPU só somaria latência.
    pub fn load(model: &Path) -> Result<Self, String> {
        if model.file_name().and_then(|n| n.to_str()) != Some(MODEL_FILE) {
            return Err(format!("use o {MODEL_FILE} do catálogo"));
        }
        if !crate::vision_runtime::runtime_disponivel(model) {
            return Err("motor ONNX (onnxruntime) não instalado".into());
        }
        let session = crate::vision_runtime::cpu_session(model)?;
        let vad = orion_voice::SileroVad::new(session).map_err(|e| e.to_string())?;
        Ok(Self { vad, gate: orion_voice::SpeechGate::default() })
    }
}

impl SpeechVad for Silero {
    fn reset(&mut self) {
        self.vad.reset();
        self.gate.reset();
    }
    fn speech(&mut self, frame: &[u8]) -> Result<bool, String> {
        if frame.len() != FRAME_BYTES {
            return Err("quadro de áudio com tamanho inesperado".into());
        }
        let pcm: Vec<i16> = frame.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let probability = self.vad.probability(&pcm).map_err(|e| e.to_string())?;
        Ok(self.gate.feed(probability))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_aceita_o_modelo_do_catalogo() {
        assert!(Silero::load(Path::new("outro.onnx")).is_err());
        let ausente = std::env::temp_dir().join("orion-sem-silero").join(MODEL_FILE);
        assert!(Silero::load(&ausente).is_err());
    }

    /// Com o modelo do catálogo e o motor ONNX na mesma pasta (o CI não baixa pesos):
    /// `ORION_TEST_SILERO_MODEL=<pasta>/silero_vad.onnx`, com `onnxruntime` ao lado.
    #[test]
    fn silero_instalado_confere_hash_e_ouve_silencio() {
        let Some(model) = std::env::var_os("ORION_TEST_SILERO_MODEL") else { return };
        let mut vad = Silero::load(Path::new(&model)).expect("Silero carregado");
        let silencio = vec![0u8; FRAME_BYTES];
        assert!((0..20).all(|_| vad.speech(&silencio) == Ok(false)));
        assert!(vad.speech(&silencio[..10]).is_err());
        assert_eq!(vad.name(), "silero");
    }
}
