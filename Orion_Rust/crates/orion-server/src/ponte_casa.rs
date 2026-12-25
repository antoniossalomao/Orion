//! F22: a ponte da casa (seus outros PCs e os atalhos do celular, pelo Tailscale) e o gateway da Alexa.
//!
//! Ponte da casa (F22.01 e F22.04), desligada por padrão (`home_bridge`):
//! - escuta só no IP do Tailscale deste computador (`100.x.y.z`), nunca em `0.0.0.0` nem na rede local;
//!   o tráfego vai cifrado ponta a ponta pelo WireGuard do Tailscale;
//! - só atende quem chega de um IP do Tailscale, cujo dono (`tailscale whois`) é a mesma conta deste PC;
//! - recusa pedido com `Origin` (página de navegador nunca entra) e `Host` que não seja este PC;
//! - toda rota pede um código de dispositivo: escopo `pc` (outro Orion sincronizando fatos) ou
//!   `atalhos` (o celular); nenhum dos dois vale na API do Orion (`http::quem_e` só aceita `ponte`);
//! - pânico recusa tudo; falha de auditoria nega; a auditoria não leva conteúdo; teto por minuto.
//!
//! Gateway da Alexa (F22.03), desligado por padrão (`alexa_gateway`): escuta só em `127.0.0.1`; quem
//! leva o pedido da Amazon até ele é o Tailscale Funnel que você liga. Cada pedido passa pela assinatura
//! da Amazon, pela hora, pelo id da sua skill e pela conta pareada (`orion_core::casa::alexa`).
//!
//! Nada aqui aprova ação (REGRAS.md: confirmação fora de banda): perguntas rodam num turno só de
//! leitura e os aparelhos da casa seguem a lista fechada do Home Assistant.

use crate::estado::Estado;
use crate::http::{Admin, ApiError, ApiResult};
use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::StreamExt;
use orion_core::casa::{alexa, atalhos, home_assistant, sem_artigo, sincronia, tailscale};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Escopo do código que outro Orion usa para ler os fatos deste PC.
pub const ESCOPO_PC: &str = "casa-pc";
/// Escopo do código dos atalhos do celular.
pub const ESCOPO_ATALHOS: &str = "casa-atalhos";
/// Mesmo prefixo dos outros códigos do Orion: o histórico da área de transferência o trata como segredo.
const PREFIXO: &str = orion_core::captura_navegador::PREFIXO_CODIGO;
/// Pedidos por minuto em cada porta.
const TETO_POR_MINUTO: usize = 30;
const MAX_CORPO: usize = 64 * 1024;
/// De quanto em quanto tempo este PC busca os fatos dos outros.
const INTERVALO_SYNC: Duration = Duration::from_secs(30 * 60);
/// Tempo de uma pergunta pela Alexa antes de responder "vou deixar no Orion" (a Alexa espera 8 s).
const PRAZO_ALEXA: Duration = Duration::from_millis(6500);
/// Tempo de uma pergunta pelo atalho do celular.
const PRAZO_ATALHO: Duration = Duration::from_secs(60);
/// Quanto vale a resposta do `tailscale whois` sobre o dono de um IP. Sem dono (o Tailscale ainda subindo,
/// por exemplo) vale pouco, para não trancar o seu próprio aparelho por 10 minutos.
const DONO_CONHECIDO: Duration = Duration::from_secs(600);
const DONO_DESCONHECIDO: Duration = Duration::from_secs(15);
const MAX_PCS: usize = 8;
const ARQUIVO_PCS: &str = "casa-pcs.json";
const ARQUIVO_ALEXA: &str = "alexa-conta.txt";

fn agora() -> f64 {
    orion_core::util::agora()
}

/// REGRAS.md: toda saída de dado fica registrada, sem conteúdo (`external_calls`).
fn saida(st: &Estado, destino: &str, tipo: &str, ok: bool, inicio: Instant, bytes_out: usize, bytes_in: usize) {
    let _ = st.memory.add_external_call(&orion_store::library::ExternalCall {
        provider: destino,
        kind: tipo,
        ok,
        latency_ms: inicio.elapsed().as_millis() as i64,
        model: "",
        bytes_out: bytes_out as i64,
        bytes_in: bytes_in as i64,
        tokens_in: -1,
        tokens_out: -1,
        content_kind: "text",
        ts: None,
    });
}

// ── situação mostrada em Configurações ────────────────────────────────

#[derive(Default, Clone)]
struct Situacao {
    ponte: Option<SocketAddr>,
    ponte_erro: Option<String>,
    ultimo_atalho: Option<f64>,
    alexa: Option<u16>,
    alexa_erro: Option<String>,
    ultimo_alexa: Option<f64>,
    alexa_recusas: u64,
    parear_alexa_ate: f64,
}

static SITUACAO: parking_lot::Mutex<Situacao> = parking_lot::Mutex::new(Situacao {
    ponte: None,
    ponte_erro: None,
    ultimo_atalho: None,
    alexa: None,
    alexa_erro: None,
    ultimo_alexa: None,
    alexa_recusas: 0,
    parear_alexa_ate: 0.0,
});

fn recusa(status: u16, msg: &str) -> Response {
    (StatusCode::from_u16(status).unwrap_or(StatusCode::FORBIDDEN), Json(json!({"ok": false, "erro": msg}))).into_response()
}

fn cabecalho<'a>(h: &'a HeaderMap, nome: &str) -> Option<&'a str> {
    h.get(nome).and_then(|v| v.to_str().ok())
}

fn dentro_do_teto(janela: &mut VecDeque<Instant>, agora: Instant) -> bool {
    while janela.front().is_some_and(|t| agora.duration_since(*t) > Duration::from_secs(60)) {
        janela.pop_front();
    }
    if janela.len() >= TETO_POR_MINUTO {
        return false;
    }
    janela.push_back(agora);
    true
}

