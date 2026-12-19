//! Presença na mesa pela câmera (F18.05; REGRAS.md: presença só pausa e retoma, cumprimenta, e bloqueia
//! só com a sua confirmação; nunca envia nada para fora).
//!
//! Opt-in (`ORION_PRESENCE_CAMERA`, Configurações › Voz e câmera › Presença na mesa), por cima da
//! presença (`ORION_PRESENCE_ENABLED`) e da câmera. Teclado e mouse continuam sendo o sinal principal:
//! enquanto você usa o computador, a câmera não liga. Ela só olha quando falta esse sinal:
//!
//! - presente e sem teclado nem mouse há metade do limite de saída: um quadro de vez em quando para saber
//!   se você só está lendo; duas leituras seguidas sem rosto contam como saída;
//! - ausente: um quadro a cada 10 s (a cada 30 s depois de meia hora fora) para cumprimentar assim que
//!   você sentar. A chegada pede rosto em dois quadros seguidos e, com rosto cadastrado, que seja o seu.
//!
//! Cada leitura abre a câmera, lê um quadro, fecha, e a análise (luz e Haar numa cópia de 160 px) roda
//! na memória: nenhuma imagem vai a disco, ao banco ou para fora. Se outro módulo já está com a câmera
//! aberta, a leitura usa o quadro dele (`camera::shared_frame`) em vez de abrir o dispositivo de novo.
//! Tela bloqueada, pânico, câmera desligada ou a chave de privacidade fechada: nenhuma leitura (`gate`).
//!
//! A saída e a volta viram eventos locais (`subscribe`): a janela esconde o Orion e segura notificação
//! e som do sistema enquanto você está fora; na volta, mostra a janela de novo e cumprimenta com a
//! contagem do que esperou. Os avisos continuam na caixa de atividade e no Telegram como antes.

use crate::camera::{capture_gray, shared_frame, GrayFrame};
use crate::rosto::Rostos;
use crate::rosto_lbph::analyze_frame;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// Nome do rosto cadastrado do dono (o mesmo de `orion rosto` e da presença antiga).
pub const OWNER: &str = "antonio";
/// Quadro compartilhado mais velho que isto não serve: abre a câmera.
const SHARED_MAX_AGE: Duration = Duration::from_millis(1500);
/// Quadros descartados ao abrir a câmera (a exposição automática entrega os primeiros escuros).
const WARMUP_FRAMES: u32 = 6;
/// Espera entre os dois quadros que confirmam a chegada.
const CONFIRM_GAP: Duration = Duration::from_millis(700);

/// O que um quadro mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Face,
    Nobody,
    /// Escuro ou chapado demais para dizer.
    Unknown,
}

impl Seen {
    fn label(self) -> &'static str {
        match self {
            Seen::Face => "rosto",
            Seen::Nobody => "ninguem",
            Seen::Unknown => "escuro",
        }
    }
}

/// Luz e Haar (`rosto_lbph::analyze_frame`) sobre o quadro cinza já reduzido.
pub fn look(frame: &GrayFrame) -> Seen {
    let a = analyze_frame(&frame.luma, frame.w as usize, frame.h as usize);
    if !a.light.is_enough() {
        Seen::Unknown
    } else if a.face.is_some() {
        Seen::Face
    } else {
        Seen::Nobody
    }
}

/// Ritmo das leituras, a partir do limite de saída (`ORION_PRESENCE_CAMERA_AWAY_S`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeskConfig {
    /// Sem teclado/mouse e sem rosto por este tempo: ausente.
    pub away_s: f64,
    /// Antes disto sem teclado/mouse, a câmera nem liga.
    pub idle_before_check_s: f64,
    /// Intervalo entre leituras enquanto você está presente e parado.
    pub check_present_s: f64,
    /// Intervalo entre leituras enquanto você está fora.
    pub check_away_s: f64,
    /// Fora há mais de `long_away_after_s`: leituras mais espaçadas.
    pub check_long_away_s: f64,
    pub long_away_after_s: f64,
}

impl DeskConfig {
    /// `away_s` entre 30 s e 1 h. Com 90 s: câmera a partir de 45 s parado, uma leitura a cada ~22 s, e a
    /// segunda leitura vazia cai perto dos 90 s.
    pub fn new(away_s: u32) -> Self {
        let away = away_s.clamp(30, 3600) as f64;
        Self {
            away_s: away,
            idle_before_check_s: (away / 2.0).max(20.0),
            check_present_s: (away / 4.0).clamp(10.0, 60.0),
            check_away_s: 10.0,
            check_long_away_s: 30.0,
            long_away_after_s: 1800.0,
        }
    }
}

