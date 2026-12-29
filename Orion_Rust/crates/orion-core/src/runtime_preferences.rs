//! Configurações locais dos recursos nativos, sem segredos nem autorização do modelo.
//! REGRAS.md: opt-in não liga sozinho; portabilidade; toda rota da API exige login.
use crate::config::Settings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub const FILE: &str = "runtime-preferences.json";
/// F07.03: foto dos valores da primeira execução, usada por "Restaurar padrão".
pub const DEFAULTS_FILE: &str = "runtime-defaults.json";

macro_rules! preferences {
    ($($field:ident: $kind:ty),* $(,)?) => {
        #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
        #[serde(deny_unknown_fields)]
        pub struct RuntimePreferences { $(pub $field: $kind,)* }
        impl RuntimePreferences {
            pub fn from_settings(settings: &Settings) -> Self { Self { $($field: settings.$field.clone(),)* } }
            pub fn apply(&self, settings: &mut Settings) {
                $(settings.$field = self.$field.clone();)*
                // F27.02: o que foi ligado em Configurações não fura o modo offline
                if settings.offline {
                    settings.aplicar_offline();
                }
            }
        }
    }
}
preferences! {
    voice_enabled: bool, local_stt_model: Option<PathBuf>, local_stt_gpu: bool,
    voice_speak: bool, voice_tts_voice: String, voice_barge_in: bool,
    wake_enabled: bool, wake_model: Option<PathBuf>, wake_device: String, wake_threshold: f64,
    wake_max_s: f64, wake_silence_s: f64, wake_max_per_hour: u32,
    clap_enabled: bool, clap_ratio: f64, clap_action: String,
    voice_live_enabled: bool, voice_live_max_min: u32,
    live_mode_enabled: bool, live_mode_minutes: u32, live_mode_programs: String, live_mode_agent: String, live_mode_model: String,
    live_mode_voice: bool, live_mode_speak: bool, live_mode_partial: bool, live_mode_confirm: bool, live_mode_exclusions: bool, live_mode_agent_full: bool,
    // F28 voz
    live_mode_stt: String, live_mode_parakeet_dir: Option<PathBuf>, live_mode_tts: String, voice_piper_model: Option<PathBuf>,
    // F28 laço do agente
    live_mode_bench_log: bool,
    // F28 tela
    live_mode_frame_cache: bool, live_mode_watch: bool, live_mode_auto_resume: bool,
    // F28 olhos e ponteiro
    live_mode_eyes: bool, live_mode_eyes_url: String, live_mode_eyes_api: String, live_mode_eyes_model: String, live_mode_pointer: bool, live_mode_pointer_url: String,
    vision_tools: bool, camera: bool, camera_device: u32, camera_watch: bool,
    presence_enabled: bool, presence_bt: String, presence_away_min: u32, presence_lock: bool,
    presence_camera: bool, presence_camera_away_s: u32,
    object_model: Option<PathBuf>, face_model: Option<PathBuf>,
    subtitles: bool, subtitle_model: Option<PathBuf>, subtitle_device: String, subtitle_overlay: bool, subtitle_translate: bool,
    voice_hud: bool,
    screen_memory: bool, meetings: bool, screen_interval_s: u64, screen_retention_days: i64,
    screen_exclude: String, screen_exclude_apps: String, screen_ocr_langs: String,
    clipboard_days: u32, command_history: bool,
    jobs_enabled: bool, briefing_at: String, briefing_weather: bool, briefing_audio: bool, deps_auto_update: bool, research_at: String, research_topics: String,
    sleep_at: String, weekly_ai: bool, consolidate: bool, diary_at: String, weekly_review_at: String,
    night_summary: bool, night_summary_at: String,
    nuvem: bool, codex_env: String, nuvem_dir: String,
    skills_enabled: bool, skills_dir: Option<PathBuf>, plugins_enabled: bool, plugins_dir: Option<PathBuf>,
    mcp_enabled: bool, mcp_config: Option<PathBuf>,
    vault_dir: Option<PathBuf>, vault_sync: bool, browser_bridge: bool, browser_bridge_port: u16,
    home_bridge: bool, home_bridge_port: u16, alexa_gateway: bool, alexa_port: u16, alexa_skill_id: String, alexa_questions: bool, home_assistant_url: String, phone_link: bool, backup_dir: Option<PathBuf>, backup_keep: usize, subagents_max: usize,
    rerank: bool, memory_soft_forgetting: bool, rerank_model_dir: String, extra_safe_roots: Vec<PathBuf>, blocked_roots: Vec<PathBuf>, repos: Vec<PathBuf>,
    tone_directness: u8, tone_formality: u8, tone_custom: String,
    gateway_model_fast: String, gateway_model_heavy: String, vision_model: String,
    hotkeys: String, telegram_events: String, telegram_enabled: bool, water_every_min: u32, bedtime_at: String, wake_pc: bool,
    local_model_keep_min: u32,
    local_vision_model: Option<PathBuf>, local_vision_mmproj: Option<PathBuf>, vision_offline: bool,
}

