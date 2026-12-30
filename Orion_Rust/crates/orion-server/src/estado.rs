//! Estado do servidor: tudo que as rotas usam, montado uma vez na subida (o `lifespan` do
//! Python).

use orion_ai::costs::{cotas_de, Custos};
use orion_ai::delegate::Delegator;
use orion_ai::gateway::{Endpoint, CAMADA_LOCAL};
use orion_ai::secrets::get_secret;
use orion_ai::ChatGateway;
use orion_core::agent::{Agent, AgentConfig};
use orion_core::auth::AuthService;
use orion_core::config::Settings;
use orion_core::mcp_indice::Indice;
use orion_core::memory::compact::Compactor;
use orion_core::modos::Modos;
use orion_core::resultados::Library;
use orion_core::skills::{skill_tool, SkillCatalog};
use orion_core::tools::builtin::{default_registry, Opcoes};
use orion_core::tools::processes::{process_tools, ProcessManager};
use orion_core::tools::web::WebOpcoes;
use orion_policy::{ApprovalStore, PathGuard, PolicyEngine};
use orion_store::ops::Operations;
use orion_store::Store;
use parking_lot::RwLock;
use std::path::PathBuf;
use std::sync::Arc;

/// Reuniões do processo (F20.06): criadas na primeira montagem e reaproveitadas nas recargas.
pub fn reunioes_do_processo(deteccao: bool) -> Arc<orion_core::reunioes::Reunioes> {
    static R: std::sync::OnceLock<Arc<orion_core::reunioes::Reunioes>> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| Arc::new(orion_core::reunioes::Reunioes::new(deteccao, orion_core::reunioes::pasta_padrao()))).clone();
    r.definir_deteccao(deteccao);
    r
}

#[allow(dead_code)] // gateway, custos, delegator e processos alimentam o painel
pub struct AppState {
    pub audio:Arc<crate::native_resources::Audio>,
    pub caption_stop:parking_lot::Mutex<Option<Arc<dyn Fn()+Send+Sync>>>,
    pub background_jobs: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// F25.05: detecção do modo jogo e o laço que olha a janela em foco.
    pub modo_jogo: Arc<orion_core::modo_jogo::ModoJogo>,
    pub modo_jogo_fundo: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// F20.06: reuniões (detecção opt-in, gravação por clique e ata). Uma só por processo, para a gravação
    /// em andamento sobreviver à recarga das configurações.
    pub reunioes: Arc<orion_core::reunioes::Reunioes>,
    pub reunioes_fundo: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Rotina de sincronização do vault; encerrada junto com o núcleo.
    pub vault_sync_task: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Laços do relógio e da vigia de pastas das rotinas; param em `encerrar_fundo`.
    pub rotinas_fundo: parking_lot::Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// F26.04: auditoria contínua das dependências do Orion (base RustSec local).
    pub dependencias: Arc<orion_core::dependencias::Auditoria>,
    pub runtime_preferences: parking_lot::Mutex<orion_core::runtime_preferences::RuntimePreferences>,
    pub settings: Settings,
    pub tool_permissions: parking_lot::Mutex<orion_core::tool_permissions::ToolPermissions>,
    pub desktop_tool_names: Vec<String>,
    pub web_tool_names: Vec<String>,
    pub memory: Arc<Store>,
    pub policy: Arc<PolicyEngine>,
    pub started_at: f64,
    pub ops: Arc<Operations>,
    pub auth: Arc<AuthService>,
    pub two_factor: orion_core::two_factor::TwoFactor,
    /// `None` enquanto o gateway não está configurado.
    pub agent: Option<Arc<Agent>>,
    pub accounts: Option<Arc<orion_core::accounts::Accounts>>,
    pub ponte: Arc<orion_core::ponte::PonteHub>,
    pub imagens_ponte: Arc<orion_core::ponte::Imagens>,
    pub mcp_host: Option<Arc<orion_core::extensions::host::MCPHost>>,
    pub catalog: Option<Arc<orion_core::extensions::catalog::Catalog>>,
    pub calendar: Option<Arc<orion_core::calendar::Calendar>>,
    pub events: Option<Arc<orion_core::calendar_events::Events>>,
    pub file_plans: Option<Arc<orion_core::file_plans::FilePlans>>,
    /// Skills de extensões (pacotes de plugins e fontes `ORION_SKILL_SOURCES`), com escopo por turno.
    pub skill_runtime: Arc<orion_core::extensions::skill_runtime::SkillRuntime>,
    pub extensions: Option<Arc<orion_core::extensions::manager::PluginManager>>,
    pub gateway: Option<Arc<ChatGateway>>,
    pub biblioteca: Arc<Library>,
    /// Pânico e não perturbe (REGRAS.md: pânico é corte; não perturbe só segura).
    pub modos: Arc<Modos>,
    /// Cota gratuita (REGRAS.md: custo zero (sem API paga)).
    pub custos: Arc<Custos>,
    pub budget: Arc<orion_ai::budget::Budget>,
    pub delegator: Option<Arc<Delegator>>,
    pub processos: Option<Arc<ProcessManager>>,
    pub skills: Option<Arc<RwLock<SkillCatalog>>>,
    pub painel: Arc<orion_core::painel::Painel>,
    /// `None` com `ORION_JOBS_ENABLED=false`.
    pub jobs: Option<Arc<orion_core::jobs::JobRunner>>,
    /// `None` sem mcp.json, sem servidor habilitado ou sem gateway.
    pub mcp: Option<Arc<orion_core::mcp_client::McpManager>>,
    pub ler_depois: Arc<orion_core::ler_depois::LerDepois>,
    /// F21.02: pesquisa profunda (lê páginas e escreve o dossiê no vault). Só sai com as Ferramentas da web.
    pub pesquisa_profunda: Arc<orion_core::pesquisa_profunda::PesquisaProfunda>,
    /// F21.04: monitores de páginas (o laço `vigia_de_paginas` lê e avisa).
    pub monitores_web: Arc<orion_core::monitores_web::MonitoresWeb>,
    pub desfazer: orion_core::captura_rapida::Desfazer,
    pub export_credentials: Arc<orion_core::export_credentials::ExportCredentials>,
    pub export: Arc<orion_core::mcp_export::Export>,
    /// `None` sem agente, ORION_WEB_TOOLS ou vault.
    pub pesquisa: Option<Arc<orion_core::research::NightResearch>>,
    /// Memória da tela (REGRAS.md: memória da tela: só texto, local e com opt-in).
    pub tela: Option<Arc<orion_core::screen_memory::ScreenMemory>>,
    /// `None` sem token, sem usuários ou sem gateway.
    pub telegram: Option<Arc<orion_core::channels::telegram::TelegramChannel>>,
    pub financas: Arc<orion_core::vida::Financas>,
    /// Estudo (F24): cartões, revisões com FSRS e o modo tutor por conversa. Tudo local.
    pub study: Arc<orion_core::study::Study>,
    pub precos: Arc<orion_core::vida::Precos>,
    /// F23.05: diário reflexivo noturno (texto e humor no computador).
    pub diario: Arc<orion_core::diario::Diario>,
    /// F23.03: Google Calendar pela API oficial (desligado até você conectar a conta).
    pub agenda: Arc<orion_core::google_agenda::GoogleAgenda>,
    pub foco: Arc<orion_core::vida::Foco>,
    pub vida_canal: Arc<orion_core::vida::VidaCanal>,
    /// Só o modelo deste computador (REGRAS.md: modelo local só neste computador, sob as mesmas aprovações).
    pub gateway_local: Option<Arc<dyn orion_core::memory::Completer>>,
    pub historicos: Arc<orion_core::historicos::Historicos>,
    pub downloads: Arc<orion_core::downloads::Downloads>,
    pub rotinas: Arc<orion_core::rotinas::RotinaStore>,
    pub executor_rotinas: Option<Arc<orion_core::rotinas::Executor>>,
    pub tarefas_bg: Option<Arc<orion_core::tarefas_bg::TarefasBg>>,
    /// Automelhoria (F26.01 e F26.03): fila de sugestões com evidência e pausa obrigatória. Opt-in.
    pub automelhoria: Arc<orion_core::self_improve::scan::SelfImprove>,
    /// F26.02: PRs de automelhoria abertos pelo Orion (chave "Abrir PRs" da página; nunca faz merge).
    pub automelhoria_prs: Arc<orion_core::automelhoria_pr::agenda::AgendaPrs>,
    pub maestro: Option<Arc<orion_core::maestro::Maestro>>,
    /// Canvas do Maestro: espaços, nós e quem é o Maestro.
    pub canvas: Arc<orion_core::canvas::CanvasStore>,
    /// `None` sem `ORION_NUVEM=true` (opt-in).
    pub nuvem: Option<Arc<orion_core::nuvem::Nuvem>>,
    pub camera_descrever: Option<CameraDescrever>,
    pub vigia: Option<Arc<orion_core::vigia::Vigia>>,
    pub legenda: Option<Arc<orion_core::legenda::Legenda>>,
    pub speaker: Option<Arc<dyn orion_core::voice::Speaker>>,
    /// F15.09: briefing em áudio (gerar e ouvir pela tela Início; os trabalhos geram depois do briefing
    /// quando `briefing_audio` está ligado).
    pub briefing_audio: Arc<orion_core::briefing_audio::BriefingAudio>,
    pub transcriber: Option<Arc<orion_ai::transcribe::Transcriber>>,
    pub voz: Arc<orion_core::voice::VozStats>,
    pub estado_voz: Arc<orion_core::vida::EstadoVoz>,
    pub escuta: Option<Arc<orion_core::wake::WakeListener>>,
    pub desktop_wake: Arc<std::sync::atomic::AtomicBool>,
    /// Opções que a recarga de configurações muda sem reiniciar (F07.08).
    pub live: Arc<LiveConfig>,
    /// F26.05: automelhoria de inteligência (parâmetros do roteador e da busca, com histórico).
    pub aprendizado: Arc<orion_core::learning::Learner>,
}

/// Limites da voz lidos a cada uso, para valerem na hora da recarga (F07.08). Só entra o que é lido a cada sessão ao vivo;
/// o que o ouvinte de voz e o locutor recebem na inicialização (`wake_*`, `voice_barge_in`, `voice_speak`) exige reinício.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveVoice {
    pub live_max_min: u32,
}

impl LiveVoice {
    pub fn from_settings(s: &Settings) -> Self {
        LiveVoice { live_max_min: s.voice_live_max_min }
    }
}

/// Interruptores lidos a cada uso, para valerem na hora da recarga.
pub struct LiveConfig {
    pub voice: parking_lot::RwLock<LiveVoice>,
    pub injection: Arc<std::sync::atomic::AtomicBool>,
    pub diary: Arc<std::sync::atomic::AtomicBool>,
    pub vault_sync: Arc<std::sync::atomic::AtomicBool>,
    /// Campos como estão rodando agora (só nomes e textos para comparar): a recarga compara com isto, não com
    /// o que valia na inicialização, para que voltar a um valor antigo também seja uma mudança.
    pub applied: parking_lot::Mutex<Option<std::collections::BTreeMap<String, String>>>,
    /// Configuração que o gateway usa agora (com as mudanças já aplicadas); `None` = a da inicialização.
    pub current: parking_lot::Mutex<Option<Settings>>,
}

impl LiveConfig {
    pub fn from_settings(s: &Settings) -> Self {
        LiveConfig { voice: parking_lot::RwLock::new(LiveVoice::from_settings(s)), injection: Arc::new(s.injection_guard.into()), diary: Arc::new(s.vault_diario.into()), vault_sync: Arc::new(s.vault_sync.into()), applied: parking_lot::Mutex::new(None), current: parking_lot::Mutex::new(None) }
    }
}

pub type CameraDescrever = Arc<dyn Fn(&str) -> serde_json::Value + Send + Sync>;
pub type Estado = Arc<AppState>;

/// Atualiza visibilidade e execução juntas, inclusive para chamadas já selecionadas pelo modelo.
pub fn apply_tool_permissions(
    policy: &PolicyEngine,
    choice: orion_core::tool_permissions::ToolPermissions,
    desktop_names: &[String],
    web_names: &[String],
) {
    let mut disabled = std::collections::HashSet::new();
    if !choice.desktop_tools { disabled.extend(desktop_names.iter().cloned()); }
    if !choice.web_tools { disabled.extend(web_names.iter().cloned()); }
    policy.configure_access(choice.without_confirmation, disabled);
}

