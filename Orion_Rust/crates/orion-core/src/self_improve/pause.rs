//! Pausa obrigatória da automelhoria (F26.03, ADR 0010): o computador é seu primeiro.
//!
//! Um só guardião ([`Pause`]) dá a vez ([`Turn`]) a um trabalho de automelhoria por vez, e só com o
//! computador livre: 10 min sem teclado e mouse, nenhuma conversa nos últimos 2 min (a mesma da F13.04),
//! CPU dos outros programas abaixo de 25%, 20% de memória livre, na tomada, sem pânico e sem pausa manual.
//!
//! Durante a vez, ele confere a cada segundo; tecla ou mouse, conversa, pânico, pausa manual, bateria,
//! memória abaixo de 10% ou CPU dos outros acima de 40% por 5 s **interrompem na hora**: a vez é cancelada e
//! a árvore de processos filhos morre (no Windows, `taskkill /T /F`; fora dele, o grupo de processos). Não
//! espera o fim do passo, ao contrário da F13.04. Depois de uma interrupção, 10 min de espera.
//!
//! As regras são funções puras ([`can_start`], [`must_stop`]) sobre uma [`Reading`]; quem lê o sistema é um
//! [`Sensor`], trocável nos testes.

use crate::preempcao::Preempcao;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Sem teclado e mouse por este tempo, o computador está livre.
pub const IDLE_TO_START: Duration = Duration::from_secs(600);
/// CPU dos outros programas (fora a automelhoria) para começar e para seguir.
pub const CPU_TO_START: f32 = 25.0;
pub const CPU_TO_STOP: f32 = 40.0;
/// Leituras seguidas acima de [`CPU_TO_STOP`] que interrompem (uma por segundo).
pub const CPU_STRIKES: u32 = 5;
/// Memória livre (fração) para começar e mínima para seguir.
pub const MEM_TO_START: f32 = 0.20;
pub const MEM_TO_STOP: f32 = 0.10;
/// Espera depois de uma interrupção.
pub const COOLDOWN: Duration = Duration::from_secs(600);
/// Conferência durante a vez.
pub const TICK_RUNNING: Duration = Duration::from_secs(1);
/// Conferência sem vez (só para a tela saber se está livre).
pub const TICK_IDLE: Duration = Duration::from_secs(15);
/// Chave do `meta`: pausa manual até (epoch; `inf` = até você retomar).
pub const META_MANUAL: &str = "automelhoria:pausa_ate";

/// Por que a automelhoria não roda agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Disabled,
    Manual,
    Panic,
    /// Modo jogo ligado (F25.05).
    Game,
    Conversation,
    Input,
    Cpu,
    Memory,
    Battery,
    /// O sistema não informa teclado e mouse: o computador não conta como livre.
    NoIdleSignal,
    Cooldown,
    /// Outro trabalho de automelhoria está com a vez.
    Busy,
    /// O trabalho terminou ou o Orion está fechando.
    Shutdown,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Disabled => "disabled",
            Reason::Manual => "manual",
            Reason::Panic => "panic",
            Reason::Game => "game",
            Reason::Conversation => "conversation",
            Reason::Input => "input",
            Reason::Cpu => "cpu",
            Reason::Memory => "memory",
            Reason::Battery => "battery",
            Reason::NoIdleSignal => "no_idle_signal",
            Reason::Cooldown => "cooldown",
            Reason::Busy => "busy",
            Reason::Shutdown => "shutdown",
        }
    }

    /// Frase para a tela.
    pub fn text(self, en: bool) -> &'static str {
        match (self, en) {
            (Reason::Disabled, false) => "A automelhoria está desligada.",
            (Reason::Disabled, true) => "Self-improvement is off.",
            (Reason::Manual, false) => "Você pausou.",
            (Reason::Manual, true) => "You paused it.",
            (Reason::Panic, false) => "O modo pânico está ligado.",
            (Reason::Panic, true) => "Panic mode is on.",
            (Reason::Game, false) => "Você está jogando.",
            (Reason::Game, true) => "You are playing a game.",
            (Reason::Conversation, false) => "Você está conversando com o Orion.",
            (Reason::Conversation, true) => "You are talking to Orion.",
            (Reason::Input, false) => "Você está usando o teclado ou o mouse.",
            (Reason::Input, true) => "You are using the keyboard or mouse.",
            (Reason::Cpu, false) => "Outros programas estão usando o processador.",
            (Reason::Cpu, true) => "Other programs are using the CPU.",
            (Reason::Memory, false) => "Pouca memória livre.",
            (Reason::Memory, true) => "Low free memory.",
            (Reason::Battery, false) => "O computador está na bateria.",
            (Reason::Battery, true) => "The computer is on battery.",
            (Reason::NoIdleSignal, false) => "O sistema não informa se você está usando o computador.",
            (Reason::NoIdleSignal, true) => "The system does not report whether you are using the computer.",
            (Reason::Cooldown, false) => "Esperando um pouco depois da última pausa.",
            (Reason::Cooldown, true) => "Waiting a little after the last pause.",
            (Reason::Busy, false) => "Outro trabalho de automelhoria está rodando.",
            (Reason::Busy, true) => "Another self-improvement job is running.",
            (Reason::Shutdown, false) => "O trabalho terminou.",
            (Reason::Shutdown, true) => "The job finished.",
        }
    }
}

