//! Reconhecedor de fala do modo ao vivo (F28 voz): Whisper (padrão, como antes) ou Parakeet TDT 0.6B v3, os
//! dois no computador. Um só fica carregado por sessão, dentro da thread do reconhecedor
//! ([`super::voz::reconhecedor`]); nada sai do computador (REGRAS.md: áudio só existe no quadro atual).

use super::voz::ConfigVoz;

/// Qual reconhecedor a voz contínua usa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Motor {
    #[default]
    Whisper,
    Parakeet,
}

impl Motor {
    /// Valor das Configurações (`live_mode_stt`): `whisper` (padrão) ou `parakeet`.
    pub fn de_texto(v: &str) -> Self {
        match v.trim().to_lowercase().as_str() {
            "parakeet" => Self::Parakeet,
            _ => Self::Whisper,
        }
    }

    pub fn texto(self) -> &'static str {
        match self {
            Self::Whisper => "whisper",
            Self::Parakeet => "parakeet",
        }
    }
}

/// Transcreve PCM int16 mono 16 kHz.
pub trait Reconhecedor {
    fn transcrever(&mut self, pcm: &[u8]) -> Result<String, String>;
}

/// Confere, antes de ligar a escuta, se o modelo escolhido está no lugar (erro curto para a tela).
pub fn conferir(cfg: &ConfigVoz) -> Result<(), String> {
    match cfg.motor {
        Motor::Whisper => cfg.whisper.as_ref().filter(|p| p.is_file()).map(|_| ()).ok_or_else(|| "falta o modelo Whisper: baixe-o na tela Modelos".to_string()),
        Motor::Parakeet => {
            let dir = cfg.parakeet.as_deref().ok_or("escolha a pasta do Parakeet em Configurações › Modo ao vivo")?;
            super::parakeet::Arquivos::achar(dir).map(|_| ())
        }
    }
}

/// Carrega o reconhecedor escolhido (na thread que vai usá-lo).
pub fn carregar(cfg: &ConfigVoz) -> Result<Box<dyn Reconhecedor>, String> {
    conferir(cfg)?;
    match cfg.motor {
        Motor::Parakeet => {
            let dir = cfg.parakeet.as_deref().ok_or("falta a pasta do Parakeet")?;
            Ok(Box::new(super::parakeet::Parakeet::carregar(dir, cfg.gpu)?))
        }
        Motor::Whisper => whisper(cfg),
    }
}

#[cfg(windows)]
fn whisper(cfg: &ConfigVoz) -> Result<Box<dyn Reconhecedor>, String> {
    let p = cfg.whisper.as_deref().ok_or("falta o modelo Whisper")?;
    let w = orion_voice::LocalWhisper::load(p, cfg.gpu).map_err(|e| format!("Whisper local indisponível: {e}"))?;
    Ok(Box::new(Whisper(w)))
}

#[cfg(not(windows))]
fn whisper(_: &ConfigVoz) -> Result<Box<dyn Reconhecedor>, String> {
    Err("o Whisper local só roda no Windows".into())
}

#[cfg(windows)]
struct Whisper(orion_voice::LocalWhisper);

#[cfg(windows)]
impl Reconhecedor for Whisper {
    fn transcrever(&mut self, pcm: &[u8]) -> Result<String, String> {
        let r = if pcm.len() / 2 <= orion_voice::RATE as usize * 28 { self.0.transcribe_short(pcm) } else { self.0.transcribe(crate::wake::pcm_para_wav(pcm, orion_voice::RATE)) };
        r.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn motor_padrao_e_whisper() {
        assert_eq!(Motor::default(), Motor::Whisper);
        assert_eq!(Motor::de_texto("Parakeet"), Motor::Parakeet);
        assert_eq!(Motor::de_texto("qualquer"), Motor::Whisper);
        assert_eq!(Motor::de_texto(Motor::Parakeet.texto()), Motor::Parakeet);
    }

    #[test]
    fn conferir_diz_o_que_falta() {
        let cfg = ConfigVoz::default();
        assert!(conferir(&cfg).unwrap_err().contains("Whisper"));
        let cfg = ConfigVoz { motor: Motor::Parakeet, ..Default::default() };
        assert!(conferir(&cfg).unwrap_err().contains("Parakeet"));
        let vazia = tempfile::tempdir().unwrap();
        let cfg = ConfigVoz { motor: Motor::Parakeet, parakeet: Some(vazia.path().to_path_buf()), ..Default::default() };
        assert!(conferir(&cfg).is_err());
    }
}