fn codigo(h: &HeaderMap) -> Option<&str> {
    cabecalho(h, "authorization").and_then(|a| a.strip_prefix("Bearer ")).and_then(|c| c.trim().strip_prefix(PREFIXO)).filter(|t| !t.is_empty() && t.len() <= 200)
}

// ── ponte da casa ─────────────────────────────────────────────────────

struct Ponte {
    st: Estado,
    endereco: SocketAddr,
    nomes: Vec<String>,
    meu_usuario: String,
    janela: parking_lot::Mutex<VecDeque<Instant>>,
    donos: parking_lot::Mutex<HashMap<IpAddr, (Instant, Option<String>)>>,
}

type P = Arc<Ponte>;

/// `Host` só o IP ou o nome do Tailscale deste PC, na porta da ponte.
pub fn host_da_ponte(host: Option<&str>, nomes: &[String], porta: u16) -> bool {
    host.is_some_and(|h| {
        let h = h.trim().to_ascii_lowercase();
        nomes.iter().any(|n| h == format!("{}:{porta}", n.to_ascii_lowercase()))
    })
}

impl Ponte {
    /// Dono do aparelho do IP, com cache curto quando o Tailscale não soube dizer.
    async fn dono(&self, ip: IpAddr) -> Option<String> {
        if let Some((quando, dono)) = self.donos.lock().get(&ip) {
            if quando.elapsed() < if dono.is_some() { DONO_CONHECIDO } else { DONO_DESCONHECIDO } {
                return dono.clone();
            }
        }
        let dono = tokio::task::spawn_blocking(move || tailscale::whois(ip)).await.ok().and_then(Result::ok).flatten();
        let mut d = self.donos.lock();
        if d.len() > 64 {
            d.clear();
        }
        d.insert(ip, (Instant::now(), dono.clone()));
        dono
    }

    /// Confere tudo antes de qualquer rota. `Ok` com o escopo do código.
    async fn conferir(&self, de: SocketAddr, h: &HeaderMap) -> Result<&'static str, (u16, &'static str)> {
        if !tailscale::ip_do_tailscale(de.ip()) {
            return Err((403, "só aparelhos da sua rede do Tailscale"));
        }
        if cabecalho(h, "origin").is_some() {
            return Err((403, "página de navegador não fala com a ponte da casa"));
        }
        if !host_da_ponte(cabecalho(h, "host"), &self.nomes, self.endereco.port()) {
            return Err((403, "host recusado"));
        }
        if self.st.modos.panico() {
            return Err((503, "modo pânico: a ponte da casa está parada"));
        }
        let escopo = match self.st.auth.device_scope(codigo(h)).as_deref() {
            Some(ESCOPO_PC) => ESCOPO_PC,
            Some(ESCOPO_ATALHOS) => ESCOPO_ATALHOS,
            _ => return Err((401, "código inválido: gere um novo em Configurações › Casa e celular")),
        };
        if !dentro_do_teto(&mut self.janela.lock(), Instant::now()) {
            return Err((429, "muitos pedidos em um minuto"));
        }
        if self.dono(de.ip()).await.as_deref() != Some(self.meu_usuario.as_str()) {
            return Err((403, "esse aparelho não é da mesma conta do Tailscale deste computador"));
        }
        Ok(escopo)
    }
}

async fn ping(State(p): State<P>, ConnectInfo(de): ConnectInfo<SocketAddr>, h: HeaderMap) -> Response {
    match p.conferir(de, &h).await {
        Ok(_) => Json(json!({"ok": true, "nome": p.nomes.get(1).cloned().unwrap_or_default()})).into_response(),
        Err((s, m)) => recusa(s, m),
    }
}

#[derive(Deserialize)]
struct Desde {
    #[serde(default)]
    desde: f64,
}

async fn fatos(State(p): State<P>, ConnectInfo(de): ConnectInfo<SocketAddr>, h: HeaderMap, Query(q): Query<Desde>) -> Response {
    match p.conferir(de, &h).await {
        Ok(ESCOPO_PC) => {}
        Ok(_) => return recusa(403, "esse código é dos atalhos do celular"),
        Err((s, m)) => return recusa(s, m),
    }
    let exportados = sincronia::exportar(&p.st.memory, q.desde.max(0.0));
    match exportados {
        Ok(f) => {
            // REGRAS.md: toda saída de dado fica registrada, sem conteúdo
            if p.st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "fatos", "quantos": f.len(), "de": de.ip().to_string()})).is_err() {
                return recusa(503, "auditoria indisponível: nada foi enviado");
            }
            let corpo = json!({"ok": true, "fatos": f, "agora": agora()});
            saida(&p.st, "tailscale-pc", "fatos", true, Instant::now(), corpo.to_string().len(), 0);
            Json(corpo).into_response()
        }
        Err(_) => recusa(500, "não consegui ler a memória"),
    }
}