/// Resultado de uma rodada: o sinal de rosto para `Presenca::avaliar_com` e se ele é confiável. Sem
/// leitura confiável (câmera fora, escuro, tela bloqueada), quem chama volta ao limite de minutos da
/// presença antiga, para a câmera quebrada não esconder o Orion depois de 90 s lendo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeskSignal {
    pub face: Option<bool>,
    pub reliable: bool,
}

pub type Grab = Arc<dyn Fn() -> Result<Arc<GrayFrame>, String> + Send + Sync>;
pub type Gate = Arc<dyn Fn() -> bool + Send + Sync>;
pub type OwnerCheck = Arc<dyn Fn(&GrayFrame) -> Option<bool> + Send + Sync>;
pub type Pause = Arc<dyn Fn(Duration) + Send + Sync>;
pub type Classify = Arc<dyn Fn(&GrayFrame) -> Seen + Send + Sync>;

#[derive(Debug, Default)]
struct State {
    last_check: Option<f64>,
    misses: u32,
    last: Option<DeskSignal>,
    away_since: Option<f64>,
    camera_failed: bool,
}

pub struct DeskCamera {
    pub cfg: DeskConfig,
    grab: Grab,
    gate: Gate,
    owner: Option<OwnerCheck>,
    pause: Pause,
    classify: Classify,
    st: Mutex<State>,
}

impl DeskCamera {
    pub fn new(cfg: DeskConfig, grab: Grab, gate: Gate, owner: Option<OwnerCheck>) -> Self {
        Self { cfg, grab, gate, owner, pause: Arc::new(std::thread::sleep), classify: Arc::new(look), st: Mutex::new(State::default()) }
    }

    /// Webcam `device` (ou o quadro de quem já está com ela aberta); dono pelo `Rostos`, se houver
    /// cadastro.
    pub fn with_device(cfg: DeskConfig, device: i32, gate: Gate, rostos: Option<Arc<Rostos>>) -> Self {
        let grab: Grab = Arc::new(move || {
            if let Some(f) = shared_frame(SHARED_MAX_AGE) {
                return Ok(f);
            }
            capture_gray(device, WARMUP_FRAMES).map(Arc::new).map_err(|e| e.to_string())
        });
        let owner = rostos.map(|r| -> OwnerCheck { Arc::new(move |frame: &GrayFrame| owner_matches(&r, frame)) });
        Self::new(cfg, grab, gate, owner)
    }

    /// Troca a espera entre os quadros de confirmação e a leitura do quadro (testes).
    pub fn with_test_hooks(mut self, pause: Pause, classify: Classify) -> Self {
        self.pause = pause;
        self.classify = classify;
        self
    }

    fn read(&self) -> Result<(Seen, Arc<GrayFrame>), String> {
        let frame = (self.grab)()?;
        Ok(((self.classify)(&frame), frame))
    }

    /// Uma rodada. `idle_s`: segundos sem teclado/mouse; `present`: estado atual da presença; `locked`:
    /// tela do sistema bloqueada. Só abre a câmera quando está na hora; entre leituras repete a última.
    pub fn signal(&self, now: f64, idle_s: Option<f64>, present: bool, locked: Option<bool>) -> DeskSignal {
        let mut st = self.st.lock();
        if present {
            st.away_since = None;
        } else if st.away_since.is_none() {
            st.away_since = Some(now);
        }
        // mexendo no computador: é presença, e a câmera fica desligada
        if idle_s.is_some_and(|i| i < self.cfg.idle_before_check_s) {
            st.misses = 0;
            st.last = None;
            return DeskSignal { face: None, reliable: true };
        }
        // REGRAS.md: a comparação de presença só roda com a tela desbloqueada e a câmera ligada
        if locked == Some(true) || !(self.gate)() {
            st.misses = 0;
            st.last = None;
            st.last_check = None;
            return DeskSignal { face: None, reliable: false };
        }
        let interval = if present {
            self.cfg.check_present_s
        } else if st.away_since.is_some_and(|t| now - t >= self.cfg.long_away_after_s) {
            self.cfg.check_long_away_s
        } else {
            self.cfg.check_away_s
        };
        if let (Some(last), Some(at)) = (st.last, st.last_check) {
            if now - at < interval {
                return last;
            }
        }
        st.last_check = Some(now);
        let first = self.read();
        let out = match first {
            Err(e) => {
                if !st.camera_failed {
                    tracing::warn!("presença na mesa sem câmera: {e}");
                }
                st.camera_failed = true;
                DeskSignal { face: None, reliable: false }
            }
            Ok((seen, frame)) => {
                st.camera_failed = false;
                let out = match (present, seen) {
                    (_, Seen::Unknown) => DeskSignal { face: None, reliable: false },
                    (true, Seen::Face) => {
                        st.misses = 0;
                        DeskSignal { face: Some(true), reliable: true }
                    }
                    (true, Seen::Nobody) => {
                        st.misses += 1;
                        // uma leitura vazia pode ser você virado para o lado: só a segunda conta
                        DeskSignal { face: Some(st.misses < 2), reliable: true }
                    }
                    (false, Seen::Nobody) => DeskSignal { face: Some(false), reliable: true },
                    (false, Seen::Face) => self.confirm_arrival(&frame),
                };
                tracing::info!(target: "orion.audit", "camera_presenca_mesa visto={} presente={present} rosto={:?}", seen.label(), out.face);
                out
            }
        };
        st.last = Some(out);
        out
    }

