//! Avisos de Configurações › Geral: notificação do sistema e som por evento (colunas Windows e Som) e os
//! grupos que vão ao Telegram (coluna Telegram, `telegram_events` das preferências de recursos).
//!
//! As escolhas de notificação e som ficam em `janela-config.json`; quem as usa é o vigia daqui, que lê o
//! núcleo a cada poucos segundos. A notificação do sistema só aparece com a janela fechada (Orion na
//! bandeja); o som toca com a janela aberta ou fechada. Não perturbe cala os dois.
//!
//! No Windows, a notificação de aprovação traz Aprovar e Negar. O botão vale como o da janela: só com a sessão
//! aberta e a tela desbloqueada, para aquele pedido, uma vez e dentro do prazo dele
//! (REGRAS.md: confirmação fora de banda (canal autenticado)). Aprovar só aparece quando o pedido inteiro cabe
//! na notificação; senão ficam Negar e Ver no Orion (REGRAS.md: só se aprova o que se vê inteiro).
use crate::janela::{s, Janela};
use crate::segundo_plano::Despacho;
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
    if soar(j, ev).await {
        notificar(ev.titulo().to_string(), curto(texto));
    }
}

/// Toca o som do evento e diz se a notificação dele deve aparecer agora.
async fn soar(j: &Janela, ev: Evento) -> bool {
    if j.api.get("/modo").await.ok().is_some_and(|m| m["nao_perturbe"].as_bool().unwrap_or(false)) {
        return false;
    }
    // F18.05: você saiu da mesa; o aviso espera na caixa de atividade e a volta diz quantos foram
    if orion_core::desk_presence::holding() {
        orion_core::desk_presence::hold_one();
        return false;
    }
    let cfg = j.cfg_ler();
    let ligado = |k: Option<&str>| k.is_some_and(|k| cfg.get(k).and_then(Value::as_bool).unwrap_or(true));
    let (notif, som) = ev.chaves();
    if ligado(som) {
        tocar(ev);
    }
    ligado(notif) && !j.aberta()
}

/// Notificação simples, sem botões.
fn notificar(titulo: String, texto: String) {
    tokio::task::spawn_blocking(move || {
        if let Err(e) = orion_core::tools::system_tools::notificar(&titulo, &texto, false, Duration::from_secs(15)) {
            tracing::warn!("aviso do sistema não mostrado: {e}");
        }
    });
}

/// Largura útil de uma linha da notificação, em meias letras, com folga (fonte normal do Windows).
const LINHA: usize = 76;
/// Linhas do corpo da notificação.
const LINHAS: usize = 3;
/// Nome de ferramenta que cabe no título.
const NOME_MAX: usize = 40;

/// O texto cabe inteiro no corpo da notificação e é o que parece: sem quebra, caractere invisível ou de
/// inversão de texto, nem espaços que a tela juntaria. `escala` é o tamanho do texto do Windows, em %.
fn cabe(texto: &str, escala: u32) -> bool {
    let engana = |c: char| {
        c.is_control()
            || (c.is_whitespace() && c != ' ')
            || matches!(c, '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{2800}' | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}' | '\u{E0000}'..='\u{E0FFF}')
    };
    if texto.contains("  ") || texto.starts_with(' ') || texto.ends_with(' ') || texto.chars().any(engana) {
        return false;
    }
    let largura = |c: char| match c {
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '—' | '…' => 4,
        '\u{1100}'.. => 5,
        c if c.is_uppercase() || !c.is_ascii() => 3,
        _ => 2,
    };
    let max = LINHA * 100 / escala.max(100) as usize;
    let (mut linhas, mut x) = (1, 0);
    for palavra in texto.split(' ') {
        let w: usize = palavra.chars().map(largura).sum();
        if x > 0 && x + 2 + w > max {
            linhas += 1;
            x = 0;
        } else if x > 0 {
            x += 2;
        }
        // palavra maior que a linha (caminho, endereço) quebra no meio
        for c in palavra.chars() {
            let c = largura(c);
            if x + c > max {
                linhas += 1;
                x = 0;
            }
            x += c;
        }
    }
    linhas <= LINHAS
}