async fn atalho(State(p): State<P>, ConnectInfo(de): ConnectInfo<SocketAddr>, h: HeaderMap, corpo: Result<Json<atalhos::Corpo>, JsonRejection>) -> Response {
    match p.conferir(de, &h).await {
        Ok(ESCOPO_ATALHOS) => {}
        Ok(_) => return recusa(403, "esse código é de outro PC, não do celular"),
        Err((s, m)) => return recusa(s, m),
    }
    let Json(c) = match corpo {
        Ok(c) => c,
        Err(e) => return recusa(e.status().as_u16(), "pedido inválido"),
    };
    let acao = match atalhos::conferir(&c) {
        Ok(a) => a,
        Err(m) => return recusa(422, &m),
    };
    let tipo = match &acao {
        atalhos::Acao::Ping => "ping",
        atalhos::Acao::Perguntar(_) => "perguntar",
        atalhos::Acao::Capturar(_) => "capturar",
        atalhos::Acao::Ligar(_) => "ligar",
        atalhos::Acao::Desligar(_) => "desligar",
    };
    if p.st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "atalho", "tipo": tipo})).is_err() {
        return recusa(503, "auditoria indisponível: nada foi feito");
    }
    SITUACAO.lock().ultimo_atalho = Some(agora());
    let r = match acao {
        atalhos::Acao::Ping => Ok("O Orion está ligado e te ouvindo.".to_string()),
        atalhos::Acao::Perguntar(t) => perguntar(&p.st, "atalho", t, PRAZO_ATALHO).await,
        atalhos::Acao::Capturar(t) => capturar(&p.st, t).await,
        atalhos::Acao::Ligar(a) => agir_na_casa(&p.st, &a, true, "atalho").await,
        atalhos::Acao::Desligar(a) => agir_na_casa(&p.st, &a, false, "atalho").await,
    };
    saida(&p.st, "tailscale-celular", tipo, r.is_ok(), Instant::now(), r.as_ref().map(|t| t.len()).unwrap_or(0), 0);
    match r {
        Ok(t) => Json(atalhos::resposta(&t)).into_response(),
        Err(e) => recusa(422, &e),
    }
}

fn rotas_ponte(p: P) -> Router {
    Router::new()
        .route("/v1/ping", get(ping))
        .route("/v1/fatos", get(fatos))
        .route("/v1/atalho", post(atalho))
        .layer(axum::extract::DefaultBodyLimit::max(MAX_CORPO))
        .with_state(p)
}

/// Pergunta num turno só de leitura; o que passar do prazo continua e fica na conversa do canal.
async fn perguntar(st: &Estado, canal: &str, texto: String, prazo: Duration) -> Result<String, String> {
    let agent = st.agent.clone().ok_or("o Orion está sem modelo configurado")?;
    let mut eventos = agent.run_interativo(orion_core::agent::TurnRequest { channel: canal.into(), text: texto, read_only: true, ..Default::default() });
    let limite = tokio::time::Instant::now() + prazo;
    let (mut resposta, mut erro) = (String::new(), None);
    loop {
        match tokio::time::timeout_at(limite, eventos.next()).await {
            Ok(Some(ev)) => match ev.kind {
                "text" => resposta += ev.data["text"].as_str().unwrap_or(""),
                "error" => erro = Some(ev.data["message"].as_str().unwrap_or("erro").to_string()),
                _ => {}
            },
            Ok(None) => break,
            Err(_) => {
                // o turno segue até o fim em segundo plano; a resposta fica nas conversas do Orion
                tokio::spawn(async move { while eventos.next().await.is_some() {} });
                return Ok("Ainda estou pensando. A resposta completa vai ficar nas conversas do Orion.".into());
            }
        }
    }
    let resposta = resposta.trim().to_string();
    match (resposta.is_empty(), erro) {
        (false, _) => Ok(resposta),
        (true, Some(e)) => Err(format!("o Orion não conseguiu responder: {}", e.chars().take(120).collect::<String>())),
        (true, None) => Ok("Não tenho uma resposta para isso.".into()),
    }
}

/// Guarda o texto como nota na caixa de entrada do vault (o mesmo detector de segredo das capturas).
async fn capturar(st: &Estado, texto: String) -> Result<String, String> {
    let vault = st.settings.vault_dir.clone().ok_or("o vault não está definido no Orion")?;
    let pasta = st.settings.capture_folder.clone();
    let r = tokio::task::spawn_blocking(move || {
        let cap = orion_core::capture::Capturer::new(vault, &pasta);
        let nota = atalhos::nota(&texto, agora());
        cap.save_markdown(&atalhos::titulo(&texto), &nota).map(|c| cap.relativo(&c))
    })
    .await
    .map_err(|_| "a gravação foi interrompida".to_string())?;
    r.map(|n| format!("Guardado em {n}.")).map_err(|e| e.0)
}

/// Liga ou desliga um aparelho do Home Assistant pela lista fechada, sem o modelo no meio.
async fn agir_na_casa(st: &Estado, aparelho: &str, ligar: bool, canal: &str) -> Result<String, String> {
    let c = home_assistant::Cliente::do_cofre(&st.settings.home_assistant_url).ok_or("o Home Assistant não está conectado ao Orion")?;
    let acao = if ligar { "ligar" } else { "desligar" };
    // REGRAS.md: falha de auditoria nega a ação; o registro diz o canal e a ação, não o nome falado
    st.ops.audit_add(&json!({"tool": "casa_controlar", "action": acao, "canal": canal})).map_err(|_| "auditoria indisponível: nada foi feito")?;
    let inicio = Instant::now();
    let r = c.agir(&sem_artigo(aparelho), acao, None).await;
    saida(st, "home-assistant", acao, r.is_ok(), inicio, 0, 0);
    let r = r?;
    let nome = r["aparelho"].as_str().unwrap_or(aparelho);
    Ok(if ligar { format!("Pronto, liguei {nome}.") } else { format!("Pronto, desliguei {nome}.") })
}

/// Endereços pelos quais este PC aceita o `Host`: o IP e o nome do Tailscale.
fn nomes_do_pc(s: &tailscale::Situacao) -> Vec<String> {
    let mut v = vec![];
    if let Some(ip) = s.meu_ipv4() {
        v.push(ip.to_string());
    }
    if let Some(eu) = &s.eu {
        if !eu.nome.is_empty() {
            v.push(eu.nome.clone());
        }
        if !eu.dns.is_empty() {
            v.push(eu.dns.clone());
        }
    }
    v
}

