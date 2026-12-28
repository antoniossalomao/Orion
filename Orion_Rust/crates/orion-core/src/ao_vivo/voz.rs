//! Voz contínua do modo ao vivo (F28.06 e F28.07), no computador: microfone → detector de fala (Silero, ou
//! energia sem ele) → reconhecedor local (Whisper ou Parakeet, [`super::stt`]) numa thread própria. O modelo
//! fica carregado a sessão inteira, um só por sessão.
//!
//! - Durante a fala sai o texto parcial a cada ~0,7 s, só dos últimos segundos e só com o reconhecedor livre;
//!   o núcleo só age nele com comando reversível.
//! - Transcrição antecipada (F28 voz): com ~0,25 s de silêncio, o que foi dito já vai ao reconhecedor. Se a
//!   fala volta (o detector ouve fala, ou um som acima do ruído da sala), o resultado é jogado fora. Se a frase
//!   fecha só com silêncio a mais, o texto pronto vira o final na hora, e a frase fecha com 0,48 s em vez de
//!   0,6 s. Ideia do Freefall (MIT, `audio/early.py`) e do DeskDive (MIT/Apache, `early_asr_ms`), reescrita.
//! - Fala sua sustentada enquanto o Orion fala interrompe a fala dele (barge-in). Depois que a fala dele
//!   acaba, o microfone fica segurado ~0,4 s (a cauda da voz dele na sala) e uma frase final quase igual ao
//!   que ele acabou de dizer é descartada (eco).
//!
//! O áudio só existe no quadro atual e no trecho da frase em memória: nada vai para o disco nem sai do
//! computador (REGRAS.md: áudio só existe no quadro atual; captura e voz começam desligadas).

use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Quadros de 32 ms (512 amostras a 16 kHz).
pub const QUADRO_MS: u64 = 32;
/// Silêncio que fecha a frase sem texto antecipado pronto.
pub const SILENCIO_FIM_MS: u64 = 600;
/// Silêncio que fecha a frase quando o texto antecipado já está pronto e vale. Abaixo de ~0,5 s o Freefall
/// mediu palavras cortadas depois de pausa curta; com o texto pronto, 0,48 s não paga transcrição nenhuma.
pub const SILENCIO_RAPIDO_MS: u64 = 480;
/// Silêncio que dispara a transcrição antecipada.
pub const ANTECIPAR_MS: u64 = 250;
/// Novo áudio de fala entre dois textos parciais.
pub const PARCIAL_MS: u64 = 700;
/// O parcial só transcreve o fim da frase: custo fixo, mesmo numa frase longa.
pub const PARCIAL_JANELA_MS: u64 = 8_000;
/// Frase mais longa que isto é cortada e transcrita assim mesmo.
pub const FRASE_MAX_MS: u64 = 20_000;
/// Fala mais curta que isto é descartada (estalo, tosse).
pub const FRASE_MIN_MS: u64 = 250;
/// Silêncio que fica no fim do áudio do texto final (o resto do silêncio não precisa ser transcrito).
pub const CAUDA_FINAL_MS: u64 = 200;
/// Microfone segurado depois que a fala do Orion acaba: a cauda da voz dele ainda está na sala.
pub const SEGURA_MS: u64 = 400;
/// Só a frase que começa durante a fala do Orion ou até este tempo depois dela (a cauda segurada e um pouco
/// mais) é comparada com o que ele disse: uma resposta sua que repete as palavras dele, dita depois, passa.
pub const ECO_JANELA_MS: u64 = 600;
/// Teto do último texto falado guardado para a comparação de eco.
pub const ECO_TEXTO_MAX: usize = 1_500;
/// Pedidos na fila do reconhecedor (parcial, antecipada e final de uma frase; o de trás espera).
pub const FILA_STT: usize = 4;

const BYTES_POR_MS: usize = (orion_voice::RATE as usize / 1000) * 2;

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
    /// F28 voz: qual reconhecedor (Whisper, o padrão, ou Parakeet).
    pub motor: super::stt::Motor,
    /// Pasta do Parakeet TDT 0.6B v3 em ONNX (encoder, decoder_joint e vocab.txt).
    pub parakeet: Option<PathBuf>,
}

// ── piso de ruído ──────────────────────────────────────────────────────────

/// Quadros baixos lembrados para o piso de ruído (~1,6 s).
const PISO_QUADROS: usize = 50;
/// Limite de som (RMS em amostras int16) entre o mínimo e o máximo: acima dele, "voltou a falar".
const PISO_MIN: f32 = 380.0;
const PISO_MAX: f32 = 650.0;

