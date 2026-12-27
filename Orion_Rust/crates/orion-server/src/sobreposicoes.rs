//! Barra de voz flutuante (F15.07) e legendas sobre a tela (F15.08), cada uma num processo filho do
//! `orion.exe` (interface em `orion_island::overlay`). Quem decide quando cada uma aparece é este laço:
//!
//! - a barra de voz abre com o ditado, a voz ao vivo ou um turno pela palavra "Orion" (o que já usa o
//!   microfone) e some quando a voz para. Enquanto ouve, manda o nível do microfone em 8 faixas (só
//!   números, ~20 vezes por segundo); enquanto o Orion fala, o nível da fala. Liga e desliga em
//!   Configurações › Voz e câmera (`voice_hud`, ligada por padrão: não liga microfone nenhum);
//! - as legendas mostram as falas da legenda ao vivo dos últimos segundos, com a legenda ligada
//!   (`subtitles`, opt-in) e "Na tela" (`subtitle_overlay`). Somem com a barra de voz na tela.
//!
//! - o modo ao vivo (F28.10): com a ilha aberta, o estado vai para ela (F28.14); sem ilha, a bolinha no topo enquanto a sessão está aberta e a camada das marcas (círculo, seta e
//!   legenda) sobre a tela; a pílula devolve Pausar, Continuar, Encerrar, Aprovar e Negar, que viram as rotas
//!   `/ao-vivo/*` e `/approvals/:id/decide` (aprovar é só por botão, num canal do próprio Orion).
//!
//! Nada aqui grava ou envia: os filhos só recebem texto e números (REGRAS.md: voz por clique é canal do
//! agente; aprovar nunca é por voz; a legenda escuta o áudio só com a opção ligada e não grava nem envia nada).
use crate::janela::Janela;
use orion_island::overlay::{self, CHILD_ENV};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Linhas da legenda mais velhas que isto saem da tela.
const LEGENDA_MAX_S: f64 = 8.0;

/// Processo filho de uma das janelas; morre com o principal.
struct Filho {
    child: Child,
    entrada: ChildStdin,
}

impl Filho {
    fn abrir(tipo: &str, english: bool, ao_pedir: impl Fn(&Value) + Send + 'static) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let mut child = Command::new(exe).env(CHILD_ENV, tipo).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut entrada = child.stdin.take()?;
        let saida = child.stdout.take()?;
        writeln!(entrada, "{}", json!({"init":{"kind":tipo,"english":english}})).ok()?;
        entrada.flush().ok()?;
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(saida).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    ao_pedir(&v);
                }
            }
        });
        Some(Self { child, entrada })
    }

    /// Manda uma linha; `false` se o filho fechou (a janela é aberta de novo quando precisar).
    fn mandar(&mut self, v: &Value) -> bool {
        writeln!(self.entrada, "{v}").and_then(|()| self.entrada.flush()).is_ok()
    }
}

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Mantém o laço vivo; ao sair da janela principal, as duas janelas fecham.
pub struct Sobreposicoes {
    parar: Arc<AtomicBool>,
}

impl Drop for Sobreposicoes {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
        orion_voice::level::want_mic_level(false);
    }
}

/// O que as Configurações dizem destas janelas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Prefs {
    barra: bool,
    legenda: bool,
}

fn prefs(saved: &Value) -> Prefs {
    let b = |k: &str, padrao: bool| saved[k].as_bool().unwrap_or(padrao);
    Prefs { barra: b("voice_hud", true), legenda: b("subtitles", false) && b("subtitle_overlay", true) }
}

/// Estado da voz para a barra: o do microfone por clique (ditado e voz ao vivo) ou, sem ele, o do turno
/// pela palavra "Orion". O segundo valor diz se o botão de parar vale (só para o microfone por clique).
fn estado_voz(audio: &Value, turno_palavra: &str) -> (String, bool) {
    let s = audio["status"].as_str().unwrap_or("");
    if overlay::voice_active(s) {
        (s.to_string(), true)
    } else {
        (turno_palavra.to_string(), false)
    }
}

