//! Logs em JSON por linha, com segredos mascarados (REGRAS.md: segredos nunca em log, audit ou
//! processo filho).

use orion_core::logcrypt::EncryptedLog;
use std::io::Write;
use std::sync::OnceLock;
use parking_lot::Mutex;
use tracing_subscriber::fmt::MakeWriter;

/// Destino cifrado em arquivo, quando o banco é cifrado.
static PLAIN: OnceLock<Mutex<std::fs::File>> = OnceLock::new();

static CIFRADO: OnceLock<EncryptedLog> = OnceLock::new();

/// Escreve no stderr mascarando padrões de token conhecidos em cada linha.
pub struct Mascarado;

pub struct Escritor(Vec<u8>);

impl Write for Escritor {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Escritor {
    fn drop(&mut self) {
        let texto = String::from_utf8_lossy(&self.0);
        // segredos e dados pessoais mascarados antes de qualquer destino
        let limpo = orion_policy::audit::mask_pii(&orion_policy::audit::mask_tokens(&texto));
        let _ = std::io::stderr().write_all(limpo.as_bytes());
        if let Some(file) = PLAIN.get() { let _ = file.lock().write_all(limpo.as_bytes()); }
        if let Some(c) = CIFRADO.get() {
            let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let _ = c.write_line(limpo.trim_end_matches('\n'), agora);
        }
    }
}

impl<'a> MakeWriter<'a> for Mascarado {
    type Writer = Escritor;
    fn make_writer(&'a self) -> Self::Writer {
        Escritor(Vec::new())
    }
}

pub fn setup(nivel: &str, json: bool, cifrado: Option<EncryptedLog>, data: &std::path::Path, encrypted: bool) {
    let logs = data.join("logs");
    if std::fs::create_dir_all(&logs).is_ok() && !encrypted {
        let path = logs.join("orion.log");
        if path.metadata().is_ok_and(|m| m.len() >= 5 * 1024 * 1024) { let _ = std::fs::rename(&path, logs.join("orion.previous.log")); }
        if let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(path) { let _ = PLAIN.set(Mutex::new(file)); }
    }
    if let Some(c) = cifrado {
        let _ = CIFRADO.set(c);
    }
    let nivel = match nivel {
        "DEBUG" => "debug",
        "WARNING" | "WARN" => "warn",
        "ERROR" | "CRITICAL" => "error",
        _ => "info",
    };
    // o cliente HTTP nunca loga a URL com token (o do Telegram vai na URL)
    let filtro = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(format!("{nivel},hyper=warn,reqwest=warn,h2=warn,naga=warn,wgpu=warn")));
    use tracing_subscriber::prelude::*;
    let base = tracing_subscriber::registry().with(filtro).with(CapturaErros);
    if json {
        base.with(tracing_subscriber::fmt::layer().with_writer(Mascarado).json()).init();
    } else {
        base.with(tracing_subscriber::fmt::layer().with_writer(Mascarado)).init();
    }
}

/// F26.01: `tracing::error!` dos crates do Orion vira evidência da fila de automelhoria, com o arquivo e a
/// linha do macro. Só com a automelhoria ligada; a mensagem passa pelas mesmas máscaras do log.
struct CapturaErros;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for CapturaErros {
    fn on_event(&self, ev: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let m = ev.metadata();
        if *m.level() != tracing::Level::ERROR || !orion_core::self_improve::capture::enabled() {
            return;
        }
        let mut msg = Mensagem(String::new());
        ev.record(&mut msg);
        let limpo = orion_policy::audit::mask_pii(&orion_policy::audit::mask_tokens(&msg.0));
        orion_core::self_improve::capture::error(m.target(), &limpo, m.file(), m.line());
    }
}

struct Mensagem(String);

impl tracing::field::Visit for Mensagem {
    fn record_str(&mut self, f: &tracing::field::Field, v: &str) {
        if f.name() == "message" {
            self.0 = v.to_string();
        }
    }

    fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
        if f.name() == "message" {
            self.0 = format!("{v:?}");
        }
    }
}
