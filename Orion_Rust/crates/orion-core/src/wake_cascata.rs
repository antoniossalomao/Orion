//! Palavra "Orion" em cascata (F15.06; REGRAS.md: wake word é só local; áudio só sai depois do "Orion").
//!
//! Três etapas, todas no computador, do mais barato ao mais caro:
//! 1. modelo acústico treinado para "Orion" (openWakeWord via oww-rs) ouve todo quadro;
//! 2. o VAD Silero (F15.05) confirma que houve fala de verdade no último 1,5 s: música, TV sem voz,
//!    ventilador e estalos não passam daqui;
//! 3. o Whisper local transcreve só os ~2 s que o modelo acústico apontou e procura "Orion" no texto
//!    (sem aceitar "o rio" por distância de uma letra).
//!
//! Sem o Silero, a etapa 2 é pulada; sem o Whisper, vale o modelo acústico (com ou sem o Silero). Os
//! quadros ficam só numa janela de ~2 s em memória e são descartados; nada vai para disco ou rede.
use crate::wake::{Detector, SpeechVad, FRAME_BYTES, SAMPLE_RATE};
use crate::wake_whisper::{contem_orion_estrito, Transcribe};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;

/// ~2 s de áudio: o oww-rs dispara 0,5 a 0,8 s depois do fim da palavra, então ela cabe inteira.
pub const JANELA_QUADROS: usize = 63;
/// ~1,5 s: o Silero precisa ter ouvido fala nesse intervalo para a ativação seguir.
pub const FALA_RECENTE_QUADROS: usize = 47;
/// O whisper.cpp recusa menos de 1 s; completa com silêncio.
const MIN_AUDIO_S: f64 = 1.2;

/// Contagem de cada etapa (só números; nenhum áudio).
#[derive(Debug, Default)]
pub struct CascataStats {
    pub acusticas: AtomicU64,
    pub sem_fala: AtomicU64,
    pub recusadas_whisper: AtomicU64,
    pub confirmadas: AtomicU64,
}

impl CascataStats {
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "acusticas": self.acusticas.load(Ordering::Relaxed),
            "sem_fala": self.sem_fala.load(Ordering::Relaxed),
            "recusadas_whisper": self.recusadas_whisper.load(Ordering::Relaxed),
            "confirmadas": self.confirmadas.load(Ordering::Relaxed),
        })
    }
}

struct Confirmador {
    tx: SyncSender<(u64, Vec<u8>)>,
    achou: Arc<AtomicBool>,
    /// Sobe a cada `reset`: confirmação de antes da pausa não ativa depois dela.
    epoca: Arc<AtomicU64>,
}

impl Confirmador {
    fn new(transcrever: Transcribe, stats: Arc<CascataStats>) -> Self {
        let (tx, rx) = sync_channel::<(u64, Vec<u8>)>(1);
        let achou = Arc::new(AtomicBool::new(false));
        let epoca = Arc::new(AtomicU64::new(0));
        let (flag, atual) = (achou.clone(), epoca.clone());
        let _ = std::thread::Builder::new().name("orion-wake-confirma".into()).spawn(move || {
            // Termina sozinha quando a cascata é descartada (o canal fecha).
            while let Ok((epoca_trecho, mut pcm)) = rx.recv() {
                if epoca_trecho != atual.load(Ordering::SeqCst) {
                    continue;
                }
                let minimo = (SAMPLE_RATE as f64 * MIN_AUDIO_S) as usize * 2;
                if pcm.len() < minimo {
                    pcm.resize(minimo, 0);
                }
                let ok = transcrever(&pcm).is_some_and(|t| contem_orion_estrito(&t));
                if epoca_trecho != atual.load(Ordering::SeqCst) {
                    continue;
                }
                if ok {
                    stats.confirmadas.fetch_add(1, Ordering::Relaxed);
                    flag.store(true, Ordering::SeqCst);
                } else {
                    stats.recusadas_whisper.fetch_add(1, Ordering::Relaxed);
                    tracing::info!(target: "orion.audit", "wake_cascata etapa=whisper resultado=recusada");
                }
            }
        });
        Self { tx, achou, epoca }
    }
}

