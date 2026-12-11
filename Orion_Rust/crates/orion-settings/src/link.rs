//! Protocolo entre a janela (filho) e o processo principal: uma linha JSON por mensagem.
//!
//! Principal → filho: `{"init":{valores}}` na primeira linha e depois `{"id":N,"ok":…}` ou `{"id":N,"err":"…"}`.
//! Filho → principal: `{"id":0,"op":"set","arg":{"key":…,"value":…}}` (sem resposta) e
//! `{"id":N,"op":"action","arg":{"name":…}}` (com resposta: o texto do aviso).
use serde_json::{json, Value};
use std::sync::Arc;

/// Ponte para quem hospeda as Configurações: avisar valor e pedir ação (bloqueia, rodar fora da thread de interface).
#[derive(Clone)]
pub struct Bridge {
    pub set: Arc<dyn Fn(&str, Value) + Send + Sync>,
    pub action: Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>,
}

/// Cliente da janela. Em `preview` (sem processo principal) aceita tudo e responde com um aviso de exemplo.
#[derive(Clone)]
pub struct Link {
    preview: bool,
    /// Quando a janela principal hospeda as Configurações, os pedidos passam por ela em vez do stdin/stdout.
    bridge: Option<Bridge>,
    ch: orion_ui::ipc::Channel,
}

impl PartialEq for Link {
    fn eq(&self, other: &Self) -> bool {
        self.preview == other.preview && self.bridge.is_some() == other.bridge.is_some() && self.ch == other.ch
    }
}

impl Link {
    /// Lê a linha `init` do principal e passa a atender as respostas numa thread própria.
    pub fn connect() -> Result<(Self, Value), String> {
        let (ch, values) = orion_ui::ipc::Channel::connect(|_| {})?;
        Ok((Self { preview: false, bridge: None, ch }, values))
    }

    pub fn preview() -> Self {
        Self { preview: true, bridge: None, ch: Default::default() }
    }

    /// Link que repassa tudo a `bridge` (janela principal).
    pub fn hosted(bridge: Bridge) -> Self {
        Self { preview: false, bridge: Some(bridge), ch: Default::default() }
    }

    /// Avisa que um valor mudou. Não espera resposta.
    pub fn set(&self, key: &str, value: Value) {
        if let Some(b) = &self.bridge {
            (b.set)(key, value);
        } else if !self.preview {
            self.ch.notify("set", json!({"key":key,"value":value}));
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
        let r = self.ch.call_blocking("action", json!({"name":name}))?;
        Ok(r.as_str().unwrap_or("Pronto").to_string())
    }
}