    /// Rosto num quadro com você fora: confirma num segundo quadro (quem só passou atrás da mesa não
    /// conta) e, com rosto cadastrado, confere se é o dono.
    fn confirm_arrival(&self, first: &GrayFrame) -> DeskSignal {
        (self.pause)(CONFIRM_GAP);
        let second = match self.read() {
            Ok((Seen::Face, f)) => f,
            Ok(_) => return DeskSignal { face: Some(false), reliable: true },
            Err(_) => return DeskSignal { face: None, reliable: false },
        };
        let owner = self.owner.as_ref().and_then(|check| check(&second).or_else(|| check(first)));
        match owner {
            Some(false) => {
                tracing::info!(target: "orion.audit", "camera_presenca_mesa rosto_desconhecido");
                DeskSignal { face: Some(false), reliable: true }
            }
            _ => DeskSignal { face: Some(true), reliable: true },
        }
    }
}

/// `None` sem cadastro; com cadastro, compara o quadro (em JPEG cinza na memória) com o rosto do dono.
fn owner_matches(rostos: &Rostos, frame: &GrayFrame) -> Option<bool> {
    if !rostos.disponivel() || !rostos.cadastrado(OWNER) {
        return None;
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90).encode(&frame.luma, frame.w, frame.h, image::ExtendedColorType::L8).ok()?;
    rostos.e_voce(&jpeg, OWNER)
}

// ── eventos locais: saída e volta ─────────────────────────────────────────────

/// O que a janela faz com a presença na mesa.
#[derive(Debug, Clone, PartialEq)]
pub enum DeskEvent {
    /// Você saiu: esconder o Orion e segurar notificação e som do sistema.
    Left,
    /// Você voltou: mostrar o Orion e cumprimentar. `held`: notificações do sistema seguradas.
    Back { held: u32, away_s: f64 },
}

static SUBSCRIBERS: Mutex<Vec<mpsc::Sender<DeskEvent>>> = Mutex::new(Vec::new());
static HOLDING: AtomicBool = AtomicBool::new(false);
static HELD: AtomicU32 = AtomicU32::new(0);
static LEFT_AT: Mutex<Option<f64>> = Mutex::new(None);

/// Recebe as saídas e voltas (a janela, no mesmo processo). Nada disso sai do computador.
pub fn subscribe() -> mpsc::Receiver<DeskEvent> {
    let (tx, rx) = mpsc::channel();
    SUBSCRIBERS.lock().push(tx);
    rx
}

fn publish(ev: DeskEvent) {
    SUBSCRIBERS.lock().retain(|tx| tx.send(ev.clone()).is_ok());
}

/// Você está fora: notificação e som do sistema esperam.
pub fn holding() -> bool {
    HOLDING.load(Ordering::Relaxed)
}

/// Quem segurou uma notificação do sistema conta aqui; a volta diz quantas foram.
pub fn hold_one() {
    HELD.fetch_add(1, Ordering::Relaxed);
}

/// Registra a saída e avisa a janela.
pub fn left(now: f64) {
    HELD.store(0, Ordering::Relaxed);
    HOLDING.store(true, Ordering::Relaxed);
    *LEFT_AT.lock() = Some(now);
    publish(DeskEvent::Left);
}

