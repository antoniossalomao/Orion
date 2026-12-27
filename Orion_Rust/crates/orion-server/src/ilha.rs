//! Ilha de desktop como processo filho do `orion.exe` (Windows). O principal manda eventos
//! (`logged`, `context`, `state`, `face`, `main_focus`, `hidden`, `camera`, `ao_vivo`) e atende os pedidos dela
//! (`enviar`, `abrir`, `mic`, `live`, `ao_vivo`, `vivo`, `parar`, `face`).
//!
//! F28.14: com a ilha aberta, o modo ao vivo mora nela (bolinha, fase, tempo, Pausar, Encerrar e o cartão);
//! a bolinha avulsa no topo da tela só abre quando não há ilha (fora do Windows ou com `ORION_ILHA=0`).
//! Protocolo em `orion_island::link`. A ilha só pede; quem envia ao modelo é o núcleo (REGRAS.md).
//!
//! A janela principal conversa com a ilha por aqui ([`com_ilha`]): manda o Face ID que está na tela
//! (`ilha_face`), se está em primeiro plano (`ilha_foco`) e o comando da paleta (`ilha_ocultar`).
use crate::janela::Janela;
use orion_main::host::Handler;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

type Saida = Arc<Mutex<std::process::ChildStdin>>;

/// Entrada da ilha aberta (para a janela principal mandar o Face ID e o foco sem passar pelo `Janela`).
static ATIVA: Mutex<Option<Saida>> = Mutex::new(None);

/// Preferência "ocultar a ilha", guardada na pasta de dados (sem segredo).
const ARQUIVO: &str = "ilha.json";

/// A pessoa ocultou a ilha pela paleta?
pub fn oculta(dados: &Path) -> bool {
    std::fs::read_to_string(dados.join(ARQUIVO)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["oculta"].as_bool()).unwrap_or(false)
}

fn guardar_oculta(dados: &Path, valor: bool) -> Result<(), String> {
    std::fs::write(dados.join(ARQUIVO), json!({"oculta":valor}).to_string()).map_err(|e| format!("não foi possível guardar a preferência da ilha: {e}"))
}

/// Manda um evento à ilha, se ela estiver aberta.
fn avisar(v: Value) {
    if let Some(saida) = ATIVA.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        mandar(saida, v);
    }
}

