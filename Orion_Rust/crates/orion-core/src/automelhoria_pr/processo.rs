//! Processos da automelhoria (Git, cargo): sem shell, com prazo, saída em arquivo temporário (sem risco
//! de o cano encher e travar) e parada pela F26.03. Parar mata a árvore inteira: o cargo abre rustc e
//! binários de teste, e matar só o cargo deixaria esses filhos usando o PC.

use super::Interrupcao;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// De quanto em quanto tempo o processo é conferido (fim, prazo, parada).
const PASSO: Duration = Duration::from_millis(250);

#[derive(Debug, Clone)]
pub struct Saida {
    pub codigo: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duracao: Duration,
}

impl Saida {
    pub fn ok(&self) -> bool {
        self.codigo == Some(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Falha {
    /// O prazo acabou e a árvore foi morta.
    Tempo,
    /// A F26.03 pediu a máquina de volta.
    Interrompido(String),
    /// Não deu para começar (programa ausente, pasta).
    Io(String),
}

impl Falha {
    pub fn texto(&self, o_que: &str) -> String {
        match self {
            Falha::Tempo => format!("{o_que} passou do prazo"),
            Falha::Interrompido(m) => m.clone(),
            Falha::Io(e) => format!("{o_que} não rodou: {e}"),
        }
    }
}

pub struct Pedido<'a> {
    pub exe: &'a Path,
    pub args: Vec<String>,
    pub cwd: &'a Path,
    pub env: HashMap<String, String>,
    pub prazo: Duration,
    /// Bytes lidos de cada saída (o fim, que é onde o cargo resume).
    pub limite: usize,
    /// Prioridade baixa no Windows (o PC continua seu enquanto compila).
    pub baixa_prioridade: bool,
}

fn ler_fim(f: &mut std::fs::File, limite: usize) -> String {
    let tamanho = f.metadata().map(|m| m.len()).unwrap_or(0);
    let ini = tamanho.saturating_sub(limite as u64);
    let _ = f.seek(SeekFrom::Start(ini));
    let mut b = vec![];
    let _ = f.take(limite as u64).read_to_end(&mut b);
    String::from_utf8_lossy(&b).into_owned()
}

/// Mata o processo e todos os descendentes.
fn matar_arvore(filho: &mut std::process::Child) {
    matar_arvore_pid(filho.id());
    let _ = filho.kill();
    let _ = filho.wait();
}

/// Derruba a árvore de um filho ainda não recolhido, que nasceu líder do próprio grupo (Unix).
pub(crate) fn matar_arvore_pid(pid: u32) {
    #[cfg(unix)]
    {
        // o filho nasceu líder do próprio grupo: o sinal no grupo pega rustc e testes
        // SAFETY: kill(2) com o id de grupo do próprio filho; não toca memória.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let taskkill = std::path::PathBuf::from(raiz).join("System32").join("taskkill.exe");
        let _ = Command::new(taskkill)
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
}

/// Comando com o ambiente exato do pedido, líder do próprio grupo (para a parada pegar os filhos dele).
fn preparar(p: &Pedido, out: Stdio, err: Stdio) -> Command {
    let mut cmd = Command::new(p.exe);
    cmd.args(&p.args).current_dir(p.cwd).env_clear().envs(&p.env).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // sem janela de console; BELOW_NORMAL_PRIORITY_CLASS quando pedido
        cmd.creation_flags(0x0800_0000 | if p.baixa_prioridade { 0x0000_4000 } else { 0 });
    }
    cmd
}

/// Processo que fica aberto (uma janela) até este valor sair de escopo; aí a árvore inteira morre.
pub struct Aberto(std::process::Child);

impl Aberto {
    pub fn pid(&self) -> u32 {
        self.0.id()
    }
    pub fn terminou(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Aberto {
    fn drop(&mut self) {
        matar_arvore(&mut self.0);
    }
}

/// Abre sem esperar. Quem chama cuida do prazo e da parada.
pub fn abrir(p: &Pedido) -> Result<Aberto, Falha> {
    preparar(p, Stdio::null(), Stdio::null()).spawn().map(Aberto).map_err(|e| Falha::Io(e.kind().to_string()))
}

/// Como [`abrir`], com a saída padrão em `saida`.
#[cfg(not(windows))]
pub fn abrir_com_saida(p: &Pedido, saida: &Path) -> Result<Aberto, Falha> {
    let f = std::fs::File::create(saida).map_err(|e| Falha::Io(e.kind().to_string()))?;
    preparar(p, f.into(), Stdio::null()).spawn().map(Aberto).map_err(|e| Falha::Io(e.kind().to_string()))
}

pub fn rodar(p: &Pedido, parar: &dyn Interrupcao) -> Result<Saida, Falha> {
    if let Some(m) = parar.motivo() {
        return Err(Falha::Interrompido(m));
    }
    let mut out = tempfile::tempfile().map_err(|e| Falha::Io(e.kind().to_string()))?;
    let mut err = tempfile::tempfile().map_err(|e| Falha::Io(e.kind().to_string()))?;
    let mut cmd = preparar(p, out.try_clone().map_err(|e| Falha::Io(e.kind().to_string()))?.into(), err.try_clone().map_err(|e| Falha::Io(e.kind().to_string()))?.into());
    let inicio = Instant::now();
    let mut filho = cmd.spawn().map_err(|e| Falha::Io(e.kind().to_string()))?;
    let mut ultima_conferencia = Instant::now();
    let status = loop {
        match filho.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {}
            Err(e) => {
                matar_arvore(&mut filho);
                return Err(Falha::Io(e.kind().to_string()));
            }
        }
        if inicio.elapsed() >= p.prazo {
            matar_arvore(&mut filho);
            return Err(Falha::Tempo);
        }
        if ultima_conferencia.elapsed() >= Duration::from_secs(1) {
            ultima_conferencia = Instant::now();
            if let Some(m) = parar.motivo() {
                matar_arvore(&mut filho);
                return Err(Falha::Interrompido(m));
            }
        }
        std::thread::sleep(PASSO);
    };
    Ok(Saida { codigo: status.code(), stdout: ler_fim(&mut out, p.limite), stderr: ler_fim(&mut err, p.limite), duracao: inicio.elapsed() })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Chave(AtomicBool);
    impl Interrupcao for Chave {
        fn motivo(&self) -> Option<String> {
            self.0.load(Ordering::SeqCst).then(|| "você precisou do PC".into())
        }
    }

    fn sh(script: &str, prazo: Duration) -> Pedido<'static> {
        Pedido { exe: Path::new("/bin/sh"), args: vec!["-c".into(), script.into()], cwd: Path::new("/"), env: HashMap::new(), prazo, limite: 1 << 20, baixa_prioridade: true }
    }

    #[test]
    fn saida_codigo_e_prazo() {
        let nao = Chave(AtomicBool::new(false));
        let s = rodar(&sh("echo oi; echo erro >&2; exit 3", Duration::from_secs(10)), &nao).unwrap();
        assert_eq!((s.codigo, s.stdout.trim(), s.stderr.trim()), (Some(3), "oi", "erro"));
        assert_eq!(rodar(&sh("sleep 5", Duration::from_millis(500)), &nao).unwrap_err(), Falha::Tempo);
    }

    #[test]
    fn parada_mata_a_arvore_inteira() {
        let d = tempfile::tempdir().unwrap();
        let marca = d.path().join("neto-vivo");
        let chave = std::sync::Arc::new(Chave(AtomicBool::new(false)));
        let c2 = chave.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1200));
            c2.0.store(true, Ordering::SeqCst);
        });
        // o neto escreveria a marca 3 s depois se sobrevivesse à parada
        let script = format!("(sleep 3; touch {}) & wait", marca.display());
        let r = rodar(&sh(&script, Duration::from_secs(20)), chave.as_ref());
        assert_eq!(r.unwrap_err(), Falha::Interrompido("você precisou do PC".into()));
        std::thread::sleep(Duration::from_millis(3500));
        assert!(!marca.exists(), "o neto continuou rodando depois da parada");
    }
}
