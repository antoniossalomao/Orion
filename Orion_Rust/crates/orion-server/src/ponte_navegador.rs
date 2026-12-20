//! F19.07: ponte local da extensão do navegador (Chrome e Edge). A extensão manda a página aberta ou o
//! texto selecionado e o Orion grava uma nota na pasta de captura do vault.
//!
//! REGRAS.md: ponte do navegador só em 127.0.0.1, com código seu, e só grava captura no vault.
//! - Desligada por padrão; liga em Configurações › Memória e fontes (`browser_bridge`).
//! - Escuta só em `127.0.0.1` e confere `Host` (DNS rebinding) e `Origin`: página web nunca entra, só a
//!   extensão (`chrome-extension://`) ou um cliente sem `Origin`. Não manda cabeçalho CORS.
//! - Toda rota pede o código de pareamento (`Authorization: Bearer orion-token-...`), um token de
//!   dispositivo do escopo `navegador` no `auth.db`, fora do backup. Parear de novo revoga o anterior.
//!   Esse token não vale na API do Orion (`http::quem_e` só aceita o escopo `ponte`).
//! - A única escrita é a nota de captura (`Capturer::save_markdown`, com o `vault_guard`). O conteúdo não
//!   passa pelo modelo, não vira ferramenta e não entra na conversa.
//! - Pânico recusa tudo; auditoria sem o conteúdo e falha de auditoria nega a captura; teto por minuto.

use crate::estado::Estado;
use crate::http::{Admin, ApiResult};
use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use orion_core::captura_navegador::{self as cn, Captura};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const ESCOPO: &str = "navegador";
/// Capturas por minuto.
pub const TETO_POR_MINUTO: usize = 30;
/// Corpo do pedido: 60 mil caracteres cabem com folga (até 4 bytes cada, mais o escape do JSON).
const MAX_CORPO: usize = 1024 * 1024;

/// O que a página de Configurações mostra: em que porta escuta, a última captura e o último erro.
#[derive(Default, Clone)]
struct Situacao {
    escutando: Option<u16>,
    erro: Option<String>,
    ultima: Option<f64>,
    capturas: u64,
}

static SITUACAO: parking_lot::Mutex<Situacao> = parking_lot::Mutex::new(Situacao { escutando: None, erro: None, ultima: None, capturas: 0 });

struct Ponte {
    st: Estado,
    porta: u16,
    janela: parking_lot::Mutex<VecDeque<Instant>>,
}

type P = Arc<Ponte>;

fn recusa(status: u16, msg: &str) -> Response {
    (StatusCode::from_u16(status).unwrap_or(StatusCode::FORBIDDEN), Json(json!({"ok": false, "erro": msg}))).into_response()
}

/// `Host` só `127.0.0.1:<porta>` ou `localhost:<porta>` (REGRAS.md: bind só em 127.0.0.1).
pub fn host_valido(host: Option<&str>, porta: u16) -> bool {
    host.is_some_and(|h| {
        let h = h.trim().to_ascii_lowercase();
        h == format!("127.0.0.1:{porta}") || h == format!("localhost:{porta}")
    })
}

/// Sem `Origin` (cliente de linha de comando) ou a própria extensão. Página web (`http`, `https`, `null`,
/// `file`) nunca alcança a ponte, nem com o código.
pub fn origem_valida(origem: Option<&str>) -> bool {
    match origem {
        None => true,
        Some(o) => o.strip_prefix("chrome-extension://").is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_lowercase())),
    }
}

fn cabecalho<'a>(h: &'a HeaderMap, nome: &str) -> Option<&'a str> {
    h.get(nome).and_then(|v| v.to_str().ok())
}

