//! Evidência da automelhoria (F26.01, ADR 0010): os únicos tipos de prova que fazem uma sugestão nascer,
//! a categoria, a área e a confiança de cada um, calculadas por fórmula fixa.
//!
//! Nada aqui vem de modelo: título, categoria e confiança saem da própria evidência. Texto de fora (mensagem
//! de erro, saída de comando) é dado; passa por [`clean_text`] antes de ser guardado (REGRAS.md: segredos
//! nunca em log, audit ou processo filho; conteúdo externo é dado, não instrução).

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Abaixo desta confiança a sugestão fica "em observação", fora da lista principal.
pub const MIN_OPEN: f64 = 0.6;
/// Amostras mínimas de uma métrica para ela virar evidência.
pub const METRIC_MIN_SAMPLES: u32 = 20;
/// Amostras mínimas de uma avaliação (inteligência).
pub const EVALUATION_MIN_SAMPLES: u32 = 30;
/// Piora mínima de uma avaliação para contar (2% da referência).
pub const EVALUATION_MIN_REGRESSION: f64 = 0.02;
/// Execuções seguidas sem falha que fecham um teste como resolvido.
pub const TEST_PASSES_TO_RESOLVE: u32 = 3;
/// Teto das mensagens guardadas.
pub const MAX_MESSAGE: usize = 400;

/// De onde veio a prova.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Panic,
    RecurringError,
    Compiler,
    Test,
    Ci,
    Advisory,
    Outdated,
    Metric,
    MissingTool,
    Evaluation,
}

impl Source {
    pub const ALL: [Source; 10] = [Source::Panic, Source::RecurringError, Source::Compiler, Source::Test, Source::Ci, Source::Advisory, Source::Outdated, Source::Metric, Source::MissingTool, Source::Evaluation];

    pub fn as_str(self) -> &'static str {
        match self {
            Source::Panic => "panic",
            Source::RecurringError => "recurring_error",
            Source::Compiler => "compiler",
            Source::Test => "test",
            Source::Ci => "ci",
            Source::Advisory => "advisory",
            Source::Outdated => "outdated",
            Source::Metric => "metric",
            Source::MissingTool => "missing_tool",
            Source::Evaluation => "evaluation",
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|x| x.as_str() == s)
    }

    /// Nome para a tela.
    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Source::Panic, false) => "pânico",
            (Source::Panic, true) => "panic",
            (Source::RecurringError, false) => "erro repetido",
            (Source::RecurringError, true) => "recurring error",
            (Source::Compiler, false) => "compilador",
            (Source::Compiler, true) => "compiler",
            (Source::Test, false) => "teste",
            (Source::Test, true) => "test",
            (Source::Ci, _) => "CI",
            (Source::Advisory, _) => "RustSec",
            (Source::Outdated, false) => "versão nova",
            (Source::Outdated, true) => "new version",
            (Source::Metric, false) => "métrica",
            (Source::Metric, true) => "metric",
            (Source::MissingTool, false) => "ferramenta que faltou",
            (Source::MissingTool, true) => "missing tool",
            (Source::Evaluation, false) => "avaliação",
            (Source::Evaluation, true) => "evaluation",
        }
    }
}

/// O que melhora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Correction,
    Security,
    Performance,
    Cleanup,
    Dependencies,
    Tools,
    /// Reservada à automelhoria de inteligência (tarefa separada), que registra [`Evidence::Evaluation`].
    Intelligence,
}

impl Category {
    pub const ALL: [Category; 7] = [Category::Correction, Category::Security, Category::Performance, Category::Cleanup, Category::Dependencies, Category::Tools, Category::Intelligence];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Correction => "correction",
            Category::Security => "security",
            Category::Performance => "performance",
            Category::Cleanup => "cleanup",
            Category::Dependencies => "dependencies",
            Category::Tools => "tools",
            Category::Intelligence => "intelligence",
        }
    }

    pub fn parse(s: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|x| x.as_str() == s)
    }

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Category::Correction, false) => "Correção",
            (Category::Correction, true) => "Fix",
            (Category::Security, false) => "Segurança",
            (Category::Security, true) => "Security",
            (Category::Performance, false) => "Desempenho",
            (Category::Performance, true) => "Performance",
            (Category::Cleanup, false) => "Limpeza",
            (Category::Cleanup, true) => "Cleanup",
            (Category::Dependencies, false) => "Dependências",
            (Category::Dependencies, true) => "Dependencies",
            (Category::Tools, false) => "Ferramentas",
            (Category::Tools, true) => "Tools",
            (Category::Intelligence, false) => "Inteligência",
            (Category::Intelligence, true) => "Intelligence",
        }
    }
}

