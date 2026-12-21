//! VAD neural Silero (F15.05; REGRAS.md: palavra de ativação só abre o microfone; detecção local).
//!
//! O modelo `silero_vad.onnx` roda no próprio computador, sobre o quadro de 32 ms que já existe, e
//! devolve só uma probabilidade de fala: nenhum áudio é guardado, enviado ou registrado aqui. Quem cria a
//! sessão ONNX (e confere o SHA-256 do modelo) é o `orion-core`; sem modelo ou sem motor, a escuta segue
//! com o VAD de energia.
use crate::{FRAME, RATE};
use anyhow::{anyhow, ensure, Context};

/// Amostras do quadro anterior que o Silero v5/v6 espera na frente de cada quadro de 512 (16 kHz).
pub const SILERO_CONTEXT: usize = 64;
const STATE_LEN: usize = 2 * 128;

/// Sessão do Silero com o estado recorrente entre quadros. Um por fluxo de áudio.
pub struct SileroVad {
    session: ort::session::Session,
    state: Vec<f32>,
    context: Vec<f32>,
}

impl SileroVad {
    /// Confere se a sessão tem as entradas e saídas do Silero antes de usar.
    pub fn new(session: ort::session::Session) -> anyhow::Result<Self> {
        let has = |names: &[&str], wanted: &str| names.contains(&wanted);
        let inputs: Vec<&str> = session.inputs().iter().map(|i| i.name()).collect();
        let outputs: Vec<&str> = session.outputs().iter().map(|o| o.name()).collect();
        ensure!(
            has(&inputs, "input") && has(&inputs, "state") && has(&inputs, "sr") && has(&outputs, "output") && has(&outputs, "stateN"),
            "modelo não é o Silero VAD esperado"
        );
        Ok(Self { session, state: vec![0.0; STATE_LEN], context: vec![0.0; SILERO_CONTEXT] })
    }

    /// Zera o estado recorrente (novo trecho de áudio, microfone reaberto).
    pub fn reset(&mut self) {
        self.state.iter_mut().for_each(|v| *v = 0.0);
        self.context.iter_mut().for_each(|v| *v = 0.0);
    }

    /// Probabilidade de fala (0..1) de um quadro int16 mono 16 kHz de 512 amostras.
    pub fn probability(&mut self, frame: &[i16]) -> anyhow::Result<f32> {
        ensure!(frame.len() == FRAME, "quadro do VAD precisa de {FRAME} amostras");
        let mut input = Vec::with_capacity(SILERO_CONTEXT + FRAME);
        input.extend_from_slice(&self.context);
        input.extend(frame.iter().map(|v| *v as f32 / 32768.0));
        self.context.copy_from_slice(&input[FRAME..]);
        let audio = ort::value::Tensor::from_array(([1usize, SILERO_CONTEXT + FRAME], input)).map_err(|e| anyhow!("{e}"))?;
        let state = ort::value::Tensor::from_array(([2usize, 1, 128], self.state.clone())).map_err(|e| anyhow!("{e}"))?;
        let rate = ort::value::Tensor::from_array(((), vec![RATE as i64])).map_err(|e| anyhow!("{e}"))?;
        let out = self.session.run(ort::inputs!["input" => audio, "state" => state, "sr" => rate]).map_err(|e| anyhow!("{e}"))?;
        let (_, prob) = out.get("output").context("saída do Silero ausente")?.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let (_, next) = out.get("stateN").context("estado do Silero ausente")?.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        ensure!(next.len() == STATE_LEN && !prob.is_empty(), "saída do Silero com formato inesperado");
        self.state.copy_from_slice(next);
        Ok(prob[0].clamp(0.0, 1.0))
    }
}

/// Liga a fala com probabilidade alta sustentada e só desliga quando ela cai bem abaixo: um quadro
/// mais baixo no meio da palavra não corta o trecho, e um estalo isolado não abre (histerese).
#[derive(Debug, Clone)]
pub struct SpeechGate {
    onset: f32,
    release: f32,
    onset_frames: usize,
    run: usize,
    speaking: bool,
}

impl Default for SpeechGate {
    /// 0,65 por 3 quadros (96 ms) para entrar; abaixo de 0,35 para sair.
    fn default() -> Self {
        Self::new(0.65, 0.35, 3)
    }
}

