//! Protocolo entre a interface (filho) e o processo principal: uma linha JSON por mensagem.
//!
//! Filho → principal: `{"id":N,"op":"enviar","arg":{…}}`. Principal → filho: `{"init":{…}}` (primeira
//! linha: usuário, idioma, Face ID disponível, conversas) e depois `{"id":N,"ok":…}` ou `{"id":N,"err":"…"}`.
//!
//! Operações (o núcleo as atende em `orion-server`, módulo `janela`):
//! - `entrar {user,password}` → `null`, ou `{challenge}` quando há segundo fator pelo Telegram;
//!   `entrar_codigo {challenge,code}`; `entrar_cancelar {challenge}` (aviso).
//! - `face_iniciar {purpose}` → sessão; `face_passo {session}` → evento (ver `model::parse_face_event`);
//!   `face_cancelar {session}` (aviso; sem sessão cancela a leitura atual).
//! - `convs` → `[{id,title,day,pinned}]`; `conversa {id}` → `{messages:[{role,text,tools,approval}]}`.
//! - `enviar {conv,text}` → `{conv,text,tools,approval}` (`conv` é o id real quando a conversa era nova).
//! - `aprovar {id,allow}` → `null` se negou; se aprovou, a continuação `{text,tools,approval}`.
//! - `cfg_set {key,value}` (aviso) e `cfg_action {name}` → texto do aviso: Configurações.
//! - `abrir {page}`, `abrir_nota {path}`, `abrir_projeto {name}`, `fechar` (avisos).
//! - `buscar_notas {q}` → `[{title,folder,path}]` (paleta); `captura {kind,line,text}`: grava a linha em `00 Inbox` (ainda sem o núcleo: só na prévia).
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

/// Avisos que o principal manda sem pedido (atalhos globais, bandeja, ilha): `{"ev":"acao","nome":…}`.
/// Guardados até a interface se inscrever em [`events`].
static EVENTS: std::sync::Mutex<(Option<tokio::sync::mpsc::UnboundedSender<Value>>, Vec<Value>)> = std::sync::Mutex::new((None, Vec::new()));

fn push_event(v: Value) {
    let mut g = EVENTS.lock().unwrap();
    match &g.0 {
        Some(tx) if tx.send(v.clone()).is_ok() => {}
        _ => g.1.push(v),
    }
}

/// Fila dos avisos do principal (só uma interface escuta).
pub fn events() -> tokio::sync::mpsc::UnboundedReceiver<Value> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let mut g = EVENTS.lock().unwrap();
    for v in g.1.drain(..) {
        let _ = tx.send(v);
    }
    g.0 = Some(tx);
    rx
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

/// Cliente da interface. Em `Preview` (sem processo principal) responde com dados de exemplo.
#[derive(Clone)]
pub struct Link {
    preview: bool,
    next: Arc<AtomicU64>,
    /// Passos de `face_passo` desde o último `face_iniciar` (só na prévia).
    face_steps: Arc<AtomicU64>,
    pending: Pending,
}

impl PartialEq for Link {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pending, &other.pending)
    }
}

