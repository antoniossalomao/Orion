//! Lado do processo principal: abre a janela principal (Dioxus) como processo filho e atende os pedidos
//! dela com o núcleo que já está aberto aqui. Mesmo desenho de `orion_onboarding::host`.
//!
//! O protocolo (operações e formatos) está em [`crate::link`].
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Atende um pedido da janela. `op` e `arg` seguem o protocolo de [`crate::link`].
pub type Handler = orion_ui::ipc::Handler;

/// Como a janela terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A janela abriu e foi fechada pela pessoa.
    Closed,
    /// O filho caiu antes de falar com o principal (WebView2 ausente, por exemplo): quem chamou pode abrir a interface anterior.
    NeverOpened,
}

/// Abre a janela e só volta quando ela fecha. Bloqueia a thread que chama; os pedidos rodam em `rt`.
/// `init` é a primeira linha (usuário, idioma, Face ID, conversas, projetos e valores das Configurações).
pub fn run(init: Value, rt: tokio::runtime::Handle, handler: Handler) -> Result<Outcome, String> {
    run_with(init, rt, handler, None)
}

/// Como [`run`], mas também empurra para a janela os avisos de `events` (atalhos, bandeja, ilha).
pub fn run_with(init: Value, rt: tokio::runtime::Handle, handler: Handler, events: Option<std::sync::mpsc::Receiver<Value>>) -> Result<Outcome, String> {
    let exe = std::env::current_exe().map_err(|e| format!("não foi possível localizar o Orion: {e}"))?;
    let mut child = Command::new(exe)
        .env(crate::CHILD_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("não foi possível abrir a janela principal: {e}"))?;
    let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or("sem stdin do filho")?));
    let stdout = child.stdout.take().ok_or("sem stdout do filho")?;
    {
        let mut w = stdin.lock().unwrap();
        let _ = writeln!(w, "{}", json!({"init": init}));
        let _ = w.flush();
    }
    if let Some(rx) = events {
        let stdin = stdin.clone();
        std::thread::spawn(move || {
            while let Ok(ev) = rx.recv() {
                let mut w = stdin.lock().unwrap();
                if writeln!(w, "{ev}").and_then(|()| w.flush()).is_err() {
                    break;
                }
            }
        });
    }
    // um pânico no pedido vira erro na janela em vez de deixar o pedido sem resposta para sempre
    let served = orion_ui::ipc::serve_requests(std::io::BufReader::new(stdout), stdin, &rt, &handler, Arc::new(|_, _| {}));
    let talked = served.talked;
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(if !talked && !status.success() { Outcome::NeverOpened } else { Outcome::Closed })
}
