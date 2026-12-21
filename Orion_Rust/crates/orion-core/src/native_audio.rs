//! Adaptadores Windows (REGRAS.md: opt-in não liga sozinho; toda saída de dado fica registrada).
use crate::wake::{AudioSource, Detector};
use parking_lot::Mutex;
use std::{path::Path, sync::Arc};

pub struct CpalSource(Option<orion_voice::Microphone>);
impl CpalSource {
    pub fn open(device: &str) -> Result<Self, String> {
        orion_voice::Microphone::open(device).map(|mic| Self(Some(mic))).map_err(|e| e.to_string())
    }
}
impl AudioSource for CpalSource {
    fn read_frame(&mut self) -> Option<Vec<u8>> {
        self.0.as_ref()?.read_frame()
    }
    fn close(&mut self) {
        self.0.take();
    }
}
pub struct OpenWakeWord(orion_voice::OrionWake);
impl OpenWakeWord {
    pub fn load(path: &Path, threshold: f32) -> Result<Self, String> {
        orion_voice::OrionWake::load(path, threshold).map(Self).map_err(|e| e.to_string())
    }
    /// Aceita o bundle ainda candidato: só para o comando explícito de homologação (F15.06).
    pub fn for_homologation(path: &Path) -> Result<Self, String> {
        orion_voice::OrionWake::load_for_calibration(path).map(Self).map_err(|e| e.to_string())
    }
}
impl Detector for OpenWakeWord {
    fn reset(&mut self) {
        self.0.reset()
    }
    fn feed(&mut self, pcm: &[u8]) -> bool {
        self.0.feed(pcm)
    }
    fn name(&self) -> &'static str {
        "openwakeword"
    }
}

/// Etapa de confirmação da cascata (F15.06): o mesmo Whisper base da palavra, só nos ~2 s apontados.
pub fn whisper_confirmation(model: &Path, gpu: bool) -> Result<crate::wake_whisper::Transcribe, String> {
    if !model.is_file() {
        return Err("modelo Whisper da palavra ausente".to_string());
    }
    let whisper = Arc::new(orion_voice::LocalWhisper::load(model, gpu).map_err(|e| e.to_string())?);
    Ok(Arc::new(move |pcm: &[u8]| whisper.transcribe_short(pcm).ok()))
}

/// Palavra "Orion" por Whisper local (modelo `base` quantizado): sem treino, tolera variações de pronúncia.
pub fn whisper_wake(model: &Path, gpu: bool) -> Result<crate::wake_whisper::WhisperWake, String> {
    if !model.is_file() {
        return Err("modelo Whisper da palavra ausente".to_string());
    }
    let whisper = Arc::new(orion_voice::LocalWhisper::load(model, gpu).map_err(|e| e.to_string())?);
    Ok(crate::wake_whisper::WhisperWake::new(Arc::new(move |pcm| whisper.transcribe_short(pcm).ok())))
}

/// Quanto tempo o modelo fica na memória depois do último uso. Cobre ditados em sequência sem
/// recarregar (a carga leva segundos) e ainda libera RAM/VRAM antes de o LLM responder.
const OCIOSO: std::time::Duration = std::time::Duration::from_secs(45);

#[derive(Default)]
struct Cache {
    contexto: Option<Arc<orion_voice::LocalWhisper>>,
    usado: Option<std::time::Instant>,
}

fn obter(cache: &Arc<Mutex<Cache>>, model: &Path, gpu: bool) -> Result<Arc<orion_voice::LocalWhisper>, String> {
    let mut c = cache.lock();
    c.usado = Some(std::time::Instant::now());
    if let Some(ctx) = &c.contexto {
        return Ok(ctx.clone());
    }
    let ctx = Arc::new(orion_voice::LocalWhisper::load(model, gpu).map_err(|_| "modelo Whisper local indisponível".to_string())?);
    c.contexto = Some(ctx.clone());
    let vigia = cache.clone();
    let _ = std::thread::Builder::new().name("orion-stt-idle".into()).spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        let mut c = vigia.lock();
        if c.contexto.is_none() {
            return;
        }
        if c.usado.is_none_or(|u| u.elapsed() >= OCIOSO) {
            c.contexto = None;
            return;
        }
    });
    Ok(ctx)
}

pub fn transcriber(model: &Path, gpu: bool, fallback: Option<orion_ai::transcribe::Transcriber>) -> anyhow::Result<orion_ai::transcribe::Transcriber> {
    anyhow::ensure!(model.is_file(), "modelo Whisper ausente");
    let model = model.to_path_buf();
    let serialization = Arc::new(Mutex::new(()));
    let cache = Arc::new(Mutex::new(Cache::default()));
    let (m2, c2, s2) = (model.clone(), cache.clone(), serialization.clone());
    let transcriber = orion_ai::transcribe::Transcriber::with_local(
        Arc::new(move |audio| {
            let decoded = decode(audio).map_err(|_| orion_ai::transcribe::TranscribeError("não foi possível decodificar o áudio local".into()))?;
            let _serial = serialization.lock();
            let context = obter(&cache, &model, gpu).map_err(orion_ai::transcribe::TranscribeError)?;
            let text = context.transcribe(decoded).map_err(|_| orion_ai::transcribe::TranscribeError("transcrição local falhou".into()))?;
            if text.is_empty() {
                return Err(orion_ai::transcribe::TranscribeError("áudio sem fala".into()));
            }
            Ok(text)
        }),
        fallback,
    );
    Ok(transcriber.with_warm(Arc::new(move || {
        let _serial = s2.lock();
        let _ = obter(&c2, &m2, gpu);
    })))
}
fn decode(audio: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    if let Ok(spec) = hound::WavReader::new(std::io::Cursor::new(&audio)).map(|reader| reader.spec()) {
        if spec.channels == 1 && spec.sample_rate == 16000 && spec.bits_per_sample == 16 {
            return Ok(audio);
        }
    }
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("input.audio");
    let output = dir.path().join("output.wav");
    std::fs::write(&input, audio)?;
    let exe = crate::util::which("ffmpeg").ok_or_else(|| anyhow::anyhow!("ffmpeg necessário para áudio comprimido"))?;
    let result = crate::util::rodar(
        &[
            exe.to_string_lossy().into_owned(),
            "-nostdin".into(),
            "-v".into(),
            "error".into(),
            "-i".into(),
            input.to_string_lossy().into_owned(),
            "-t".into(),
            "300".into(),
            "-ac".into(),
            "1".into(),
            "-ar".into(),
            "16000".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            output.to_string_lossy().into_owned(),
        ],
        None,
        std::time::Duration::from_secs(30),
        Some(crate::util::env_limpo()),
    )
    .map_err(|_| anyhow::anyhow!("ffmpeg interrompido ou indisponível"))?;
    anyhow::ensure!(result.codigo == Some(0), "decodificação falhou");
    Ok(std::fs::read(output)?)
}
