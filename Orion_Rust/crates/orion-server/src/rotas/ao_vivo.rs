//! Rotas do modo ao vivo (F28, núcleo em `orion_core::ao_vivo`). Abrir, pausar e encerrar a sessão são
//! gestos seus (atalho Ctrl+Alt+L, ilha, bandeja, Configurações); o modelo e a voz nunca abrem a sessão.
//! Esta não é a voz ao vivo do chat (`rotas/voz.rs`), que só conversa.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::State;
use axum::Json;
use orion_core::ao_vivo::{self, medicao::Cronometro, permissoes, voz::ConfigVoz, Config, Recursos};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// Por que a sessão não pode abrir agora.
fn barrado(st: &Estado) -> Option<(u16, String)> {
    if st.modos.panico() {
        return Some((409, "modo pânico: o modo ao vivo fica desligado".into()));
    }
    if !st.settings.live_mode_enabled {
        return Some((409, "ligue o modo ao vivo em Configurações › Modo ao vivo".into()));
    }
    None
}

/// Qual agente atende o que a regra não entende. `auto` (padrão) escolhe o mais rápido que estiver
/// configurado: os modelos do Orion (gateway, camada rápida, sem processo nem MCP), depois o Claude Code e o
/// Codex pela assinatura. Com acesso total, pasta bloqueada não desliga o agente de assinatura: os pedidos
/// dele que tocam nela são recusados. Sem acesso total, pasta bloqueada desliga, porque esse agente lê
/// arquivos por conta própria, como no agente de código do chat.
fn agente_permitido(st: &Estado) -> Result<Option<String>, String> {
    let mut a = st.settings.live_mode_agent.trim().to_lowercase();
    if a.is_empty() {
        return Ok(None);
    }
    // o texto da tela não vai a provedor que treina com os dados: só conta o gateway com outro provedor
    let gateway = st.gateway.as_ref().is_some_and(|g| g.endpoint_snapshot().iter().any(|e| e.tier == orion_ai::gateway::CAMADA_LOCAL || !orion_ai::gateway::ChatGateway::TRAINING_PROVIDERS.contains(&e.provedor.as_str())));
    if a == "auto" {
        let instalado = |id: &str| orion_core::acp::agent(id).is_some_and(|s| orion_core::acp::Launch::find(s).is_ok());
        a = if gateway {
            "orion".into()
        } else if instalado("claude") {
            "claude".into()
        } else if instalado("codex") {
            "codex".into()
        } else {
            return Err("nenhum modelo configurado no Orion e nenhum agente (Claude Code ou Codex) instalado: valem os comandos simples".into());
        };
    }
    if a == "orion" {
        // modo offline: o gateway só chega aos modelos deste computador
        return if gateway { Ok(Some(a)) } else { Err("nenhum modelo do Orion pode receber o texto da tela (Google e Mistral podem treinar com os dados): configure outro em Modelos".into()) };
    }
    if !st.settings.live_mode_agent_full && !st.policy.path_guard.blocked_roots.is_empty() {
        return Err("há pastas bloqueadas: o agente do modo ao vivo fica desligado (os comandos simples valem)".into());
    }
    if st.settings.offline {
        return Err("modo offline: o agente sai para a nuvem e fica desligado".into());
    }
    Ok(Some(a))
}