/// Últimas duas falas da legenda com menos de [`LEGENDA_MAX_S`] segundos, da mais antiga para a mais nova.
fn linhas_recentes(estado: &Value, agora: f64) -> Vec<String> {
    let linhas = estado["linhas"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let recentes: Vec<String> = linhas
        .iter()
        .filter(|l| l["ts"].as_f64().is_some_and(|ts| agora - ts <= LEGENDA_MAX_S))
        .filter_map(|l| l["texto"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from))
        .collect();
    let corte = recentes.len().saturating_sub(2);
    recentes[corte..].to_vec()
}

fn agora_s() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Faixas arredondadas para a linha JSON ficar curta.
fn faixas_json(b: &[f32; 8]) -> Value {
    json!(b.iter().map(|x| (x * 1000.0).round() / 1000.0).collect::<Vec<_>>())
}

/// Id de aprovação que a pílula pode mandar de volta (o mesmo formato de `token_urlsafe`).
fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Pedidos da pílula do modo ao vivo (e da ilha). Aprovar e negar vão pela mesma rota dos cartões, pelo canal
/// `ao_vivo`; o pedido escrito vai pela rota do pedido por texto.
pub(crate) async fn pedido_da_pilula(janela: &Janela, v: &Value) {
    let r = match v["op"].as_str().unwrap_or("") {
        "pausar" => janela.api.post("/ao-vivo/pausar", json!({})).await,
        "retomar" => janela.api.post("/ao-vivo/retomar", json!({})).await,
        "encerrar" => janela.api.post("/ao-vivo/encerrar", json!({})).await,
        // F28.14: pedido escrito na ilha ou na bolinha, na mesma sessão da voz
        "pedido" => {
            let texto = v["arg"]["texto"].as_str().unwrap_or("").trim();
            if texto.is_empty() || texto.chars().count() > 2000 {
                return;
            }
            janela.api.post("/ao-vivo/pedido", json!({"texto": texto})).await
        }
        op @ ("aprovar" | "negar") => {
            let id = v["arg"]["id"].as_str().unwrap_or("");
            if !id_valido(id) {
                return;
            }
            janela.api.post(&format!("/approvals/{id}/decide"), json!({"approved": op == "aprovar", "channel": "ao_vivo"})).await
        }
        _ => return,
    };
    if let Err(e) = r {
        tracing::warn!("pedido da pílula do modo ao vivo falhou: {e}");
    }
}

/// Liga o laço. Fora do Windows (como a ilha) ou com `ORION_SOBREPOSICOES=0`, devolve `None`.
pub fn abrir(rt: tokio::runtime::Handle, janela: Arc<Janela>, english: bool) -> Option<Sobreposicoes> {
    if !cfg!(windows) || std::env::var("ORION_SOBREPOSICOES").is_ok_and(|v| v == "0") {
        return None;
    }
    // nível da fala do Orion para a onda; o áudio continua só no quadro atual
    orion_voice::level::on_level(orion_voice::level::store_output);
    let parar = Arc::new(AtomicBool::new(false));
    let fim = parar.clone();
    let rt2 = rt.clone();
    rt.spawn(async move {
        let mut cfg = Prefs { barra: false, legenda: false };
        let mut lido_cfg: Option<Instant> = None;
        let mut lido_audio: Option<Instant> = None;
        let mut lido_legenda: Option<Instant> = None;
        let (mut voz, mut leg): (Option<Filho>, Option<Filho>) = (None, None);
        let (mut status, mut pode_parar) = (String::new(), false);
        let mut enviado_voz: Option<(String, bool)> = None;
        let mut enviado_nivel: Option<[f32; 8]> = None;
        let mut enviado_leg: Option<(Vec<String>, bool)> = None;
        let (mut linhas, mut traduzindo) = (Vec::<String>::new(), false);
        // F28: pílula e marcas do modo ao vivo
        let (mut vivo, mut marcas): (Option<Filho>, Option<Filho>) = (None, None);
        let mut lido_vivo: Option<Instant> = None;
        let mut estado_vivo = Value::Null;
        let (mut enviado_vivo, mut enviado_marcas) = (Value::Null, Value::Null);
        while !fim.load(Ordering::SeqCst) {
            if lido_cfg.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
                lido_cfg = Some(Instant::now());
                if let Ok(r) = janela.api.get("/config/runtime?only_saved=true").await {
                    cfg = prefs(&r["saved"]);
                }
            }
            let logado = janela.logado();
            // ---- barra de voz
            if cfg.barra && logado {
                if lido_audio.is_none_or(|t| t.elapsed() >= Duration::from_millis(200)) {
                    lido_audio = Some(Instant::now());
                    let audio = janela.audio().await;
                    (status, pode_parar) = estado_voz(&audio, orion_voice::level::wake_turn());
                }
            } else {
                status.clear();
            }
            let ativa = overlay::voice_active(&status);
            if !cfg.barra {
                voz = None;
                enviado_voz = None;
            } else if ativa && voz.is_none() {
                let (janela, rt) = (janela.clone(), rt2.clone());
                voz = Filho::abrir("voz", english, move |v| {
                    if v["op"] == "parar" {
                        let janela = janela.clone();
                        rt.spawn(async move {
                            let _ = janela.voz_parar().await;
                        });
                    }
                });
                enviado_voz = None;
            }
            let ouvindo = ativa && matches!(status.as_str(), "starting" | "recording");
            orion_voice::level::want_mic_level(voz.is_some() && ouvindo);
            if let Some(f) = voz.as_mut() {
                let mut ok = true;
                let atual = (status.clone(), pode_parar);
                if enviado_voz.as_ref() != Some(&atual) {
                    ok &= f.mandar(&json!({"ev":"voz","status":status,"parar":pode_parar}));
                    enviado_voz = Some(atual);
                    enviado_nivel = None;
                }
                let nivel = if ouvindo {
                    orion_voice::level::mic_level()
                } else if status == "speaking" {
                    orion_voice::level::output_level()
                } else {
                    None
                };
                if ativa {
                    let b = nivel.unwrap_or([0.0; 8]);
                    if enviado_nivel != Some(b) {
                        ok &= f.mandar(&json!({"ev":"nivel","b":faixas_json(&b)}));
                        enviado_nivel = Some(b);
                    }
                }
                if !ok {
                    voz = None;
                }
            }
            // ---- legendas
            if cfg.legenda && logado {
                if lido_legenda.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
                    lido_legenda = Some(Instant::now());
                    match janela.api.get("/legenda").await {
                        Ok(e) => {
                            linhas = linhas_recentes(&e, agora_s());
                            traduzindo = e["traduzindo"].as_bool().unwrap_or(false);
                        }
                        Err(_) => linhas.clear(),
                    }
                }
                // com a barra de voz na tela, a legenda dá a vez (a captura da legenda também pausa)
                let mostrar = if ativa && voz.is_some() { Vec::new() } else { linhas.clone() };
                if !mostrar.is_empty() && leg.is_none() {
                    leg = Filho::abrir("legenda", english, |_: &Value| {});
                    enviado_leg = None;
                }
                if let Some(f) = leg.as_mut() {
                    let atual = (mostrar, traduzindo);
                    if enviado_leg.as_ref() != Some(&atual) {
                        if !f.mandar(&json!({"ev":"legenda","linhas":atual.0,"traduzindo":atual.1})) {
                            leg = None;
                        }
                        enviado_leg = Some(atual);
                    }
                }
            } else {
                leg = None;
                enviado_leg = None;
                linhas.clear();
            }
            // ---- modo ao vivo (sempre que houver sessão; não depende da barra de voz)
            let ao_vivo = estado_vivo["ativa"] == true;
            if logado {
                let intervalo = if ao_vivo { Duration::from_millis(150) } else { Duration::from_millis(1000) };
                if lido_vivo.is_none_or(|t| t.elapsed() >= intervalo) {
                    lido_vivo = Some(Instant::now());
                    estado_vivo = janela.api.get("/ao-vivo/estado").await.unwrap_or(Value::Null);
                }
            } else {
                estado_vivo = Value::Null;
            }
            let ao_vivo = estado_vivo["ativa"] == true;
            // F28.14: com a ilha aberta, a sessão aparece nela e a bolinha avulsa não abre
            let na_ilha = crate::ilha::ativa();
            if na_ilha {
                vivo = None;
                let mut e = estado_vivo.clone();
                if !e.is_object() {
                    e = json!({"ativa": false});
                }
                if let Some(o) = e.as_object_mut() {
                    o.remove("marcas");
                    o.remove("tempos");
                    o.remove("tempos_medianos");
                    o.remove("config");
                }
                if e != enviado_vivo {
                    crate::ilha::ao_vivo(&e);
                    enviado_vivo = e;
                }
            }
            if ao_vivo && !na_ilha && vivo.is_none() {
                let (janela, rt) = (janela.clone(), rt2.clone());
                vivo = Filho::abrir("ao_vivo", english, move |v| {
                    let (janela, v) = (janela.clone(), v.clone());
                    rt.spawn(async move { pedido_da_pilula(&janela, &v).await });
                });
                enviado_vivo = Value::Null;
            }
            if let Some(f) = vivo.as_mut() {
                let mut e = estado_vivo.clone();
                if !e.is_object() {
                    e = json!({"ativa": false});
                }
                // as marcas vão para a outra janela; a pílula não precisa delas
                if let Some(o) = e.as_object_mut() {
                    o.remove("marcas");
                    o.remove("tempos");
                    o.remove("tempos_medianos");
                    o.remove("config");
                }
                if e != enviado_vivo {
                    let mut msg = e.clone();
                    msg["ev"] = json!("ao_vivo");
                    if !f.mandar(&msg) {
                        vivo = None;
                    }
                    enviado_vivo = e;
                }
                if !ao_vivo {
                    vivo = None;
                }
            }
            // a camada das marcas fica aberta a sessão inteira: desenhos e a legenda grande do meio da tela
            let lista = if ao_vivo {
                json!({"ativa": true, "marcas": estado_vivo["marcas"], "ouvido": estado_vivo["ouvido"], "parcial": estado_vivo["ouvido_parcial"], "fase": estado_vivo["fase"], "passos": estado_vivo["passos"]})
            } else {
                json!({"ativa": false, "marcas": []})
            };
            if ao_vivo && marcas.is_none() {
                marcas = Filho::abrir("marcas", english, |_: &Value| {});
                enviado_marcas = Value::Null;
            }
            if let Some(f) = marcas.as_mut() {
                if lista != enviado_marcas {
                    let mut msg = lista.clone();
                    msg["ev"] = json!("marcas");
                    if !f.mandar(&msg) {
                        marcas = None;
                    }
                    enviado_marcas = lista;
                }
                if !ao_vivo {
                    marcas = None;
                }
            }
            // rápido só enquanto a onda mexe ou o modo ao vivo está aberto
            let passo = if (ativa && voz.is_some()) || ao_vivo { 50 } else { 250 };
            tokio::time::sleep(Duration::from_millis(passo)).await;
        }
        drop((voz, leg, vivo, marcas));
        orion_voice::level::want_mic_level(false);
    });
    Some(Sobreposicoes { parar })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pilula_so_devolve_id_de_aprovacao_valido() {
        assert!(id_valido("aB3_-x"));
        assert!(!id_valido("../modo"));
        assert!(!id_valido(""));
    }

    #[test]
    fn preferencias_padrao_e_legenda_so_com_as_duas() {
        assert_eq!(prefs(&json!({})), Prefs { barra: true, legenda: false }, "barra ligada por padrão; legenda é opt-in");
        assert_eq!(prefs(&json!({"subtitles":true})), Prefs { barra: true, legenda: true });
        assert_eq!(prefs(&json!({"subtitles":true,"subtitle_overlay":false,"voice_hud":false})), Prefs { barra: false, legenda: false });
    }

    #[test]
    fn voz_por_clique_vem_antes_do_turno_pela_palavra() {
        assert_eq!(estado_voz(&json!({"status":"recording"}), "thinking"), ("recording".into(), true));
        assert_eq!(estado_voz(&json!({"status":"idle"}), "thinking"), ("thinking".into(), false), "pela palavra, sem botão de parar");
        assert_eq!(estado_voz(&json!({"status":"done"}), ""), (String::new(), false));
    }

    #[test]
    fn legenda_mostra_so_as_duas_falas_recentes() {
        let e = json!({"linhas":[
            {"ts": 100.0, "texto": "velha"},
            {"ts": 195.0, "texto": "um"},
            {"ts": 197.0, "texto": "  "},
            {"ts": 198.0, "texto": "dois"},
            {"ts": 199.5, "texto": "três"},
        ]});
        assert_eq!(linhas_recentes(&e, 200.0), vec!["dois", "três"]);
        assert!(linhas_recentes(&e, 500.0).is_empty(), "tudo velho some");
        assert!(linhas_recentes(&json!({}), 1.0).is_empty());
    }
}
