//! O que o Orion em uso registra para a fila de automelhoria (F26.01, ADR 0010): pânico, erro repetido,
//! ferramenta que o modelo pediu e não existe, e tempo medido em pontos do código.
//!
//! Tudo só com a automelhoria ligada ([`enable`]). O registro é barato e nunca bloqueia: vai para um buffer
//! em memória com teto, que a fila lê de tempos em tempos. O pânico vai também para um arquivo (`eventos.jsonl`,
//! uma linha por pânico, com teto de tamanho), porque o pânico que derruba o processo não chega ao buffer.
//! O local é o do código (`file!()`, `line!()` do macro que registrou), nunca um texto livre.

use super::evidence::{is_external_failure, Evidence, Location, METRIC_MIN_SAMPLES};
use parking_lot::{Mutex, RwLock};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::Instant;

/// Commit em que este Orion foi compilado (do `build.rs`), para ler o trecho exato da evidência do app em uso.
pub const BUILD_COMMIT: Option<&str> = option_env!("ORION_GIT_SHA");
/// Teto do buffer em memória.
const MAX_BUFFER: usize = 512;
/// Teto do arquivo de pânicos (o que passa não é gravado; o log continua com o pânico).
const MAX_ARQUIVO: u64 = 1024 * 1024;
/// Amostras guardadas por ponto medido.
const MAX_AMOSTRAS: usize = 512;

static LIGADA: AtomicBool = AtomicBool::new(false);
static ARQUIVO: RwLock<Option<PathBuf>> = RwLock::new(None);
static BUFFER: LazyLock<Mutex<VecDeque<Evidence>>> = LazyLock::new(|| Mutex::new(VecDeque::new()));
static PERDIDAS: AtomicU64 = AtomicU64::new(0);
static MEDIDAS: LazyLock<Mutex<HashMap<(&'static str, &'static str, u32), Amostras>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn commit() -> Option<String> {
    BUILD_COMMIT.map(String::from)
}

/// Liga a captura. `pasta`: onde fica o `eventos.jsonl` dos pânicos.
pub fn enable(pasta: Option<PathBuf>) {
    if let Some(p) = &pasta {
        let _ = std::fs::create_dir_all(p);
    }
    *ARQUIVO.write() = pasta.map(|p| p.join("eventos.jsonl"));
    LIGADA.store(true, Ordering::SeqCst);
}

/// Desliga e esvazia o que estava em memória.
pub fn disable() {
    LIGADA.store(false, Ordering::SeqCst);
    BUFFER.lock().clear();
    MEDIDAS.lock().clear();
}

pub fn enabled() -> bool {
    LIGADA.load(Ordering::Relaxed)
}

/// Evidências descartadas porque o buffer estava cheio.
pub fn dropped() -> u64 {
    PERDIDAS.load(Ordering::Relaxed)
}

fn empurrar(ev: Evidence) {
    let mut b = BUFFER.lock();
    if b.len() >= MAX_BUFFER {
        PERDIDAS.fetch_add(1, Ordering::Relaxed);
        return;
    }
    b.push_back(ev);
}

/// Tira tudo do buffer (a fila registra).
pub fn drain() -> Vec<Evidence> {
    BUFFER.lock().drain(..).collect()
}

/// Gancho de pânico: chame de dentro do `std::panic::set_hook`. Nunca entra em pânico nem trava (sem banco,
/// sem lock que o código em pânico possa estar segurando além do do arquivo).
pub fn panic(info: &std::panic::PanicHookInfo<'_>) {
    if !enabled() {
        return;
    }
    let Some(loc) = info.location() else { return };
    let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "pânico sem mensagem de texto".to_string()
    };
    let ev = Evidence::Panic { message: msg.chars().take(2000).collect(), location: Location::new(loc.file(), loc.line()), commit: commit() };
    let Some(caminho) = ARQUIVO.try_read().and_then(|a| a.clone()) else { return };
    if std::fs::metadata(&caminho).is_ok_and(|m| m.len() >= MAX_ARQUIVO) {
        return;
    }
    if let (Ok(mut f), Ok(linha)) = (std::fs::OpenOptions::new().create(true).append(true).open(&caminho), serde_json::to_string(&ev)) {
        let _ = writeln!(f, "{linha}");
        let _ = f.sync_all();
    }
}

/// Lê e apaga o arquivo de pânicos (renomeia antes de ler: um pânico que chega no meio vai para um arquivo novo).
pub fn take_panics() -> Vec<Evidence> {
    let Some(caminho) = ARQUIVO.read().clone() else { return vec![] };
    let lendo = caminho.with_extension("lendo");
    if std::fs::rename(&caminho, &lendo).is_err() {
        return vec![];
    }
    let texto = std::fs::read_to_string(&lendo).unwrap_or_default();
    let _ = std::fs::remove_file(&lendo);
    texto.lines().filter_map(|l| serde_json::from_str::<Evidence>(l).ok()).filter(|e| matches!(e, Evidence::Panic { .. })).collect()
}

/// `tracing::error!` do app (a camada do log chama). Fica de fora: falha de rede, cota e serviço fora (não é
/// defeito do Orion), o próprio pânico (já registrado) e o que vem de fora dos crates do Orion.
pub fn error(target: &str, message: &str, file: Option<&str>, line: Option<u32>) {
    if !enabled() || !target.starts_with("orion") || target.contains("self_improve") {
        return;
    }
    let (Some(f), Some(l)) = (file, line) else { return };
    if message.starts_with("pânico") || is_external_failure(message) {
        return;
    }
    empurrar(Evidence::RecurringError { message: message.chars().take(2000).collect(), target: target.into(), location: Location::new(f, l), commit: commit() });
}