async fn subir_ponte(st: Estado) {
    let porta = st.settings.home_bridge_port;
    // o Tailscale pode subir depois do Orion: tenta de novo a cada 30 s
    loop {
        let s = tokio::task::spawn_blocking(tailscale::status).await.unwrap_or_else(|_| Err("falha interna".into()));
        let pronto = match &s {
            Ok(s) if s.rodando => match (s.meu_ipv4(), s.meu_usuario()) {
                (Some(ip), Some(u)) => Ok((ip, u.to_string(), nomes_do_pc(s))),
                _ => Err("o Tailscale deste computador ainda não tem IP nem conta".to_string()),
            },
            Ok(s) => Err(format!("o Tailscale está {}; ligue-o para a ponte subir", if s.estado.is_empty() { "parado" } else { s.estado.as_str() })),
            Err(e) => Err(e.clone()),
        };
        match pronto {
            Ok((ip, usuario, nomes)) => match tokio::net::TcpListener::bind((ip, porta)).await {
                Ok(l) => {
                    let endereco = SocketAddr::new(ip, porta);
                    {
                        let mut sit = SITUACAO.lock();
                        sit.ponte = Some(endereco);
                        sit.ponte_erro = None;
                    }
                    tracing::info!("ponte da casa em {endereco}");
                    let p = Arc::new(Ponte { st: st.clone(), endereco, nomes, meu_usuario: usuario, janela: parking_lot::Mutex::new(VecDeque::new()), donos: parking_lot::Mutex::new(HashMap::new()) });
                    if let Err(e) = axum::serve(l, rotas_ponte(p).into_make_service_with_connect_info::<SocketAddr>()).await {
                        tracing::warn!("ponte da casa parou: {e}");
                    }
                    SITUACAO.lock().ponte = None;
                }
                Err(e) => {
                    tracing::warn!("ponte da casa: não consegui abrir {ip}:{porta}: {e}");
                    SITUACAO.lock().ponte_erro = Some(format!("A porta {porta} está ocupada no IP do Tailscale. Troque a porta ou feche o programa que a usa."));
                }
            },
            Err(e) => SITUACAO.lock().ponte_erro = Some(e),
        }
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

// ── sincronia com os outros PCs ───────────────────────────────────────

/// Um PC seu de quem este busca os fatos. O código dele fica no cofre (`casa_pc:<nome>`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OutroPc {
    pub nome: String,
    #[serde(default)]
    pub porta: u16,
    #[serde(default)]
    pub ate: f64,
    #[serde(default)]
    pub ultima_vez: Option<f64>,
    #[serde(default)]
    pub novos: usize,
    #[serde(default)]
    pub erro: Option<String>,
}

fn segredo_do_pc(nome: &str) -> String {
    format!("casa_pc:{}", sincronia::nome_de_pc(nome).to_lowercase())
}

fn ler_pcs(st: &Estado) -> Vec<OutroPc> {
    std::fs::read(st.settings.data_dir.join(ARQUIVO_PCS)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn gravar_pcs(st: &Estado, pcs: &[OutroPc]) -> std::io::Result<()> {
    let caminho = st.settings.data_dir.join(ARQUIVO_PCS);
    let tmp = caminho.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(pcs).unwrap_or_default())?;
    std::fs::rename(tmp, caminho)
}

static SINCRONIZANDO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Busca os fatos de cada PC pareado. O endereço sai do Tailscale (pelo nome), nunca de texto digitado.
pub async fn sincronizar(st: &Estado) -> Vec<OutroPc> {
    let _vez = SINCRONIZANDO.lock().await;
    let mut pcs = ler_pcs(st);
    if pcs.is_empty() {
        return pcs;
    }
    // F27.02: no modo offline nada sai do computador, nem pelo botão "sincronizar agora"
    if let Err(e) = orion_ai::rede::exigir_online("a sincronia entre PCs") {
        pcs.iter_mut().for_each(|pc| pc.erro = Some(e.to_string()));
        return pcs;
    }
    let rede = tokio::task::spawn_blocking(tailscale::status).await.unwrap_or_else(|_| Err("falha interna".into()));
    let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).no_proxy().build();
    for pc in pcs.iter_mut() {
        pc.ultima_vez = Some(agora());
        let resultado: Result<sincronia::Resumo, String> = async {
            orion_ai::rede::exigir_online("a sincronia entre PCs").map_err(|e| e.to_string())?; // F27.02
            let rede = rede.as_ref().map_err(Clone::clone)?;
            let meu = rede.meu_usuario().ok_or("o Tailscale deste PC está sem conta")?;
            let alvo = rede.outros.iter().find(|a| a.nome.eq_ignore_ascii_case(&pc.nome)).ok_or("esse PC não aparece na sua rede do Tailscale")?;
            if alvo.usuario.as_deref() != Some(meu) {
                return Err("esse PC é de outra conta do Tailscale".into());
            }
            if !alvo.online {
                return Err("esse PC está desligado ou fora do Tailscale agora".into());
            }
            let ip = alvo.ipv4().ok_or("esse PC está sem IP do Tailscale")?;
            let codigo = zeroize::Zeroizing::new(orion_ai::secrets::get_secret(&segredo_do_pc(&pc.nome)).ok_or("o código desse PC sumiu do cofre; adicione de novo")?);
            let http = http.as_ref().map_err(|_| "cliente HTTP")?;
            let porta = if pc.porta == 0 { st.settings.home_bridge_port } else { pc.porta };
            let url = format!("http://{ip}:{porta}/v1/fatos?desde={}", pc.ate);
            let inicio = Instant::now();
            let r = http.get(&url).bearer_auth(format!("{PREFIXO}{}", codigo.as_str())).send().await;
            saida(st, "tailscale-pc", "sincronia", r.as_ref().is_ok_and(|r| r.status().is_success()), inicio, 0, 0);
            let r = r.map_err(|_| "não consegui falar com o Orion desse PC (a ponte da casa está ligada lá?)")?;
            if !r.status().is_success() {
                let v: Value = r.json().await.unwrap_or(Value::Null);
                return Err(v["erro"].as_str().unwrap_or("o outro PC recusou o pedido").chars().take(160).collect());
            }
            let v: Value = r.json().await.map_err(|_| "resposta inválida do outro PC")?;
            let fatos: Vec<sincronia::FatoSync> = serde_json::from_value(v["fatos"].clone()).map_err(|_| "resposta inválida do outro PC")?;
            let memoria = st.memory.clone();
            let nome = alvo.nome.clone();
            // sem cursor é a primeira busca: o que já foi daqui volta (reinstalação)
            let eu = rede.eu.as_ref().map(|e| e.nome.clone()).filter(|n| pc.ate > 0.0 && !n.is_empty());
            tokio::task::spawn_blocking(move || sincronia::importar(&memoria, &nome, eu.as_deref(), &fatos)).await.map_err(|_| "falha interna".to_string())
        }
        .await;
        match resultado {
            Ok(r) => {
                pc.ate = pc.ate.max(r.ate);
                pc.novos = r.novos;
                pc.erro = None;
                let _ = st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "sincronia", "recebidos": r.recebidos, "novos": r.novos}));
            }
            Err(e) => pc.erro = Some(e),
        }
    }
    let _ = gravar_pcs(st, &pcs);
    pcs
}