/// Política com audit no banco: falha de gravação nega o que não for leitura
/// (REGRAS.md: falha de auditoria nega a ação).
pub fn build_policy(settings: &Settings, ops: Option<Arc<Operations>>) -> PolicyEngine {
    // F10.23: Documentos, Downloads, Área de trabalho, a pasta dos projetos e as que você adicionou
    let safe = orion_policy::paths::trusted_roots(&settings.repos, &settings.extra_safe_roots);
    let guard = PathGuard { protected_roots: orion_core::config::raizes_protegidas(), safe_roots: safe, system_roots: orion_policy::paths::system_roots(), blocked_roots: settings.blocked_roots.clone() };
    let approvals = Arc::new(ApprovalStore::new(settings.approval_ttl_s, orion_policy::wall_clock()));
    let policy = PolicyEngine::new(guard).with_approvals(approvals).with_audit(Arc::new(move |evento| {
        tracing::info!(target: "orion.audit", "tool_decision {}", evento);
        match &ops {
            Some(o) => o.audit_add(evento).map(|_| ()).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }));
    // pedidos de permissão dos agentes de código (ACP); o modelo do Orion não vê estas ferramentas
    for spec in orion_core::acp::tool_specs() {
        let _ = policy.register_tool(spec, Some((120, 60)));
    }
    // F28: cartões do modo ao vivo (ação sensível, programa fora da lista, captura avulsa), um a cada uso
    for spec in orion_core::ao_vivo::permissoes::specs() {
        let _ = policy.register_tool(spec, Some((120, 60)));
    }
    policy
}

fn espera(camada: &str) -> f64 {
    match camada {
        "pesado" => 120.0,
        "visao" => 90.0,
        _ => 60.0,
    }
}

/// Um endpoint por modelo configurado em `ORION_PROVEDORES`, na ordem da lista. `camadas` filtra;
/// provedor sem chave fica de fora, com aviso no log.
pub fn endpoints_dos_provedores(settings: &Settings, camadas: Option<&[&str]>) -> Vec<Endpoint> {
    let mut eps = vec![];
    for p in &settings.provedores {
        if !p.endereco_completo() {
            tracing::warn!("provedor {} sem endereço completo (conta, região ou broker): fica de fora", p.id);
            continue;
        }
        let env = orion_ai::provedores::chave_env(&p.id);
        let Some(chave) = get_secret(&env) else {
            tracing::warn!("provedor {} sem chave ({env}): fica de fora", p.id);
            continue;
        };
        for (camada, modelo) in p.modelos() {
            if camadas.is_some_and(|c| !c.contains(&camada.as_str())) {
                continue;
            }
            let nome = if camada.is_empty() { p.id.clone() } else { format!("{}:{camada}", p.id) };
            eps.push(Endpoint {
                name: nome,
                base_url: p.base_url(),
                model: modelo,
                api_key: Some(chave.clone()),
                timeout_s: espera(&camada),
                tier: camada,
                tools: true,
                provedor: p.id.clone(),
            });
        }
    }
    eps
}

fn local(settings: &Settings, timeout: f64) -> Endpoint {
    Endpoint {
        name: "local".into(),
        base_url: if settings.local_model_path.is_some() { "embedded://llama.cpp".into() } else { settings.local_url.clone() },
        model: settings.local_model_path.as_ref().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_else(|| settings.local_model.clone()),
        api_key: None,
        timeout_s: timeout,
        tier: CAMADA_LOCAL.into(),
        // F03.28: só o modelo embutido recebe ferramentas; o Ollama segue como reserva de texto
        // (REGRAS.md: modelo local só neste computador, sob as mesmas aprovações).
        tools: settings.local_model_tools && settings.local_model_path.is_some(),
        provedor: String::new(),
    }
}

fn has_local(settings: &Settings) -> bool {
    settings.local_model_path.is_some() || !settings.local_model.is_empty()
}

fn install_local_backend(gateway: ChatGateway, settings: &Settings) -> ChatGateway {
    if let Some(path) = &settings.local_model_path {
        *gateway.embedded_local.lock() = Some(crate::embedded::generator(path.clone(), settings.local_model_gpu, settings.local_model_keep_min));
    }
    gateway
}

fn local_gateway(settings: &Settings, timeout: f64) -> Option<ChatGateway> {
    if !has_local(settings) { return None; }
    ChatGateway::new(vec![local(settings, timeout)]).ok().map(|g| install_local_backend(g, settings))
}

/// Liga no gateway o corte do pânico: enquanto `panico()` for verdade, a nuvem sai da fila e só o
/// modelo deste computador responde; sem ele, o Orion não responde até sair do pânico
/// (REGRAS.md: pânico é corte) (F27.01).
pub fn cortar_nuvem_no_panico(g: &ChatGateway, panico: impl Fn() -> bool + Send + Sync + 'static) {
    *g.so_local.lock() = Some(Arc::new(panico));
}

/// O pânico, lido do banco, para os comandos da CLI que chamam o modelo. Banco que não abre conta
/// como pânico (falha fechada, como o estado corrompido em `Modos`).
pub fn panico_no_banco(s: &Settings) -> bool {
    if !s.db_path().exists() {
        return false;
    }
    match orion_core::dbopen::open_store(&s.db_path()) {
        Ok(store) => orion_core::modos::Modos::new(Arc::new(store), "", None).panico(),
        Err(_) => true,
    }
}

pub fn gateway_from_settings(settings: &Settings) -> Option<ChatGateway> {
    let mut eps = endpoints_dos_provedores(settings, None);
    if !settings.gateway_url.is_empty() && !settings.gateway_model.is_empty() {
        let chave = Some(settings.gateway_api_key.clone()).filter(|k| !k.is_empty()).or_else(|| get_secret("ORION_GATEWAY_API_KEY"));
        let url = &settings.gateway_url;
        let mut ep = Endpoint::new("gateway", url, &settings.gateway_model);
        ep.api_key = chave.clone();
        eps.push(ep);
        // camadas do roteamento: só entram as que têm modelo próprio; o "gateway" fica de reserva
        for (camada, modelo, t) in
            [("rapido", &settings.gateway_model_fast, 60.0), ("pesado", &settings.gateway_model_heavy, 120.0), ("visao", &settings.vision_model, 90.0)]
        {
            if !modelo.is_empty() && *modelo != settings.gateway_model {
                let mut ep = Endpoint::new(camada, url, modelo);
                ep.api_key = chave.clone();
                ep.timeout_s = t;
                ep.tier = camada.into();
                eps.push(ep);
            }
        }
    }
    if has_local(settings) {
        // REGRAS.md: o modelo deste computador entra por último e nunca recebe ferramentas
        eps.push(local(settings, 180.0));
    }
    if let Some(ep) = local_vision_endpoint(settings) {
        eps.push(ep);
    }
    if eps.is_empty() {
        return None;
    }
    ChatGateway::new(eps).ok().map(|g| {
        configurar_ordem_e_visao(&g, settings);
        install_local_backend(g, settings)
    })
}

/// F03.27: o modelo de visão deste computador como endpoint da camada de visão, sem ferramentas.
pub fn local_vision_endpoint(settings: &Settings) -> Option<Endpoint> {
    let (modelo, _) = orion_core::config::visao_local(settings)?;
    let mut ep = Endpoint::new("local-visao", orion_ai::gateway::URL_LOCAL_VISAO, &modelo.file_name()?.to_string_lossy());
    ep.tier = orion_ai::gateway::CAMADA_LOCAL.into();
    ep.tools = false;
    ep.timeout_s = 180.0;
    Some(ep)
}

/// O gerador do modelo de visão local, se os dois arquivos existem (F03.27).
pub fn local_vision_generator(settings: &Settings) -> Option<orion_ai::gateway::LocalGenerator> {
    let (modelo, projetor) = orion_core::config::visao_local(settings)?;
    if !modelo.is_file() || !projetor.is_file() {
        tracing::warn!("modelo de visão local ausente: confira o modelo e o projetor de imagem em Configurações › Modelos");
        return None;
    }
    Some(crate::embedded::vision_generator(modelo, projetor, settings.local_model_gpu, settings.local_model_keep_min))
}

/// Ordem por tipo de pedido (F03.04), "imagens só neste computador" e o gerador de visão (F03.27).
/// Vale também para a troca de configuração com o gateway já de pé.
pub fn configurar_ordem_e_visao(g: &ChatGateway, settings: &Settings) {
    g.definir_ordem_por_tipo(&settings.ordem_por_tipo);
    let gerador = local_vision_generator(settings);
    g.definir_visao_offline(settings.vision_offline && gerador.is_some());
    *g.embedded_vision.lock() = gerador;
}

/// Auto-compact só com o modelo local, num gateway próprio: o texto da conversa nunca sai do
/// computador para ser resumido (REGRAS.md: resumo da conversa nunca substitui o registro).
pub fn compactor_from_settings(settings: &Settings, memory: Arc<Store>) -> Option<Arc<Compactor>> {
    if settings.compact_at == 0 || !has_local(settings) {
        return None;
    }
    let gw = local_gateway(settings, 300.0)?;
    Some(Compactor::new(memory, Arc::new(gw), settings.compact_at, 30, &format!("local:{}", local(settings, 300.0).model)))
}

/// O roteamento só liga se alguma camada tem modelo próprio.
pub fn roteamento_ligado(settings: &Settings) -> bool {
    !settings.ordem_por_tipo.is_empty()
        || orion_core::config::visao_local(settings).is_some()
        || !settings.gateway_model_fast.is_empty()
        || !settings.gateway_model_heavy.is_empty()
        || !settings.vision_model.is_empty()
        || settings.provedores.iter().any(|p| !p.rapido.is_empty() || !p.pesado.is_empty() || !p.visao.is_empty())
}

/// Visão só com `ORION_VISION_TOOLS` e gateway configurado, ou com o modelo de visão deste computador
/// (F03.27), que entra por último; com `ORION_VISION_OFFLINE`, só ele.
pub fn vision_from_settings(settings: &Settings) -> Option<orion_ai::vision::Vision> {
    if !settings.vision_tools {
        return None;
    }
    let nuvem = vision_cloud_endpoints(settings);
    let local = local_vision_generator(settings).zip(tokio::runtime::Handle::try_current().ok()).map(|(gerador, runtime)| orion_ai::vision::VisaoLocal { gerador, runtime });
    match local {
        Some(local) => Some(orion_ai::vision::Vision::com_local(nuvem, local, settings.vision_offline)),
        None => orion_ai::vision::Vision::new(nuvem).ok(),
    }
}

fn vision_cloud_endpoints(settings: &Settings) -> Vec<Endpoint> {
    let mut eps = endpoints_dos_provedores(settings, Some(&["visao"]));
    let com_visao: Vec<String> = eps.iter().map(|e| e.provedor.clone()).collect();
    eps.extend(endpoints_dos_provedores(settings, Some(&[""])).into_iter().filter(|e| !com_visao.contains(&e.provedor)));
    if !settings.gateway_url.is_empty() && !settings.gateway_model.is_empty() {
        let modelo = if settings.vision_model.is_empty() { &settings.gateway_model } else { &settings.vision_model };
        let mut ep = Endpoint::new("gateway", &settings.gateway_url, modelo);
        ep.api_key = Some(settings.gateway_api_key.clone()).filter(|k| !k.is_empty()).or_else(|| get_secret("ORION_GATEWAY_API_KEY"));
        ep.timeout_s = 90.0;
        eps.push(ep);
    }
    eps
}

pub fn transcriber_from_settings(settings: &Settings) -> Option<orion_ai::transcribe::Transcriber> {
    // Mesmo opt-in de sempre: o áudio só pode sair do computador com ORION_TRANSCRIBE_GROQ_FALLBACK ligado,
    // seja qual for o serviço escolhido em ORION_TRANSCRIBE_PROVIDER (REGRAS.md: transcrever mídia é comando seu).
    let fallback = if settings.transcribe_groq_fallback && settings.transcribe_provider != "groq" {
        get_secret(&orion_ai::provedores::chave_env(&settings.transcribe_provider))
            .filter(|k| !k.trim().is_empty())
            .and_then(|k| orion_ai::transcribe::Transcriber::servico(&settings.transcribe_provider, &k, "").ok())
    } else if settings.transcribe_groq_fallback {
        Some(settings.transcribe_api_key.clone())
            .filter(|k| !k.is_empty())
            .or_else(|| get_secret("ORION_TRANSCRIBE_API_KEY"))
            .or_else(|| get_secret(&orion_ai::provedores::chave_env("groq")))
            .filter(|k| !k.trim().is_empty())
            .and_then(|k| orion_ai::transcribe::Transcriber::new(&k, &settings.transcribe_url, &settings.transcribe_model).ok())
    } else {
        None
    };
    #[cfg(windows)]
    if let Some(model) = settings.local_stt_model.clone().or_else(|| discover_stt_model(settings)) {
        match orion_core::native_audio::transcriber(&model, settings.local_stt_gpu, fallback.clone()) {
            Ok(t) => return Some(t),
            Err(_) => tracing::warn!("Whisper local indisponível; confira o modelo e a GPU"),
        }
    }
    fallback
}

/// O Whisper baixado pela tela de Modelos só vai para o disco: nada grava `local_stt_model`. Procura o
/// arquivo do catálogo (tamanho conferido) nas pastas de modelos para a voz achar o que já foi baixado.
#[cfg(windows)]
fn discover_stt_model(settings: &Settings) -> Option<std::path::PathBuf> {
    discover_model(settings, "stt")
}

/// F15.06: modelo acústico treinado, depois o Silero (houve fala?) e por fim o Whisper base da palavra
/// confirmando "Orion" nos ~2 s apontados. Etapa sem modelo instalado fica de fora, com aviso no log.
#[cfg(windows)]
pub(crate) fn cascata_orion(settings: &Settings, acustico: Box<dyn orion_core::wake::Detector>, vad: Option<Box<dyn orion_core::wake::SpeechVad>>) -> orion_core::wake_cascata::Cascata {
    let mut c = orion_core::wake_cascata::Cascata::new(acustico);
    if let Some(vad) = vad {
        c = c.with_vad(vad);
    }
    match discover_model(settings, "wake-stt").map(|m| orion_core::native_audio::whisper_confirmation(&m, settings.local_stt_gpu)) {
        Some(Ok(t)) => c = c.with_confirmation(t),
        Some(Err(e)) => tracing::info!("confirmação da palavra pelo Whisper indisponível ({e}); segue sem ela"),
        None => tracing::info!("sem o Whisper base da palavra; a confirmação da cascata fica de fora"),
    }
    tracing::info!("palavra Orion em cascata: {}", c.pipeline());
    c
}

#[cfg(windows)]
pub(crate) fn discover_model(settings: &Settings, kind: &str) -> Option<std::path::PathBuf> {
    let mut dirs = vec![settings.data_dir.join("modelos")];
    if let Some(d) = settings.local_model_path.as_ref().and_then(|p| p.parent()) {
        dirs.push(d.to_path_buf());
    }
    let manifesto = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("orion-install.json")));
    if let Some(d) = manifesto
        .and_then(|m| std::fs::read(m).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["models_dir"].as_str().map(std::path::PathBuf::from))
    {
        dirs.push(d);
    }
    for artifact in orion_local::catalog::all().into_iter().filter(|a| a.kind == kind) {
        for dir in &dirs {
            let path = dir.join(&artifact.filename);
            // pacote extraído (Silero, de dentro do wheel) tem o tamanho do arquivo final, não o do pacote
            if path.metadata().is_ok_and(|m| m.len() == artifact.final_digest().1) {
                return Some(path);
            }
        }
    }
    None
}