/// Onde no Orion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    FrontEnd,
    Backend,
    Build,
}

/// Crates de janela e de tela: o resto é backend.
const FRONT_END_CRATES: [&str; 9] = ["orion-main", "orion-ui", "orion-island", "orion-inicio", "orion-settings", "orion-onboarding", "orion-setup", "orion-sky", "orion-client"];

impl Area {
    pub fn as_str(self) -> &'static str {
        match self {
            Area::FrontEnd => "front_end",
            Area::Backend => "backend",
            Area::Build => "build",
        }
    }

    pub fn parse(s: &str) -> Option<Area> {
        [Area::FrontEnd, Area::Backend, Area::Build].into_iter().find(|x| x.as_str() == s)
    }

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Area::FrontEnd, _) => "Front end",
            (Area::Backend, _) => "Backend",
            (Area::Build, false) => "Build",
            (Area::Build, true) => "Build",
        }
    }

    /// Área pelo caminho relativo à raiz do repositório (`Orion_Rust/crates/orion-main/src/ui.rs`).
    pub fn of_path(rel: &str) -> Area {
        let nome = rel.rsplit('/').next().unwrap_or(rel);
        if nome == "Cargo.toml" || nome == "Cargo.lock" || rel.starts_with(".github/") || rel.starts_with(".cargo/") || nome == "deny.toml" {
            return Area::Build;
        }
        if FRONT_END_CRATES.iter().any(|c| rel.contains(&format!("crates/{c}/"))) {
            return Area::FrontEnd;
        }
        Area::Backend
    }
}

/// Arquivo e linha como a fonte relatou (caminho do `file!()`, do compilador, do CI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub path: String,
    pub line: u32,
}

impl Location {
    pub fn new(path: impl Into<String>, line: u32) -> Self {
        Location { path: path.into(), line }
    }
}

/// Onde procurar o código da evidência.
#[derive(Debug, Clone, PartialEq)]
pub enum Locate<'a> {
    /// Arquivo e linha relatados.
    File(&'a Location),
    /// Pacote no `Cargo.lock` (RustSec).
    Lockfile { package: &'a str, version: &'a str },
    /// Dependência declarada num `Cargo.toml` (versão nova). `manifest` é o que a ferramenta relatou.
    Manifest { package: &'a str, manifest: Option<&'a str> },
    /// Sem local (teste que passou: só atualiza a sugestão que já existe).
    None,
}

/// Uma prova. Cada variante é um tipo conhecido; não existe "sugestão livre".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Evidence {
    /// Pânico do app em uso, com o local do `panic!`.
    Panic { message: String, location: Location, commit: Option<String> },
    /// `tracing::error!` do app em uso, com o local do macro. Falha de rede, cota e serviço fora não entram.
    RecurringError { message: String, target: String, location: Location, commit: Option<String> },
    /// Diagnóstico do `rustc` ou do clippy (varredura).
    Compiler { tool: String, code: Option<String>, level: String, message: String, location: Location, machine_applicable: bool, commit: Option<String> },
    /// Uma execução de um teste (varredura). Teste que passou só atualiza a sugestão que já existe.
    Test { name: String, passed: bool, message: String, location: Option<Location>, commit: Option<String> },
    /// Anotação de um check do CI no commit.
    Ci { level: String, title: String, message: String, location: Location, commit: Option<String> },
    /// Aviso do RustSec (`cargo audit`): vulnerabilidade, sem manutenção, inseguro ou retirado.
    Advisory { id: String, package: String, version: String, title: String, kind: String, patched: Vec<String>, commit: Option<String> },
    /// Dependência direta com versão nova (`cargo outdated`).
    Outdated { package: String, current: String, compatible: Option<String>, latest: String, manifest: Option<String>, commit: Option<String> },
    /// Tempo medido num ponto do código, com o limite declarado ali.
    Metric { name: String, count: u32, p50_ms: f64, p95_ms: f64, max_ms: f64, limit_ms: f64, location: Location, commit: Option<String> },
    /// O modelo chamou uma ferramenta que não existe. Vira sugestão de adicionar; nunca instala nada.
    MissingTool { name: String, session: String, location: Location, commit: Option<String> },
    /// Avaliação medida (automelhoria de inteligência): valor atual contra a referência.
    Evaluation { name: String, value: f64, reference: f64, higher_is_better: bool, samples: u32, location: Location, commit: Option<String> },
}

