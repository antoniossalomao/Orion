//! Configuração do Orion: variáveis `ORION_*` e `.env` (o ambiente vence o `.env`).
//!
//! Os mesmos nomes, padrões e validações do Python (`orion/config.py`), para os dois lados lerem
//! o mesmo `.env` durante a transição.

use orion_ai::provedores::{parse_provedores, ProvedorConf};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const PUBLICOS: [&str; 3] = ["0.0.0.0", "::", ""];
pub const LOCAIS: [&str; 3] = ["127.0.0.1", "localhost", "::1"];

/// O host escuta em todas as interfaces? Além de `0.0.0.0` e `::`, o resolvedor do sistema aceita
/// `0`, `0.0`, `0x0`, `::0` e `[::]` com o mesmo efeito (REGRAS.md: bind só em 127.0.0.1).
pub fn escuta_em_todas(host: &str) -> bool {
    let h = host.trim().trim_matches(['[', ']']);
    if PUBLICOS.contains(&h) {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        return ip.is_unspecified();
    }
    // forma numérica antiga do IPv4 (inet_aton): partes em decimal, octal ou hexa
    let partes: Vec<&str> = h.split('.').collect();
    partes.len() <= 4
        && partes.iter().all(|p| {
            let (txt, base) = match p.strip_prefix("0x").or_else(|| p.strip_prefix("0X")) {
                Some(hexa) => (hexa, 16),
                None => (*p, 10),
            };
            !txt.is_empty() && u64::from_str_radix(txt, base).is_ok_and(|v| v == 0)
        })
}

static HHMM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([01]\d|2[0-3]):[0-5]\d$").unwrap());
static DND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([01]\d|2[0-3]):[0-5]\d-([01]\d|2[0-3]):[0-5]\d$").unwrap());

#[derive(Debug, thiserror::Error)]
#[error("configuração inválida: {0}")]
pub struct ConfigError(pub String);

type R<T> = Result<T, ConfigError>;

fn erro<T>(m: impl Into<String>) -> R<T> {
    Err(ConfigError(m.into()))
}

/// Pasta de dados do usuário (`platformdirs.user_data_dir("orion", appauthor=False)`).
pub fn user_data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("orion")
}

/// Raiz do projeto (protegida pelo PathGuard): a pasta do repositório, quando rodando dele.
pub fn project_root() -> PathBuf {
    if let Ok(p) = std::env::var("ORION_PROJECT_ROOT") {
        return PathBuf::from(p);
    }
    // `Orion_Rust/crates/orion-core` → raiz do repositório
    let manifesto = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifesto.ancestors().nth(3).map(Path::to_path_buf).unwrap_or(manifesto)
}

