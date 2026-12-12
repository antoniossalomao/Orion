//! Lado do processo principal: abre a interface do primeiro uso como processo filho e atende os pedidos
//! dela (testar chave, criar a conta, escolher pasta…) com o núcleo que já está aberto aqui.
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Como o primeiro uso terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A conta foi criada: o app segue para a tela normal (mesmo que a janela tenha sido fechada no código final).
    Configured,
    /// A janela fechou antes de criar a conta: o app encerra e o rascunho fica para a próxima abertura.
    Closed,
}

/// Atende um pedido da interface. `op` e `arg` seguem o protocolo de [`crate::ipc`].
pub type Handler = orion_ui::ipc::Handler;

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
    let marca = configured.clone();
    // um pânico no pedido vira erro na tela (orion_ui::ipc::FALHOU): antes o pedido ficava sem resposta para sempre
    orion_ui::ipc::serve_requests(
        std::io::BufReader::new(stdout),
        stdin,
        &rt,
        &handler,
        Arc::new(move |op, r| {
            if op == "configurar" && r.is_ok() {
                marca.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }),
    );
    let _ = child.wait();
    // as tarefas de `configurar` já enviadas terminam antes do canal fechar na prática; confere o sinal
    std::thread::sleep(std::time::Duration::from_millis(50));
    Ok(if configured.load(std::sync::atomic::Ordering::SeqCst) { Outcome::Configured } else { Outcome::Closed })
}