fn config(st: &Estado) -> (Config, Option<String>) {
    let s = &st.settings;
    let (agente, aviso) = match agente_permitido(st) {
        Ok(a) => (a, None),
        Err(e) => (None, Some(e)),
    };
    let voz = s.live_mode_voice.then(|| ConfigVoz {
        whisper: modelo_stt(s),
        silero: modelo_vad(s),
        gpu: s.local_stt_gpu,
        microfone: s.wake_device.clone(),
        // F28 voz: Whisper (padrão) ou Parakeet, um só carregado por sessão
        motor: orion_core::ao_vivo::stt::Motor::de_texto(&s.live_mode_stt),
        parakeet: s.live_mode_parakeet_dir.clone(),
    });
    let cfg = Config {
        duracao: Duration::from_secs(u64::from(s.live_mode_minutes.clamp(1, ao_vivo::DURACAO_MAX_MIN)) * 60),
        programas: permissoes::lista_de_programas(&s.live_mode_programs),
        excluidos: orion_core::screen_memory::parse_lista(&s.screen_exclude_apps),
        agente,
        modelo: s.live_mode_model.trim().to_string(),
        voz,
        falar: s.live_mode_speak && crate::estado::speaker_ao_vivo(s, st.speaker.clone()).is_some(),
        parcial: s.live_mode_partial,
        dados: s.data_dir.clone(),
        exe: std::env::current_exe().ok(),
        cartoes: s.live_mode_confirm,
        exclusoes: s.live_mode_exclusions,
        agente_total: s.live_mode_agent_full,
        bloqueadas: st.policy.path_guard.blocked_roots.clone(),
        tela: ao_vivo::vigia_tela::Opcoes { cache: s.live_mode_frame_cache, vigia: s.live_mode_watch, retomar_sozinho: s.live_mode_auto_resume },
        // F28 olhos e ponteiro: só com o recurso ligado e o endereço conferido (loopback)
        olhos: s.live_mode_eyes.then(|| ao_vivo::olhos::ConfigOlhos::nova(&s.live_mode_eyes_url, &s.live_mode_eyes_api, &s.live_mode_eyes_model)).and_then(|r| r.map_err(|e| tracing::warn!("olhos locais desligados: {e}")).ok()),
        dexter: s.live_mode_pointer.then(|| ao_vivo::dexter::ConfigDexter::nova(&s.live_mode_pointer_url)).and_then(|r| r.map_err(|e| tracing::warn!("ponteiro Dexter desligado: {e}")).ok()),
    };
    (cfg, aviso)
}

#[cfg(windows)]
fn modelo_stt(s: &orion_core::config::Settings) -> Option<std::path::PathBuf> {
    s.local_stt_model.clone().or_else(|| crate::estado::discover_model(s, "stt"))
}
#[cfg(not(windows))]
fn modelo_stt(s: &orion_core::config::Settings) -> Option<std::path::PathBuf> {
    s.local_stt_model.clone()
}

/// O modelo do reconhecedor escolhido está no lugar (Whisper, ou a pasta do Parakeet com os três arquivos).
fn modelo_voz_pronto(s: &orion_core::config::Settings) -> bool {
    match orion_core::ao_vivo::stt::Motor::de_texto(&s.live_mode_stt) {
        orion_core::ao_vivo::stt::Motor::Whisper => modelo_stt(s).is_some(),
        orion_core::ao_vivo::stt::Motor::Parakeet => s.live_mode_parakeet_dir.as_deref().is_some_and(|d| orion_core::ao_vivo::parakeet::Arquivos::achar(d).is_ok()),
    }
}

#[cfg(windows)]
fn modelo_vad(s: &orion_core::config::Settings) -> Option<std::path::PathBuf> {
    crate::estado::discover_model(s, "vad")
}
#[cfg(not(windows))]
fn modelo_vad(_: &orion_core::config::Settings) -> Option<std::path::PathBuf> {
    None
}

fn recursos(st: &Estado) -> Recursos {
    let (ops, modos, escuta) = (st.ops.clone(), st.modos.clone(), st.escuta.clone());
    Recursos {
        policy: st.policy.clone(),
        auditar: Arc::new(move |v| {
            if let Err(e) = ops.audit_add(&v) {
                tracing::warn!("audit do modo ao vivo falhou: {e}");
            }
        }),
        speaker: crate::estado::speaker_ao_vivo(&st.settings, st.speaker.clone()),
        panico: Arc::new(move || modos.panico()),
        suspender_escuta: Arc::new(move |on| {
            if let Some(w) = &escuta {
                w.set_suspended(on);
            }
        }),
        gateway: st.gateway.clone(),
        notificar: Arc::new(|t, m| {
            let (t, m) = (t.to_string(), m.to_string());
            std::thread::spawn(move || {
                let _ = orion_core::tools::system_tools::notificar(&t, &m, true, Duration::from_secs(10));
            });
        }),
    }
}

/// O que as Configurações mostram com a sessão fechada.
fn resumo_config(st: &Estado) -> Value {
    let s = &st.settings;
    json!({
        "ligado": s.live_mode_enabled,
        "minutos": s.live_mode_minutes,
        "programas": permissoes::lista_de_programas(&s.live_mode_programs),
        "agente": s.live_mode_agent,
        "acesso_total": !s.live_mode_confirm && !s.live_mode_exclusions && s.live_mode_agent_full,
        "agente_aviso": agente_permitido(st).err(),
        "voz": s.live_mode_voice,
        "modelo_voz": modelo_voz_pronto(s),
        // F28 voz: reconhecedor escolhido e se a voz local do Piper está pronta
        "stt": s.live_mode_stt,
        "piper": s.live_mode_tts == "piper" && crate::estado::piper_speaker(s).is_some(),
        "atalho": orion_client::keys::effective("g_aovivo"),
    })
}