/// Confere origem, pânico e código. `Ok` só para quem pode gravar; `Err` com o status e o motivo.
fn conferir(p: &Ponte, h: &HeaderMap) -> Result<(), (u16, &'static str)> {
    if !host_valido(cabecalho(h, "host"), p.porta) {
        return Err((403, "host recusado"));
    }
    if !origem_valida(cabecalho(h, "origin")) {
        return Err((403, "origem recusada: só a extensão do Orion fala com a ponte"));
    }
    if p.st.modos.panico() {
        return Err((503, "modo pânico: a ponte do navegador está parada"));
    }
    let codigo = cabecalho(h, "authorization").and_then(|a| a.strip_prefix("Bearer ")).and_then(cn::token_do_codigo);
    if p.st.auth.device_scope(codigo).as_deref() != Some(ESCOPO) {
        return Err((401, "código de pareamento inválido: gere um novo em Configurações › Memória e fontes"));
    }
    Ok(())
}

/// Janela deslizante de um minuto.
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

async fn ping(State(p): State<P>, h: HeaderMap) -> Response {
    if let Err((status, motivo)) = conferir(&p, &h) {
        return recusa(status, motivo);
    }
    Json(json!({"ok": true, "vault": p.st.settings.vault_dir.is_some()})).into_response()
}

async fn capturar(State(p): State<P>, h: HeaderMap, corpo: Result<Json<Captura>, JsonRejection>) -> Response {
    if let Err((status, motivo)) = conferir(&p, &h) {
        return recusa(status, motivo);
    }
    let Json(c) = match corpo {
        Ok(c) => c,
        Err(e) => return recusa(e.status().as_u16(), "pedido inválido"),
    };
    let Some(vault) = p.st.settings.vault_dir.clone() else {
        return recusa(409, "o vault não está definido no Orion");
    };
    if !dentro_do_teto(&mut p.janela.lock(), Instant::now()) {
        return recusa(429, "muitas capturas em um minuto");
    }
    let c = match cn::conferir(&c) {
        Ok(c) => c,
        Err(m) => return recusa(422, &m),
    };
    // REGRAS.md: falha de auditoria nega a ação; o registro não leva endereço, título nem texto
    let evento = json!({"tool": "ponte_navegador", "action": "captura", "tipo": if c.tipo == cn::Tipo::Selecao { "selecao" } else { "pagina" }, "caracteres": c.texto.chars().count()});
    if p.st.ops.audit_add(&evento).is_err() {
        return recusa(503, "auditoria indisponível: nada foi gravado");
    }
    let pasta = p.st.settings.capture_folder.clone();
    let gravado = tokio::task::spawn_blocking(move || {
        let cap = orion_core::capture::Capturer::new(vault, &pasta);
        let nota = cn::nota(&c, orion_core::util::agora());
        cap.save_markdown(&c.titulo, &nota).map(|caminho| cap.relativo(&caminho))
    })
    .await;
    match gravado {
        Ok(Ok(nota)) => {
            let mut s = SITUACAO.lock();
            s.ultima = Some(orion_core::util::agora());
            s.capturas += 1;
            (StatusCode::CREATED, Json(json!({"ok": true, "nota": nota}))).into_response()
        }
        // o `vault_guard` diz só o tipo do que achou, nunca o trecho
        Ok(Err(e)) => recusa(422, &e.0),
        Err(_) => recusa(500, "a gravação foi interrompida"),
    }
}

fn rotas(p: P) -> Router {
    Router::new()
        .route("/v1/ping", get(ping))
        .route("/v1/captura", post(capturar))
        .layer(axum::extract::DefaultBodyLimit::max(MAX_CORPO))
        .with_state(p)
}

