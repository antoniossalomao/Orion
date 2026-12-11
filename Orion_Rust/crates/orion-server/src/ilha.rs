//! Ilha de desktop como processo filho do `orion.exe` (Windows). O principal manda eventos
//! (`logged`, `context`, `state`) e atende os pedidos dela (`enviar`, `abrir`, `mic`, `live`, `parar`).
//! Protocolo em `orion_island::link`. A ilha só pede; quem envia ao modelo é o núcleo (REGRAS.md).
use crate::janela::Janela;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

type Saida = Arc<Mutex<std::process::ChildStdin>>;

/// Mantém o filho vivo; ao sair da janela principal a ilha também fecha.
pub struct Ilha {
    child: Child,
}

impl Drop for Ilha {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn mandar(saida: &Saida, v: Value) {
    let mut w = saida.lock().unwrap();
    let _ = writeln!(w, "{v}");
    let _ = w.flush();
}

/// Estado mostrado pela ilha: só texto da resposta e aviso; sem voz ao vivo por enquanto.
pub fn estado(status: &str, streaming: bool, answer: Option<&str>, notice: Option<&str>) -> Value {
    json!({"ev":"state","status":status,"streaming":streaming,"answer":answer,"notice":notice,"active":false,"mic":false,"live":false,"attached":[]})
}

/// Abre a ilha. Fora do Windows ela não faz sentido (sem leitura do foco da área de trabalho): devolve `None`.
pub fn abrir(rt: tokio::runtime::Handle, janela: Arc<Janela>, english: bool, desp: Arc<crate::segundo_plano::Despacho>) -> Option<Ilha> {
    if !cfg!(windows) || std::env::var("ORION_ILHA").is_ok_and(|v| v == "0") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe).env(orion_island::CHILD_ENV, "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let saida: Saida = Arc::new(Mutex::new(child.stdin.take()?));
    let stdout = child.stdout.take()?;
    mandar(&saida, json!({"init":{"english":english,"shortcut":"Ctrl Alt Espaço"}}));
    // pedidos da ilha
    {
        let (saida, janela, rt, desp) = (saida.clone(), janela.clone(), rt.clone(), desp.clone());
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                let (saida, janela) = (saida.clone(), janela.clone());
                match v["op"].as_str().unwrap_or("") {
                    "enviar" => {
                        let text = v["arg"]["text"].as_str().unwrap_or("").trim().to_string();
                        if text.is_empty() {
                            continue;
                        }
                        rt.spawn(async move {
                            mandar(&saida, estado("Pensando…", true, None, None));
                            let r = janela.enviar_da_ilha(&text).await;
                            mandar(&saida, match r {
                                Ok(t) => estado("Pronto", false, Some(&t), None),
                                Err(e) => estado("", false, None, Some(&e)),
                            });
                        });
                    }
                    // sem janela principal para trazer à frente a partir daqui; microfone e voz ao vivo ainda são do iced
                    "abrir" => desp.avisar("mostrar"),
                    "mic" | "live" | "parar" => mandar(&saida, estado("", false, None, Some("Voz na ilha ainda não está ligada nesta versão."))),
                    _ => {}
                }
            }
        });
    }
    // contexto do Windows e sessão, vistos a cada 700 ms
    {
        let (saida, janela) = (saida.clone(), janela.clone());
        std::thread::spawn(move || {
            let (mut logado, mut ctx) = (None::<bool>, None::<(bool, bool)>);
            loop {
                let l = janela.logado();
                if logado != Some(l) {
                    logado = Some(l);
                    mandar(&saida, json!({"ev":"logged","value":l}));
                }
                #[cfg(windows)]
                {
                    let c = (orion_platform::desktop_focused().unwrap_or(false), orion_platform::session_locked());
                    if ctx != Some(c) {
                        ctx = Some(c);
                        mandar(&saida, json!({"ev":"context","desktop":c.0,"locked":c.1}));
                    }
                }
                let _ = &mut ctx;
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
        });
    }
    Some(Ilha { child })
}