/// O modelo chamou uma ferramenta que não existe. O nome é dado do modelo: só entra se parecer nome de
/// ferramenta. A sessão vira um hash curto (só serve para contar conversas distintas).
pub fn missing_tool(nome: &str, sessao: &str, file: &'static str, line: u32) {
    if !enabled() {
        return;
    }
    let valido = (1..=64).contains(&nome.len()) && nome.chars().all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c));
    if !valido {
        return;
    }
    use sha2::{Digest, Sha256};
    let h = hex::encode(&Sha256::digest(sessao.as_bytes())[..6]);
    empurrar(Evidence::MissingTool { name: nome.into(), session: h, location: Location::new(file, line), commit: commit() });
}

struct Amostras {
    limite_ms: f64,
    ms: VecDeque<f64>,
}

/// Mede o tempo até sair de escopo. Use o macro [`crate::measure`], que põe o local do código.
pub struct Measure {
    nome: &'static str,
    limite_ms: u32,
    file: &'static str,
    line: u32,
    inicio: Option<Instant>,
}

impl Measure {
    pub fn start(nome: &'static str, limite_ms: u32, file: &'static str, line: u32) -> Measure {
        Measure { nome, limite_ms, file, line, inicio: enabled().then(Instant::now) }
    }
}

impl Drop for Measure {
    fn drop(&mut self) {
        let Some(i) = self.inicio else { return };
        let ms = i.elapsed().as_secs_f64() * 1000.0;
        let mut m = MEDIDAS.lock();
        let a = m.entry((self.nome, self.file, self.line)).or_insert_with(|| Amostras { limite_ms: f64::from(self.limite_ms), ms: VecDeque::new() });
        if a.ms.len() >= MAX_AMOSTRAS {
            a.ms.pop_front();
        }
        a.ms.push_back(ms);
    }
}

/// Mede um trecho com o limite de tempo dele: `let _m = orion_core::measure!("busca na memória", 300);`.
#[macro_export]
macro_rules! measure {
    ($nome:expr, $limite_ms:expr) => {
        $crate::self_improve::capture::Measure::start($nome, $limite_ms, file!(), line!())
    };
}

/// Percentil `p` (0 a 1) de amostras ordenadas.
pub fn percentile(ordenadas: &[f64], p: f64) -> f64 {
    if ordenadas.is_empty() {
        return 0.0;
    }
    let pos = (p * (ordenadas.len() - 1) as f64).round() as usize;
    ordenadas[pos.min(ordenadas.len() - 1)]
}

/// Retrato das medidas com amostras suficientes; as amostras retratadas saem (a próxima janela começa do zero).
pub fn metric_snapshots() -> Vec<Evidence> {
    let mut m = MEDIDAS.lock();
    let mut out = vec![];
    for ((nome, file, line), a) in m.iter_mut() {
        if (a.ms.len() as u32) < METRIC_MIN_SAMPLES {
            continue;
        }
        let mut v: Vec<f64> = a.ms.drain(..).collect();
        v.sort_by(f64::total_cmp);
        out.push(Evidence::Metric {
            name: nome.to_string(),
            count: v.len() as u32,
            p50_ms: (percentile(&v, 0.5) * 10.0).round() / 10.0,
            p95_ms: (percentile(&v, 0.95) * 10.0).round() / 10.0,
            max_ms: (v.last().copied().unwrap_or(0.0) * 10.0).round() / 10.0,
            limit_ms: a.limite_ms,
            location: Location::new(*file, *line),
            commit: commit(),
        });
    }
    out
}

/// Para a tela: quantas evidências esperam no buffer e quantas se perderam.
pub fn stats() -> Value {
    serde_json::json!({"buffered": BUFFER.lock().len(), "dropped": dropped(), "measured_points": MEDIDAS.lock().len()})
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = parking_lot::const_mutex(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desligada_nao_registra_nada() {
        let _g = TEST_LOCK.lock();
        disable();
        error("orion_core::x", "estado inválido", Some("crates/orion-core/src/x.rs"), Some(3));
        missing_tool("ler_pdf", "s1", file!(), line!());
        assert!(drain().is_empty());
    }

    #[test]
    fn erro_externo_e_nome_invalido_ficam_de_fora() {
        let _g = TEST_LOCK.lock();
        enable(None);
        error("orion_core::x", "error sending request: connection refused", Some("a.rs"), Some(1));
        error("hyper::client", "estado inválido", Some("a.rs"), Some(1));
        error("orion_core::x", "pânico: x", Some("a.rs"), Some(1));
        error("orion_core::x", "índice fora do vetor", Some("crates/orion-core/src/x.rs"), Some(7));
        missing_tool("rm -rf /", "s1", file!(), line!());
        missing_tool("ler_pdf", "s1", file!(), line!());
        let v = drain();
        disable();
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(matches!(&v[1], Evidence::MissingTool { name, session, .. } if name == "ler_pdf" && session.len() == 12));
    }

    #[test]
    fn medida_com_amostras_vira_metrica() {
        let _g = TEST_LOCK.lock();
        enable(None);
        for _ in 0..METRIC_MIN_SAMPLES {
            let _m = crate::measure!("teste de medida", 1);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let v = metric_snapshots();
        disable();
        assert_eq!(v.len(), 1);
        let Evidence::Metric { count, p95_ms, limit_ms, location, .. } = &v[0] else { panic!() };
        assert_eq!(*count, METRIC_MIN_SAMPLES);
        assert!(*p95_ms >= 2.0 && *limit_ms == 1.0);
        assert!(location.path.ends_with("capture.rs"));
    }

    #[test]
    fn percentis() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&v, 0.5), 51.0);
        assert_eq!(percentile(&v, 0.95), 95.0);
        assert_eq!(percentile(&[], 0.5), 0.0);
    }
}
