//! Sandbox de plugins WebAssembly do Orion (F19.03).
//!
//! Um plugin é um *componente* WebAssembly que segue o contrato `wit/orion-plugin.wit`. Ele roda
//! dentro do Wasmtime com isolamento rígido de memória e só alcança o que o host oferece:
//!
//! - **Sem WASI.** O linker só conhece a interface `orion:plugin/host`. Um componente que importe
//!   qualquer outra coisa (por exemplo `wasi:sockets` ou `wasi:filesystem`) é recusado antes de
//!   rodar, com [`SandboxError::ImportDenied`]. Não há rede, relógio, variáveis de ambiente nem
//!   processos. (REGRAS.md: plugin é pacote sem poder próprio)
//! - **Teto de memória.** Cada chamada tem no máximo [`DEFAULT_MEMORY_BYTES`] (64 MB) de memória
//!   linear, somando todas as memórias do plugin; pedir mais termina a chamada com [`SandboxError::MemoryLimit`].
//! - **Combustível.** Cada chamada recebe uma cota de instruções ([`DEFAULT_FUEL`]); laço infinito
//!   termina com [`SandboxError::OutOfFuel`].
//! - **Store nova a cada chamada.** Nada sobrevive entre execuções; um plugin que travou não
//!   contamina a próxima chamada nem o processo do Orion.
//! - **Disco e configuração só por concessão.** `read-file` só lê dentro das pastas em
//!   [`PluginGrants::read_roots`]; `get-config` só devolve chaves em [`PluginGrants::config`]. A
//!   concessão vem do diálogo de permissões, nunca do próprio plugin.
//! - **Log mascarado.** O texto que o plugin registra passa por `mask_tokens` e `mask_pii` antes de
//!   ser guardado. (REGRAS.md: segredos nunca em log, audit ou processo filho)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, ResourceLimiter, Store, Trap};

wasmtime::component::bindgen!({
    path: "wit/orion-plugin.wit",
    world: "plugin",
});

pub use orion::plugin::host::LogLevel;
pub use Metadata as PluginMetadata;

/// A única interface que um plugin pode importar.
pub const HOST_INTERFACE: &str = "orion:plugin/host@0.1.0";
/// Teto de memória linear por chamada, somando as memórias do plugin: 64 MB (Implementação E do roadmap pós-V1).
pub const DEFAULT_MEMORY_BYTES: usize = 64 * 1024 * 1024;
/// Combustível por chamada. Cada unidade é, grosso modo, uma instrução WebAssembly.
pub const DEFAULT_FUEL: u64 = 2_000_000_000;
/// Maior arquivo que `read-file` entrega ao plugin.
pub const MAX_READ_BYTES: u64 = 8 * 1024 * 1024;
/// Maior entrada e maior saída de `run`.
pub const MAX_IO_BYTES: usize = 4 * 1024 * 1024;
/// Linhas de log guardadas por chamada; o resto é descartado.
pub const MAX_LOG_LINES: usize = 200;
/// Tamanho máximo de uma linha de log (em caracteres).
pub const MAX_LOG_CHARS: usize = 2000;
/// Maior binário `.wasm` aceito.
pub const MAX_COMPONENT_BYTES: usize = 32 * 1024 * 1024;

/// Por que um plugin foi recusado ou parou.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SandboxError {
    #[error("sandbox: o binário não é um componente WebAssembly válido ({0})")]
    Invalid(String),
    #[error("sandbox: o plugin pede acesso que o Orion não oferece ({0})")]
    ImportDenied(String),
    #[error("sandbox: o plugin não segue o contrato orion:plugin ({0})")]
    Contract(String),
    #[error("sandbox: o plugin passou do teto de memória de {0} bytes")]
    MemoryLimit(usize),
    #[error("sandbox: o plugin passou do limite de processamento")]
    OutOfFuel,
    #[error("sandbox: o plugin parou com erro ({0})")]
    Trap(String),
    #[error("sandbox: entrada ou saída maior que {0} bytes")]
    TooLarge(usize),
    #[error("{0}")]
    Plugin(String),
}

