//! Protocolo privado por stdin/stdout, sem servidor HTTP ou herança de segredos.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_REQUEST: u64 = 256 * 1024;
pub const MAX_RESPONSE: usize = 64 * 1024;
/// F03.27: imagens por pedido ao modelo de visão local.
pub const MAX_IMAGES: usize = 2;
/// Bytes de uma imagem, antes do base64 (o mesmo teto da visão pela nuvem).
pub const MAX_IMAGE_BYTES: usize = 6 * 1024 * 1024;
/// Pedido com imagens: o texto continua no teto de `MAX_REQUEST`; as imagens vão em base64.
pub const MAX_VISION_REQUEST: u64 = MAX_REQUEST + (MAX_IMAGES * (MAX_IMAGE_BYTES / 3 + 1) * 4) as u64;
/// Lugar de cada imagem no texto, na ordem de `images` (o marcador padrão do llama.cpp).
pub const MEDIA_MARKER: &str = "<__media__>";
/// Contexto do modelo de visão: a imagem sozinha ocupa centenas de tokens.
pub const MAX_VISION_CONTEXT: u32 = 8192;
/// Contexto do modelo de texto (F03.28): com ferramentas, até 16 mil tokens (cache em 8 bits).
pub const MAX_TEXT_CONTEXT: u32 = crate::tools::TOOLS_CONTEXT_GPU;
/// Resposta máxima, em tokens.
pub const MAX_TOKENS: u32 = 2048;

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
    /// Projetor de imagem do modelo de visão (o `mmproj` em GGUF), F03.27.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmproj: Option<PathBuf>,
    /// Imagens em base64 (JPEG, PNG, WebP ou GIF), uma para cada `MEDIA_MARKER` no texto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    /// Camadas na GPU que o gerente de VRAM liberou (`crate::vram::plan_llm`); `None` = todas, como antes.
    /// Só vale com `gpu`; sem placa compatível o worker carrega na CPU.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_layers: Option<u32>,
    /// F03.28: definições das ferramentas (JSON de cada uma, já compactadas por
    /// `tools::compact_tools`). Com elas, o histórico aceita mensagens `tool`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
}
impl Request {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.model.is_absolute() && self.model.is_file(), "modelo local ausente");
        if let Some(mmproj) = &self.mmproj {
            anyhow::ensure!(mmproj.is_absolute() && mmproj.is_file(), "projetor de imagem ausente");
        }
        anyhow::ensure!(self.images.is_empty() || self.mmproj.is_some(), "imagem sem projetor de imagem");
        anyhow::ensure!(self.images.len() <= MAX_IMAGES, "imagens demais para o modelo local");
        for image in &self.images {
            anyhow::ensure!(
                !image.is_empty() && image.len() <= (MAX_IMAGE_BYTES / 3 + 1) * 4 && image.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)),
                "imagem inválida"
            );
        }
        let markers: usize = self.messages.iter().map(|m| m.content.matches(MEDIA_MARKER).count()).sum();
        anyhow::ensure!(markers == self.images.len(), "marcadores e imagens não batem");
        let teto = if self.mmproj.is_some() { MAX_VISION_CONTEXT } else { MAX_TEXT_CONTEXT };
        anyhow::ensure!((256..=teto).contains(&self.context), "contexto fora do teto");
        anyhow::ensure!(
            self.max_tokens > 0 && self.max_tokens <= MAX_TOKENS && self.max_tokens < self.context,
            "limite de resposta inválido"
        );
        // O modelo de visão continua só com texto (REGRAS.md: modelo local só neste computador, sob as
        // mesmas aprovações).
        anyhow::ensure!(self.tools.is_empty() || self.mmproj.is_none(), "modelo de visão local não recebe ferramentas");
        crate::tools::validate_tools(&self.tools)?;
        anyhow::ensure!(self.draft_len <= crate::lookup::DRAFT_MAX, "rascunho fora do teto");
        anyhow::ensure!(self.gpu_layers.is_none_or(|n| n <= crate::vram::ALL_LAYERS), "camadas na GPU fora do teto");
        anyhow::ensure!(!self.messages.is_empty() && self.messages.len() <= 128, "mensagens inválidas");
        for m in &self.messages {
            let papel_ok = ["system", "user", "assistant"].contains(&m.role.as_str()) || (m.role == "tool" && !self.tools.is_empty());
            anyhow::ensure!(papel_ok, "resultado de ferramenta sem ferramentas no pedido");
            anyhow::ensure!(!m.content.contains('\0'), "mensagem inválida");
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    /// Pesos carregados: quantas camadas ficaram de fato na GPU (0 = CPU), para o orçamento de VRAM.
    Loaded { gpu_layers: u32 },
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
            mmproj: None,
            images: vec![],
            gpu_layers: None,
            tools: vec![],
        }
    }

    /// F03.27: imagem exige projetor, marcador para cada imagem e base64 dentro do teto.
    #[test]
    fn pedido_com_imagem_exige_projetor_e_marcadores() {
        let d = tempfile::tempdir().unwrap();
        let modelo = d.path().join("m.gguf");
        let projetor = d.path().join("mmproj.gguf");
        std::fs::write(&modelo, b"x").unwrap();
        std::fs::write(&projetor, b"x").unwrap();
        let mut r = pedido(modelo.clone());
        r.messages[0].content = format!("{MEDIA_MARKER}\no que é?");
        r.images = vec!["iVBORw0KGgo=".into()];
        assert!(r.validate().is_err(), "sem projetor");
        r.mmproj = Some(projetor.clone());
        assert!(r.validate().is_ok());
        r.context = MAX_VISION_CONTEXT;
        assert!(r.validate().is_ok(), "visão aceita contexto maior");
        r.context = MAX_VISION_CONTEXT + 1;
        assert!(r.validate().is_err());
        r.context = 2048;
        r.messages[0].content = "o que é?".into();
        assert!(r.validate().is_err(), "imagem sem marcador");
        r.messages[0].content = format!("{MEDIA_MARKER}{MEDIA_MARKER}");
        assert!(r.validate().is_err(), "marcador sem imagem");
        r.messages[0].content = MEDIA_MARKER.into();
        r.images = vec!["não é base64".into()];
        assert!(r.validate().is_err());
        r.images = vec!["QQ==".into(); MAX_IMAGES + 1];
        r.messages[0].content = MEDIA_MARKER.repeat(MAX_IMAGES + 1);
        assert!(r.validate().is_err(), "imagens demais");
        r.mmproj = Some(PathBuf::from("mmproj.gguf"));
        r.images = vec!["QQ==".into()];
        r.messages[0].content = MEDIA_MARKER.into();
        assert!(r.validate().is_err(), "projetor com caminho relativo");
        let mut texto = pedido(modelo);
        texto.mmproj = Some(projetor);
        assert!(texto.validate().is_ok(), "modelo de visão também responde só texto");
        const { assert!(MAX_VISION_REQUEST > MAX_REQUEST) };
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

        for (ctx, max) in [(128, 64), (16385, 256), (512, 0), (2048, 2048), (2048, 4096), (16384, 4096)] {
            let mut r = pedido(modelo.clone());
            (r.context, r.max_tokens) = (ctx, max);
            assert!(r.validate().is_err(), "contexto {ctx} e resposta {max}");
        }
        let mut r = pedido(modelo.clone());
        r.draft_len = crate::lookup::DRAFT_MAX + 1;
        assert!(r.validate().is_err(), "rascunho acima do teto");
        let mut r = pedido(modelo.clone());
        r.gpu_layers = Some(20);
        assert!(r.validate().is_ok());
        r.gpu_layers = Some(crate::vram::ALL_LAYERS + 1);
        assert!(r.validate().is_err(), "camadas acima do teto");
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

    /// F03.28: com ferramentas, o modelo de texto recebe resultados e contexto de até 16 mil.
    #[test]
    fn ferramentas_liberam_resultado_e_contexto_maior_so_no_texto() {
        let d = tempfile::tempdir().unwrap();
        let modelo = d.path().join("m.gguf");
        let projetor = d.path().join("mmproj.gguf");
        std::fs::write(&modelo, b"x").unwrap();
        std::fs::write(&projetor, b"x").unwrap();
        let ferramenta = r#"{"type":"function","function":{"name":"ler","description":"","parameters":{"type":"object"}}}"#.to_string();
        let mut r = pedido(modelo.clone());
        r.messages.push(Message { role: "tool".into(), content: "resultado".into() });
        assert!(r.validate().is_err(), "resultado sem ferramentas");
        r.tools = vec![ferramenta.clone()];
        (r.context, r.max_tokens) = (MAX_TEXT_CONTEXT, crate::tools::TOOLS_MAX_TOKENS);
        assert!(r.validate().is_ok());
        r.tools = vec!["{}".into()];
        assert!(r.validate().is_err(), "definição inválida");
        let mut v = pedido(modelo);
        v.mmproj = Some(projetor);
        v.tools = vec![ferramenta];
        assert!(v.validate().is_err(), "visão sem ferramentas");
    }

    #[test]
    fn campo_desconhecido_e_recusado_na_leitura() {
        let ok = r#"{"model":"/m.gguf","messages":[],"gpu":false,"context":512,"max_tokens":8}"#;
        assert!(serde_json::from_str::<Request>(ok).is_ok(), "kv_q8 e draft_len têm padrão");
        let extra = r#"{"model":"/m.gguf","messages":[],"gpu":false,"context":512,"max_tokens":8,"tool_choice":"auto"}"#;
        assert!(serde_json::from_str::<Request>(extra).is_err());
        let com = r#"{"model":"/m.gguf","messages":[],"gpu":false,"context":512,"max_tokens":8,"tools":[]}"#;
        assert!(serde_json::from_str::<Request>(com).is_ok(), "F03.28: ferramentas são campo conhecido");
        assert_eq!(serde_json::to_string(&Response::Done).unwrap(), r#"{"type":"done"}"#);
        assert_eq!(serde_json::to_string(&Response::Loaded { gpu_layers: 20 }).unwrap(), r#"{"type":"loaded","gpu_layers":20}"#);
        let sem = serde_json::to_string(&pedido(PathBuf::from("/m.gguf"))).unwrap();
        assert!(!sem.contains("gpu_layers"), "sem plano o pedido fica igual ao de antes");
        assert!(matches!(serde_json::from_str::<Response>(r#"{"type":"text","text":"a"}"#).unwrap(), Response::Text { text } if text == "a"));
    }
}
