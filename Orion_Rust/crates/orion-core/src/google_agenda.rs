//! F23.03: Google Calendar pela API oficial, com OAuth2 de aplicativo instalado (PKCE e retorno em
//! 127.0.0.1).
//!
//! Começa desligado: sem o ID do cliente OAuth (`ORION_GOOGLE_CLIENT_ID`, do seu projeto gratuito no Google
//! Cloud) e sem você clicar em Conectar, nada sai do computador. Conectado, o Orion guarda só o token de
//! renovação no cofre do sistema (`ORION_GOOGLE_REFRESH_TOKEN`), copia os eventos da agenda principal para o
//! banco a cada 15 minutos (o briefing e a página Vida leem a cópia) e cria evento só quando você confirma na
//! janela. Desconectar revoga o token no Google e apaga a cópia.
//!
//! REGRAS.md: segredos nunca em log, audit ou processo filho (o token vive no cofre e na memória do processo);
//! opt-in não liga sozinho; o modo offline e o pânico cortam a sincronização; conteúdo externo é dado (título
//! e local do evento são texto cortado, sem caractere de controle).

use base64::Engine;
use orion_store::Store;
use parking_lot::Mutex;
use rand::Rng;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

pub const SEGREDO_ID: &str = "ORION_GOOGLE_CLIENT_ID";
pub const SEGREDO_CHAVE: &str = "ORION_GOOGLE_CLIENT_SECRET";
pub const SEGREDO_TOKEN: &str = "ORION_GOOGLE_REFRESH_TOKEN";
const CHAVE_META: &str = "google:agenda";
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const REVOGAR: &str = "https://oauth2.googleapis.com/revoke";
const API: &str = "https://www.googleapis.com/calendar/v3";
/// Ver e editar eventos (sem mexer nas configurações das agendas) e o e-mail da conta, para mostrar qual está ligada.
const ESCOPO: &str = "openid email https://www.googleapis.com/auth/calendar.events";
/// Tempo para você terminar o login no navegador.
const ESPERA_LOGIN_S: u64 = 300;
/// Dias à frente copiados para o banco.
pub const DIAS_SYNC: i64 = 30;
/// Intervalo da sincronização automática.
pub const INTERVALO_SYNC_S: u64 = 15 * 60;
const MAX_EVENTOS: usize = 500;

#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct AgendaErro(pub String);

type R<T> = Result<T, AgendaErro>;

fn erro<T>(m: impl Into<String>) -> R<T> {
    Err(AgendaErro(m.into()))
}

fn texto(t: &str, max: usize) -> String {
    t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn ts_local(d: chrono::NaiveDateTime) -> f64 {
    use chrono::TimeZone;
    chrono::Local.from_local_datetime(&d).earliest().map(|x| x.timestamp() as f64).unwrap_or(0.0)
}

fn b64url(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// Verificador PKCE (64 caracteres do alfabeto permitido) e o desafio S256.
pub fn pkce() -> (String, String) {
    const ALFA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut rng = rand::thread_rng();
    let v: String = (0..64).map(|_| ALFA[rng.gen_range(0..ALFA.len())] as char).collect();
    let desafio = b64url(&Sha256::digest(v.as_bytes()));
    (v, desafio)
}

fn form(pares: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pares.iter().copied()).finish()
}

/// Endereço de login do Google para o cliente, o retorno local e o desafio.
pub fn url_login(client_id: &str, redirect: &str, desafio: &str, estado: &str) -> String {
    format!(
        "{AUTH}?{}",
        form(&[
            ("client_id", client_id),
            ("redirect_uri", redirect),
            ("response_type", "code"),
            ("scope", ESCOPO),
            ("code_challenge", desafio),
            ("code_challenge_method", "S256"),
            ("state", estado),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ])
    )
}

/// `GET /?state=..&code=.. HTTP/1.1` → (code, state) ou o erro que o Google mandou.
pub fn ler_retorno(primeira_linha: &str) -> Result<(String, String), String> {
    let caminho = primeira_linha.split_whitespace().nth(1).ok_or("pedido inválido")?;
    let u = url::Url::parse(&format!("http://127.0.0.1{caminho}")).map_err(|_| "pedido inválido")?;
    let mut code = String::new();
    let mut state = String::new();
    for (k, v) in u.query_pairs() {
        match k.as_ref() {
            "code" => code = v.into_owned(),
            "state" => state = v.into_owned(),
            "error" => return Err(format!("o Google recusou: {}", texto(&v, 60))),
            _ => {}
        }
    }
    if code.is_empty() {
        return Err("sem código".into());
    }
    Ok((code, state))
}

/// E-mail do `id_token` (só para mostrar a conta; veio direto do Google por TLS).
fn email_do_id_token(t: &str) -> String {
    let Some(meio) = t.split('.').nth(1) else { return String::new() };
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(meio.trim_end_matches('='))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["email"].as_str().map(|e| texto(e, 120)))
        .unwrap_or_default()
}

