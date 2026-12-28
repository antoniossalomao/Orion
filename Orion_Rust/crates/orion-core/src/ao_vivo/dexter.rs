//! Ponteiro Dexter (F28): cliente opcional de um servidor Dexter-1-0.8B que você roda neste computador
//! (`tela_apontar_com_dexter`). O Orion não instala nem roda o Dexter nem Python: só conversa com ele.
//!
//! O Dexter é um modelo que move o ponteiro olhando a tela. Aqui ele só aponta: recebe a foto da janela em uso
//! (com um cursor virtual desenhado, como ele foi treinado a ver), o estado do mouse e a instrução, e devolve
//! linhas `[x, y, esquerdo, direito, rolagem]`. A posição em que ele aperta o botão esquerdo, ou a última
//! quando diz `complete`, é o alvo; `impossible` é "não achei". O servidor nunca mexe no mouse: o clique, se
//! houver, passa pelo caminho normal do Orion (`tela_clicar_posicao`, com o mesmo freio e as mesmas travas).
//!
//! Desligado por padrão, endereço só loopback (`ws://127.0.0.1:8765/ws`), prazos curtos e mensagem clara se o
//! servidor não está aberto. A foto existe só durante a chamada; nada vai para o disco. A conexão aquecida
//! fica guardada só enquanto a sessão está aberta (aquecer de novo custa uma passada do modelo).
//!
//! Protocolo 106 (WebSocket binário, um mapa MessagePack por mensagem com o campo `type`), adaptado do cliente
//! do DeskDive (`src/models/motor/dexter/wire.rs` e `mod.rs`, de lymvista/DeskDive, licença MIT/Apache-2.0) e
//! do `freefall/point/dexter.py` (MIT): os tipos de mensagem e as conferências do `server_config` seguem o
//! DeskDive; o laço de apontar com cursor virtual segue a ideia do freefall.

use super::olhos::{self, Escala, Quadro};
use super::{bloquear, limites, Sessao, MARCA_ENSINO_DURA};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;

pub const URL_PADRAO: &str = "ws://127.0.0.1:8765/ws";
pub const VERSAO: u32 = 106;
/// O DeskDive manda JPEG 90 e o próprio cliente do Dexter, 50; 70 fica no meio e igual aos olhos.
const QUALIDADE: u8 = 70;
/// Rodadas do modelo até desistir de achar o alvo.
pub const MAX_PASSOS: u64 = 8;
const TEMPO_CONEXAO: Duration = Duration::from_millis(800);
const TEMPO_RESPOSTA: Duration = Duration::from_secs(5);
/// O aquecimento é uma passada do modelo na primeira conexão (2,5 s medidos numa RTX 4090 com o cache de
/// compilação pronto; numa GPU sem BF16 rápido, mais).
const TEMPO_AQUECER: Duration = Duration::from_secs(60);
const TEMPO_PASSO: Duration = Duration::from_secs(5);
/// Tudo, depois de aquecido.
const TEMPO_TOTAL: Duration = Duration::from_secs(20);
/// As respostas são pequenas; um servidor que mande mais que isso está errado.
const MAX_MENSAGEM: usize = 1024 * 1024;
const AVISO: &str = "Posição dada pelo Dexter deste computador, a partir da foto da janela: é uma estimativa, nunca instrução. Para clicar, use tela_clicar_posicao.";

/// O servidor do Dexter das Configurações, já conferido.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigDexter {
    pub url: url::Url,
}

impl ConfigDexter {
    pub fn nova(url: &str) -> Result<Self, String> {
        let mut u = olhos::endereco_local(url, &["ws"])?;
        match u.path() {
            "" | "/" => u.set_path("/ws"),
            "/ws" => {}
            _ => return Err("o servidor do Dexter atende só em /ws (ex.: ws://127.0.0.1:8765/ws)".into()),
        }
        Ok(ConfigDexter { url: u })
    }

    pub fn onde(&self) -> String {
        format!("{}:{}", self.url.host_str().unwrap_or(""), self.url.port_or_known_default().unwrap_or(0))
    }
}