/// Piso de ruído adaptativo: aprende só com quadros baixos (o ventilador da sala) e tem teto.
/// Ideia do opendive (MIT, `app/speech.js`, `NoiseFloor`), reescrita.
#[derive(Debug, Clone)]
pub struct PisoDeRuido {
    baixos: [f32; PISO_QUADROS],
    n: usize,
    limite: f32,
}

impl Default for PisoDeRuido {
    fn default() -> Self {
        Self { baixos: [0.0; PISO_QUADROS], n: 0, limite: PISO_MIN }
    }
}

impl PisoDeRuido {
    /// O quadro tem som acima do ruído da sala? Quadro baixo ensina o piso.
    pub fn alto(&mut self, pcm: &[u8]) -> bool {
        let rms = rms(pcm);
        let alto = rms > self.limite;
        if !alto {
            self.baixos[self.n % PISO_QUADROS] = rms;
            self.n += 1;
            if self.n.is_multiple_of(10) {
                let mut v: Vec<f32> = self.baixos[..self.n.min(PISO_QUADROS)].to_vec();
                v.sort_by(|a, b| a.total_cmp(b));
                let p20 = v[(v.len() / 5).min(v.len() - 1)];
                self.limite = (p20 * 1.65).clamp(PISO_MIN, PISO_MAX);
            }
        }
        alto
    }

    pub fn limite(&self) -> f32 {
        self.limite
    }
}

fn rms(pcm: &[u8]) -> f32 {
    let n = pcm.len() / 2;
    if n == 0 {
        return 0.0;
    }
    let soma: f64 = pcm.chunks_exact(2).map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])).powi(2)).sum();
    (soma / n as f64).sqrt() as f32
}

// ── frase ──────────────────────────────────────────────────────────────────

/// Transcrição antecipada em curso ou pronta.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Antecipada {
    /// Pedido no reconhecedor (`None` até a escuta mandar).
    id: Option<u64>,
    /// Bytes da frase que ela cobre.
    bytes: usize,
    texto: Option<String>,
}

/// O que sobra quando a frase fecha.
#[derive(Debug, PartialEq, Eq)]
pub enum Fechamento {
    /// O texto antecipado cobre tudo o que foi dito: é o final, sem transcrever de novo.
    Pronto(String),
    /// A antecipada cobre tudo, mas ainda não voltou: o final é o resultado dela. O áudio fica para o caso de
    /// ela falhar.
    Esperar { id: u64, pcm: Vec<u8> },
    /// Transcrever o áudio da frase inteira (sem o silêncio do fim).
    Transcrever(Vec<u8>),
}

/// Contagem de quadros para a frase (parte pura, testada fora do Windows).
#[derive(Debug, Default)]
pub struct Frase {
    pub pcm: Vec<u8>,
    falando: bool,
    /// Desde a última fala que o detector ouviu: fecha a frase.
    silencio: u64,
    /// Desde a última fala ou som acima do ruído: dispara a antecipada.
    quieto: u64,
    /// Já antecipou nesta pausa (só antecipa de novo depois de fala ou som novo).
    antecipou: bool,
    desde_parcial: u64,
    pub inicio: Option<Instant>,
    ultimo_som: Option<Instant>,
    /// Bytes da frase no último quadro de fala.
    bytes_fala: usize,
    antecipada: Option<Antecipada>,
    piso: PisoDeRuido,
    /// Antecipadas jogadas fora porque a fala voltou (para a medição).
    pub descartadas: u64,
}

/// O que fazer depois de um quadro.
#[derive(Debug, PartialEq, Eq)]
pub enum Passo {
    Nada,
    Comecou,
    Parcial,
    /// Mandar `pcm` inteiro ao reconhecedor como transcrição antecipada e avisar com [`Frase::antecipando`].
    Antecipar,
    Fechou,
    Descartar,
}

