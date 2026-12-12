//! Protocolo privado por stdin/stdout, sem servidor HTTP ou herança de segredos.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_REQUEST: u64 = 256 * 1024;
pub const MAX_RESPONSE: usize = 64 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub model: PathBuf,
    pub messages: Vec<Message>,
    pub gpu: bool,
    pub context: u32,
    pub max_tokens: u32,
    /// Cache de atenção em 8 bits (L7): menos memória por token de contexto. `false` = f16.
    #[serde(default)]
    pub kv_q8: bool,
    /// Tokens por rascunho de repetição (L1); 0 desliga. O texto final não muda.
    #[serde(default)]
    pub draft_len: u32,
}
impl Request {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.model.is_absolute() && self.model.is_file(), "modelo local ausente");
        anyhow::ensure!((256..=4096).contains(&self.context), "contexto fora do teto");
        anyhow::ensure!(
            self.max_tokens > 0 && self.max_tokens <= 1024 && self.max_tokens < self.context,
            "limite de resposta inválido"
        );
        anyhow::ensure!(self.draft_len <= crate::lookup::DRAFT_MAX, "rascunho fora do teto");
        anyhow::ensure!(!self.messages.is_empty() && self.messages.len() <= 128, "mensagens inválidas");
        for m in &self.messages {
            anyhow::ensure!(
                ["system", "user", "assistant"].contains(&m.role.as_str()),
                "modelo local não recebe ferramentas"
            );
            anyhow::ensure!(!m.content.contains('\0'), "mensagem inválida");
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Text { text: String },
    Done,
    Error { message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pedido(model: PathBuf) -> Request {
        Request {
            model,
            messages: vec![Message { role: "user".into(), content: "oi".into() }],
            gpu: false,
            context: 2048,
            max_tokens: 256,
            kv_q8: false,
            draft_len: 0,
        }
    }

    #[test]
    fn pedido_valido_passa_e_cada_teto_recusa() {
        let d = tempfile::tempdir().unwrap();
        let modelo = d.path().join("m.gguf");
        std::fs::write(&modelo, b"x").unwrap();
        assert!(pedido(modelo.clone()).validate().is_ok());

        let mut r = pedido(PathBuf::from("m.gguf"));
        assert!(r.validate().is_err(), "caminho relativo");
        r.model = d.path().join("nao-existe.gguf");
        assert!(r.validate().is_err(), "modelo ausente");

        for (ctx, max) in [(128, 64), (8192, 256), (512, 0), (2048, 2048), (2048, 4096)] {
            let mut r = pedido(modelo.clone());
            (r.context, r.max_tokens) = (ctx, max);
            assert!(r.validate().is_err(), "contexto {ctx} e resposta {max}");
        }
        let mut r = pedido(modelo.clone());
        r.draft_len = crate::lookup::DRAFT_MAX + 1;
        assert!(r.validate().is_err(), "rascunho acima do teto");
    }

    #[test]
    fn modelo_local_nao_recebe_ferramenta_nem_mensagem_estranha() {
        let d = tempfile::tempdir().unwrap();
        let modelo = d.path().join("m.gguf");
        std::fs::write(&modelo, b"x").unwrap();
        let mut r = pedido(modelo.clone());
        r.messages[0].role = "tool".into();
        assert!(r.validate().is_err());
        let mut r = pedido(modelo.clone());
        r.messages[0].content = "a\0b".into();
        assert!(r.validate().is_err());
        let mut r = pedido(modelo.clone());
        r.messages.clear();
        assert!(r.validate().is_err());
        let mut r = pedido(modelo);
        r.messages = (0..129).map(|_| Message { role: "user".into(), content: "x".into() }).collect();
        assert!(r.validate().is_err());
    }

    #[test]
    fn campo_desconhecido_e_recusado_na_leitura() {
        let ok = r#"{"model":"/m.gguf","messages":[],"gpu":false,"context":512,"max_tokens":8}"#;
        assert!(serde_json::from_str::<Request>(ok).is_ok(), "kv_q8 e draft_len têm padrão");
        let extra = r#"{"model":"/m.gguf","messages":[],"gpu":false,"context":512,"max_tokens":8,"tools":[]}"#;
        assert!(serde_json::from_str::<Request>(extra).is_err());
        assert_eq!(serde_json::to_string(&Response::Done).unwrap(), r#"{"type":"done"}"#);
        assert!(matches!(serde_json::from_str::<Response>(r#"{"type":"text","text":"a"}"#).unwrap(), Response::Text { text } if text == "a"));
    }
}
