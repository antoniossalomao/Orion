//! Voz contínua do modo ao vivo (F28.06 e F28.07), no computador: microfone → detector de fala (Silero, ou
//! energia sem ele) → Whisper local em pedaços durante a fala. O modelo fica carregado a sessão inteira.
//!
//! - Durante a fala sai o texto parcial a cada ~0,7 s; o núcleo só age nele com comando reversível.
//! - No fim da fala (silêncio de 0,6 s) sai o texto final, com a hora em que a fala acabou, para a medição.
//! - Fala sua sustentada enquanto o Orion fala interrompe a fala dele (barge-in).
//!
//! O áudio só existe no quadro atual e no trecho da frase em memória: nada vai para o disco nem sai do
//! computador (REGRAS.md: áudio só existe no quadro atual; captura e voz começam desligadas).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

/// Quadros de 32 ms (512 amostras a 16 kHz).
pub const QUADRO_MS: u64 = 32;
/// Silêncio que fecha a frase.
pub const SILENCIO_FIM_MS: u64 = 600;
/// Novo áudio de fala entre dois textos parciais.
pub const PARCIAL_MS: u64 = 700;
/// Frase mais longa que isto é cortada e transcrita assim mesmo.
pub const FRASE_MAX_MS: u64 = 20_000;
/// Fala mais curta que isto é descartada (estalo, tosse).
pub const FRASE_MIN_MS: u64 = 250;

/// O que a escuta manda ao núcleo.
#[derive(Debug, Clone)]
pub enum Ouvido {
    /// Começou a falar (o núcleo mostra "ouvindo" e pode interromper a fala do Orion).
    Inicio,
    Parcial(String),
    Final { texto: String, fim_da_fala: Instant },
    /// O microfone caiu ou o modelo falhou; a sessão segue por texto.
    Erro(String),
}

/// Onde achar os modelos e o microfone.
#[derive(Debug, Clone, Default)]
pub struct ConfigVoz {
    pub whisper: Option<PathBuf>,
    pub silero: Option<PathBuf>,
    pub gpu: bool,
    pub microfone: String,
}

/// Contagem de quadros para a frase (parte pura, testada fora do Windows).
#[derive(Debug, Default)]
pub struct Frase {
    pub pcm: Vec<u8>,
    falando: bool,
    silencio: u64,
    desde_parcial: u64,
    pub inicio: Option<Instant>,
    ultimo_som: Option<Instant>,
}

/// O que fazer depois de um quadro.
#[derive(Debug, PartialEq, Eq)]
pub enum Passo {
    Nada,
    Comecou,
    Parcial,
    Fechou,
    Descartar,
}

impl Frase {
    pub fn quadro(&mut self, pcm: &[u8], fala: bool, agora: Instant) -> Passo {
        if fala {
            let comecou = !self.falando;
            self.falando = true;
            self.silencio = 0;
            self.ultimo_som = Some(agora);
            self.inicio.get_or_insert(agora);
            self.pcm.extend_from_slice(pcm);
            self.desde_parcial += QUADRO_MS;
            if comecou {
                return Passo::Comecou;
            }
            if self.ms() >= FRASE_MAX_MS {
                return Passo::Fechou;
            }
            if self.desde_parcial >= PARCIAL_MS {
                self.desde_parcial = 0;
                return Passo::Parcial;
            }
            return Passo::Nada;
        }
        if !self.falando {
            return Passo::Nada;
        }
        // o silêncio curto fica na frase (respiração entre palavras)
        self.pcm.extend_from_slice(pcm);
        self.silencio += QUADRO_MS;
        if self.silencio >= SILENCIO_FIM_MS {
            return if self.ms().saturating_sub(self.silencio) < FRASE_MIN_MS { Passo::Descartar } else { Passo::Fechou };
        }
        Passo::Nada
    }

    pub fn ms(&self) -> u64 {
        (self.pcm.len() as u64 / 2) * 1000 / orion_voice::RATE as u64
    }

