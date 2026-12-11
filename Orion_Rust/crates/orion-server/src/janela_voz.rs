//! Microfone e voz ao vivo da janela Dioxus e da ilha. O áudio em si é do núcleo (`native_resources`:
//! gravação, Whisper local, Charon/Gemini TTS, palavra de ativação e palmas); aqui só se pede, se acompanha e se traduz o estado.
use crate::janela::Janela;
use serde_json::{json, Value};

/// Estado do áudio do núcleo → pílula da voz ao vivo (`null` quando não há conversa ao vivo).
/// O núcleo não informa o nível do microfone: a pílula recebe um valor fixo por estado.
pub fn pilula(audio: &Value) -> Value {
    if !audio["live"].as_bool().unwrap_or(false) {
        return Value::Null;
    }
    let status = audio["status"].as_str().unwrap_or("");
    if matches!(status, "" | "idle" | "stopped" | "error" | "done") {
        return Value::Null;
    }
    let level = match status {
        "recording" => 0.35,
        "speaking" => 0.5,
        _ => 0.1,
    };
    json!({"status":status,"reply":audio["reply"],"transcript":audio["transcript"],"level":level})
}

/// Estado do áudio → mensagem `state` da ilha.
pub fn estado_ilha(audio: &Value) -> Value {
    let status = audio["status"].as_str().unwrap_or("");
    let ativo = matches!(status, "starting" | "recording" | "transcribing" | "thinking" | "speaking");
    let live = ativo && audio["live"].as_bool().unwrap_or(false);
    let rotulo = if ativo { orion_island::model::voice_label(status) } else { "" };
    let aviso = audio["error"].as_str().filter(|e| !e.is_empty());
    json!({"ev":"state","status":rotulo,"streaming":false,"answer":audio["reply"],"notice":aviso,"active":ativo,"mic":ativo && !live,"live":live,"attached":[]})
}

impl Janela {
    pub(crate) async fn audio(&self) -> Value {
        self.api.get("/resources/audio").await.unwrap_or(json!({"status":"idle"}))
    }

    pub(crate) async fn audio_ativo(&self) -> Option<bool> {
        let a = self.audio().await;
        matches!(a["status"].as_str(), Some("starting" | "recording" | "transcribing" | "thinking" | "speaking")).then(|| a["live"].as_bool().unwrap_or(false))
    }

    /// Liga ou desliga o ditado. Ao desligar devolve `{text}` com a transcrição (vazia se não houve fala).
    pub(crate) async fn voz_gravar(&self, on: bool) -> Result<Value, String> {
        if on {
            if self.audio_ativo().await == Some(true) {
                return Err("A voz ao vivo está em uso. Pare-a antes de ditar.".into());
            }
            self.api.post("/resources/audio/start", json!({"live":false})).await?;
            return Ok(json!({"text":""}));
        }
        let r = self.api.post("/resources/audio/finish", json!({})).await?;
        if r["status"] == "error" {
            return Err(r["error"].as_str().unwrap_or("falha no microfone").to_string());
        }
        Ok(json!({"text":r["transcript"].as_str().unwrap_or("")}))
    }

    /// Liga a conversa por voz; se já estiver ao vivo, encerra.
    pub(crate) async fn voz_ao_vivo(&self) -> Result<Value, String> {
        match self.audio_ativo().await {
            Some(true) => return self.voz_parar().await,
            Some(false) => {
                let _ = self.api.post("/resources/audio/cancel", json!({})).await;
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
            None => {}
        }
        self.api.post("/resources/audio/start", json!({"live":true})).await.map(|_| Value::Null)
    }

    pub(crate) async fn voz_parar(&self) -> Result<Value, String> {
        self.api.post("/resources/audio/cancel", json!({})).await.map(|_| Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pilula_so_na_conversa_ao_vivo() {
        assert!(pilula(&json!({"status":"recording","live":false})).is_null());
        assert!(pilula(&json!({"status":"stopped","live":true})).is_null());
        let p = pilula(&json!({"status":"speaking","live":true,"reply":"Oi","transcript":"olá"}));
        assert_eq!(p["status"], "speaking");
        assert_eq!(p["reply"], "Oi");
    }

    #[test]
    fn ilha_distingue_microfone_e_voz_ao_vivo() {
        let m = estado_ilha(&json!({"status":"recording","live":false}));
        assert_eq!((m["mic"].as_bool(), m["live"].as_bool(), m["active"].as_bool()), (Some(true), Some(false), Some(true)));
        let v = estado_ilha(&json!({"status":"thinking","live":true}));
        assert_eq!((v["mic"].as_bool(), v["live"].as_bool()), (Some(false), Some(true)));
        assert_eq!(v["status"], "Pensando…");
        let i = estado_ilha(&json!({"status":"idle"}));
        assert_eq!(i["active"], false);
        let e = estado_ilha(&json!({"status":"error","error":"sem microfone"}));
        assert_eq!(e["notice"], "sem microfone");
    }
}