/// Registra a volta e avisa a janela com o que esperou.
pub fn back(now: f64) {
    HOLDING.store(false, Ordering::Relaxed);
    let held = HELD.swap(0, Ordering::Relaxed);
    let away_s = LEFT_AT.lock().take().map(|t| (now - t).max(0.0)).unwrap_or(0.0);
    publish(DeskEvent::Back { held, away_s });
}

/// Presença na mesa desligada ou reconfigurada: nada fica segurado.
pub fn release() {
    HOLDING.store(false, Ordering::Relaxed);
    HELD.store(0, Ordering::Relaxed);
    LEFT_AT.lock().take();
}

/// Os testes que mexem nos eventos globais rodam um de cada vez.
#[cfg(test)]
pub(crate) static TEST_EVENTS: Mutex<()> = Mutex::new(());

/// Texto da volta, em pt-BR ou inglês, sem gênero ("Olá de novo", não "bem-vindo").
pub fn greeting(name: &str, held: u32, english: bool) -> String {
    let name = name.trim();
    let first = match (english, name.is_empty()) {
        (false, false) => format!("Olá de novo, {name}."),
        (false, true) => "Olá de novo.".to_string(),
        (true, false) => format!("Welcome back, {name}."),
        (true, true) => "Welcome back.".to_string(),
    };
    match (english, held) {
        (_, 0) => first,
        (false, 1) => format!("{first} 1 aviso esperou por você."),
        (false, n) => format!("{first} {n} avisos esperaram por você."),
        (true, 1) => format!("{first} 1 notice waited for you."),
        (true, n) => format!("{first} {n} notices waited for you."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn plain(v: u8, seq: u64) -> Arc<GrayFrame> {
        Arc::new(GrayFrame { w: 64, h: 48, luma: vec![v; 64 * 48], seq, rgb: None })
    }

    /// Câmera de teste: cada leitura tira um `Seen` da fila (vazia = ninguém) e o devolve marcado no
    /// `seq` do quadro; a classificação lê a marca.
    fn camera(seq: Vec<Result<Seen, String>>, gate: bool, owner: Option<bool>) -> (DeskCamera, Arc<AtomicU32>) {
        let queue = Arc::new(Mutex::new(VecDeque::from(seq)));
        let reads = Arc::new(AtomicU32::new(0));
        let r = reads.clone();
        let grab: Grab = Arc::new(move || {
            r.fetch_add(1, Ordering::Relaxed);
            match queue.lock().pop_front().unwrap_or(Ok(Seen::Nobody)) {
                Ok(Seen::Face) => Ok(plain(128, 1)),
                Ok(Seen::Nobody) => Ok(plain(128, 2)),
                Ok(Seen::Unknown) => Ok(plain(5, 3)),
                Err(e) => Err(e),
            }
        });
        let classify: Classify = Arc::new(|f: &GrayFrame| match f.seq {
            1 => Seen::Face,
            2 => Seen::Nobody,
            _ => Seen::Unknown,
        });
        let owner_check = owner.map(|o| -> OwnerCheck { Arc::new(move |_f: &GrayFrame| Some(o)) });
        let cam = DeskCamera::new(DeskConfig::new(90), grab, Arc::new(move || gate), owner_check).with_test_hooks(Arc::new(|_| {}), classify);
        (cam, reads)
    }

    fn sig(face: Option<bool>, reliable: bool) -> DeskSignal {
        DeskSignal { face, reliable }
    }

    #[test]
    fn quadro_escuro_ou_chapado_nao_decide() {
        assert_eq!(look(&plain(5, 0)), Seen::Unknown);
        assert_eq!(look(&plain(128, 0)), Seen::Unknown);
    }

    #[test]
    fn ritmo_segue_o_limite() {
        let c = DeskConfig::new(90);
        assert_eq!((c.away_s, c.idle_before_check_s, c.check_present_s), (90.0, 45.0, 22.5));
        assert_eq!(DeskConfig::new(5).away_s, 30.0);
        assert_eq!(DeskConfig::new(100_000).away_s, 3600.0);
    }

    #[test]
    fn mexendo_no_computador_a_camera_nao_liga() {
        let (cam, reads) = camera(vec![], true, None);
        assert_eq!(cam.signal(0.0, Some(3.0), true, Some(false)), sig(None, true));
        assert_eq!(cam.signal(5.0, Some(44.0), true, Some(false)), sig(None, true));
        assert_eq!(reads.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn tela_bloqueada_ou_chave_fechada_nao_le() {
        let (cam, reads) = camera(vec![], false, None);
        assert_eq!(cam.signal(0.0, Some(100.0), true, Some(false)), sig(None, false));
        let (cam2, reads2) = camera(vec![], true, None);
        assert_eq!(cam2.signal(0.0, Some(100.0), true, Some(true)), sig(None, false));
        assert_eq!(reads.load(Ordering::Relaxed) + reads2.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn lendo_parado_continua_presente_e_duas_leituras_vazias_contam_saida() {
        let (cam, reads) = camera(vec![Ok(Seen::Face), Ok(Seen::Nobody), Ok(Seen::Nobody)], true, None);
        assert_eq!(cam.signal(0.0, Some(50.0), true, Some(false)), sig(Some(true), true));
        // entre leituras repete a última, sem abrir a câmera
        assert_eq!(cam.signal(10.0, Some(60.0), true, Some(false)), sig(Some(true), true));
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert_eq!(cam.signal(23.0, Some(73.0), true, Some(false)), sig(Some(true), true));
        assert_eq!(cam.signal(46.0, Some(96.0), true, Some(false)), sig(Some(false), true));
        assert_eq!(reads.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn chegada_pede_dois_quadros_com_rosto() {
        let (cam, reads) = camera(vec![Ok(Seen::Face), Ok(Seen::Nobody)], true, None);
        assert_eq!(cam.signal(0.0, Some(500.0), false, Some(false)), sig(Some(false), true));
        assert_eq!(reads.load(Ordering::Relaxed), 2);
        let (cam, _) = camera(vec![Ok(Seen::Face), Ok(Seen::Face)], true, None);
        assert_eq!(cam.signal(0.0, Some(500.0), false, Some(false)), sig(Some(true), true));
    }

    #[test]
    fn com_rosto_cadastrado_so_o_dono_chega() {
        let (cam, _) = camera(vec![Ok(Seen::Face), Ok(Seen::Face)], true, Some(false));
        assert_eq!(cam.signal(0.0, Some(500.0), false, Some(false)), sig(Some(false), true));
        let (cam, _) = camera(vec![Ok(Seen::Face), Ok(Seen::Face)], true, Some(true));
        assert_eq!(cam.signal(0.0, Some(500.0), false, Some(false)), sig(Some(true), true));
    }

    #[test]
    fn fora_ha_muito_tempo_le_mais_espacado_e_camera_quebrada_nao_e_confiavel() {
        let (cam, reads) = camera(vec![], true, None);
        cam.signal(0.0, Some(500.0), false, Some(false));
        cam.signal(10.0, Some(510.0), false, Some(false));
        assert_eq!(reads.load(Ordering::Relaxed), 2);
        cam.signal(1800.0, Some(2300.0), false, Some(false));
        cam.signal(1815.0, Some(2315.0), false, Some(false));
        assert_eq!(reads.load(Ordering::Relaxed), 3);
        let (cam, _) = camera(vec![Err("sem webcam".into())], true, None);
        assert_eq!(cam.signal(0.0, Some(500.0), false, Some(false)), sig(None, false));
        let (cam, _) = camera(vec![Ok(Seen::Unknown)], true, None);
        assert_eq!(cam.signal(0.0, Some(500.0), true, Some(false)), sig(None, false));
    }

    #[test]
    fn saudacao_sem_genero_e_com_contagem() {
        assert_eq!(greeting("Antônio", 0, false), "Olá de novo, Antônio.");
        assert_eq!(greeting("Antônio", 1, false), "Olá de novo, Antônio. 1 aviso esperou por você.");
        assert_eq!(greeting("", 3, true), "Welcome back. 3 notices waited for you.");
    }

    #[test]
    fn eventos_de_saida_e_volta_contam_o_que_esperou() {
        let _g = TEST_EVENTS.lock();
        let rx = subscribe();
        left(100.0);
        assert!(holding());
        hold_one();
        hold_one();
        back(160.0);
        assert!(!holding());
        assert_eq!(rx.recv().unwrap(), DeskEvent::Left);
        assert_eq!(rx.recv().unwrap(), DeskEvent::Back { held: 2, away_s: 60.0 });
        release();
    }
}