impl Link {
    /// Lê a linha `init` do principal e passa a atender as respostas numa thread própria.
    pub fn connect() -> Result<(Self, Value), String> {
        let stdin = std::io::stdin();
        let mut first = String::new();
        stdin.lock().read_line(&mut first).map_err(|e| e.to_string())?;
        let init: Value = serde_json::from_str(first.trim()).map_err(|e| e.to_string())?;
        let defaults = init.get("init").cloned().ok_or("falta a linha init")?;
        let pending: Pending = Default::default();
        let reader = pending.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if v.get("ev").is_some() {
                    push_event(v);
                    continue;
                }
                let Some(id) = v["id"].as_u64() else { continue };
                let result = match v.get("err").and_then(Value::as_str) {
                    Some(e) => Err(e.to_string()),
                    None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)),
                };
                if let Some(tx) = reader.lock().unwrap().remove(&id) {
                    let _ = tx.send(result);
                }
            }
            // principal fechou o canal: nada mais responde, então os pedidos pendentes falham
            reader.lock().unwrap().clear();
        });
        Ok((Self { preview: false, next: Default::default(), face_steps: Default::default(), pending }, defaults))
    }

    /// Sem processo principal: responde com dados de exemplo (Face ID lê e entra; `ORION_PREVIEW_FACE=falha` recusa).
    pub fn preview() -> Self {
        Self { preview: true, next: Default::default(), face_steps: Default::default(), pending: Default::default() }
    }

    /// `true` sem processo principal: as telas usam os dados de exemplo delas.
    pub fn is_preview(&self) -> bool {
        self.preview
    }

    /// Envia o pedido e espera a resposta.
    pub async fn call(&self, op: &str, arg: Value) -> Result<Value, String> {
        if self.preview {
            return self.sample(op, arg).await;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let line = json!({"id":id,"op":op,"arg":arg}).to_string();
        {
            let mut out = std::io::stdout().lock();
            if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                self.pending.lock().unwrap().remove(&id);
                return Err("O Orion principal não respondeu.".into());
            }
        }
        rx.await.map_err(|_| "O Orion principal não respondeu.".to_string())?
    }

    /// Avisa o principal sem esperar resposta.
    pub fn notify(&self, op: &str, arg: Value) {
        if self.preview {
            return;
        }
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", json!({"id":0,"op":op,"arg":arg}));
        let _ = out.flush();
    }

    async fn sample(&self, op: &str, arg: Value) -> Result<Value, String> {
        use tokio::time::{sleep, Duration};
        Ok(match op {
            "entrar" => {
                sleep(Duration::from_millis(500)).await;
                if arg["password"].as_str().unwrap_or("").is_empty() {
                    return Err("Digite a senha.".into());
                }
                Value::Null
            }
            "face_iniciar" => {
                self.face_steps.store(0, Ordering::Relaxed);
                sleep(Duration::from_millis(300)).await;
                json!("sessao-exemplo")
            }
            "face_passo" => {
                let n = self.face_steps.fetch_add(1, Ordering::Relaxed);
                match n {
                    0 => json!({"event":"searching","hint":"no_face"}),
                    1 | 2 => json!({"event":"searching","hint":"reading"}),
                    _ if std::env::var("ORION_PREVIEW_FACE").as_deref() == Ok("falha") => json!({"event":"failed","failure":"not_recognized"}),
                    _ => json!({"event":"logged_in"}),
                }
            }
            "face_preview" => {
                // quadro de exemplo; a confiança sobe enquanto lê
                let n = self.face_steps.load(Ordering::Relaxed);
                let mut f = json!({"w":640,"h":480,"face":[0.36,0.2,0.28,0.5],"cpu":4.0,"accel":"directml","infer_ms":4.0});
                if n > 0 {
                    f["confidence"] = json!(0.5 + 0.1 * n.min(4) as f64);
                }
                f
            }
            "overlay_estado" => match std::env::var("ORION_PREVIEW_OVERLAY").as_deref() {
                Ok("voz") => json!({"voice":{"status":"speaking","reply":"Claro, vamos começar pelo vault.","level":0.5}}),
                Ok("camera") => {
                    let hand: Vec<Value> = orion_island::model::sample_frame(None, true).hand.unwrap_or_default().iter().map(|p| json!(p)).collect();
                    json!({"camera":{"gesture":"OPEN PALM","frame":{"w":640,"h":480,"face":[0.36,0.2,0.28,0.5],"hand":hand,"cpu":2.0,"accel":"directml","infer_ms":4.0}}})
                }
                _ => json!({"voice":null,"camera":null}),
            },
            "voz_gravar" => json!({"text": if arg["on"].as_bool().unwrap_or(false) { "" } else { "Texto ditado de exemplo." }}),
            "enviar" => {
                sleep(Duration::from_millis(900)).await;
                json!({"text":"Li a nota **Orion/Decisões** e o resumo da semana: a janela principal passou para Dioxus, com a ilha lendo o Face ID na entrada. Falta ligar ao núcleo.",
                    "tools":[{"name":"Ler nota","detail":"Memória/Orion/Decisões.md"},{"name":"Buscar no vault","detail":"“janela principal”"}],
                    "approval":{"id":"ap-1","title":"Gravar resumo no vault","detail":"Recursos/Claude/Conversas/janela-principal.md"}})
            }
            "aprovar" if arg["allow"].as_bool() == Some(true) => {
                sleep(Duration::from_millis(600)).await;
                json!({"text":"Gravei o resumo em **Recursos/Claude/Conversas/janela-principal.md**.","tools":[{"name":"Gravar nota","detail":"Recursos/Claude/Conversas/janela-principal.md"}]})
            }
            "buscar_notas" => {
                let q = arg["q"].as_str().unwrap_or("").to_lowercase();
                let todas = [("Decisões da interface", "01 Projetos/Orion"), ("Orion - Arquitetura", "01 Projetos/Orion"), ("Resumo da semana", "Recursos/Claude/Conversas")];
                json!(todas.iter().filter(|(t, _)| t.to_lowercase().contains(&q)).map(|(t, f)| json!({"title":t,"folder":f,"path":format!("{f}/{t}.md")})).collect::<Vec<_>>())
            }
            "captura" => {
                sleep(Duration::from_millis(150)).await;
                Value::Null
            }
            _ => Value::Null,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn prévia_do_face_id_le_e_entra() {
        let l = Link::preview();
        l.call("face_iniciar", json!({"purpose":"login"})).await.unwrap();
        let mut eventos = vec![];
        loop {
            let v = l.call("face_passo", json!({"session":"x"})).await.unwrap();
            let fim = v["event"] == "logged_in";
            eventos.push(v["event"].as_str().unwrap().to_string());
            if fim || eventos.len() > 8 {
                break;
            }
        }
        assert_eq!(eventos.last().map(String::as_str), Some("logged_in"));
        assert!(eventos.len() >= 3, "lê alguns passos antes de entrar");
    }

    #[tokio::test]
    async fn prévia_recusa_senha_vazia() {
        let l = Link::preview();
        assert!(l.call("entrar", json!({"user":"a","password":""})).await.is_err());
        assert!(l.call("entrar", json!({"user":"a","password":"x"})).await.is_ok());
    }
}