impl RuntimePreferences {
    pub fn load(data: &Path, settings: &Settings) -> anyhow::Result<Self> {
        let base = Self::from_settings(settings);
        match std::fs::read(data.join(FILE)) {
            Ok(bytes) => {
                anyhow::ensure!(
                    bytes.len() <= 65536,
                    "configuração de recursos muito grande"
                );
                base.updated(palmas_so_abrem(serde_json::from_slice(&bytes)?))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(base),
            Err(e) => Err(e.into()),
        }
    }

    pub fn updated(&self, changes: Value) -> anyhow::Result<Self> {
        let mut value = serde_json::to_value(self)?;
        let map = value.as_object_mut().expect("preferências são objeto");
        let changes = changes
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("configuração precisa ser um objeto"))?;
        for (key, value) in changes {
            anyhow::ensure!(map.contains_key(key), "configuração desconhecida: {key}");
            map.insert(key.clone(), value.clone());
        }
        let result: Self = serde_json::from_value(value)?;
        result.validate()?;
        Ok(result)
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        let value = serde_json::to_value(self)?;
        for (key, value) in value.as_object().unwrap() {
            if let Some(text) = value.as_str() {
                anyhow::ensure!(
                    text.len() <= 4096 && !text.contains('\0'),
                    "campo inválido: {key}"
                );
            }
            if let Some(items) = value.as_array() {
                anyhow::ensure!(
                    items.len() <= 50
                        && items
                            .iter()
                            .all(|v| v.as_str().is_some_and(|s| s.len() <= 4096)),
                    "lista inválida: {key}"
                );
            }
        }
        anyhow::ensure!(["", "auto", "orion", "claude", "codex"].contains(&self.live_mode_agent.as_str()), "live_mode_agent: use auto, orion, claude, codex ou vazio");
        // F28 voz
        anyhow::ensure!(["whisper", "parakeet"].contains(&self.live_mode_stt.as_str()), "live_mode_stt: use whisper ou parakeet");
        anyhow::ensure!(["piper", "orion"].contains(&self.live_mode_tts.as_str()), "live_mode_tts: use piper ou orion");
        // F28 olhos e ponteiro: endereço só deste computador, mesmo com o arquivo editado à mão
        if self.live_mode_eyes {
            crate::ao_vivo::olhos::ConfigOlhos::nova(&self.live_mode_eyes_url, &self.live_mode_eyes_api, &self.live_mode_eyes_model).map_err(|e| anyhow::anyhow!("olhos locais: {e}"))?;
        }
        if self.live_mode_pointer {
            crate::ao_vivo::dexter::ConfigDexter::nova(&self.live_mode_pointer_url).map_err(|e| anyhow::anyhow!("ponteiro Dexter: {e}"))?;
        }
        for (value, min, max, name) in [
            (self.wake_threshold, 0.0001, 0.9999, "wake_threshold"),
            (self.wake_max_s, 3.0, 60.0, "wake_max_s"),
            (self.wake_silence_s, 0.3, 5.0, "wake_silence_s"),
            (
                self.wake_max_per_hour as f64,
                1.0,
                600.0,
                "wake_max_per_hour",
            ),
            (self.clap_ratio, 2.0, 60.0, "clap_ratio"),
            (
                self.voice_live_max_min as f64,
                1.0,
                60.0,
                "voice_live_max_min",
            ),
            (self.live_mode_minutes as f64, 1.0, 60.0, "live_mode_minutes"),
            (self.camera_device as f64, 0.0, 16.0, "camera_device"),
            (
                self.presence_away_min as f64,
                1.0,
                240.0,
                "presence_away_min",
            ),
            (
                self.presence_camera_away_s as f64,
                30.0,
                3600.0,
                "presence_camera_away_s",
            ),
            (
                self.screen_interval_s as f64,
                5.0,
                3600.0,
                "screen_interval_s",
            ),
            (
                self.screen_retention_days as f64,
                1.0,
                90.0,
                "screen_retention_days",
            ),
            (self.clipboard_days as f64, 0.0, 90.0, "clipboard_days"),
            (self.backup_keep as f64, 1.0, 100.0, "backup_keep"),
            (self.subagents_max as f64, 1.0, 4.0, "subagents_max"),
            (self.tone_directness as f64, 0.0, 4.0, "tone_directness"),
            (self.tone_formality as f64, 0.0, 4.0, "tone_formality"),
            (self.local_model_keep_min as f64, 0.0, 60.0, "local_model_keep_min"),
            (self.browser_bridge_port as f64, 1024.0, 65535.0, "browser_bridge_port"),
            (self.home_bridge_port as f64, 1024.0, 65535.0, "home_bridge_port"),
            (self.alexa_port as f64, 1024.0, 65535.0, "alexa_port"),
        ] {
            anyhow::ensure!(
                value.is_finite() && (min..=max).contains(&value),
                "{name}: use um valor entre {min} e {max}"
            );
        }
        anyhow::ensure!(
            self.home_bridge_port != self.alexa_port && self.home_bridge_port != self.browser_bridge_port && self.alexa_port != self.browser_bridge_port,
            "as portas da ponte da casa, da Alexa e da extensão precisam ser diferentes"
        );
        anyhow::ensure!(
            self.alexa_skill_id.is_empty() || crate::casa::alexa::id_de_skill_valido(&self.alexa_skill_id),
            "id da skill da Alexa: cole o id que começa com amzn1.ask.skill."
        );
        anyhow::ensure!(
            self.home_assistant_url.is_empty() || crate::casa::home_assistant::conferir_url(&self.home_assistant_url).is_ok(),
            "endereço do Home Assistant inválido"
        );
        anyhow::ensure!(
            self.tone_custom.chars().count() <= 500 && !self.tone_custom.chars().any(char::is_control),
            "instruções de estilo: até 500 caracteres, sem quebra de linha"
        );
        for time in [
            &self.briefing_at,
            &self.research_at,
            &self.sleep_at,
            &self.night_summary_at,
            &self.diary_at,
            &self.weekly_review_at,
        ] {
            if time.is_empty() {
                continue;
            }
            let parts: Vec<_> = time.split(':').collect();
            anyhow::ensure!(
                time.len() == 5
                    && parts.len() == 2
                    && parts[0].parse::<u8>().is_ok_and(|v| v < 24)
                    && parts[1].parse::<u8>().is_ok_and(|v| v < 60),
                "horário inválido: use HH:MM ou deixe vazio"
            );
        }
        // REGRAS.md: palmas só abrem; nunca aprovam nem executam
        anyhow::ensure!(self.clap_action == "abrir", "ação de palmas inválida: as palmas só abrem o Orion");
        anyhow::ensure!(
            serde_json::to_vec_pretty(self)?.len() <= 64 * 1024,
            "configuração de recursos muito grande"
        );
        Ok(())
    }