/// O atualizador é outro processo (tarefa diária do Windows) e lê o `update.json` da pasta de dados:
/// o modo offline vai para lá também (F27.02). Sem `update.json` (rodando do repositório), nada a fazer.
pub fn marcar_offline_no_atualizador(data_dir: &std::path::Path, offline: bool) {
    let arquivo = data_dir.join("update.json");
    let Ok(bytes) = std::fs::read(&arquivo) else { return };
    let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return };
    let Some(o) = v.as_object_mut() else { return };
    if o.get("offline").and_then(serde_json::Value::as_bool).unwrap_or(false) == offline {
        return;
    }
    o.insert("offline".into(), serde_json::Value::Bool(offline));
    let tmp = arquivo.with_extension("json.tmp");
    let ok = serde_json::to_vec_pretty(&v).ok().is_some_and(|b| std::fs::write(&tmp, b).is_ok()) && std::fs::rename(&tmp, &arquivo).is_ok();
    if !ok {
        tracing::warn!("não consegui gravar o modo offline no update.json; a tarefa de atualização pode conferir o feed");
    }
}

/// Sem chave de API, sem embeddings: a busca segue só por palavra-chave.
pub fn embedder_from_settings(settings: &Settings) -> Option<Arc<dyn orion_store::Embedder>> {
    if settings.offline {
        return None; // F27.02: embeddings são remotos
    }
    if let Some(motor) = orion_ai::servicos::Motor::de_id(&settings.embed_provider) {
        let chave = Some(settings.embed_api_key.clone()).filter(|k| !k.is_empty()).or_else(|| get_secret(&orion_ai::provedores::chave_env(motor.id()))).filter(|k| !k.trim().is_empty())?;
        // o modelo padrão do Gemini não vale para os outros serviços
        let modelo = if settings.embed_model == "gemini-embedding-001" { "" } else { settings.embed_model.as_str() };
        return orion_ai::servicos::RemoteEmbedder::new(motor, &chave, modelo, settings.embed_dim).ok().map(|e| Arc::new(e) as Arc<dyn orion_store::Embedder>);
    }
    let chave = Some(settings.embed_api_key.clone()).filter(|k| !k.is_empty()).or_else(|| get_secret("ORION_EMBED_API_KEY")).or_else(|| get_secret(&orion_ai::provedores::chave_env("gemini")))?;
    orion_ai::embedders::GeminiEmbedder::new(&chave, &settings.embed_model, settings.embed_dim).ok().map(|e| Arc::new(e) as Arc<dyn orion_store::Embedder>)
}

pub fn memory_from_settings(settings: &Settings) -> anyhow::Result<Store> {
    let embedder = embedder_from_settings(settings);
    let tem = embedder.is_some();
    let s = match orion_core::dbopen::open_store_with(&settings.db_path(), embedder, orion_policy::wall_clock()) {
        Ok(s) => s,
        Err(e) if tem => {
            // trocou o modelo/dimensão sem `reset_vectors()`: sobe sem vetores em vez de não subir
            tracing::error!("embeddings desligados: {e}");
            orion_core::dbopen::open_store(&settings.db_path())?
        }
        Err(e) => return Err(e.into()),
    };
    if let Some(motor) = orion_ai::servicos::Motor::de_id(&settings.rerank_provider) {
        // Opt-in explícito: o texto dos trechos candidatos sai para o serviço escolhido.
        match get_secret(&orion_ai::provedores::chave_env(motor.id())).filter(|k| !k.trim().is_empty()).map(|k| orion_ai::servicos::RemoteReranker::new(motor, &k, &settings.rerank_model)) {
            Some(Ok(r)) => *s.reranker.lock() = Some(Arc::new(r)),
            _ => tracing::warn!("rerank remoto desligado: falta a chave {}", orion_ai::provedores::chave_env(motor.id())),
        }
    } else if settings.rerank {
        let dir = if settings.rerank_model_dir.trim().is_empty() {
            settings.data_dir.join("modelos").join("rerank")
        } else {
            PathBuf::from(&settings.rerank_model_dir)
        };
        *s.reranker.lock() = orion_core::memory::rerank::reranker_from_dir(Some(&dir));
    }
    // REGRAS.md: conversa antiga pesa menos na busca, mas nada é apagado nem escondido; desligado por padrão
    s.set_soft_forgetting(settings.memory_soft_forgetting)?;
    Ok(s)
}

/// Uma instância por processo: o gasto do mês fica num só lugar mesmo com o speaker recriado na recarga.
fn gemini_voice_shared(settings: &Settings) -> Arc<orion_core::gemini_voice::GeminiSpeaker> {
    static VOICE: std::sync::OnceLock<Arc<orion_core::gemini_voice::GeminiSpeaker>> = std::sync::OnceLock::new();
    VOICE.get_or_init(|| Arc::new(orion_core::gemini_voice::GeminiSpeaker::new(&settings.data_dir, settings.voice_tts_budget_usd))).clone()
}

pub fn gemini_voice(settings: &Settings) -> Arc<dyn orion_core::voice::Speaker> {
    gemini_voice_shared(settings)
}

/// Gasto da voz Gemini no mês e o teto, se ela estiver em uso.
pub fn gemini_voice_spend(settings: &Settings) -> Option<(orion_core::gemini_voice::Spend, f64)> {
    (settings.voice_tts_engine == "gemini").then(|| {
        let v = gemini_voice_shared(settings);
        (v.spend(), v.budget_usd())
    })
}

pub fn speaker_from_settings(settings: &Settings) -> Option<Arc<dyn orion_core::voice::Speaker>> {
    if !((settings.voice_enabled && (settings.voice_speak || settings.voice_live_enabled)) || settings.telegram_voice_reply) {
        return None;
    }
    // Voz do Orion: Gemini (Charon calmo, mesma chave do Gemini). Se falhar (sem chave, crédito, rede),
    // cai na voz local para a resposta não ficar muda.
    if settings.voice_tts_engine == "elevenlabs" {
        let eleven: Arc<dyn orion_core::voice::Speaker> = Arc::new(orion_core::elevenlabs_voice::ElevenLabsSpeaker::new(&settings.voice_elevenlabs_voice));
        return Some(match voz_local(settings) {
            Some(reserva) => Arc::new(SpeakerComReserva { primario: eleven, reserva }),
            None => eleven,
        });
    }
    // F28 voz: Piper, voz neural deste computador; sem o executável ou a voz, fica a voz local de sempre
    if settings.voice_tts_engine == "piper" {
        if let Some(piper) = piper_speaker(settings) {
            return Some(match voz_local(settings) {
                Some(reserva) => Arc::new(SpeakerComReserva { primario: piper, reserva }),
                None => piper,
            });
        }
        tracing::warn!("voz Piper escolhida, mas falta o executável piper ou a voz .onnx: usando a voz local");
        return voz_local(settings);
    }
    if settings.voice_tts_engine == "gemini" {
        return Some(match voz_local(settings) {
            Some(reserva) => Arc::new(SpeakerComReserva { primario: gemini_voice(settings), reserva }),
            None => gemini_voice(settings),
        });
    }
    voz_local(settings)
}

/// Voz local: Edge TTS com a voz instalada no Windows como reserva; fora do Windows, só o Edge.
fn voz_local(settings: &Settings) -> Option<Arc<dyn orion_core::voice::Speaker>> {
    #[cfg(windows)]
    {
        let windows: Arc<dyn orion_core::voice::Speaker> = Arc::new(orion_core::voice::WindowsSpeaker);
        if orion_core::util::which("edge-tts").is_none() {
            return Some(windows);
        }
        let edge: Arc<dyn orion_core::voice::Speaker> = Arc::new(orion_core::voice::EdgeSpeaker::new(&settings.voice_tts_voice, 30.0));
        Some(Arc::new(SpeakerComReserva { primario: edge, reserva: windows }))
    }
    #[cfg(not(windows))]
    Some(Arc::new(orion_core::voice::EdgeSpeaker::new(&settings.voice_tts_voice, 30.0)))
}

/// F28 voz: a voz do Piper configurada, se o executável e a voz `.onnx` (com o `.onnx.json`) existirem.
pub fn piper_speaker(settings: &Settings) -> Option<Arc<dyn orion_core::voice::Speaker>> {
    let modelo = settings.voice_piper_model.as_deref()?;
    orion_core::voice::PiperSpeaker::novo(modelo, 30.0).map(|p| Arc::new(p) as Arc<dyn orion_core::voice::Speaker>)
}

/// F28 voz: a voz do modo ao vivo. Com `live_mode_tts = piper` (padrão) e o Piper configurado, ele fala
/// primeiro (local, o texto não sai do computador) e a voz do Orion fica de reserva; senão, a voz do Orion.
pub fn speaker_ao_vivo(settings: &Settings, do_orion: Option<Arc<dyn orion_core::voice::Speaker>>) -> Option<Arc<dyn orion_core::voice::Speaker>> {
    if settings.live_mode_tts != "piper" {
        return do_orion;
    }
    match (piper_speaker(settings), do_orion) {
        (Some(piper), Some(reserva)) => Some(Arc::new(SpeakerComReserva { primario: piper, reserva })),
        (Some(piper), None) => Some(piper),
        (None, outro) => outro,
    }
}

/// Voz primária primeiro; se falhar (sem chave, crédito, rede), cai na reserva para a resposta
/// nunca ficar muda.
struct SpeakerComReserva {
    primario: Arc<dyn orion_core::voice::Speaker>,
    reserva: Arc<dyn orion_core::voice::Speaker>,
}

impl orion_core::voice::Speaker for SpeakerComReserva {
    fn synthesize<'a>(&'a self, text: &'a str) -> futures::future::BoxFuture<'a, Result<Vec<u8>, orion_core::voice::SpeakError>> {
        Box::pin(async move {
            match self.primario.synthesize(text).await {
                Ok(audio) => Ok(audio),
                Err(e) => {
                    tracing::warn!("voz principal falhou, usando a local: {e}");
                    self.reserva.synthesize(text).await
                }
            }
        })
    }
}

pub fn camera_from_settings(
    settings: &Settings,
    memory: Arc<Store>,
    vision: Option<Arc<orion_ai::vision::Vision>>,
) -> (
    Vec<orion_core::tools::registry::Tool>,
    Option<Arc<orion_core::visao_local::Detector>>,
    Option<Arc<orion_core::visao_local::Avistamentos>>,
    Option<CameraDescrever>,
) {
    if !settings.camera {
        return (vec![], None, None, None);
    }
    let detector = settings.object_model.clone().or_else(orion_core::visao_local::default_model).map(|p| Arc::new(orion_core::visao_local::Detector::new(Some(p), 0.35)));
    let avistamentos = settings.camera_watch.then(|| Arc::new(orion_core::visao_local::Avistamentos::new(memory, 7)));
    let dev = settings.camera_device as i32;
    let tools = orion_core::tools::camera::camera_tools(
        dev,
        &settings.vision_order,
        vision.clone(),
        None,
        detector.clone(),
        avistamentos.clone(),
        &settings.translator_langs,
        false,
    );
    let ord = settings.vision_order.clone();
    let (det2, av2) = (detector.clone(), avistamentos.clone());
    let descrever: CameraDescrever = Arc::new(move |pergunta: &str| {
        orion_core::tools::camera::descrever_camera(dev, pergunta, &ord, vision.as_deref(), None, det2.as_deref(), av2.as_deref())
    });
    (tools, detector, avistamentos, Some(descrever))
}

pub fn vigia_from_settings(
    settings: &Settings,
    memory: Arc<Store>,
    tela: Option<Arc<orion_core::screen_memory::ScreenMemory>>,
    ops: Arc<Operations>,
    detector: Option<Arc<orion_core::visao_local::Detector>>,
    avistamentos: Option<Arc<orion_core::visao_local::Avistamentos>>,
) -> Option<Arc<orion_core::vigia::Vigia>> {
    if !(settings.presence_enabled || (settings.camera && settings.camera_watch)) {
        return None;
    }
    use orion_core::presenca::Presenca;
    use orion_core::rosto::{Rostos, LIMIAR};
    use orion_core::vigia::Vigia;
    let presenca = settings.presence_enabled.then(|| Arc::new(Presenca::new(settings.presence_away_min)));
    let rostos = if settings.face_model.is_some() || (settings.presence_enabled && settings.camera) {
        Some(Arc::new(Rostos::new(memory.clone(), settings.face_model.clone(), LIMIAR, None)))
    } else {
        None
    };
    let watch_s = if settings.camera && settings.camera_watch { 60 } else { 0 };
    // F18.05: presença na mesa pela câmera, por cima da presença e da câmera (REGRAS.md: opt-in não liga
    // sozinho). Reconfigurar remonta a vigia: nada fica segurado da montagem anterior.
    orion_core::desk_presence::release();
    let mesa = (settings.presence_enabled && settings.camera && settings.presence_camera).then(|| {
        use orion_core::desk_presence::{DeskCamera, DeskConfig, Gate};
        // Ponto único de checagem antes de cada leitura da câmera pela presença: a chave geral de
        // privacidade da câmera (F18.06); fechada, nenhuma leitura. Tela bloqueada e pânico já são
        // conferidos pela própria presença e pelo laço dos jobs.
        let gate: Gate = Arc::new(orion_core::camera_privacy::camera_allowed);
        Arc::new(DeskCamera::with_device(DeskConfig::new(settings.presence_camera_away_s), settings.camera_device as i32, gate, rostos.clone()))
    });
    Some(Arc::new(
        Vigia::new(
            memory,
            Some(ops),
            tela,
            settings.camera_device as i32,
            watch_s,
            detector,
            avistamentos,
            presenca,
            rostos,
            &settings.presence_bt,
            settings.presence_lock,
        )
        .com_mesa(mesa),
    ))
}

fn chave_de(nomes_settings: Vec<String>, segredos: &'static [&'static str]) -> orion_core::tools::web::Chave {
    Arc::new(move || nomes_settings.iter().find(|v| !v.is_empty()).cloned().or_else(|| segredos.iter().find_map(|s| get_secret(s))))
}

/// Servidores MCP do `mcp.json`; configuração inválida desliga o MCP, não o Orion.
pub fn mcp_from_settings(settings: &Settings) -> Option<Arc<orion_core::mcp_client::McpManager>> {
    if !settings.mcp_enabled {
        return None;
    }
    let extras =
        if settings.plugins_enabled { orion_core::plugins_locais::PluginStore::new(settings.effective_plugins_dir()).servidores_mcp() } else { vec![] };
    match orion_core::mcp_client::manager_from_file(&settings.effective_mcp_config(), extras) {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("MCP desligado: {e}");
            None
        }
    }
}