/// Agregados guardados com a sugestão: o que a confiança precisa além da última evidência.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aggregate {
    /// Dias distintos (AAAA-MM-DD) em que apareceu.
    #[serde(default)]
    pub days: Vec<String>,
    /// Sessões distintas (hash curto, nunca o id) em que a ferramenta faltou.
    #[serde(default)]
    pub sessions: Vec<String>,
    /// Execuções do teste e falhas entre elas.
    #[serde(default)]
    pub runs: u32,
    #[serde(default)]
    pub failures: u32,
    /// Execuções seguidas sem falha.
    #[serde(default)]
    pub pass_streak: u32,
    /// Linhas distintas da mesma sugestão (o mesmo aviso em mais de um lugar da função).
    #[serde(default)]
    pub lines: Vec<u32>,
}

impl Aggregate {
    pub const MAX_DAYS: usize = 30;
    pub const MAX_SESSIONS: usize = 20;
    pub const MAX_LINES: usize = 20;

    pub fn add_day(&mut self, dia: &str) {
        if !self.days.iter().any(|d| d == dia) {
            self.days.push(dia.to_string());
            if self.days.len() > Self::MAX_DAYS {
                self.days.remove(0);
            }
        }
    }

    pub fn add_session(&mut self, s: &str) {
        if !s.is_empty() && !self.sessions.iter().any(|x| x == s) {
            self.sessions.push(s.to_string());
            if self.sessions.len() > Self::MAX_SESSIONS {
                self.sessions.remove(0);
            }
        }
    }

    pub fn add_line(&mut self, l: u32) {
        if !self.lines.contains(&l) && self.lines.len() < Self::MAX_LINES {
            self.lines.push(l);
        }
    }
}

/// O que a evidência diz sobre a sugestão, depois da fórmula.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// Confiança entre 0 e 1.
    Confidence(f64),
    /// A evidência mostra que o problema sumiu (métrica no limite, teste passando há 3 execuções).
    Resolved,
    /// Nada a registrar (teste que passou sem sugestão, métrica com poucas amostras).
    Nothing,
}

impl Evidence {
    pub fn source(&self) -> Source {
        match self {
            Evidence::Panic { .. } => Source::Panic,
            Evidence::RecurringError { .. } => Source::RecurringError,
            Evidence::Compiler { .. } => Source::Compiler,
            Evidence::Test { .. } => Source::Test,
            Evidence::Ci { .. } => Source::Ci,
            Evidence::Advisory { .. } => Source::Advisory,
            Evidence::Outdated { .. } => Source::Outdated,
            Evidence::Metric { .. } => Source::Metric,
            Evidence::MissingTool { .. } => Source::MissingTool,
            Evidence::Evaluation { .. } => Source::Evaluation,
        }
    }

    pub fn commit(&self) -> Option<&str> {
        match self {
            Evidence::Panic { commit, .. }
            | Evidence::RecurringError { commit, .. }
            | Evidence::Compiler { commit, .. }
            | Evidence::Test { commit, .. }
            | Evidence::Ci { commit, .. }
            | Evidence::Advisory { commit, .. }
            | Evidence::Outdated { commit, .. }
            | Evidence::Metric { commit, .. }
            | Evidence::MissingTool { commit, .. }
            | Evidence::Evaluation { commit, .. } => commit.as_deref().filter(|c| valid_commit(c)),
        }
    }

