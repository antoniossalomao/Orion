//! Configurações › Modo ao vivo (F28.12): as chaves `live.*` da tela viram preferências de recursos
//! (`live_mode_*`) e o estado da sessão vira as linhas de `live.estado`.
use serde_json::{json, Value};

/// Minutos da escolha "Duração da sessão", na ordem da tela.
pub const MINUTOS: [u32; 4] = [10, 20, 30, 60];
/// Agente da escolha "Agente", na ordem da tela.
pub const AGENTES: [&str; 5] = ["auto", "orion", "claude", "codex", ""];
/// F28 voz: reconhecedor e voz da sessão, na ordem da tela.
pub const RECONHECEDORES: [&str; 2] = ["whisper", "parakeet"];
pub const VOZES: [&str; 2] = ["piper", "orion"];

/// Caminho escolhido na tela: vazio limpa; senão, absoluto e sem nada que não seja caminho.
fn caminho(texto: &str, o_que: &str) -> Result<Value, String> {
    if texto.is_empty() {
        return Ok(Value::Null);
    }
    let p = std::path::Path::new(texto);
    if texto.chars().count() > 400 || texto.contains('\0') || !p.is_absolute() {
        return Err(format!("{o_que}: use o caminho completo (ex.: C:\\Modelos\\...)"));
    }
    Ok(json!(texto))
}
/// API dos olhos locais, na ordem da tela (F28 olhos e ponteiro).
pub const APIS_OLHOS: [&str; 2] = ["ollama", "openai"];

/// A chave é desta página?
pub fn eh_dela(key: &str) -> bool {
    key.starts_with("live.")
}

/// Preferência a gravar para a escolha feita na tela.
pub fn patch(key: &str, value: &Value) -> Result<Value, String> {
    let on = value.as_bool().unwrap_or(false);
    let pick = value.as_u64().unwrap_or(0) as usize;
    let texto = value.as_str().unwrap_or("").trim().to_string();
    Ok(match key {
        "live.on" => json!({"live_mode_enabled": on}),
        "live.voice" => json!({"live_mode_voice": on}),
        "live.speak" => json!({"live_mode_speak": on}),
        "live.partial" => json!({"live_mode_partial": on}),
        "live.confirm" => json!({"live_mode_confirm": on}),
        "live.exclusions" => json!({"live_mode_exclusions": on}),
        "live.agentfull" => json!({"live_mode_agent_full": on}),
        // F28 voz
        "live.stt" => json!({"live_mode_stt": RECONHECEDORES.get(pick).copied().unwrap_or("whisper")}),
        "live.tts" => json!({"live_mode_tts": VOZES.get(pick).copied().unwrap_or("piper")}),
        "live.parakeet" => json!({"live_mode_parakeet_dir": caminho(&texto, "pasta do Parakeet")?}),
        "live.piper" => {
            if !texto.is_empty() && !texto.to_lowercase().ends_with(".onnx") {
                return Err("voz do Piper: escolha o arquivo .onnx da voz (o .onnx.json fica ao lado)".into());
            }
            json!({"voice_piper_model": caminho(&texto, "voz do Piper")?})
        }
        // F28 laço do agente
        "live.benchlog" => json!({"live_mode_bench_log": on}),
        // F28 tela
        "live.framecache" => json!({"live_mode_frame_cache": on}),
        "live.watch" => json!({"live_mode_watch": on}),
        "live.autoresume" => json!({"live_mode_auto_resume": on}),
        // F28 olhos e ponteiro: endereços só deste computador, conferidos já ao gravar
        "live.eyes" => json!({"live_mode_eyes": on}),
        "live.pointer" => json!({"live_mode_pointer": on}),
        "live.eyes.api" => json!({"live_mode_eyes_api": APIS_OLHOS.get(pick).copied().unwrap_or("ollama")}),
        "live.eyes.url" => {
            let u = if texto.is_empty() { orion_core::ao_vivo::olhos::URL_PADRAO.to_string() } else { texto };
            orion_core::ao_vivo::olhos::endereco_local(&u, &["http", "https"])?;
            json!({"live_mode_eyes_url": u})
        }
        "live.eyes.model" => {
            let m = if texto.is_empty() { orion_core::ao_vivo::olhos::MODELO_PADRAO.to_string() } else { texto };
            json!({"live_mode_eyes_model": orion_core::ao_vivo::olhos::modelo_valido(&m)?})
        }
        "live.pointer.url" => {
            let u = if texto.is_empty() { orion_core::ao_vivo::dexter::URL_PADRAO.to_string() } else { texto };
            orion_core::ao_vivo::dexter::ConfigDexter::nova(&u)?;
            json!({"live_mode_pointer_url": u})
        }
        "live.min" => json!({"live_mode_minutes": MINUTOS.get(pick).copied().unwrap_or(20)}),
        "live.agent" => json!({"live_mode_agent": AGENTES.get(pick).copied().unwrap_or("auto")}),
        "live.model" => {
            if texto.chars().count() > 120 || !texto.chars().all(|c| c.is_ascii_alphanumeric() || "-._/:[]".contains(c)) {
                return Err("modelo inválido: use o id que o agente mostra (ex.: claude-haiku-4-5)".into());
            }
            json!({"live_mode_model": texto})
        }
        "live.apps" => {
            let lista = orion_core::ao_vivo::permissoes::lista_de_programas(&texto);
            if lista.iter().any(|p| !orion_core::ao_vivo::tela::nome_de_programa_valido(p)) {
                return Err("use só nomes de executável (ex.: notepad, excel), separados por vírgula".into());
            }
            json!({"live_mode_programs": lista.join(", ")})
        }
        _ => return Err(format!("configuração desconhecida: {key}")),
    })
}