async fn laco_de_sincronia(st: Estado) {
    tokio::time::sleep(Duration::from_secs(90)).await;
    loop {
        if !st.modos.panico() {
            sincronizar(&st).await;
        }
        tokio::time::sleep(INTERVALO_SYNC).await;
    }
}

// ── gateway da Alexa ──────────────────────────────────────────────────

struct Gateway {
    st: Estado,
    certificados: alexa::Certificados,
    janela: parking_lot::Mutex<VecDeque<Instant>>,
}

type G = Arc<Gateway>;

fn hash_conta(id: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(id.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn conta_pareada(st: &Estado) -> Option<String> {
    std::fs::read_to_string(st.settings.data_dir.join(ARQUIVO_ALEXA)).ok().map(|s| s.trim().to_string()).filter(|s| s.len() == 64)
}

fn negar_alexa(motivo: &str) -> Response {
    SITUACAO.lock().alexa_recusas += 1;
    tracing::info!("alexa: pedido recusado ({motivo})");
    recusa(400, motivo)
}

async fn pedido_alexa(State(g): State<G>, h: HeaderMap, corpo: Bytes) -> Response {
    let skill = g.st.settings.alexa_skill_id.clone();
    if skill.is_empty() {
        return negar_alexa("id da skill não configurado");
    }
    let Ok(v) = serde_json::from_slice::<Value>(&corpo) else { return negar_alexa("pedido inválido") };
    let Some(req) = alexa::ler(&v) else { return negar_alexa("pedido inválido") };
    if req.skill != skill {
        return negar_alexa("outra skill");
    }
    let t = agora();
    if !alexa::hora_valida(&req.carimbo, t) {
        return negar_alexa("pedido fora da hora");
    }
    // o Funnel é público: só conta no teto quem já trouxe o id da sua skill e a hora certa, senão qualquer
    // um na internet gastaria os pedidos da sua Alexa
    if !dentro_do_teto(&mut g.janela.lock(), Instant::now()) {
        return negar_alexa("muitos pedidos em um minuto");
    }
    let (Some(url), Some(assinatura)) = (cabecalho(&h, "signaturecertchainurl"), cabecalho(&h, "signature-256")) else {
        return negar_alexa("pedido sem assinatura");
    };
    let pem = match g.certificados.obter(url, t).await {
        Ok(p) => p,
        Err(_) => return negar_alexa("certificado recusado"),
    };
    if alexa::verificar_assinatura(&pem, assinatura, &corpo, t).is_err() {
        return negar_alexa("assinatura não confere");
    }
    // a partir daqui o pedido é da Amazon, da sua skill: responde sempre com fala
    if req.pedido == alexa::Pedido::Fim {
        return Json(alexa::resposta_vazia()).into_response();
    }
    let conta = hash_conta(&req.usuario);
    match conta_pareada(&g.st) {
        Some(c) if c == conta => {}
        Some(_) => return Json(alexa::resposta("Essa conta da Alexa não está pareada com o Orion.", false)).into_response(),
        None => {
            let pareando = SITUACAO.lock().parear_alexa_ate > t;
            if !pareando || req.usuario.is_empty() {
                return Json(alexa::resposta("Abra o Orion, vá em Configurações, Casa e celular, e toque em Parear a Alexa.", false)).into_response();
            }
            if std::fs::write(g.st.settings.data_dir.join(ARQUIVO_ALEXA), &conta).is_err() || g.st.ops.audit_add(&json!({"tool": "alexa", "action": "parear"})).is_err() {
                return Json(alexa::resposta("Não consegui guardar o pareamento agora.", false)).into_response();
            }
            SITUACAO.lock().parear_alexa_ate = 0.0;
        }
    }
    if g.st.modos.panico() {
        return Json(alexa::resposta("O Orion está em modo pânico e não atende pedidos agora.", false)).into_response();
    }
    SITUACAO.lock().ultimo_alexa = Some(t);
    let tipo = match &req.pedido {
        alexa::Pedido::Ligar(_) => "ligar",
        alexa::Pedido::Desligar(_) => "desligar",
        alexa::Pedido::Perguntar(_) => "perguntar",
        _ => "outro",
    };
    if g.st.ops.audit_add(&json!({"tool": "alexa", "action": "pedido", "tipo": tipo})).is_err() {
        return Json(alexa::resposta("A auditoria do Orion está indisponível; não fiz nada.", false)).into_response();
    }
    let fala = match req.pedido {
        alexa::Pedido::Abrir => return Json(alexa::resposta("Oi, aqui é o Orion. O que você quer?", true)).into_response(),
        alexa::Pedido::Ajuda => return Json(alexa::resposta(alexa::AJUDA, true)).into_response(),
        alexa::Pedido::Parar | alexa::Pedido::Fim => "Até mais.".to_string(),
        alexa::Pedido::Desconhecido => "Não entendi. ".to_string() + alexa::AJUDA,
        alexa::Pedido::Ligar(a) | alexa::Pedido::Desligar(a) if a.is_empty() => "Qual aparelho?".to_string(),
        alexa::Pedido::Ligar(a) => agir_na_casa(&g.st, &a, true, "alexa").await.unwrap_or_else(|e| format!("Não deu: {e}.")),
        alexa::Pedido::Desligar(a) => agir_na_casa(&g.st, &a, false, "alexa").await.unwrap_or_else(|e| format!("Não deu: {e}.")),
        alexa::Pedido::Perguntar(_) if !g.st.settings.alexa_questions => "As perguntas pela Alexa estão desligadas no Orion.".to_string(),
        alexa::Pedido::Perguntar(p) if p.is_empty() => "Qual é a pergunta?".to_string(),
        alexa::Pedido::Perguntar(p) => match perguntar(&g.st, "alexa", p, PRAZO_ALEXA).await {
            Ok(r) => alexa::para_fala(&r),
            Err(e) => format!("Não deu: {e}."),
        },
    };
    saida(&g.st, "alexa", tipo, true, Instant::now(), fala.len(), corpo.len());
    Json(alexa::resposta(&fala, false)).into_response()
}

async fn subir_alexa(st: Estado) {
    let porta = st.settings.alexa_port;
    let mut ouvinte = None;
    let mut ultimo = String::new();
    for _ in 0..20 {
        match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
            Ok(l) => {
                ouvinte = Some(l);
                break;
            }
            Err(e) => {
                ultimo = e.to_string();
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
    }
    let Some(l) = ouvinte else {
        tracing::warn!("gateway da Alexa: não consegui abrir 127.0.0.1:{porta}: {ultimo}");
        SITUACAO.lock().alexa_erro = Some(format!("A porta {porta} está ocupada. Troque a porta ou feche o programa que a usa."));
        return;
    };
    {
        let mut s = SITUACAO.lock();
        s.alexa = Some(porta);
        s.alexa_erro = None;
    }
    let g = Arc::new(Gateway { st, certificados: alexa::Certificados::default(), janela: parking_lot::Mutex::new(VecDeque::new()) });
    // o Funnel pode repassar com ou sem caminho: qualquer POST vai ao mesmo tratamento
    let app = Router::new().fallback(post(pedido_alexa)).layer(axum::extract::DefaultBodyLimit::max(alexa::MAX_CORPO)).with_state(g);
    tracing::info!("gateway da Alexa em 127.0.0.1:{porta}");
    if let Err(e) = axum::serve(l, app).await {
        tracing::warn!("gateway da Alexa parou: {e}");
    }
    SITUACAO.lock().alexa = None;
}

/// Sobe o que estiver ligado. As tarefas param em `encerrar_fundo`, junto dos laços das rotinas.
pub fn iniciar(st: &Estado) -> Vec<tokio::task::JoinHandle<()>> {
    let mut v = vec![];
    {
        let mut s = SITUACAO.lock();
        s.ponte = None;
        s.ponte_erro = None;
        s.alexa = None;
        s.alexa_erro = None;
    }
    if st.settings.home_bridge {
        v.push(tokio::spawn(subir_ponte(st.clone())));
        v.push(tokio::spawn(laco_de_sincronia(st.clone())));
    }
    if st.settings.alexa_gateway {
        v.push(tokio::spawn(subir_alexa(st.clone())));
    }
    v
}

// ── rotas com login (Configurações) ───────────────────────────────────

/// `GET /casa`: Tailscale, ponte, PCs, Home Assistant, Alexa e Phone Link.
pub async fn estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let s = SITUACAO.lock().clone();
    let porta_alexa = st.settings.alexa_port;
    let (rede, funnel) = tokio::task::spawn_blocking(move || {
        let rede = tailscale::status();
        let funnel = if rede.as_ref().is_ok_and(|r| r.rodando) { tailscale::funnel(porta_alexa).ok().flatten() } else { None };
        (rede, funnel)
    })
    .await
    .unwrap_or_else(|_| (Err("falha interna".into()), None));
    let tailscale = match &rede {
        Ok(r) => {
            let mut v = r.json();
            v["instalado"] = json!(true);
            v
        }
        Err(e) => json!({"instalado": tailscale::programa().is_some(), "rodando": false, "erro": e}),
    };
    let ha_url = st.settings.home_assistant_url.clone();
    let ha_token = !ha_url.is_empty() && orion_ai::secrets::get_secret(home_assistant::SEGREDO).is_some();
    Json(json!({
        "tailscale": tailscale,
        "ponte": {
            "ligada": st.settings.home_bridge,
            "porta": st.settings.home_bridge_port,
            "escutando": s.ponte.map(|a| a.to_string()),
            "erro": s.ponte_erro,
            "pc_pareado": st.auth.has_device_token(ESCOPO_PC),
            "celular_pareado": st.auth.has_device_token(ESCOPO_ATALHOS),
            "ultimo_atalho": s.ultimo_atalho,
        },
        "pcs": ler_pcs(&st),
        "home_assistant": {"url": ha_url, "conectado": ha_token},
        "alexa": {
            "ligada": st.settings.alexa_gateway,
            "porta": porta_alexa,
            "escutando": s.alexa.is_some(),
            "erro": s.alexa_erro,
            "skill": !st.settings.alexa_skill_id.is_empty(),
            "funnel": funnel,
            "pareada": conta_pareada(&st).is_some(),
            "pareando": s.parear_alexa_ate > agora(),
            "perguntas": st.settings.alexa_questions,
            "ultimo": s.ultimo_alexa,
            "recusas": s.alexa_recusas,
        },
        "phone_link": {"ligado": st.settings.phone_link, "achado": orion_core::casa::phone_link::banco().is_some()},
    }))
}

#[derive(Deserialize)]
pub struct Escopo {
    pub para: String,
}

fn escopo_de(para: &str) -> ApiResult<(&'static str, &'static str)> {
    match para {
        "pc" => Ok((ESCOPO_PC, "Outros PCs do Orion")),
        "celular" => Ok((ESCOPO_ATALHOS, "Atalhos do celular")),
        _ => Err(ApiError::new(422, "use pc ou celular")),
    }
}

/// `POST /casa/parear {para: pc|celular}`: código novo; o anterior do mesmo tipo deixa de valer.
pub async fn parear(_: Admin, State(st): State<Estado>, Json(e): Json<Escopo>) -> ApiResult<Json<Value>> {
    let (escopo, nome) = escopo_de(&e.para)?;
    st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "parear", "para": e.para}))?;
    let token = st.auth.create_device_token(escopo, nome).map_err(|e| ApiError::new(500, e.to_string()))?;
    let rede = tokio::task::spawn_blocking(tailscale::status).await.ok().and_then(Result::ok);
    let ip = rede.as_ref().and_then(tailscale::Situacao::meu_ipv4).map(|i| i.to_string());
    let nome_pc = rede.as_ref().and_then(|r| r.eu.as_ref().map(|e| e.nome.clone()));
    Ok(Json(json!({"codigo": format!("{PREFIXO}{token}"), "porta": st.settings.home_bridge_port, "ip": ip, "nome": nome_pc})))
}