/// O que a notificação de um pedido mostra e se dá para aprovar por ela.
#[derive(Debug, PartialEq, Eq)]
struct Cartao {
    titulo: String,
    corpo: String,
    nota: String,
    aprova: bool,
}

/// Cartão de um item de `/approvals`. Com a tela bloqueada não mostra o conteúdo do pedido.
fn cartao(a: &Value, bloqueada: bool, escala: u32, en: bool) -> Cartao {
    let t = |pt: &str, english: &str| if en { english.to_string() } else { pt.to_string() };
    let (tool, motivo) = (s(a, "tool"), curto(s(a, "reason")));
    if bloqueada {
        return Cartao { titulo: t("Orion: aprovação pendente", "Orion: approval pending"), corpo: t("Desbloqueie a tela e decida no Orion.", "Unlock the screen and decide in Orion."), nota: String::new(), aprova: false };
    }
    let titulo = if en { format!("Approve {tool}?") } else { format!("Aprovar {tool}?") };
    let partes: Option<Vec<(String, String)>> = a["args"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect());
    let inteiro = partes.as_ref().is_some_and(|p| {
        // valor escondido, separador dentro do valor ou relatório de revisão: só na janela
        !p.iter().any(|(k, v)| k.contains('·') || v.contains('·') || v.contains("***") || v.is_empty())
    }) && a["args_truncated"] == Value::Bool(false)
        && a["review"].is_null()
        && tool.is_ascii()
        && !tool.is_empty()
        && tool.len() <= NOME_MAX;
    let corpo = match partes {
        Some(p) if p.is_empty() => t("Sem argumentos.", "No arguments."),
        Some(p) => p.into_iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join(" · "),
        None => String::new(),
    };
    if inteiro && cabe(&corpo, escala) {
        return Cartao { titulo, corpo, nota: motivo, aprova: true };
    }
    Cartao { titulo: curto(&titulo), corpo: curto(&corpo), nota: t("Não cabe aqui inteiro: para aprovar, veja no Orion.", "Too long to show here: to approve, open Orion."), aprova: false }
}

/// Notificação de um pedido novo, com botões. Sem ela (fora do Windows ou com erro), a simples.
fn notificar_pedido(j: &Arc<Janela>, desp: &Arc<Despacho>, a: Value) {
    let (j, desp, rt) = (j.clone(), desp.clone(), tokio::runtime::Handle::current());
    tokio::task::spawn_blocking(move || {
        use orion_platform::toast;
        let en = orion_client::i18n::english();
        let c = cartao(&a, orion_platform::session_locked(), toast::text_scale(), en);
        let t = |pt, english| if en { english } else { pt };
        let (aprovar, negar, ver) = ((t("Aprovar", "Approve"), "aprovar"), (t("Negar", "Deny"), "negar"), (t("Ver no Orion", "Open in Orion"), "abrir"));
        let botoes = if c.aprova { vec![aprovar, negar, ver] } else { vec![negar, ver] };
        let id = s(&a, "id").to_string();
        let aviso = toast::Toast { tag: &id, title: &c.titulo, body: &c.corpo, note: &c.nota, buttons: &botoes, click: "abrir", expires_at: a["expires_at"].as_f64().unwrap_or(0.0) };
        let (pedido, aprova) = (id.clone(), c.aprova);
        let r = toast::show(&aviso, move |acao| {
            let (j, desp, id) = (j.clone(), desp.clone(), pedido.clone());
            rt.spawn(async move { decidir(&j, &desp, &id, &acao, aprova).await });
        });
        if let Err(e) = r {
            tracing::debug!("notificação com botões indisponível: {e}");
            let motivo = Some(s(&a, "reason")).filter(|r| !r.is_empty()).unwrap_or(s(&a, "tool"));
            let texto = curto(&format!("Pedido esperando sua decisão: {motivo}"));
            if let Err(e) = orion_core::tools::system_tools::notificar(Evento::Aprovacao.titulo(), &texto, false, Duration::from_secs(15)) {
                tracing::warn!("aviso do sistema não mostrado: {e}");
            }
        }
    });
}

