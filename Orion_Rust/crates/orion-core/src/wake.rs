//! Escuta da palavra de ativação ("Orion") no computador (E6.2; REGRAS.md: wake word é só local;
//! áudio só sai depois do "Orion").
//!
//! - enquanto a palavra não é dita, os quadros de 32 ms passam só pelo detector local e são
//!   descartados; nada vai para disco, banco ou rede;
//! - depois da ativação, grava até o silêncio (ou `max_record_s`), manda o WAV ao transcritor, passa
//!   o texto pelo mesmo `Agent` e toca o MP3 se o TTS estiver ligado;
//! - acordar por voz NUNCA aprova ferramenta; se o turno pedir aprovação, o listener avisa em voz alta
//!   que o cartão ficou na tela ou no Telegram;
//! - modo pânico e não perturbe suspendem a escuta na hora, e há pausa própria (`POST /voz/escuta`).

use crate::agent::{Agent, TurnRequest};
use crate::modos::Modos;
use crate::palmas::{acao_das_palmas, ClapDetector, PICO_MINIMO};
use crate::util::{env_limpo, rodar, which};
use crate::voice::{falavel, Speaker, VozStats};
use futures::StreamExt;
use orion_ai::transcribe::Transcriber;
use orion_store::Store;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

pub const SAMPLE_RATE: u32 = 16_000;
pub const FRAME_SAMPLES: usize = 512; // 32 ms a 16 kHz
pub const FRAME_BYTES: usize = FRAME_SAMPLES * 2; // int16 mono
pub const FRAME_S: f64 = FRAME_SAMPLES as f64 / SAMPLE_RATE as f64;
pub const MAX_UTTERANCE_S: f64 = 15.0;
pub const MIN_SPEECH_S: f64 = 0.25;
pub const PRE_ROLL_FRAMES: usize = 10; // ~320 ms antes do pico da palavra
pub const PAUSA_CHAVE: &str = "voz:pausa";
pub const PLAYERS: [&str; 5] = ["ffplay", "mpv", "afplay", "mpg123", "paplay"];

pub trait Detector: Send + Sync {
    fn reset(&mut self);
    fn feed(&mut self, pcm_int16: &[u8]) -> bool;
    /// Motor mostrado no estado da escuta (F15.06).
    fn name(&self) -> &'static str {
        "inerte"
    }
    /// Contagens do motor (só números), para o estado da escuta.
    fn details(&self) -> Value {
        Value::Null
    }
}

/// Diz se um quadro de 32 ms é fala (F15.05). O Silero local implementa; sem ele vale a energia.
/// Erro de inferência devolve `Err`, e quem chama volta para a energia (REGRAS.md: detecção local).
pub trait SpeechVad: Send + Sync {
    fn reset(&mut self);
    fn speech(&mut self, frame: &[u8]) -> Result<bool, String>;
    /// Nome mostrado no estado da escuta.
    fn name(&self) -> &'static str {
        "silero"
    }
}

pub trait AudioSource: Send {
    fn read_frame(&mut self) -> Option<Vec<u8>>;
    fn close(&mut self);
}

/// Energia RMS de um quadro int16 little-endian (0..32768).
pub fn rms(quadro: &[u8]) -> f64 {
    let n = quadro.len() / 2;
    if n == 0 {
        return 0.0;
    }
    let soma: f64 = quadro
        .chunks_exact(2)
        .map(|b| {
            let v = i16::from_le_bytes([b[0], b[1]]) as f64;
            v * v
        })
        .sum();
    (soma / n as f64).sqrt()
}

/// Corta o silêncio do começo e do fim (com ~190 ms de folga). O tempo do Whisper cresce com a
/// duração do áudio: no ditado, segundos de silêncio antes de falar e depois de apertar "parar"
/// só somavam espera. Sem nenhum quadro acima do limiar, devolve o áudio como está.
pub fn recortar_silencio(pcm: &[u8], limiar: f64) -> Vec<u8> {
    const FOLGA: usize = 6;
    let quadros: Vec<&[u8]> = pcm.chunks(FRAME_BYTES).collect();
    let ativos: Vec<usize> = quadros.iter().enumerate().filter(|(_, q)| rms(q) >= limiar).map(|(i, _)| i).collect();
    let (Some(&primeiro), Some(&ultimo)) = (ativos.first(), ativos.last()) else { return pcm.to_vec() };
    let ini = primeiro.saturating_sub(FOLGA);
    let fim = (ultimo + FOLGA + 1).min(quadros.len());
    quadros[ini..fim].concat()
}

/// Empacota PCM 16-bit mono em WAV em memória (nada vai para o disco).
pub fn pcm_para_wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let byte_rate = rate * 2;
    let data_len = pcm.len() as u32;
    let riff_len = 36 + data_len;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk
    out.extend_from_slice(&1u16.to_le_bytes()); // audio format = 1 (PCM)
    out.extend_from_slice(&1u16.to_le_bytes()); // 1 canal
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

pub fn normalizar(texto: &str) -> String {
    texto.nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase().trim().to_string()
}