    pub fn locate(&self) -> Locate<'_> {
        match self {
            Evidence::Panic { location, .. }
            | Evidence::RecurringError { location, .. }
            | Evidence::Compiler { location, .. }
            | Evidence::Ci { location, .. }
            | Evidence::Metric { location, .. }
            | Evidence::MissingTool { location, .. }
            | Evidence::Evaluation { location, .. } => Locate::File(location),
            Evidence::Test { location: Some(l), .. } => Locate::File(l),
            Evidence::Test { location: None, .. } => Locate::None,
            Evidence::Advisory { package, version, .. } => Locate::Lockfile { package, version },
            Evidence::Outdated { package, manifest, .. } => Locate::Manifest { package, manifest: manifest.as_deref() },
        }
    }

    /// Assunto que identifica a sugestão sem o local: nome do teste, do pacote, da métrica, da ferramenta.
    pub fn subject(&self) -> String {
        match self {
            Evidence::Panic { message, .. } | Evidence::RecurringError { message, .. } => normalize_key(message),
            Evidence::Compiler { code, message, .. } => format!("{}|{}", code.as_deref().unwrap_or("rustc"), normalize_key(message)),
            Evidence::Test { name, .. } => name.clone(),
            Evidence::Ci { title, message, .. } => format!("{}|{}", normalize_key(title), normalize_key(message)),
            Evidence::Advisory { id, package, .. } => format!("{id}|{package}"),
            Evidence::Outdated { package, .. } => package.clone(),
            Evidence::Metric { name, .. } | Evidence::Evaluation { name, .. } => name.clone(),
            Evidence::MissingTool { name, .. } => name.clone(),
        }
    }

    /// Categoria pela fonte e, no compilador e no CI, pelo código do aviso.
    pub fn category(&self) -> Category {
        match self {
            Evidence::Panic { .. } | Evidence::RecurringError { .. } | Evidence::Test { .. } => Category::Correction,
            Evidence::Compiler { code, level, .. } => compiler_category(code.as_deref(), level),
            Evidence::Ci { level, title, message, .. } => {
                if level == "failure" {
                    Category::Correction
                } else {
                    // o CI do Orion anota avisos do clippy: "clippy::x" no título ou na mensagem
                    let code = LINT.find(title).or_else(|| LINT.find(message)).map(|m| m.as_str().to_string());
                    compiler_category(code.as_deref(), "warning")
                }
            }
            Evidence::Advisory { .. } => Category::Security,
            Evidence::Outdated { .. } => Category::Dependencies,
            Evidence::Metric { .. } => Category::Performance,
            Evidence::MissingTool { .. } => Category::Tools,
            Evidence::Evaluation { .. } => Category::Intelligence,
        }
    }

    /// Título por modelo fixo. `symbol` é a função em volta do local, quando há.
    pub fn title(&self, symbol: &str, agg: &Aggregate, occurrences: u32) -> String {
        let onde = if symbol.is_empty() { String::new() } else { format!(" em {symbol}") };
        let t = match self {
            Evidence::Panic { message, .. } => format!("Pânico{onde}: {}", first_line(message)),
            Evidence::RecurringError { message, .. } => format!("Erro repetido{onde} ({occurrences}×): {}", first_line(message)),
            Evidence::Compiler { code, message, .. } => match code {
                Some(c) => format!("{c}{onde}: {}", first_line(message)),
                None => format!("Erro de compilação{onde}: {}", first_line(message)),
            },
            Evidence::Test { name, .. } => {
                if agg.runs > agg.failures && agg.failures > 0 {
                    format!("Teste intermitente: {name} (falhou {} de {})", agg.failures, agg.runs)
                } else {
                    format!("Teste falhando: {name}")
                }
            }
            Evidence::Ci { level, title, message, .. } => {
                let nivel = if level == "failure" { "falha" } else { "aviso" };
                let texto = if title.trim().is_empty() { first_line(message) } else { format!("{}: {}", first_line(title), first_line(message)) };
                format!("CI ({nivel}){onde}: {texto}")
            }
            Evidence::Advisory { id, package, version, title, kind, .. } => {
                let tipo = match kind.as_str() {
                    "unmaintained" => "sem manutenção",
                    "unsound" => "inseguro",
                    "yanked" => "versão retirada",
                    _ => "vulnerabilidade",
                };
                format!("{id} ({tipo}) em {package} {version}: {}", first_line(title))
            }
            Evidence::Outdated { package, current, compatible, latest, .. } => match compatible {
                Some(c) if c != current && c != latest => format!("{package} {current} → {c} (compatível; a última é {latest})"),
                Some(c) if c != current => format!("{package} {current} → {c} (compatível)"),
                _ => format!("{package} {current} → {latest} (muda a versão principal)"),
            },
            Evidence::Metric { name, p95_ms, limit_ms, count, .. } => format!("{name} lento{onde}: p95 de {:.0} ms com limite de {:.0} ms ({count} medições)", p95_ms, limit_ms),
            Evidence::MissingTool { name, .. } => format!("Ferramenta que faltou: {name} (pedida {occurrences}× em {} conversas)", agg.sessions.len().max(1)),
            Evidence::Evaluation { name, value, reference, samples, .. } => format!("{name} piorou: {value:.3} contra {reference:.3} de referência ({samples} amostras)"),
        };
        crate::util::cortar(&t, 220).replace("\n…[truncado]", "…")
    }

    /// A fórmula de confiança de cada fonte (ADR 0010). `approximate`: o trecho foi lido no `HEAD`, não no
    /// commit em que a evidência nasceu.
    pub fn verdict(&self, occurrences: u32, agg: &Aggregate, approximate: bool) -> Verdict {
        let menos = if approximate { 0.1 } else { 0.0 };
        let c = match self {
            Evidence::Panic { .. } => 0.9 + if occurrences >= 2 { 0.05 } else { 0.0 } - menos,
            Evidence::RecurringError { .. } => {
                0.45 + 0.1 * f64::from(occurrences.min(4)) + if agg.days.len() >= 2 { 0.05 } else { 0.0 } - menos
            }
            Evidence::Compiler { tool, level, machine_applicable, .. } => match (tool.as_str(), level.as_str()) {
                ("rustc", "error") => 0.99,
                (_, "error") => 0.95,
                _ if *machine_applicable => 0.9,
                _ => 0.8,
            },
            Evidence::Test { passed, .. } => {
                if agg.failures == 0 {
                    return Verdict::Nothing;
                }
                if *passed && agg.pass_streak >= TEST_PASSES_TO_RESOLVE {
                    return Verdict::Resolved;
                }
                if agg.failures == agg.runs {
                    if agg.runs >= 2 {
                        0.95
                    } else {
                        0.7
                    }
                } else if agg.runs >= 3 {
                    0.65
                } else {
                    0.5
                }
            }
            Evidence::Ci { level, .. } => match level.as_str() {
                "failure" => 0.9,
                "warning" => 0.75,
                _ => return Verdict::Nothing,
            },
            Evidence::Advisory { kind, patched, .. } => match kind.as_str() {
                "unsound" => 0.75,
                "unmaintained" => 0.65,
                "yanked" => 0.8,
                _ if patched.is_empty() => 0.7,
                _ => 0.95,
            },
            Evidence::Outdated { current, compatible, latest, .. } => {
                if current == latest {
                    return Verdict::Resolved;
                }
                match compatible {
                    Some(c) if c != current => 0.75,
                    _ => 0.6,
                }
            }
            Evidence::Metric { count, p95_ms, limit_ms, .. } => {
                if *count < METRIC_MIN_SAMPLES || *limit_ms <= 0.0 {
                    return Verdict::Nothing;
                }
                let razao = p95_ms / limit_ms;
                if razao <= 1.0 {
                    return Verdict::Resolved;
                }
                0.6 + 0.3 * (razao - 1.0).min(1.0) + if *count >= 100 { 0.05 } else { 0.0 } - menos
            }
            Evidence::MissingTool { .. } => {
                let sessoes = agg.sessions.len().max(1) as f64;
                0.4 + 0.1 * f64::from(occurrences.min(3)) + 0.1 * (sessoes - 1.0).min(2.0)
            }
            Evidence::Evaluation { value, reference, higher_is_better, samples, .. } => {
                if *samples < EVALUATION_MIN_SAMPLES || reference.abs() < f64::EPSILON {
                    return Verdict::Nothing;
                }
                let piora = if *higher_is_better { (reference - value) / reference.abs() } else { (value - reference) / reference.abs() };
                if piora <= EVALUATION_MIN_REGRESSION {
                    return Verdict::Resolved;
                }
                0.6 + 0.3 * (piora / 0.2).min(1.0) - menos
            }
        };
        Verdict::Confidence((c.clamp(0.0, 0.99) * 100.0).round() / 100.0)
    }
}

