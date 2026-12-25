//! Nível do som que o Orion está falando, em faixas de frequência, para a esfera reagir à voz.
//! Calculado fora do callback de áudio (que não pode alocar nem esperar): uma thread leve lê a
//! posição tocada e mede a janela atual. Só o número sai daqui; o áudio nunca é guardado.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub const BANDS: usize = 8;
/// Centros das faixas em Hz (escala aproximadamente logarítmica até perto de 8 kHz).
const CENTERS: [f32; BANDS] = [140.0, 260.0, 450.0, 750.0, 1200.0, 1900.0, 3000.0, 4600.0];
pub(crate) const WINDOW: usize = 512;

static SINK: OnceLock<fn(Option<[f32; BANDS]>)> = OnceLock::new();

/// Registra quem recebe o nível (o servidor liga isto à esfera do app). `None` = parou de falar.
pub fn on_level(f: fn(Option<[f32; BANDS]>)) {
    let _ = SINK.set(f);
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn publish(v: Option<[f32; BANDS]>) {
    if let Some(f) = SINK.get() {
        f(v);
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn has_sink() -> bool {
    SINK.get().is_some()
}

// ---- F15.07: nível do microfone para a barra de voz flutuante ----
// Só números: a faixa de frequência e quando foi medida. O áudio continua só no quadro atual
// (REGRAS.md: voz por clique é canal do agente; aprovar nunca é por voz).

static MIC_WANTED: AtomicBool = AtomicBool::new(false);
/// Até quando (ms) a janela principal também quer o nível; ela renova enquanto mostra o microfone aberto.
static MIC_WANTED_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static MIC_BANDS: [AtomicU32; BANDS] = [const { AtomicU32::new(0) }; BANDS];
static MIC_AT_MS: AtomicU64 = AtomicU64::new(0);
static OUT_BANDS: [AtomicU32; BANDS] = [const { AtomicU32::new(0) }; BANDS];
static OUT_AT_MS: AtomicU64 = AtomicU64::new(0);
/// Mais velho que isto, o nível não vale (microfone fechou ou a fala acabou).
const STALE_MS: u64 = 400;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn store(target: &[AtomicU32; BANDS], at: &AtomicU64, v: &[f32; BANDS]) {
    for (slot, x) in target.iter().zip(v) {
        slot.store(x.to_bits(), Ordering::Relaxed);
    }
    at.store(now_ms(), Ordering::Relaxed);
}

fn load(target: &[AtomicU32; BANDS], at: &AtomicU64) -> Option<[f32; BANDS]> {
    let t = at.load(Ordering::Relaxed);
    if t == 0 || now_ms().saturating_sub(t) > STALE_MS {
        return None;
    }
    let mut out = [0.0f32; BANDS];
    for (o, slot) in out.iter_mut().zip(target) {
        *o = f32::from_bits(slot.load(Ordering::Relaxed));
    }
    Some(out)
}

/// Liga ou desliga a medição do microfone. Desligada (padrão), quem lê o microfone não gasta nada a mais.
pub fn want_mic_level(on: bool) {
    MIC_WANTED.store(on, Ordering::Relaxed);
    if !mic_level_wanted() {
        MIC_AT_MS.store(0, Ordering::Relaxed);
    }
}

/// Pede a medição por `ms` milissegundos, sem depender de quem usa [`want_mic_level`]: a barra flutuante
/// pode estar desligada (ou desligar a dela) com a janela principal mostrando o nível.
pub fn want_mic_level_for(ms: u64) {
    MIC_WANTED_UNTIL_MS.store(now_ms() + ms, Ordering::Relaxed);
}

pub fn mic_level_wanted() -> bool {
    MIC_WANTED.load(Ordering::Relaxed) || now_ms() < MIC_WANTED_UNTIL_MS.load(Ordering::Relaxed)
}

/// Volume de 0 a 1 a partir das faixas, com a mesma compressão da onda da barra flutuante: a fala comum
/// fica entre 0,05 e 1 na faixa mais forte, e voz baixa ainda aparece.
pub fn loudness(bands: &[f32; BANDS]) -> f32 {
    let peak = bands.iter().copied().fold(0.0f32, f32::max);
    (peak * 2.2).sqrt().min(1.0)
}

/// Mede um quadro PCM int16 mono 16 kHz que acabou de sair do microfone (só com a medição ligada).
pub fn publish_mic_frame(pcm: &[u8]) {
    if !mic_level_wanted() || pcm.len() < 128 {
        return;
    }
    let samples: Vec<f32> = pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
    store(&MIC_BANDS, &MIC_AT_MS, &measure(&samples, samples.len(), crate::RATE));
}

/// Último nível do microfone, se for recente.
pub fn mic_level() -> Option<[f32; BANDS]> {
    load(&MIC_BANDS, &MIC_AT_MS)
}

/// Guarda o nível da fala do Orion (ligado com [`on_level`]); `None` zera.
pub fn store_output(v: Option<[f32; BANDS]>) {
    match v {
        Some(b) => store(&OUT_BANDS, &OUT_AT_MS, &b),
        None => OUT_AT_MS.store(0, Ordering::Relaxed),
    }
}

/// Último nível da fala do Orion, se for recente.
pub fn output_level() -> Option<[f32; BANDS]> {
    load(&OUT_BANDS, &OUT_AT_MS)
}

// ---- F15.07: fase do turno pela palavra de ativação, para a barra de voz aparecer também nele ----
static WAKE_TURN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const TURNS: [&str; 5] = ["", "recording", "transcribing", "thinking", "speaking"];

/// Fase do turno pela palavra "Orion": `recording`, `transcribing`, `thinking`, `speaking` ou vazio.
pub fn set_wake_turn(status: &str) {
    let code = TURNS.iter().position(|t| *t == status).unwrap_or(0) as u8;
    WAKE_TURN.store(code, Ordering::Relaxed);
}

pub fn wake_turn() -> &'static str {
    TURNS.get(WAKE_TURN.load(Ordering::Relaxed) as usize).copied().unwrap_or("")
}

/// Volta a fase do turno a vazio quando sai de escopo (inclusive nos `return` do meio do turno).
pub struct WakeTurnGuard;
impl Drop for WakeTurnGuard {
    fn drop(&mut self) {
        set_wake_turn("");
    }
}

/// Energia de cada faixa na janela que termina em `fim` (Goertzel: barato e sem FFT).
pub fn measure(samples: &[f32], end: usize, rate: u32) -> [f32; BANDS] {
    let end = end.min(samples.len());
    let start = end.saturating_sub(WINDOW);
    let window = &samples[start..end];
    let mut out = [0.0f32; BANDS];
    if window.len() < 64 {
        return out;
    }
    let n = window.len() as f32;
    for (k, f) in CENTERS.iter().enumerate() {
        let w = 2.0 * std::f32::consts::PI * f / rate as f32;
        let c = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for (i, x) in window.iter().enumerate() {
            // janela de Hann para não vazar energia entre faixas
            let h = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1.0)).cos();
            let s0 = x * h + c * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let power = (s1 * s1 + s2 * s2 - c * s1 * s2).max(0.0);
        out[k] = (power.sqrt() / (n * 0.25)).min(4.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seno(freq: f32, rate: u32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin()).collect()
    }

    #[test]
    fn tom_puro_acende_a_faixa_dele() {
        let rate = 16_000;
        let v = measure(&seno(1200.0, rate, 2048), 2048, rate);
        let maior = v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(maior, 4, "1200 Hz é a quinta faixa: {v:?}");
        assert!(v.iter().all(|x| (0.0..=4.0).contains(x)));
    }

    #[test]
    fn microfone_so_mede_quando_pedido_e_esquece_ao_desligar() {
        let quadro: Vec<u8> = seno(450.0, 16_000, 512).iter().flat_map(|x| ((x * 12_000.0) as i16).to_le_bytes()).collect();
        want_mic_level(false);
        publish_mic_frame(&quadro);
        assert_eq!(mic_level(), None, "desligada, nada é medido");
        want_mic_level(true);
        publish_mic_frame(&quadro);
        let v = mic_level().expect("nível recente");
        assert!(v[2] > v[7], "450 Hz acende a terceira faixa: {v:?}");
        want_mic_level(false);
        assert_eq!(mic_level(), None);
        // a janela principal pede por um tempo: a barra desligar a dela não apaga o nível
        want_mic_level_for(60_000);
        publish_mic_frame(&quadro);
        want_mic_level(false);
        assert!(mic_level().is_some(), "ainda pedido pela janela");
        want_mic_level_for(0);
        want_mic_level(false);
        assert_eq!(mic_level(), None);
    }

    #[test]
    fn volume_cresce_com_a_voz_e_fica_entre_zero_e_um() {
        assert_eq!(loudness(&[0.0; BANDS]), 0.0);
        let baixa = loudness(&[0.02; BANDS]);
        let normal = loudness(&[0.2; BANDS]);
        assert!(baixa > 0.0 && baixa < normal && normal < 1.0, "{baixa} {normal}");
        assert_eq!(loudness(&[4.0; BANDS]), 1.0);
    }

    #[test]
    fn fase_do_turno_pela_palavra() {
        {
            let _g = WakeTurnGuard;
            set_wake_turn("thinking");
            assert_eq!(wake_turn(), "thinking");
            set_wake_turn("desconhecida");
            assert_eq!(wake_turn(), "");
            set_wake_turn("speaking");
        }
        assert_eq!(wake_turn(), "", "o guarda zera ao sair");
    }

    #[test]
    fn silencio_e_janela_curta_dao_zero() {
        assert_eq!(measure(&[0.0; 1024], 1024, 16_000), [0.0; BANDS]);
        assert_eq!(measure(&seno(440.0, 16_000, 32), 32, 16_000), [0.0; BANDS], "menos de 64 amostras");
        assert_eq!(measure(&[], 10, 16_000), [0.0; BANDS], "fim além do áudio não quebra");
    }
}