impl SpeechGate {
    pub fn new(onset: f32, release: f32, onset_frames: usize) -> Self {
        Self { onset, release: release.min(onset), onset_frames: onset_frames.max(1), run: 0, speaking: false }
    }
    pub fn reset(&mut self) {
        self.run = 0;
        self.speaking = false;
    }
    /// Recebe a probabilidade do quadro e diz se ele conta como fala.
    pub fn feed(&mut self, probability: f32) -> bool {
        if self.speaking {
            if probability < self.release {
                self.speaking = false;
                self.run = 0;
            }
        } else if probability >= self.onset {
            self.run += 1;
            self.speaking = self.run >= self.onset_frames;
        } else {
            self.run = 0;
        }
        self.speaking
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estalo_isolado_nao_abre_a_fala() {
        let mut gate = SpeechGate::default();
        assert!(!gate.feed(0.99));
        assert!(!gate.feed(0.1));
        assert!(!gate.feed(0.99));
        assert!(!gate.feed(0.99));
        assert!(gate.feed(0.99));
    }

    #[test]
    fn queda_curta_no_meio_da_palavra_nao_corta() {
        let mut gate = SpeechGate::default();
        for _ in 0..3 {
            gate.feed(0.9);
        }
        assert!(gate.feed(0.5));
        assert!(gate.feed(0.4));
        assert!(!gate.feed(0.2));
        assert!(!gate.feed(0.6));
        gate.reset();
        assert!(!gate.feed(0.9));
    }

    /// Mesmo sinal que a referência em Python (`onnxruntime` oficial com o laço do pacote `silero-vad`):
    /// tom com harmônicos modulado, parecido com voz, mais ruído. Prova contexto de 64 amostras e estado.
    fn pseudo_voz() -> Vec<i16> {
        let mut seed: u64 = 12345;
        (0..FRAME * 24)
            .map(|n| {
                seed = (seed * 1103515245 + 12345) % (1 << 31);
                let noise = (seed as f64 / (1u64 << 31) as f64 - 0.5) * 600.0;
                let t = n as f64 / RATE as f64;
                let f0 = 140.0 + 20.0 * (2.0 * std::f64::consts::PI * 3.0 * t).sin();
                let env = 0.5 + 0.5 * (2.0 * std::f64::consts::PI * 2.0 * t).sin();
                let v: f64 = (1..8).map(|k| (2.0 * std::f64::consts::PI * f0 * k as f64 * t).sin() / k as f64).sum::<f64>() * 6000.0 * env;
                (v + noise).trunc().clamp(-32768.0, 32767.0) as i16
            })
            .collect()
    }

    /// Roda só com o modelo e o motor apontados no ambiente (o CI não baixa pesos):
    /// `ORION_TEST_SILERO_MODEL=.../silero_vad.onnx ORION_TEST_ORT_LIB=.../libonnxruntime.so`.
    #[test]
    fn silero_real_bate_com_a_referencia() {
        let (Some(model), Some(lib)) = (std::env::var_os("ORION_TEST_SILERO_MODEL"), std::env::var_os("ORION_TEST_ORT_LIB")) else {
            return;
        };
        let env = ort::init_from(std::path::PathBuf::from(lib)).expect("motor ONNX").with_name("teste-vad").build().unwrap();
        let session = ort::session::Session::builder(&env).unwrap().commit_from_file(model).unwrap();
        let mut vad = SileroVad::new(session).unwrap();
        let reference = [
            0.9678, 0.9861, 0.9595, 0.9575, 0.9898, 0.994, 0.9947, 0.9844, 0.979, 0.9739, 0.9744, 0.9114, 0.4474, 0.5604, 0.429, 0.3654, 0.3305, 0.3639,
            0.8258, 0.4392, 0.5361, 0.6469, 0.8323, 0.9236,
        ];
        for (frame, expected) in pseudo_voz().chunks_exact(FRAME).zip(reference) {
            let p = vad.probability(frame).unwrap();
            assert!((p - expected).abs() < 0.01, "probabilidade {p}, referência {expected}");
        }
        vad.reset();
        let quiet = (0..30).map(|_| vad.probability(&[0; FRAME]).unwrap()).fold(0.0f32, f32::max);
        assert!(quiet < 0.2, "silêncio deu {quiet}");
        assert!(vad.probability(&[0; 10]).is_err());
    }
}