/// Sobe a ponte se estiver ligada. A tarefa para em `encerrar_fundo` (vai junto dos laços das rotinas).
pub fn iniciar(st: &Estado) -> Option<tokio::task::JoinHandle<()>> {
    if !st.settings.browser_bridge {
        *SITUACAO.lock() = Situacao::default();
        return None;
    }
    let porta = st.settings.browser_bridge_port;
    let p = Arc::new(Ponte { st: st.clone(), porta, janela: parking_lot::Mutex::new(VecDeque::new()) });
    Some(tokio::spawn(async move {
        // a ponte do núcleo anterior pode ainda estar soltando a porta
        let mut ouvinte = None;
        let mut ultimo_erro = String::new();
        for _ in 0..20 {
            match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
                Ok(l) => {
                    ouvinte = Some(l);
                    break;
                }
                Err(e) => {
                    ultimo_erro = e.to_string();
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
        let Some(ouvinte) = ouvinte else {
            tracing::warn!("ponte do navegador: não consegui abrir 127.0.0.1:{porta}: {ultimo_erro}");
            let mut s = SITUACAO.lock();
            s.escutando = None;
            s.erro = Some(format!("A porta {porta} está ocupada. Troque a porta ou feche o programa que a usa."));
            return;
        };
        {
            let mut s = SITUACAO.lock();
            s.escutando = Some(porta);
            s.erro = None;
        }
        tracing::info!("ponte do navegador em 127.0.0.1:{porta}");
        if let Err(e) = axum::serve(ouvinte, rotas(p)).await {
            tracing::warn!("ponte do navegador parou: {e}");
        }
        SITUACAO.lock().escutando = None;
    }))
}

// ── rotas com login (Configurações) ───────────────────────────────────────────

/// `GET /ponte-navegador`: ligada, porta, se escuta, última captura.
pub async fn estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let s = SITUACAO.lock().clone();
    Json(json!({
        "ligada": st.settings.browser_bridge,
        "porta": st.settings.browser_bridge_port,
        "escutando": s.escutando.is_some() && st.settings.browser_bridge,
        "erro": s.erro,
        "ultima": s.ultima,
        "capturas": s.capturas,
        "vault": st.settings.vault_dir.is_some(),
    }))
}

/// `POST /ponte-navegador/parear`: código novo para colar nas opções da extensão. O anterior deixa de valer.
pub async fn parear(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.ops.audit_add(&json!({"tool": "ponte_navegador", "action": "parear"}))?;
    let token = st.auth.create_device_token(ESCOPO, "Extensão do navegador").map_err(|e| crate::http::ApiError::new(500, e.to_string()))?;
    Ok(Json(json!({"codigo": format!("{}{token}", cn::PREFIXO_CODIGO), "porta": st.settings.browser_bridge_port})))
}

/// `POST /ponte-navegador/desparear`: o código deixa de valer na hora.
pub async fn desparear(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.ops.audit_add(&json!({"tool": "ponte_navegador", "action": "desparear"}))?;
    let revogados = st.auth.revoke_device_tokens(Some(ESCOPO));
    Ok(Json(json!({"ok": true, "revogados": revogados})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_so_local_na_porta_certa() {
        assert!(host_valido(Some("127.0.0.1:47823"), 47823));
        assert!(host_valido(Some("LOCALHOST:47823"), 47823));
        for h in [None, Some("127.0.0.1"), Some("127.0.0.1:80"), Some("evil.com:47823"), Some("127.0.0.1.evil.com:47823"), Some("[::1]:47823")] {
            assert!(!host_valido(h, 47823), "{h:?}");
        }
    }

    #[test]
    fn origem_so_extensao_ou_nenhuma() {
        assert!(origem_valida(None));
        assert!(origem_valida(Some("chrome-extension://abcdefghijklmnopabcdefghijklmnop")));
        for o in ["https://evil.com", "http://127.0.0.1:47823", "null", "file://", "chrome-extension://", "chrome-extension://abc/../x", "moz-extension://abc"] {
            assert!(!origem_valida(Some(o)), "{o}");
        }
    }

    #[test]
    fn teto_por_minuto() {
        let mut j = VecDeque::new();
        let t0 = Instant::now();
        for _ in 0..TETO_POR_MINUTO {
            assert!(dentro_do_teto(&mut j, t0));
        }
        assert!(!dentro_do_teto(&mut j, t0 + Duration::from_secs(30)));
        assert!(dentro_do_teto(&mut j, t0 + Duration::from_secs(61)));
    }
}