/// Pastas que nenhuma ferramenta grava sem a confirmação específica, nem com a autorização persistente
/// (REGRAS.md: auto-modificação do código exige aprovação explícita): o repositório, quando o Orion roda
/// dele, e a pasta do executável instalado (F27.01: no app instalado a raiz do repositório não existe).
pub fn raizes_protegidas() -> Vec<PathBuf> {
    let mut v = vec![project_root()];
    if let Some(pasta) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        if !v.iter().any(|r| pasta.starts_with(r)) {
            v.push(pasta);
        }
    }
    v
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub allow_public_bind: bool,
    pub data_dir: PathBuf,
    pub log_level: String,
    pub log_json: bool,
    /// Dias que o log cifrado fica em disco (ORION_LOG_RETENTION_DAYS).
    pub log_retention_days: u32,
    /// Bloqueio do Windows (Win+L) encerra as sessões e apaga a chave da memória (banco cifrado).
    pub lock_on_screen_lock: bool,
    /// Além disso, encerra o processo: o único jeito de o SQLCipher soltar a chave.
    pub lock_exit: bool,
    pub approval_ttl_s: u64,
    pub extra_safe_roots: Vec<PathBuf>,
    /// Pastas bloqueadas (F02.23): as ferramentas nunca leem nem escrevem nelas e nada delas vai ao modelo.
    pub blocked_roots: Vec<PathBuf>,
    pub admin_token: String,
    pub auth_user: String,
    pub seed_default_password: bool,
    pub session_ttl_h: u64,
    pub cookie_secure: bool,
    pub audit_retention_days: i64,
    pub provedores: Vec<ProvedorConf>,
    pub providers_explicit: bool,
    pub gateway_url: String,
    pub gateway_model: String,
    pub gateway_model_fast: String,
    pub gateway_model_heavy: String,
    pub gateway_api_key: String,
    pub allowed_hosts: Vec<String>,
    pub skill_sources: Vec<Value>,
    pub mcp_connections: Vec<Value>,
    pub research: Value,
    pub desktop_tools: bool,
    pub web_tools: bool,
    /// ORION_NUVEM: tarefas na nuvem pelas CLIs oficiais (`/nuvem`). Opt-in.
    pub nuvem: bool,
    /// ORION_CODEX_ENV: ambiente do Codex na nuvem (`codex cloud`).
    pub codex_env: String,
    /// ORION_NUVEM_DIR: pasta (clone do repositório) de onde as tarefas na nuvem partem; vazio = pasta atual.
    pub nuvem_dir: String,
    pub vision_tools: bool,
    pub vision_model: String,
    pub camera: bool,
    pub camera_device: u32,
    pub camera_watch: bool,
    pub vision_order: String,
    pub object_model: Option<PathBuf>,
    pub face_model: Option<PathBuf>,
    pub translator_langs: String,
    pub presence_enabled: bool,
    pub presence_bt: String,
    pub presence_away_min: u32,
    pub presence_lock: bool,
    /// ORION_PRESENCE_CAMERA: presença na mesa pela câmera (F18.05): cumprimenta, esconde o Orion e
    /// segura notificação e som do sistema enquanto você está fora. Pede presença e câmera ligadas.
    pub presence_camera: bool,
    /// ORION_PRESENCE_CAMERA_AWAY_S: sem teclado/mouse e sem rosto por este tempo, ausente (30 a 3600).
    pub presence_camera_away_s: u32,
    pub subtitles: bool,
    /// ORION_SUBTITLE_MODEL: modelo Whisper da legenda; vazio usa o do ditado (`ORION_LOCAL_STT_MODEL`).
    pub subtitle_model: Option<PathBuf>,
    pub subtitle_device: String,
    /// ORION_SUBTITLE_OVERLAY: mostra a legenda ao vivo sobre a tela, transparente e sem pegar o mouse (F15.08).
    /// Só vale com a legenda ligada.
    pub subtitle_overlay: bool,
    /// ORION_SUBTITLE_TRANSLATE: a legenda sai traduzida para o inglês pelo próprio Whisper, no computador (F15.08).
    pub subtitle_translate: bool,
    /// ORION_VOICE_HUD: barra de voz flutuante no rodapé da tela enquanto o Orion ouve, pensa ou fala (F15.07).
    /// Só aparece com a voz já em uso; não liga o microfone.
    pub voice_hud: bool,
    /// ORION_SPOTIFY_FOCUS: link ou URI do Spotify da trilha de foco (F25.04). Vazio = playlist "Deep Focus".
    pub spotify_focus: String,
    pub weather_city: String,
    pub search_api_key: String,
    pub search_model: String,
    pub brave_api_key: String,
    pub image_model: String,
    pub image_api_key: String,
    pub telegram_token: String,
    pub telegram_allowed_users: Vec<i64>,
    pub plugins_enabled: bool,
    pub plugins_dir: Option<PathBuf>,
    pub skills_enabled: bool,
    pub skills_dir: Option<PathBuf>,
    pub mcp_enabled: bool,
    pub mcp_config: Option<PathBuf>,
    pub plugin_catalogs: String,
    pub mcp_index_at: usize,
    pub transcribe_api_key: String,
    pub transcribe_url: String,
    pub transcribe_model: String,
    pub voice_enabled: bool,
    pub local_stt_model: Option<PathBuf>,
    /// Whisper na placa de vídeo (padrão ligado). O gerente de VRAM (`orion_local::vram`) decide se cabe;
    /// se não couber, ou sem placa compatível, ele carrega na CPU.
    pub local_stt_gpu: bool,
    pub voice_barge_in: bool,
    pub voice_aec_delay_ms: i32,
    pub transcribe_groq_fallback: bool,
    /// Quem transcreve quando o áudio sai do computador: `groq` (padrão), `deepgram`, `assemblyai`, `gladia` ou `elevenlabs`.
    /// A chave vem de `ORION_KEY_<ID>`; modelo vazio usa o padrão do serviço.
    pub transcribe_provider: String,
    /// Quem gera embeddings: `gemini` (padrão), `jina`, `voyage` ou `cohere`.
    pub embed_provider: String,
    /// Rerank remoto dos resultados da memória: vazio (desligado), `jina`, `voyage` ou `cohere`.
    pub rerank_provider: String,
    pub rerank_model: String,
    /// Quem gera imagens: `gemini` (padrão), `stability` ou `pollinations`.
    pub image_provider: String,
    /// Voz do ElevenLabs quando `voice_tts_engine = elevenlabs`.
    pub voice_elevenlabs_voice: String,
    pub telegram_2fa: bool,
    pub voice_speak: bool,
    pub voice_tts_voice: String,
    /// `gemini` (Charon calmo, com a voz local de reserva), `elevenlabs`, `piper` (voz neural local, F28 voz) ou
    /// `edge` (só a voz local).
    pub voice_tts_engine: String,
    /// Teto mensal da voz Gemini em dólares; acima dele a voz fica indisponível até o mês virar.
    pub voice_tts_budget_usd: f64,
    pub wake_enabled: bool,
    pub wake_engine: String,
    /// Quem decide o que é fala na escuta (F15.05): `silero` (padrão; usa o VAD neural quando o modelo e o
    /// motor ONNX estão instalados, senão a energia) ou `energia` (só o VAD de energia).
    pub wake_vad: String,
    pub wake_model: Option<PathBuf>,
    pub wake_words: Vec<String>,
    pub wake_threshold: f64,
    pub wake_device: String,
    pub wake_beep: bool,
    pub wake_silence_s: f64,
    pub wake_max_s: f64,
    pub wake_max_per_hour: u32,
    pub clap_enabled: bool,
    pub clap_ratio: f64,
    pub clap_action: String,
    pub clap_max_per_hour: u32,
    pub voice_live_enabled: bool,
    pub voice_live_model: String,
    pub voice_live_voice: String,
    pub voice_live_api_key: String,
    pub voice_live_max_min: u32,
    /// F28: modo ao vivo (opera os programas do Windows por voz e texto). Começa desligado; ligar só libera o
    /// atalho, a ilha e a bandeja de abrir a sessão, que dura `live_mode_minutes`.
    pub live_mode_enabled: bool,
    pub live_mode_minutes: u32,
    /// Programas que a sessão pode ler e usar, separados por vírgula (nomes do executável).
    pub live_mode_programs: String,
    /// `auto` (o mais rápido configurado), `orion` (modelos do Orion), `claude`, `codex` ou vazio (só regras).
    pub live_mode_agent: String,
    /// Modelo do agente; vazio escolhe o mais rápido que ele oferecer.
    pub live_mode_model: String,
    pub live_mode_voice: bool,
    pub live_mode_speak: bool,
    /// Agir antes do fim da frase, só com comando reversível ("para", "onde fica").
    pub live_mode_partial: bool,
    /// Cartões no modo ao vivo (lista de programas; enviar, apagar, comprar e publicar). Desligado: acesso total.
    pub live_mode_confirm: bool,
    /// Exclusões no modo ao vivo (senhas, cartões, janela privada, gerenciadores de senha). Desligadas: tudo.
    pub live_mode_exclusions: bool,
    /// O agente do modo ao vivo também com arquivos e terminal, na pasta do usuário.
    pub live_mode_agent_full: bool,
    // F28 voz
    /// Reconhecedor da voz contínua do modo ao vivo: `whisper` (padrão) ou `parakeet`.
    pub live_mode_stt: String,
    /// Pasta do Parakeet TDT 0.6B v3 em ONNX (encoder, decoder_joint e vocab.txt).
    pub live_mode_parakeet_dir: Option<PathBuf>,
    /// Voz do modo ao vivo: `piper` (padrão: a voz local do Piper quando configurada, senão a do Orion) ou
    /// `orion` (sempre a voz do Orion).
    pub live_mode_tts: String,
    /// Voz do Piper (`.onnx` com o `.onnx.json` ao lado); o executável `piper` vem do PATH.
    pub voice_piper_model: Option<PathBuf>,
    // F28 laço do agente
    /// Grava os tempos de cada pedido do modo ao vivo em `ao-vivo/tempos.jsonl` (só números). Desligado.
    pub live_mode_bench_log: bool,
    // F28 tela
    /// Reler a janela só quando a tela muda (assinatura do quadro) e assentar mais cedo depois de agir. Ligado:
    /// só acelera, a leitura velha nunca passa de 4 s nem sobrevive a uma ação do Orion.
    pub live_mode_frame_cache: bool,
    /// Vigia da janela em uso durante a sessão: avisa janela nova e deixa a leitura pronta. Desligado.
    pub live_mode_watch: bool,
    /// Voltar sozinho 1,5 s depois que você larga o mouse e o teclado (só a pausa pela mão). Desligado.
    pub live_mode_auto_resume: bool,
    // F28 olhos e ponteiro: servidores locais opcionais do modo ao vivo, só em loopback, desligados por padrão
    /// Olhos locais (`tela_ver`): um modelo de visão deste computador descreve a janela quando a leitura por texto vem vazia.
    pub live_mode_eyes: bool,
    /// Endereço do servidor de visão (só 127.0.0.1, localhost ou ::1).
    pub live_mode_eyes_url: String,
    /// `ollama` (`/api/chat`) ou `openai` (`/v1/chat/completions`).
    pub live_mode_eyes_api: String,
    pub live_mode_eyes_model: String,
    /// Ponteiro Dexter (`tela_apontar_com_dexter`): servidor Dexter que você roda; o Orion não o instala.
    pub live_mode_pointer: bool,
    pub live_mode_pointer_url: String,
    /// Estilo das respostas (0 = mais curto/casual, 2 = neutro, 4 = mais detalhado/formal). Vira preferência, nunca política.
    pub tone_directness: u8,
    pub tone_formality: u8,
    pub tone_custom: String,
    pub jobs_enabled: bool,
    pub jobs_tick_s: f64,
    /// ORION_GAME_MODE: detecção automática do modo jogo (F25.05). Desligada por padrão; ligada, só olha o executável
    /// da janela em foco e se ela cobre a tela, sem gravar nada.
    pub game_mode: bool,
    /// ORION_GAME_PROCESSES: executáveis que contam como jogo, separados por vírgula (ex.: factorio.exe).
    pub game_processes: Vec<String>,
    /// ORION_MEETINGS: percebe reuniões abertas (Meet, Teams, Zoom) e sugere gravar (F20.06). Desligada por
    /// padrão; ligada, só lê título e executável das janelas e se o microfone está em uso. Gravar é sempre clique seu.
    pub meetings: bool,
    pub backup_dir: Option<PathBuf>,
    pub backup_keep: usize,
    /// Quantos subagentes (só leitura) podem rodar ao mesmo tempo (F04.23); 1 a 4.
    pub subagents_max: usize,
    pub vault_dir: Option<PathBuf>,
    /// ORION_VAULT_DIARIO: grava o diário de cada conversa no vault, sem commit nem push. Opt-in.
    pub vault_diario: bool,
    /// F26: repositório do Orion para a fila de automelhoria (`ORION_AUTOMELHORIA_REPO`); a página
    /// Automelhoria grava outro no banco. A automelhoria em si começa desligada.
    pub self_improve_repo: Option<PathBuf>,
    /// O Orion sincroniza o vault inteiro com o GitHub (pull, commit e push) sozinho.
    pub vault_sync: bool,
    /// F19.07: ponte da extensão do navegador (ORION_BROWSER_BRIDGE). Escuta só em 127.0.0.1 e só
    /// grava capturas no vault; desligada por padrão.
    pub browser_bridge: bool,
    /// F19.07: porta da ponte da extensão (ORION_BROWSER_BRIDGE_PORT), de 1024 a 65535.
    pub browser_bridge_port: u16,
    /// F22.01/F22.04: ponte da casa (ORION_HOME_BRIDGE): escuta só no IP do Tailscale deste PC, para os
    /// seus outros PCs (sincronia de fatos) e os atalhos do celular, cada um com código próprio. Desligada.
    pub home_bridge: bool,
    /// F22: porta da ponte da casa (ORION_HOME_BRIDGE_PORT), de 1024 a 65535.
    pub home_bridge_port: u16,
    /// F22.03: gateway da skill privada da Alexa (ORION_ALEXA_GATEWAY), só em 127.0.0.1, exposto pelo
    /// Tailscale Funnel. Desligado.
    pub alexa_gateway: bool,
    /// F22.03: porta do gateway da Alexa (ORION_ALEXA_PORT).
    pub alexa_port: u16,
    /// F22.03: id da sua skill (`amzn1.ask.skill.…`); pedido de outra skill é recusado.
    pub alexa_skill_id: String,
    /// F22.03: perguntas ao Orion pela Alexa, num turno só de leitura (ORION_ALEXA_QUESTIONS). Desligado:
    /// quem estiver perto do Echo pode perguntar.
    pub alexa_questions: bool,
    /// F22.02: endereço do Home Assistant (ORION_HOME_ASSISTANT_URL); o token fica no cofre do sistema.
    pub home_assistant_url: String,
    /// F22.05: ler as notificações do celular que chegam pelo Phone Link (ORION_PHONE_LINK). Desligado.
    pub phone_link: bool,
    /// ORION_INJECTION_GUARD: classificador de injeção de prompt no conteúdo externo (ligado por padrão).
    pub injection_guard: bool,
    /// ORION_INJECTION_MODEL: pasta com `model_quantized.onnx` e `tokenizer.json` do ModernBERT (F04.09). Vazio = `<recursos>/injection`.
    pub injection_model: Option<PathBuf>,
    pub capture_folder: String,
    pub briefing_at: String,
    /// F12.07: previsão do tempo de `weather_city` no briefing (Open-Meteo; opt-in).
    pub briefing_weather: bool,
    /// F15.09: depois do briefing da manhã, a versão em áudio, narrada pela voz instalada no computador
    /// (sem rede; opt-in).
    pub briefing_audio: bool,
    /// F15.09: nome da voz do sistema para o briefing em áudio; vazio escolhe uma voz pt-BR masculina.
    pub briefing_audio_voice: String,
    /// F26.04: baixar de novo a base RustSec da auditoria de dependências quando passar de uma semana
    /// (destino fixo no GitHub; opt-in). Verificar não usa rede e roda sempre.
    pub deps_auto_update: bool,
    pub briefing_calendar_email: String,
    pub briefing_calendar_tool: String,
    /// F26.02 (ORION_AUTOMELHORIA_PRS): o Orion abre PRs de automelhoria sozinho (desligado por padrão; a
    /// chave da página Automelhoria vale mais que esta).
    pub automelhoria_prs: bool,
    /// ORION_AUTOMELHORIA_AGENTE: CLI que escreve a mudança (`claude` ou `codex`).
    pub automelhoria_agente: String,
    /// ORION_AUTOMELHORIA_MAX_PRS: PRs de automelhoria abertos ao mesmo tempo, no máximo.
    pub automelhoria_max_prs: u32,
    pub repos: Vec<PathBuf>,
    pub clipboard_days: u32,
    pub command_history: bool,
    pub telegram_voice_reply: bool,
    /// ORION_TELEGRAM_EVENTS: tipos de aviso que vão ao Telegram (vírgulas). Vazio = todos (F04.31).
    pub telegram_events: String,
    /// ORION_TELEGRAM_ENABLED: interruptor das Configurações. Desligado, o bot não sobe mesmo com token.
    pub telegram_enabled: bool,
    pub screen_memory: bool,
    pub screen_interval_s: u64,
    pub screen_retention_days: i64,
    pub screen_exclude: String,
    pub screen_allow_unknown_title: bool,
    pub screen_ocr_langs: String,
    pub sleep_at: String,
    /// ORION_NIGHT_SUMMARY: resumo da noite do vault pelo modelo local, com o PC parado (desligado por padrão).
    pub night_summary: bool,
    /// ORION_NIGHT_SUMMARY_AT: a partir de quando a janela de 6 h do resumo da noite abre (HH:MM).
    pub night_summary_at: String,
    pub weekly_ai: bool,
    pub research_at: String,
    /// F23.11: lembrete de água a cada N minutos, das 8h às 22h; 0 desliga (opt-in).
    pub water_every_min: u32,
    /// F23.11: hora de dormir (HH:MM); vazio desliga. O aviso sai 30 min antes.
    pub bedtime_at: String,
    /// F12.04: acorda o PC suspenso para agendamentos e lembretes (Agendador do Windows; opt-in).
    pub wake_pc: bool,
    pub research_topics: String,
    pub consolidate: bool,
    pub quota_gateway_dia: i64,
    pub quota_groq_dia: i64,
    pub quota_gemini_dia: i64,
    pub quota_brave_mes: i64,
    pub allow_paid: bool,
    pub gateway_down_min: u32,
    pub dnd_at: String,
    pub diary_at: String,
    pub weekly_review_at: String,
    pub focus_distractions: String,
    pub hotkeys: String,
    pub local_model: String,
    pub local_model_path: Option<PathBuf>,
    /// Modelo local na placa de vídeo (padrão ligado). Quantas camadas vão para a GPU é conta do gerente de
    /// VRAM pela memória livre; o que não cabe roda na CPU.
    pub local_model_gpu: bool,
    /// F03.14: minutos que o modelo local fica carregado depois da resposta (0 = descarrega na hora).
    pub local_model_keep_min: u32,
    /// F03.28: ORION_LOCAL_MODEL_TOOLS (padrão ligado): o modelo embutido recebe as ferramentas do turno,
    /// com as mesmas aprovações; desligado, é reserva só de texto. Só vale com modelo ChatML (Qwen, Hermes).
    pub local_model_tools: bool,
    /// F03.27: ORION_LOCAL_VISION_MODEL e ORION_LOCAL_VISION_MMPROJ, o modelo de visão deste computador
    /// (Moondream 2 ou MiniCPM-V em GGUF) e o projetor de imagem dele. Só vale com os dois.
    pub local_vision_model: Option<PathBuf>,
    pub local_vision_mmproj: Option<PathBuf>,
    /// ORION_VISION_OFFLINE: imagens nunca saem do computador; só o modelo de visão local responde.
    pub vision_offline: bool,
    /// ORION_ORDEM_POR_TIPO (F03.04): ordem dos provedores por tipo de pedido, em JSON, por exemplo
    /// `{"pesado":["gemini","groq"]}`. Tipos: `rapido`, `pesado` e `visao`. Sem `ORION_PROVEDORES`
    /// no `.env`, a ordem escolhida em Configurações (guardada no banco) vale por cima desta.
    pub ordem_por_tipo: std::collections::BTreeMap<String, Vec<String>>,
    pub local_url: String,
    pub compact_at: usize,
    pub ocr_max_pages: u32,
    pub ocr_langs: String,
    pub rerank: bool,
    /// Esquecimento suave das conversas na busca (REGRAS.md: conversa antiga pesa menos, nada some).
    pub memory_soft_forgetting: bool,
    /// F26.05: `ORION_AUTOMELHORIA_INTELIGENCIA=0` desliga a automelhoria de inteligência ao subir.
    pub self_tuning: bool,
    pub rerank_model_dir: String,
    pub screen_exclude_apps: String,
    pub embed_api_key: String,
    pub embed_model: String,
    pub embed_dim: usize,
    /// Modo offline (F27.02, `ORION_OFFLINE`): nenhum byte sai do computador. Ver [`Settings::aplicar_offline`].
    pub offline: bool,
}

