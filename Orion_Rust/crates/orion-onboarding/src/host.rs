//! Lado do processo principal: abre a interface do primeiro uso como processo filho e atende os pedidos
//! dela (testar chave, criar a conta, escolher pasta…) com o núcleo que já está aberto aqui.
use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const FALHOU: &str = "O Orion encontrou um erro ao fazer isso. Os detalhes ficaram no log; tente de novo ou feche e abra o Orion.";

/// Como o primeiro uso terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A conta foi criada: o app segue para a tela normal (mesmo que a janela tenha sido fechada no código final).
    Configured,
    /// A janela fechou antes de criar a conta: o app encerra e o rascunho fica para a próxima abertura.
    Closed,
}

/// Atende um pedido da interface. `op` e `arg` seguem o protocolo de [`crate::ipc`].
pub type Handler = Arc<dyn Fn(String, Value) -> BoxFuture<'static, Result<Value, String>> + Send + Sync>;

/// Abre a interface e só volta quando ela fecha. Bloqueia a thread que chama; os pedidos rodam em `rt`.
pub fn run(defaults: Value, rt: tokio::runtime::Handle, handler: Handler) -> Result<Outcome, String> {
    let exe = std::env::current_exe().map_err(|e| format!("não foi possível localizar o Orion: {e}"))?;
    let mut child = Command::new(exe)
        .env(crate::CHILD_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("não foi possível abrir o primeiro uso: {e}"))?;
    let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or("sem stdin do filho")?));
    let stdout = child.stdout.take().ok_or("sem stdout do filho")?;
    let send = |stdin: &Arc<Mutex<std::process::ChildStdin>>, v: Value| {
        let mut w = stdin.lock().unwrap();
        let _ = writeln!(w, "{v}");
        let _ = w.flush();
    };
    send(&stdin, json!({"init": defaults}));
    let configured = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // `configurar` em andamento: a pessoa pode fechar a janela enquanto a conta é criada
    let in_flight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for v in orion_ui::ipc::json_lines(std::io::BufReader::new(stdout)) {
        let id = v["id"].as_u64().unwrap_or(0);
        let op = v["op"].as_str().unwrap_or("").to_string();
        let arg = v["arg"].clone();
        let fut = handler(op.clone(), arg);
        let (stdin, configured, in_flight) = (stdin.clone(), configured.clone(), in_flight.clone());
        if op == "configurar" {
            in_flight.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        rt.spawn(async move {
            // Um pânico no pedido vira erro na tela: antes o pedido ficava sem resposta para sempre.
            let r = match std::panic::AssertUnwindSafe(fut).catch_unwind().await {
                Ok(r) => r,
                Err(_) => Err(FALHOU.to_string()),
            };
            if op == "configurar" {
                if r.is_ok() {
                    configured.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                in_flight.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
            if id != 0 {
                let msg = match r {
                    Ok(ok) => json!({"id":id,"ok":ok}),
                    Err(err) => json!({"id":id,"err":err}),
                };
                let mut w = stdin.lock().unwrap();
                let _ = writeln!(w, "{msg}");
                let _ = w.flush();
            }
        });
    }
    let _ = child.wait();
    // espera a criação da conta que ainda corre (até 2 min): antes, 50 ms fixos podiam dar `Closed` com a
    // conta já criada e o app encerrava
    let started = std::time::Instant::now();
    while in_flight.load(std::sync::atomic::Ordering::SeqCst) > 0 && started.elapsed() < std::time::Duration::from_secs(120) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(if configured.load(std::sync::atomic::Ordering::SeqCst) { Outcome::Configured } else { Outcome::Closed })
}