/// Uma leitura do sistema.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    /// Segundos desde a última tecla ou mouse; `None` se o sistema não informa.
    pub idle_s: Option<f64>,
    pub conversing: bool,
    /// CPU (0 a 100) dos programas que não são a automelhoria.
    pub cpu_others: Option<f32>,
    /// Memória livre (0 a 1).
    pub mem_free: Option<f32>,
    pub on_battery: Option<bool>,
    pub panic: bool,
    pub manual: bool,
    /// Modo jogo ligado (F25.05).
    pub game: bool,
}

/// Pode começar uma vez agora? `desde_interrupcao`: tempo desde a última interrupção.
pub fn can_start(r: &Reading, desde_interrupcao: Option<Duration>) -> Result<(), Reason> {
    if r.panic {
        return Err(Reason::Panic);
    }
    if r.manual {
        return Err(Reason::Manual);
    }
    if r.game {
        return Err(Reason::Game);
    }
    if r.conversing {
        return Err(Reason::Conversation);
    }
    match r.idle_s {
        None => return Err(Reason::NoIdleSignal),
        Some(s) if s < IDLE_TO_START.as_secs_f64() => return Err(Reason::Input),
        _ => {}
    }
    if r.on_battery == Some(true) {
        return Err(Reason::Battery);
    }
    if r.mem_free.is_some_and(|m| m < MEM_TO_START) {
        return Err(Reason::Memory);
    }
    if r.cpu_others.is_some_and(|c| c > CPU_TO_START) {
        return Err(Reason::Cpu);
    }
    if desde_interrupcao.is_some_and(|d| d < COOLDOWN) {
        return Err(Reason::Cooldown);
    }
    Ok(())
}

/// Precisa parar a vez agora? `ocioso_esperado`: segundos sem entrada que haveria se ninguém tocasse em nada
/// desde o começo da vez (o ocioso do começo mais o tempo da vez); `cpu_altas`: leituras seguidas com a CPU dos
/// outros acima do limite (atualizado aqui).
pub fn must_stop(r: &Reading, ocioso_esperado: f64, cpu_altas: &mut u32) -> Option<Reason> {
    if r.panic {
        return Some(Reason::Panic);
    }
    if r.manual {
        return Some(Reason::Manual);
    }
    if r.game {
        return Some(Reason::Game);
    }
    if r.conversing {
        return Some(Reason::Conversation);
    }
    // tecla ou mouse depois do começo da vez: o ocioso voltou a zero (folga de 2 s para o relógio da leitura)
    match r.idle_s {
        None => return Some(Reason::NoIdleSignal),
        Some(s) if s + 2.0 < ocioso_esperado => return Some(Reason::Input),
        _ => {}
    }
    if r.on_battery == Some(true) {
        return Some(Reason::Battery);
    }
    if r.mem_free.is_some_and(|m| m < MEM_TO_STOP) {
        return Some(Reason::Memory);
    }
    if r.cpu_others.is_some_and(|c| c > CPU_TO_STOP) {
        *cpu_altas += 1;
        if *cpu_altas >= CPU_STRIKES {
            return Some(Reason::Cpu);
        }
    } else {
        *cpu_altas = 0;
    }
    None
}

/// Quem lê o sistema. `own`: processos da automelhoria (fora da conta da CPU dos outros).
pub trait Sensor: Send + Sync {
    fn read(&self, own: &[u32]) -> Reading;
}