/// Leitor das variáveis: o ambiente vence o `.env`.
struct Env(HashMap<String, String>);

/// Padrões da instalação, limitados a 64 KiB (REGRAS.md: opt-in não liga sozinho).
pub(crate) fn local_defaults(explicit: Option<&Path>) -> Option<serde_json::Map<String, Value>> {
    let path = explicit.map(Path::to_path_buf)
        .or_else(|| std::env::var_os("ORION_LOCAL_CONFIG").map(PathBuf::from))
        .or_else(|| {
            let manifest = std::env::current_exe().ok()?.parent()?.join("orion-install.json");
            let file = std::fs::File::open(manifest).ok()?;
            use std::io::Read;
            let mut bytes = Vec::new();
            file.take(65537).read_to_end(&mut bytes).ok()?;
            if bytes.len() > 65536 { return None; }
            let manifest: Value = serde_json::from_slice(&bytes).ok()?;
            Some(PathBuf::from(manifest["data_dir"].as_str()?).join("orion-local.json"))
        })?;
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(65537).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 65536 { return None; }
    serde_json::from_slice::<Value>(&bytes).ok()?.as_object().cloned()
}

impl Env {
    fn carregar(dotenv: Option<&Path>) -> Self {
        let mut m: HashMap<String, String> = HashMap::new();
        let arq = dotenv.map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(".env"));
        if let Ok(it) = dotenvy::from_path_iter(&arq) {
            for (k, v) in it.flatten() {
                m.insert(k.to_uppercase(), v);
            }
        }
        for (k, v) in std::env::vars() {
            m.insert(k.to_uppercase(), v);
        }
        // REGRAS.md: opt-in não liga sozinho. Só escolhas concluídas do orion-setup viram padrões.
        let installed = m.get("ORION_LOCAL_CONFIG").map(PathBuf::from);
        if let Some(values) = local_defaults(installed.as_deref()) {
            for key in ["ORION_DATA_DIR", "ORION_LOCAL_MODEL_PATH", "ORION_LOCAL_MODEL_GPU", "ORION_LOCAL_STT_MODEL", "ORION_LOCAL_STT_GPU", "ORION_VOICE_ENABLED", "ORION_VOICE_BARGE_IN", "ORION_WAKE_ENABLED", "ORION_WAKE_ENGINE", "ORION_CLAP_ENABLED", "ORION_WAKE_MODEL", "ORION_WAKE_THRESHOLD", "ORION_OBJECT_MODEL"] {
                if let Some(value) = values.get(key) {
                    let value = value.as_str().map(String::from).unwrap_or_else(|| value.to_string());
                    m.entry(key.into()).or_insert(value);
                }
            }
        }
        let dados = m.get("ORION_DATA_DIR").map(PathBuf::from).unwrap_or_else(user_data_dir);
        if let Some(p) = crate::onboarding::Profile::load(&dados).unwrap_or(None) {
            let mut values = vec![("ORION_AUTH_USER", p.user), ("ORION_SEED_DEFAULT_PASSWORD", "false".into()), ("ORION_BACKUP_KEEP", "7".into()), ("ORION_TELEGRAM_2FA", p.telegram_2fa.to_string()), ("ORION_TELEGRAM_ALLOWED_USERS", p.telegram_users.iter().map(i64::to_string).collect::<Vec<_>>().join(","))];
            for (key, path) in [("ORION_VAULT_DIR", p.vault), ("ORION_BACKUP_DIR", None::<PathBuf>)] {
                if let Some(path) = path { values.push((key, path.to_string_lossy().into_owned())); }
            }
            if let Some(path) = p.projects { values.push(("ORION_REPOS", serde_json::to_string(&vec![path]).unwrap())); }
            // F10.23: JSON (o `str_list` aceita) para que vírgula num nome de pasta não parta o caminho
            if !p.trusted.is_empty() { values.push(("ORION_EXTRA_SAFE_ROOTS", serde_json::to_string(&p.trusted).unwrap())); }
            if !p.blocked.is_empty() { values.push(("ORION_BLOCKED_ROOTS", serde_json::to_string(&p.blocked).unwrap())); }
            for (key, value) in values { m.entry(key.into()).or_insert(value); }
        }
        Env(m)
    }

    fn raw(&self, nome: &str) -> Option<&str> {
        self.0.get(&format!("ORION_{}", nome.to_uppercase())).map(String::as_str)
    }

    fn s(&self, nome: &str, padrao: &str) -> String {
        self.raw(nome).map(String::from).unwrap_or_else(|| padrao.into())
    }

    fn b(&self, nome: &str, padrao: bool) -> R<bool> {
        match self.raw(nome).map(|v| v.trim().to_lowercase()) {
            None => Ok(padrao),
            Some(v) => match v.as_str() {
                "1" | "true" | "t" | "yes" | "y" | "on" => Ok(true),
                "0" | "false" | "f" | "no" | "n" | "off" => Ok(false),
                _ => erro(format!("ORION_{}: booleano inválido", nome.to_uppercase())),
            },
        }
    }

    fn num<T: std::str::FromStr + PartialOrd + Copy + std::fmt::Display>(&self, nome: &str, padrao: T, min: Option<T>, max: Option<T>) -> R<T> {
        let v = match self.raw(nome) {
            None => padrao,
            Some(t) => t.trim().parse().map_err(|_| ConfigError(format!("ORION_{}: número inválido", nome.to_uppercase())))?,
        };
        if min.is_some_and(|m| v < m) || max.is_some_and(|m| v > m) {
            return erro(format!("ORION_{}: fora do intervalo", nome.to_uppercase()));
        }
        Ok(v)
    }

    /// Caminho opcional: vazio vira "não definido" (senão indexaria a pasta atual).
    fn path_opt(&self, nome: &str) -> Option<PathBuf> {
        self.raw(nome).map(str::trim).filter(|v| !v.is_empty()).map(PathBuf::from)
    }

    fn json_list(&self, nome: &str) -> R<Vec<Value>> {
        match self.raw(nome).map(str::trim).filter(|v| !v.is_empty()) {
            None => Ok(vec![]),
            Some(t) => serde_json::from_str(t).map_err(|e| ConfigError(format!("ORION_{}: {e}", nome.to_uppercase()))),
        }
    }

    fn str_list(&self, nome: &str, padrao: Vec<String>, sep: char) -> R<Vec<String>> {
        match self.raw(nome).map(str::trim) {
            None => Ok(padrao),
            Some(t) if t.starts_with('[') => serde_json::from_str(t).map_err(|e| ConfigError(format!("ORION_{}: {e}", nome.to_uppercase()))),
            Some(t) => Ok(t.split(sep).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()),
        }
    }
}