pub struct Cascata {
    acustico: Box<dyn Detector>,
    vad: Option<Box<dyn SpeechVad>>,
    confirmador: Option<Confirmador>,
    janela: VecDeque<Vec<u8>>,
    /// Quadros desde o último quadro de fala (`usize::MAX` = nenhuma fala desde o reset).
    desde_fala: usize,
    stats: Arc<CascataStats>,
}

impl Cascata {
    pub fn new(acustico: Box<dyn Detector>) -> Self {
        Self { acustico, vad: None, confirmador: None, janela: VecDeque::with_capacity(JANELA_QUADROS + 1), desde_fala: usize::MAX, stats: Arc::default() }
    }

    /// Etapa 2: só segue quem teve fala no último 1,5 s, pelo Silero.
    pub fn with_vad(mut self, vad: Box<dyn SpeechVad>) -> Self {
        self.vad = Some(vad);
        self
    }

    /// Etapa 3: o Whisper local confirma "Orion" nos ~2 s que o modelo acústico apontou.
    pub fn with_confirmation(mut self, transcrever: Transcribe) -> Self {
        self.confirmador = Some(Confirmador::new(transcrever, self.stats.clone()));
        self
    }

    pub fn stats(&self) -> Arc<CascataStats> {
        self.stats.clone()
    }

    /// Etapas ativas, na ordem, para o estado da escuta e para a homologação.
    pub fn pipeline(&self) -> String {
        let mut etapas = vec!["acustico"];
        if self.vad.is_some() {
            etapas.push("silero");
        }
        if self.confirmador.is_some() {
            etapas.push("whisper");
        }
        etapas.join("+")
    }

    fn quadro(&mut self, quadro: &[u8]) -> bool {
        self.janela.push_back(quadro.to_vec());
        if self.janela.len() > JANELA_QUADROS {
            self.janela.pop_front();
        }
        if let Some(vad) = self.vad.as_mut() {
            match vad.speech(quadro) {
                Ok(true) => self.desde_fala = 0,
                Ok(false) => self.desde_fala = self.desde_fala.saturating_add(1),
                Err(e) => {
                    // REGRAS.md: detecção local. Sem o Silero a etapa 2 some; o acústico e o Whisper seguem.
                    tracing::warn!("VAD Silero da palavra falhou ({e}); seguindo sem ele");
                    self.vad = None;
                }
            }
        }
        if !self.acustico.feed(quadro) {
            return false;
        }
        self.stats.acusticas.fetch_add(1, Ordering::Relaxed);
        if self.vad.is_some() && self.desde_fala > FALA_RECENTE_QUADROS {
            self.stats.sem_fala.fetch_add(1, Ordering::Relaxed);
            tracing::info!(target: "orion.audit", "wake_cascata etapa=silero resultado=sem_fala");
            return false;
        }
        match &self.confirmador {
            Some(c) => {
                let pcm: Vec<u8> = self.janela.iter().flatten().copied().collect();
                // Fila cheia (outra confirmação em curso): descarta, nunca bloqueia a captura.
                let _ = c.tx.try_send((c.epoca.load(Ordering::SeqCst), pcm));
                false
            }
            None => {
                self.stats.confirmadas.fetch_add(1, Ordering::Relaxed);
                true
            }
        }
    }
}

impl Detector for Cascata {
    fn reset(&mut self) {
        self.acustico.reset();
        if let Some(vad) = self.vad.as_mut() {
            vad.reset();
        }
        if let Some(c) = &self.confirmador {
            c.epoca.fetch_add(1, Ordering::SeqCst);
            c.achou.store(false, Ordering::SeqCst);
        }
        self.janela.clear();
        self.desde_fala = usize::MAX;
    }

    fn feed(&mut self, pcm: &[u8]) -> bool {
        let mut achou = false;
        for quadro in pcm.chunks(FRAME_BYTES).filter(|q| q.len() == FRAME_BYTES) {
            achou |= self.quadro(quadro);
        }
        if let Some(c) = &self.confirmador {
            achou |= c.achou.swap(false, Ordering::SeqCst);
        }
        achou
    }