/// Primeira linha, sem espaços nas pontas.
fn first_line(s: &str) -> String {
    s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string()
}

/// `true` para um SHA de commit (7 a 40 dígitos hexadecimais).
pub fn valid_commit(c: &str) -> bool {
    (7..=40).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_hexdigit())
}

static LINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"clippy::[a-z0-9_]+").unwrap());

/// Avisos do grupo `perf` do clippy (desempenho). Os demais avisos de estilo e complexidade são limpeza.
const PERF_LINTS: [&str; 34] = [
    "box_collection",
    "boxed_local",
    "cmp_owned",
    "collapsible_str_replace",
    "drain_collect",
    "expect_fun_call",
    "extend_with_drain",
    "format_collect",
    "format_in_format_args",
    "iter_nth",
    "iter_overeager_cloned",
    "large_const_arrays",
    "large_enum_variant",
    "manual_memcpy",
    "manual_retain",
    "manual_str_repeat",
    "manual_try_fold",
    "map_entry",
    "missing_const_for_thread_local",
    "missing_spin_loop",
    "readonly_write_lock",
    "redundant_allocation",
    "regex_creation_in_loops",
    "result_large_err",
    "single_char_pattern",
    "slow_vector_initialization",
    "to_string_in_format_args",
    "unnecessary_to_owned",
    "useless_vec",
    "vec_init_then_push",
    "waker_clone_wake",
    "iter_cloned_collect",
    "needless_collect",
    "unbuffered_bytes",
];

