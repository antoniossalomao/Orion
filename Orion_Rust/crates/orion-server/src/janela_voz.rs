//! Microfone e voz ao vivo da janela Dioxus e da ilha. O áudio em si é do núcleo (`native_resources`:
//! gravação, Whisper local, Charon/Gemini TTS, palavra de ativação e palmas); aqui só se pede, se acompanha e se traduz o estado.
use crate::janela::Janela;
use serde_json::{json, Value};

/// Volume real de agora (0 a 1): o do microfone enquanto ouve, o da fala enquanto o Orion fala.
/// Só o número sai do núcleo; o áudio não.
pub fn nivel(audio: &Value) -> f32 {
    use orion_voice::level;
    let faixas = match audio["status"].as_str().unwrap_or("") {
        "starting" | "recording" => {
            // renovado a cada leitura da janela: sem ela aberta, ninguém mede
            level::want_mic_level_for(1500);
            level::mic_level()
        }
        "speaking" => level::output_level(),
        _ => None,
    };
    faixas.map_or(0.0, |b| level::loudness(&b))
}

/// Ditado (microfone por clique, sem conversa ao vivo) para o botão de microfone da janela; `null` sem ele.
/// O estado final (`done`, `stopped`, `error`) também vai: é como a janela sabe que a gravação acabou sozinha.
pub fn ditado(audio: &Value, nivel: f32) -> Value {
    match audio["status"].as_str().unwrap_or("") {
        "" | "idle" => Value::Null,
        _ if audio["live"].as_bool().unwrap_or(false) => Value::Null,
        status => json!({"status":status,"level":nivel}),
    }
}

/// Estado do áudio do núcleo → pílula da voz ao vivo (`null` quando não há conversa ao vivo).
pub fn pilula(audio: &Value, nivel: f32) -> Value {
    if !audio["live"].as_bool().unwrap_or(false) {
        return Value::Null;
    }
    let status = audio["status"].as_str().unwrap_or("");
    if matches!(status, "" | "idle" | "stopped" | "error" | "done") {
        return Value::Null;
    }
    json!({"status":status,"reply":audio["reply"],"transcript":audio["transcript"],"level":nivel})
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
        // ninguém falou: não é falha do microfone, a janela diz "Não ouvi nada"
        if r["error"] == "gravação vazia" {
            return Ok(json!({"text":""}));
        }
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
        assert!(pilula(&json!({"status":"recording","live":false}), 0.4).is_null());
        assert!(pilula(&json!({"status":"stopped","live":true}), 0.4).is_null());
        let p = pilula(&json!({"status":"speaking","live":true,"reply":"Oi","transcript":"olá"}), 0.5);
        assert_eq!(p["status"], "speaking");
        assert_eq!(p["reply"], "Oi");
        assert_eq!(p["level"], 0.5, "o nível medido, não um valor fixo");
    }

    #[test]
    fn ditado_mostra_o_nivel_e_o_fim_da_gravacao() {
        assert!(ditado(&json!({"status":"idle"}), 0.5).is_null());
        assert!(ditado(&json!({"status":"recording","live":true}), 0.5).is_null(), "voz ao vivo é da pílula");
        assert_eq!(ditado(&json!({"status":"recording","live":false}), 0.5), json!({"status":"recording","level":0.5}));
        assert_eq!(ditado(&json!({"status":"done","transcript":"oi"}), 0.0)["status"], "done", "acabou sozinha: a janela busca o texto");
        assert_eq!(nivel(&json!({"status":"thinking"})), 0.0);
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