/// Valores das chaves a partir das preferências gravadas.
pub fn valores(saved: &Value, v: &mut serde_json::Map<String, Value>) {
    let b = |k: &str, padrao: bool| json!(saved[k].as_bool().unwrap_or(padrao));
    v.insert("live.on".into(), b("live_mode_enabled", false));
    v.insert("live.voice".into(), b("live_mode_voice", true));
    v.insert("live.speak".into(), b("live_mode_speak", true));
    v.insert("live.partial".into(), b("live_mode_partial", true));
    v.insert("live.confirm".into(), b("live_mode_confirm", false));
    v.insert("live.exclusions".into(), b("live_mode_exclusions", false));
    v.insert("live.agentfull".into(), b("live_mode_agent_full", true));
    // F28 laço do agente
    v.insert("live.benchlog".into(), b("live_mode_bench_log", false));
    // F28 tela
    v.insert("live.framecache".into(), b("live_mode_frame_cache", true));
    v.insert("live.watch".into(), b("live_mode_watch", false));
    v.insert("live.autoresume".into(), b("live_mode_auto_resume", false));
    let min = saved["live_mode_minutes"].as_u64().unwrap_or(20) as u32;
    v.insert("live.min".into(), json!(MINUTOS.iter().position(|m| *m == min).unwrap_or(1)));
    let agente = saved["live_mode_agent"].as_str().unwrap_or("auto");
    v.insert("live.agent".into(), json!(AGENTES.iter().position(|a| *a == agente).unwrap_or(0)));
    v.insert("live.model".into(), json!(saved["live_mode_model"].as_str().unwrap_or("")));
    // F28 olhos e ponteiro
    v.insert("live.eyes".into(), b("live_mode_eyes", false));
    v.insert("live.pointer".into(), b("live_mode_pointer", false));
    let api = saved["live_mode_eyes_api"].as_str().unwrap_or("ollama");
    v.insert("live.eyes.api".into(), json!(APIS_OLHOS.iter().position(|a| *a == api).unwrap_or(0)));
    v.insert("live.eyes.url".into(), json!(saved["live_mode_eyes_url"].as_str().unwrap_or(orion_core::ao_vivo::olhos::URL_PADRAO)));
    v.insert("live.eyes.model".into(), json!(saved["live_mode_eyes_model"].as_str().unwrap_or(orion_core::ao_vivo::olhos::MODELO_PADRAO)));
    v.insert("live.pointer.url".into(), json!(saved["live_mode_pointer_url"].as_str().unwrap_or(orion_core::ao_vivo::dexter::URL_PADRAO)));
    v.insert("live.apps".into(), json!(saved["live_mode_programs"].as_str().unwrap_or(orion_core::ao_vivo::permissoes::PROGRAMAS_PADRAO)));
    // F28 voz
    let stt = saved["live_mode_stt"].as_str().unwrap_or("whisper");
    v.insert("live.stt".into(), json!(RECONHECEDORES.iter().position(|a| *a == stt).unwrap_or(0)));
    let tts = saved["live_mode_tts"].as_str().unwrap_or("piper");
    v.insert("live.tts".into(), json!(VOZES.iter().position(|a| *a == tts).unwrap_or(0)));
    v.insert("live.parakeet".into(), json!(saved["live_mode_parakeet_dir"].as_str().unwrap_or("")));
    v.insert("live.piper".into(), json!(saved["voice_piper_model"].as_str().unwrap_or("")));
}