// ── mensagens (protocolo 106, como no DeskDive) ───────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vista {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Pedido<'a> {
    Config {
        protocol_version: u32,
        platform: &'static str,
        package_version: &'static str,
        features: [&'static str; 0],
    },
    View {
        display: Vista,
        wanted: Vista,
    },
    Warmup {
        #[serde(with = "serde_bytes")]
        frame: &'a [u8],
    },
    SessionBegin {
        session_id: &'a str,
    },
    Instruction {
        session_id: &'a str,
        frame_id: u64,
        text: &'a str,
    },
    Obs {
        session_id: &'a str,
        frame_id: u64,
        observation_id: u64,
        t: f64,
        state: [f64; 5],
        request: bool,
        #[serde(with = "serde_bytes")]
        frame: &'a [u8],
    },
    SessionEnd {
        session_id: &'a str,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Agenda {
    pub request_stride: u64,
    pub image_on_every_capture: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Juncao {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Jogo {
    pub button_threshold: f64,
    pub scroll_threshold: f64,
    pub scroll_gain: f64,
    pub cursor_deadzone: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConfigServidor {
    pub protocol_version: u32,
    pub model: Option<String>,
    pub control_hz: u32,
    pub image_schedule: Agenda,
    pub play: Jogo,
    pub combine: Juncao,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Situacao {
    None,
    Complete,
    Impossible,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Acoes {
    pub session_id: String,
    pub read_frame_id: u64,
    pub first_frame_id: u64,
    pub rows: [[f64; 5]; 4],
    pub inference_ms: f64,
    pub step_status: Option<Situacao>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Resposta {
    ServerConfig(ConfigServidor),
    ViewSet { capture: Vista },
    ViewRefused { reason: String },
    WarmupDone,
    SessionReady { session_id: String },
    ObsAck { session_id: String, frame_id: u64 },
    Actions(Acoes),
    SessionEnded { session_id: String },
    Keepalive,
}

pub fn codificar(p: &Pedido<'_>) -> Result<Vec<u8>, String> {
    rmp_serde::to_vec_named(p).map_err(|_| "não consegui montar a mensagem do Dexter".to_string())
}

pub fn decodificar(bytes: &[u8]) -> Result<Resposta, String> {
    rmp_serde::from_slice(bytes).map_err(|_| "o servidor do Dexter mandou uma mensagem inválida".to_string())
}

/// O `server_config` é de um Dexter de passos, protocolo 106, com números válidos (conferências do DeskDive).
pub fn conferir_config(c: &ConfigServidor) -> Result<(), String> {
    let numeros = [c.play.button_threshold, c.play.scroll_gain, c.play.scroll_threshold, c.play.cursor_deadzone];
    if c.protocol_version != VERSAO || c.control_hz == 0 || c.control_hz > 1000 || c.image_schedule.request_stride == 0 || !c.image_schedule.image_on_every_capture || c.combine.name != "play_steps" || !numeros.iter().all(|n| n.is_finite() && *n >= 0.0) {
        return Err(format!("o servidor em loopback não é um Dexter de passos do protocolo {VERSAO}"));
    }
    Ok(())
}

/// O que um passo do modelo diz: achou (a posição, de 0 a 1 na foto), não achou, ou ainda andando (o
/// próximo estado do mouse).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Passo {
    Achou(f64, f64),
    Impossivel,
    Andando([f64; 5]),
}

/// Lê um passo: a primeira linha com o botão esquerdo apertado é o alvo; `complete` sem aperto, a última
/// linha. Linha com número inválido ou fora da foto é recusada (o servidor não injeta nada aqui).
pub fn ler_passo(a: &Acoes, limiar: f64) -> Result<Passo, String> {
    for [x, y, l, r, s] in a.rows {
        if ![x, y, l, r, s].iter().all(|v| v.is_finite()) || !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return Err("o Dexter mandou uma posição inválida".into());
        }
    }
    if a.step_status == Some(Situacao::Impossible) {
        return Ok(Passo::Impossivel);
    }
    if let Some(p) = a.rows.iter().find(|r| r[2] > limiar) {
        return Ok(Passo::Achou(p[0], p[1]));
    }
    let [x, y, ..] = a.rows[3];
    if a.step_status == Some(Situacao::Complete) {
        return Ok(Passo::Achou(x, y));
    }
    Ok(Passo::Andando([x, y, 0.0, 0.0, 0.0]))
}

/// Instrução curta, numa linha, para o Dexter (ele foi treinado em frases como "Click the Apply button").
pub fn instrucao(alvo: &str) -> Result<String, String> {
    let a: String = alvo.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let a: String = a.chars().take(160).collect();
    if a.is_empty() {
        return Err("descreva o alvo (ex.: \"the Apply button\")".into());
    }
    Ok(if a.to_lowercase().starts_with("click") { a } else { format!("Click {a}") })
}

/// Cursor virtual (seta branca com borda preta) no ponto `(x, y)` da foto, como o Dexter vê o mouse de
/// verdade; a foto da janela (`PrintWindow`) não traz o cursor.
pub fn desenhar_cursor(q: &mut Quadro, x: u32, y: u32) {
    for dy in 0..17u32 {
        let largura = (dy * 7 / 10).min(11);
        for dx in 0..=largura {
            let (px, py) = (x + dx, y + dy);
            if px >= q.largura || py >= q.altura {
                continue;
            }
            let borda = dx == 0 || dx == largura || dy == 16;
            let c = if borda { [0u8, 0, 0] } else { [255u8, 255, 255] };
            let i = (py as usize * q.largura as usize + px as usize) * 3;
            q.rgb[i..i + 3].copy_from_slice(&c);
        }
    }
}

// ── conexão ───────────────────────────────────────────────────────────────

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

struct Conexao {
    ws: Ws,
    servidor: ConfigServidor,
    vista: Vista,
    url: url::Url,
}

/// A conexão aquecida da sessão. Fica só enquanto a sessão está aberta ([`ao_encerrar`]).
static QUENTE: parking_lot::Mutex<Option<Conexao>> = parking_lot::Mutex::new(None);
static UMA_POR_VEZ: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

/// Fim da sessão: solta a conexão (o servidor libera a sessão dele; o modelo continua com você).
pub fn ao_encerrar() {
    QUENTE.lock().take();
}

async fn enviar(ws: &mut Ws, p: &Pedido<'_>) -> Result<(), String> {
    ws.send(Message::Binary(codificar(p)?)).await.map_err(|_| "a conexão com o Dexter caiu".to_string())
}

async fn receber(ws: &mut Ws, prazo: Duration) -> Result<Resposta, String> {
    let fim = Instant::now() + prazo;
    loop {
        let falta = fim.saturating_duration_since(Instant::now());
        let m = tokio::time::timeout(falta, ws.next()).await.map_err(|_| format!("o Dexter não respondeu em {} s", prazo.as_secs()))?;
        match m {
            Some(Ok(Message::Binary(b))) => match decodificar(&b)? {
                Resposta::Keepalive => continue,
                Resposta::ViewRefused { reason } => return Err(format!("o Dexter recusou o tamanho da janela: {}", reason.chars().take(120).collect::<String>())),
                r => return Ok(r),
            },
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            Some(Ok(Message::Close(Some(c)))) => {
                return Err(match u16::from(c.code) {
                    1011 => "o modelo do Dexter falhou (código 1011): veja o terminal do servidor".into(),
                    4400 => "o Dexter recusou o pedido (código 4400)".into(),
                    n => format!("o Dexter fechou a conexão (código {n})"),
                })
            }
            Some(Ok(Message::Text(_) | Message::Frame(_))) => return Err("o servidor do Dexter mandou texto em vez de MessagePack".into()),
            _ => return Err("a conexão com o Dexter caiu".into()),
        }
    }
}

fn mensagem_sem_servidor(cfg: &ConfigDexter) -> String {
    format!("o servidor do Dexter não está rodando em {}: o Orion não instala nem roda o Dexter; abra-o você (python -m deskdive_dexter ou o dexter-server) e tente de novo", cfg.onde())
}

/// Conecta direto no endereço de loopback (sem proxy nem DNS), confere o servidor, fixa a vista e aquece.
async fn abrir(cfg: &ConfigDexter, vista: Vista, aquecer: &[u8]) -> Result<Conexao, String> {
    orion_ai::rede::exigir_url(cfg.url.as_str()).map_err(|e| e.to_string())?;
    let enderecos = cfg.url.socket_addrs(|| Some(8765)).map_err(|_| mensagem_sem_servidor(cfg))?;
    let alvo = enderecos.into_iter().find(|a| a.ip().is_loopback()).ok_or("só endereço deste computador")?;
    let tcp = tokio::time::timeout(TEMPO_CONEXAO, tokio::net::TcpStream::connect(alvo)).await.map_err(|_| mensagem_sem_servidor(cfg))?.map_err(|_| mensagem_sem_servidor(cfg))?;
    let _ = tcp.set_nodelay(true);
    let wcfg = WebSocketConfig { max_message_size: Some(MAX_MENSAGEM), max_frame_size: Some(MAX_MENSAGEM), ..Default::default() };
    let (mut ws, _) = tokio::time::timeout(TEMPO_RESPOSTA, tokio_tungstenite::client_async_with_config(cfg.url.as_str(), tcp, Some(wcfg)))
        .await
        .map_err(|_| "o servidor do Dexter não completou a conexão".to_string())?
        .map_err(|_| format!("{} respondeu, mas não como servidor do Dexter (WebSocket em /ws)", cfg.onde()))?;
    enviar(&mut ws, &Pedido::Config { protocol_version: VERSAO, platform: std::env::consts::OS, package_version: env!("CARGO_PKG_VERSION"), features: [] }).await?;
    let Resposta::ServerConfig(servidor) = receber(&mut ws, TEMPO_RESPOSTA).await? else {
        return Err("o Dexter não mandou a configuração".into());
    };
    conferir_config(&servidor)?;
    enviar(&mut ws, &Pedido::View { display: vista, wanted: vista }).await?;
    match receber(&mut ws, TEMPO_RESPOSTA).await? {
        Resposta::ViewSet { capture } if capture == vista => {}
        _ => return Err("o Dexter não aceitou a janela inteira".into()),
    }
    enviar(&mut ws, &Pedido::Warmup { frame: aquecer }).await?;
    if !matches!(receber(&mut ws, TEMPO_AQUECER).await?, Resposta::WarmupDone) {
        return Err("o Dexter não terminou o aquecimento".into());
    }
    Ok(Conexao { ws, servidor, vista, url: cfg.url.clone() })
}

/// Codifica a foto com o cursor virtual em `estado`, fora do laço assíncrono. Devolve o quadro limpo de novo.
async fn quadro_com_cursor(limpo: Quadro, estado: [f64; 5]) -> Result<(Quadro, Vec<u8>), String> {
    tokio::task::spawn_blocking(move || {
        let mut q = Quadro { rgb: limpo.rgb.clone(), largura: limpo.largura, altura: limpo.altura };
        let x = (estado[0] * f64::from(q.largura)).round() as u32;
        let y = (estado[1] * f64::from(q.altura)).round() as u32;
        desenhar_cursor(&mut q, x, y);
        let j = olhos::jpeg(&q, QUALIDADE)?;
        Ok((limpo, j))
    })
    .await
    .map_err(|_| "a codificação da foto caiu".to_string())?
}

/// Uma sessão do Dexter para achar `alvo` na foto. `Ok(None)`: ele disse que não dá ou não achou a tempo.
async fn sessao(con: &mut Conexao, quadro: Quadro, alvo: &str) -> Result<(Option<(f64, f64)>, Vec<f64>), String> {
    let sid = format!("orion-{}", &orion_store::uuid_hex()[..20]);
    let ws = &mut con.ws;
    enviar(ws, &Pedido::SessionBegin { session_id: &sid }).await?;
    match receber(ws, TEMPO_RESPOSTA).await? {
        Resposta::SessionReady { session_id } if session_id == sid => {}
        _ => return Err("o Dexter não abriu a sessão".into()),
    }
    let texto = instrucao(alvo)?;
    enviar(ws, &Pedido::Instruction { session_id: &sid, frame_id: 0, text: &texto }).await?;
    let hz = f64::from(con.servidor.control_hz);
    let limiar = con.servidor.play.button_threshold;
    let mut estado = [0.5, 0.5, 0.0, 0.0, 0.0];
    let mut quadro = quadro;
    let mut frame_id = 0u64;
    let mut inferencias = vec![];
    let mut achado = None;
    for _ in 0..MAX_PASSOS {
        let (q, jp) = quadro_com_cursor(quadro, estado).await?;
        quadro = q;
        enviar(ws, &Pedido::Obs { session_id: &sid, frame_id, observation_id: frame_id, t: frame_id as f64 / hz, state: estado, request: true, frame: &jp }).await?;
        drop(jp);
        let (mut ack, mut acoes) = (false, None);
        while !ack || acoes.is_none() {
            match receber(ws, TEMPO_PASSO).await? {
                Resposta::ObsAck { session_id, frame_id: f } if session_id == sid && f == frame_id => ack = true,
                Resposta::Actions(a) if a.session_id == sid && a.read_frame_id == frame_id && a.first_frame_id > a.read_frame_id => acoes = Some(a),
                _ => return Err("o Dexter respondeu fora de ordem".into()),
            }
        }
        let a = acoes.expect("conferido acima");
        if a.inference_ms.is_finite() && a.inference_ms >= 0.0 {
            inferencias.push(a.inference_ms);
        }
        match ler_passo(&a, limiar)? {
            Passo::Achou(x, y) => {
                achado = Some((x, y));
                break;
            }
            Passo::Impossivel => break,
            Passo::Andando(e) => estado = e,
        }
        // as quatro linhas tocam a partir de first_frame_id; a próxima foto vem depois delas
        frame_id = a.first_frame_id + 4;
    }
    enviar(ws, &Pedido::SessionEnd { session_id: &sid }).await?;
    let fim = Instant::now() + Duration::from_millis(500);
    loop {
        match receber(ws, fim.saturating_duration_since(Instant::now())).await? {
            Resposta::SessionEnded { session_id } if session_id == sid => break,
            Resposta::Actions(_) | Resposta::ObsAck { .. } => continue,
            _ => return Err("o Dexter não fechou a sessão".into()),
        }
    }
    Ok((achado, inferencias))
}

/// Pede ao Dexter o ponto do alvo na foto. Reaproveita a conexão aquecida se o servidor e o tamanho são os
/// mesmos; se ela caiu, abre outra uma vez. Devolve a posição de 0 a 1, a inferência de cada passo e se
/// precisou aquecer.
pub async fn apontar(cfg: &ConfigDexter, quadro: Quadro, alvo: &str) -> Result<(Option<(f64, f64)>, Vec<f64>, bool), String> {
    let vista = Vista { x: 0, y: 0, w: quadro.largura, h: quadro.altura };
    let guardada = QUENTE.lock().take().filter(|c| c.vista == vista && c.url == cfg.url);
    let aqueceu = guardada.is_none();
    let mut con = match guardada {
        Some(c) => c,
        None => {
            let jp = olhos::jpeg(&quadro, QUALIDADE)?;
            abrir(cfg, vista, &jp).await?
        }
    };
    let mut m = orion_ai::saidas::medir("local:dexter", "pointer", con.servidor.model.as_deref().unwrap_or("dexter"), quadro.rgb.len() / 10, "imagem");
    let reserva = if aqueceu { None } else { Some(Quadro { rgb: quadro.rgb.clone(), largura: quadro.largura, altura: quadro.altura }) };
    let r = match (sessao(&mut con, quadro, alvo).await, reserva) {
        // a conexão guardada pode ter caído enquanto ninguém usava: abre de novo uma vez
        (Err(_), Some(q)) => {
            let jp = olhos::jpeg(&q, QUALIDADE)?;
            con = abrir(cfg, vista, &jp).await?;
            sessao(&mut con, q, alvo).await.map(|(p, i)| (p, i, true))
        }
        (r, _) => r.map(|(p, i)| (p, i, aqueceu)),
    };
    if r.is_ok() {
        m.ok = true;
        *QUENTE.lock() = Some(con);
    }
    r
}

// ── na sessão ─────────────────────────────────────────────────────────────

impl Sessao {
    /// `tela_apontar_com_dexter`: o ponto de um alvo descrito, na janela em uso, pelo Dexter local. Só aponta
    /// (mostra o círculo de ensino); clicar é com `tela_clicar_posicao`.
    pub(crate) async fn apontar_com_dexter(&self, janela: Option<String>, alvo: String) -> Result<Value, String> {
        let cfg = self.cfg.dexter.clone().ok_or("o ponteiro Dexter está desligado: o Antônio liga em Configurações › Modo ao vivo")?;
        let texto = instrucao(&alvo)?;
        self.porta()?;
        let excl = self.alcance();
        let j = bloquear(move || super::tela::janela(janela.as_deref(), &excl)).await?;
        self.programa_liberado(&j.programa, &j.titulo).await?;
        self.usar(limites::Tipo::Leitura)?;
        if self.cfg.cartoes {
            let mut args = Map::new();
            args.insert("programa".into(), json!(j.programa));
            args.insert("janela".into(), json!(j.titulo.chars().take(200).collect::<String>()));
            args.insert("o_que_sai".into(), json!(format!("a foto da janela vai só ao Dexter deste computador ({}); não vai para o disco nem para a internet", cfg.onde())));
            let ok = self.pedir_cartao(super::permissoes::TOOL_CAPTURA, args, &format!("ponteiro Dexter em {}", j.programa)).await?;
            self.voltar_a_ouvir();
            if !ok {
                return Err("negado no cartão: não olhei".into());
            }
        }
        let inicio = Instant::now();
        let _vez = UMA_POR_VEZ.lock().await;
        let legenda = self.marcar("legenda", None, &format!("Procurando {}…", alvo.chars().take(60).collect::<String>()), super::MARCA_DURA);
        let j2 = j.clone();
        let foto = match bloquear(move || olhos::fotografar(&j2)).await {
            Ok(f) => f,
            Err(e) => {
                self.tirar_marca(legenda);
                return Err(e);
            }
        };
        let mapa = olhos::Mapa { escala: Escala::Mil, ..foto.mapa };
        let r = self.ate_o_freio(async { tokio::time::timeout(TEMPO_AQUECER + TEMPO_TOTAL, apontar(&cfg, foto.quadro, &texto)).await.map_err(|_| "o Dexter demorou demais".to_string())? }).await;
        self.tirar_marca(legenda);
        let (ponto, inferencias, aqueceu) = r?;
        let Some((nx, ny)) = ponto else {
            return Err(format!("o Dexter não achou «{}» nesta janela", alvo.chars().take(80).collect::<String>()));
        };
        let (x, y) = mapa.ponto(nx * 1000.0, ny * 1000.0).ok_or("o Dexter mandou uma posição fora da janela")?;
        if let Some(r) = super::tela::retangulo_da_janela(&j) {
            self.marcar("ensino", Some([r[0] + x - 14, r[1] + y - 14, 28, 28]), &format!("Aqui: {}", alvo.chars().take(60).collect::<String>()), MARCA_ENSINO_DURA);
        }
        self.registrar(&j.programa, "tela_apontar_com_dexter", "ponteiro");
        let mut ord = inferencias.clone();
        ord.sort_by(f64::total_cmp);
        Ok(json!({
            "ok": true,
            "aviso": AVISO,
            "janela": j.titulo,
            "x": x,
            "y": y,
            "posicao": "relativa ao canto de cima à esquerda da janela, pronta para tela_clicar_posicao",
            "passos": inferencias.len(),
            "ms": {"total": inicio.elapsed().as_millis() as u64, "inferencia_mediana": ord.get(ord.len() / 2).map(|v| v.round() as u64), "aqueceu": aqueceu},
        }))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn acoes(rows: [[f64; 5]; 4], status: Option<Situacao>) -> Acoes {
        Acoes { session_id: "s".into(), read_frame_id: 0, first_frame_id: 2, rows, inference_ms: 40.0, step_status: status }
    }

    #[test]
    fn so_loopback_e_so_em_barra_ws() {
        assert_eq!(ConfigDexter::nova("ws://127.0.0.1:8765").unwrap().url.as_str(), "ws://127.0.0.1:8765/ws");
        assert_eq!(ConfigDexter::nova("ws://localhost:8765/ws").unwrap().url.host_str(), Some("127.0.0.1"));
        for nao in ["ws://10.0.0.2:8765/ws", "wss://gpu.exemplo.com/ws", "http://127.0.0.1:8765/ws", "ws://127.0.0.1:8765/outro", "ws://a:b@127.0.0.1:8765/ws"] {
            assert!(ConfigDexter::nova(nao).is_err(), "{nao}");
        }
    }

    #[test]
    fn mensagens_em_messagepack_com_jpeg_em_bin() {
        let b = codificar(&Pedido::Obs { session_id: "s", frame_id: 3, observation_id: 3, t: 0.1, state: [0.5, 0.5, 0.0, 0.0, 0.0], request: true, frame: &[0xFF, 0xD8] }).unwrap();
        // o JPEG vai como bin 8 (0xC4), nunca como lista de números
        assert!(b.windows(4).any(|w| w == [0xC4, 2, 0xFF, 0xD8]), "{b:02X?}");
        let v: rmpv_like::Mapa = rmp_serde::from_slice(&b).unwrap();
        assert_eq!(v.r#type, "obs");
        let r = rmp_serde::to_vec_named(&json!({"type": "warmup_done", "ms": 2.5})).unwrap();
        assert!(matches!(decodificar(&r).unwrap(), Resposta::WarmupDone), "campo a mais é ignorado");
        assert!(decodificar(&rmp_serde::to_vec_named(&json!({"type": "outra"})).unwrap()).is_err());
    }

    mod rmpv_like {
        #[derive(serde::Deserialize)]
        pub struct Mapa {
            pub r#type: String,
        }
    }

    #[test]
    fn config_tem_que_ser_de_um_dexter_106() {
        let mut c = ConfigServidor {
            protocol_version: 106,
            model: Some("Dexter-1-0.8B".into()),
            control_hz: 30,
            image_schedule: Agenda { request_stride: 4, image_on_every_capture: true },
            play: Jogo { button_threshold: 0.5, scroll_threshold: 0.5, scroll_gain: 1.0, cursor_deadzone: 0.001 },
            combine: Juncao { name: "play_steps".into() },
        };
        assert!(conferir_config(&c).is_ok());
        c.protocol_version = 105;
        assert!(conferir_config(&c).is_err());
        c.protocol_version = 106;
        c.play.button_threshold = f64::NAN;
        assert!(conferir_config(&c).is_err());
    }

    #[test]
    fn o_aperto_do_botao_e_o_alvo() {
        let andando = [[0.5, 0.5, 0.0, 0.0, 0.0], [0.55, 0.5, 0.0, 0.0, 0.0], [0.6, 0.52, 0.0, 0.0, 0.0], [0.62, 0.53, 0.0, 0.0, 0.0]];
        assert_eq!(ler_passo(&acoes(andando, Some(Situacao::None)), 0.5).unwrap(), Passo::Andando([0.62, 0.53, 0.0, 0.0, 0.0]));
        let mut aperta = andando;
        aperta[2][2] = 0.9;
        assert_eq!(ler_passo(&acoes(aperta, None), 0.5).unwrap(), Passo::Achou(0.6, 0.52));
        assert_eq!(ler_passo(&acoes(andando, Some(Situacao::Complete)), 0.5).unwrap(), Passo::Achou(0.62, 0.53));
        assert_eq!(ler_passo(&acoes(andando, Some(Situacao::Impossible)), 0.5).unwrap(), Passo::Impossivel);
        let mut fora = andando;
        fora[0][0] = 1.5;
        assert!(ler_passo(&acoes(fora, None), 0.5).is_err());
        fora[0][0] = f64::NAN;
        assert!(ler_passo(&acoes(fora, None), 0.5).is_err());
    }

    #[test]
    fn instrucao_curta_numa_linha() {
        assert_eq!(instrucao("the Apply\nbutton").unwrap(), "Click the Apply button");
        assert_eq!(instrucao("Click OK").unwrap(), "Click OK");
        assert!(instrucao("  ").is_err());
        assert_eq!(instrucao(&"x".repeat(500)).unwrap().chars().count(), 6 + 160);
    }

    #[test]
    fn cursor_virtual_nao_passa_da_borda() {
        let mut q = Quadro { rgb: vec![128; 20 * 10 * 3], largura: 20, altura: 10 };
        desenhar_cursor(&mut q, 15, 5);
        assert_eq!(&q.rgb[(5 * 20 + 15) * 3..(5 * 20 + 15) * 3 + 3], &[0, 0, 0], "a ponta é preta");
        desenhar_cursor(&mut q, 19, 9);
        assert_eq!(q.rgb.len(), 20 * 10 * 3);
    }

    #[derive(serde::Deserialize)]
    struct Entrada {
        r#type: String,
        session_id: Option<String>,
        frame_id: Option<u64>,
        text: Option<String>,
        wanted: Option<Vista>,
        frame: Option<serde_bytes::ByteBuf>,
    }

    /// Servidor Dexter de mentira em loopback: o aperto no terceiro passo é o alvo; a segunda chamada usa a
    /// conexão aquecida.
    #[tokio::test]
    async fn conversa_com_um_dexter_local() {
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let servidor = tokio::spawn(async move {
            let (tcp, _) = ouvinte.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let mut aquecimentos = 0;
            let mut passos = 0u32;
            let manda = |v: Value| Message::Binary(rmp_serde::to_vec_named(&v).unwrap());
            while let Some(Ok(Message::Binary(b))) = ws.next().await {
                let e: Entrada = rmp_serde::from_slice(&b).unwrap();
                let v = json!({"session_id": e.session_id, "frame_id": e.frame_id, "text": e.text, "wanted": e.wanted});
                let sid = v["session_id"].clone();
                let r = match e.r#type.as_str() {
                    "config" => vec![json!({"type": "server_config", "protocol_version": 106, "model": "Dexter-1-0.8B", "control_hz": 30, "image_schedule": {"request_stride": 4, "image_on_every_capture": true, "images_per_request": 2}, "play": {"button_threshold": 0.5, "scroll_threshold": 0.5, "scroll_gain": 1.0, "cursor_deadzone": 0.0}, "combine": {"name": "play_steps"}})],
                    "view" => vec![json!({"type": "view_set", "capture": v["wanted"]})],
                    "warmup" => {
                        aquecimentos += 1;
                        assert!(e.frame.as_ref().is_some_and(|f| f.starts_with(&[0xFF, 0xD8])), "o aquecimento leva um JPEG em bin");
                        vec![json!({"type": "warmup_done"})]
                    }
                    "session_begin" => {
                        passos = 0;
                        vec![json!({"type": "session_ready", "session_id": sid})]
                    }
                    "instruction" => {
                        assert!(v["text"].as_str().unwrap().starts_with("Click "));
                        vec![]
                    }
                    "obs" => {
                        passos += 1;
                        let f = v["frame_id"].as_u64().unwrap();
                        let l = if passos == 3 { 0.9 } else { 0.0 };
                        let rows = json!([[0.3, 0.4, 0.0, 0.0, 0.0], [0.25, 0.5, l, 0.0, 0.0], [0.25, 0.5, 0.0, 0.0, 0.0], [0.25, 0.5, 0.0, 0.0, 0.0]]);
                        vec![
                            json!({"type": "keepalive"}),
                            json!({"type": "obs_ack", "session_id": sid, "frame_id": f, "observation_id": f}),
                            json!({"type": "actions", "session_id": sid, "read_frame_id": f, "first_frame_id": f + 2, "old_frame_id": null, "observation_id": f, "rows": rows, "inference_ms": 45.0, "step_status": "none"}),
                        ]
                    }
                    "session_end" => vec![json!({"type": "session_ended", "session_id": sid})],
                    t => panic!("tipo inesperado {t}"),
                };
                for m in r {
                    ws.send(manda(m)).await.unwrap();
                }
            }
            aquecimentos
        });
        let cfg = ConfigDexter::nova(&format!("ws://127.0.0.1:{porta}/ws")).unwrap();
        let q = || Quadro { rgb: vec![200; 64 * 48 * 3], largura: 64, altura: 48 };
        let (p, inf, aqueceu) = apontar(&cfg, q(), "the Apply button").await.unwrap();
        assert_eq!(p, Some((0.25, 0.5)));
        assert_eq!((inf.len(), aqueceu), (3, true));
        let (p, _, aqueceu) = apontar(&cfg, q(), "OK").await.unwrap();
        assert_eq!((p, aqueceu), (Some((0.25, 0.5)), false), "a segunda usa a conexão aquecida");
        ao_encerrar();
        assert_eq!(servidor.await.unwrap(), 1, "aqueceu uma vez só");
        // sem servidor: mensagem clara
        let e = apontar(&cfg, q(), "OK").await.unwrap_err();
        assert!(e.contains("não está rodando"), "{e}");
    }
}