/// Sobe os servidores MCP sem segurar a abertura e registra as ferramentas deles no agente quando ficam
/// prontas: primeiro a política (risco vem do mcp.json, nunca do servidor), depois o registro. Até lá o
/// modelo simplesmente não vê essas ferramentas.
fn ligar_mcp(m: Arc<orion_core::mcp_client::McpManager>, agente: Arc<orion_core::agent::Agent>, policy: Arc<PolicyEngine>, indice_a_partir: usize) {
    tokio::spawn(async move {
        let ferramentas = m.start().await;
        for spec in m.specs().into_values() {
            let _ = policy.register_tool(spec, None);
        }
        let indice = Indice::new(&ferramentas, indice_a_partir); // só as de servidor MCP (E7.4)
        {
            let mut registro = agente.tools.write();
            for t in ferramentas {
                let nome = t.name.clone();
                if let Err(e) = registro.register(t) {
                    tracing::warn!("ferramenta MCP '{nome}' fora: {e}");
                }
            }
            if indice.ativo() {
                let _ = policy.register_tool(orion_core::mcp_indice::spec(), None);
                let _ = registro.register(indice.tool());
            }
        }
        *agente.indice.write() = Some(indice);
    });
}

fn alguma_cli() -> bool {
    ["claude", "codex", "agy"].iter().any(|c| orion_ai::delegate::which(c).is_some())
}

/// Primeiro nome do perfil do primeiro uso, para o briefing e os resumos; sem perfil, o padrão dos trabalhos.
fn nome_do_usuario(perfil: Option<&orion_core::onboarding::Profile>) -> String {
    perfil.and_then(|p| p.name.split_whitespace().next().map(str::to_string)).unwrap_or_else(|| orion_core::jobs::JobsConfig::default().nome)
}

/// O mesmo nome, lido agora do perfil na pasta de dados (rotas e canais).
pub(crate) fn nome_atual(data_dir: &std::path::Path) -> String {
    nome_do_usuario(orion_core::onboarding::Profile::load(data_dir).ok().flatten().as_ref())
}

/// Configuração dos trabalhos periódicos a partir das preferências.
fn jobs_config(settings: &Settings) -> anyhow::Result<orion_core::jobs::JobsConfig> {
    let perfil = orion_core::onboarding::Profile::load(&settings.data_dir)?;
    Ok(orion_core::jobs::JobsConfig {
        nome: nome_do_usuario(perfil.as_ref()),
        backup_dir: if perfil.is_some() { None } else { settings.backup_dir.clone() },
        backup_keep: settings.backup_keep,
        vault_dir: settings.vault_dir.clone(),
        // `~/...` e `..` resolvidos como no guarda de caminhos, senão o índice não casaria com o bloqueio
        blocked_roots: settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect(),
        audit_days: settings.audit_retention_days,
        briefing_at: settings.briefing_at.clone(),
        gateway_down_min: settings.gateway_down_min,
        clipboard_days: settings.clipboard_days as i64,
        command_history: settings.command_history,
        water_every_min: settings.water_every_min,
        bedtime_at: settings.bedtime_at.clone(),
        ..Default::default()
    })
}

/// F06.12: com o diário do vault ligado, o resumo do dia vira nota em Memória/Diário e o da semana também.
/// A chave é lida a cada gravação: desligar o diário nas Configurações vale na hora.
fn com_relatorios_no_vault(j: orion_core::jobs::JobRunner, vault: std::path::PathBuf, diario: &Arc<std::sync::atomic::AtomicBool>) -> orion_core::jobs::JobRunner {
    let ligado = diario.clone();
    let vault_semanal = vault.clone();
    j.com_diario_vault(Arc::new(move |dia: chrono::NaiveDate, md: &str| {
        if !ligado.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        let mgr = orion_vault::VaultManager::new(Some(vault.clone()))?;
        mgr.save_daily_report(&dia.to_string(), "23:59", None, md)?;
        Ok(())
    }))
    .com_semanal_vault(
        Arc::new(move |segunda: chrono::NaiveDate, md: &str| {
            let mgr = orion_vault::VaultManager::new(Some(vault_semanal.clone()))?;
            mgr.save_weekly_report(&segunda.to_string(), "08:00", md)?;
            Ok(())
        }),
        diario.clone(),
    )
}