/// Sensor de verdade: teclado e mouse (Windows: `GetLastInputInfo`; fora dele, `ocioso_segundos`), CPU e
/// memória (`sysinfo`), bateria e as chaves de pânico e de pausa manual do banco. A conversa vem da F13.04.
pub struct SystemSensor {
    conversa: Arc<Preempcao>,
    memory: Arc<orion_store::Store>,
    sys: Mutex<sysinfo::System>,
    entrada: Mutex<(Option<u32>, Instant)>,
    bateria: Mutex<(Option<bool>, Option<Instant>)>,
}

impl SystemSensor {
    pub fn new(conversa: Arc<Preempcao>, memory: Arc<orion_store::Store>) -> Self {
        SystemSensor { conversa, memory, sys: Mutex::new(sysinfo::System::new()), entrada: Mutex::new((None, Instant::now())), bateria: Mutex::new((None, None)) }
    }

    /// Segundos sem entrada. No Windows, a marca de `GetLastInputInfo` é comparada com a anterior: mudou, houve
    /// entrada agora. A primeira leitura depois de abrir conta como entrada (precisa ver os 10 min passarem).
    fn ocioso(&self) -> Option<f64> {
        if let Some(marca) = crate::tela_windows::ultima_entrada() {
            let mut e = self.entrada.lock();
            if e.0 != Some(marca) {
                *e = (Some(marca), Instant::now());
            }
            return Some(e.1.elapsed().as_secs_f64());
        }
        if cfg!(windows) {
            return None;
        }
        crate::presenca::ocioso_segundos()
    }

    fn na_bateria(&self) -> Option<bool> {
        let mut b = self.bateria.lock();
        if b.1.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            let leitura = (|| {
                let m = starship_battery::Manager::new().ok()?;
                let mut tem = false;
                for bat in m.batteries().ok()?.flatten() {
                    tem = true;
                    if bat.state() == starship_battery::State::Discharging {
                        return Some(true);
                    }
                }
                tem.then_some(false)
            })();
            *b = (leitura, Some(Instant::now()));
        }
        b.0
    }

    fn manual(&self) -> bool {
        self.memory.meta_get(META_MANUAL).and_then(|v| v.parse::<f64>().ok()).is_some_and(|ate| ate > self.memory.now())
    }
}

impl Sensor for SystemSensor {
    fn read(&self, own: &[u32]) -> Reading {
        let (cpu, mem) = {
            let mut s = self.sys.lock();
            s.refresh_cpu_usage();
            s.refresh_memory();
            s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            let n = s.cpus().len().max(1) as f32;
            let global = s.global_cpu_usage();
            // a árvore da automelhoria: os filhos registrados e os descendentes deles
            let mut nossos: Vec<sysinfo::Pid> = own.iter().map(|p| sysinfo::Pid::from_u32(*p)).collect();
            let mut i = 0;
            while i < nossos.len() && nossos.len() < 4096 {
                let pai = nossos[i];
                for (pid, p) in s.processes() {
                    if p.parent() == Some(pai) && !nossos.contains(pid) {
                        nossos.push(*pid);
                    }
                }
                i += 1;
            }
            let nosso: f32 = nossos.iter().filter_map(|p| s.process(*p)).map(|p| p.cpu_usage()).sum::<f32>() / n;
            let total = s.total_memory();
            let mem = (total > 0).then(|| s.available_memory() as f32 / total as f32);
            (Some((global - nosso).clamp(0.0, 100.0)), mem)
        };
        Reading {
            idle_s: self.ocioso(),
            conversing: self.conversa.conversando(),
            cpu_others: cpu,
            mem_free: mem,
            on_battery: self.na_bateria(),
            // o modo pânico guarda um JSON (`{"desde": ..., "origem": ...}`); vazio é desligado, como em `Modos`
            panic: self.memory.meta_get(crate::modos::CHAVE_PANICO).is_some_and(|v| !v.is_empty()),
            manual: self.manual(),
            game: self.conversa.jogando(),
        }
    }
}

struct TurnInner {
    id: u64,
    who: String,
    started: Instant,
    idle_at_start: f64,
    started_at: f64,
    interrupted: Mutex<Option<Reason>>,
    notify: tokio::sync::Notify,
    children: Mutex<Vec<u32>>,
    done: AtomicBool,
}