impl Frase {
    pub fn quadro(&mut self, pcm: &[u8], fala: bool, agora: Instant) -> Passo {
        let som = self.piso.alto(pcm);
        if fala {
            let comecou = !self.falando;
            self.falando = true;
            self.silencio = 0;
            self.quieto = 0;
            self.antecipou = false;
            self.ultimo_som = Some(agora);
            self.inicio.get_or_insert(agora);
            self.pcm.extend_from_slice(pcm);
            self.bytes_fala = self.pcm.len();
            self.desde_parcial += QUADRO_MS;
            self.largar_antecipada();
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
        if som {
            // uma última palavra baixa, abaixo do detector mas acima da sala: a antecipada já não cobre tudo.
            // O fechamento continua seguindo o detector (um ventilador não segura a frase aberta).
            self.largar_antecipada();
            self.quieto = 0;
            self.antecipou = false;
        } else {
            self.quieto += QUADRO_MS;
        }
        let fecha = if self.antecipada_pronta() { SILENCIO_RAPIDO_MS } else { SILENCIO_FIM_MS };
        if self.silencio >= fecha {
            return if self.ms_falados() < FRASE_MIN_MS { Passo::Descartar } else { Passo::Fechou };
        }
        if self.quieto >= ANTECIPAR_MS && !self.antecipou && self.antecipada.is_none() && self.ms_falados() >= FRASE_MIN_MS {
            self.antecipou = true;
            self.antecipada = Some(Antecipada { id: None, bytes: self.pcm.len(), texto: None });
            return Passo::Antecipar;
        }
        Passo::Nada
    }

    fn largar_antecipada(&mut self) {
        if self.antecipada.take().is_some() {
            self.descartadas += 1;
        }
    }

    /// A escuta mandou a antecipada ao reconhecedor com este id.
    pub fn antecipando(&mut self, id: u64) {
        if let Some(a) = self.antecipada.as_mut() {
            a.id = Some(id);
        }
    }

    /// A escuta não conseguiu mandar (fila cheia): a frase fecha do jeito de sempre.
    pub fn sem_antecipada(&mut self) {
        self.antecipada = None;
    }

    /// Voltou o resultado de um pedido antecipado. Só fica se ainda for o da frase e ainda valer; texto vazio
    /// ou erro não serve (o final transcreve tudo de novo).
    pub fn antecipada_chegou(&mut self, id: u64, texto: Option<String>) {
        let Some(a) = self.antecipada.as_mut().filter(|a| a.id == Some(id)) else { return };
        match texto.filter(|t| !t.trim().is_empty()) {
            Some(t) => a.texto = Some(t),
            None => self.antecipada = None,
        }
    }

    pub fn antecipada_pronta(&self) -> bool {
        self.antecipada.as_ref().is_some_and(|a| a.texto.is_some())
    }

    /// Fecha a frase (depois de `Passo::Fechou`) e diz como chegar ao texto final, com a hora em que a fala
    /// acabou e a em que começou. A frase fica limpa.
    pub fn fechar(&mut self) -> (Fechamento, Instant, Instant) {
        let fim = self.fim_da_fala();
        let inicio = self.inicio.unwrap_or(fim);
        let pcm = std::mem::take(&mut self.pcm);
        let antecipada = self.antecipada.take();
        let bytes_fala = self.bytes_fala;
        self.limpar();
        let pcm = cortar_cauda(pcm, bytes_fala);
        let fechamento = match antecipada {
            // a antecipada cobre tudo o que foi falado: depois dela só entrou silêncio
            Some(a) if a.bytes >= bytes_fala => match (a.texto, a.id) {
                (Some(t), _) => Fechamento::Pronto(t),
                (None, Some(id)) => Fechamento::Esperar { id, pcm },
                (None, None) => Fechamento::Transcrever(pcm),
            },
            _ => Fechamento::Transcrever(pcm),
        };
        (fechamento, fim, inicio)
    }

    pub fn ms(&self) -> u64 {
        (self.pcm.len() as u64 / 2) * 1000 / orion_voice::RATE as u64
    }

    fn ms_falados(&self) -> u64 {
        self.ms().saturating_sub(self.silencio)
    }

    /// Fim da frase para o texto parcial: só os últimos [`PARCIAL_JANELA_MS`].
    pub fn trecho_parcial(&self) -> &[u8] {
        let janela = PARCIAL_JANELA_MS as usize * BYTES_POR_MS;
        &self.pcm[self.pcm.len().saturating_sub(janela)..]
    }

    /// Hora em que a fala acabou (antes do silêncio que fechou a frase).
    pub fn fim_da_fala(&self) -> Instant {
        self.ultimo_som.unwrap_or_else(Instant::now)
    }

    /// Limpa a frase; o piso de ruído e a contagem de descartes continuam valendo na sessão.
    pub fn limpar(&mut self) {
        let piso = std::mem::take(&mut self.piso);
        let descartadas = self.descartadas;
        *self = Self { piso, descartadas, ..Self::default() };
    }
}

/// Áudio da frase até o último quadro de fala mais [`CAUDA_FINAL_MS`].
fn cortar_cauda(mut pcm: Vec<u8>, bytes_fala: usize) -> Vec<u8> {
    let ate = (bytes_fala + CAUDA_FINAL_MS as usize * BYTES_POR_MS).min(pcm.len());
    pcm.truncate(ate);
    pcm
}

// ── eco ────────────────────────────────────────────────────────────────────

/// Segura o microfone depois da fala do Orion (parte pura). Ideia do DeskDive (MIT/Apache,
/// `src/models/brain/echo.rs`, `VOICE_HOLD`), reescrita.
#[derive(Debug, Default)]
pub struct Segura {
    falava: bool,
    ate: Option<Instant>,
}

impl Segura {
    /// O quadro ainda é da fala do Orion (tocando ou na cauda)? Aí só fala sustentada conta.
    pub fn quadro(&mut self, orion_falando: bool, agora: Instant) -> bool {
        if orion_falando {
            self.falava = true;
            self.ate = None;
            return true;
        }
        if std::mem::take(&mut self.falava) {
            self.ate = Some(agora + Duration::from_millis(SEGURA_MS));
        }
        match self.ate {
            Some(t) if agora < t => true,
            _ => {
                self.ate = None;
                false
            }
        }
    }