    fn name(&self) -> &'static str {
        "cascata"
    }

    fn details(&self) -> serde_json::Value {
        let mut v = self.stats.json();
        v["etapas"] = self.pipeline().into();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use std::time::{Duration, Instant};

    /// Dispara no quadro `n` (contando desde o reset).
    struct Acustico {
        em: usize,
        visto: usize,
    }
    impl Detector for Acustico {
        fn reset(&mut self) {
            self.visto = 0;
        }
        fn feed(&mut self, _: &[u8]) -> bool {
            self.visto += 1;
            self.visto == self.em
        }
    }

    /// Fala nos quadros `inicio..fim` (contando desde o reset), ou falha.
    struct Vad {
        inicio: usize,
        fim: usize,
        visto: usize,
        falha: bool,
    }
    impl SpeechVad for Vad {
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

    fn quadro() -> Vec<u8> {
        vec![0u8; FRAME_BYTES]
    }

    fn rodar(c: &mut Cascata, n: usize) -> usize {
        (0..n).filter(|_| c.feed(&quadro())).count()
    }

    fn esperar(c: &mut Cascata) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(2) {
            if c.feed(&quadro()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn so_acustico_ativa_direto() {
        let mut c = Cascata::new(Box::new(Acustico { em: 30, visto: 0 }));
        assert_eq!(c.pipeline(), "acustico");
        assert_eq!(rodar(&mut c, 100), 1);
        assert_eq!(c.stats().confirmadas.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn sem_fala_recente_o_silero_barra() {
        // Fala nos quadros 1-10; o acústico dispara no 80 (muito depois): música, não voz.
        let mut c = Cascata::new(Box::new(Acustico { em: 80, visto: 0 })).with_vad(Box::new(Vad { inicio: 1, fim: 11, visto: 0, falha: false }));
        assert_eq!(rodar(&mut c, 120), 0);
        assert_eq!(c.stats().sem_fala.load(Ordering::Relaxed), 1);
        // Fala até o quadro 70 e disparo no 80: dentro do 1,5 s, passa.
        let mut c = Cascata::new(Box::new(Acustico { em: 80, visto: 0 })).with_vad(Box::new(Vad { inicio: 40, fim: 71, visto: 0, falha: false }));
        assert_eq!(rodar(&mut c, 120), 1);
        assert_eq!(c.pipeline(), "acustico+silero");
    }

    #[test]
    fn silero_que_falha_sai_da_cascata_sem_derrubar_a_escuta() {
        let mut c = Cascata::new(Box::new(Acustico { em: 20, visto: 0 })).with_vad(Box::new(Vad { inicio: 0, fim: 0, visto: 0, falha: true }));
        assert_eq!(rodar(&mut c, 40), 1);
        assert_eq!(c.pipeline(), "acustico");
    }

    #[test]
    fn whisper_confirma_ou_recusa_com_a_janela_de_dois_segundos() {
        let recebido = Arc::new(Mutex::new(Vec::<usize>::new()));
        let r = recebido.clone();
        let mut c = Cascata::new(Box::new(Acustico { em: 100, visto: 0 })).with_confirmation(Arc::new(move |pcm| {
            r.lock().push(pcm.len());
            Some("Órion.".into())
        }));
        assert_eq!(c.pipeline(), "acustico+whisper");
        assert_eq!(rodar(&mut c, 100), 0); // o disparo acústico sozinho não ativa
        assert!(esperar(&mut c));
        assert_eq!(recebido.lock().as_slice(), &[JANELA_QUADROS * FRAME_BYTES]);

        let mut c = Cascata::new(Box::new(Acustico { em: 10, visto: 0 })).with_confirmation(Arc::new(|_| Some("bom dia".into())));
        rodar(&mut c, 10);
        assert!(!esperar(&mut c));
        assert_eq!(c.stats().recusadas_whisper.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn reset_descarta_confirmacao_em_curso() {
        let mut c = Cascata::new(Box::new(Acustico { em: 5, visto: 0 })).with_confirmation(Arc::new(|_| {
            std::thread::sleep(Duration::from_millis(200));
            Some("Orion".into())
        }));
        rodar(&mut c, 5);
        c.reset(); // pausa ou pânico no meio da transcrição
        std::thread::sleep(Duration::from_millis(400));
        assert!(!c.feed(&quadro()));
        assert_eq!(c.stats().confirmadas.load(Ordering::Relaxed), 0);
    }
}