impl SandboxError {
    /// Código estável, no mesmo formato dos outros erros de plugin (`plugin_grant_invalid`...).
    pub fn code(&self) -> &'static str {
        match self {
            SandboxError::Invalid(_) => "wasm_invalid",
            SandboxError::ImportDenied(_) => "wasm_import_denied",
            SandboxError::Contract(_) => "wasm_contract_mismatch",
            SandboxError::MemoryLimit(_) => "wasm_memory_limit",
            SandboxError::OutOfFuel => "wasm_out_of_fuel",
            SandboxError::Trap(_) => "wasm_trap",
            SandboxError::TooLarge(_) => "wasm_io_too_large",
            SandboxError::Plugin(_) => "wasm_plugin_error",
        }
    }
}

type R<T> = Result<T, SandboxError>;

/// Limites de uma instância. Os valores padrão seguem o roadmap (64 MB por plugin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxLimits {
    pub memory_bytes: usize,
    pub fuel: u64,
    pub table_elements: usize,
    pub instances: usize,
    pub tables: usize,
    pub memories: usize,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        SandboxLimits { memory_bytes: DEFAULT_MEMORY_BYTES, fuel: DEFAULT_FUEL, table_elements: 100_000, instances: 16, tables: 16, memories: 4 }
    }
}

/// O que o Antônio concedeu a um plugin no diálogo de permissões. Vazio por padrão: sem disco e
/// sem configuração. (REGRAS.md: plugin é pacote sem poder próprio)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginGrants {
    /// Pastas que `read-file` pode ler (e as subpastas). Escrita não existe no contrato.
    pub read_roots: Vec<PathBuf>,
    /// Chaves que `get-config` devolve.
    pub config: BTreeMap<String, String>,
    /// Veto por arquivo, além das pastas: o Orion recusa segredo e pasta bloqueada mesmo dentro do que
    /// foi concedido.
    pub guard: ReadGuard,
}

type GuardFn = dyn Fn(&Path) -> Option<String> + Send + Sync;

/// Confere cada arquivo que `read-file` vai abrir, já com o caminho resolvido; `Some(motivo)` recusa.
#[derive(Clone, Default)]
pub struct ReadGuard(Option<Arc<GuardFn>>);

impl ReadGuard {
    pub fn new(f: impl Fn(&Path) -> Option<String> + Send + Sync + 'static) -> Self {
        ReadGuard(Some(Arc::new(f)))
    }

    fn refuses(&self, path: &Path) -> bool {
        self.0.as_ref().is_some_and(|f| f(path).is_some())
    }
}

impl std::fmt::Debug for ReadGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "ReadGuard(ligado)" } else { "ReadGuard(vazio)" })
    }
}

impl PartialEq for ReadGuard {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for ReadGuard {}

/// Uma linha que o plugin registrou, já mascarada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub level: LogLevel,
    pub message: String,
}

/// Resultado de uma execução bem-sucedida do sandbox (o plugin pode ter devolvido erro próprio).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub result: Result<String, String>,
    pub logs: Vec<LogLine>,
    /// Combustível gasto na chamada.
    pub fuel_used: u64,
}

/// Limitador de recursos que lembra se recusou memória, para o erro dizer o motivo certo.
struct Limiter {
    limits: SandboxLimits,
    memory_denied: bool,
    /// Memória linear de todas as instâncias da chamada, somada.
    memory_used: usize,
    /// Elementos de todas as tabelas da chamada, somados.
    table_used: usize,
}

impl ResourceLimiter for Limiter {
    fn memory_growing(&mut self, current: usize, desired: usize, _maximum: Option<usize>) -> wasmtime::Result<bool> {
        let total = self.memory_used.saturating_add(desired.saturating_sub(current));
        if total > self.limits.memory_bytes {
            self.memory_denied = true;
            return Err(wasmtime::Error::msg("orion-wasm: teto de memória"));
        }
        self.memory_used = total;
        Ok(true)
    }

    fn table_growing(&mut self, current: usize, desired: usize, _maximum: Option<usize>) -> wasmtime::Result<bool> {
        let total = self.table_used.saturating_add(desired.saturating_sub(current));
        if total > self.limits.table_elements {
            return Ok(false);
        }
        self.table_used = total;
        Ok(true)
    }

    fn instances(&self) -> usize {
        self.limits.instances
    }

    fn tables(&self) -> usize {
        self.limits.tables
    }

    fn memories(&self) -> usize {
        self.limits.memories
    }
}