/// Evento novo pedido pela janela (com fuso: RFC 3339).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct EventoNovo {
    pub titulo: String,
    pub inicio: String,
    pub fim: String,
    #[serde(default)]
    pub local: String,
    #[serde(default)]
    pub descricao: String,
}

pub struct GoogleAgenda {
    memory: Arc<Store>,
    http: reqwest::Client,
    acesso: Mutex<Option<(Zeroizing<String>, f64)>>,
    /// Login em andamento (um por vez).
    login: Mutex<bool>,
}

impl GoogleAgenda {
    pub fn new(memory: Arc<Store>) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().unwrap_or_default();
        GoogleAgenda { memory, http, acesso: Mutex::new(None), login: Mutex::new(false) }
    }

    fn cliente() -> Option<(String, Option<Zeroizing<String>>)> {
        let id = orion_ai::secrets::get_secret(SEGREDO_ID).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
        let chave = orion_ai::secrets::get_secret(SEGREDO_CHAVE).map(|s| Zeroizing::new(s.trim().to_string())).filter(|s| !s.is_empty());
        Some((id, chave))
    }

    fn token_renovacao() -> Option<Zeroizing<String>> {
        orion_ai::secrets::get_secret(SEGREDO_TOKEN).map(|s| Zeroizing::new(s.trim().to_string())).filter(|s| !s.is_empty())
    }

    fn meta(&self) -> Value {
        self.memory.meta_get(CHAVE_META).and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_else(|| json!({}))
    }

    fn meta_mudar(&self, f: impl FnOnce(&mut Value)) {
        let mut m = self.meta();
        if !m.is_object() {
            m = json!({});
        }
        f(&mut m);
        let _ = self.memory.meta_set(CHAVE_META, Some(&m.to_string()));
    }

    pub fn conectado(&self) -> bool {
        Self::token_renovacao().is_some()
    }

    /// Conectado e com a sincronização ligada (você pode pausar sem desconectar).
    pub fn ativo(&self) -> bool {
        self.conectado() && self.meta()["pausado"].as_bool() != Some(true)
    }

    pub fn estado(&self) -> Value {
        let m = self.meta();
        json!({
            "configurado": Self::cliente().is_some(),
            "conectado": self.conectado(),
            "pausado": m["pausado"].as_bool().unwrap_or(false),
            "conta": m["conta"].as_str().unwrap_or(""),
            "ultima_sync": m["ultima_sync"].as_f64(),
            "erro": m["erro"].as_str().unwrap_or(""),
            "login": *self.login.lock(),
        })
    }

    /// Guarda o ID (e, se o seu cliente tiver, a chave) do cliente OAuth no cofre do sistema.
    pub fn configurar(&self, client_id: &str, client_secret: &str) -> R<()> {
        let id = client_id.trim();
        let ok = (20..=200).contains(&id.len()) && id.ends_with(".apps.googleusercontent.com") && id.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c));
        if !ok {
            return erro("ID do cliente inválido (termina em .apps.googleusercontent.com)");
        }
        let chave = client_secret.trim();
        if chave.len() > 200 || chave.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return erro("chave do cliente inválida");
        }
        orion_ai::secrets::set_secret(SEGREDO_ID, id).map_err(|_| AgendaErro("não consegui gravar no cofre do sistema".into()))?;
        if chave.is_empty() {
            let _ = orion_ai::secrets::delete_secret(SEGREDO_CHAVE);
        } else {
            orion_ai::secrets::set_secret(SEGREDO_CHAVE, chave).map_err(|_| AgendaErro("não consegui gravar no cofre do sistema".into()))?;
        }
        Ok(())
    }

    pub fn pausar(&self, pausado: bool) {
        self.meta_mudar(|m| m["pausado"] = json!(pausado));
    }

    async fn post_form(&self, url: &str, corpo: String, kind: &str) -> R<Value> {
        orion_ai::rede::exigir_url(url).map_err(|e| AgendaErro(e.to_string()))?;
        let mut m = orion_ai::saidas::medir("google", kind, "", corpo.len(), "oauth");
        let r = self.http.post(url).header("Content-Type", "application/x-www-form-urlencoded").body(corpo).send().await.map_err(|_| AgendaErro("o Google não respondeu".into()))?;
        let status = r.status().as_u16();
        let b = r.bytes().await.map_err(|_| AgendaErro("o Google não respondeu".into()))?;
        m.bytes_in = b.len();
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            let motivo = texto(v["error_description"].as_str().or(v["error"].as_str()).unwrap_or(""), 120);
            return erro(format!("o Google recusou ({status}{}{motivo})", if motivo.is_empty() { "" } else { ": " }));
        }
        m.ok = true;
        Ok(v)
    }

    /// Abre o retorno local, devolve o endereço de login (a janela abre no navegador) e termina sozinho:
    /// troca o código pelo token e guarda a renovação no cofre. Um login por vez, até 5 minutos.
    pub async fn iniciar_conexao(self: &Arc<Self>) -> R<String> {
        orion_ai::rede::exigir_online("o Google Calendar").map_err(|e| AgendaErro(e.to_string()))?;
        let Some((client_id, _)) = Self::cliente() else { return erro("informe o ID do cliente OAuth antes de conectar") };
        {
            let mut l = self.login.lock();
            if *l {
                return erro("já há um login em andamento; termine no navegador");
            }
            *l = true;
        }
        let ouvinte = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
            Ok(o) => o,
            Err(_) => {
                *self.login.lock() = false;
                return erro("não consegui abrir o retorno local");
            }
        };
        let porta = ouvinte.local_addr().map(|a| a.port()).unwrap_or(0);
        let redirect = format!("http://127.0.0.1:{porta}");
        let (verificador, desafio) = pkce();
        let estado: String = hex::encode(rand::thread_rng().gen::<[u8; 16]>());
        let url = url_login(&client_id, &redirect, &desafio, &estado);
        let eu = self.clone();
        tokio::spawn(async move {
            let r = tokio::time::timeout(Duration::from_secs(ESPERA_LOGIN_S), eu.esperar_retorno(ouvinte, &estado)).await;
            let resultado = match r {
                Ok(Ok(code)) => eu.trocar_codigo(&code, &verificador, &redirect).await,
                Ok(Err(e)) => Err(e),
                Err(_) => Err(AgendaErro("o login passou de 5 minutos; tente de novo".into())),
            };
            match resultado {
                Ok(()) => {
                    eu.meta_mudar(|m| m["erro"] = json!(""));
                    let _ = eu.sincronizar().await;
                }
                Err(e) => eu.meta_mudar(|m| m["erro"] = json!(e.0)),
            }
            *eu.login.lock() = false;
        });
        Ok(url)
    }

    async fn esperar_retorno(&self, ouvinte: tokio::net::TcpListener, estado: &str) -> R<String> {
        loop {
            let (mut s, _) = ouvinte.accept().await.map_err(|_| AgendaErro("o retorno local caiu".into()))?;
            let mut buf = vec![0u8; 8192];
            let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut buf)).await.ok().and_then(Result::ok).unwrap_or(0);
            let pedido = String::from_utf8_lossy(&buf[..n]).to_string();
            let primeira = pedido.lines().next().unwrap_or("");
            if !primeira.starts_with("GET /") || primeira.starts_with("GET /favicon") {
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let r = ler_retorno(primeira);
            let ok = matches!(&r, Ok((_, st)) if st == estado);
            let corpo = if ok {
                "<!doctype html><meta charset=utf-8><body style='background:#000;color:#ddd;font:15px system-ui;display:grid;place-items:center;height:100vh'>Conta conectada ao Orion. Pode fechar esta aba.</body>"
            } else {
                "<!doctype html><meta charset=utf-8><body style='background:#000;color:#ddd;font:15px system-ui;display:grid;place-items:center;height:100vh'>Não deu certo. Volte ao Orion e tente de novo.</body>"
            };
            let resposta = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}", corpo.len());
            let _ = s.write_all(resposta.as_bytes()).await;
            let _ = s.shutdown().await;
            return match r {
                Ok((code, st)) if st == estado => Ok(code),
                Ok(_) => erro("o retorno do login não confere; tente de novo"),
                Err(e) => Err(AgendaErro(e)),
            };
        }
    }

    async fn trocar_codigo(&self, code: &str, verificador: &str, redirect: &str) -> R<()> {
        let Some((id, chave)) = Self::cliente() else { return erro("ID do cliente sumiu do cofre") };
        let mut pares = vec![("client_id", id.as_str()), ("code", code), ("code_verifier", verificador), ("grant_type", "authorization_code"), ("redirect_uri", redirect)];
        if let Some(c) = &chave {
            pares.push(("client_secret", c.as_str()));
        }
        let v = self.post_form(TOKEN, form(&pares), "oauth_token").await?;
        let Some(renovacao) = v["refresh_token"].as_str().filter(|t| !t.is_empty()) else { return erro("o Google não mandou o token de renovação; tente de novo") };
        orion_ai::secrets::set_secret(SEGREDO_TOKEN, renovacao).map_err(|_| AgendaErro("não consegui gravar no cofre do sistema".into()))?;
        if let Some(a) = v["access_token"].as_str() {
            let vale = self.memory.now() + v["expires_in"].as_f64().unwrap_or(3600.0) - 60.0;
            *self.acesso.lock() = Some((Zeroizing::new(a.to_string()), vale));
        }
        let conta = v["id_token"].as_str().map(email_do_id_token).unwrap_or_default();
        let agora = self.memory.now();
        self.meta_mudar(|m| {
            m["conta"] = json!(conta);
            m["conectado_em"] = json!(agora);
            m["pausado"] = json!(false);
        });
        Ok(())
    }

    async fn token_acesso(&self) -> R<Zeroizing<String>> {
        if let Some((t, vale)) = self.acesso.lock().as_ref() {
            if *vale > self.memory.now() {
                return Ok(t.clone());
            }
        }
        let (Some((id, chave)), Some(renovacao)) = (Self::cliente(), Self::token_renovacao()) else { return erro("conta do Google não conectada") };
        let mut pares = vec![("client_id", id.as_str()), ("refresh_token", renovacao.as_str()), ("grant_type", "refresh_token")];
        if let Some(c) = &chave {
            pares.push(("client_secret", c.as_str()));
        }
        let v = self.post_form(TOKEN, form(&pares), "oauth_renovar").await?;
        let Some(a) = v["access_token"].as_str() else { return erro("o Google não mandou o token de acesso") };
        let t = Zeroizing::new(a.to_string());
        *self.acesso.lock() = Some((t.clone(), self.memory.now() + v["expires_in"].as_f64().unwrap_or(3600.0) - 60.0));
        Ok(t)
    }

    async fn api(&self, metodo: reqwest::Method, caminho: &str, corpo: Option<&Value>, kind: &str) -> R<Value> {
        let url = format!("{API}{caminho}");
        orion_ai::rede::exigir_url(&url).map_err(|e| AgendaErro(e.to_string()))?;
        let token = self.token_acesso().await?;
        let bytes = corpo.map(|c| serde_json::to_vec(c).unwrap_or_default()).unwrap_or_default();
        let mut m = orion_ai::saidas::medir("google", kind, "", bytes.len(), if corpo.is_some() { "evento" } else { "" });
        let mut req = self.http.request(metodo, &url).bearer_auth(token.as_str()).header("Accept", "application/json");
        if corpo.is_some() {
            req = req.header("Content-Type", "application/json").body(bytes);
        }
        let r = req.send().await.map_err(|_| AgendaErro("o Google não respondeu".into()))?;
        let status = r.status().as_u16();
        let b = r.bytes().await.map_err(|_| AgendaErro("o Google não respondeu".into()))?;
        m.bytes_in = b.len();
        match status {
            200..=299 => {
                m.ok = true;
                Ok(serde_json::from_slice(&b).unwrap_or(Value::Null))
            }
            401 => {
                *self.acesso.lock() = None;
                erro("o Google recusou o acesso; conecte de novo")
            }
            403 => erro("sem permissão na agenda (a API do Calendar está ligada no seu projeto?)"),
            429 => erro("limite do Google; tento de novo mais tarde"),
            s => erro(format!("o Google respondeu {s}")),
        }
    }

    /// Copia os eventos dos próximos 30 dias (e de hoje) da agenda principal para o banco.
    pub async fn sincronizar(&self) -> R<usize> {
        orion_ai::rede::exigir_online("o Google Calendar").map_err(|e| AgendaErro(e.to_string()))?;
        let hoje = chrono::Local::now().date_naive();
        let ini = ts_local(hoje.and_hms_opt(0, 0, 0).expect("meia-noite existe"));
        let fim = ini + DIAS_SYNC as f64 * 86400.0;
        let rfc = |ts: f64| chrono::DateTime::from_timestamp(ts as i64, 0).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)).unwrap_or_default();
        let q = form(&[("timeMin", &rfc(ini)), ("timeMax", &rfc(fim)), ("singleEvents", "true"), ("orderBy", "startTime"), ("maxResults", "250")]);
        let r = self.api(reqwest::Method::GET, &format!("/calendars/primary/events?{q}"), None, "agenda_ler").await;
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                self.meta_mudar(|m| m["erro"] = json!(e.0));
                return Err(e);
            }
        };
        let agora = self.memory.now();
        let eventos: Vec<(String, String, f64, f64, bool, String, String)> = v["items"]
            .as_array()
            .map(|a| a.iter().take(MAX_EVENTOS).filter(|e| e["status"].as_str() != Some("cancelled")).filter_map(evento_local).collect())
            .unwrap_or_default();
        let n = eventos.len();
        self.memory.tx(|c| {
            c.execute("DELETE FROM calendar_cache WHERE calendar='primary'", [])?;
            for (id, titulo, a, b, dia_todo, local, link) in &eventos {
                c.execute(
                    "INSERT OR REPLACE INTO calendar_cache(id, calendar, title, start_ts, end_ts, all_day, location, link, synced_at) VALUES (?,'primary',?,?,?,?,?,?,?)",
                    orion_store::rusqlite::params![id, titulo, a, b, *dia_todo as i64, local, link, agora],
                )?;
            }
            Ok(())
        })
        .map_err(|e| AgendaErro(e.to_string()))?;
        self.meta_mudar(|m| {
            m["ultima_sync"] = json!(agora);
            m["erro"] = json!("");
        });
        Ok(n)
    }

    /// Eventos da cópia local, de `de` a `ate` (timestamps).
    pub fn eventos(&self, de: f64, ate: f64) -> Vec<Value> {
        self.memory
            .query("SELECT id, title, start_ts, end_ts, all_day, location, link FROM calendar_cache WHERE end_ts>=? AND start_ts<? ORDER BY start_ts LIMIT 200", &[&de, &ate])
            .unwrap_or_default()
            .iter()
            .map(|r| json!({"id": r["id"], "titulo": r["title"], "inicio": r["start_ts"], "fim": r["end_ts"], "dia_todo": r["all_day"].as_i64() == Some(1), "local": r["location"], "link": r["link"]}))
            .collect()
    }

    /// Cria o evento na agenda principal. Só a janela chama, depois do seu clique em Criar (confirmação).
    pub async fn criar(&self, e: &EventoNovo) -> R<Value> {
        let titulo = texto(&e.titulo, 200);
        let (Some(a), Some(b)) = (crate::calendar::iso_com_fuso(&e.inicio), crate::calendar::iso_com_fuso(&e.fim)) else { return erro("início e fim precisam de data, hora e fuso") };
        let dur = (b - a).num_seconds();
        if titulo.is_empty() || dur <= 0 || dur > 7 * 86400 {
            return erro("título vazio ou período inválido (até 7 dias)");
        }
        let corpo = json!({
            "summary": titulo, "location": texto(&e.local, 300), "description": e.descricao.chars().take(4000).collect::<String>(),
            "start": {"dateTime": a.to_rfc3339()}, "end": {"dateTime": b.to_rfc3339()},
        });
        let v = self.api(reqwest::Method::POST, "/calendars/primary/events", Some(&corpo), "agenda_criar").await?;
        let _ = self.sincronizar().await;
        Ok(json!({"id": v["id"], "link": v["htmlLink"]}))
    }

    /// Revoga no Google (melhor esforço), apaga o token do cofre, a cópia local e o estado.
    pub async fn desconectar(&self) -> R<()> {
        if let Some(t) = Self::token_renovacao() {
            if orion_ai::rede::exigir_online("revogar o Google").is_ok() {
                let _ = self.post_form(REVOGAR, form(&[("token", t.as_str())]), "oauth_revogar").await;
            }
        }
        let _ = orion_ai::secrets::delete_secret(SEGREDO_TOKEN);
        *self.acesso.lock() = None;
        self.memory.tx(|c| Ok(c.execute("DELETE FROM calendar_cache", []).map(|_| ())?)).map_err(|e| AgendaErro(e.to_string()))?;
        let _ = self.memory.meta_set(CHAVE_META, None);
        Ok(())
    }
}