    /// Fala sustentada na cauda: é você, o microfone volta já.
    pub fn soltar(&mut self) {
        self.ate = None;
    }

    pub fn segurando(&self) -> bool {
        self.ate.is_some()
    }
}

/// O último texto que o Orion falou e quando a fala acabou, para descartar a voz dele que volta pelo
/// microfone. Guarda só o último texto, com teto.
#[derive(Debug, Default)]
pub struct Eco {
    estado: Mutex<(String, Option<Instant>, bool)>,
}

impl Eco {
    /// O Orion vai falar este texto.
    pub fn falou(&self, texto: &str) {
        let mut e = self.estado.lock();
        e.0 = texto.chars().take(ECO_TEXTO_MAX).collect();
        e.2 = true;
    }

    /// A fala do Orion acabou (ou foi interrompida).
    pub fn terminou(&self, agora: Instant) {
        let mut e = self.estado.lock();
        e.1 = Some(agora);
        e.2 = false;
    }

    /// A frase ouvida, que começou em `inicio_da_fala`, é a voz do Orion voltando?
    pub fn eh_eco(&self, ouvido: &str, inicio_da_fala: Instant) -> bool {
        let e = self.estado.lock();
        if e.0.is_empty() {
            return false;
        }
        let perto = e.2 || e.1.is_some_and(|t| inicio_da_fala <= t + Duration::from_millis(ECO_JANELA_MS));
        perto && parece_eco(ouvido, &e.0)
    }