pub fn argv_player(caminho: &str) -> Option<Vec<String>> {
    for nome in PLAYERS {
        let Some(exe) = which(nome) else { continue };
        let exe = exe.to_string_lossy().into_owned();
        return Some(match nome {
            "ffplay" => vec![exe, "-nodisp".into(), "-autoexit".into(), "-loglevel".into(), "quiet".into(), caminho.into()],
            "mpv" => vec![exe, "--no-video".into(), "--really-quiet".into(), caminho.into()],
            "mpg123" => vec![exe, "-q".into(), caminho.into()],
            _ => vec![exe, caminho.into()],
        });
    }
    None
}

/// Toca o MP3 num reprodutor do sistema e apaga o arquivo temporário no fim.
pub fn tocar_mp3(mp3: &[u8], timeout_s: f64) -> bool {
    if mp3.is_empty() || argv_player("x").is_none() {
        return false;
    }
    let tmp = std::env::temp_dir().join(format!("orion-fala-{}.mp3", orion_store::uuid_hex()));
    if std::fs::write(&tmp, mp3).is_err() {
        return false;
    }
    let r = argv_player(&tmp.to_string_lossy())
        .and_then(|argv| rodar(&argv, None, Duration::from_secs_f64(timeout_s), Some(env_limpo())).ok())
        .is_some_and(|s| s.codigo == Some(0));
    let _ = std::fs::remove_file(&tmp);
    r
}

pub struct DetectorInerte;

impl Detector for DetectorInerte {
    fn reset(&mut self) {}
    fn feed(&mut self, _: &[u8]) -> bool {
        false
    }
}

pub struct FfmpegAudioSource {
    filho: Option<Child>,
}

