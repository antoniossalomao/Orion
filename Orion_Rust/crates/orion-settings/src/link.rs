//! Protocolo entre a janela (filho) e o processo principal: uma linha JSON por mensagem.
//!
//! Principal → filho: `{"init":{valores}}` na primeira linha e depois `{"id":N,"ok":…}` ou `{"id":N,"err":"…"}`.
//! Filho → principal: `{"id":0,"op":"set","arg":{"key":…,"value":…}}` (sem resposta) e
//! `{"id":N,"op":"action","arg":{"name":…}}` (com resposta: o texto do aviso).
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Ponte para quem hospeda as Configurações: avisar valor e pedir ação (bloqueia, rodar fora da thread de interface).
#[derive(Clone)]
pub struct Bridge {
    pub set: Arc<dyn Fn(&str, Value) + Send + Sync>,
    pub action: Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>,
}

type Pending = Arc<Mutex<HashMap<u64, std::sync::mpsc::Sender<Result<Value, String>>>>>;

/// Cliente da janela. Em `preview` (sem processo principal) aceita tudo e responde com um aviso de exemplo.
#[derive(Clone)]
pub struct Link {
    preview: bool,
    /// Quando a janela principal hospeda as Configurações, os pedidos passam por ela em vez do stdin/stdout.
    bridge: Option<Bridge>,
    next: Arc<AtomicU64>,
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
        let mut first = String::new();
        std::io::stdin().lock().read_line(&mut first).map_err(|e| e.to_string())?;
        let init: Value = serde_json::from_str(first.trim()).map_err(|e| e.to_string())?;
        let values = init.get("init").cloned().ok_or("falta a linha init")?;
        let pending: Pending = Default::default();
        let reader = pending.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                let Some(id) = v["id"].as_u64() else { continue };
                let result = match v.get("err").and_then(Value::as_str) {
                    Some(e) => Err(e.to_string()),
                    None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)),
                };
                if let Some(tx) = reader.lock().unwrap().remove(&id) {
                    let _ = tx.send(result);
                }
            }
            // principal fechou o canal: os pedidos pendentes falham
            reader.lock().unwrap().clear();
        });
        Ok((Self { preview: false, bridge: None, next: Default::default(), pending }, values))
    }

    pub fn preview() -> Self {
        Self { preview: true, bridge: None, next: Default::default(), pending: Default::default() }
    }

    /// Link que repassa tudo a `bridge` (janela principal).
    pub fn hosted(bridge: Bridge) -> Self {
        Self { preview: false, bridge: Some(bridge), next: Default::default(), pending: Default::default() }
    }

    fn send(&self, line: Value) -> bool {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{line}").and_then(|()| out.flush()).is_ok()
    }

    /// Avisa que um valor mudou. Não espera resposta.
    pub fn set(&self, key: &str, value: Value) {
        if let Some(b) = &self.bridge {
            (b.set)(key, value);
        } else if !self.preview {
            self.send(json!({"id":0,"op":"set","arg":{"key":key,"value":value}}));
        }
    }

    /// Pede uma ação ao principal e devolve o aviso para mostrar. Bloqueia a thread que chama.
    pub fn action(&self, name: &str) -> Result<String, String> {
        if let Some(b) = &self.bridge {
            return (b.action)(name);
        }
        if self.preview {
            return Ok("Pronto (exemplo)".into());
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending.lock().unwrap().insert(id, tx);
        if !self.send(json!({"id":id,"op":"action","arg":{"name":name}})) {
            self.pending.lock().unwrap().remove(&id);
            return Err("O Orion principal não respondeu.".into());
        }
        let r = rx.recv().map_err(|_| "O Orion principal não respondeu.".to_string())??;
        Ok(r.as_str().unwrap_or("Pronto").to_string())
    }
}
