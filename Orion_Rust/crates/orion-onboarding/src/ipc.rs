//! Protocolo entre a interface (filho) e o processo principal: uma linha JSON por mensagem (canal em
//! `orion_ui::ipc`). Operações: `testar`, `configurar`, `escolher`, `link`, `imprimir`, `autostart`, `pronto`.
use serde_json::{json, Value};

/// Cliente da interface. Em `Preview` (sem processo principal) responde com dados de exemplo.
#[derive(Clone, PartialEq)]
pub struct Link {
    preview: bool,
    ch: orion_ui::ipc::Channel,
}

impl Link {
    /// Lê a linha `init` do principal e passa a atender as respostas numa thread própria.
    pub fn connect() -> Result<(Self, Value), String> {
        let (ch, defaults) = orion_ui::ipc::Channel::connect(|_| {})?;
        Ok((Self { preview: false, ch }, defaults))
    }

    /// Sem processo principal: `testar` e `configurar` respondem com dados de exemplo.
    pub fn preview() -> Self {
        Self { preview: true, ch: Default::default() }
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
        self.ch.call(op, arg).await
    }

    /// Avisa o principal sem esperar resposta (a janela já vai fechar).
    pub fn notify(&self, op: &str, arg: Value) {
        if !self.preview {
            self.ch.notify(op, arg);
        }
    }
}
