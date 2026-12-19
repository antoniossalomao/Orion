//! Avisos de Configurações › Geral: notificação do sistema e som por evento (colunas Windows e Som) e os
//! grupos que vão ao Telegram (coluna Telegram, `telegram_events` das preferências de recursos).
//!
//! As escolhas de notificação e som ficam em `janela-config.json`; quem as usa é o vigia daqui, que lê o
//! núcleo a cada poucos segundos. A notificação do sistema só aparece com a janela fechada (Orion na
//! bandeja); o som toca com a janela aberta ou fechada. Não perturbe cala os dois.
use crate::janela::{s, Janela};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// Coluna Telegram → tipos de aviso do núcleo (`ops.notify`) que o grupo leva.
const GRUPOS_TELEGRAM: &[(&str, &[&str])] = &[
    ("tg.0", &["lembrete", "agendamento"]),
    ("tg.2", &["rotina"]),
    ("tg.3", &["tarefa_bg", "maestro"]),
    ("tg.4", &["cota", "conta", "briefing", "resumo_diario"]),
];

/// Intervalo entre leituras do vigia.
const INTERVALO: Duration = Duration::from_secs(4);

pub fn e_telegram(key: &str) -> bool {
    GRUPOS_TELEGRAM.iter().any(|(k, _)| *k == key)
}

/// Entradas de `telegram_events`: só estes tipos (`tipo`) e todos menos estes (`-tipo`). Vazio = todos.
fn entradas(eventos: &str) -> Vec<String> {
    eventos.split(',').map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect()
}

/// Algum tipo do grupo chega ao Telegram com este filtro (a mesma regra de `pending_notifications_of`).
fn grupo_ligado(itens: &[String], tipos: &[&str]) -> bool {
    let so: Vec<&str> = itens.iter().filter(|e| !e.starts_with('-')).map(String::as_str).collect();
    let fora: Vec<&str> = itens.iter().filter_map(|e| e.strip_prefix('-')).collect();
    tipos.iter().any(|t| (so.is_empty() || so.contains(t)) && !fora.contains(t))
}

/// Valores da coluna Telegram a partir das preferências salvas.
pub fn valores_telegram(saved: &Value, v: &mut Map<String, Value>) {
    let itens = entradas(s(saved, "telegram_events"));
    for (key, tipos) in GRUPOS_TELEGRAM {
        v.insert((*key).into(), Value::Bool(grupo_ligado(&itens, tipos)));
    }
}

/// Novo `telegram_events` com o grupo `key` ligado ou desligado. Entradas que não são de nenhum grupo
/// ficam como estão; com lista do tipo "só estes", o grupo entra ou sai da lista, senão vira exclusão.
pub fn eventos_telegram(atual: &str, key: &str, on: bool) -> Option<String> {
    GRUPOS_TELEGRAM.iter().find(|(k, _)| *k == key)?;
    let itens = entradas(atual);
    let dos_grupos: HashSet<&str> = GRUPOS_TELEGRAM.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    let positiva = itens.iter().any(|e| !e.starts_with('-'));
    let mut novo: Vec<String> = itens.iter().filter(|e| !dos_grupos.contains(e.trim_start_matches('-'))).cloned().collect();
    for (k, tipos) in GRUPOS_TELEGRAM {
        let ligado = if *k == key { on } else { grupo_ligado(&itens, tipos) };
        match (positiva, ligado) {
            (true, true) => novo.extend(tipos.iter().map(|t| (*t).to_string())),
            (false, false) => novo.extend(tipos.iter().map(|t| format!("-{t}"))),
            _ => {}
        }
    }
    Some(novo.join(","))
}

/// Eventos da matriz que o vigia percebe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evento {
    Aprovacao,
    Resposta,
    Rotina,
    Tarefa,
}

impl Evento {
    /// Chaves das colunas Windows e Som em Configurações › Geral › Avisos.
    fn chaves(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            Evento::Aprovacao => (Some("notif.0"), Some("sound.0")),
            Evento::Resposta => (Some("notif.3"), Some("sound.1")),
            Evento::Rotina => (Some("notif.1"), Some("sound.2")),
            Evento::Tarefa => (Some("notif.2"), None),
        }
    }

    fn titulo(self) -> &'static str {
        match self {
            Evento::Aprovacao => "Orion: aprovação pendente",
            Evento::Resposta => "Orion: resposta pronta",
            Evento::Rotina => "Orion: rotina concluída",
            Evento::Tarefa => "Orion: tarefa em segundo plano",
        }
    }

    fn do_tipo(tipo: &str) -> Option<Self> {
        match tipo {
            "rotina" => Some(Evento::Rotina),
            "tarefa_bg" | "maestro" => Some(Evento::Tarefa),
            _ => None,
        }
    }
}

/// Texto numa linha só e curto, para caber na notificação.
fn curto(t: &str) -> String {
    let linha = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if linha.chars().count() > 180 {
        linha.chars().take(180).collect::<String>() + "…"
    } else {
        linha
    }
}

