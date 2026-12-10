//! Protocolo entre a interface (filho) e o processo principal: uma linha JSON por mensagem.
//!
//! Filho → principal: `{"id":N,"op":"testar","arg":{…}}`. Principal → filho: `{"init":{…}}` (primeira
//! linha, valores padrão) e depois `{"id":N,"ok":…}` ou `{"id":N,"err":"…"}`.
//! Operações: `testar`, `configurar`, `escolher`, `link`, `imprimir`, `autostart`, `pronto`.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

/// Cliente da interface. Em `Preview` (sem processo principal) responde com dados de exemplo.
#[derive(Clone)]
pub struct Link {
    preview: bool,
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
        Ok((Self { preview: false, next: Default::default(), pending }, defaults))
    }

    /// Sem processo principal: `testar` e `configurar` respondem com dados de exemplo.
    pub fn preview() -> Self {
        Self { preview: true, next: Default::default(), pending: Default::default() }
    }

    /// Envia o pedido e espera a resposta.
    pub async fn call(&self, op: &str, arg: Value) -> Result<Value, String> {
        if self.preview {
            tokio::time::sleep(std::time::Duration::from_millis(650)).await;
            return Ok(match op {
                "configurar" => json!({"recovery_code":"ORION-7K2Q-M9XD-4TRB-81HF-WE6C","warnings":[]}),
                "testar" => json!({"digest":"exemplo","count":128,"description":"Histórico de exemplo"}),
                _ => Value::Null,
            });
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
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

    /// Avisa o principal sem esperar resposta (a janela já vai fechar).
    pub fn notify(&self, op: &str, arg: Value) {
        if self.preview {
            return;
        }
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", json!({"id":0,"op":op,"arg":arg}));
        let _ = out.flush();
    }
}