/// Tipos de pedido que aceitam ordem própria de provedores (F03.04).
pub const TIPOS_COM_ORDEM: [&str; 3] = ["rapido", "pesado", "visao"];

/// `ORION_ORDEM_POR_TIPO`: só tipos conhecidos e ids de provedor válidos, sem repetir.
pub fn ordem_por_tipo(texto: &str) -> R<std::collections::BTreeMap<String, Vec<String>>> {
    let bruto: std::collections::BTreeMap<String, Vec<String>> = serde_json::from_str(texto).map_err(|e| ConfigError(format!("ORION_ORDEM_POR_TIPO: {e}")))?;
    let mut out = std::collections::BTreeMap::new();
    for (tipo, ids) in bruto {
        if !TIPOS_COM_ORDEM.contains(&tipo.as_str()) {
            return erro(format!("ORION_ORDEM_POR_TIPO: tipo desconhecido {tipo:?} (use rapido, pesado ou visao)"));
        }
        let mut lista: Vec<String> = vec![];
        for id in ids {
            let id = id.trim().to_lowercase();
            if id.is_empty() || id.len() > 24 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return erro("ORION_ORDEM_POR_TIPO: id de provedor inválido");
            }
            if !lista.contains(&id) {
                lista.push(id);
            }
        }
        if !lista.is_empty() {
            out.insert(tipo, lista);
        }
    }
    Ok(out)
}

/// O modelo de visão local só existe com o modelo e o projetor (F03.27).
pub fn visao_local(s: &Settings) -> Option<(PathBuf, PathBuf)> {
    Some((s.local_vision_model.clone()?, s.local_vision_mmproj.clone()?))
}

fn hora(nome: &str, v: String, msg: &str) -> R<String> {
    let v = v.trim().to_string();
    if !v.is_empty() && !HHMM.is_match(&v) {
        return erro(format!("{msg} ({nome})"));
    }
    Ok(v)
}

impl Settings {
    /// Lê o ambiente e o `.env` da pasta atual.
    pub fn load() -> R<Self> {
        Self::from_env(&Env::carregar(None))
    }