/// Toca o som e mostra a notificação do evento, conforme a matriz e o não perturbe.
pub async fn disparar(j: &Janela, ev: Evento, texto: &str) {
    if j.api.get("/modo").await.ok().is_some_and(|m| m["nao_perturbe"].as_bool().unwrap_or(false)) {
        return;
    }
    // F18.05: você saiu da mesa; o aviso espera na caixa de atividade e a volta diz quantos foram
    if orion_core::desk_presence::holding() {
        orion_core::desk_presence::hold_one();
        return;
    }
    let cfg = j.cfg_ler();
    let ligado = |k: Option<&str>| k.is_some_and(|k| cfg.get(k).and_then(Value::as_bool).unwrap_or(true));
    let (notif, som) = ev.chaves();
    if ligado(som) {
        tocar(ev);
    }
    if ligado(notif) && !j.aberta() {
        let (titulo, texto) = (ev.titulo().to_string(), curto(texto));
        tokio::task::spawn_blocking(move || {
            if let Err(e) = orion_core::tools::system_tools::notificar(&titulo, &texto, false, Duration::from_secs(15)) {
                tracing::warn!("aviso do sistema não mostrado: {e}");
            }
        });
    }
}

fn tocar(ev: Evento) {
    #[cfg(windows)]
    {
        use orion_platform::som::{tocar, Som};
        tocar(match ev {
            Evento::Aprovacao => Som::Atencao,
            Evento::Resposta => Som::Pronto,
            Evento::Rotina | Evento::Tarefa => Som::Concluido,
        });
    }
    #[cfg(not(windows))]
    let _ = ev;
}

/// O que o vigia já viu: aprovações pendentes e o último aviso. A primeira leitura só marca o ponto de
/// partida, para não repetir o que já estava lá quando o Orion abriu.
#[derive(Default)]
struct Vigia {
    aprovacoes: Option<HashSet<String>>,
    ultimo: Option<i64>,
}

impl Vigia {
    fn novos(&mut self, aprovacoes: Option<&Value>, atividade: Option<&Value>) -> Vec<(Evento, String)> {
        let mut out = vec![];
        if let Some(lista) = aprovacoes.and_then(Value::as_array) {
            let agora: HashSet<String> = lista.iter().map(|a| s(a, "id").to_string()).filter(|id| !id.is_empty()).collect();
            if let Some(antes) = &self.aprovacoes {
                for a in lista.iter().filter(|a| !antes.contains(s(a, "id")) && !s(a, "id").is_empty()) {
                    let motivo = Some(s(a, "reason")).filter(|r| !r.is_empty()).unwrap_or(s(a, "tool"));
                    out.push((Evento::Aprovacao, format!("Pedido esperando sua decisão: {motivo}")));
                }
            }
            self.aprovacoes = Some(agora);
        }
        if let Some(avisos) = atividade.and_then(|a| a["avisos"].as_array()) {
            let maior = avisos.iter().filter_map(|n| n["id"].as_i64()).max();
            if let Some(ultimo) = self.ultimo {
                let mut novos: Vec<&Value> = avisos.iter().filter(|n| n["id"].as_i64().is_some_and(|id| id > ultimo)).collect();
                novos.sort_by_key(|n| n["id"].as_i64());
                for n in novos {
                    if let Some(ev) = Evento::do_tipo(s(n, "tipo")) {
                        out.push((ev, s(n, "texto").to_string()));
                    }
                }
            }
            if let Some(m) = maior {
                self.ultimo = Some(self.ultimo.map_or(m, |u| u.max(m)));
            } else if self.ultimo.is_none() {
                self.ultimo = Some(0);
            }
        }
        out
    }
}

/// Liga o vigia dos avisos enquanto o Orion estiver aberto (janela ou bandeja).
pub fn iniciar(j: Arc<Janela>, rt: &tokio::runtime::Handle) {
    rt.spawn(async move {
        let mut vigia = Vigia::default();
        loop {
            tokio::time::sleep(INTERVALO).await;
            if !j.logado() {
                vigia = Vigia::default();
                continue;
            }
            let aprovacoes = j.api.get("/approvals").await.ok();
            let atividade = j.api.get("/atividade").await.ok();
            for (ev, texto) in vigia.novos(aprovacoes.as_ref(), atividade.as_ref()) {
                disparar(&j, ev, &texto).await;
            }
        }
    });
}

/// Presença na mesa (F18.05; REGRAS.md: presença só pausa e retoma, cumprimenta; nunca envia nada para
/// fora): quando você sai, a janela principal se esconde; na volta, ela reaparece com a saudação. Com a
/// janela fechada (Orion na bandeja), a saudação vira notificação do sistema, calada pelo não perturbe.
pub fn iniciar_presenca(j: Arc<Janela>, rt: &tokio::runtime::Handle) {
    use orion_core::desk_presence::{greeting, subscribe, DeskEvent};
    let rx = subscribe();
    let rt = rt.clone();
    let r = std::thread::Builder::new().name("orion-presenca-janela".into()).spawn(move || {
        for ev in rx {
            match ev {
                DeskEvent::Left => j.avisar(serde_json::json!({"ev": "presenca", "estado": "ausente"})),
                DeskEvent::Back { held, .. } => {
                    let texto = greeting(&crate::estado::nome_atual(&j.dados), held, orion_client::i18n::english());
                    if j.aberta() {
                        j.avisar(serde_json::json!({"ev": "presenca", "estado": "presente", "texto": texto}));
                        continue;
                    }
                    let calado = rt.block_on(j.api.get("/modo")).ok().is_some_and(|m| m["nao_perturbe"].as_bool().unwrap_or(false));
                    if !calado {
                        if let Err(e) = orion_core::tools::system_tools::notificar("Orion", &texto, false, Duration::from_secs(10)) {
                            tracing::warn!("saudação da presença não mostrada: {e}");
                        }
                    }
                }
            }
        }
    });
    if let Err(e) = r {
        tracing::warn!("presença na mesa sem janela: {e}");
    }
}