impl TurnInner {
    fn interromper(&self, r: Reason) {
        {
            let mut i = self.interrupted.lock();
            if i.is_some() {
                return;
            }
            *i = Some(r);
        }
        let filhos: Vec<u32> = self.children.lock().clone();
        for pid in filhos {
            kill_tree(pid);
        }
        self.notify.notify_waiters();
    }
}

/// A vez de um trabalho de automelhoria. Soltar a vez (sair de escopo) devolve o computador.
pub struct Turn {
    inner: Arc<TurnInner>,
    pause: Weak<Pause>,
}

/// Saída de um comando rodado na vez.
#[derive(Debug)]
pub struct Output {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// A saída passou do teto e foi cortada.
    pub truncated: bool,
}

#[derive(Debug, PartialEq)]
pub enum RunError {
    /// A vez foi interrompida (o processo morreu).
    Interrupted(Reason),
    /// Passou do prazo (o processo morreu).
    Timeout,
    Spawn(String),
}

/// Teto da saída guardada de um comando (o clippy em JSON do workspace inteiro cabe com folga).
const MAX_SAIDA: usize = 256 * 1024 * 1024;

impl Turn {
    pub fn id(&self) -> u64 {
        self.inner.id
    }

    /// `Some(motivo)` se a vez foi interrompida: pare o trabalho.
    pub fn interrupted(&self) -> Option<Reason> {
        *self.inner.interrupted.lock()
    }

    /// Espera a interrupção (para usar num `select!` com o trabalho).
    pub async fn wait_interrupt(&self) -> Reason {
        loop {
            let n = self.inner.notify.notified();
            if let Some(r) = self.interrupted() {
                return r;
            }
            n.await;
        }
    }

    /// Roda um comando na vez: com prioridade baixa, sem janela, sem entrada; morre (com a árvore) se a vez for
    /// interrompida ou o prazo passar. O ambiente é o que `cmd` já tem: limpe-o antes
    /// (REGRAS.md: segredos nunca em processo filho).
    pub async fn run(&self, mut cmd: Command, prazo: Duration) -> Result<Output, RunError> {
        if let Some(r) = self.interrupted() {
            return Err(RunError::Interrupted(r));
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
            cmd.creation_flags(0x0800_0000 | 0x0000_4000);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // grupo próprio: a interrupção mata o grupo inteiro (o cargo e os rustc que ele abriu)
            cmd.process_group(0);
        }
        let mut filho = cmd.spawn().map_err(|e| RunError::Spawn(e.to_string()))?;
        let pid = filho.id();
        #[cfg(unix)]
        unsafe {
            libc::setpriority(libc::PRIO_PGRP, pid as libc::id_t, 10);
        }
        self.inner.children.lock().push(pid);
        // a interrupção pode ter chegado entre o spawn e o registro
        if let Some(r) = self.interrupted() {
            kill_tree(pid);
            let _ = filho.kill();
            let _ = filho.wait();
            self.inner.children.lock().retain(|p| *p != pid);
            return Err(RunError::Interrupted(r));
        }
        let ler = |o: Option<Box<dyn std::io::Read + Send>>| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut cortado = false;
                if let Some(mut o) = o {
                    let mut pedaco = [0u8; 64 * 1024];
                    loop {
                        match o.read(&mut pedaco) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if buf.len() + n <= MAX_SAIDA {
                                    buf.extend_from_slice(&pedaco[..n]);
                                } else {
                                    cortado = true;
                                }
                            }
                        }
                    }
                }
                (buf, cortado)
            })
        };
        let t_out = ler(filho.stdout.take().map(|o| Box::new(o) as Box<dyn std::io::Read + Send>));
        let t_err = ler(filho.stderr.take().map(|o| Box::new(o) as Box<dyn std::io::Read + Send>));
        let inner = self.inner.clone();
        let fim = tokio::task::spawn_blocking(move || {
            use wait_timeout::ChildExt;
            let limite = Instant::now() + prazo;
            loop {
                if let Some(r) = *inner.interrupted.lock() {
                    kill_tree(pid);
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Err(RunError::Interrupted(r));
                }
                if Instant::now() >= limite {
                    kill_tree(pid);
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Err(RunError::Timeout);
                }
                match filho.wait_timeout(Duration::from_millis(200)) {
                    // morreu porque a interrupção matou o grupo: é interrupção, não fim normal
                    Ok(Some(_)) if inner.interrupted.lock().is_some() => return Err(RunError::Interrupted(inner.interrupted.lock().unwrap_or(Reason::Shutdown))),
                    Ok(Some(st)) => return Ok(st.code()),
                    Ok(None) => {}
                    Err(e) => return Err(RunError::Spawn(e.to_string())),
                }
            }
        })
        .await
        .unwrap_or_else(|e| Err(RunError::Spawn(e.to_string())));
        self.inner.children.lock().retain(|p| *p != pid);
        let (stdout, c1) = t_out.join().unwrap_or_default();
        let (stderr, c2) = t_err.join().unwrap_or_default();
        let code = fim?;
        Ok(Output { code, stdout, stderr, truncated: c1 || c2 })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.inner.done.store(true, Ordering::SeqCst);
        // filho que sobrou morre junto com a vez
        let filhos: Vec<u32> = self.inner.children.lock().drain(..).collect();
        for pid in filhos {
            kill_tree(pid);
        }
        if let Some(p) = self.pause.upgrade() {
            p.soltar(self.inner.id);
        }
    }
}