/// A ilha está aberta (o modo ao vivo então aparece nela, não na bolinha avulsa).
pub fn ativa() -> bool {
    ATIVA.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Estado do modo ao vivo para a ilha, já sem as marcas e os tempos (só o que ela mostra).
pub fn ao_vivo(estado: &Value) {
    let mut m = estado.clone();
    m["ev"] = json!("ao_vivo");
    avisar(m);
}

/// A janela principal fechou (fica na bandeja): a ilha volta a aparecer e larga o Face ID.
pub fn janela_fechada() {
    avisar(json!({"ev":"main_focus","value":false}));
    avisar(json!({"ev":"face","face":null}));
}

/// Atende os pedidos da janela principal que são da ilha e passa os outros adiante.
pub fn com_ilha(proximo: Handler, dados: PathBuf) -> Handler {
    Arc::new(move |op: String, arg: Value| {
        let r: Result<Value, String> = match op.as_str() {
            "ilha_face" => {
                // só a fase e os dois textos da ilha; o quadro da câmera fica na janela principal
                let face = arg.get("phase").and_then(Value::as_str).map(|p| json!({"phase":p,"title":crate::janela::s(&arg, "title"),"sub":crate::janela::s(&arg, "sub")}));
                avisar(json!({"ev":"face","face":face}));
                Ok(Value::Null)
            }
            "ilha_foco" => {
                avisar(json!({"ev":"main_focus","value":arg["value"].as_bool().unwrap_or(false)}));
                Ok(Value::Null)
            }
            "ilha_ocultar" => {
                let valor = arg["value"].as_bool().unwrap_or(!oculta(&dados));
                let r = guardar_oculta(&dados, valor);
                avisar(json!({"ev":"hidden","value":valor}));
                r.map(|()| json!({"hidden":valor}))
            }
            _ => return proximo(op, arg),
        };
        Box::pin(async move { r })
    })
}

/// Mantém o filho vivo; ao sair da janela principal a ilha também fecha.
pub struct Ilha {
    child: Child,
}

impl Drop for Ilha {
    fn drop(&mut self) {
        ATIVA.lock().unwrap_or_else(|e| e.into_inner()).take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn mandar(saida: &Saida, v: Value) {
    let mut w = saida.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(w, "{v}");
    let _ = w.flush();
}

/// Estado mostrado pela ilha: texto da resposta e aviso; o estado do microfone vem de [`crate::janela_voz::estado_ilha`].
pub fn estado(status: &str, streaming: bool, answer: Option<&str>, notice: Option<&str>) -> Value {
    json!({"ev":"state","status":status,"streaming":streaming,"answer":answer,"notice":notice,"active":false,"mic":false,"live":false,"attached":[]})
}

/// F18.06: luz da câmera para a ilha, lida do núcleo (mesmo processo). Só o necessário para a luz: ligada
/// e se é vídeo; a ilha nunca recebe quadro nem a chave geral.
fn luz_da_camera() -> Value {
    luz_json(&orion_core::camera_privacy::status())
}

fn luz_json(c: &orion_core::camera_privacy::CameraStatus) -> Value {
    json!({"ev":"camera","on":c.in_use,"video":c.in_use && c.uses.contains(&orion_core::camera_privacy::UseKind::Stream)})
}

/// Atalho da mini barra como está valendo (o padrão ou o que você trocou), no formato da ilha.
fn atalho_da_mini_barra(english: bool) -> String {
    let combo = orion_client::keys::effective("g_mini");
    let texto = combo.split('+').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    let texto = if combo.ends_with("++") { format!("{texto} +") } else { texto };
    if english { texto } else { texto.replace("Space", "Espaço") }
}

/// Abre a ilha. Fora do Windows ela não faz sentido (sem leitura do foco da área de trabalho): devolve `None`.
pub fn abrir(rt: tokio::runtime::Handle, janela: Arc<Janela>, english: bool, desp: Arc<crate::segundo_plano::Despacho>, dados: &Path) -> Option<Ilha> {
    if !cfg!(windows) || std::env::var("ORION_ILHA").is_ok_and(|v| v == "0") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe).env(orion_island::CHILD_ENV, "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let saida: Saida = Arc::new(Mutex::new(child.stdin.take()?));
    let stdout = child.stdout.take()?;
    mandar(&saida, json!({"init":{"english":english,"shortcut":atalho_da_mini_barra(english)}}));
    if oculta(dados) {
        mandar(&saida, json!({"ev":"hidden","value":true}));
    }
    *ATIVA.lock().unwrap_or_else(|e| e.into_inner()) = Some(saida.clone());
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
                    "abrir" => desp.avisar("mostrar"),
                    // toque no Face ID da ilha: a janela principal começa ou cancela a leitura
                    "face" => desp.avisar("face"),
                    // microfone: clique grava, outro clique transcreve e envia como se fosse digitado
                    "mic" => {
                        rt.spawn(async move {
                            if janela.audio_ativo().await == Some(false) {
                                match janela.voz_gravar(false).await {
                                    Ok(r) => {
                                        let text = r["text"].as_str().unwrap_or("").trim().to_string();
                                        if text.is_empty() {
                                            return mandar(&saida, estado("", false, None, Some("Não ouvi nada.")));
                                        }
                                        mandar(&saida, estado("Pensando…", true, None, None));
                                        mandar(&saida, match janela.enviar_da_ilha(&text).await {
                                            Ok(t) => estado("Pronto", false, Some(&t), None),
                                            Err(e) => estado("", false, None, Some(&e)),
                                        });
                                    }
                                    Err(e) => mandar(&saida, estado("", false, None, Some(&e))),
                                }
                            } else if let Err(e) = janela.voz_gravar(true).await {
                                mandar(&saida, estado("", false, None, Some(&e)));
                            }
                        });
                    }
                    "live" => {
                        rt.spawn(async move {
                            if let Err(e) = janela.voz_ao_vivo().await {
                                mandar(&saida, estado("", false, None, Some(&e)));
                            }
                        });
                    }
                    "parar" => {
                        rt.spawn(async move {
                            let _ = janela.voz_parar().await;
                        });
                    }
                    // F28.14: Pausar, Continuar, Encerrar, Aprovar e Negar na ilha (aprovar só por botão)
                    "vivo" => {
                        let arg = v["arg"].clone();
                        rt.spawn(async move { crate::sobreposicoes::pedido_da_pilula(&janela, &arg).await });
                    }
                    // F28: o botão da ilha abre ou encerra o modo ao vivo (gesto seu)
                    "ao_vivo" => {
                        rt.spawn(async move {
                            if let Err(e) = janela.api.post("/ao-vivo/alternar", json!({})).await {
                                mandar(&saida, estado("", false, None, Some(&e)));
                            }
                        });
                    }
                    _ => {}
                }
            }
        });
    }
    // estado do microfone e da voz ao vivo, a cada 500 ms (só manda quando muda)
    {
        let (saida, janela) = (saida.clone(), janela.clone());
        rt.spawn(async move {
            let mut ultimo = Value::Null;
            loop {
                if janela.logado() {
                    let a = janela.audio().await;
                    let e = crate::janela_voz::estado_ilha(&a);
                    let chave = json!([e["status"], e["mic"], e["live"], e["notice"], e["answer"]]);
                    if chave != ultimo {
                        // não apaga a resposta de uma pergunta digitada quando o áudio está parado
                        if e["active"] == true || ultimo[1] == true || ultimo[2] == true {
                            mandar(&saida, e);
                        }
                        ultimo = chave;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        });
    }
    // F18.06: luz da câmera, vista a cada 250 ms (só manda quando muda). Vale antes do login também, porque o
    // Face ID liga a webcam na tela de entrada (REGRAS.md: a câmera só liga por pedido seu, e cada uso fica registrado).
    {
        let saida = saida.clone();
        std::thread::spawn(move || {
            let mut ultima = Value::Null;
            loop {
                let luz = luz_da_camera();
                if luz != ultima {
                    mandar(&saida, luz.clone());
                    ultima = luz;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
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

#[cfg(test)]
mod tests {
    #[test]
    fn luz_da_ilha_segue_o_uso_da_camera() {
        use orion_core::camera_privacy::{CameraStatus, UseKind};
        use orion_island::link::{parse_incoming, Incoming};
        let apagada = super::luz_json(&CameraStatus { allowed: true, in_use: false, uses: vec![] });
        assert_eq!(apagada, serde_json::json!({"ev":"camera","on":false,"video":false}));
        let video = super::luz_json(&CameraStatus { allowed: true, in_use: true, uses: vec![UseKind::Photo, UseKind::Stream] });
        assert_eq!(video, serde_json::json!({"ev":"camera","on":true,"video":true}));
        let foto = super::luz_json(&CameraStatus { allowed: true, in_use: true, uses: vec![UseKind::Photo] });
        // o protocolo da ilha entende o que o principal manda
        assert!(matches!(parse_incoming(&video.to_string()), Some(Incoming::Camera(l)) if l.on && l.video));
        assert!(matches!(parse_incoming(&foto.to_string()), Some(Incoming::Camera(l)) if l.on && !l.video));
        assert!(matches!(parse_incoming(&apagada.to_string()), Some(Incoming::Camera(l)) if !l.on));
    }

    #[test]
    fn atalho_da_ilha_segue_o_atalho_em_vigor() {
        assert_eq!(super::atalho_da_mini_barra(false), "Ctrl Alt Espaço");
        assert_eq!(super::atalho_da_mini_barra(true), "Ctrl Alt Space");
    }
}