/// `POST /casa/desparear {para}`: o código deixa de valer na hora.
pub async fn desparear(_: Admin, State(st): State<Estado>, Json(e): Json<Escopo>) -> ApiResult<Json<Value>> {
    let (escopo, _) = escopo_de(&e.para)?;
    st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "desparear", "para": e.para}))?;
    Ok(Json(json!({"ok": true, "revogados": st.auth.revoke_device_tokens(Some(escopo))})))
}

#[derive(Deserialize)]
pub struct NovoPc {
    pub nome: String,
    pub codigo: String,
}

/// `POST /casa/pcs {nome, codigo}`: adiciona um PC seu (pelo nome no Tailscale) e guarda o código no cofre.
pub async fn adicionar_pc(_: Admin, State(st): State<Estado>, Json(n): Json<NovoPc>) -> ApiResult<Json<Value>> {
    let nome = n.nome.trim().to_string();
    let codigo = zeroize::Zeroizing::new(n.codigo.trim().to_string());
    let token = codigo.strip_prefix(PREFIXO).filter(|t| !t.is_empty() && t.len() <= 200 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).ok_or_else(|| ApiError::new(422, "código inválido: copie de novo no outro PC"))?;
    let rede = tokio::task::spawn_blocking(tailscale::status).await.map_err(|_| ApiError::new(500, "falha interna"))?.map_err(|e| ApiError::new(409, e))?;
    let alvo = rede.outros.iter().find(|a| a.nome.eq_ignore_ascii_case(&nome)).ok_or_else(|| ApiError::new(404, "esse PC não aparece na sua rede do Tailscale; use o nome que o Tailscale mostra"))?;
    if alvo.usuario.as_deref() != rede.meu_usuario() || alvo.usuario.is_none() {
        return Err(ApiError::new(403, "esse aparelho é de outra conta do Tailscale"));
    }
    let mut pcs = ler_pcs(&st);
    if !pcs.iter().any(|p| p.nome.eq_ignore_ascii_case(&alvo.nome)) {
        if pcs.len() >= MAX_PCS {
            return Err(ApiError::new(409, "no máximo 8 PCs"));
        }
        pcs.push(OutroPc { nome: alvo.nome.clone(), porta: 0, ate: 0.0, ultima_vez: None, novos: 0, erro: None });
    }
    orion_ai::secrets::set_secret(&segredo_do_pc(&alvo.nome), token).map_err(|_| ApiError::new(500, "não consegui guardar o código no cofre do sistema"))?;
    gravar_pcs(&st, &pcs)?;
    st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "adicionar_pc"}))?;
    Ok(Json(json!({"ok": true, "nome": alvo.nome})))
}