/// Sobe tudo. Recusa subir exposto na rede sem login ou com a senha de fábrica
/// (REGRAS.md: acesso de fora só com login).
pub async fn montar(settings:Settings)->anyhow::Result<Estado>{montar_with_runtime(settings,false).await}
pub async fn montar_with_runtime(mut settings: Settings, preserve_extensions:bool) -> anyhow::Result<Estado> {
    if let Some(profile)=orion_core::onboarding::Profile::load(&settings.data_dir)?{settings.backup_dir=profile.backup.clone().or_else(||profile.drive_backup.then(||settings.data_dir.join("backups")));}
    let runtime_preferences = orion_core::runtime_preferences::RuntimePreferences::load(&settings.data_dir, &settings)?;
    runtime_preferences.apply(&mut settings);
    // F07.03: foto dos valores da primeira execução para "Restaurar padrão" (só grava se ainda não existe).
    orion_core::runtime_preferences::save_defaults_once(&settings.data_dir, &runtime_preferences)?;
    crate::appmode::progress("Abrindo o banco…");
    std::fs::create_dir_all(&settings.data_dir)?;
    orion_core::desfazer::configurar(settings.data_dir.join("desfazer"));
    orion_core::checkpoints::configurar(settings.data_dir.join("checkpoints"));
    orion_core::camera_privacy::configure(&settings.data_dir);
    let s2 = settings.clone();
    let memory = Arc::new(tokio::task::spawn_blocking(move || memory_from_settings(&s2)).await??);
    memory.meta_set("sources:repo_roots", Some(&serde_json::to_string(&settings.repos)?))?;
    // F02.23: o vault não sincroniza com o Git enquanto houver pasta bloqueada dentro dele
    crate::vault_sync::definir_bloqueadas(settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect());
    // F02.23: notas que já estavam indexadas numa pasta que você bloqueou saem agora, antes de a busca e
    // os embeddings existirem para elas (não esperam o trabalho periódico do vault)
    if let (Some(vault), false) = (&settings.vault_dir, settings.blocked_roots.is_empty()) {
        let bloqueadas: Vec<std::path::PathBuf> = settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect();
        match memory.purge_blocked(vault, &bloqueadas) {
            Ok(n) if n > 0 => tracing::info!("{n} nota(s) de pastas bloqueadas saíram do índice"),
            Ok(_) => {}
            Err(e) => tracing::warn!("não consegui tirar do índice as notas de pastas bloqueadas: {e}"),
        }
    }
    crate::appmode::progress("Preparando modelos…");
    load_providers(&mut settings, &memory)?;
    // registro de saída (REGRAS.md: toda saída de dado fica registrada, sem conteúdo)
    orion_ai::saidas::definir_destino(Some(orion_ai::saidas::destino_store(memory.clone())));
    let ops = Arc::new(Operations::new(memory.clone()));
    // F04.20: tarefas que ficaram pelo caminho (queda do PC ou fechamento no meio) viram um aviso, uma vez só
    for i in orion_core::progresso::anunciar(&memory) {
        let pedido: String = i.pedido.chars().take(60).collect();
        // o aviso nasce no escopo da conversa: pedido de projeto não aparece na fila pessoal
        let projeto = memory.get_session(&i.sessao).ok().flatten().and_then(|s| s.project_id);
        let escopo = orion_store::DataScope { project_id: projeto, include_personal: false, session_id: Some(i.sessao.clone()) };
        let _ = orion_store::with_scope(escopo, || ops.notify("turno_interrompido", &format!("A tarefa «{pedido}» foi interrompida. Escreva /retomar na conversa para continuar."), Some(&format!("turno:{}", i.sessao)), false));
    }
    // F02.23: vigias de pasta criadas antes do bloqueio param agora
    if !settings.blocked_roots.is_empty() {
        let bloqueadas: Vec<std::path::PathBuf> = settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect();
        if let Err(e) = ops.watch_purge_blocked(&bloqueadas) {
            tracing::warn!("não consegui parar as vigias de pastas bloqueadas: {e}");
        }
    }
    orion_core::documents::recuperar_interrompidos(&memory);
    let ops_audit = ops.clone();
    let modos = Arc::new(Modos::new(memory.clone(), &settings.dnd_at, Some(Arc::new(move |e| ops_audit.audit_add(e).map(|_| ()).map_err(Into::into)))));
    {
        let m = modos.clone();
        *ops.segurar.write() = Arc::new(move || m.nao_perturbe()); // não perturbe segura os avisos
    }
    // F13.04 e F25.05: uma só preempção para o agente, a automelhoria e o modo jogo
    let conversa = Arc::new(orion_core::preempcao::Preempcao::default());
    let modo_jogo = Arc::new(orion_core::modo_jogo::ModoJogo::new(
        settings.game_mode,
        settings.game_processes.clone(),
        orion_core::modo_jogo::efeito(modos.clone(), conversa.clone()),
    ));
    let custos = Arc::new(Custos::new(memory.clone(), cotas_de(&settings.quotas(), &settings.provedores), Some(ops.clone())));
    let policy = Arc::new(build_policy(&settings, Some(ops.clone())));
    let tool_permissions = orion_core::tool_permissions::ToolPermissions::load(&settings.data_dir)?.unwrap_or(
        orion_core::tool_permissions::ToolPermissions {
            desktop_tools: settings.desktop_tools,
            web_tools: settings.web_tools,
            without_confirmation: false,
        },
    );
    settings.desktop_tools=tool_permissions.desktop_tools;settings.web_tools=tool_permissions.web_tools;
    let mut desktop_tool_names = Vec::new();
    let mut web_tool_names = Vec::new();
    let auth = Arc::new(AuthService::open(&settings.auth_db_path(), &settings.auth_user, settings.session_ttl_h as f64 * 3600.0)?);
    if settings.seed_default_password && auth.seed_default()? {
        tracing::warn!("SENHA DE FÁBRICA ativa (usuário '{}'): troque em Configurações", settings.auth_user);
    }
    let fora = settings.hosts_de_fora();
    if !fora.is_empty() && auth.uses_default_password() {
        anyhow::bail!(
            "host {} em ORION_ALLOWED_HOSTS com a senha de fábrica ainda ativa: troque a senha antes de expor o Orion na rede (`orion set-password` ou Configurações › Conexão)",
            fora.join(", ")
        );
    }
    if !fora.is_empty() && settings.admin_token.is_empty() && !auth.has_password() {
        anyhow::bail!(
            "host {} em ORION_ALLOWED_HOSTS exige login: defina a senha (`orion set-password`) ou ORION_ADMIN_TOKEN (REGRAS.md: acesso de fora só com login)",
            fora.join(", ")
        );
    }
    let gateway = Some(Arc::new(match gateway_from_settings(&settings) { Some(g) => g, None => ChatGateway::unconfigured()? }));
    if let Some(g) = &gateway {
        // orçamento diário por provedor (`limite_dia`): fim da fila
        let c = custos.clone();
        *g.orcamento.lock() = Some(Arc::new(move |ep: &Endpoint| c.no_orcamento(&ep.provedor)));
        let m = modos.clone();
        cortar_nuvem_no_panico(g, move || m.panico());
    }
    crate::appmode::progress("Carregando o vault e as ferramentas…");
    let biblioteca = Arc::new(Library::new(memory.clone(), settings.data_dir.join("resultados")));
    let historicos = Arc::new(orion_core::historicos::Historicos::new(memory.clone()));
    let transcriber = transcriber_from_settings(&settings).map(Arc::new);
    let speaker = speaker_from_settings(&settings);
    let vision = vision_from_settings(&settings).map(Arc::new);
    let (camera_tools, detector, avistamentos, camera_descrever) = camera_from_settings(&settings, memory.clone(), vision.clone());
    let tela = settings.screen_memory.then(|| {
        use orion_core::screen_memory::*;
        Arc::new(ScreenMemory::new(
            memory.clone(),
            settings.screen_interval_s,
            settings.screen_retention_days,
            parse_lista(&settings.screen_exclude),
            parse_lista(&settings.screen_exclude_apps),
            settings.screen_allow_unknown_title,
            &settings.screen_ocr_langs,
        ))
    });
    let live = Arc::new(LiveConfig::from_settings(&settings));
    // F26.05 (ADR 0012): a versão ativa dos parâmetros vale desde o primeiro turno
    let aprendizado = Arc::new(orion_core::learning::Learner::new(memory.clone()));
    if !settings.self_tuning {
        let _ = aprendizado.set_ligado(false);
    }
    aprendizado.carregar();
    // F21.02 e F21.04: construir não faz chamada de rede; as rotas e o laço conferem as Ferramentas da web
    // e o pânico na hora, e as ferramentas do agente ficam no grupo da web (opt-in)
    let pesquisa_profunda = Arc::new(orion_core::pesquisa_profunda::PesquisaProfunda::new(
        gateway.clone().map(|g| g as Arc<dyn orion_core::memory::Completer>),
        Arc::new(orion_core::pesquisa_profunda::FontesWeb { brave_key: chave_de(vec![settings.brave_api_key.clone()], &["ORION_BRAVE_API_KEY"]) }),
        settings.vault_dir.clone().or_else(orion_vault::detect_vault_path),
        Some(modos.clone()),
        true,
        orion_core::painel_web::global(),
    ));
    let monitores_web = Arc::new(orion_core::monitores_web::MonitoresWeb::new(memory.clone(), true, orion_core::monitores_web::leitor_web()));
    let mut agent = None;
    let mut delegator = None;
    let mut processos = None;
    let mut skills_cat = None;
    let mut mcp_geral = None;
    if let Some(gw) = &gateway {
        // `delegar` só aparece se alguma CLI oficial estiver instalada
        if alguma_cli() {
            delegator = Some(Arc::new(Delegator::new(memory.clone(), orion_ai::delegate::default_agents(), 600.0, 20_000)));
        }
        let mut extra = vec![];
        // Os servidores MCP sobem em segundo plano (ligar_mcp, depois do agente): um `npx` baixando o pacote
        // ou um servidor travado segurava a abertura da janela por até 50 s.
        let mcp = mcp_from_settings(&settings);
        if let Some(m) = mcp.as_ref().filter(|m| m.recursos_ativos()) {
            let _ = policy.register_tool(orion_core::mcp_client::spec_recurso(), None);
            extra.push(m.tool_recurso());
        }
        mcp_geral = mcp.clone();
        if settings.skills_enabled {
            let cat = SkillCatalog::new(
                &settings.effective_skills_dir(),
                if settings.plugins_enabled {
                    orion_core::plugins_locais::PluginStore::new(settings.effective_plugins_dir()).pastas_de_skills()
                } else {
                    vec![]
                },
            );
            if !cat.skills.is_empty() {
                let _ = policy.register_tool(orion_core::skills::tool_spec(), None);
                let arc = Arc::new(RwLock::new(cat));
                extra.push(skill_tool(arc.clone()));
                skills_cat = Some(arc);
            }
        }
        if tela.is_some() {
            let _ =
                policy.register_tool(orion_policy::ToolSpec { external: true, ..orion_policy::ToolSpec::new("buscar_tela", orion_policy::Risk::Read) }, None);
            extra.push(orion_core::screen_memory::screen_tool(memory.clone()));
        }
        // F22: casa e celular. Cada ferramenta só entra com o que ela usa: o Tailscale instalado, o Home
        // Assistant conectado (endereço + token no cofre) e a leitura do Phone Link ligada.
        if orion_core::casa::tailscale::programa().is_some() {
            let _ = policy.register_tool(orion_core::casa::spec_tailscale(), None);
            extra.push(orion_core::casa::ferramenta_tailscale());
        }
        if orion_core::casa::home_assistant::Cliente::do_cofre(&settings.home_assistant_url).is_some() {
            for spec in orion_core::casa::home_assistant::specs() {
                let _ = policy.register_tool(spec, Some((30, 60)));
            }
            extra.extend(orion_core::casa::home_assistant::ferramentas(settings.home_assistant_url.clone()));
        }
        if settings.phone_link {
            let _ = policy.register_tool(orion_core::casa::phone_link::spec(), None);
            extra.push(orion_core::casa::phone_link::ferramenta());
        }
        extra.extend(orion_core::historicos::ferramentas(historicos.clone(), &policy, settings.clipboard_days > 0, settings.command_history));
        // F04.23: subagentes só de leitura. A ferramenta é de leitura e `external` (o relatório contamina a
        // sessão); o limite de paralelos vem das configurações e as chamadas por janela de tempo são contadas.
        {
            let m = memory.clone();
            extra.push(orion_core::modo_jogo::ferramenta(modo_jogo.clone(), Arc::new(move || m.now())));
        }
        let subagentes = orion_core::subagente::Subagentes::new(settings.subagents_max);
        let _ = policy.register_tool(orion_policy::ToolSpec { external: true, ..orion_policy::ToolSpec::new(orion_core::subagente::NOME, orion_policy::Risk::Read) }, Some((10, 600)));
        extra.push(orion_core::subagente::ferramenta(subagentes.clone()));
        let mut o = Opcoes { ops: Some(ops.clone()), delegator: delegator.clone(), camera: camera_tools, extra, ..Default::default() };
        {
            // O registro fica pronto; a política filtra e nega o grupo sem opt-in.
            use orion_core::tools::*;
            // F02.24: o mesmo vault do diário (configurado ou detectado) não recebe segredo pelas ferramentas de arquivo
            let vault_das_ferramentas = settings.vault_dir.clone().or_else(orion_vault::detect_vault_path);
            o.desktop.extend(desktop::desktop_tools(60.0, 8000));
            o.desktop.extend(fs_tools::fs_tools(vault_das_ferramentas.clone()));
            // F25: as varreduras pulam as pastas bloqueadas (a política só vê a pasta pedida)
            o.desktop.extend(files_extra::files_extra_tools(settings.blocked_roots.clone()));
            o.desktop.extend(system_tools::system_tools(15.0));
            {
                let m = modos.clone();
                o.desktop.extend(system_extra::system_extra_tools(Arc::new(move || m.panico())));
            }
            // F06.25: reorganizar o vault só com o plano aprovado no cartão (a classe pede aprovação sempre)
            for (spec, limite) in vault_reorg::specs() {
                let _ = policy.register_tool(spec, Some(limite));
            }
            o.desktop.extend(vault_reorg::ferramentas(vault_das_ferramentas.clone(), settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect()));
            o.desktop.extend(documents::document_tools(vault_das_ferramentas));
            o.desktop.extend(media_extra::media_extra_tools());
            o.desktop.extend(media::media_tools(15.0));
            for (spec, limite) in apps::specs() {
                let _ = policy.register_tool(spec, Some(limite));
            }
            o.desktop.extend(apps::app_tools(orion_core::screen_memory::parse_lista(&settings.screen_exclude_apps)));
            o.desktop.extend(spotify::spotify_tools(settings.spotify_focus.clone()));
            if let Some(v) = &vision {
                o.desktop.extend(vision::vision_tools(v.clone(), settings.data_dir.join("capturas"), 20.0));
            }
            if let Some(t) = transcriber_from_settings(&settings) {
                o.desktop.extend(audio::audio_tools(t));
            }
            let pm = Arc::new(ProcessManager::new(settings.data_dir.join("processos")));
            o.desktop.extend(process_tools(pm.clone(), ops.clone()));
            processos = Some(pm);
        }
        {
            // Construir a ferramenta não faz chamada de rede.
            o.web = orion_core::tools::web::web_tools(WebOpcoes {
                search_key: chave_de(vec![settings.search_api_key.clone(), settings.embed_api_key.clone()], &["ORION_SEARCH_API_KEY", "ORION_EMBED_API_KEY"]),
                search_model: settings.search_model.clone(),
                brave_key: chave_de(vec![settings.brave_api_key.clone()], &["ORION_BRAVE_API_KEY"]),
                image_key: chave_de(
                    vec![settings.image_api_key.clone(), settings.search_api_key.clone(), settings.embed_api_key.clone()],
                    &["ORION_IMAGE_API_KEY", "ORION_SEARCH_API_KEY", "ORION_EMBED_API_KEY"],
                ),
                image_model: settings.image_model.clone(),
                image_provider: settings.image_provider.clone(),
                image_dir: Some(settings.data_dir.join("imagens")),
                cidade_padrao: settings.weather_city.clone(),
            });
            // F21.02 a F21.04: classes registradas aqui (o núcleo imutável não muda); entram no grupo da web
            let _ = policy.register_tool(orion_core::painel_web::spec_anotar(), Some((60, 300)));
            let _ = policy.register_tool(orion_core::pesquisa_profunda::spec(), Some((5, 600)));
            for spec in orion_core::monitores_web::specs() {
                let _ = policy.register_tool(spec, Some((10, 600)));
            }
            o.web.push(orion_core::pesquisa_profunda::ferramenta(pesquisa_profunda.clone()));
            o.web.extend(orion_core::monitores_web::ferramentas(monitores_web.clone()));
        }
        desktop_tool_names = o.desktop.iter().map(|tool| tool.name.clone()).collect();
        web_tool_names = o.web.iter().map(|tool| tool.name.clone()).collect();
        apply_tool_permissions(&policy, tool_permissions, &desktop_tool_names, &web_tool_names);
        let registro = default_registry(memory.clone(), o)?;
        let mut a =
            Agent::new(gw.clone(), registro, policy.clone(), memory.clone(), AgentConfig { routing: roteamento_ligado(&settings), persona: {
                let mut persona = orion_core::agent::AgentConfig::default().persona;
                let profile = orion_core::onboarding::Profile::load(&settings.data_dir)?;
                // M1 e M15: o administrador é chamado pelo nome do perfil e o papel usuário é ele mesmo
                persona = orion_core::onboarding::personalize_persona(&persona, profile.as_ref().map(|p| p.name.as_str()).unwrap_or(""));
                if let Some(p) = profile { persona.push_str(&p.context()); }
                persona.push_str(&orion_core::onboarding::style_context(&settings));
                persona
            }, ..Default::default() });
        a.ops = Some(ops.clone());
        if let Some(m) = &mcp {
            let m = m.clone();
            a.servidor_mcp = Some(Arc::new(move |n: &str| m.servidor_de(n)));
        }
        a.skills = skills_cat.clone();
        a.library = Some(biblioteca.clone());
        a.modos = Some(modos.clone());
        a.conversa = conversa.clone();
        a.custos = Some(custos.clone());
        a.compactor = compactor_from_settings(&settings, memory.clone());
        a.aprendizado = Some(aprendizado.live.clone());
        {
            // a rodada cede à conversa e ao modo jogo (F25.05) e para em pânico (F26.03)
            let (conversa, modos) = (a.conversa.clone(), modos.clone());
            aprendizado.set_parada(Arc::new(move || conversa.deve_ceder() || modos.panico()));
        }
        // F04.09: ModernBERT local quando os pesos estão instalados; senão, a heurística (e o aviso diz por quê).
        let (injection, load_status) = orion_core::injection_onnx::guard(settings.injection_model.as_deref());
        match load_status {
            Ok(()) => tracing::info!("guarda de injeção: {}", injection.classifier()),
            Err(e) => tracing::info!("guarda de injeção: heurística ({e})"),
        }
        a.injection = Some(Arc::new(injection));
        a.injection_enabled = live.injection.clone();
        if let Some(vault) = settings.vault_dir.clone().or_else(orion_vault::detect_vault_path) {
            a.after_turn = Some(crate::diary::hook(memory.clone(), vault.clone(), settings.data_dir.join("imagens"), live.diary.clone()));
            // F06.11: resumo final de cada conversa parada, pelo modelo local (só com ele instalado)
            if let Some(c) = &a.compactor {
                crate::resumos::spawn_loop(memory.clone(), c.clone(), vault, settings.data_dir.join("imagens"), live.diary.clone(), modos.clone(), a.conversa.clone());
            }
        }
        agent = Some(Arc::new(a));
        if let Some(ag) = &agent { subagentes.ligar(ag); }
        if let (Some(m), Some(ag)) = (&mcp, &agent) {
            ligar_mcp(m.clone(), ag.clone(), policy.clone(), settings.mcp_index_at);
        }
    }
    // Ao abrir o Orion, a pasta do vault é atualizada da main (só fast-forward). Falha vira aviso no log;
    // nunca impede o Orion de subir.
    // Modo pânico impede qualquer acesso à rede, inclusive este pull.
    orion_vault::set_full_sync(settings.vault_sync);
    // F27.02: a barreira do modo offline vale para o processo inteiro e para o atualizador
    orion_ai::rede::set_offline(settings.offline);
    orion_vault::set_offline(settings.offline);
    marcar_offline_no_atualizador(&settings.data_dir, settings.offline);
    let vault_sync_task = settings
        .vault_dir
        .clone()
        .or_else(orion_vault::detect_vault_path)
        .map(|vault| crate::vault_sync::spawn_loop(vault, memory.clone(), live.vault_sync.clone(), modos.clone()));
    let started_at = orion_core::util::agora();
    // conexões MCP revisadas (host) + catálogo + agenda (leitura) + propostas + planos de arquivos
    let accounts = orion_core::accounts::Accounts::new(memory.clone());
    let configs = settings
        .mcp_connections
        .iter()
        .map(orion_core::extensions::host::parse_config)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("ORION_MCP_CONNECTIONS inválido: {e}"))?;
    let mcp_host = Arc::new(
        orion_core::extensions::host::MCPHost::new(configs, std::time::Duration::from_secs(5), Some(accounts.factory())).map_err(|e| anyhow::anyhow!(e))?,
    );
    *accounts.host.write() = Some(mcp_host.clone());
    mcp_host.set_enabled(settings.mcp_enabled);
    mcp_host.start().await;
    let registro_ext = agent.as_ref().map(|a| a.tools.clone()).unwrap_or_default();
    let catalog = Arc::new(orion_core::extensions::catalog::Catalog::new(mcp_host.clone(), registro_ext.clone(), policy.clone()));
    if let Some(a) = &agent {
        let c = catalog.clone();
        *a.refresh_tools.write() = Some(Arc::new(move || {
            let c = c.clone();
            Box::pin(async move {
                let _ = c.refresh().await;
            })
        }));
    }
    if catalog.refresh().await.is_err() {
        tracing::warn!("mcp_catalog_unavailable");
    }
    let calendar = orion_core::calendar::Calendar::new(memory.clone(), mcp_host.clone(), registro_ext, policy.clone());
    let events = orion_core::calendar_events::Events::new(calendar.clone());
    let file_plans = orion_core::file_plans::FilePlans::new(events.clone());
    orion_core::development::Development::registrar(memory.clone(), &catalog.registry, policy.clone());
    let fontes = settings
        .skill_sources
        .iter()
        .map(orion_core::extensions::skill_runtime::SkillSource::parse)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("ORION_SKILL_SOURCES inválido: {e}"))?;
    let skill_runtime = orion_core::extensions::skill_runtime::SkillRuntime::new(&fontes);
    if let Some(ids) = memory.meta_get("skills:pausadas").and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok()) {
        for id in ids {
            skill_runtime.pausar(&id);
        }
    }
    skill_runtime.enabled.store(settings.skills_enabled,std::sync::atomic::Ordering::SeqCst);
    skill_runtime.attach_tools(&catalog.registry, &policy);
    let extensions = match orion_core::extensions::manager::PluginManager::with_runtime_state(
        &settings.data_dir.join("extensions"),
        skill_runtime.clone(),
        mcp_host.clone(),
        catalog.clone(),
        policy.clone(),
        preserve_extensions,
    ) {
        Ok(m) => {
            let urls = orion_core::extensions::catalogo::urls_validas(&settings.plugin_catalogs).map_err(|e| anyhow::anyhow!("ORION_PLUGIN_CATALOGS: {e}"))?;
            *m.catalogos.write() = Some(Arc::new(orion_core::extensions::catalogo::Catalogos::new(settings.effective_catalog_dir(), urls)));
            Some(Arc::new(m))
        }
        Err(e) => {
            tracing::warn!("extensões indisponíveis: {}", e.0);
            None
        }
    };
    let export_credentials = Arc::new(orion_core::export_credentials::ExportCredentials::new(memory.clone()));
    orion_core::mcp_export::registrar_specs(&policy);
    let export = Arc::new(orion_core::mcp_export::Export { memory: memory.clone(), policy: policy.clone(), creds: export_credentials.clone() });
    let downloads = Arc::new(orion_core::downloads::Downloads::new(settings.data_dir.join("regras_downloads.yaml"), memory.clone(), policy.path_guard.clone()));
    let rotinas = Arc::new(orion_core::rotinas::RotinaStore::new(settings.data_dir.join("rotinas"), memory.clone()));
    // F12.07 (opt-in): previsão de hoje no briefing, pelo Open-Meteo (sai só o nome da cidade)
    let clima_briefing: Option<Arc<orion_core::briefing::Clima>> = settings.briefing_weather.then(|| {
        let cidade = settings.weather_city.clone();
        Arc::new(move || orion_core::briefing::clima_de_hoje(&cidade)) as Arc<orion_core::briefing::Clima>
    });
    let (executor_rotinas, tarefas_bg) = match &agent {
        Some(a) => {
            let mut ex = orion_core::rotinas::Executor::new(rotinas.clone(), a.tools.clone(), policy.clone(), memory.clone(), ops.clone());
            ex.modos = Some(modos.clone());
            let o = ops.clone();
            let nome = nome_do_usuario(orion_core::onboarding::Profile::load(&settings.data_dir).ok().flatten().as_ref());
            let cl = clima_briefing.clone();
            ex.briefing = Some(Arc::new(move || orion_core::briefing::build_briefing(&o, orion_core::util::agora(), &nome, None, cl.as_deref())));
            let tb = orion_core::tarefas_bg::TarefasBg::new(memory.clone(), ops.clone(), a.clone(), Some(custos.clone()), Some(modos.clone()));
            // a fila retoma e os laços das rotinas sobem em `iniciar_fundo`, depois que o núcleo antigo
            // (reconfigurar) já parou: senão dois núcleos rodam a mesma tarefa e a mesma rotina
            (Some(Arc::new(ex)), Some(Arc::new(tb)))
        }
        None => (None, None),
    };
    // F26: a fila e a pausa sobem aqui; a coleta e a varredura, em `iniciar_fundo` (um núcleo por vez)
    let automelhoria = orion_core::self_improve::scan::SelfImprove::new(
        memory.clone(),
        conversa.clone(),
        &settings.data_dir,
        settings.self_improve_repo.clone(),
    );
    // F26.05: o que os ajustes não resolvem vai para a fila, só com a automelhoria ligada
    aprendizado.set_fila(automelhoria.clone());
    let automelhoria_prs = orion_core::automelhoria_pr::agenda::AgendaPrs::new(automelhoria.clone(), memory.clone(), settings.clone(), delegator.clone());
    // Maestro: o Sonnet planeja pela CLI da assinatura e o Orion executa (só lê e propõe)
    let canvas = Arc::new(orion_core::canvas::CanvasStore::open(&settings.data_dir));
    let maestro = agent.as_ref().map(|a| orion_core::maestro::Maestro::new(&settings.data_dir, delegator.clone(), a.clone(), ops.clone(), Some(modos.clone()), canvas.clone()));
    let ler_depois = Arc::new(orion_core::ler_depois::LerDepois::new(
        memory.clone(),
        settings.vault_dir.clone(),
        settings.web_tools,
        gateway.clone().map(|g| g as Arc<dyn orion_core::memory::Completer>),
        Some(modos.clone()),
    ));
    ler_depois.retomar_pendentes();
    let pesquisa = match (&agent, &settings.vault_dir) {
        (Some(a), Some(v)) if settings.web_tools => {
            let cap = orion_core::capture::Capturer::new(v.clone(), &settings.capture_folder);
            match orion_core::research::NightResearch::new(memory.clone(), a.clone(), cap, &settings.research_topics, &settings.research_at) {
                Ok(p) => Some(Arc::new(p)),
                Err(e) => anyhow::bail!(e),
            }
        }
        _ => {
            if !settings.research_at.is_empty() {
                tracing::warn!("pesquisa noturna pedida, mas faltam gateway, ORION_WEB_TOOLS ou o vault");
            }
            None
        }
    };
    let financas = Arc::new(orion_core::vida::Financas::new(memory.clone()));
    let study = Arc::new(orion_core::study::Study::new(memory.clone()));
    let precos = Arc::new(orion_core::vida::Precos::new(memory.clone()));
    let foco = Arc::new(orion_core::vida::Foco::new(settings.focus_distractions.split(';').filter(|d| !d.trim().is_empty()).map(String::from).collect()));
    let revisao = Arc::new(orion_core::vida::Revisao::new(settings.vault_dir.clone()));
    if let Some(t) = &tela {
        // escudo de foco: só pergunta, nunca fecha nada (REGRAS.md: o escudo de foco pergunta; nunca bloqueia, fecha nem segura nada)
        let (f, o) = (foco.clone(), ops.clone());
        *t.on_capture.lock() = Some(Arc::new(move |alvo: &str| {
            if f.pergunta_permitida(alvo) {
                let _ = o.notify(
                    "foco",
                    &format!("isso é do marco da semana? ({})", alvo.chars().take(80).collect::<String>()),
                    Some(&format!("foco:{}", orion_core::util::agora() as i64)),
                    false,
                );
            }
        }));
    }
    let gateway_local: Option<Arc<dyn orion_core::memory::Completer>> = local_gateway(&settings, 60.0).map(|g| Arc::new(g) as Arc<dyn orion_core::memory::Completer>);
    let vida_canal =
        Arc::new(orion_core::vida::VidaCanal::new(memory.clone(), financas.clone(), precos.clone(), foco.clone(), revisao, ops.clone(), gateway_local.clone()));
    let diario = Arc::new(orion_core::diario::Diario::new(memory.clone(), financas.clone(), settings.vault_dir.clone(), settings.repos.clone(), gateway_local.clone()));
    let agenda = Arc::new(orion_core::google_agenda::GoogleAgenda::new(memory.clone()));
    let vigia = vigia_from_settings(&settings, memory.clone(), tela.clone(), ops.clone(), detector.clone(), avistamentos.clone());
    let legenda = if settings.subtitles {
        // F15.08: sem modelo próprio da legenda, usa o Whisper local do ditado
        settings.subtitle_model.as_ref().or(settings.local_stt_model.as_ref()).and_then(|modelo| match orion_core::legenda::criar_transcritor(&modelo.to_string_lossy(), settings.subtitle_translate) {
            Ok(tr) => {
                let mut leg = orion_core::legenda::Legenda::new(tr, 200.0);
                leg.traduzindo = settings.subtitle_translate;
                Some(Arc::new(leg))
            }
            Err(e) => {
                tracing::warn!("legenda desligada: {e}");
                None
            }
        })
    } else {
        None
    };
    // Agenda do briefing (REGRAS.md: agenda do briefing é leitura fixa, sem modelo): só com o e-mail e a
    // ferramenta configurados e a ferramenta classificada como leitura no mcp.json; sem isso, desligada.
    let agenda_briefing: Option<Arc<orion_core::briefing::Agenda>> = match &mcp_geral {
        Some(m) if !settings.briefing_calendar_email.trim().is_empty() && !settings.briefing_calendar_tool.trim().is_empty() => {
            let (mc, h) = (m.clone(), tokio::runtime::Handle::current());
            let call: orion_core::agenda::Chamada = Arc::new(move |tool: &str, args: serde_json::Map<String, serde_json::Value>| {
                let (mc, h, tool) = (mc.clone(), h.clone(), tool.to_string());
                // thread própria: quem chama já está fora do executor (spawn_blocking), mas `block_on` nunca
                // pode rodar numa thread do executor
                std::thread::spawn(move || h.block_on(async move { mc.call(&tool, args, 30.0).await }))
                    .join()
                    .map_err(|_| anyhow::anyhow!("consulta da agenda interrompida"))
            });
            let o = ops.clone();
            let audit: orion_core::agenda::Audit = Arc::new(move |e: &serde_json::Value| o.audit_add(e).map(|_| ()).map_err(Into::into));
            orion_core::agenda::agenda_do_briefing(settings.briefing_calendar_tool.trim(), &settings.briefing_calendar_email, &m.specs(), call, Some(audit))
                .map(|a| Arc::new(move |agora: f64| a.consultar(agora)) as Arc<orion_core::briefing::Agenda>)
        }
        _ => None,
    };
    // F23.03: sem a agenda do MCP, o briefing lê a cópia local do Google Calendar (vazia sem conta conectada)
    let agenda_briefing = agenda_briefing.or_else(|| {
        let m = memory.clone();
        Some(Arc::new(move |_agora: f64| {
            let linhas = orion_core::google_agenda::agenda_de_hoje(&m);
            (!linhas.is_empty()).then(|| linhas.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n"))
        }) as Arc<orion_core::briefing::Agenda>)
    });
    // F15.09: narrado pela voz instalada no computador, sem rede; agenda e clima como no briefing em texto
    let briefing_audio = {
        let narrador = Arc::new(orion_core::briefing_audio::NarradorLocal { voz: settings.briefing_audio_voice.clone() });
        let b = orion_core::briefing_audio::BriefingAudio::new(ops.clone(), &settings.data_dir, &nome_atual(&settings.data_dir), narrador)
            .com_clima(clima_briefing.clone())
            .com_modos(modos.clone());
        b.definir_agenda(agenda_briefing.clone());
        Arc::new(b)
    };
    let telegram = match (&agent, Some(settings.telegram_token.clone()).filter(|t| !t.is_empty()).or_else(|| get_secret("ORION_TELEGRAM_TOKEN"))) {
        // M3 adiada: o bot fica fora mesmo com token e IDs salvos (orion_core::channels::TELEGRAM_LIGADO)
        (_, Some(_)) if !orion_core::channels::TELEGRAM_LIGADO => {
            tracing::info!("telegram fora por enquanto (M3 adiada)");
            None
        }
        (Some(a), Some(token)) if settings.telegram_enabled && !settings.telegram_allowed_users.is_empty() => {
            let cap = settings.vault_dir.as_ref().map(|v| Arc::new(orion_core::capture::Capturer::new(v.clone(), &settings.capture_folder)));
            match orion_core::channels::telegram::TelegramChannel::new(
                &token,
                &settings.telegram_allowed_users,
                a.clone(),
                memory.clone(),
                a.policy.approvals.clone(),
                ops.clone(),
                transcriber.clone(),
                cap,
            ) {
                Ok(t) => {
                    *t.modos.lock() = Some(modos.clone());
                    *t.nome.lock() = nome_atual(&settings.data_dir);
                    *t.agenda.lock() = agenda_briefing.clone();
                    *t.clima.lock() = clima_briefing.clone();
                    *t.eventos.lock() = settings.telegram_events.split(',').map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect();
                    if settings.telegram_voice_reply {
                        *t.speaker.lock() = speaker.clone();
                    }
                    let (tl, mem) = (tela.clone(), memory.clone());
                    *t.tela.lock() = Some(Arc::new(move |acao: &str| orion_core::screen_memory::comando_tela(tl.as_deref(), &mem, acao)));
                    *t.ler_depois.lock() = Some(ler_depois.clone());
                    *t.vida.lock() = Some(vida_canal.clone());
                    *t.rotinas.lock() = Some(rotinas.clone());
                    *t.executor_rotinas.lock() = executor_rotinas.clone();
                    if let Some(cd) = &camera_descrever {
                        let cd = cd.clone();
                        *t.camera.lock() = Some(Arc::new(move |pergunta: &str| {
                            let r = cd(pergunta);
                            if r["ok"] == serde_json::json!(true) {
                                r["descricao"].as_str().unwrap_or("").to_string()
                            } else {
                                format!("Não consegui olhar: {}", r["erro"].as_str().unwrap_or("falha"))
                            }
                        }));
                    }
                    {
                        let (repos, bdir, tb, dl) = (settings.repos.clone(), settings.effective_backup_dir(), tarefas_bg.clone(), downloads.clone());
                        *t.desligar.lock() = Some(Arc::new(move || {
                            let pasta =
                                dl.estado()["pasta"].as_str().map(PathBuf::from).unwrap_or_else(|| orion_core::downloads::dirs_home().join("Downloads"));
                            let tarefas = tb.as_ref().and_then(|x| x.listar(50).ok()).unwrap_or_default();
                            orion_core::desligar::texto(&orion_core::desligar::posso_desligar(&repos, Some(&bdir), &pasta, &tarefas))
                        }));
                    }
                    Some(Arc::new(t))
                }
                Err(e) => {
                    tracing::error!("telegram desligado: {e}");
                    None
                }
            }
        }
        (None, Some(_)) => {
            tracing::error!("telegram desligado: configure os modelos (ORION_PROVEDORES ou ORION_GATEWAY_URL/MODEL)");
            None
        }
        (_, Some(_)) if !settings.telegram_enabled => {
            tracing::info!("telegram desligado nas Configurações");
            None
        }
        (_, Some(_)) => {
            tracing::error!("telegram desligado: defina ORION_TELEGRAM_ALLOWED_USERS (default-deny)");
            None
        }
        _ => None,
    };
    let jobs = if settings.jobs_enabled {
        use orion_core::jobs::JobRunner;
        let mut j = JobRunner::new(memory.clone(), ops.clone(), jobs_config(&settings)?)
            .map_err(|e| anyhow::anyhow!(e))?
            .com_custos(custos.clone())
            .com_modos(modos.clone())
            .com_downloads(downloads.clone())
            .com_historicos(historicos.clone())
            .com_aprendizado(aprendizado.clone());
        if let Some(a) = &agenda_briefing {
            j = j.com_agenda(a.clone());
        }
        if let Some(c) = &clima_briefing {
            j = j.com_clima(c.clone());
        }
        if settings.briefing_audio {
            j = j.com_briefing_audio(briefing_audio.clone());
        }
        if let Some(vg) = &vigia {
            j = j.com_vigia(vg.clone());
        }
        // F12.04 (opt-in): tarefa do Agendador do Windows acorda o PC para o próximo horário
        #[cfg(windows)]
        if settings.wake_pc {
            j = j.com_despertador(Arc::new(orion_platform::despertar::agendar));
        } else {
            // desligado: some a tarefa que ficou de quando estava ligado (o PC não acorda mais)
            std::thread::spawn(|| {
                if let Err(e) = orion_platform::despertar::agendar(None) {
                    tracing::warn!("não deu para apagar o despertar do Agendador: {e}");
                }
            });
        }
        // F06.12: com o diário do vault ligado (ORION_VAULT_DIARIO), o resumo do dia vira nota em Memória/Diário
        // a chave é lida a cada gravação: desligar o diário nas Configurações vale na hora
        if let Some(vault) = settings.vault_dir.clone() {
            j = com_relatorios_no_vault(j, vault, &live.diary);
        }
        if let Some(gw) = &gateway {
            if settings.consolidate {
                j = j.com_consolidator(Arc::new(orion_core::memory::consolidate::Consolidator::new(memory.clone(), gw.clone())));
            }
            if settings.weekly_ai {
                j = j.com_leitura_semanal(gw.clone());
            }
        }
        if let Some(pm) = &processos {
            j = j.com_processos(pm.clone());
        }
        if !settings.sleep_at.is_empty() {
            let gw_c = gateway.clone().map(|g| g as Arc<dyn orion_core::memory::Completer>);
            let mut sono = orion_core::memory::sleep::SleepCycle::new(memory.clone(), ops.clone(), gw_c, &settings.sleep_at).map_err(|e| anyhow::anyhow!(e))?;
            sono.sonhos = true; // E10.9: o sono também sonha uma ideia (fica pendente até o 'boa')
            j = j.com_sono(Arc::new(sono));
        }
        // resumo da noite do vault: só com o modelo local e o vault; a rodada cede à conversa, ao modo jogo e ao
        // pânico (REGRAS.md: o texto do vault não sai do computador)
        if settings.night_summary {
            if let (Some(vault), Some(gw)) = (settings.vault_dir.clone().or_else(orion_vault::detect_vault_path), local_gateway(&settings, 900.0)) {
                let bloqueadas: Vec<std::path::PathBuf> = settings.blocked_roots.iter().map(|p| std::path::PathBuf::from(orion_policy::paths::norm(&p.to_string_lossy()))).collect();
                let resumo = orion_core::memory::night_summary::NightSummary::new(memory.clone(), ops.clone(), vault, bloqueadas, Arc::new(gw), &settings.night_summary_at).map_err(|e| anyhow::anyhow!(e))?;
                let (conversa, modos) = (conversa.clone(), modos.clone());
                j = j.com_resumo_noite(Arc::new(resumo.com_parada(Arc::new(move || conversa.deve_ceder() || modos.jogando() || modos.panico()))));
            } else {
                tracing::info!("resumo da noite ligado, mas sem vault ou sem modelo local: não roda");
            }
        }
        if let Some(p) = &pesquisa {
            j = j.com_pesquisa(p.clone());
        }
        if let Some(t) = &tela {
            j = j.com_tela(t.clone());
        }
        {
            let mut v = orion_core::vida::VidaJobs::new(
                memory.clone(),
                financas.clone(),
                ops.clone(),
                settings.vault_dir.clone(),
                settings.repos.clone(),
                &settings.diary_at,
                &settings.weekly_review_at,
            );
            v = v.com_diario(diario.clone());
            if settings.web_tools {
                // F23.04: preço lido na página do produto, com a barreira de rede dos monitores de páginas
                let (leitor, h) = (orion_core::precos_web::leitor_web(), tokio::runtime::Handle::current());
                v = v.com_paginas(Arc::new(move |url: &str| h.block_on(leitor(url.to_string()))));
            }
            if let Some(a) = &agent {
                // E10.5: usa a pesquisa da web; a cota já foi checada no job
                let (tools, h) = (a.tools.clone(), tokio::runtime::Handle::current());
                v = v.com_precos(
                    precos.clone(),
                    Arc::new(move |consulta: &str| {
                        let t = tools.read().get("pesquisar_internet").cloned()?;
                        let mut args = serde_json::Map::new();
                        args.insert("query".into(), serde_json::json!(consulta));
                        args.insert("max_resultados".into(), serde_json::json!(5));
                        Some(h.block_on(t.run(args)))
                    }),
                );
            }
            j = j.com_vida(Arc::new(v));
        }
        Some(Arc::new(j))
    } else {
        None
    };
    let budget = Arc::new(orion_ai::budget::Budget::load(memory.clone())?);
    if let Some(g) = &gateway {
        *g.weekly_budget.lock() = Some(budget.clone());
    }
    if let Some(d) = &delegator {
        *d.weekly_budget.lock() = Some(budget.clone());
    }
    *custos.budget.write() = Some(budget.clone());
    let voz = Arc::new(orion_core::voice::VozStats::default());
    let estado_voz = Arc::new(orion_core::vida::EstadoVoz::default());
    let desktop_wake = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let escuta = listen_from_settings(&settings, agent.clone(), transcriber.clone(), speaker.clone(), memory.clone(), modos.clone(), desktop_wake.clone());
    let voz_painel = {
        let vz = voz.clone();
        let esc = escuta.clone();
        let clique = settings.voice_enabled && agent.is_some() && transcriber.is_some();
        let fala = settings.voice_enabled && settings.voice_speak && speaker.is_some();
        let wake_pedida = settings.wake_enabled;
        let clap_pedida = settings.clap_enabled;
        let clap_acao = settings.clap_action.clone();
        Arc::new(move || {
            let mut v = vz.estado(clique, fala, false);
            v["escuta"] = esc.as_ref().map(|e| e.estado()).unwrap_or_else(|| {
                serde_json::json!({
                    "pedida": wake_pedida, "ouvindo": false, "pausada": false,
                    "ativacoes": 0, "ultima": null, "ultimo_erro": null,
                })
            });
            v["palmas"] = serde_json::json!({
                "pedida": clap_pedida,
                "ouvindo": esc.as_ref().is_some_and(|e| clap_pedida && e.estado()["escutando"] == serde_json::json!(true)),
                "acao": clap_acao,
                "acionadas": esc.as_ref().map(|e| e.stats.lock().palmas).unwrap_or(0),
                "recusadas": 0,
                "picos_ultima_hora": 0,
            });
            v
        }) as orion_core::painel::Fonte
    };
    let painel = Arc::new(orion_core::painel::Painel {
        started_at,
        memory: memory.clone(),
        ops: ops.clone(),
        policy: policy.clone(),
        agent: agent.clone(),
        delegator: delegator.clone(),
        modos: Some(modos.clone()),
        custos: Some(custos.clone()),
        jobs: jobs.clone().map(|j| Arc::new(move || j.estado()) as orion_core::painel::Fonte),
        mcp: mcp_geral.clone().map(|m| Arc::new(move || serde_json::json!(m.status())) as orion_core::painel::Fonte),
        telegram_ativo: Some({
            let ativo = telegram.is_some();
            Arc::new(move || ativo)
        }),
        tela: tela.clone().map(|t| Arc::new(move || t.estado()) as orion_core::painel::Fonte),
        voz: Some(voz_painel),
    });
    let nuvem = settings.nuvem.then(|| {
        let pasta = if settings.nuvem_dir.trim().is_empty() { std::env::current_dir().unwrap_or_default() } else { std::path::PathBuf::from(settings.nuvem_dir.trim()) };
        Arc::new(orion_core::nuvem::Nuvem::new(memory.clone(), pasta, settings.codex_env.clone(), 180.0))
    });
    if let Some(t) = &telegram {
        *t.nuvem.lock() = nuvem.clone();
        let p = painel.clone();
        *t.painel.lock() = Some(Arc::new(move || orion_core::painel::texto_do_painel(&p.montar())));
    }
    let dependencias = orion_core::dependencias::Auditoria::new(memory.clone(), ops.clone(), settings.data_dir.clone(), settings.repos.clone());
    Ok(Arc::new(AppState {
        dependencias,
        background_jobs: Default::default(),
        modo_jogo,
        modo_jogo_fundo: Default::default(),
        reunioes: reunioes_do_processo(settings.meetings),
        reunioes_fundo: Default::default(),
        vault_sync_task: parking_lot::Mutex::new(vault_sync_task),
        rotinas_fundo: Default::default(),
        runtime_preferences: parking_lot::Mutex::new(runtime_preferences),
        audio:Arc::new(crate::native_resources::Audio::default()),
        caption_stop:Default::default(),
        tool_permissions: parking_lot::Mutex::new(tool_permissions),
        desktop_tool_names,
        web_tool_names,
        accounts: Some(accounts),
        ponte: Default::default(),
        imagens_ponte: Default::default(),
        mcp_host: Some(mcp_host),
        catalog: Some(catalog),
        calendar: Some(calendar),
        events: Some(events),
        file_plans: Some(file_plans),
        skill_runtime,
        extensions,
        started_at,
        painel,
        jobs,
        mcp: mcp_geral,
        ler_depois,
        pesquisa_profunda,
        monitores_web,
        desfazer: Default::default(),
        export_credentials,
        export,
        pesquisa,
        tela,
        telegram,
        financas,
        study,
        precos,
        diario,
        agenda,
        foco,
        vida_canal,
        gateway_local,
        historicos,
        downloads,
        rotinas,
        executor_rotinas,
        tarefas_bg,
        automelhoria,
        automelhoria_prs,
        maestro,
        canvas,
        nuvem,
        camera_descrever,
        vigia,
        legenda,
        speaker,
        briefing_audio,
        transcriber,
        voz,
        estado_voz,
        escuta,
        desktop_wake,
        live,
        aprendizado,
        settings,
        memory,
        policy,
        ops,
        auth,
        two_factor: Default::default(),
        agent,
        gateway,
        biblioteca,
        modos,
        custos,
        budget,
        delegator,
        processos,
        skills: skills_cat,
    }))
}