pub async fn estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let mut v = ao_vivo::global().json();
    v["config"] = resumo_config(&st);
    Json(v)
}

pub async fn ligar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    abrir(&st).map(Json)
}

fn abrir(st: &Estado) -> ApiResult<Value> {
    if let Some((c, why)) = barrado(st) {
        return erro(c, why);
    }
    if st.ops.audit_add(&json!({"tool": "ao_vivo", "action": "request_start"})).is_err() {
        return erro(503, "audit indisponível: o modo ao vivo não abriu");
    }
    let (cfg, aviso) = config(st);
    // F28 laço do agente: gravação dos tempos (só números), desligada por padrão
    ao_vivo::medicao::definir_registro(st.settings.live_mode_bench_log.then(|| st.settings.data_dir.clone()));
    let rt = tokio::runtime::Handle::current();
    let s = ao_vivo::global().ligar(cfg, recursos(st), &rt).map_err(|e| ApiError::new(409, e))?;
    let mut v = s.json();
    v["aviso"] = json!(aviso);
    Ok(v)
}

/// Bancada de tempos (F28): n, p50 e p95 de cada etapa por caminho (regra ou agente) e os tempos de dentro do
/// agente com os modelos do Orion, da sessão aberta ou da última. Só números.
pub async fn bancada(_: Admin) -> Json<Value> {
    Json(ao_vivo::global().bancada())
}

pub async fn encerrar(_: Admin) -> Json<Value> {
    let fechou = ao_vivo::global().encerrar("você encerrou");
    Json(json!({"ok": true, "fechou": fechou}))
}

/// Atalho, ilha e bandeja: abre se está fechado, encerra se está aberto.
pub async fn alternar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    if ao_vivo::global().atual().is_some() {
        ao_vivo::global().encerrar("você encerrou pelo atalho");
        return Ok(Json(json!({"ativa": false})));
    }
    abrir(&st).map(Json)
}

pub async fn pausar(_: Admin) -> ApiResult<Json<Value>> {
    let s = ao_vivo::global().atual().ok_or_else(|| ApiError::new(409, "o modo ao vivo está fechado"))?;
    s.puxar(ao_vivo::freio::Motivo::Botao);
    Ok(Json(s.json()))
}

pub async fn retomar(_: Admin) -> ApiResult<Json<Value>> {
    let s = ao_vivo::global().atual().ok_or_else(|| ApiError::new(409, "o modo ao vivo está fechado"))?;
    s.retomar();
    Ok(Json(s.json()))
}

#[derive(Deserialize)]
pub struct Pedido {
    texto: String,
}

/// Pedido por texto, na mesma sessão da voz.
pub async fn pedido(_: Admin, Json(p): Json<Pedido>) -> ApiResult<Json<Value>> {
    let s = ao_vivo::global().atual().ok_or_else(|| ApiError::new(409, "o modo ao vivo está fechado"))?;
    let texto = p.texto.trim().to_string();
    if texto.is_empty() || texto.chars().count() > 2000 || texto.contains('\0') {
        return erro(422, "pedido vazio ou longo demais");
    }
    let resposta = s.pedido(texto, Cronometro::novo("texto")).await;
    let mut v = s.json();
    v["resposta"] = json!(resposta);
    Ok(Json(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn state(dir: &std::path::Path) -> Estado {
        let mut s = orion_core::config::Settings::load().unwrap();
        s.data_dir = dir.join("dados");
        s.vault_dir = None;
        s.blocked_roots.clear();
        s.jobs_enabled = false;
        s.gateway_url.clear();
        s.gateway_model.clear();
        s.provedores.clear();
        s.telegram_token.clear();
        crate::estado::montar(s).await.unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn comeca_desligado_e_o_panico_barra() {
        let dir = tempfile::tempdir().unwrap();
        let st = state(dir.path()).await;
        assert!(!st.settings.live_mode_enabled, "opt-in: começa desligado");
        assert!(barrado(&st).is_some_and(|(_, w)| w.contains("Configurações")));
        st.modos.entrar_panico("teste").unwrap();
        assert!(barrado(&st).is_some_and(|(_, w)| w.contains("pânico")));
    }
}