#[derive(Deserialize)]
pub struct Nome {
    pub nome: String,
}

/// `POST /casa/pcs/remover {nome}`.
pub async fn remover_pc(_: Admin, State(st): State<Estado>, Json(n): Json<Nome>) -> ApiResult<Json<Value>> {
    let mut pcs = ler_pcs(&st);
    let antes = pcs.len();
    pcs.retain(|p| !p.nome.eq_ignore_ascii_case(n.nome.trim()));
    let _ = orion_ai::secrets::delete_secret(&segredo_do_pc(n.nome.trim()));
    gravar_pcs(&st, &pcs)?;
    st.ops.audit_add(&json!({"tool": "ponte_casa", "action": "remover_pc"}))?;
    Ok(Json(json!({"ok": true, "removido": antes != pcs.len()})))
}

/// `POST /casa/pcs/sincronizar`: busca agora.
pub async fn sincronizar_agora(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return Err(ApiError::new(503, "modo pânico"));
    }
    Ok(Json(json!({"pcs": sincronizar(&st).await})))
}

#[derive(Deserialize)]
pub struct Conexao {
    pub url: String,
    pub token: String,
}

/// `POST /casa/ha/conectar {url, token}`: testa e guarda o token no cofre; o endereço vai às preferências
/// pela janela (`home_assistant_url`).
pub async fn conectar_ha(_: Admin, State(st): State<Estado>, Json(c): Json<Conexao>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return Err(ApiError::new(503, "modo pânico"));
    }
    let token = zeroize::Zeroizing::new(c.token);
    let cliente = home_assistant::Cliente::novo(&c.url, &token).map_err(|e| ApiError::new(422, e))?;
    cliente.testar().await.map_err(|e| ApiError::new(409, e))?;
    let n = cliente.aparelhos().await.map(|l| l.len()).unwrap_or(0);
    orion_ai::secrets::set_secret(home_assistant::SEGREDO, token.trim()).map_err(|_| ApiError::new(500, "não consegui guardar o token no cofre do sistema"))?;
    st.ops.audit_add(&json!({"tool": "home_assistant", "action": "conectar"}))?;
    Ok(Json(json!({"ok": true, "url": cliente.base(), "aparelhos": n})))
}