#[allow(clippy::too_many_arguments)]
fn listen_from_settings(
    settings: &Settings,
    agent: Option<Arc<Agent>>,
    transcriber: Option<Arc<orion_ai::transcribe::Transcriber>>,
    speaker: Option<Arc<dyn orion_core::voice::Speaker>>,
    memory: Arc<Store>,
    modos: Arc<Modos>,
    open: Arc<std::sync::atomic::AtomicBool>,
) -> Option<Arc<orion_core::wake::WakeListener>> {
    #[cfg(windows)]
    {
        use orion_core::wake::*;
        if !settings.wake_enabled && !settings.clap_enabled {
            return None;
        }
        // (REGRAS.md: palmas só abrem; nunca aprovam nem executam) As palmas não dependem da palavra de
        // ativação: se faltar o modelo da palavra, o motor ou o agente, a escuta segue só com as palmas.
        let mut wake_on = settings.wake_enabled;
        let mut wake_aviso: Option<String> = None;
        let mut detector: Box<dyn Detector> = Box::new(DetectorInerte);
        // F15.05: Silero local decide o que é fala (sem modelo ou sem motor ONNX, fica a energia). Uma
        // sessão por fluxo: o estado recorrente do detector da palavra e o do fim do pedido são separados.
        let silero_model = if settings.wake_vad == "silero" { discover_model(settings, "vad") } else { None };
        let silero = || -> Option<Box<dyn SpeechVad>> {
            let model = silero_model.as_ref()?;
            match orion_core::vad_silero::Silero::load(model) {
                Ok(v) => Some(Box::new(v)),
                Err(e) => {
                    tracing::info!("VAD Silero indisponível ({e}); usando energia");
                    None
                }
            }
        };
        if wake_on {
            if settings.wake_engine == "whisper" {
                // Padrão: Whisper local (base quantizado) com VAD antes; dispensa modelo treinado.
                match settings.wake_model.clone().or_else(|| discover_model(settings, "wake-stt")) {
                    Some(model) => match orion_core::native_audio::whisper_wake(&model, settings.local_stt_gpu) {
                        Ok(d) => detector = Box::new(match silero() { Some(vad) => d.with_vad(vad), None => d }),
                        Err(e) => {
                            tracing::warn!("palavra de ativação desligada: {e}");
                            wake_aviso = Some(format!("palavra de ativação desligada: {e}"));
                            wake_on = false;
                        }
                    },
                    None => {
                        tracing::warn!("palavra de ativação desligada: falta o modelo Whisper da palavra (ggml-base-q5_1.bin)");
                        wake_aviso = Some("palavra de ativação desligada: baixe o modelo \"Whisper base Q5 (palavra Orion)\" na tela de Modelos".into());
                        wake_on = false;
                    }
                }
            } else if settings.wake_engine != "openwakeword" {
                tracing::warn!("palavra de ativação desligada: motor sem suporte ({})", settings.wake_engine);
                wake_on = false;
            } else if let Some(model) = &settings.wake_model {
                match orion_core::native_audio::OpenWakeWord::load(model, settings.wake_threshold as f32) {
                    Ok(d) => detector = Box::new(cascata_orion(settings, Box::new(d), silero())),
                    Err(e) => {
                        // Motivo real (ex.: bundle "candidate" não validado com áudio real) vai ao estado da
                        // escuta; antes a palavra ficava desligada sem nenhum sinal para o usuário.
                        tracing::warn!("palavra de ativação desligada: {e}");
                        wake_aviso = Some(format!("palavra de ativação desligada: {e}"));
                        wake_on = false;
                    }
                }
            } else {
                tracing::warn!("palavra de ativação desligada: falta modelo ONNX treinado para Orion");
                wake_aviso = Some("palavra de ativação desligada: defina ORION_WAKE_MODEL (orion.onnx + orion.json validado)".into());
                wake_on = false;
            }
        }
        if !wake_on && !settings.clap_enabled {
            return None;
        }
        let device = settings.wake_device.clone();
        let source: SourceFactory = Arc::new(move || orion_core::native_audio::CpalSource::open(&device).map(|s| Box::new(s) as Box<dyn AudioSource>));
        let config = WakeConfig {
            clap_enabled: settings.clap_enabled,
            silence_s: settings.wake_silence_s,
            max_record_s: settings.wake_max_s,
            max_per_hour: settings.wake_max_per_hour as usize,
            clap_max_per_hour: settings.clap_max_per_hour as usize,
            calibrate_frames: 64,
            clap_ratio: settings.clap_ratio,
            ..Default::default()
        };
        // Toca a fala pela saída de áudio do próprio Orion (sem depender de ffplay/mpv/mpg123 no PATH).
        let play: PlayFn = Arc::new(|audio: &[u8]| orion_voice::play_audio(audio, &|| false).is_ok());
        let runtime = if wake_on { agent.zip(transcriber) } else { None };
        let (listener, wake_on) = match runtime {
            Some((agent, transcriber)) => (
                WakeListener::from_runtime(detector, source, agent, transcriber, speaker, memory, config, None, Some(play), Some(modos.clone())),
                true,
            ),
            None => {
                if wake_on {
                    tracing::warn!("palavra de ativação desligada: configure agente e transcrição local; palmas seguem ativas");
                }
                if !settings.clap_enabled {
                    return None;
                }
                (Arc::new(WakeListener::new(Box::new(DetectorInerte), source, Arc::new(|_| {}), Some(memory), config, None)), false)
            }
        };
        if wake_on && settings.voice_barge_in {
            let device = settings.wake_device.clone();
            let delay = settings.voice_aec_delay_ms;
            *listener.interruptible_player.lock() = Some(Arc::new(move |mp3, noise_threshold, abort| {
                orion_voice::play_interruptible(mp3, &device, delay, noise_threshold, abort).map_err(|_| "reprodução com AEC3 indisponível".into())
            }));
        }
        if wake_on {
            *listener.vad.lock() = silero();
        }
        if let Some(aviso) = wake_aviso {
            listener.stats.lock().ultimo_erro = aviso;
        }
        *listener.modos.lock() = Some(modos);
        *listener.on_activate.lock() = Some(Arc::new(move || {
            open.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        Some(listener)
    }
    #[cfg(not(windows))]
    {
        let _ = (settings, agent, transcriber, speaker, memory, modos, open);
        None
    }
}

/// Persiste só a lista/modelos: as chaves continuam no cofre do SO
/// (REGRAS.md: segredos nunca em log, audit ou processo filho).
/// Onde fica a ordem por tipo de pedido escolhida em Configurações (F03.04).
pub const ORDEM_POR_TIPO_META: &str = "providers:order_by_type";

pub fn load_providers(settings: &mut Settings, memory: &Store) -> anyhow::Result<()> {
    if settings.providers_explicit { return Ok(()); }
    let mut providers = match memory.meta_get("providers:configuration") {
        Some(value) => orion_ai::provedores::parse_provedores(&value).map_err(anyhow::Error::msg)?,
        None => vec![],
    };
    // Só os antigos valores automáticos exatos migram; ambiente e personalizações prevalecem
    // (REGRAS.md: portabilidade; nuvem por padrão, custo zero).
    for provider in &mut providers {
        let legacy = orion_ai::provedores::ProvedorConf { id: "gemini".into(), padrao: provider.padrao.clone(), ..Default::default() };
        if matches!(provider.padrao.as_str(), "gemini-2.5-flash" | "gemini-3.8-flash") && *provider == legacy {
            *provider = orion_ai::provedores::defaults("gemini").expect("Gemini no catálogo");
        }
    }
    for (id, _) in orion_ai::provedores::CATALOGO {
        if !providers.iter().any(|p| p.id == *id) && get_secret(&orion_ai::provedores::chave_env(id)).is_some_and(|key| !key.trim().is_empty()) {
            if let Some(provider) = orion_ai::provedores::defaults(id) { providers.push(provider); }
        }
    }
    providers.sort_by_key(|p| orion_ai::provedores::CATALOGO.iter().position(|(id, _)| *id == p.id).unwrap_or(usize::MAX));
    // Ordem escolhida em Configurações (prioridade do fallback). Quem não está na lista segue a ordem do catálogo, depois.
    if let Some(ordem) = memory.meta_get("providers:order").and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok()) {
        providers.sort_by_key(|p| ordem.iter().position(|id| *id == p.id).unwrap_or(usize::MAX));
    }
    // F03.04: a ordem por tipo de pedido escolhida em Configurações vale por cima da do `.env`.
    if let Some(por_tipo) = memory.meta_get(ORDEM_POR_TIPO_META).and_then(|v| orion_core::config::ordem_por_tipo(&v).ok()) {
        settings.ordem_por_tipo = por_tipo;
    }
    memory.meta_set("providers:configuration", Some(&serde_json::to_string(&providers)?))?;
    settings.provedores = providers;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn briefing_usa_o_nome_do_perfil() {
        let perfil: orion_core::onboarding::Profile = serde_json::from_value(serde_json::json!({
            "version":1,"user":"maria","name":"  Maria Souza ","language":"pt-BR","vault":null,"projects":null,
            "backup":null,"telegram_users":[],"telegram_2fa":false})).unwrap();
        assert_eq!(nome_do_usuario(Some(&perfil)), "Maria");
        assert_eq!(nome_do_usuario(None), orion_core::jobs::JobsConfig::default().nome);
    }
}

/// Gatilho `horario` das rotinas (F12.11): a cada minuto novo, roda as concedidas daquele HH:MM.
/// O executor confere concessão, pânico e não perturbe (REGRAS.md: automação sua vale pelo arquivo
/// concedido; pânico é corte; não perturbe só segura).
pub(crate) fn relogio_de_rotinas(rotinas: Arc<orion_core::rotinas::RotinaStore>, ex: Arc<orion_core::rotinas::Executor>, ops: Arc<orion_store::ops::Operations>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ultimo = String::new();
        loop {
            let agora = chrono::Local::now().format("%H:%M").to_string();
            if agora != ultimo {
                ultimo = agora.clone();
                let (r, a) = (rotinas.clone(), agora.clone());
                let devidas = tokio::task::spawn_blocking(move || r.devidas(&a)).await.unwrap_or_default();
                for nome in devidas {
                    let (ex, ops, hora) = (ex.clone(), ops.clone(), agora.clone());
                    tokio::spawn(async move {
                        let r = ex.executar(&nome, "horario").await;
                        tracing::info!(target: "orion.audit", "rotina_horario rotina={nome} status={}", r.status);
                        // ninguém olhando no horário: o resultado vira aviso (app e Telegram, pela matriz de avisos; F12.05)
                        let texto = aviso_de_rotina(&nome, &hora, &r.status, &r.motivo);
                        let marca = format!("rotina:{nome}:{}:{hora}", chrono::Local::now().format("%Y%m%d"));
                        let _ = ops.notify("rotina", &texto, Some(&marca), false);
                    });
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        }
    })
}

/// Gatilho `pasta` das rotinas (F12.06): a cada 15 s confere as pastas vigiadas; quando uma muda e
/// assenta, roda a rotina concedida. Só contagens chegam ao aviso; nome de arquivo não vira argumento
/// (REGRAS.md: automação sua vale pelo arquivo concedido; pânico é corte; não perturbe só segura).
pub(crate) fn vigia_de_pastas(rotinas: Arc<orion_core::rotinas::RotinaStore>, ex: Arc<orion_core::rotinas::Executor>, ops: Arc<orion_store::ops::Operations>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let vigia = Arc::new(orion_core::rotinas::VigiaPastas::new());
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let (v, r, guard) = (vigia.clone(), rotinas.clone(), ex.policy.path_guard.clone());
            let eventos = tokio::task::spawn_blocking(move || v.verificar(&r, &guard, orion_core::util::agora())).await.unwrap_or_default();
            for ev in eventos {
                match ev {
                    orion_core::rotinas::EventoPasta::Problema { nome, pasta, motivo } => {
                        let marca = format!("rotina:{nome}:pasta:problema:{}", chrono::Local::now().format("%Y%m%d%H%M%S"));
                        let texto = format!("Rotina {nome}: não dá para vigiar {} ({motivo})", pasta.display());
                        let _ = ops.notify("rotina", &texto, Some(&marca), false);
                    }
                    orion_core::rotinas::EventoPasta::Rodar { nome, pasta, mudanca } => {
                        let (ex, ops) = (ex.clone(), ops.clone());
                        tokio::spawn(async move {
                            let r = ex.executar(&nome, "pasta").await;
                            tracing::info!(target: "orion.audit", "rotina_pasta rotina={nome} status={}", r.status);
                            let texto = aviso_de_pasta(&nome, &pasta.display().to_string(), &mudanca.texto(), &r.status, &r.motivo);
                            let marca = format!("rotina:{nome}:pasta:{}", chrono::Local::now().format("%Y%m%d%H%M%S"));
                            let _ = ops.notify("rotina", &texto, Some(&marca), false);
                        });
                    }
                }
            }
        }
    })
}