    pub fn save(&self, data: &Path) -> anyhow::Result<()> {
        self.validate()?;
        let mut out = tempfile::NamedTempFile::new_in(data)?;
        out.write_all(&serde_json::to_vec_pretty(self)?)?;
        out.as_file().sync_all()?;
        out.persist(data.join(FILE)).map_err(|e| e.error)?;
        Ok(())
    }
}

/// Grava a foto dos valores da primeira execução; depois disso não mexe mais no arquivo.
pub fn save_defaults_once(data: &Path, prefs: &RuntimePreferences) -> anyhow::Result<()> {
    if data.join(DEFAULTS_FILE).exists() {
        return Ok(());
    }
    std::fs::create_dir_all(data)?;
    let mut out = tempfile::NamedTempFile::new_in(data)?;
    out.write_all(&serde_json::to_vec_pretty(prefs)?)?;
    out.as_file().sync_all()?;
    out.persist(data.join(DEFAULTS_FILE)).map_err(|e| e.error)?;
    Ok(())
}

/// Valores da foto da primeira execução, como JSON (mesmos campos de `RuntimePreferences`).
pub fn load_defaults(data: &Path) -> anyhow::Result<Value> {
    Ok(palmas_so_abrem(serde_json::from_slice(&std::fs::read(data.join(DEFAULTS_FILE))?)?))
}

/// Arquivo gravado antes de as palmas ficarem só em `abrir` (`abrir_e_ouvir`, `rotina:<nome>`): troca por
/// `abrir` com aviso no log, em vez de impedir o Orion de subir (REGRAS.md: palmas só abrem; nunca aprovam
/// nem executam).
fn palmas_so_abrem(mut v: Value) -> Value {
    if let Some(acao) = v.get("clap_action").and_then(Value::as_str).filter(|a| *a != "abrir").map(str::to_string) {
        tracing::warn!("clap_action {acao:?} salvo nas preferências ignorado: as palmas só abrem o Orion (usando 'abrir')");
        v["clap_action"] = Value::String("abrir".into());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::palmas_so_abrem;
    use serde_json::json;

    #[test]
    fn palmas_antigas_viram_abrir() {
        assert_eq!(palmas_so_abrem(json!({"clap_action": "rotina:luz"}))["clap_action"], "abrir");
        assert_eq!(palmas_so_abrem(json!({"clap_action": "abrir_e_ouvir", "x": 1}))["x"], 1);
        assert_eq!(palmas_so_abrem(json!({"voice_enabled": true})), json!({"voice_enabled": true}));
    }
}