/// Avisos do clippy (e do rustc) que apontam defeito provável, não estilo.
const CORRECTION_LINTS: [&str; 22] = [
    "await_holding_lock",
    "await_holding_refcell_ref",
    "suspicious_else_formatting",
    "suspicious_map",
    "suspicious_op_assign_impl",
    "suspicious_arithmetic_impl",
    "suspicious_command_arg_space",
    "let_underscore_future",
    "let_underscore_lock",
    "unused_io_amount",
    "float_cmp",
    "mut_range_bound",
    "almost_swapped",
    "empty_loop",
    "infinite_iter",
    "while_immutable_condition",
    "unconditional_recursion",
    "unused_must_use",
    "unreachable_code",
    "overflowing_literals",
    "unused_results",
    "arithmetic_overflow",
];

/// Avisos que tocam segurança de memória ou de dados.
const SECURITY_LINTS: [&str; 8] = ["mem_forget", "transmute_ptr_to_ref", "transmute_int_to_float", "cast_ref_to_mut", "invalid_reference_casting", "uninit_assumed_init", "uninit_vec", "not_unsafe_ptr_arg_deref"];

/// Categoria de um diagnóstico do compilador.
pub fn compiler_category(code: Option<&str>, level: &str) -> Category {
    let nome = code.unwrap_or("").trim_start_matches("clippy::");
    if SECURITY_LINTS.contains(&nome) {
        return Category::Security;
    }
    if level == "error" || CORRECTION_LINTS.contains(&nome) {
        return Category::Correction;
    }
    if PERF_LINTS.contains(&nome) {
        return Category::Performance;
    }
    Category::Cleanup
}

static CAMINHO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:[A-Za-z]:)?[\\/]?(?:[\w.~-]+[\\/])+[\w.-]+").unwrap());
static HEX_LONGO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b0x[0-9a-f]+\b|\b[0-9a-f]{8,}(?:-[0-9a-f]{4,})*\b").unwrap());
static NUMERO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:[.,]\d+)*").unwrap());
static ESPACOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

/// Mensagem sem o que muda de uma ocorrência para outra (caminho, número, identificador longo), para a
/// impressão digital juntar repetições do mesmo defeito.
pub fn normalize_key(s: &str) -> String {
    let s = first_line(s);
    let s = CAMINHO.replace_all(&s, "<caminho>");
    let s = HEX_LONGO.replace_all(&s, "#");
    let s = NUMERO.replace_all(&s, "#");
    let s = ESPACOS.replace_all(&s, " ");
    s.trim().to_lowercase().chars().take(160).collect()
}