    fn from_env(e: &Env) -> R<Self> {
        let provedores = parse_provedores(&e.s("provedores", "")).map_err(ConfigError)?;
        let admin_token = e.s("admin_token", "");
        if !admin_token.is_empty() && admin_token.chars().count() < 16 {
            return erro("ORION_ADMIN_TOKEN precisa de 16+ caracteres");
        }
        let telegram_allowed_users: Vec<i64> = match e.raw("telegram_allowed_users").map(str::trim) {
            None | Some("") => vec![],
            Some(t) if t.starts_with('[') => serde_json::from_str(t).map_err(|e| ConfigError(format!("ORION_TELEGRAM_ALLOWED_USERS: {e}")))?,
            Some(t) => t
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(|x| x.parse().map_err(|_| ConfigError("ORION_TELEGRAM_ALLOWED_USERS: id inválido".into())))
                .collect::<R<_>>()?,
        };
        let repos = match e.raw("repos").map(str::trim) {
            None | Some("") => vec![],
            Some(t) if t.starts_with('[') => {
                serde_json::from_str::<Vec<String>>(t).map_err(|e| ConfigError(format!("ORION_REPOS: {e}")))?.into_iter().map(PathBuf::from).collect()
            }
            Some(t) => t.replace('\n', ";").split(';').map(str::trim).filter(|x| !x.is_empty()).map(PathBuf::from).collect(),
        };
        let capture_folder = {
            let v = e.s("capture_folder", "00 Inbox").trim().to_string();
            let partes: Vec<&str> = v.split(['/', '\\']).collect();
            if v.is_empty() || v.starts_with(['/', '\\', '~']) || Path::new(&v).is_absolute() || partes.contains(&"..") || v.contains(':') {
                return erro("ORION_CAPTURE_FOLDER precisa ser uma pasta relativa do vault (ex.: 00 Inbox)");
            }
            v.trim_end_matches(['/', '\\']).to_string()
        };
        let dnd_at = e.s("dnd_at", "").trim().replace(' ', "");
        if !dnd_at.is_empty() && !DND.is_match(&dnd_at) {
            return erro("ORION_DND_AT precisa ser HH:MM-HH:MM (ex.: 22:30-07:00)");
        }
        // REGRAS.md: palmas só abrem; nunca aprovam nem executam. Valor antigo (`abrir_e_ouvir`,
        // `rotina:<nome>`) vira `abrir` com aviso, sem impedir o Orion de subir.
        let mut clap_action = e.s("clap_action", "abrir").trim().to_string();
        if clap_action != "abrir" {
            tracing::warn!("ORION_CLAP_ACTION={clap_action:?} ignorado: as palmas só abrem o Orion (usando 'abrir')");
            clap_action = "abrir".into();
        }
        let local_url = e.s("local_url", "http://127.0.0.1:11434/v1").trim().to_string();
        {
            // REGRAS.md: modelo local só neste computador, sob as mesmas aprovações; o endereço só aceita loopback
            let u = url::Url::parse(&local_url).map_err(|_| ConfigError("ORION_LOCAL_URL inválida".into()))?;
            let h = u.host_str().unwrap_or("").trim_matches(['[', ']']).to_string();
            if !matches!(u.scheme(), "http" | "https") || !LOCAIS.contains(&h.as_str()) {
                return erro("ORION_LOCAL_URL só aceita 127.0.0.1, localhost ou ::1 (o modelo local é deste computador)");
            }
        }
        let log_level = e.s("log_level", "WARNING").to_uppercase();
        if !["DEBUG", "INFO", "WARN", "WARNING", "ERROR", "CRITICAL"].contains(&log_level.as_str()) {
            return erro(format!("log_level inválido: {log_level}"));
        }
        let host = e.s("host", "127.0.0.1");
        let allow_public_bind = e.b("allow_public_bind", false)?;
        if escuta_em_todas(&host) && !allow_public_bind {
            // REGRAS.md: bind só em 127.0.0.1
            return erro("host público recusado: o Orion só escuta em 127.0.0.1 (defina ORION_ALLOW_PUBLIC_BIND=true só se souber o que faz)");
        }
        let telegram_token = e.s("telegram_token", "");
        if !telegram_token.is_empty() && telegram_allowed_users.is_empty() {
            // REGRAS.md: Telegram com default-deny e aprovação só por botão
            return erro("ORION_TELEGRAM_TOKEN exige ORION_TELEGRAM_ALLOWED_USERS: sem lista de usuários o bot não sobe (default-deny)");
        }
        let wake_engine = e.s("wake_engine", "whisper");
        if !["whisper", "openwakeword", "vosk"].contains(&wake_engine.as_str()) {
            return erro("ORION_WAKE_ENGINE: whisper, openwakeword ou vosk");
        }
        let wake_vad = e.s("wake_vad", "silero");
        if !["silero", "energia"].contains(&wake_vad.as_str()) {
            return erro("ORION_WAKE_VAD: silero ou energia");
        }
        let research = match e.raw("research").map(str::trim).filter(|v| !v.is_empty()) {
            None => serde_json::json!({"enabled": false, "secret_ref": "ORION_RESEARCH_BRAVE_KEY"}),
            Some(t) => serde_json::from_str(t).map_err(|e| ConfigError(format!("ORION_RESEARCH: {e}")))?,
        };
        let data_dir = e.path_opt("data_dir").unwrap_or_else(user_data_dir);
        let auth_user = e.raw("auth_user").map(str::to_owned).or_else(|| {
            // Instalações anteriores preservam a conta existente (REGRAS.md: portabilidade).
            let conn = orion_store::rusqlite::Connection::open_with_flags(data_dir.join("auth.db"), orion_store::rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
            let mut statement = conn.prepare("SELECT user FROM credential LIMIT 2").ok()?;
            let users = statement.query_map([], |row| row.get::<_, String>(0)).ok()?.collect::<Result<Vec<_>, _>>().ok()?;
            (users.len() == 1).then(|| users[0].clone())
        }).unwrap_or_else(|| "admin".into());
        let mut s = Settings {
            host,
            port: e.num("port", 8000u16, Some(1), None)?,
            allow_public_bind,
            data_dir,
            log_level,
            log_json: e.b("log_json", true)?,
            log_retention_days: e.num("log_retention_days", 30u32, Some(1), Some(3650))?,
            lock_on_screen_lock: e.b("lock_on_screen_lock", true)?,
            lock_exit: e.b("lock_exit", false)?,
            approval_ttl_s: e.num("approval_ttl_s", 600u64, Some(30), None)?,
            extra_safe_roots: e.str_list("extra_safe_roots", vec![], ',')?.into_iter().map(PathBuf::from).collect(),
            blocked_roots: e.str_list("blocked_roots", vec![], ',')?.into_iter().map(PathBuf::from).collect(),
            admin_token,
            auth_user,
            seed_default_password: e.b("seed_default_password", false)?,
            session_ttl_h: e.num("session_ttl_h", 168u64, Some(1), Some(24 * 90))?,
            cookie_secure: e.b("cookie_secure", false)?,
            audit_retention_days: e.num("audit_retention_days", 90i64, Some(1), None)?,
            providers_explicit: e.raw("provedores").is_some(),
            provedores,
            gateway_url: e.s("gateway_url", ""),
            gateway_model: e.s("gateway_model", ""),
            gateway_model_fast: e.s("gateway_model_fast", ""),
            gateway_model_heavy: e.s("gateway_model_heavy", ""),
            gateway_api_key: e.s("gateway_api_key", ""),
            allowed_hosts: e.str_list("allowed_hosts", vec!["127.0.0.1".into(), "localhost".into()], ',')?,
            skill_sources: e.json_list("skill_sources")?,
            mcp_connections: e.json_list("mcp_connections")?,
            research,
            desktop_tools: e.b("desktop_tools", false)?,
            web_tools: e.b("web_tools", false)?,
            nuvem: e.b("nuvem", false)?,
            codex_env: e.s("codex_env", ""),
            nuvem_dir: e.s("nuvem_dir", ""),
            vision_tools: e.b("vision_tools", false)?,
            vision_model: e.s("vision_model", ""),
            camera: e.b("camera", false)?,
            camera_device: e.num("camera_device", 0u32, Some(0), Some(16))?,
            camera_watch: e.b("camera_watch", false)?,
            // "vision" é a API gratuita do Gemini; "gemini" é a CLI (visao_cli::ordem)
            vision_order: e.s("vision_order", "vision,claude,codex,gemini,local"),
            object_model: e.path_opt("object_model"),
            face_model: e.path_opt("face_model"),
            translator_langs: e.s("translator_langs", "por+eng+spa"),
            presence_enabled: e.b("presence_enabled", false)?,
            presence_bt: e.s("presence_bt", ""),
            presence_away_min: e.num("presence_away_min", 10u32, Some(1), Some(240))?,
            presence_lock: e.b("presence_lock", false)?,
            presence_camera: e.b("presence_camera", false)?,
            presence_camera_away_s: e.num("presence_camera_away_s", 90u32, Some(30), Some(3600))?,
            subtitles: e.b("subtitles", false)?,
            subtitle_model: e.path_opt("subtitle_model"),
            subtitle_device: e.s("subtitle_device", ""),
            subtitle_overlay: e.b("subtitle_overlay", true)?,
            subtitle_translate: e.b("subtitle_translate", false)?,
            voice_hud: e.b("voice_hud", true)?,
            spotify_focus: e.s("spotify_focus", ""),
            weather_city: e.s("weather_city", "Marília"),
            search_api_key: e.s("search_api_key", ""),
            search_model: e.s("search_model", "gemini-2.5-flash"),
            brave_api_key: e.s("brave_api_key", ""),
            image_model: e.s("image_model", "gemini-2.5-flash-image"),
            image_api_key: e.s("image_api_key", ""),
            telegram_token,
            telegram_allowed_users,
            plugins_enabled: e.b("plugins_enabled", true)?,
            plugins_dir: e.path_opt("plugins_dir"),
            skills_enabled: e.b("skills_enabled", true)?,
            skills_dir: e.path_opt("skills_dir"),
            mcp_enabled: e.b("mcp_enabled", true)?,
            mcp_config: e.path_opt("mcp_config"),
            plugin_catalogs: e.s("plugin_catalogs", ""),
            mcp_index_at: e.num("mcp_index_at", 30usize, Some(1), Some(1000))?,
            transcribe_api_key: e.s("transcribe_api_key", ""),
            transcribe_url: e.s("transcribe_url", "https://api.groq.com/openai/v1"),
            transcribe_model: e.s("transcribe_model", "whisper-large-v3-turbo"),
            voice_enabled: e.b("voice_enabled", false)?,
            local_stt_model: e.path_opt("local_stt_model"),
            local_stt_gpu: e.b("local_stt_gpu", true)?,
            voice_barge_in: e.b("voice_barge_in", false)?,
            voice_aec_delay_ms: e.num("voice_aec_delay_ms", 40i32, Some(0), Some(500))?,
            transcribe_groq_fallback: e.b("transcribe_groq_fallback", false)?,
            transcribe_provider: match e.s("transcribe_provider", "groq").trim().to_lowercase().as_str() {
                p @ ("groq" | "deepgram" | "assemblyai" | "gladia" | "elevenlabs") => p.into(),
                _ => return erro("ORION_TRANSCRIBE_PROVIDER: use groq, deepgram, assemblyai, gladia ou elevenlabs".to_string()),
            },
            embed_provider: match e.s("embed_provider", "gemini").trim().to_lowercase().as_str() {
                p @ ("gemini" | "jina" | "voyage" | "cohere") => p.into(),
                _ => return erro("ORION_EMBED_PROVIDER: use gemini, jina, voyage ou cohere".to_string()),
            },
            rerank_provider: match e.s("rerank_provider", "").trim().to_lowercase().as_str() {
                p @ ("" | "jina" | "voyage" | "cohere") => p.into(),
                _ => return erro("ORION_RERANK_PROVIDER: use jina, voyage ou cohere (ou deixe vazio)".to_string()),
            },
            rerank_model: e.s("rerank_model", ""),
            image_provider: match e.s("image_provider", "gemini").trim().to_lowercase().as_str() {
                p @ ("gemini" | "stability" | "pollinations") => p.into(),
                _ => return erro("ORION_IMAGE_PROVIDER: use gemini, stability ou pollinations".to_string()),
            },
            voice_elevenlabs_voice: e.s("voice_elevenlabs_voice", orion_ai::servicos::ELEVENLABS_VOZ),
            telegram_2fa: e.b("telegram_2fa", false)?,
            telegram_events: e.s("telegram_events", ""),
            telegram_enabled: e.b("telegram_enabled", true)?,
            voice_speak: e.b("voice_speak", true)?,
            voice_tts_voice: e.s("voice_tts_voice", "pt-BR-AntonioNeural"),
            voice_tts_engine: match e.s("voice_tts_engine", "gemini").trim().to_lowercase().as_str() {
                "edge" => "edge".into(),
                "gemini" => "gemini".into(),
                "elevenlabs" => "elevenlabs".into(),
                // F28 voz: Piper, voz neural deste computador (precisa de ORION_VOICE_PIPER_MODEL)
                "piper" => "piper".into(),
                _ => return erro("ORION_VOICE_TTS_ENGINE: use gemini, elevenlabs, piper ou edge".to_string()),
            },
            voice_tts_budget_usd: e.num("voice_tts_budget_usd", 10.0f64, Some(0.0), Some(1000.0))?,
            wake_enabled: e.b("wake_enabled", false)?,
            wake_engine,
            wake_vad,
            wake_model: e.path_opt("wake_model"),
            wake_words: e.str_list("wake_words", vec!["orion".into(), "órion".into()], ',')?,
            wake_threshold: e.num("wake_threshold", 0.5f64, Some(0.0001), Some(0.9999))?,
            wake_device: e.s("wake_device", ""),
            wake_beep: e.b("wake_beep", true)?,
            wake_silence_s: e.num("wake_silence_s", 1.0f64, Some(0.3), Some(5.0))?,
            wake_max_s: e.num("wake_max_s", 15.0f64, Some(3.0), Some(60.0))?,
            wake_max_per_hour: e.num("wake_max_per_hour", 30u32, Some(1), Some(600))?,
            clap_enabled: e.b("clap_enabled", false)?,
            clap_ratio: e.num("clap_ratio", 6.0f64, Some(2.0), Some(60.0))?,
            clap_action,
            clap_max_per_hour: e.num("clap_max_per_hour", 20u32, Some(1), Some(600))?,
            voice_live_enabled: e.b("voice_live_enabled", false)?,
            voice_live_model: e.s("voice_live_model", "gemini-2.5-flash-native-audio-latest"),
            voice_live_voice: e.s("voice_live_voice", "Charon"),
            voice_live_api_key: e.s("voice_live_api_key", ""),
            voice_live_max_min: e.num("voice_live_max_min", 20u32, Some(1), Some(60))?,
            live_mode_enabled: e.b("live_mode_enabled", false)?,
            live_mode_minutes: e.num("live_mode_minutes", crate::ao_vivo::DURACAO_PADRAO_MIN, Some(1), Some(crate::ao_vivo::DURACAO_MAX_MIN))?,
            live_mode_programs: e.s("live_mode_programs", crate::ao_vivo::permissoes::PROGRAMAS_PADRAO),
            live_mode_agent: e.s("live_mode_agent", "auto"),
            live_mode_model: e.s("live_mode_model", ""),
            live_mode_voice: e.b("live_mode_voice", true)?,
            live_mode_speak: e.b("live_mode_speak", true)?,
            live_mode_partial: e.b("live_mode_partial", true)?,
            live_mode_confirm: e.b("live_mode_confirm", false)?,
            live_mode_exclusions: e.b("live_mode_exclusions", false)?,
            live_mode_agent_full: e.b("live_mode_agent_full", true)?,
            // F28 voz
            live_mode_stt: match e.s("live_mode_stt", "whisper").trim().to_lowercase().as_str() {
                m @ ("whisper" | "parakeet") => m.into(),
                _ => return erro("ORION_LIVE_MODE_STT: use whisper ou parakeet".to_string()),
            },
            live_mode_parakeet_dir: e.path_opt("live_mode_parakeet_dir"),
            live_mode_tts: match e.s("live_mode_tts", "piper").trim().to_lowercase().as_str() {
                m @ ("piper" | "orion") => m.into(),
                _ => return erro("ORION_LIVE_MODE_TTS: use piper ou orion".to_string()),
            },
            voice_piper_model: e.path_opt("voice_piper_model"),
            live_mode_bench_log: e.b("live_mode_bench_log", false)?,
            live_mode_frame_cache: e.b("live_mode_frame_cache", true)?,
            live_mode_watch: e.b("live_mode_watch", false)?,
            live_mode_auto_resume: e.b("live_mode_auto_resume", false)?,
            live_mode_eyes: e.b("live_mode_eyes", false)?,
            live_mode_eyes_url: e.s("live_mode_eyes_url", crate::ao_vivo::olhos::URL_PADRAO),
            live_mode_eyes_api: e.s("live_mode_eyes_api", "ollama"),
            live_mode_eyes_model: e.s("live_mode_eyes_model", crate::ao_vivo::olhos::MODELO_PADRAO),
            live_mode_pointer: e.b("live_mode_pointer", false)?,
            live_mode_pointer_url: e.s("live_mode_pointer_url", crate::ao_vivo::dexter::URL_PADRAO),
            tone_directness: e.num("tone_directness", 2u8, Some(0), Some(4))?,
            tone_formality: e.num("tone_formality", 2u8, Some(0), Some(4))?,
            tone_custom: e.s("tone_custom", "").trim().to_string(),
            jobs_enabled: e.b("jobs_enabled", true)?,
            jobs_tick_s: e.num("jobs_tick_s", 30.0f64, Some(1.0), None)?,
            game_mode: e.b("game_mode", false)?,
            game_processes: e.str_list("game_processes", vec![], ',')?,
            meetings: e.b("meetings", false)?,
            backup_dir: e.path_opt("backup_dir"),
            backup_keep: e.num("backup_keep", 7usize, Some(1), None)?,
            subagents_max: e.num("subagents_max", 2usize, Some(1), Some(4))?,
            vault_dir: e.path_opt("vault_dir"),
            vault_diario: e.b("vault_diario", false)?,
            self_improve_repo: e.path_opt("automelhoria_repo"),
            vault_sync: e.b("vault_sync", true)?,
            browser_bridge: e.b("browser_bridge", false)?,
            browser_bridge_port: e.num("browser_bridge_port", crate::captura_navegador::PORTA_PADRAO, Some(1024), None)?,
            home_bridge: e.b("home_bridge", false)?,
            home_bridge_port: e.num("home_bridge_port", crate::casa::PORTA_PONTE, Some(1024), None)?,
            alexa_gateway: e.b("alexa_gateway", false)?,
            alexa_port: e.num("alexa_port", crate::casa::PORTA_ALEXA, Some(1024), None)?,
            alexa_skill_id: e.s("alexa_skill_id", "").trim().to_string(),
            alexa_questions: e.b("alexa_questions", false)?,
            home_assistant_url: e.s("home_assistant_url", "").trim().to_string(),
            phone_link: e.b("phone_link", false)?,
            injection_guard: e.b("injection_guard", true)?,
            injection_model: e.path_opt("injection_model"),
            capture_folder,
            briefing_at: hora("ORION_BRIEFING_AT", e.s("briefing_at", ""), "precisa estar no formato HH:MM (ex.: 07:30)")?,
            briefing_weather: e.b("briefing_weather", false)?,
            briefing_audio: e.b("briefing_audio", false)?,
            briefing_audio_voice: e.s("briefing_audio_voice", ""),
            deps_auto_update: e.b("deps_auto_update", false)?,
            briefing_calendar_email: e.s("briefing_calendar_email", ""),
            briefing_calendar_tool: e.s("briefing_calendar_tool", "google__get_events"),
            automelhoria_prs: e.b("automelhoria_prs", false)?,
            automelhoria_agente: {
                let a = e.s("automelhoria_agente", "claude").trim().to_lowercase();
                if !crate::automelhoria_pr::gerador::AGENTES.contains(&a.as_str()) {
                    return erro("ORION_AUTOMELHORIA_AGENTE precisa ser claude ou codex");
                }
                a
            },
            automelhoria_max_prs: e.num("automelhoria_max_prs", 3u32, Some(1), Some(10))?,
            repos,
            clipboard_days: e.num("clipboard_days", 0u32, Some(0), Some(90))?,
            command_history: e.b("command_history", false)?,
            telegram_voice_reply: e.b("telegram_voice_reply", false)?,
            screen_memory: e.b("screen_memory", false)?,
            screen_interval_s: e.num("screen_interval_s", 5u64, Some(5), Some(3600))?,
            screen_retention_days: e.num("screen_retention_days", 7i64, Some(1), Some(90))?,
            screen_exclude: e
                .s("screen_exclude", "senha;password;passwd;banco;bank;bitwarden;1password;keepass;lastpass;nubank;login;token;pix;cartão;cartao;cpf"),
            screen_allow_unknown_title: e.b("screen_allow_unknown_title", false)?,
            screen_ocr_langs: e.s("screen_ocr_langs", "por+eng"),
            sleep_at: e.s("sleep_at", ""),
            night_summary: e.b("night_summary", false)?,
            night_summary_at: e.s("night_summary_at", "03:00"),
            weekly_ai: e.b("weekly_ai", false)?,
            research_at: e.s("research_at", ""),
            water_every_min: e.num("water_every_min", 0u32, Some(0), Some(600))?,
            bedtime_at: e.s("bedtime_at", ""),
            wake_pc: e.b("wake_pc", false)?,
            research_topics: e.s(
                "research_topics",
                "MCP (Model Context Protocol) segurança e novidades; Pix e Open Finance (regras do Banco Central); LLMs locais e on-device",
            ),
            consolidate: e.b("consolidate", true)?,
            quota_gateway_dia: e.num("quota_gateway_dia", 1000i64, Some(0), None)?,
            quota_groq_dia: e.num("quota_groq_dia", 2000i64, Some(0), None)?,
            quota_gemini_dia: e.num("quota_gemini_dia", 1000i64, Some(0), None)?,
            quota_brave_mes: e.num("quota_brave_mes", 1000i64, Some(0), None)?,
            allow_paid: e.b("allow_paid", false)?,
            gateway_down_min: e.num("gateway_down_min", 10u32, Some(1), Some(1440))?,
            dnd_at,
            diary_at: hora("ORION_DIARY_AT", e.s("diary_at", ""), "ORION_DIARY_AT e ORION_WEEKLY_REVIEW_AT precisam ser HH:MM")?,
            weekly_review_at: hora("ORION_WEEKLY_REVIEW_AT", e.s("weekly_review_at", ""), "ORION_DIARY_AT e ORION_WEEKLY_REVIEW_AT precisam ser HH:MM")?,
            focus_distractions: e.s("focus_distractions", ""),
            hotkeys: e.s("hotkeys", "").trim().to_string(),
            local_model: e.s("local_model", ""),
            local_model_path: e.path_opt("local_model_path"),
            local_model_gpu: e.b("local_model_gpu", true)?,
            local_model_keep_min: e.num("local_model_keep_min", 0u32, Some(0), Some(60))?,
            local_model_tools: e.b("local_model_tools", true)?,
            local_vision_model: e.path_opt("local_vision_model"),
            local_vision_mmproj: e.path_opt("local_vision_mmproj"),
            vision_offline: e.b("vision_offline", false)?,
            ordem_por_tipo: match e.raw("ordem_por_tipo").map(str::trim).filter(|v| !v.is_empty()) {
                None => Default::default(),
                Some(t) => ordem_por_tipo(t)?,
            },
            local_url,
            compact_at: e.num("compact_at", 40usize, Some(0), Some(1000))?,
            ocr_max_pages: e.num("ocr_max_pages", 50u32, Some(0), Some(200))?,
            ocr_langs: e.s("ocr_langs", "por+eng"),
            rerank: e.b("rerank", false)?,
            memory_soft_forgetting: e.b("memory_soft_forgetting", false)?,
            self_tuning: e.b("automelhoria_inteligencia", true)?,
            rerank_model_dir: e.s("rerank_model_dir", ""),
            screen_exclude_apps: e.s("screen_exclude_apps", "KeePassXC;1Password;Bitwarden;KeePass;LastPass;Authy"),
            embed_api_key: e.s("embed_api_key", ""),
            embed_model: e.s("embed_model", "gemini-embedding-001"),
            embed_dim: e.num("embed_dim", 768usize, Some(64), Some(3072))?,
            offline: e.b("offline", false)?,
        };
        if s.offline {
            s.aplicar_offline();
        }
        Ok(s)
    }

    /// F27.02: no modo offline, desliga tudo que manda dado para fora: provedores de nuvem (sobra o
    /// modelo local), Telegram, ferramentas web, nuvem e CLIs, voz na nuvem (fala, voz ao vivo e
    /// transcrição por provedor), embeddings e rerank remotos, imagem por provedor, servidores MCP,
    /// catálogo de plugins, sincronização do vault, tempo no briefing e pesquisa noturna. O que
    /// roda só no computador (modelo local, Whisper, OCR, câmera local, memória) continua. A
    /// barreira em `orion_ai::rede` recusa o que escapar disto.
    pub fn aplicar_offline(&mut self) {
        self.provedores.clear();
        let gateway_local = url::Url::parse(&self.gateway_url).ok().and_then(|u| u.host_str().map(orion_ai::rede::host_local)).unwrap_or(false);
        if !gateway_local {
            self.gateway_url.clear();
            self.gateway_api_key.clear();
        }
        self.web_tools = false;
        self.nuvem = false;
        self.telegram_enabled = false;
        self.telegram_2fa = false;
        self.telegram_voice_reply = false;
        self.vault_sync = false;
        // F22: a ponte da casa e a Alexa passam pela internet (Tailscale, Funnel, certificado da Amazon)
        self.home_bridge = false;
        self.alexa_gateway = false;
        self.briefing_weather = false;
        self.voice_speak = false;
        self.voice_live_enabled = false;
        // F28: offline, o agente do modo ao vivo fica nos modelos do Orion, e o gateway só chega aos locais
        self.live_mode_agent = "orion".into();
        self.transcribe_groq_fallback = false;
        self.transcribe_provider.clear();
        self.embed_provider.clear();
        self.rerank_provider.clear();
        self.image_provider.clear();
        self.mcp_enabled = false;
        self.mcp_connections.clear();
        self.plugin_catalogs.clear();
        self.research_at.clear();
        if let Some(o) = self.research.as_object_mut() {
            o.insert("enabled".into(), Value::Bool(false));
        }
    }

    /// Hosts permitidos que não são locais (Tailscale, curinga): só com login
    /// (REGRAS.md: acesso de fora só com login).
    pub fn hosts_de_fora(&self) -> Vec<String> {
        self.allowed_hosts.iter().filter(|h| !LOCAIS.contains(&h.as_str())).cloned().collect()
    }

    /// Logs cifrados (só existem com o banco cifrado).
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("orion.db")
    }