/// Linhas de estado: sessão aberta ou fechada, aviso do agente e os últimos tempos medidos.
pub fn linhas_estado(e: &Value) -> Value {
    let mut linhas = vec![];
    if e["ativa"] == true {
        let resta = e["restante_s"].as_u64().unwrap_or(0);
        linhas.push(json!({"title": "Sessão aberta", "desc": format!("{} · faltam {}:{:02}", e["fase"].as_str().unwrap_or(""), resta / 60, resta % 60), "badge": "ao vivo", "tone": "ok"}));
    } else {
        let atalho = e["config"]["atalho"].as_str().unwrap_or("Ctrl+Alt+L").replace('+', " + ");
        let desc = if e["config"]["ligado"] == true { format!("Abra com {atalho}, pela ilha ou pela bandeja") } else { "Ligue acima para o atalho funcionar".to_string() };
        linhas.push(json!({"title": "Sessão fechada", "desc": desc, "badge": "fechada", "tone": "plain"}));
    }
    if let Some(a) = e["config"]["agente_aviso"].as_str() {
        linhas.push(json!({"title": "Agente desligado", "desc": a, "badge": "aviso", "tone": "warn"}));
    } else if let Some(err) = e["agente"]["erro"].as_str() {
        linhas.push(json!({"title": "Agente", "desc": err, "badge": "erro", "tone": "warn"}));
    }
    if e["config"]["voz"] == true && e["config"]["modelo_voz"] == false {
        let desc = if e["config"]["stt"] == "parakeet" {
            "Falta a pasta do Parakeet com encoder, decoder_joint e vocab.txt. O texto continua valendo"
        } else {
            "Falta o modelo Whisper: baixe na tela Modelos. O texto continua valendo"
        };
        linhas.push(json!({"title": "Voz contínua", "desc": desc, "badge": "sem modelo", "tone": "warn"}));
    }
    if e["config"]["piper"] == true {
        linhas.push(json!({"title": "Voz da sessão", "desc": "Piper, neste computador: o texto falado não sai do PC", "badge": "local", "tone": "ok"}));
    }
    let tempos = &e["tempos_medianos"]["regra"];
    if let Some(acao) = tempos["acao"].as_u64() {
        linhas.push(json!({"title": "Tempo dos comandos simples", "desc": format!("da fala à ação: {acao} ms (mediana desta sessão)"), "badge": "medido", "tone": "plain"}));
    }
    Value::Array(linhas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhas_da_tela_viram_preferencias() {
        assert_eq!(patch("live.min", &json!(3)).unwrap(), json!({"live_mode_minutes": 60}));
        assert_eq!(patch("live.agent", &json!(4)).unwrap(), json!({"live_mode_agent": ""}));
        assert_eq!(patch("live.agent", &json!(0)).unwrap(), json!({"live_mode_agent": "auto"}));
        assert_eq!(patch("live.apps", &json!("Notepad.exe; excel")).unwrap(), json!({"live_mode_programs": "excel, notepad"}));
        assert!(patch("live.apps", &json!("C:\\x\\y.exe")).is_err());
        assert!(patch("live.model", &json!("rm -rf")).is_err());
        // F28 voz
        assert_eq!(patch("live.stt", &json!(1)).unwrap(), json!({"live_mode_stt": "parakeet"}));
        assert_eq!(patch("live.tts", &json!(1)).unwrap(), json!({"live_mode_tts": "orion"}));
        assert_eq!(patch("live.piper", &json!("")).unwrap(), json!({"voice_piper_model": null}));
        assert!(patch("live.piper", &json!("voz.onnx")).is_err(), "caminho relativo");
        assert!(patch("live.piper", &json!("/opt/piper/voz.txt")).is_err(), "não é .onnx");
        #[cfg(unix)]
        assert_eq!(patch("live.parakeet", &json!("/modelos/parakeet")).unwrap(), json!({"live_mode_parakeet_dir": "/modelos/parakeet"}));
        // F28 olhos e ponteiro: só loopback, sem modelo de nuvem
        assert_eq!(patch("live.eyes.url", &json!("http://localhost:11434")).unwrap(), json!({"live_mode_eyes_url": "http://localhost:11434"}));
        assert!(patch("live.eyes.url", &json!("http://192.168.0.5:11434")).is_err());
        assert!(patch("live.eyes.model", &json!("qwen3-vl:235b-cloud")).is_err());
        assert_eq!(patch("live.eyes.api", &json!(1)).unwrap(), json!({"live_mode_eyes_api": "openai"}));
        assert!(patch("live.pointer.url", &json!("ws://gpu.exemplo.com:8765/ws")).is_err());
        assert_eq!(patch("live.pointer", &json!(true)).unwrap(), json!({"live_mode_pointer": true}));
        let mut v = serde_json::Map::new();
        valores(&json!({"live_mode_minutes": 30, "live_mode_agent": "codex"}), &mut v);
        assert_eq!((v["live.min"].clone(), v["live.agent"].clone(), v["live.on"].clone()), (json!(2), json!(3), json!(false)));
        assert_eq!((v["live.stt"].clone(), v["live.tts"].clone()), (json!(0), json!(0)), "Whisper e Piper quando configurado");
        // F28 tela: o cache vem ligado, o vigia e a volta sozinha desligados
        assert_eq!((v["live.framecache"].clone(), v["live.watch"].clone(), v["live.autoresume"].clone()), (json!(true), json!(false), json!(false)));
        assert_eq!(patch("live.autoresume", &json!(true)).unwrap(), json!({"live_mode_auto_resume": true}));
    }

    #[test]
    fn estado_fechado_diz_como_abrir() {
        let l = linhas_estado(&json!({"ativa": false, "config": {"ligado": true, "atalho": "Ctrl+Alt+L"}}));
        assert!(l[0]["desc"].as_str().unwrap().contains("Ctrl + Alt + L"));
    }
}