impl FfmpegAudioSource {
    pub fn open(device: Option<i32>) -> Result<Self, String> {
        let exe = which("ffmpeg").ok_or_else(|| "ffmpeg não encontrado para abrir o microfone".to_string())?.to_string_lossy().into_owned();
        let d = device.map(|i| i.to_string()).unwrap_or_default();
        let entrada = if cfg!(windows) {
            vec!["-f".into(), "dshow".into(), "-i".into(), format!("audio={}", if d.is_empty() { "default" } else { &d })]
        } else if cfg!(target_os = "macos") {
            vec!["-f".into(), "avfoundation".into(), "-i".into(), format!(":{}", if d.is_empty() { "0" } else { &d })]
        } else {
            vec!["-f".into(), "pulse".into(), "-i".into(), if d.is_empty() { "default".into() } else { d }]
        };
        let mut cmd = Command::new(exe);
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error"])
            .args(entrada)
            .args(["-ac", "1", "-ar", &SAMPLE_RATE.to_string(), "-f", "s16le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env_clear()
            .envs(env_limpo());
        let filho = cmd.spawn().map_err(|e| format!("microfone indisponível: {e}"))?;
        Ok(Self { filho: Some(filho) })
    }
}

impl AudioSource for FfmpegAudioSource {
    fn read_frame(&mut self) -> Option<Vec<u8>> {
        let out = self.filho.as_mut()?.stdout.as_mut()?;
        let mut buf = vec![0u8; FRAME_BYTES];
        out.read_exact(&mut buf).ok()?;
        Some(buf)
    }

    fn close(&mut self) {
        if let Some(mut f) = self.filho.take() {
            let _ = f.kill();
            let _ = f.wait();
        }
    }
}

#[derive(Clone)]
pub struct WakeConfig {
    pub phrase: String,
    pub threshold: f64,
    pub silence_rms: f64,
    pub silence_s: f64,
    pub max_record_s: f64,
    pub speech_wait_s: f64,
    pub clap_enabled: bool,
    pub clap_peak: i32,
    pub max_per_hour: usize,
    pub clap_max_per_hour: usize,
    pub calibrate_frames: usize,
    pub clap_ratio: f64,
}

impl Default for WakeConfig {
    fn default() -> Self {
        Self {
            phrase: "orion".into(),
            threshold: 0.5,
            silence_rms: 350.0,
            silence_s: 1.0,
            max_record_s: MAX_UTTERANCE_S,
            speech_wait_s: 3.0,
            clap_enabled: false,
            clap_peak: PICO_MINIMO,
            max_per_hour: 30,
            clap_max_per_hour: 20,
            calibrate_frames: 0,
            clap_ratio: 6.0,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct WakeStats {
    pub ativacoes: u64,
    pub palmas: u64,
    pub turnos: u64,
    pub ignorados: u64,
    pub erros: u64,
    pub ultimo_erro: String,
    /// Vezes que o microfone foi reaberto depois de falhar ou travar.
    pub reaberturas: u64,
    /// Limiar de pico (0..32768) com que as palmas estão calibradas agora.
    pub limiar_palma: i32,
    /// Pico de ruído (percentil 95) medido na calibração.
    pub ruido_pico: i32,
    /// Maior pico de áudio visto desde a última leitura do estado.
    pub pico_recente: i32,
}

pub type OnVoiceTurn = Arc<dyn Fn(&[u8]) + Send + Sync>;
pub type OnClap = Arc<dyn Fn() + Send + Sync>;
pub type PlayFn = Arc<dyn Fn(&[u8]) -> bool + Send + Sync>;
pub type InterruptiblePlayFn = Arc<dyn Fn(&[u8], f64, &(dyn Fn() -> bool + Sync)) -> Result<Option<Vec<u8>>, String> + Send + Sync>;
pub type SourceFactory = Arc<dyn Fn() -> Result<Box<dyn AudioSource>, String> + Send + Sync>;

pub struct WakeListener {
    pub detector: Mutex<Box<dyn Detector>>,
    pub source_factory: SourceFactory,
    pub on_utterance: Mutex<OnVoiceTurn>,
    pub on_clap: Option<OnClap>,
    pub memory: Option<Arc<Store>>,
    pub config: WakeConfig,
    pub claps: Option<Mutex<ClapDetector>>,
    pub stats: Mutex<WakeStats>,
    rodando: AtomicBool,
    suspensa: AtomicBool,
    capture_active:AtomicBool,
    pausa_mem: AtomicBool,
    parar: AtomicBool,
    tempo_s: Mutex<f64>,
    pub modos: Mutex<Option<Arc<Modos>>>,
    pub on_activate: Mutex<Option<OnClap>>,
    pub transcript: Mutex<String>,
    vad_threshold: Mutex<f64>,
    wake_limit: Mutex<orion_voice::ActivationLimit>,
    clap_limit: Mutex<orion_voice::ActivationLimit>,
    pub interruptible_player: Mutex<Option<InterruptiblePlayFn>>,
    pending_utterance: Mutex<Option<Vec<u8>>>,
    /// VAD neural para o fim do pedido; `None` = energia calibrada.
    pub vad: Mutex<Option<Box<dyn SpeechVad>>>,
}

impl WakeListener {
    pub fn new(
        detector: Box<dyn Detector>,
        source_factory: SourceFactory,
        on_utterance: OnVoiceTurn,
        memory: Option<Arc<Store>>,
        config: WakeConfig,
        on_clap: Option<OnClap>,
    ) -> Self {
        let claps = config.clap_enabled.then(|| Mutex::new(ClapDetector::new(config.clap_peak)));
        Self {
            detector: Mutex::new(detector),
            source_factory,
            on_utterance: Mutex::new(on_utterance),
            on_clap,
            memory,
            wake_limit: Mutex::new(orion_voice::ActivationLimit::new(config.max_per_hour)),
            clap_limit: Mutex::new(orion_voice::ActivationLimit::new(config.clap_max_per_hour)),
            modos: Mutex::new(None),
            on_activate: Mutex::new(None),
            transcript: Mutex::new(String::new()),
            vad_threshold: Mutex::new(config.silence_rms),
            config,
            claps,
            stats: Mutex::new(WakeStats::default()),
            rodando: AtomicBool::new(false),
            suspensa: AtomicBool::new(false),
            capture_active:AtomicBool::new(false),
            pausa_mem: AtomicBool::new(false),
            parar: AtomicBool::new(false),
            interruptible_player: Mutex::new(None),
            pending_utterance: Mutex::new(None),
            vad: Mutex::new(None),
            tempo_s: Mutex::new(0.0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_runtime(
        detector: Box<dyn Detector>,
        source_factory: SourceFactory,
        agent: Arc<Agent>,
        transcriber: Arc<Transcriber>,
        speaker: Option<Arc<dyn Speaker>>,
        memory: Arc<Store>,
        config: WakeConfig,
        voz_stats: Option<Arc<VozStats>>,
        play_fn: Option<PlayFn>,
        modos: Option<Arc<crate::modos::Modos>>,
    ) -> Arc<Self> {
        let tocar: PlayFn = play_fn.unwrap_or_else(|| Arc::new(|mp3| tocar_mp3(mp3, 60.0)));
        let handle = tokio::runtime::Handle::try_current().ok();
        let (ag, tr, sp, vs, tc) = (agent, transcriber, speaker, voz_stats, tocar);
        let h_utt = handle.clone();

        let listener = Arc::new(Self::new(
            detector,
            source_factory,
            Arc::new(|_| {}),
            Some(memory),
            config.clone(),
            config.clap_enabled.then(|| -> OnClap {
                let m = modos.clone();
                Arc::new(move || {
                    if acao_das_palmas(m.as_deref()) == "abrir" {
                        tracing::info!(target: "orion.audit", "palmas_detectadas acao=abrir");
                    }
                })
            }),
        ));

        let weak = Arc::downgrade(&listener);
        *listener.on_utterance.lock() = Arc::new(move |wav: &[u8]| {
            let Some(me) = weak.upgrade() else { return };
            let Some(h) = &h_utt else { return };
            let wav_vec = wav.to_vec();
            let (ag, tr, sp, vs, tc) = (ag.clone(), tr.clone(), sp.clone(), vs.clone(), tc.clone());
            // F15.07: a barra de voz flutuante acompanha o turno; o guarda zera a fase em qualquer saída
            let _turno = orion_voice::level::WakeTurnGuard;
            h.block_on(async move {
                if me.pausada() || me.suspensa.load(Ordering::SeqCst) {
                    return;
                }
                orion_voice::level::set_wake_turn("transcribing");
                let texto = match tr.transcribe(wav_vec, "wake.wav", "audio/wav").await {
                    Ok(t) => t.trim().to_string(),
                    Err(e) => {
                        let mut st = me.stats.lock();
                        st.erros += 1;
                        st.ultimo_erro = format!("transcrição: {e}");
                        if let Some(v) = &vs {
                            v.inc_erros();
                        }
                        return;
                    }
                };
                if texto.chars().count() < 2 {
                    me.stats.lock().ignorados += 1;
                    return;
                }
                if me.pausada() || me.suspensa.load(Ordering::SeqCst) {
                    return;
                }
                *me.transcript.lock() = texto.clone();
                me.stats.lock().turnos += 1;
                if let Some(v) = &vs {
                    v.inc_turnos();
                }
                tracing::info!(target: "orion.audit", "wake_turno caracteres={}", texto.chars().count());
                orion_voice::level::set_wake_turn("thinking");
                let mut pedacos = String::new();
                let mut pediu_aprovacao = false;
                let mut stream = ag.run_interativo(TurnRequest { channel: "voice".into(), text: texto, ..Default::default() });
                while let Some(ev) = stream.next().await {
                    if me.pausada() || me.suspensa.load(Ordering::SeqCst) {
                        return;
                    }
                    if ev.kind == "text" {
                        pedacos += ev.data["text"].as_str().unwrap_or("");
                    } else if ev.kind == "approval" {
                        pediu_aprovacao = true;
                    }
                }
                let mut resposta = falavel(&pedacos, 1500);
                if pediu_aprovacao {
                    let aviso = "Essa ação precisa da sua aprovação na tela ou no Telegram.";
                    resposta = if resposta.is_empty() { aviso.into() } else { format!("{resposta} {aviso}") };
                }
                if me.pausada() || me.suspensa.load(Ordering::SeqCst) {
                    return;
                }
                if let (false, Some(s)) = (resposta.is_empty(), &sp) {
                    orion_voice::level::set_wake_turn("speaking");
                    // Fala em trechos: a primeira frase toca enquanto a próxima é sintetizada em outra tarefa.
                    let trechos = crate::voice::speech_chunks(&resposta, 400);
                    let sintetizar = |texto: String| {
                        let s = s.clone();
                        tokio::spawn(async move { s.synthesize(&texto).await })
                    };
                    let mut fila = trechos.into_iter();
                    let mut proximo = fila.next().map(&sintetizar);
                    while let Some(tarefa) = proximo.take() {
                        if me.pausada() || me.suspensa.load(Ordering::SeqCst) || me.parar.load(Ordering::SeqCst) {
                            tarefa.abort();
                            break;
                        }
                        let sintese = tarefa.await;
                        proximo = fila.next().map(&sintetizar);
                        let mp3 = match sintese {
                            Ok(Ok(mp3)) => mp3,
                            _ => {
                                if let Some(v) = &vs {
                                    v.inc_erros();
                                }
                                break;
                            }
                        };
                        if let Some(v) = &vs {
                            v.inc_sintetizados();
                        }
                        let player = me.interruptible_player.lock().clone();
                        if let Some(player) = player {
                            let abort = || me.parar.load(Ordering::SeqCst) || me.pausada() || me.suspensa.load(Ordering::SeqCst);
                            let noise_threshold = *me.vad_threshold.lock();
                            match player(&mp3, noise_threshold, &abort) {
                                Ok(Some(pcm)) => {
                                    // REGRAS.md: voz nunca aprova; interrupção cria outro turno comum. O limite de
                                    // ativações só decide se a fala captada abre outro turno.
                                    if !abort() && me.wake_limit.lock().allow(std::time::Instant::now()) {
                                        *me.pending_utterance.lock() = Some(pcm_para_wav(&pcm, SAMPLE_RATE));
                                    }
                                    // Interrompido: os trechos restantes não são falados, com ou sem limite.
                                    if let Some(t) = proximo.take() { t.abort(); }
                                    break;
                                }
                                Err(_) => { me.stats.lock().erros += 1; }
                                _ => {}
                            }
                        } else {
                            tc(&mp3);
                        }
                    }
                    if let Some(t) = proximo.take() { t.abort(); }
                }
            });
        });

        *listener.modos.lock() = modos;
        listener
    }

    pub fn pausada(&self) -> bool {
        if self.capture_active.load(Ordering::SeqCst){return true;}
        if self.modos.lock().as_ref().is_some_and(|m| m.panico() || m.nao_perturbe()) {
            return true;
        }
        match &self.memory {
            Some(m) => m.counter_get(PAUSA_CHAVE) > 0,
            None => self.pausa_mem.load(Ordering::SeqCst),
        }
    }

    pub fn pausar(&self, ativa: bool) {
        match &self.memory {
            Some(m) => {
                let _ = m.counter_set(PAUSA_CHAVE, ativa as i64);
            }
            None => self.pausa_mem.store(ativa, Ordering::SeqCst),
        }
    }

    /// Chamada pelo modo pânico / não perturbe para cortar a escuta na hora.
    pub fn set_capture_active(&self,active:bool){self.capture_active.store(active,Ordering::SeqCst);if active{self.pending_utterance.lock().take();}}
    pub fn set_suspended(&self, ativa: bool) {
        self.suspensa.store(ativa, Ordering::SeqCst);
        if ativa { self.pending_utterance.lock().take(); }
    }

    pub fn estado(&self) -> Value {
        let s = self.stats.lock().clone();
        let rodando = self.rodando.load(Ordering::SeqCst);
        let pausada = self.pausada() || self.suspensa.load(Ordering::SeqCst);
        json!({
            "ligada": true,
            "rodando": rodando,
            "pausada": pausada,
            "escutando": rodando && !pausada,
            "palavra": self.config.phrase,
            "ativacoes": s.ativacoes,
            "palmas": s.palmas,
            "palmas_ativas": self.claps.is_some(),
            "turnos": s.turnos,
            "ignorados": s.ignorados,
            "erros": s.erros,
            "ultimo_erro": s.ultimo_erro,
            "reaberturas": s.reaberturas,
            "limiar_palma": s.limiar_palma,
            "ruido_pico": s.ruido_pico,
            "pico_recente": s.pico_recente,
            "vad": self.vad.lock().as_ref().map_or("energia", |v| v.name()),
            "detector": self.detector.lock().name(),
            "detector_detalhes": self.detector.lock().details(),
        })
    }

    /// Processa até uma ativação (usado nos testes e pelo laço em segundo plano).
    pub fn step(&self, src: &mut dyn AudioSource) -> bool {
        let mut pre_roll: VecDeque<Vec<u8>> = VecDeque::with_capacity(PRE_ROLL_FRAMES);
        while !self.parar.load(Ordering::SeqCst) {
            if self.pausada() || self.suspensa.load(Ordering::SeqCst) {
                self.detector.lock().reset();
                if let Some(c) = &self.claps {
                    c.lock().reset();
                }
                return false;
            }
            let Some(quadro) = src.read_frame() else { return false };
            if quadro.len() != FRAME_BYTES {
                continue;
            }
            if pre_roll.len() >= PRE_ROLL_FRAMES {
                pre_roll.pop_front();
            }
            pre_roll.push_back(quadro.clone());
            let t = {
                let mut ts = self.tempo_s.lock();
                *ts += FRAME_S;
                *ts
            };
            {
                let p = crate::palmas::pico(&quadro);
                let mut st = self.stats.lock();
                st.pico_recente = p.max(st.pico_recente - st.pico_recente / 32);
            }
            if let Some(claps) = &self.claps {
                if claps.lock().feed(&quadro, t) && self.clap_limit.lock().allow(std::time::Instant::now()) {
                    self.stats.lock().palmas += 1;
                    self.detector.lock().reset();
                    src.close();
                    if let Some(cb) = &self.on_clap {
                        cb();
                    }
                    // REGRAS.md: palmas só abrem; nunca aprovam nem executam.
                    if let Some(cb) = self.on_activate.lock().clone() {
                        cb();
                    }
                    return true;
                }
            }
            if self.detector.lock().feed(&quadro) && self.wake_limit.lock().allow(std::time::Instant::now()) {
                if let Some(cb) = self.on_activate.lock().clone() {
                    cb();
                }
                self.stats.lock().ativacoes += 1;
                self.detector.lock().reset();
                if let Some(claps) = &self.claps {
                    claps.lock().reset();
                }
                orion_voice::level::set_wake_turn("recording");
                let pedido = self.gravar_pedido(src, pre_roll);
                orion_voice::level::set_wake_turn("");
                if let Some(wav) = pedido {
                    src.close();
                    (self.on_utterance.lock())(&wav);
                } else {
                    self.stats.lock().ignorados += 1;
                }
                return true;
            }
        }
        false
    }

    fn gravar_pedido(&self, src: &mut dyn AudioSource, pre_roll: VecDeque<Vec<u8>>) -> Option<Vec<u8>> {
        let max_quadros = (self.config.max_record_s / FRAME_S).max(1.0) as usize;
        let espera_quadros = (self.config.speech_wait_s / FRAME_S).max(1.0) as usize;
        let silencio_quadros = (self.config.silence_s / FRAME_S).max(1.0) as usize;
        let min_fala = (MIN_SPEECH_S / FRAME_S).max(1.0) as usize;

        // O pré-roll (a própria palavra de ativação) aquece o estado do VAD neural antes do pedido.
        if let Some(vad) = self.vad.lock().as_mut() {
            vad.reset();
            for q in &pre_roll {
                let _ = vad.speech(q);
            }
        }
        let mut gravados: Vec<Vec<u8>> = pre_roll.into_iter().collect();
        let mut falou = 0usize;
        let mut silencio = 0usize;
        for i in 0..max_quadros {
            if self.parar.load(Ordering::SeqCst) || self.pausada() || self.suspensa.load(Ordering::SeqCst) {
                return None;
            }
            let Some(q) = src.read_frame() else { break };
            if q.len() != FRAME_BYTES {
                continue;
            }
            gravados.push(q.clone());
            if self.e_fala(&q) {
                falou += 1;
                silencio = 0;
            } else if falou > 0 {
                silencio += 1;
                if falou >= min_fala && silencio >= silencio_quadros {
                    break;
                }
            } else if i + 1 >= espera_quadros {
                return None; // ativou mas ninguém falou nada
            }
        }
        if falou < min_fala {
            return None;
        }
        let pcm: Vec<u8> = gravados.into_iter().flatten().collect();
        Some(pcm_para_wav(&pcm, SAMPLE_RATE))
    }

    /// Silero quando instalado; se a inferência falhar, desliga o VAD neural e volta para a energia
    /// calibrada, sem perder o pedido (F15.05).
    fn e_fala(&self, quadro: &[u8]) -> bool {
        let mut vad = self.vad.lock();
        if let Some(v) = vad.as_mut() {
            match v.speech(quadro) {
                Ok(fala) => return fala,
                Err(e) => {
                    *vad = None;
                    let mut st = self.stats.lock();
                    st.erros += 1;
                    st.ultimo_erro = format!("VAD Silero falhou ({e}); usando energia");
                }
            }
        }
        rms(quadro) >= *self.vad_threshold.lock()
    }

    /// Dorme em fatias de 100 ms para reagir a `stop()`.
    fn esperar(&self, total: Duration) {
        let mut restante = total;
        while !restante.is_zero() && !self.parar.load(Ordering::SeqCst) {
            let fatia = restante.min(Duration::from_millis(100));
            std::thread::sleep(fatia);
            restante -= fatia;
        }
    }

    pub fn start(self: &Arc<Self>) {
        if self.rodando.load(Ordering::SeqCst) {
            return;
        }
        self.parar.store(false, Ordering::SeqCst);
        let me = self.clone();
        let _ = std::thread::Builder::new().name("orion-wake".into()).spawn(move || me.laco());
    }

    pub fn stop(&self) {
        self.parar.store(true, Ordering::SeqCst);
        self.pending_utterance.lock().take();
        self.rodando.store(false, Ordering::SeqCst);
    }

    fn laco(&self) {
        self.rodando.store(true, Ordering::SeqCst);
        let mut source: Option<Box<dyn AudioSource>> = None;
        while !self.parar.load(Ordering::SeqCst) {
            if self.pausada() || self.suspensa.load(Ordering::SeqCst) {
                if let Some(mut src) = source.take() {
                    src.close();
                }
                std::thread::sleep(Duration::from_millis(100));
                self.pending_utterance.lock().take();
                continue;
            }
            let pending = self.pending_utterance.lock().take();
            if let Some(wav) = pending {
                (self.on_utterance.lock())(&wav);
                continue;
            }
            if source.is_none() {
                match (self.source_factory)() {
                    Ok(mut src) => {
                        let mut peaks = Vec::new();
                        let mut energies = Vec::new();
                        for _ in 0..self.config.calibrate_frames {
                            if self.pausada() || self.parar.load(Ordering::SeqCst) {
                                break;
                            }
                            if let Some(frame) = src.read_frame() {
                                peaks.push(crate::palmas::pico(&frame));
                                energies.push(rms(&frame));
                            }
                        }
                        if let Some(c) = &self.claps {
                            let mut c = c.lock();
                            c.calibrate(&mut peaks, self.config.clap_ratio);
                            let mut st = self.stats.lock();
                            st.limiar_palma = c.limiar;
                            st.ruido_pico = c.ruido;
                        }
                        energies.sort_by(f64::total_cmp);
                        if !energies.is_empty() {
                            *self.vad_threshold.lock() = (energies[(energies.len() - 1) * 95 / 100] * 3.0).max(self.config.silence_rms);
                        }
                        source = Some(src);
                    }
                    Err(e) => {
                        {
                            let mut stats = self.stats.lock();
                            stats.erros += 1;
                            stats.ultimo_erro = e;
                        }
                        // Microfone ocupado, desconectado ou ainda sem permissão: tenta de novo em vez de
                        // encerrar a escuta para sempre (o usuário só perceberia que "nunca dispara").
                        self.esperar(Duration::from_secs(5));
                        continue;
                    }
                }
            }
            if let Some(src) = source.as_mut() {
                if !self.step(&mut **src) && !self.pausada() && !self.suspensa.load(Ordering::SeqCst) && !self.parar.load(Ordering::SeqCst) {
                    // Sem quadros (timeout de 250 ms, dispositivo removido ou trocado): fecha e reabre o
                    // microfone, recalibrando. Antes isto encerrava a thread de escuta definitivamente.
                    let mut st = self.stats.lock();
                    st.reaberturas += 1;
                    st.ultimo_erro = "microfone parou de entregar áudio; reabrindo".into();
                }
            }
            if let Some(mut src) = source.take() {
                src.close()
            }
            if self.pending_utterance.lock().is_some() { continue; }
            for _ in 0..15 {
                if self.parar.load(Ordering::SeqCst) || self.pausada() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        if let Some(mut src) = source {
            src.close()
        }
        self.rodando.store(false, Ordering::SeqCst);
    }
}

pub fn listar_microfones() -> Vec<(usize, String)> {
    #[cfg(windows)]
    {
        orion_voice::list_input_devices().into_iter().enumerate().collect()
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeDetector {
        disparar_em: usize,
        quadros: usize,
        resets: usize,
    }

    impl Detector for FakeDetector {
        fn reset(&mut self) {
            self.resets += 1;
        }
        fn feed(&mut self, _: &[u8]) -> bool {
            self.quadros += 1;
            self.quadros == self.disparar_em
        }
    }

    struct FakeSource {
        quadros: VecDeque<Vec<u8>>,
    }

    impl AudioSource for FakeSource {
        fn read_frame(&mut self) -> Option<Vec<u8>> {
            self.quadros.pop_front()
        }
        fn close(&mut self) {}
    }

    fn quadro(amplitude: i16) -> Vec<u8> {
        let mut b = Vec::with_capacity(FRAME_BYTES);
        for _ in 0..FRAME_SAMPLES {
            b.extend_from_slice(&amplitude.to_le_bytes());
        }
        b
    }

    #[test]
    fn recorta_silencio_nas_pontas_e_mantem_a_fala() {
        let mut pcm = Vec::new();
        for _ in 0..100 {
            pcm.extend(quadro(0));
        }
        for _ in 0..10 {
            pcm.extend(quadro(4000));
        }
        for _ in 0..100 {
            pcm.extend(quadro(0));
        }
        let out = recortar_silencio(&pcm, 600.0);
        assert_eq!(out.len(), (6 + 10 + 6) * FRAME_BYTES);
        assert_eq!(recortar_silencio(&quadro(0), 600.0), quadro(0));
    }

    #[test]
    fn rms_mede_silencio_e_fala() {
        assert_eq!(rms(&quadro(0)), 0.0);
        assert!(rms(&quadro(4000)) > 3900.0);
        assert_eq!(rms(b""), 0.0);
    }

    #[test]
    fn pcm_para_wav_gera_cabecalho_16khz_mono() {
        let mut pcm = quadro(1000);
        pcm.extend_from_slice(&quadro(1000));
        let wav = pcm_para_wav(&pcm, SAMPLE_RATE);
        assert!(wav.starts_with(b"RIFF"));
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]), SAMPLE_RATE);
        assert_eq!(&wav[44..], pcm.as_slice());
    }

    #[test]
    fn antes_da_palavra_nenhum_audio_sai() {
        let recebidos = Arc::new(Mutex::new(vec![]));
        let r2 = recebidos.clone();
        let mut seq = VecDeque::new();
        for _ in 0..20 {
            seq.push_back(quadro(5000));
        }
        let mut src = FakeSource { quadros: seq };
        let w = WakeListener::new(
            Box::new(FakeDetector { disparar_em: 999, quadros: 0, resets: 0 }),
            Arc::new(|| Err("nao usado".into())),
            Arc::new(move |b| r2.lock().push(b.to_vec())),
            None,
            WakeConfig::default(),
            None,
        );
        assert!(!w.step(&mut src));
        assert!(recebidos.lock().is_empty());
        assert_eq!(w.stats.lock().ativacoes, 0);
    }

    #[test]
    fn ativacao_grava_fala_ate_o_silencio_e_entrega_wav() {
        let recebidos = Arc::new(Mutex::new(vec![]));
        let r2 = recebidos.clone();
        let mut seq = VecDeque::new();
        for _ in 0..5 {
            seq.push_back(quadro(0));
        }
        for _ in 0..12 {
            seq.push_back(quadro(4000));
        }
        for _ in 0..10 {
            seq.push_back(quadro(0));
        }
        let mut src = FakeSource { quadros: seq };
        let cfg = WakeConfig { silence_s: 0.2, silence_rms: 350.0, ..Default::default() };
        let w = WakeListener::new(
            Box::new(FakeDetector { disparar_em: 5, quadros: 0, resets: 0 }),
            Arc::new(|| Err("nao usado".into())),
            Arc::new(move |b| r2.lock().push(b.to_vec())),
            None,
            cfg,
            None,
        );
        assert!(w.step(&mut src));
        let rec = recebidos.lock();
        assert_eq!(rec.len(), 1);
        assert!(rec[0].starts_with(b"RIFF"));
        assert_eq!(w.stats.lock().ativacoes, 1);
    }

    /// VAD de teste: diz "fala" nos quadros de `inicio` a `fim` (contando desde o reset) ou falha.
    struct FakeVad {
        visto: usize,
        inicio: usize,
        fim: usize,
        falha: bool,
    }
    impl SpeechVad for FakeVad {
        fn reset(&mut self) {
            self.visto = 0;
        }
        fn speech(&mut self, _: &[u8]) -> Result<bool, String> {
            if self.falha {
                return Err("sessão caiu".into());
            }
            self.visto += 1;
            Ok((self.inicio..self.fim).contains(&self.visto))
        }
    }

    fn ouvinte_com(detector_em: usize, cfg: WakeConfig, recebidos: Arc<Mutex<Vec<Vec<u8>>>>) -> WakeListener {
        WakeListener::new(
            Box::new(FakeDetector { disparar_em: detector_em, quadros: 0, resets: 0 }),
            Arc::new(|| Err("nao usado".into())),
            Arc::new(move |b| recebidos.lock().push(b.to_vec())),
            None,
            cfg,
            None,
        )
    }

    #[test]
    fn vad_neural_corta_o_pedido_mesmo_com_musica_alta() {
        // Música alta o tempo todo: pela energia o pedido iria até o teto; o Silero diz onde a fala acaba.
        let recebidos = Arc::new(Mutex::new(vec![]));
        let mut src = FakeSource { quadros: (0..200).map(|_| quadro(4000)).collect() };
        let cfg = WakeConfig { silence_s: 0.2, silence_rms: 350.0, max_record_s: 5.0, ..Default::default() };
        let w = ouvinte_com(5, cfg, recebidos.clone());
        // pré-roll de 5 quadros aquece o estado; fala do 6.º ao 17.º
        *w.vad.lock() = Some(Box::new(FakeVad { visto: 0, inicio: 6, fim: 18, falha: false }));
        assert!(w.step(&mut src));
        let rec = recebidos.lock();
        assert_eq!(rec.len(), 1);
        // 5 do pré-roll + 12 de fala + 6 de silêncio (0,2 s) = 23 quadros, bem antes dos 5 s de teto
        assert_eq!(rec[0].len(), 44 + 23 * FRAME_BYTES);
        assert_eq!(w.estado()["vad"], "silero");
    }

    #[test]
    fn vad_neural_que_falha_volta_para_a_energia() {
        let recebidos = Arc::new(Mutex::new(vec![]));
        let mut seq: VecDeque<Vec<u8>> = (0..5).map(|_| quadro(0)).collect();
        seq.extend((0..12).map(|_| quadro(4000)));
        seq.extend((0..10).map(|_| quadro(0)));
        let mut src = FakeSource { quadros: seq };
        let cfg = WakeConfig { silence_s: 0.2, silence_rms: 350.0, ..Default::default() };
        let w = ouvinte_com(5, cfg, recebidos.clone());
        *w.vad.lock() = Some(Box::new(FakeVad { visto: 0, inicio: 0, fim: 0, falha: true }));
        assert!(w.step(&mut src));
        assert_eq!(recebidos.lock().len(), 1);
        assert!(w.vad.lock().is_none());
        assert!(w.stats.lock().ultimo_erro.contains("usando energia"));
        assert_eq!(w.estado()["vad"], "energia");
    }

    #[test]
    fn duas_palmas_so_abrem_sem_transcrever_nem_executar() {
        let recebidos = Arc::new(Mutex::new(vec![]));
        let r2 = recebidos.clone();
        let palmas = Arc::new(Mutex::new(0usize));
        let p2 = palmas.clone();
        let mut seq = VecDeque::new();
        for &(amp, n) in &[(0i16, 4usize), (9000, 2), (0, 6), (9000, 2), (0, 2), (4000, 12), (0, 10)] {
            for _ in 0..n {
                seq.push_back(quadro(amp));
            }
        }
        let mut src = FakeSource { quadros: seq };
        let cfg = WakeConfig { silence_s: 0.2, silence_rms: 350.0, clap_enabled: true, clap_peak: 5000, ..Default::default() };
        let w = WakeListener::new(
            Box::new(FakeDetector { disparar_em: 9999, quadros: 0, resets: 0 }),
            Arc::new(|| Err("nao usado".into())),
            Arc::new(move |b| r2.lock().push(b.to_vec())),
            None,
            cfg,
            Some(Arc::new(move || *p2.lock() += 1)),
        );
        assert!(w.step(&mut src));
        assert_eq!(*palmas.lock(), 1);
        assert_eq!(w.stats.lock().palmas, 1);
        assert_eq!(w.stats.lock().ativacoes, 0);
        assert!(recebidos.lock().is_empty());
    }

    struct EsgotaDepois {
        quadros: VecDeque<Vec<u8>>,
    }
    impl AudioSource for EsgotaDepois {
        fn read_frame(&mut self) -> Option<Vec<u8>> {
            self.quadros.pop_front()
        }
        fn close(&mut self) {}
    }

    #[test]
    fn laco_reabre_o_microfone_em_vez_de_morrer() {
        let abertas = Arc::new(Mutex::new(0usize));
        let a2 = abertas.clone();
        // 1ª abertura: falha; 2ª e 3ª: abre, entrega poucos quadros e trava (None); depois para.
        let fabrica: SourceFactory = Arc::new(move || {
            let mut n = a2.lock();
            *n += 1;
            if *n == 1 {
                return Err("ocupado".into());
            }
            Ok(Box::new(EsgotaDepois { quadros: (0..3).map(|_| quadro(0)).collect() }) as Box<dyn AudioSource>)
        });
        let w = Arc::new(WakeListener::new(
            Box::new(FakeDetector { disparar_em: 9999, quadros: 0, resets: 0 }),
            fabrica,
            Arc::new(|_| {}),
            None,
            WakeConfig::default(),
            None,
        ));
        w.start();
        let t0 = std::time::Instant::now();
        while *abertas.lock() < 3 && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(50));
        }
        w.stop();
        assert!(*abertas.lock() >= 3, "a escuta parou após falha/travamento do microfone");
        assert!(w.stats.lock().reaberturas >= 1);
    }
}