    pub fn limpar(&self) {
        *self.estado.lock() = (String::new(), None, false);
    }
}

fn palavras(t: &str) -> Vec<String> {
    crate::tools::apps::model::sem_acento(t).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A maior parte das palavras ouvidas está no que o Orion falou (sem acento, sem pontuação). Frase de uma ou
/// duas palavras nunca é eco: "para" e "continua" sempre valem, mesmo que o Orion tenha dito essas palavras.
/// Ideia do open-skydive (MIT/Apache, `src/speech.rs`, `echo_of`), reescrita.
pub fn parece_eco(ouvido: &str, falado: &str) -> bool {
    let ouvidas = palavras(ouvido);
    if ouvidas.len() < 3 {
        return false;
    }
    let ditas: HashSet<String> = palavras(falado).into_iter().collect();
    let acertos = ouvidas.iter().filter(|w| ditas.contains(*w)).count();
    acertos * 10 >= ouvidas.len() * 7
}

// ── reconhecedor numa thread própria ───────────────────────────────────────

/// Tipo do pedido ao reconhecedor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Parcial,
    Antecipada,
    Final,
}

#[derive(Debug)]
pub struct Pedido {
    pub id: u64,
    pub tipo: Tipo,
    pub pcm: Vec<u8>,
}

#[derive(Debug)]
pub struct Resposta {
    pub id: u64,
    pub tipo: Tipo,
    pub texto: Result<String, String>,
    pub ms: u64,
}

/// Liga a thread do reconhecedor: carrega e aquece o modelo lá dentro, avisa quando ficou pronto e
/// transcreve os pedidos na ordem, um por vez. Acaba (e solta o modelo) quando quem manda os pedidos larga o
/// canal. A fila tem teto ([`FILA_STT`]); cada pedido tem no máximo [`FRASE_MAX_MS`] de áudio.
pub fn reconhecedor(cfg: ConfigVoz) -> Result<(std::sync::mpsc::SyncSender<Pedido>, std::sync::mpsc::Receiver<Resposta>), String> {
    let (tx_ped, rx_ped) = std::sync::mpsc::sync_channel::<Pedido>(FILA_STT);
    let (tx_resp, rx_resp) = std::sync::mpsc::channel::<Resposta>();
    let (tx_pronto, rx_pronto) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("orion-ao-vivo-stt".into())
        .spawn(move || {
            let mut stt = match super::stt::carregar(&cfg) {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx_pronto.send(Err(e));
                    return;
                }
            };
            // aquecimento: a primeira transcrição paga a preparação do modelo; meio segundo de silêncio agora
            // tira essa espera da sua primeira frase
            let _ = stt.transcrever(&vec![0u8; 16_000]);
            let _ = tx_pronto.send(Ok(()));
            while let Ok(p) = rx_ped.recv() {
                let t0 = Instant::now();
                let texto = stt.transcrever(&p.pcm);
                drop(p.pcm);
                if tx_resp.send(Resposta { id: p.id, tipo: p.tipo, texto, ms: t0.elapsed().as_millis() as u64 }).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    match rx_pronto.recv() {
        Ok(Ok(())) => Ok((tx_ped, rx_resp)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("o reconhecedor de fala parou ao carregar".into()),
    }
}

/// Final que espera a resposta de um pedido; `pcm` fica só enquanto ela é a antecipada (se ela falhar, o
/// final transcreve o áudio).
#[cfg(windows)]
struct FinalPendente {
    id: u64,
    fim: Instant,
    inicio: Instant,
    pcm: Option<Vec<u8>>,
}

/// Liga a escuta numa thread própria. `parar` encerra; `orion_falando` diz se a fala do Orion está tocando
/// (aí só a fala sustentada conta, e ela chama `interromper`); `eco` tem o que ele acabou de falar.
/// `nivel`: volume do microfone de 0 a 1 (bits de `f32`), para a bolinha do topo reagir à sua voz.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn ouvir(cfg: ConfigVoz, parar: Arc<AtomicBool>, orion_falando: Arc<AtomicBool>, eco: Arc<Eco>, nivel: Arc<std::sync::atomic::AtomicU32>, interromper: Arc<dyn Fn() + Send + Sync>, ao_ouvir: Arc<dyn Fn(Ouvido) + Send + Sync>) -> Result<(), String> {
    use std::sync::mpsc::SyncSender;
    super::stt::conferir(&cfg)?;
    std::thread::Builder::new()
        .name("orion-ao-vivo-voz".into())
        .spawn(move || {
            let (pedidos, respostas) = match reconhecedor(cfg.clone()) {
                Ok(c) => c,
                Err(e) => return ao_ouvir(Ouvido::Erro(format!("reconhecedor de fala local indisponível: {e}"))),
            };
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
            let mut segura = Segura::default();
            // quadros da cauda (no máximo SEGURA_MS), para não perder o começo da sua fala quando ela solta o
            // microfone
            let teto_cauda = (SEGURA_MS / QUADRO_MS) as usize + 1;
            let mut cauda: std::collections::VecDeque<(Vec<u8>, bool)> = std::collections::VecDeque::with_capacity(teto_cauda);
            let mut proximo_id: u64 = 1;
            let mut ocupado: usize = 0;
            let mut parcial: Option<u64> = None;
            let mut pendente: Option<FinalPendente> = None;
            // o final espera vaga na fila; parcial e antecipada desistem se ela estiver cheia
            let mandar = |pedidos: &SyncSender<Pedido>, id: &mut u64, ocupado: &mut usize, tipo: Tipo, pcm: Vec<u8>| -> Option<u64> {
                let este = *id;
                let p = Pedido { id: este, tipo, pcm };
                let ok = if tipo == Tipo::Final { pedidos.send(p).is_ok() } else { pedidos.try_send(p).is_ok() };
                ok.then(|| {
                    *id += 1;
                    *ocupado += 1;
                    este
                })
            };
            let entregar = |texto: Result<String, String>, fim: Instant, inicio: Instant| match texto {
                Ok(t) if !t.trim().is_empty() && !alucinacao(&t) => {
                    if eco.eh_eco(&t, inicio) {
                        tracing::debug!(target: "orion.ao_vivo", "frase descartada: era a voz do Orion");
                    } else {
                        ao_ouvir(Ouvido::Final { texto: t, fim_da_fala: fim });
                    }
                }
                Ok(_) => {}
                Err(e) => ao_ouvir(Ouvido::Erro(format!("transcrição falhou: {e}"))),
            };
            'escuta: while !parar.load(Ordering::SeqCst) {
                // resultados do reconhecedor, sem esperar
                while let Ok(r) = respostas.try_recv() {
                    ocupado = ocupado.saturating_sub(1);
                    tracing::trace!(target: "orion.ao_vivo", "stt {:?} em {} ms", r.tipo, r.ms);
                    match r.tipo {
                        Tipo::Parcial => {
                            if parcial == Some(r.id) {
                                parcial = None;
                                if let Ok(t) = r.texto {
                                    if !t.trim().is_empty() && !alucinacao(&t) {
                                        ao_ouvir(Ouvido::Parcial(t));
                                    }
                                }
                            }
                        }
                        Tipo::Antecipada | Tipo::Final => match pendente.take_if(|p| p.id == r.id) {
                            Some(FinalPendente { fim, inicio, pcm: Some(pcm), .. }) if r.texto.is_err() => {
                                // a antecipada falhou: o final transcreve o áudio da frase
                                match mandar(&pedidos, &mut proximo_id, &mut ocupado, Tipo::Final, pcm) {
                                    Some(id) => pendente = Some(FinalPendente { id, fim, inicio, pcm: None }),
                                    None => break 'escuta,
                                }
                            }
                            Some(p) => entregar(r.texto, p.fim, p.inicio),
                            None => frase.antecipada_chegou(r.id, r.texto.ok()),
                        },
                    }
                }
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
                                calibrando = Vec::new();
                            }
                            false
                        }
                    },
                };
                let tocando = orion_falando.load(Ordering::SeqCst);
                if segura.quadro(tocando, Instant::now()) {
                    // enquanto o Orion fala (e na cauda da voz dele), o microfone ouve a própria voz dele: só
                    // fala sua sustentada conta
                    let sustentada = if fala { barge.feed(&amostras) } else { barge.feed(&[0; orion_voice::FRAME]) };
                    frase.limpar();
                    parcial = None;
                    if tocando {
                        cauda.clear();
                        if sustentada {
                            interromper();
                        }
                        continue;
                    }
                    if cauda.len() >= teto_cauda {
                        cauda.pop_front();
                    }
                    cauda.push_back((q, fala));
                    if !sustentada {
                        continue;
                    }
                    // fala sua na cauda: o microfone volta já, com os quadros que ela segurou
                    segura.soltar();
                    for (g, f) in cauda.drain(..) {
                        if frase.quadro(&g, f, Instant::now()) == Passo::Comecou {
                            ao_ouvir(Ouvido::Inicio);
                        }
                    }
                    continue;
                }
                cauda.clear();
                match frase.quadro(&q, fala, Instant::now()) {
                    Passo::Nada => {}
                    Passo::Comecou => ao_ouvir(Ouvido::Inicio),
                    Passo::Parcial => {
                        // parcial só com o reconhecedor livre: não atrasa a antecipada nem o final
                        if ocupado == 0 {
                            parcial = mandar(&pedidos, &mut proximo_id, &mut ocupado, Tipo::Parcial, frase.trecho_parcial().to_vec());
                        }
                    }
                    Passo::Antecipar => match mandar(&pedidos, &mut proximo_id, &mut ocupado, Tipo::Antecipada, frase.pcm.clone()) {
                        Some(id) => frase.antecipando(id),
                        None => frase.sem_antecipada(),
                    },
                    Passo::Descartar => {
                        frase.limpar();
                        parcial = None;
                    }
                    Passo::Fechou => {
                        parcial = None;
                        let (fechamento, fim, inicio) = frase.fechar();
                        match fechamento {
                            Fechamento::Pronto(t) => entregar(Ok(t), fim, inicio),
                            Fechamento::Esperar { id, pcm } => pendente = Some(FinalPendente { id, fim, inicio, pcm: Some(pcm) }),
                            Fechamento::Transcrever(pcm) => match mandar(&pedidos, &mut proximo_id, &mut ocupado, Tipo::Final, pcm) {
                                Some(id) => pendente = Some(FinalPendente { id, fim, inicio, pcm: None }),
                                None => break,
                            },
                        }
                    }
                }
            }
            // sai da escuta: o canal de pedidos cai junto e a thread do reconhecedor solta o modelo
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
pub fn ouvir(_: ConfigVoz, _: Arc<AtomicBool>, _: Arc<AtomicBool>, _: Arc<Eco>, _: Arc<std::sync::atomic::AtomicU32>, _: Arc<dyn Fn() + Send + Sync>, _: Arc<dyn Fn(Ouvido) + Send + Sync>) -> Result<(), String> {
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

    const Q: [u8; 1024] = [0; 1024];

    /// Quadro com som (onda quadrada de amplitude `a`).
    fn quadro_com(a: i16) -> Vec<u8> {
        (0..512).flat_map(|i| (if i % 2 == 0 { a } else { -a }).to_le_bytes()).collect()
    }

    fn falar(f: &mut Frase, quadros: u64, t: Instant) {
        for i in 0..quadros {
            f.quadro(&Q, true, t + Duration::from_millis(QUADRO_MS * i));
        }
    }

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
            match f.quadro(&Q, false, t) {
                Passo::Fechou => {
                    fechou = true;
                    break;
                }
                Passo::Antecipar => f.antecipando(9),
                _ => {}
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
        assert_eq!(ultimo, Passo::Descartar, "estalo não pede antecipada");
    }

    #[test]
    fn antecipa_na_pausa_e_usa_o_texto_pronto_no_fim() {
        let mut f = Frase::default();
        let t = Instant::now();
        falar(&mut f, 20, t);
        let mut quadros_ate_antecipar = 0;
        loop {
            quadros_ate_antecipar += 1;
            if f.quadro(&Q, false, t) == Passo::Antecipar {
                break;
            }
            assert!(quadros_ate_antecipar < 20);
        }
        assert_eq!(quadros_ate_antecipar * QUADRO_MS, 256, "antecipa com ~250 ms de silêncio");
        f.antecipando(7);
        f.antecipada_chegou(6, Some("outro".into()));
        assert!(!f.antecipada_pronta(), "resultado de outro pedido não conta");
        f.antecipada_chegou(7, Some("abre o bloco de notas".into()));
        assert!(f.antecipada_pronta());
        let mut silencio = quadros_ate_antecipar * QUADRO_MS;
        loop {
            silencio += QUADRO_MS;
            if f.quadro(&Q, false, t) == Passo::Fechou {
                break;
            }
            assert!(silencio <= SILENCIO_FIM_MS);
        }
        assert!(silencio < SILENCIO_FIM_MS, "com o texto pronto a frase fecha antes");
        assert_eq!(silencio, SILENCIO_RAPIDO_MS);
        let (fechamento, _, _) = f.fechar();
        assert_eq!(fechamento, Fechamento::Pronto("abre o bloco de notas".into()));
        assert!(f.pcm.is_empty());
    }

    #[test]
    fn fala_que_volta_descarta_a_antecipada() {
        let mut f = Frase::default();
        let t = Instant::now();
        falar(&mut f, 20, t);
        while f.quadro(&Q, false, t) != Passo::Antecipar {}
        f.antecipando(1);
        f.antecipada_chegou(1, Some("abre o".into()));
        // continuou: "abre o ... bloco de notas"
        falar(&mut f, 10, t);
        assert!(!f.antecipada_pronta());
        assert_eq!(f.descartadas, 1);
        loop {
            match f.quadro(&Q, false, t) {
                Passo::Antecipar => f.antecipando(2),
                Passo::Fechou => break,
                _ => {}
            }
        }
        match f.fechar().0 {
            Fechamento::Esperar { id, pcm } => {
                assert_eq!(id, 2, "a segunda antecipada cobre tudo e ainda não voltou");
                assert!(!pcm.is_empty());
            }
            outro => panic!("esperava a antecipada nova: {outro:?}"),
        }
    }

    #[test]
    fn som_baixo_acima_da_sala_invalida_a_antecipada_sem_segurar_a_frase() {
        let mut f = Frase::default();
        let t = Instant::now();
        // sala quieta ensina o piso
        for _ in 0..30 {
            f.quadro(&quadro_com(50), false, t);
        }
        falar(&mut f, 20, t);
        while f.quadro(&quadro_com(50), false, t) != Passo::Antecipar {}
        f.antecipando(3);
        f.antecipada_chegou(3, Some("fecha".into()));
        // "...a janela", baixinho: o detector não pega, mas está bem acima da sala
        f.quadro(&quadro_com(2000), false, t);
        assert!(!f.antecipada_pronta());
        let mut n = 0;
        loop {
            match f.quadro(&quadro_com(50), false, t) {
                Passo::Antecipar => f.antecipando(4),
                Passo::Fechou => break,
                _ => {}
            }
            n += 1;
            assert!(n < 40, "o fechamento segue o detector de fala");
        }
        assert!(matches!(f.fechar().0, Fechamento::Esperar { id: 4, .. }));
    }

    #[test]
    fn antecipada_que_vem_vazia_nao_vira_final_nem_repete() {
        let mut f = Frase::default();
        let t = Instant::now();
        falar(&mut f, 20, t);
        while f.quadro(&Q, false, t) != Passo::Antecipar {}
        f.antecipando(4);
        f.antecipada_chegou(4, Some("  ".into()));
        loop {
            match f.quadro(&Q, false, t) {
                Passo::Antecipar => panic!("não antecipa de novo o mesmo áudio"),
                Passo::Fechou => break,
                _ => {}
            }
        }
        match f.fechar().0 {
            Fechamento::Transcrever(pcm) => {
                assert_eq!(pcm.len(), 20 * 1024 + CAUDA_FINAL_MS as usize * BYTES_POR_MS, "sem o silêncio inteiro do fim");
            }
            outro => panic!("{outro:?}"),
        }
    }

    #[test]
    fn parcial_so_dos_ultimos_segundos() {
        let mut f = Frase::default();
        let t = Instant::now();
        falar(&mut f, (FRASE_MAX_MS - 1000) / QUADRO_MS, t);
        assert!(f.trecho_parcial().len() <= PARCIAL_JANELA_MS as usize * BYTES_POR_MS);
        assert!(f.pcm.len() > f.trecho_parcial().len());
    }

    #[test]
    fn limpar_guarda_o_piso_de_ruido() {
        let mut f = Frase::default();
        let t = Instant::now();
        for _ in 0..60 {
            f.quadro(&quadro_com(330), false, t);
        }
        let limite = f.piso.limite();
        assert!(limite > PISO_MIN, "ventilador perto do microfone sobe o piso: {limite}");
        f.limpar();
        assert_eq!(f.piso.limite(), limite);
    }

    #[test]
    fn piso_tem_teto() {
        let mut p = PisoDeRuido::default();
        for _ in 0..200 {
            p.alto(&quadro_com(370));
        }
        assert!(p.limite() <= PISO_MAX);
        assert!(p.alto(&quadro_com(3000)));
    }

    #[test]
    fn microfone_segurado_na_cauda_da_fala_do_orion() {
        let mut s = Segura::default();
        let t = Instant::now();
        assert!(!s.quadro(false, t));
        assert!(s.quadro(true, t));
        let fim = t + Duration::from_secs(2);
        assert!(s.quadro(false, fim), "logo depois da fala ainda segura");
        assert!(s.quadro(false, fim + Duration::from_millis(SEGURA_MS - 10)));
        assert!(!s.quadro(false, fim + Duration::from_millis(SEGURA_MS + 1)));
        assert!(!s.segurando());
        s.quadro(true, fim);
        s.quadro(false, fim);
        s.soltar();
        assert!(!s.quadro(false, fim + Duration::from_millis(10)), "fala sustentada solta o microfone");
    }

    #[test]
    fn eco_da_voz_do_orion_e_descartado() {
        let eco = Eco::default();
        let t = Instant::now();
        assert!(!eco.eh_eco("abre o bloco de notas", t), "sem fala do Orion nada é eco");
        eco.falou("Pronto. Abri o Bloco de Notas para você, é só começar a digitar.");
        assert!(eco.eh_eco("é só começar a digitar", t), "falando agora");
        eco.terminou(t);
        assert!(eco.eh_eco("so comecar a digitar", t + Duration::from_millis(SEGURA_MS)), "sem acento também, começando na cauda");
        assert!(!eco.eh_eco("fecha a calculadora agora", t + Duration::from_millis(SEGURA_MS)), "pedido novo passa");
        assert!(!eco.eh_eco("para", t), "comando curto nunca é eco");
        assert!(!eco.eh_eco("é só começar a digitar", t + Duration::from_millis(ECO_JANELA_MS + 300)), "resposta sua depois da fala dele passa");
        eco.falou(&"palavra ".repeat(2000));
        assert!(eco.estado.lock().0.chars().count() <= ECO_TEXTO_MAX);
        eco.limpar();
        assert!(!eco.eh_eco("palavra palavra palavra", t));
    }

    #[test]
    fn texto_inventado_no_silencio_nao_vira_pedido() {
        assert!(alucinacao("Obrigado por assistir."));
        assert!(alucinacao("."));
        assert!(!alucinacao("clica em salvar"));
    }

    /// Custo da parte pura por quadro (rodar com `--ignored --nocapture`).
    #[test]
    #[ignore]
    fn mede_custo_por_quadro() {
        let mut f = Frase::default();
        let t = Instant::now();
        let q = quadro_com(1200);
        let mut tempos = vec![];
        for i in 0..20_000u64 {
            let t0 = Instant::now();
            match f.quadro(&q, i % 50 < 30, t) {
                Passo::Fechou | Passo::Descartar => {
                    let _ = f.fechar();
                }
                Passo::Antecipar => f.antecipando(i),
                _ => {}
            }
            tempos.push(t0.elapsed().as_nanos() as u64);
        }
        tempos.sort_unstable();
        println!("Frase::quadro p50={} ns p95={} ns", tempos[tempos.len() / 2], tempos[tempos.len() * 95 / 100]);
    }
}
