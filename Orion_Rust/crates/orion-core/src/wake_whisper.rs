//! Detector da palavra "Orion" feito com Whisper local, sem modelo treinado.
//!
//! Custo baixo em escuta contínua: os quadros passam primeiro por um VAD (o Silero local quando
//! instalado, F15.05, que não confunde música e ruído com fala; senão a energia, que se adapta ao ruído
//! do ambiente); só trechos curtos de fala vão ao Whisper (modelo `base` quantizado, na GPU),
//! numa thread à parte, para não travar a captura. O texto é comparado de forma tolerante a variações
//! de pronúncia ("Órion", "Oriom", "O rion"). Nada vai para disco ou rede (REGRAS.md: wake só local).

use crate::wake::{rms, Detector, SpeechVad, FRAME_BYTES, SAMPLE_RATE};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;

/// Transcreve PCM int16 mono 16 kHz. `None` = falha ou sem fala.
pub type Transcribe = Arc<dyn Fn(&[u8]) -> Option<String> + Send + Sync>;

const PRE_ROLL: usize = 4; // ~128 ms antes do início da fala
const FIM_SILENCIO: usize = 11; // ~350 ms de silêncio fecham o trecho
const MIN_FALA: usize = 6; // ~190 ms: abaixo disso é estalo, não palavra
const MAX_TRECHO: usize = 80; // ~2,5 s: "Orion" cabe com folga; fala longa é cortada em pedaços
const MIN_AUDIO_S: f64 = 1.2; // o whisper.cpp recusa menos de 1 s; completa com silêncio
const PISO_RMS: f64 = 350.0;

pub struct WhisperWake {
    tx: SyncSender<(u64, Vec<u8>)>,
    achou: Arc<AtomicBool>,
    /// Sobe a cada `reset`: trecho na fila de antes da pausa não ativa depois dela.
    epoca: Arc<AtomicU64>,
    pre: VecDeque<Vec<u8>>,
    trecho: Vec<u8>,
    falando: bool,
    quadros_fala: usize,
    quadros_silencio: usize,
    ruido: f64,
    vad: Option<Box<dyn SpeechVad>>,
}

impl WhisperWake {
    pub fn new(transcrever: Transcribe) -> Self {
        let (tx, rx) = sync_channel::<(u64, Vec<u8>)>(2);
        let achou = Arc::new(AtomicBool::new(false));
        let flag = achou.clone();
        let epoca = Arc::new(AtomicU64::new(0));
        let epoca_atual = epoca.clone();
        std::thread::Builder::new()
            .name("orion-wake-whisper".into())
            .spawn(move || {
                // Termina sozinha quando o detector é descartado (o canal fecha).
                while let Ok((epoca_trecho, mut pcm)) = rx.recv() {
                    if epoca_trecho != epoca_atual.load(Ordering::SeqCst) {
                        continue;
                    }
                    let minimo = (SAMPLE_RATE as f64 * MIN_AUDIO_S) as usize * 2;
                    if pcm.len() < minimo {
                        pcm.resize(minimo, 0);
                    }
                    // reset durante a transcrição também descarta o resultado
                    if transcrever(&pcm).is_some_and(|t| contem_orion(&t)) && epoca_trecho == epoca_atual.load(Ordering::SeqCst) {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
            })
            .ok();
        Self { tx, achou, epoca, pre: VecDeque::new(), trecho: Vec::new(), falando: false, quadros_fala: 0, quadros_silencio: 0, ruido: PISO_RMS / 3.0, vad: None }
    }

    /// Usa o VAD neural para decidir o que é fala; se ele falhar, volta para a energia.
    pub fn with_vad(mut self, vad: Box<dyn SpeechVad>) -> Self {
        self.vad = Some(vad);
        self
    }

    pub fn vad_name(&self) -> &'static str {
        self.vad.as_ref().map_or("energia", |v| v.name())
    }

    fn fechar(&mut self) {
        if self.quadros_fala >= MIN_FALA {
            let _ = self.tx.try_send((self.epoca.load(Ordering::SeqCst), std::mem::take(&mut self.trecho))); // fila cheia: descarta, nunca bloqueia
        }
        self.trecho.clear();
        self.falando = false;
        self.quadros_fala = 0;
        self.quadros_silencio = 0;
    }
}

impl Detector for WhisperWake {
    fn reset(&mut self) {
        self.epoca.fetch_add(1, Ordering::SeqCst);
        self.pre.clear();
        self.trecho.clear();
        self.falando = false;
        self.quadros_fala = 0;
        self.quadros_silencio = 0;
        self.achou.store(false, Ordering::SeqCst);
        if let Some(vad) = self.vad.as_mut() {
            vad.reset();
        }
    }