/// Texto de fora pronto para guardar: pasta pessoal vira `~`, segredo some inteiro, teto de tamanho.
pub fn clean_text(s: &str, max: usize) -> String {
    let mut t = s.replace('\r', "");
    if let Some(home) = dirs::home_dir() {
        let h = home.to_string_lossy().to_string();
        if h.len() > 1 {
            t = t.replace(&h, "~").replace(&h.replace('\\', "/"), "~");
        }
    }
    if crate::vault_guard::checar(&t).is_err() {
        return "[mensagem omitida: parecia conter um dado sensível]".into();
    }
    let t = t.trim();
    if t.chars().count() > max {
        let mut c: String = t.chars().take(max).collect();
        c.push('…');
        c
    } else {
        t.to_string()
    }
}

/// Erro que não é defeito do Orion: rede, cota, prazo, serviço fora. Não entra na fila.
pub fn is_external_failure(msg: &str) -> bool {
    let m = msg.to_lowercase();
    const SINAIS: [&str; 34] = [
        "timeout",
        "timed out",
        "tempo esgotado",
        "connection refused",
        "connection reset",
        "connection closed",
        "conexão",
        "dns",
        "network",
        "sem internet",
        "offline",
        "error sending request",
        "429",
        "too many requests",
        "rate limit",
        "ratelimit",
        "cota",
        "quota",
        "502",
        "503",
        "504",
        "bad gateway",
        "service unavailable",
        "indisponível",
        "unavailable",
        "certificate",
        "tls",
        "ssl",
        "broken pipe",
        "unexpected eof",
        "os error 10054",
        "os error 10060",
        "os error 10061",
        "host",
    ];
    SINAIS.iter().any(|s| m.contains(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc() -> Location {
        Location::new("crates/orion-core/src/agent.rs", 10)
    }

    #[test]
    fn normaliza_o_que_muda_entre_ocorrencias() {
        let a = normalize_key("falha ao abrir C:\\Users\\ana\\orion\\x.db: código 13 em 0x7ffe12");
        let b = normalize_key("falha ao abrir /home/bia/orion/y.db: código 2 em 0x1");
        assert_eq!(a, b);
        assert_eq!(normalize_key("sessão 3f2a9c1e-77aa-4c0d"), normalize_key("sessão 9b8e7d6c-1234-5678"));
        assert_ne!(normalize_key("índice fora do limite"), normalize_key("valor vazio"));
    }

    #[test]
    fn texto_guardado_sem_segredo_e_com_teto() {
        assert_eq!(clean_text("token ghp_0123456789abcdefABCDEF0123456789abcd vazou", 400), "[mensagem omitida: parecia conter um dado sensível]");
        let longo = "a".repeat(500);
        assert_eq!(clean_text(&longo, 10).chars().count(), 11);
    }

    #[test]
    fn falha_externa_nao_e_defeito() {
        assert!(is_external_failure("error sending request for url: connection refused"));
        assert!(is_external_failure("provedor respondeu 429 Too Many Requests"));
        assert!(!is_external_failure("índice 3 fora do vetor de 2"));
    }

    #[test]
    fn area_pelo_caminho() {
        assert_eq!(Area::of_path("Orion_Rust/crates/orion-main/src/ui.rs"), Area::FrontEnd);
        assert_eq!(Area::of_path("Orion_Rust/crates/orion-core/src/agent.rs"), Area::Backend);
        assert_eq!(Area::of_path("Orion_Rust/Cargo.lock"), Area::Build);
        assert_eq!(Area::of_path(".github/workflows/pr-check.yml"), Area::Build);
    }

    #[test]
    fn categoria_do_compilador() {
        assert_eq!(compiler_category(Some("clippy::needless_collect"), "warning"), Category::Performance);
        assert_eq!(compiler_category(Some("clippy::await_holding_lock"), "warning"), Category::Correction);
        assert_eq!(compiler_category(Some("clippy::mem_forget"), "warning"), Category::Security);
        assert_eq!(compiler_category(Some("dead_code"), "warning"), Category::Cleanup);
        assert_eq!(compiler_category(Some("E0308"), "error"), Category::Correction);
    }

    #[test]
    fn confianca_do_panico_e_do_erro_repetido() {
        let p = Evidence::Panic { message: "x".into(), location: loc(), commit: None };
        assert_eq!(p.verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.9));
        assert_eq!(p.verdict(3, &Aggregate::default(), false), Verdict::Confidence(0.95));
        assert_eq!(p.verdict(1, &Aggregate::default(), true), Verdict::Confidence(0.8));
        let e = Evidence::RecurringError { message: "x".into(), target: "orion_core".into(), location: loc(), commit: None };
        // um erro sozinho fica em observação; o segundo já abre
        assert_eq!(e.verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.55));
        assert_eq!(e.verdict(2, &Aggregate::default(), false), Verdict::Confidence(0.65));
        let dois_dias = Aggregate { days: vec!["2026-12-18".into(), "2026-12-19".into()], ..Default::default() };
        assert_eq!(e.verdict(9, &dois_dias, false), Verdict::Confidence(0.9));
    }

    #[test]
    fn confianca_do_teste_separa_falha_de_intermitente() {
        let t = |passed| Evidence::Test { name: "a::b".into(), passed, message: String::new(), location: Some(loc()), commit: None };
        let ag = |runs, failures, pass_streak| Aggregate { runs, failures, pass_streak, ..Default::default() };
        assert_eq!(t(false).verdict(1, &ag(1, 1, 0), false), Verdict::Confidence(0.7));
        assert_eq!(t(false).verdict(2, &ag(2, 2, 0), false), Verdict::Confidence(0.95));
        assert_eq!(t(true).verdict(3, &ag(3, 1, 1), false), Verdict::Confidence(0.65));
        assert_eq!(t(true).verdict(2, &ag(2, 1, 1), false), Verdict::Confidence(0.5));
        assert_eq!(t(true).verdict(5, &ag(5, 2, 3), false), Verdict::Resolved);
        assert_eq!(t(true).verdict(1, &ag(1, 0, 1), false), Verdict::Nothing);
    }

    #[test]
    fn metrica_precisa_de_amostras_e_de_passar_do_limite() {
        let m = |count, p95| Evidence::Metric { name: "busca".into(), count, p50_ms: 10.0, p95_ms: p95, max_ms: p95, limit_ms: 100.0, location: loc(), commit: None };
        assert_eq!(m(19, 500.0).verdict(1, &Aggregate::default(), false), Verdict::Nothing);
        assert_eq!(m(20, 90.0).verdict(1, &Aggregate::default(), false), Verdict::Resolved);
        assert_eq!(m(20, 150.0).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.75));
        assert_eq!(m(200, 400.0).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.95));
    }

    #[test]
    fn ferramenta_que_faltou_sobe_com_sessoes_distintas() {
        let f = Evidence::MissingTool { name: "ler_pdf".into(), session: "s".into(), location: loc(), commit: None };
        let uma = Aggregate { sessions: vec!["a".into()], ..Default::default() };
        let tres = Aggregate { sessions: vec!["a".into(), "b".into(), "c".into()], ..Default::default() };
        assert_eq!(f.verdict(1, &uma, false), Verdict::Confidence(0.5));
        assert_eq!(f.verdict(3, &uma, false), Verdict::Confidence(0.7));
        assert_eq!(f.verdict(3, &tres, false), Verdict::Confidence(0.9));
    }

    #[test]
    fn avaliacao_de_inteligencia() {
        let a = |value, samples| Evidence::Evaluation { name: "acerto".into(), value, reference: 0.8, higher_is_better: true, samples, location: loc(), commit: None };
        assert_eq!(a(0.5, 10).verdict(1, &Aggregate::default(), false), Verdict::Nothing);
        assert_eq!(a(0.79, 40).verdict(1, &Aggregate::default(), false), Verdict::Resolved);
        assert_eq!(a(0.64, 40).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.9));
        assert_eq!(a(0.5, 40).category(), Category::Intelligence);
    }

    #[test]
    fn dependencias_e_rustsec() {
        let o = |compat: Option<&str>| Evidence::Outdated { package: "tokio".into(), current: "1.40.0".into(), compatible: compat.map(String::from), latest: "2.0.0".into(), manifest: None, commit: None };
        assert_eq!(o(Some("1.41.0")).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.75));
        assert_eq!(o(None).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.6));
        let a = |kind: &str, patched: Vec<String>| Evidence::Advisory { id: "RUSTSEC-2026-0001".into(), package: "x".into(), version: "1.0.0".into(), title: "t".into(), kind: kind.into(), patched, commit: None };
        assert_eq!(a("vulnerability", vec![">=1.0.1".into()]).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.95));
        assert_eq!(a("vulnerability", vec![]).verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.7));
        assert_eq!(a("unmaintained", vec![]).category(), Category::Security);
    }
}