    /// Fora do banco da memória: o backup vai para a nuvem e não leva o hash da senha.
    pub fn auth_db_path(&self) -> PathBuf {
        self.data_dir.join("auth.db")
    }

    pub fn effective_mcp_config(&self) -> PathBuf {
        self.mcp_config.clone().unwrap_or_else(|| self.data_dir.join("mcp.json"))
    }

    pub fn effective_plugins_dir(&self) -> PathBuf {
        self.plugins_dir.clone().unwrap_or_else(|| self.data_dir.join("plugins"))
    }

    pub fn effective_catalog_dir(&self) -> PathBuf {
        self.data_dir.join("catalogo")
    }

    pub fn effective_skills_dir(&self) -> PathBuf {
        self.skills_dir.clone().unwrap_or_else(|| self.data_dir.join("skills"))
    }

    pub fn effective_backup_dir(&self) -> PathBuf {
        self.backup_dir.clone().unwrap_or_else(|| self.data_dir.join("backups"))
    }

    pub fn quotas(&self) -> orion_ai::costs::Quotas {
        orion_ai::costs::Quotas {
            gateway_dia: self.quota_gateway_dia,
            groq_dia: self.quota_groq_dia,
            gemini_dia: self.quota_gemini_dia,
            brave_mes: self.quota_brave_mes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padroes_respeitam_opt_in() {
        let dir = tempfile::tempdir().unwrap();
        let env = Env(HashMap::from([("ORION_DATA_DIR".to_string(), dir.path().to_string_lossy().into_owned())]));
        let s = Settings::from_env(&env).unwrap();
        // REGRAS.md: opt-in não liga sozinho. Sem configuração, palavra de ativação e palmas ficam
        // desligadas; o instalador grava ORION_WAKE_ENABLED/ORION_CLAP_ENABLED=true (decisão de 11/12/2026).
        assert!(!s.wake_enabled && !s.clap_enabled);
        assert_eq!(s.clap_action, "abrir");
        assert!(!s.voice_enabled && !s.screen_memory && !s.camera && !s.camera_watch && !s.vision_tools);
        assert!(!s.desktop_tools && !s.web_tools && !s.subtitles && !s.presence_enabled && !s.presence_camera && !s.nuvem);
        // F26.02: PR automático só com o seu sim
        assert!(!s.automelhoria_prs);
        // F25.05: detecção do modo jogo só com o seu sim (decisão de 19/12/2026)
        assert!(!s.game_mode);
        assert_eq!((s.automelhoria_agente.as_str(), s.automelhoria_max_prs), ("claude", 3));
        assert_eq!(s.host, "127.0.0.1");
        assert!(crate::visao_cli::ordem(&s.vision_order).contains(&"vision".to_string()));
    }

    /// F03.04 e F03.27: ordem por tipo e visão local começam vazias; a ordem só aceita tipo e id válidos.
    #[test]
    fn ordem_por_tipo_e_visao_local() {
        let dir = tempfile::tempdir().unwrap();
        let base = || HashMap::from([("ORION_DATA_DIR".to_string(), dir.path().to_string_lossy().into_owned())]);
        let s = Settings::from_env(&Env(base())).unwrap();
        assert!(s.ordem_por_tipo.is_empty() && !s.vision_offline && visao_local(&s).is_none());
        let mut v = base();
        v.insert("ORION_ORDEM_POR_TIPO".into(), r#"{"pesado":["Gemini","groq","gemini"],"visao":[]}"#.into());
        v.insert("ORION_LOCAL_VISION_MODEL".into(), "/m/moondream2.gguf".into());
        let s = Settings::from_env(&Env(v.clone())).unwrap();
        assert_eq!(s.ordem_por_tipo.len(), 1, "lista vazia não fica");
        assert_eq!(s.ordem_por_tipo["pesado"], ["gemini", "groq"]);
        assert!(visao_local(&s).is_none(), "sem projetor, sem visão local");
        v.insert("ORION_LOCAL_VISION_MMPROJ".into(), "/m/moondream2-mmproj.gguf".into());
        assert!(visao_local(&Settings::from_env(&Env(v.clone())).unwrap()).is_some());
        for ruim in [r#"{"lento":["groq"]}"#, r#"{"pesado":["../x"]}"#, r#"["groq"]"#] {
            v.insert("ORION_ORDEM_POR_TIPO".into(), ruim.into());
            assert!(Settings::from_env(&Env(v.clone())).is_err(), "{ruim}");
        }
    }

    /// F27.02: o modo offline desliga tudo que sai do computador, também o que as Configurações ligam.
    #[test]
    fn modo_offline_desliga_toda_saida() {
        let dir = tempfile::tempdir().unwrap();
        let mut vars: HashMap<String, String> = [
            ("ORION_DATA_DIR", dir.path().to_string_lossy().as_ref()),
            ("ORION_OFFLINE", "true"),
            ("ORION_WEB_TOOLS", "true"),
            ("ORION_NUVEM", "true"),
            ("ORION_VAULT_SYNC", "true"),
            ("ORION_BRIEFING_WEATHER", "true"),
            ("ORION_VOICE_SPEAK", "true"),
            ("ORION_TRANSCRIBE_GROQ_FALLBACK", "true"),
            ("ORION_EMBED_PROVIDER", "jina"),
            ("ORION_RERANK_PROVIDER", "cohere"),
            ("ORION_GATEWAY_URL", "https://api.groq.com/openai/v1"),
            ("ORION_PLUGIN_CATALOGS", "https://exemplo.com/indice.json"),
            ("ORION_RESEARCH_AT", "03:00"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let s = Settings::from_env(&Env(vars.clone())).unwrap();
        assert!(s.offline);
        assert!(!s.web_tools && !s.nuvem && !s.vault_sync && !s.briefing_weather && !s.voice_speak && !s.voice_live_enabled);
        assert!(!s.telegram_enabled && !s.telegram_2fa && !s.mcp_enabled && !s.transcribe_groq_fallback);
        assert!(s.provedores.is_empty() && s.gateway_url.is_empty() && s.embed_provider.is_empty() && s.rerank_provider.is_empty());
        assert!(s.plugin_catalogs.is_empty() && s.research_at.is_empty() && s.mcp_connections.is_empty());
        // o que as Configurações gravaram não fura o offline
        let mut prefs = crate::runtime_preferences::RuntimePreferences::from_settings(&s);
        prefs.voice_speak = true;
        prefs.briefing_weather = true;
        let mut t = s.clone();
        prefs.apply(&mut t);
        assert!(!t.voice_speak && !t.briefing_weather);
        // gateway de loopback (Ollama, LM Studio) continua
        vars.insert("ORION_GATEWAY_URL".into(), "http://127.0.0.1:11434/v1".into());
        assert_eq!(Settings::from_env(&Env(vars.clone())).unwrap().gateway_url, "http://127.0.0.1:11434/v1");
        // sem a opção, nada muda
        vars.remove("ORION_OFFLINE");
        let normal = Settings::from_env(&Env(vars)).unwrap();
        assert!(!normal.offline && normal.web_tools && normal.vault_sync);
    }

    /// F27.01: grafias de "todas as interfaces" que o resolvedor aceita não furam o bind local.
    #[test]
    fn bind_em_todas_as_interfaces_e_recusado_em_qualquer_grafia() {
        for h in ["", " 0.0.0.0 "] {
            assert!(escuta_em_todas(h), "{h:?}");
        }
        for h in ["0.0.0.0", "::", "0", "0.0", "0x0", "00", "::0", "[::]", "0:0:0:0:0:0:0:0"] {
            assert!(escuta_em_todas(h), "{h:?}");
            let dir = tempfile::tempdir().unwrap();
            let env = Env(HashMap::from([
                ("ORION_DATA_DIR".to_string(), dir.path().to_string_lossy().into_owned()),
                ("ORION_HOST".to_string(), h.to_string()),
            ]));
            assert!(Settings::from_env(&env).is_err(), "{h:?} deveria ser recusado");
        }
        for h in ["127.0.0.1", "localhost", "::1", "192.168.0.10", "meu-pc", "10.0.0.1", "0.0.0.1"] {
            assert!(!escuta_em_todas(h), "{h:?}");
        }
    }
}