    fn feed(&mut self, pcm: &[u8]) -> bool {
        for quadro in pcm.chunks(FRAME_BYTES).filter(|q| q.len() == FRAME_BYTES) {
            let energia = rms(quadro);
            let limiar = (self.ruido * 3.0).max(PISO_RMS);
            let fala = match self.vad.as_mut().map(|v| v.speech(quadro)) {
                Some(Ok(fala)) => fala,
                Some(Err(_)) => {
                    self.vad = None;
                    energia >= limiar
                }
                None => energia >= limiar,
            };
            if !fala {
                // Piso de ruído com média móvel lenta, só em quadros sem fala.
                self.ruido = self.ruido * 0.98 + energia * 0.02;
            }
            if self.falando {
                self.trecho.extend_from_slice(quadro);
                if fala {
                    self.quadros_fala += 1;
                    self.quadros_silencio = 0;
                } else {
                    self.quadros_silencio += 1;
                }
                if self.quadros_silencio >= FIM_SILENCIO || self.trecho.len() >= MAX_TRECHO * FRAME_BYTES {
                    self.fechar();
                }
            } else if fala {
                self.falando = true;
                self.quadros_fala = 1;
                self.quadros_silencio = 0;
                self.trecho = self.pre.drain(..).flatten().collect();
                self.trecho.extend_from_slice(quadro);
            } else {
                self.pre.push_back(quadro.to_vec());
                if self.pre.len() > PRE_ROLL {
                    self.pre.pop_front();
                }
            }
        }
        self.achou.swap(false, Ordering::SeqCst)
    }

    fn name(&self) -> &'static str {
        "whisper"
    }
}

fn palavras(texto: &str) -> Vec<String> {
    crate::wake::normalizar(texto)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

fn distancia(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut linha: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut anterior = linha[0];
        linha[0] = i;
        for j in 1..=b.len() {
            let atual = linha[j];
            linha[j] = (linha[j] + 1).min(linha[j - 1] + 1).min(anterior + usize::from(a[i - 1] != b[j - 1]));
            anterior = atual;
        }
    }
    linha[b.len()]
}

fn parece_orion(p: &str) -> bool {
    const VARIANTES: [&str; 8] = ["orion", "oriom", "orian", "oriao", "orien", "orrion", "oryon", "orions"];
    const RECUSADAS: [&str; 4] = ["onion", "origem", "orgao", "orion's"];
    if RECUSADAS.contains(&p) {
        return false;
    }
    VARIANTES.contains(&p) || ((4..=6).contains(&p.chars().count()) && p.starts_with(['o', 'a', 'u', 'h']) && distancia(p, "orion") <= 1)
}

/// Aceita variações de pronúncia e de transcrição de "Orion" em PT-BR.
pub fn contem_orion(texto: &str) -> bool {
    let ps = palavras(texto);
    ps.iter().any(|p| parece_orion(p)) || ps.windows(2).any(|w| parece_orion(&format!("{}{}", w[0], w[1])))
}