/// `POST /casa/ha/desconectar`: apaga o token do cofre.
pub async fn desconectar_ha(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let _ = orion_ai::secrets::delete_secret(home_assistant::SEGREDO);
    st.ops.audit_add(&json!({"tool": "home_assistant", "action": "desconectar"}))?;
    Ok(Json(json!({"ok": true})))
}

/// `POST /casa/ha/testar`: confere a conexão e conta os aparelhos.
pub async fn testar_ha(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return Err(ApiError::new(503, "modo pânico"));
    }
    let c = home_assistant::Cliente::do_cofre(&st.settings.home_assistant_url).ok_or_else(|| ApiError::new(409, "o Home Assistant não está conectado"))?;
    let l = c.aparelhos().await.map_err(|e| ApiError::new(409, e))?;
    Ok(Json(json!({"ok": true, "aparelhos": l.len(), "controlaveis": l.iter().filter(|a| a.controlavel()).count()})))
}

/// `POST /casa/alexa/parear`: a primeira conta da Alexa que falar com o Orion nos próximos 5 minutos fica.
pub async fn parear_alexa(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.ops.audit_add(&json!({"tool": "alexa", "action": "abrir_pareamento"}))?;
    let _ = std::fs::remove_file(st.settings.data_dir.join(ARQUIVO_ALEXA));
    SITUACAO.lock().parear_alexa_ate = agora() + alexa::JANELA_PAREAR_S;
    Ok(Json(json!({"ok": true, "minutos": (alexa::JANELA_PAREAR_S / 60.0) as u64})))
}

/// `POST /casa/alexa/desparear`: esquece a conta pareada.
pub async fn desparear_alexa(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.ops.audit_add(&json!({"tool": "alexa", "action": "desparear"}))?;
    let _ = std::fs::remove_file(st.settings.data_dir.join(ARQUIVO_ALEXA));
    SITUACAO.lock().parear_alexa_ate = 0.0;
    Ok(Json(json!({"ok": true})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_so_deste_pc() {
        let nomes = vec!["100.101.1.2".to_string(), "desktop".to_string(), "desktop.tail1234.ts.net".to_string()];
        assert!(host_da_ponte(Some("100.101.1.2:47824"), &nomes, 47824));
        assert!(host_da_ponte(Some("DESKTOP.tail1234.ts.net:47824"), &nomes, 47824));
        for h in [None, Some("100.101.1.2"), Some("100.101.1.2:80"), Some("evil.com:47824"), Some("127.0.0.1:47824"), Some("desktop.evil.com:47824")] {
            assert!(!host_da_ponte(h, &nomes, 47824), "{h:?}");
        }
    }

    #[test]
    fn codigo_com_prefixo() {
        let mut h = HeaderMap::new();
        h.insert("authorization", format!("Bearer {PREFIXO}abc").parse().unwrap());
        assert_eq!(codigo(&h), Some("abc"));
        h.insert("authorization", "Bearer abc".parse().unwrap());
        assert_eq!(codigo(&h), None);
        h.insert("authorization", format!("Bearer {PREFIXO}").parse().unwrap());
        assert_eq!(codigo(&h), None);
    }

    #[test]
    fn teto() {
        let mut j = VecDeque::new();
        let t0 = Instant::now();
        for _ in 0..TETO_POR_MINUTO {
            assert!(dentro_do_teto(&mut j, t0));
        }
        assert!(!dentro_do_teto(&mut j, t0));
        assert!(dentro_do_teto(&mut j, t0 + Duration::from_secs(61)));
    }

    #[test]
    fn segredo_do_pc_normalizado() {
        assert_eq!(segredo_do_pc("Notebook"), "casa_pc:notebook");
        assert_eq!(segredo_do_pc("../x"), "casa_pc:x");
        assert_eq!(hash_conta("a").len(), 64);
    }

    #[test]
    fn escopos() {
        assert_eq!(escopo_de("pc").unwrap().0, ESCOPO_PC);
        assert_eq!(escopo_de("celular").unwrap().0, ESCOPO_ATALHOS);
        assert!(escopo_de("ponte").is_err());
    }
}