/// Clique na notificação de um pedido. `aprova`: ela mostrou o pedido inteiro e tinha o botão Aprovar.
pub(crate) async fn decidir(j: &Janela, desp: &Despacho, id: &str, acao: &str, aprova: bool) {
    let permitir = match acao {
        "aprovar" if aprova => true,
        "negar" => false,
        _ => return desp.avisar("aprovacoes"),
    };
    let en = orion_client::i18n::english();
    let t = |pt: &str, english: &str| if en { english.to_string() } else { pt.to_string() };
    // a sessão pode ter fechado, ou a tela bloqueado, com a notificação ainda lá
    if !j.logado() || orion_platform::session_locked() {
        return notificar(t("Orion: nada foi decidido", "Orion: nothing was decided"), t("Entre no Orion com a tela desbloqueada para decidir.", "Sign in to Orion with the screen unlocked to decide."));
    }
    match j.aprovar_por(id, permitir, "", "notificacao").await {
        Ok(r) if permitir => {
            // outro pedido na sequência vira notificação própria, pelo vigia
            if let Some(texto) = Some(s(&r, "text")).filter(|x| !x.is_empty()) {
                disparar(j, Evento::Resposta, texto).await;
            }
        }
        Ok(_) => {}
        Err(e) => {
            tracing::warn!("decisão pela notificação recusada: {e}");
            notificar(t("Orion: nada foi decidido", "Orion: nothing was decided"), t("O pedido venceu ou já tinha sido decidido.", "The request expired or was already decided."));
        }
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

/// Novidade que o vigia percebeu: um pedido de `/approvals` ou um aviso da atividade.
#[derive(Debug, PartialEq)]
enum Novo {
    Pedido(Value),
    Aviso(Evento, String),
}

/// O que o vigia já viu: aprovações pendentes e o último aviso. A primeira leitura só marca o ponto de
/// partida, para não repetir o que já estava lá quando o Orion abriu.
#[derive(Default)]
struct Vigia {
    aprovacoes: Option<HashSet<String>>,
    ultimo: Option<i64>,
}

impl Vigia {
    fn novos(&mut self, aprovacoes: Option<&Value>, atividade: Option<&Value>) -> Vec<Novo> {
        let mut out = vec![];
        if let Some(lista) = aprovacoes.and_then(Value::as_array) {
            let agora: HashSet<String> = lista.iter().map(|a| s(a, "id").to_string()).filter(|id| !id.is_empty()).collect();
            if let Some(antes) = &self.aprovacoes {
                for a in lista.iter().filter(|a| !antes.contains(s(a, "id")) && !s(a, "id").is_empty()) {
                    out.push(Novo::Pedido(a.clone()));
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
                        out.push(Novo::Aviso(ev, s(n, "texto").to_string()));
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
pub fn iniciar(j: Arc<Janela>, rt: &tokio::runtime::Handle, desp: Arc<Despacho>) {
    #[cfg(windows)]
    {
        let dados = j.dados.clone();
        rt.spawn_blocking(move || {
            let icone = dados.join("orion.ico");
            let ok = icone.exists() || std::fs::write(&icone, include_bytes!("../../../../assets/orion.ico")).is_ok();
            if let Err(e) = orion_platform::toast::register(ok.then_some(icone.as_path())) {
                tracing::warn!("notificação com botões não registrada: {e}");
            }
        });
    }
    rt.spawn(async move {
        let mut vigia = Vigia::default();
        loop {
            tokio::time::sleep(INTERVALO).await;
            if !j.logado() {
                vigia = Vigia::default();
                orion_platform::toast::keep_only(&HashSet::new());
                continue;
            }
            let aprovacoes = j.api.get("/approvals").await.ok();
            let atividade = j.api.get("/atividade").await.ok();
            let novos = vigia.novos(aprovacoes.as_ref(), atividade.as_ref());
            // decidido na janela ou no Telegram, ou vencido: a notificação sai
            if let (Some(_), Some(ids)) = (&aprovacoes, &vigia.aprovacoes) {
                orion_platform::toast::keep_only(ids);
            }
            for n in novos {
                match n {
                    Novo::Pedido(a) => {
                        if soar(&j, Evento::Aprovacao).await {
                            notificar_pedido(&j, &desp, a);
                        }
                    }
                    Novo::Aviso(ev, texto) => disparar(&j, ev, &texto).await,
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pedido(args: Value) -> Value {
        json!({"id":"abc","tool":"abrir_app","reason":"abre um programa","args":args,"args_truncated":false,"review":null,"expires_at":0.0})
    }

    #[test]
    fn aprovar_so_aparece_com_o_pedido_inteiro() {
        let ok = cartao(&pedido(json!({"nome":"notepad"})), false, 100, false);
        assert_eq!(ok, Cartao { titulo: "Aprovar abrir_app?".into(), corpo: "nome: notepad".into(), nota: "abre um programa".into(), aprova: true });
        assert!(cartao(&pedido(json!({})), false, 100, false).aprova);
        let nega = |a: Value| assert!(!cartao(&a, false, 100, false).aprova, "{a}");
        nega(pedido(json!({"cmd":"a".repeat(150)})));
        nega(pedido(json!({"cmd":"dir\ndel x"})));
        nega(pedido(json!({"cmd":"dir\u{202E}x"})));
        nega(pedido(json!({"cmd":format!("dir{}del", " ".repeat(20))})));
        nega(pedido(json!({"cmd":"x · modo: a"})));
        nega(pedido(json!({"senha":"***"})));
        let mut cortado = pedido(json!({"nome":"x"}));
        cortado["args_truncated"] = json!(true);
        nega(cortado);
        let mut revisado = pedido(json!({"nome":"x"}));
        revisado["review"] = json!({"resumo":"chave de API"});
        nega(revisado);
        let mut longo = pedido(json!({"nome":"x"}));
        longo["tool"] = json!("t".repeat(60));
        nega(longo);
    }

    #[test]
    fn tela_bloqueada_nao_mostra_o_conteudo_nem_aprova() {
        let c = cartao(&pedido(json!({"nome":"notepad"})), true, 100, false);
        assert!(!c.aprova && !format!("{c:?}").contains("notepad"));
    }

    #[test]
    fn largura_conta_quebra_de_palavra_e_tamanho_do_texto() {
        assert!(cabe(&"a".repeat(114), 100));
        assert!(!cabe(&"a".repeat(115), 100));
        assert!(!cabe(&"W".repeat(100), 100));
        // quatro palavras de 30: cada uma ocupa a sua linha
        assert!(!cabe(&vec!["a".repeat(30); 4].join(" "), 100));
        assert!(cabe(&"a".repeat(60), 150));
        assert!(!cabe(&"a".repeat(114), 150));
    }

    #[test]
    fn vigia_avisa_cada_pedido_uma_vez() {
        let mut v = Vigia::default();
        let (a, b) = (pedido(json!({"nome":"x"})), json!({"id":"def","tool":"t"}));
        assert!(v.novos(Some(&json!([a])), None).is_empty(), "o que já estava lá não repete");
        assert_eq!(v.novos(Some(&json!([a, b])), None), vec![Novo::Pedido(b.clone())]);
        assert!(v.novos(Some(&json!([a, b])), None).is_empty());
    }
}