/// Versão da confirmação da cascata (F15.06): o modelo acústico já disse que soou como "Orion", então
/// o texto só confirma. Duas palavras coladas valem só quando formam exatamente "orion" ("O Rion"),
/// para "o rio" e "o ri" não passarem por distância de uma letra.
pub fn contem_orion_estrito(texto: &str) -> bool {
    let ps = palavras(texto);
    ps.iter().any(|p| parece_orion(p)) || ps.windows(2).any(|w| matches!(format!("{}{}", w[0], w[1]).as_str(), "orion" | "oriom"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn aceita_variacoes_de_pronuncia() {
        for t in ["Orion", "Órion.", "Oriom", "Hey, Orion!", "ei órion, abre isso", "O rion", "Orian", "Oryon", "ORIÃO", "Orrion"] {
            assert!(contem_orion(t), "{t}");
        }
    }

    #[test]
    fn confirmacao_estrita_recusa_o_rio() {
        for t in ["o rio", "O rio está cheio", "o ri", "o rião"] {
            assert!(!contem_orion_estrito(t), "{t}");
        }
        for t in ["Orion", "Órion.", "O Rion", "ei órion, abre isso", "Oriom"] {
            assert!(contem_orion_estrito(t), "{t}");
        }
    }

    #[test]
    fn recusa_outras_palavras() {
        for t in ["obrigado", "origem", "oração", "onion", "Legendas pela comunidade", "", "ouro", "ontem", "horizonte"] {
            assert!(!contem_orion(t), "{t}");
        }
    }

    fn quadro(amp: i16) -> Vec<u8> {
        (0..512).flat_map(|i| (if i % 2 == 0 { amp } else { -amp }).to_le_bytes()).collect()
    }

    fn esperar(d: &mut WhisperWake) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(2) {
            if d.feed(&quadro(0)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn so_fala_chega_ao_whisper_e_detecta() {
        let chamadas = Arc::new(parking_lot::Mutex::new(Vec::<usize>::new()));
        let c = chamadas.clone();
        let mut d = WhisperWake::new(Arc::new(move |pcm| {
            c.lock().push(pcm.len());
            Some("Órion".into())
        }));
        for _ in 0..200 {
            assert!(!d.feed(&quadro(10))); // silêncio: nunca vai ao whisper
        }
        assert!(chamadas.lock().is_empty());
        for _ in 0..20 {
            d.feed(&quadro(6000));
        }
        let mut achou = false;
        for _ in 0..FIM_SILENCIO + 1 {
            achou |= d.feed(&quadro(10));
        }
        assert!(achou || esperar(&mut d));
        assert_eq!(chamadas.lock().len(), 1);
        assert!(chamadas.lock()[0] >= (SAMPLE_RATE as f64 * MIN_AUDIO_S) as usize * 2);
    }

    struct VadSempre(Option<bool>);
    impl SpeechVad for VadSempre {
        fn reset(&mut self) {}
        fn speech(&mut self, _: &[u8]) -> Result<bool, String> {
            self.0.ok_or_else(|| "falhou".to_string())
        }
    }

    #[test]
    fn com_silero_musica_alta_nao_vai_ao_whisper() {
        let n = Arc::new(parking_lot::Mutex::new(0));
        let c = n.clone();
        let mut d = WhisperWake::new(Arc::new(move |_| {
            *c.lock() += 1;
            Some("Órion".into())
        }))
        .with_vad(Box::new(VadSempre(Some(false))));
        assert_eq!(d.vad_name(), "silero");
        for _ in 0..300 {
            assert!(!d.feed(&quadro(6000))); // alto o tempo todo, mas não é fala
        }
        assert!(!esperar(&mut d));
        assert_eq!(*n.lock(), 0);
    }

    #[test]
    fn silero_que_falha_volta_para_energia() {
        let mut d = WhisperWake::new(Arc::new(|_| Some("Órion".into()))).with_vad(Box::new(VadSempre(None)));
        for _ in 0..20 {
            d.feed(&quadro(6000));
        }
        assert_eq!(d.vad_name(), "energia");
        let mut achou = false;
        for _ in 0..FIM_SILENCIO + 1 {
            achou |= d.feed(&quadro(10));
        }
        assert!(achou || esperar(&mut d));
    }

    #[test]
    fn deteccao_de_antes_do_reset_nao_ativa_depois() {
        let (liberar, espera) = std::sync::mpsc::channel::<()>();
        let espera = parking_lot::Mutex::new(espera);
        let mut d = WhisperWake::new(Arc::new(move |_| {
            let _ = espera.lock().recv_timeout(Duration::from_secs(5));
            Some("Órion".into())
        }));
        for _ in 0..20 {
            d.feed(&quadro(6000));
        }
        for _ in 0..FIM_SILENCIO + 1 {
            d.feed(&quadro(10));
        }
        // pausa (pânico, não perturbe) enquanto o trecho ainda está no Whisper
        d.reset();
        liberar.send(()).unwrap();
        assert!(!esperar(&mut d));
    }

    #[test]
    fn estalo_curto_e_texto_errado_nao_ativam() {
        let n = Arc::new(parking_lot::Mutex::new(0));
        let c = n.clone();
        let mut d = WhisperWake::new(Arc::new(move |_| {
            *c.lock() += 1;
            Some("obrigado".into())
        }));
        d.feed(&quadro(9000)); // 1 quadro: estalo
        for _ in 0..FIM_SILENCIO + 1 {
            d.feed(&quadro(10));
        }
        for _ in 0..20 {
            d.feed(&quadro(6000));
        }
        for _ in 0..FIM_SILENCIO + 1 {
            d.feed(&quadro(10));
        }
        assert!(!esperar(&mut d));
        assert_eq!(*n.lock(), 1);
    }
}
