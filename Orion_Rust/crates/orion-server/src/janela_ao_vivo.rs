//! Configurações › Modo ao vivo (F28.12): as chaves `live.*` da tela viram preferências de recursos
//! (`live_mode_*`) e o estado da sessão vira as linhas de `live.estado`.
use serde_json::{json, Value};

/// Minutos da escolha "Duração da sessão", na ordem da tela.
pub const MINUTOS: [u32; 4] = [10, 20, 30, 60];
/// Agente da escolha "Agente", na ordem da tela.
pub const AGENTES: [&str; 5] = ["auto", "orion", "claude", "codex", ""];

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
    let min = saved["live_mode_minutes"].as_u64().unwrap_or(20) as u32;
    v.insert("live.min".into(), json!(MINUTOS.iter().position(|m| *m == min).unwrap_or(1)));
    let agente = saved["live_mode_agent"].as_str().unwrap_or("auto");
    v.insert("live.agent".into(), json!(AGENTES.iter().position(|a| *a == agente).unwrap_or(0)));
    v.insert("live.model".into(), json!(saved["live_mode_model"].as_str().unwrap_or("")));
    v.insert("live.apps".into(), json!(saved["live_mode_programs"].as_str().unwrap_or(orion_core::ao_vivo::permissoes::PROGRAMAS_PADRAO)));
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
        linhas.push(json!({"title": "Voz contínua", "desc": "Falta o modelo Whisper: baixe na tela Modelos. O texto continua valendo", "badge": "sem modelo", "tone": "warn"}));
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
        let mut v = serde_json::Map::new();
        valores(&json!({"live_mode_minutes": 30, "live_mode_agent": "codex"}), &mut v);
        assert_eq!((v["live.min"].clone(), v["live.agent"].clone(), v["live.on"].clone()), (json!(2), json!(3), json!(false)));
    }

    #[test]
    fn estado_fechado_diz_como_abrir() {
        let l = linhas_estado(&json!({"ativa": false, "config": {"ligado": true, "atalho": "Ctrl+Alt+L"}}));
        assert!(l[0]["desc"].as_str().unwrap().contains("Ctrl + Alt + L"));
    }
}