/// F26.04: auditoria contínua das dependências. Espera a abertura assentar, e então a cada hora: com a opção
/// semanal ligada e a base passada de uma semana, baixa a base de novo (nunca no pânico); verifica quando o
/// `Cargo.lock` ou a base mudaram, ou uma vez por dia. Cede a vez enquanto você conversa (F13.04) e não roda
/// no pânico. A verificação em si não usa rede.
pub(crate) fn auditoria_de_dependencias(st: Estado) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(180)).await;
        loop {
            // F25.05: com jogo aberto a auditoria espera, como espera a conversa
            let conversando = st.agent.as_ref().is_some_and(|a| a.conversa.deve_ceder());
            if !st.modos.panico() && !conversando {
                let auto = st.runtime_preferences.lock().deps_auto_update;
                let aud = st.dependencias.clone();
                if auto && aud.base_velha(chrono::Utc::now()) {
                    let a = aud.clone();
                    if let Ok(Err(e)) = tokio::task::spawn_blocking(move || a.atualizar_base()).await {
                        tracing::warn!("base de dependências não atualizada: {e}");
                    }
                }
                if aud.precisa_verificar(orion_core::util::agora()) {
                    if let Ok(Err(e)) = tokio::task::spawn_blocking(move || aud.verificar()).await {
                        tracing::info!("dependências não verificadas: {e}");
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    })
}

/// F23.03: sincroniza o Google Calendar a cada 15 minutos enquanto a conta estiver conectada e a
/// sincronização ligada. Pânico e modo offline cortam (nada sai); sem conta conectada, o laço só dorme.
pub(crate) fn vigia_da_agenda(st: Estado) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let mut ultima = 0.0f64;
        loop {
            let agora = orion_core::util::agora();
            if st.agenda.ativo() && !st.modos.panico() && !orion_ai::rede::offline() && agora - ultima >= orion_core::google_agenda::INTERVALO_SYNC_S as f64 {
                ultima = agora;
                if let Err(e) = st.agenda.sincronizar().await {
                    tracing::info!("Google Calendar não sincronizado: {e}");
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    })
}

/// F21.04: laço dos monitores de páginas. A cada minuto lê os monitores vencidos, um por vez; só com as
/// Ferramentas da web ligadas, fora do pânico e do modo offline. A mudança vira aviso (app e Telegram, pela
/// matriz de avisos). (REGRAS.md: agendamento avisa; não executa ferramenta sozinho.)
pub(crate) fn vigia_de_paginas(st: Estado) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(90)).await;
        loop {
            let pode = st.tool_permissions.lock().web_tools && !st.modos.panico() && !orion_ai::rede::offline();
            if pode {
                for id in st.monitores_web.devidos(st.memory.now()) {
                    if st.modos.panico() {
                        break;
                    }
                    match st.monitores_web.verificar(&id).await {
                        Ok(Some(ev)) => {
                            tracing::info!(target: "orion.audit", "monitor_web id={id} evento");
                            let _ = st.ops.notify("monitor", &ev.texto(), Some(&ev.marca(st.memory.now())), false);
                        }
                        Ok(None) => {}
                        Err(e) => tracing::info!("monitor {id}: {e}"),
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    })
}

/// Texto do aviso de uma rotina que rodou porque a pasta mudou.
pub fn aviso_de_pasta(nome: &str, pasta: &str, mudanca: &str, status: &str, motivo: &str) -> String {
    let base = aviso_de_rotina(nome, "", status, motivo);
    let resto = base.strip_prefix(&format!("Rotina {nome} das : ")).unwrap_or(&base);
    format!("Rotina {nome} ({pasta} mudou: {mudanca}): {resto}")
}

/// Texto do aviso de uma rotina que rodou pelo horário.
pub fn aviso_de_rotina(nome: &str, hora: &str, status: &str, motivo: &str) -> String {
    let estado = match status {
        "concluida" => "concluída",
        "aguardando_aprovacao" => "esperando a sua aprovação",
        "recusada" => "não rodou",
        "nao_concedida" => "sem concessão",
        _ => "falhou",
    };
    let extra = if motivo.is_empty() { String::new() } else { format!(" ({})", motivo.chars().take(120).collect::<String>()) };
    format!("Rotina {nome} das {hora}: {estado}{extra}")
}

#[cfg(test)]
mod aviso_rotina_tests {
    #[test]
    fn aviso_diz_o_estado() {
        assert_eq!(super::aviso_de_rotina("manha", "08:45", "aguardando_aprovacao", ""), "Rotina manha das 08:45: esperando a sua aprovação");
        assert_eq!(super::aviso_de_rotina("m", "07:00", "recusada", "não perturbe"), "Rotina m das 07:00: não rodou (não perturbe)");
    }
}

#[cfg(test)]
mod offline_tests {
    use super::marcar_offline_no_atualizador;

    /// F27.02: o modo offline chega ao atualizador, que é outro processo, pelo `update.json`.
    #[test]
    fn modo_offline_vai_para_o_update_json() {
        let dir = tempfile::tempdir().unwrap();
        marcar_offline_no_atualizador(dir.path(), true); // sem update.json: nada a fazer
        assert!(!dir.path().join("update.json").exists());
        std::fs::write(dir.path().join("update.json"), r#"{"auto_update": true, "feed_url": "https://x"}"#).unwrap();
        marcar_offline_no_atualizador(dir.path(), true);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("update.json")).unwrap()).unwrap();
        assert_eq!((v["offline"].as_bool(), v["auto_update"].as_bool(), v["feed_url"].as_str()), (Some(true), Some(true), Some("https://x")));
        marcar_offline_no_atualizador(dir.path(), false);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("update.json")).unwrap()).unwrap();
        assert_eq!(v["offline"].as_bool(), Some(false));
    }
}