/// Estado do host dentro de uma Store (uma por chamada).
struct HostState {
    limiter: Limiter,
    grants: Arc<PluginGrants>,
    logs: Vec<LogLine>,
    plugin: String,
}

impl orion::plugin::host::Host for HostState {
    fn get_config(&mut self, key: String) -> Option<String> {
        self.grants.config.get(&key).cloned()
    }

    fn log_masked(&mut self, level: LogLevel, message: String) {
        if self.logs.len() >= MAX_LOG_LINES {
            return;
        }
        let curta: String = message.chars().take(MAX_LOG_CHARS).collect();
        let limpa = orion_policy::mask_pii(&orion_policy::audit::mask_tokens(&curta));
        tracing::debug!(plugin = %self.plugin, nivel = ?level, "{limpa}");
        self.logs.push(LogLine { level, message: limpa });
    }

    fn read_file(&mut self, path: String) -> Result<Vec<u8>, String> {
        read_granted(&self.grants, &path)
    }
}

/// Lê `path` só se ele cair dentro de uma das pastas concedidas. O caminho é resolvido antes
/// (symlink e `..` não saem da pasta).
fn read_granted(grants: &PluginGrants, path: &str) -> Result<Vec<u8>, String> {
    let roots = &grants.read_roots;
    if roots.is_empty() {
        return Err("sandbox: acesso ao disco não concedido".into());
    }
    if path.is_empty() || path.contains('\0') {
        return Err("sandbox: caminho inválido".into());
    }
    // confere o texto do caminho antes de tocar no disco: no Windows, só resolver `\\servidor\pasta` já abre
    // uma conexão de rede com a identidade do usuário
    if !roots.iter().any(|r| names_inside(Path::new(path), r)) {
        return Err("sandbox: arquivo fora das pastas concedidas".into());
    }
    let alvo = std::fs::canonicalize(Path::new(path)).map_err(|_| "sandbox: arquivo fora das pastas concedidas".to_string())?;
    let dentro = roots.iter().filter_map(|r| std::fs::canonicalize(r).ok()).any(|r| alvo.starts_with(&r));
    if !dentro {
        return Err("sandbox: arquivo fora das pastas concedidas".into());
    }
    if grants.guard.refuses(&alvo) {
        return Err("sandbox: arquivo protegido pelo Orion".into());
    }
    let meta = std::fs::metadata(&alvo).map_err(|_| "sandbox: arquivo indisponível".to_string())?;
    if !meta.is_file() {
        return Err("sandbox: não é um arquivo".into());
    }
    if meta.len() > MAX_READ_BYTES {
        return Err(format!("sandbox: arquivo maior que {MAX_READ_BYTES} bytes"));
    }
    std::fs::read(&alvo).map_err(|_| "sandbox: arquivo indisponível".to_string())
}