/// Mata o processo e os filhos dele.
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000).status();
    }
    #[cfg(unix)]
    unsafe {
        // o filho abriu um grupo próprio (process_group(0)): o grupo tem o id dele
        libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
    }
}

#[derive(Default)]
struct Estado {
    vez: Option<Arc<TurnInner>>,
    ultima_interrupcao: Option<(Reason, Instant, f64)>,
    ultima_leitura: Option<Reading>,
    cpu_altas: u32,
}

/// O guardião. Uma vez por vez; o monitor ([`Pause::spawn_monitor`]) confere o sistema e interrompe.
pub struct Pause {
    sensor: Arc<dyn Sensor>,
    memory: Arc<orion_store::Store>,
    enabled: AtomicBool,
    estado: Mutex<Estado>,
    proximo_id: AtomicU64,
    acordar: tokio::sync::Notify,
}

impl Pause {
    pub fn new(sensor: Arc<dyn Sensor>, memory: Arc<orion_store::Store>) -> Arc<Self> {
        Arc::new(Pause { sensor, memory, enabled: AtomicBool::new(false), estado: Mutex::new(Estado::default()), proximo_id: AtomicU64::new(1), acordar: tokio::sync::Notify::new() })
    }

    /// Liga ou desliga a automelhoria. Desligar interrompe a vez na hora.
    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::SeqCst);
        if !on {
            self.interromper(Reason::Disabled);
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Pede a vez. Só dá com o computador livre ([`can_start`]) e sem outra vez em andamento.
    pub fn request(self: &Arc<Self>, who: &str) -> Result<Turn, Reason> {
        if !self.enabled() {
            return Err(Reason::Disabled);
        }
        let mut e = self.estado.lock();
        if e.vez.as_ref().is_some_and(|v| !v.done.load(Ordering::SeqCst)) {
            return Err(Reason::Busy);
        }
        let leitura = self.sensor.read(&[]);
        e.ultima_leitura = Some(leitura);
        can_start(&leitura, e.ultima_interrupcao.map(|(_, t, _)| t.elapsed()))?;
        let inner = Arc::new(TurnInner {
            id: self.proximo_id.fetch_add(1, Ordering::SeqCst),
            who: who.chars().take(60).collect(),
            started: Instant::now(),
            idle_at_start: leitura.idle_s.unwrap_or(0.0),
            started_at: self.memory.now(),
            interrupted: Mutex::new(None),
            notify: tokio::sync::Notify::new(),
            children: Mutex::new(vec![]),
            done: AtomicBool::new(false),
        });
        e.vez = Some(inner.clone());
        e.cpu_altas = 0;
        drop(e);
        self.acordar.notify_waiters();
        Ok(Turn { inner, pause: Arc::downgrade(self) })
    }

    fn soltar(&self, id: u64) {
        let mut e = self.estado.lock();
        if e.vez.as_ref().is_some_and(|v| v.id == id) {
            e.vez = None;
        }
    }

    fn interromper(&self, r: Reason) {
        let vez = {
            let mut e = self.estado.lock();
            let vez = e.vez.take();
            if vez.is_some() && r != Reason::Shutdown {
                e.ultima_interrupcao = Some((r, Instant::now(), self.memory.now()));
            }
            vez
        };
        if let Some(v) = vez {
            v.interromper(r);
            let _ = self.memory.counter_incr(&format!("automelhoria:interrupcao:{}", r.as_str()), 1);
            tracing::info!(target: "orion_core::self_improve", "automelhoria interrompida ({}): {}", r.as_str(), v.who);
        }
    }

    /// Uma conferência: lê o sistema e interrompe a vez se for preciso. Devolve o motivo da interrupção.
    pub fn tick(&self) -> Option<Reason> {
        let vez = self.estado.lock().vez.clone();
        let Some(v) = vez else {
            self.estado.lock().ultima_leitura = Some(self.sensor.read(&[]));
            return None;
        };
        let filhos = v.children.lock().clone();
        let leitura = self.sensor.read(&filhos);
        let motivo = {
            let mut e = self.estado.lock();
            e.ultima_leitura = Some(leitura);
            let mut altas = e.cpu_altas;
            let m = must_stop(&leitura, v.idle_at_start + v.started.elapsed().as_secs_f64(), &mut altas);
            e.cpu_altas = altas;
            m
        };
        if let Some(m) = motivo {
            self.interromper(m);
        }
        motivo
    }

    /// Pausa manual: `ate` em epoch, ou `None` para até você retomar. Interrompe na hora.
    pub fn pause_now(&self, ate: Option<f64>) {
        let v = ate.unwrap_or(f64::INFINITY);
        let _ = self.memory.meta_set(META_MANUAL, Some(&v.to_string()));
        self.interromper(Reason::Manual);
    }

    pub fn resume(&self) {
        let _ = self.memory.meta_set(META_MANUAL, None);
        // retomar é pedido seu: a espera da última pausa manual não conta
        let mut e = self.estado.lock();
        if e.ultima_interrupcao.is_some_and(|(r, _, _)| r == Reason::Manual) {
            e.ultima_interrupcao = None;
        }
    }

    /// Termina a vez em andamento sem contar como interrupção (Orion fechando).
    pub fn shutdown(&self) {
        self.interromper(Reason::Shutdown);
    }

    /// Estado para a tela.
    pub fn status(&self, en: bool) -> Value {
        let e = self.estado.lock();
        let rodando = e.vez.as_ref().filter(|v| !v.done.load(Ordering::SeqCst)).map(|v| json!({"who": v.who, "since": v.started_at}));
        let pode = if !self.enabled() {
            Err(Reason::Disabled)
        } else if rodando.is_some() {
            Ok(())
        } else {
            e.ultima_leitura.map(|l| can_start(&l, e.ultima_interrupcao.map(|(_, t, _)| t.elapsed()))).unwrap_or(Err(Reason::NoIdleSignal))
        };
        let manual = self.memory.meta_get(META_MANUAL).and_then(|v| v.parse::<f64>().ok()).filter(|a| *a > self.memory.now());
        json!({
            "enabled": self.enabled(),
            "running": rodando,
            "free": pode.is_ok(),
            "reason": pode.err().map(|r| r.as_str()),
            "reason_text": pode.err().map(|r| r.text(en)),
            "manual_until": manual.map(|a| if a.is_finite() { json!(a) } else { json!("sempre") }),
            "last_interruption": e.ultima_interrupcao.map(|(r, _, quando)| json!({"reason": r.as_str(), "text": r.text(en), "at": quando})),
            "reading": e.ultima_leitura.map(|l| json!({"idle_s": l.idle_s.map(|s| s.round()), "cpu_others": l.cpu_others.map(|c| c.round()), "mem_free": l.mem_free.map(|m| (m * 100.0).round()), "on_battery": l.on_battery, "conversing": l.conversing})),
        })
    }

    /// Espera até poder pedir a vez (ou o fim). Usado pela varredura e pela F26.02.
    pub async fn wait_free(self: &Arc<Self>, parar: &AtomicBool) {
        while !parar.load(Ordering::Relaxed) {
            if self.enabled() {
                let livre = {
                    let e = self.estado.lock();
                    e.vez.is_none() && e.ultima_leitura.is_some_and(|l| can_start(&l, e.ultima_interrupcao.map(|(_, t, _)| t.elapsed())).is_ok())
                };
                if livre {
                    return;
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(TICK_IDLE) => {}
                _ = self.acordar.notified() => {}
            }
        }
    }

    /// Monitor: confere a cada segundo durante a vez e a cada 15 s sem ela.
    pub fn spawn_monitor(self: &Arc<Self>, parar: Arc<AtomicBool>) -> tokio::task::JoinHandle<()> {
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                if parar.load(Ordering::Relaxed) {
                    if let Some(p) = me.upgrade() {
                        p.shutdown();
                    }
                    return;
                }
                let Some(p) = me.upgrade() else { return };
                let tem_vez = p.estado.lock().vez.is_some();
                if p.enabled() || tem_vez {
                    let p2 = p.clone();
                    // leitura do sistema bloqueia (sysinfo, processo no Linux): fora do executor
                    let _ = tokio::task::spawn_blocking(move || p2.tick()).await;
                }
                let espera = if tem_vez { TICK_RUNNING } else { TICK_IDLE };
                let acordar = p.clone();
                drop(p);
                tokio::select! {
                    _ = tokio::time::sleep(espera) => {}
                    _ = acordar.acordar.notified() => {}
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn livre() -> Reading {
        Reading { idle_s: Some(900.0), conversing: false, cpu_others: Some(5.0), mem_free: Some(0.6), on_battery: Some(false), panic: false, manual: false, game: false }
    }

    #[test]
    fn so_comeca_com_o_computador_livre() {
        assert_eq!(can_start(&livre(), None), Ok(()));
        assert_eq!(can_start(&Reading { idle_s: Some(30.0), ..livre() }, None), Err(Reason::Input));
        assert_eq!(can_start(&Reading { idle_s: None, ..livre() }, None), Err(Reason::NoIdleSignal));
        assert_eq!(can_start(&Reading { conversing: true, ..livre() }, None), Err(Reason::Conversation));
        assert_eq!(can_start(&Reading { game: true, ..livre() }, None), Err(Reason::Game));
        assert_eq!(can_start(&Reading { cpu_others: Some(30.0), ..livre() }, None), Err(Reason::Cpu));
        assert_eq!(can_start(&Reading { mem_free: Some(0.15), ..livre() }, None), Err(Reason::Memory));
        assert_eq!(can_start(&Reading { on_battery: Some(true), ..livre() }, None), Err(Reason::Battery));
        assert_eq!(can_start(&Reading { panic: true, ..livre() }, None), Err(Reason::Panic));
        assert_eq!(can_start(&Reading { manual: true, ..livre() }, None), Err(Reason::Manual));
        assert_eq!(can_start(&livre(), Some(Duration::from_secs(60))), Err(Reason::Cooldown));
        assert_eq!(can_start(&livre(), Some(Duration::from_secs(601))), Ok(()));
        // desktop sem bateria e sistema sem leitura de CPU não impedem
        assert_eq!(can_start(&Reading { on_battery: None, cpu_others: None, mem_free: None, ..livre() }, None), Ok(()));
    }

    #[test]
    fn para_na_hora_com_tecla_conversa_e_panico() {
        let mut altas = 0;
        // começou com 900 s sem entrada e roda há 120 s
        let r = 900.0;
        assert_eq!(must_stop(&Reading { idle_s: Some(900.0), ..livre() }, r, &mut altas), None);
        // tecla logo no começo da vez também conta (o ocioso não cresce junto com a vez)
        assert_eq!(must_stop(&Reading { idle_s: Some(119.0), ..livre() }, r, &mut altas), Some(Reason::Input));
        assert_eq!(must_stop(&Reading { idle_s: Some(3.0), ..livre() }, r, &mut altas), Some(Reason::Input));
        assert_eq!(must_stop(&Reading { conversing: true, ..livre() }, r, &mut altas), Some(Reason::Conversation));
        assert_eq!(must_stop(&Reading { game: true, ..livre() }, r, &mut altas), Some(Reason::Game));
        assert_eq!(must_stop(&Reading { panic: true, ..livre() }, r, &mut altas), Some(Reason::Panic));
        assert_eq!(must_stop(&Reading { manual: true, ..livre() }, r, &mut altas), Some(Reason::Manual));
        assert_eq!(must_stop(&Reading { on_battery: Some(true), ..livre() }, r, &mut altas), Some(Reason::Battery));
        assert_eq!(must_stop(&Reading { mem_free: Some(0.05), ..livre() }, r, &mut altas), Some(Reason::Memory));
        // memória entre 10% e 20%: não começa, mas não interrompe o que já roda
        assert_eq!(must_stop(&Reading { mem_free: Some(0.15), ..livre() }, r, &mut altas), None);
    }

    #[test]
    fn cpu_dos_outros_so_interrompe_depois_de_cinco_leituras_seguidas() {
        let mut altas = 0;
        let alta = Reading { cpu_others: Some(70.0), ..livre() };
        for _ in 0..4 {
            assert_eq!(must_stop(&alta, 900.0, &mut altas), None);
        }
        // uma leitura baixa zera a contagem
        assert_eq!(must_stop(&livre(), 900.0, &mut altas), None);
        for _ in 0..4 {
            assert_eq!(must_stop(&alta, 900.0, &mut altas), None);
        }
        assert_eq!(must_stop(&alta, 900.0, &mut altas), Some(Reason::Cpu));
    }

    struct Falso(Mutex<Reading>);
    impl Sensor for Falso {
        fn read(&self, _own: &[u32]) -> Reading {
            *self.0.lock()
        }
    }

    fn guardiao(r: Reading) -> (Arc<Falso>, Arc<Pause>) {
        let sensor = Arc::new(Falso(Mutex::new(r)));
        let p = Pause::new(sensor.clone(), Arc::new(orion_store::Store::open(":memory:").unwrap()));
        p.set_enabled(true);
        (sensor, p)
    }

    #[test]
    fn uma_vez_por_vez_e_desligada_nao_da_vez() {
        let (_s, p) = guardiao(livre());
        let a = p.request("varredura").unwrap();
        assert_eq!(p.request("f26.02").err(), Some(Reason::Busy));
        drop(a);
        assert!(p.request("f26.02").is_ok());
        p.set_enabled(false);
        assert_eq!(p.request("x").err(), Some(Reason::Disabled));
    }

    #[test]
    fn interrupcao_corta_a_vez_e_impoe_espera() {
        let (s, p) = guardiao(livre());
        let vez = p.request("varredura").unwrap();
        assert_eq!(p.tick(), None);
        s.0.lock().conversing = true;
        assert_eq!(p.tick(), Some(Reason::Conversation));
        assert_eq!(vez.interrupted(), Some(Reason::Conversation));
        drop(vez);
        s.0.lock().conversing = false;
        assert_eq!(p.request("varredura").err(), Some(Reason::Cooldown));
        assert_eq!(p.status(false)["last_interruption"]["reason"], "conversation");
    }

    #[test]
    fn pausa_manual_interrompe_e_retomar_libera() {
        let (s, p) = guardiao(livre());
        let vez = p.request("varredura").unwrap();
        p.pause_now(None);
        assert_eq!(vez.interrupted(), Some(Reason::Manual));
        drop(vez);
        s.0.lock().manual = true;
        assert_eq!(p.request("x").err(), Some(Reason::Manual));
        p.resume();
        s.0.lock().manual = false;
        assert!(p.request("x").is_ok(), "retomar não deixa a espera da pausa manual");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn interrupcao_mata_o_processo_filho_na_hora() {
        let (s, p) = guardiao(livre());
        let vez = p.request("varredura").unwrap();
        let mut cmd = Command::new("sh");
        // o neto (sleep) também precisa morrer: é o caso do cargo com os rustc
        cmd.args(["-c", "sleep 30 & sleep 30; wait"]);
        let inicio = Instant::now();
        let p2 = p.clone();
        let s2 = s.clone();
        let tecla = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            s2.0.lock().idle_s = Some(0.0);
            p2.tick()
        });
        let r = vez.run(cmd, Duration::from_secs(60)).await;
        assert_eq!(tecla.await.unwrap(), Some(Reason::Input));
        assert_eq!(r.err(), Some(RunError::Interrupted(Reason::Input)));
        assert!(inicio.elapsed() < Duration::from_secs(5), "não esperou o fim do passo");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn comando_na_vez_devolve_a_saida_e_respeita_o_prazo() {
        let (_s, p) = guardiao(livre());
        let vez = p.request("varredura").unwrap();
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo oi; echo erro 1>&2; exit 3"]);
        let o = vez.run(cmd, Duration::from_secs(10)).await.unwrap();
        assert_eq!((o.code, String::from_utf8_lossy(&o.stdout).trim(), String::from_utf8_lossy(&o.stderr).trim()), (Some(3), "oi", "erro"));
        let mut lento = Command::new("sleep");
        lento.arg("30");
        assert_eq!(vez.run(lento, Duration::from_millis(300)).await.err(), Some(RunError::Timeout));
    }
}