    /// Hora em que a fala acabou (antes do silêncio que fechou a frase).
    pub fn fim_da_fala(&self) -> Instant {
        self.ultimo_som.unwrap_or_else(Instant::now)
    }

    pub fn limpar(&mut self) {
        *self = Self::default();
    }
}

/// Liga a escuta numa thread própria. `parar` encerra; `orion_falando` diz se a fala do Orion está tocando
/// (aí só a fala sustentada conta, e ela chama `interromper`).
#[cfg(windows)]
/// `nivel`: volume do microfone de 0 a 1 (bits de `f32`), para a bolinha do topo reagir à sua voz.
pub fn ouvir(cfg: ConfigVoz, parar: Arc<AtomicBool>, orion_falando: Arc<AtomicBool>, nivel: Arc<std::sync::atomic::AtomicU32>, interromper: Arc<dyn Fn() + Send + Sync>, ao_ouvir: Arc<dyn Fn(Ouvido) + Send + Sync>) -> Result<(), String> {
    let whisper = cfg.whisper.clone().filter(|p| p.is_file()).ok_or("falta o modelo Whisper: baixe-o na tela Modelos")?;
    std::thread::Builder::new()
        .name("orion-ao-vivo-voz".into())
        .spawn(move || {
            let stt = match orion_voice::LocalWhisper::load(&whisper, cfg.gpu) {
                Ok(s) => s,
                Err(e) => return ao_ouvir(Ouvido::Erro(format!("Whisper local indisponível: {e}"))),
            };
            // aquecimento: a primeira transcrição paga a preparação do modelo; meio segundo de silêncio agora
            // tira essa espera da sua primeira frase
            let _ = stt.transcribe_short(&vec![0u8; 16_000]);
            let mut vad: Option<crate::vad_silero::Silero> = cfg.silero.as_deref().and_then(|p| crate::vad_silero::Silero::load(p).ok());
            let mic = match orion_voice::Microphone::open(&cfg.microfone) {
                Ok(m) => m,
                Err(e) => return ao_ouvir(Ouvido::Erro(format!("microfone indisponível: {e}"))),
            };
            // sem Silero, a energia calibrada no primeiro meio segundo
            let mut energia: Option<orion_voice::EnergyVad> = None;
            let mut calibrando: Vec<i16> = Vec::new();
            let mut frase = Frase::default();
            let mut barge = orion_voice::BargeInGate::new(900.0);
            while !parar.load(Ordering::SeqCst) {
                let Some(q) = mic.read_frame() else {
                    if parar.load(Ordering::SeqCst) {
                        break;
                    }
                    // sem quadro em 250 ms: o microfone pode ter caído
                    continue;
                };
                let amostras: Vec<i16> = q.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                nivel.store(volume(&amostras).to_bits(), Ordering::Relaxed);
                let fala = match vad.as_mut() {
                    Some(v) => {
                        use crate::wake::SpeechVad;
                        v.speech(&q).unwrap_or(false)
                    }
                    None => match &energia {
                        Some(e) => e.speech(&amostras),
                        None => {
                            calibrando.extend_from_slice(&amostras);
                            if calibrando.len() >= orion_voice::RATE as usize / 2 {
                                energia = Some(orion_voice::EnergyVad::calibrated(&calibrando));
                            }
                            false
                        }
                    },
                };
                if orion_falando.load(Ordering::SeqCst) {
                    // enquanto o Orion fala, o microfone ouve a própria voz dele: só fala sua sustentada interrompe
                    if fala && barge.feed(&amostras) {
                        interromper();
                    } else if !fala {
                        barge.feed(&[0; orion_voice::FRAME]);
                    }
                    frase.limpar();
                    continue;
                }
                match frase.quadro(&q, fala, Instant::now()) {
                    Passo::Nada => {}
                    Passo::Comecou => ao_ouvir(Ouvido::Inicio),
                    Passo::Parcial => {
                        if let Ok(t) = stt.transcribe_short(&frase.pcm) {
                            if !t.trim().is_empty() {
                                ao_ouvir(Ouvido::Parcial(t));
                            }
                        }
                    }
                    Passo::Descartar => frase.limpar(),
                    Passo::Fechou => {
                        let fim = frase.fim_da_fala();
                        let pcm = std::mem::take(&mut frase.pcm);
                        frase.limpar();
                        let texto = if pcm.len() / 2 <= orion_voice::RATE as usize * 28 {
                            stt.transcribe_short(&pcm)
                        } else {
                            stt.transcribe(crate::wake::pcm_para_wav(&pcm, orion_voice::RATE))
                        };
                        match texto {
                            Ok(t) if !t.trim().is_empty() && !alucinacao(&t) => ao_ouvir(Ouvido::Final { texto: t, fim_da_fala: fim }),
                            Ok(_) => {}
                            Err(e) => ao_ouvir(Ouvido::Erro(format!("transcrição falhou: {e}"))),
                        }
                    }
                }
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn ouvir(_: ConfigVoz, _: Arc<AtomicBool>, _: Arc<AtomicBool>, _: Arc<std::sync::atomic::AtomicU32>, _: Arc<dyn Fn() + Send + Sync>, _: Arc<dyn Fn(Ouvido) + Send + Sync>) -> Result<(), String> {
    Err("voz contínua só no Windows; a sessão segue por texto".into())
}

/// Volume de 0 a 1 do quadro (RMS com ganho, para a fala normal chegar perto de 0,6).
pub fn volume(amostras: &[i16]) -> f32 {
    if amostras.is_empty() {
        return 0.0;
    }
    let soma: f64 = amostras.iter().map(|a| (*a as f64) * (*a as f64)).sum();
    let rms = (soma / amostras.len() as f64).sqrt() / 32768.0;
    ((rms * 8.0).sqrt() as f32).clamp(0.0, 1.0)
}

/// Frases que o Whisper inventa no silêncio ou no ruído (legendas de vídeo do treino).
pub fn alucinacao(t: &str) -> bool {
    let n = crate::tools::apps::model::sem_acento(t.trim().trim_matches(|c: char| !c.is_alphanumeric()));
    ["legendas pela comunidade amara.org", "obrigado por assistir", "inscreva-se no canal", "legenda adriana zanotto", "subtitles by the amara.org community"].iter().any(|a| n == *a) || n.chars().filter(|c| c.is_alphanumeric()).count() < 2
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Duration;

    const Q: [u8; 1024] = [0; 1024];

    #[test]
    fn frase_comeca_manda_parcial_e_fecha_no_silencio() {
        let mut f = Frase::default();
        let t = Instant::now();
        assert_eq!(f.quadro(&Q, false, t), Passo::Nada);
        assert_eq!(f.quadro(&Q, true, t), Passo::Comecou);
        let mut parciais = 0;
        for i in 0..40 {
            if f.quadro(&Q, true, t + Duration::from_millis(32 * i)) == Passo::Parcial {
                parciais += 1;
            }
        }
        assert!(parciais >= 1, "parcial durante a fala");
        let mut fechou = false;
        for _ in 0..(SILENCIO_FIM_MS / QUADRO_MS + 1) {
            if f.quadro(&Q, false, t) == Passo::Fechou {
                fechou = true;
                break;
            }
        }
        assert!(fechou);
    }

    #[test]
    fn estalo_curto_e_descartado() {
        let mut f = Frase::default();
        let t = Instant::now();
        assert_eq!(f.quadro(&Q, true, t), Passo::Comecou);
        let mut ultimo = Passo::Nada;
        for _ in 0..(SILENCIO_FIM_MS / QUADRO_MS + 1) {
            ultimo = f.quadro(&Q, false, t);
            if ultimo != Passo::Nada {
                break;
            }
        }
        assert_eq!(ultimo, Passo::Descartar);
    }

    #[test]
    fn texto_inventado_no_silencio_nao_vira_pedido() {
        assert!(alucinacao("Obrigado por assistir."));
        assert!(alucinacao("."));
        assert!(!alucinacao("clica em salvar"));
    }
}