/// O caminho, como foi escrito, começa pela pasta `root`. Não toca no disco e não resolve `..` nem symlink:
/// é só a primeira peneira de [`read_granted`].
fn names_inside(path: &Path, root: &Path) -> bool {
    fn plain(p: &Path) -> PathBuf {
        let text = p.to_string_lossy();
        if !cfg!(windows) {
            return p.to_path_buf();
        }
        // `\\?\C:\…` é o mesmo que `C:\…`; `\\?\UNC\…` é rede e fica como está
        let text = text.strip_prefix(r"\\?\").filter(|t| !t.to_ascii_uppercase().starts_with("UNC")).unwrap_or(&text);
        PathBuf::from(text.to_lowercase())
    }
    path.is_absolute() && plain(path).starts_with(plain(root))
}

/// Motor compartilhado: compila e instancia plugins. Barato de clonar.
#[derive(Clone)]
pub struct PluginSandbox {
    engine: Engine,
    linker: Arc<Linker<HostState>>,
    limits: SandboxLimits,
}

impl PluginSandbox {
    pub fn new() -> R<Self> {
        Self::with_limits(SandboxLimits::default())
    }

    pub fn with_limits(limits: SandboxLimits) -> R<Self> {
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);
        config.max_wasm_stack(1024 * 1024);
        let engine = Engine::new(&config).map_err(|e| SandboxError::Invalid(e.to_string()))?;
        let mut linker = Linker::new(&engine);
        // Só a interface do Orion entra no linker. Nada de wasmtime-wasi.
        orion::plugin::host::add_to_linker::<HostState, wasmtime::component::HasSelf<HostState>>(&mut linker, |s| s)
            .map_err(|e| SandboxError::Invalid(e.to_string()))?;
        Ok(PluginSandbox { engine, linker: Arc::new(linker), limits })
    }

    pub fn limits(&self) -> SandboxLimits {
        self.limits
    }

    /// Compila e confere o componente: só importa `orion:plugin/host` e exporta `describe` e `run`.
    /// Não executa nada do plugin.
    pub fn load(&self, id: &str, bytes: &[u8], grants: PluginGrants) -> R<LoadedPlugin> {
        if bytes.len() > MAX_COMPONENT_BYTES {
            return Err(SandboxError::TooLarge(MAX_COMPONENT_BYTES));
        }
        let component = Component::new(&self.engine, bytes).map_err(|e| SandboxError::Invalid(primeira_linha(&e)))?;
        let tipo = component.component_type();
        for (nome, _) in tipo.imports(&self.engine) {
            if nome != HOST_INTERFACE {
                return Err(SandboxError::ImportDenied(nome.to_string()));
            }
        }
        let pre = self.linker.instantiate_pre(&component).map_err(|e| SandboxError::Contract(primeira_linha(&e)))?;
        let pre = PluginPre::new(pre).map_err(|e| SandboxError::Contract(primeira_linha(&e)))?;
        Ok(LoadedPlugin { id: id.to_string(), pre, grants: Arc::new(grants), limits: self.limits, engine: self.engine.clone() })
    }

    /// Confere um binário na instalação: carrega sem concessões e pede os metadados.
    pub fn validate(&self, bytes: &[u8]) -> R<PluginMetadata> {
        self.load("validacao", bytes, PluginGrants::default())?.describe()
    }
}

/// Plugin compilado e conferido, pronto para rodar. Cada chamada usa uma Store nova.
pub struct LoadedPlugin {
    id: String,
    pre: PluginPre<HostState>,
    grants: Arc<PluginGrants>,
    limits: SandboxLimits,
    engine: Engine,
}

impl LoadedPlugin {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn grants(&self) -> &PluginGrants {
        &self.grants
    }

    fn store(&self) -> R<Store<HostState>> {
        let estado = HostState {
            limiter: Limiter { limits: self.limits, memory_denied: false, memory_used: 0, table_used: 0 },
            grants: self.grants.clone(),
            logs: vec![],
            plugin: self.id.clone(),
        };
        let mut store = Store::new(&self.engine, estado);
        store.limiter(|s| &mut s.limiter);
        store.set_fuel(self.limits.fuel).map_err(|e| SandboxError::Trap(primeira_linha(&e)))?;
        Ok(store)
    }

    fn instantiate(&self, store: &mut Store<HostState>) -> R<Plugin> {
        self.pre.instantiate(&mut *store).map_err(|e| classificar(store, e, self.limits))
    }

    /// Nome, versão e descrição que o plugin declara (roadmap: informar_metadados).
    pub fn describe(&self) -> R<PluginMetadata> {
        let mut store = self.store()?;
        let plugin = self.instantiate(&mut store)?;
        let meta = plugin.call_describe(&mut store).map_err(|e| classificar(&store, e, self.limits))?;
        if meta.name.len() > 256 || meta.version.len() > 64 || meta.description.len() > 4096 {
            return Err(SandboxError::Contract("metadados longos demais".into()));
        }
        Ok(meta)
    }

    /// Executa o plugin (roadmap: executar). Erro do sandbox vira `Err`; erro que o próprio plugin
    /// devolveu fica em `RunOutput::result`.
    pub fn run(&self, input: &str) -> R<RunOutput> {
        if input.len() > MAX_IO_BYTES {
            return Err(SandboxError::TooLarge(MAX_IO_BYTES));
        }
        let mut store = self.store()?;
        let plugin = self.instantiate(&mut store)?;
        let result = plugin.call_run(&mut store, input).map_err(|e| classificar(&store, e, self.limits))?;
        let tamanho = match &result {
            Ok(s) | Err(s) => s.len(),
        };
        if tamanho > MAX_IO_BYTES {
            return Err(SandboxError::TooLarge(MAX_IO_BYTES));
        }
        let fuel_used = self.limits.fuel.saturating_sub(store.get_fuel().unwrap_or(0));
        let logs = std::mem::take(&mut store.data_mut().logs);
        Ok(RunOutput { result, logs, fuel_used })
    }
}