/// Item da API → (id, título, início, fim, dia inteiro, local, link). Evento de dia inteiro vale do começo
/// do dia (local) até o começo do dia do fim.
fn evento_local(e: &Value) -> Option<(String, String, f64, f64, bool, String, String)> {
    let id = texto(e["id"].as_str()?, 200);
    let titulo = texto(e["summary"].as_str().unwrap_or("(sem título)"), 200);
    let quando = |k: &str| -> Option<(f64, bool)> {
        if let Some(dt) = e[k]["dateTime"].as_str().and_then(crate::calendar::iso_com_fuso) {
            return Some((dt.timestamp() as f64, false));
        }
        let d = chrono::NaiveDate::parse_from_str(e[k]["date"].as_str()?, "%Y-%m-%d").ok()?;
        Some((ts_local(d.and_hms_opt(0, 0, 0)?), true))
    };
    let ((a, dia_todo), (b, _)) = (quando("start")?, quando("end")?);
    let link = e["htmlLink"].as_str().filter(|l| l.starts_with("https://www.google.com/calendar/") || l.starts_with("https://calendar.google.com/")).unwrap_or("").to_string();
    Some((id, titulo, a, b, dia_todo, texto(e["location"].as_str().unwrap_or(""), 300), link))
}

/// Linhas da agenda de hoje para o briefing, com o que começou antes e ainda não acabou (da cópia local; sem
/// conexão, vazio).
pub fn agenda_de_hoje(memory: &Store) -> Vec<String> {
    let hoje = chrono::Local::now().date_naive();
    let Some(meia) = hoje.and_hms_opt(0, 0, 0) else { return vec![] };
    let ini = ts_local(meia);
    memory
        .query("SELECT title, start_ts, end_ts, all_day FROM calendar_cache WHERE (end_ts>?1 OR start_ts>=?1) AND start_ts<?2 ORDER BY start_ts LIMIT 20", &[&ini, &(ini + 86400.0)])
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let t = r["title"].as_str().unwrap_or("");
            if r["all_day"].as_i64() == Some(1) {
                format!("dia todo: {t}")
            } else if r["start_ts"].as_f64().unwrap_or(0.0) < ini {
                let fim = r["end_ts"].as_f64().unwrap_or(0.0);
                if fim >= ini + 86400.0 {
                    format!("dia todo: {t}")
                } else {
                    format!("até {}: {t}", crate::util::local(fim).format("%H:%M"))
                }
            } else {
                format!("{}: {t}", crate::util::local(r["start_ts"].as_f64().unwrap_or(0.0)).format("%H:%M"))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_tamanho_e_alfabeto() {
        let (v, d) = pkce();
        assert_eq!(v.len(), 64);
        assert!(v.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
        assert_eq!(d, b64url(&Sha256::digest(v.as_bytes())));
        assert!(!d.contains('='));
    }

    #[test]
    fn retorno_do_login() {
        assert_eq!(ler_retorno("GET /?state=ab&code=4%2F0x HTTP/1.1").unwrap(), ("4/0x".to_string(), "ab".to_string()));
        assert!(ler_retorno("GET /?error=access_denied&state=ab HTTP/1.1").unwrap_err().contains("recusou"));
        assert!(ler_retorno("GET / HTTP/1.1").is_err());
    }

    #[test]
    fn url_de_login_tem_pkce_e_offline() {
        let u = url_login("x.apps.googleusercontent.com", "http://127.0.0.1:5000", "DESAFIO", "EST");
        assert!(u.starts_with(AUTH));
        assert!(u.contains("code_challenge=DESAFIO") && u.contains("code_challenge_method=S256") && u.contains("access_type=offline"));
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000"));
    }

    #[test]
    fn evento_com_hora_e_de_dia_inteiro() {
        let e = json!({"id": "a1", "summary": "Reunião\n", "start": {"dateTime": "2026-12-21T10:00:00-03:00"}, "end": {"dateTime": "2026-12-21T11:00:00-03:00"}, "htmlLink": "https://evil.example"});
        let (id, t, a, b, dia, _, link) = evento_local(&e).unwrap();
        assert_eq!((id.as_str(), t.as_str(), b - a, dia, link.as_str()), ("a1", "Reunião", 3600.0, false, ""));
        let d = json!({"id": "a2", "start": {"date": "2026-12-25"}, "end": {"date": "2026-12-26"}});
        let (_, t, a, b, dia, _, _) = evento_local(&d).unwrap();
        assert!(dia && t == "(sem título)" && (b - a - 86400.0).abs() < 3700.0);
    }

    #[test]
    fn email_do_token() {
        let corpo = b64url(br#"{"email":"a@b.com"}"#);
        assert_eq!(email_do_id_token(&format!("x.{corpo}.y")), "a@b.com");
        assert_eq!(email_do_id_token("lixo"), "");
    }

    /// A viagem que começou anteontem e o plantão que virou a noite continuam na agenda de hoje; o que já
    /// acabou à meia-noite, não.
    #[test]
    fn agenda_de_hoje_mostra_o_que_ainda_esta_acontecendo() {
        let m = Store::open(":memory:").unwrap();
        let ini = ts_local(chrono::Local::now().date_naive().and_hms_opt(0, 0, 0).unwrap());
        let por = |id: &str, a: f64, b: f64, dia: i64| {
            m.tx(|c| {
                c.execute(
                    "INSERT INTO calendar_cache(id, title, start_ts, end_ts, all_day, location, link, synced_at) VALUES (?1,?1,?2,?3,?4,'','',0)",
                    orion_store::rusqlite::params![id, a, b, dia],
                )?;
                Ok(())
            })
            .unwrap();
        };
        por("viagem", ini - 2.0 * 86400.0, ini + 86400.0, 1);
        por("ontem", ini - 86400.0, ini, 1);
        por("plantão", ini - 7200.0, ini + 6.0 * 3600.0, 0);
        por("reunião", ini + 9.0 * 3600.0, ini + 10.0 * 3600.0, 0);
        por("amanhã", ini + 86400.0, ini + 2.0 * 86400.0, 1);
        assert_eq!(agenda_de_hoje(&m), ["dia todo: viagem", "até 06:00: plantão", "09:00: reunião"]);
    }
}
