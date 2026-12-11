//! Lado do processo principal: abre a janela principal (Dioxus) como processo filho e atende os pedidos
//! dela com o núcleo que já está aberto aqui. Mesmo desenho de `orion_onboarding::host`.
//!
//! O protocolo (operações e formatos) está em [`crate::link`].
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Atende um pedido da janela. `op` e `arg` seguem o protocolo de [`crate::link`].
pub type Handler = Arc<dyn Fn(String, Value) -> BoxFuture<'static, Result<Value, String>> + Send + Sync>;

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
    let mut talked = false;
    for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        talked = true;
        let id = v["id"].as_u64().unwrap_or(0);
        let op = v["op"].as_str().unwrap_or("").to_string();
        let fut = handler(op, v["arg"].clone());
        let stdin = stdin.clone();
        rt.spawn(async move {
            let r = fut.await;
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
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(if !talked && !status.success() { Outcome::NeverOpened } else { Outcome::Closed })
}