fn primeira_linha(e: &wasmtime::Error) -> String {
    let texto = format!("{e:#}");
    texto.lines().next().unwrap_or("").chars().take(300).collect()
}

/// Traduz o erro do Wasmtime para o motivo que a pessoa entende.
fn classificar(store: &Store<HostState>, e: wasmtime::Error, limits: SandboxLimits) -> SandboxError {
    if store.data().limiter.memory_denied {
        return SandboxError::MemoryLimit(limits.memory_bytes);
    }
    if let Some(trap) = e.downcast_ref::<Trap>() {
        if *trap == Trap::OutOfFuel {
            return SandboxError::OutOfFuel;
        }
    }
    SandboxError::Trap(primeira_linha(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leitura_sem_concessao_e_negada() {
        let err = read_granted(&PluginGrants::default(), "/etc/hosts").unwrap_err();
        assert!(err.starts_with("sandbox:"));
    }

    #[test]
    fn leitura_fora_da_pasta_e_negada_mesmo_com_dot_dot() {
        let dir = tempfile::tempdir().unwrap();
        let dentro = dir.path().join("dentro");
        std::fs::create_dir(&dentro).unwrap();
        std::fs::write(dir.path().join("fora.txt"), b"segredo").unwrap();
        std::fs::write(dentro.join("ok.txt"), b"ok").unwrap();
        let roots = PluginGrants { read_roots: vec![dentro.clone()], ..Default::default() };
        assert_eq!(read_granted(&roots, dentro.join("ok.txt").to_str().unwrap()).unwrap(), b"ok");
        let escapando = dentro.join("..").join("fora.txt");
        assert!(read_granted(&roots, escapando.to_str().unwrap()).unwrap_err().starts_with("sandbox:"));
        assert!(read_granted(&roots, dentro.to_str().unwrap()).unwrap_err().starts_with("sandbox:"));
        let guard = ReadGuard::new(|p| p.ends_with("ok.txt").then(|| "segredo".to_string()));
        let com_veto = PluginGrants { guard, ..roots };
        assert_eq!(read_granted(&com_veto, dentro.join("ok.txt").to_str().unwrap()).unwrap_err(), "sandbox: arquivo protegido pelo Orion");
    }

    #[test]
    fn caminho_de_fora_e_recusado_sem_tocar_no_disco() {
        let root = Path::new(if cfg!(windows) { r"C:\Notas" } else { "/notas" });
        assert!(names_inside(&root.join("a").join("b.md"), root));
        assert!(!names_inside(Path::new("a.md"), root), "relativo depende da pasta do processo");
        // no Windows, abrir um destes já fala com a rede ou com um dispositivo
        for p in [r"\\servidor\pasta\a.md", "//servidor/pasta/a.md", r"\\?\UNC\servidor\pasta\a.md", r"\\.\pipe\x"] {
            assert!(!names_inside(Path::new(p), root), "{p}");
        }
        #[cfg(windows)]
        {
            assert!(names_inside(Path::new(r"c:\notas\a.md"), root), "o Windows não diferencia maiúsculas");
            assert!(names_inside(Path::new(r"\\?\C:\Notas\a.md"), root));
        }
    }

    #[cfg(unix)]
    #[test]
    fn atalho_de_fora_que_aponta_para_dentro_nao_e_seguido() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("dentro");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("ok.txt"), b"ok").unwrap();
        std::os::unix::fs::symlink(&root, dir.path().join("atalho")).unwrap();
        let grants = PluginGrants { read_roots: vec![root], ..Default::default() };
        // só daria certo se o caminho fosse resolvido antes da conferência
        assert!(read_granted(&grants, dir.path().join("atalho/ok.txt").to_str().unwrap()).is_err());
    }

    #[test]
    fn codigos_sao_estaveis() {
        assert_eq!(SandboxError::OutOfFuel.code(), "wasm_out_of_fuel");
        assert_eq!(SandboxError::ImportDenied("x".into()).code(), "wasm_import_denied");
        assert_eq!(SandboxError::MemoryLimit(1).code(), "wasm_memory_limit");
    }
}
