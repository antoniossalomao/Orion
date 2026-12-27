//! Protocolo da ilha (processo filho) com o processo principal: uma linha JSON por mensagem.
//!
//! Principal → ilha: `{"init":{…}}` na primeira linha (`english`, `shortcut`) e depois eventos
//! `{"ev":"logged","value":bool}`, `{"ev":"context","desktop":bool,"locked":bool}`, `{"ev":"focus","value":bool}`,
//! `{"ev":"wake"}`, `{"ev":"collapse"}`, `{"ev":"state",…}` (ver [`State`]),
//! `{"ev":"face","face":{"phase":"reading","title":"…","sub":"…"}|null}` (ver [`FaceView`]),
//! `{"ev":"main_focus","value":bool}` (janela principal em primeiro plano), `{"ev":"hidden","value":bool}` e
//! `{"ev":"camera","on":bool,"video":bool}` (luz da câmera, F18.06; ver [`CameraLight`]).
//! Ilha → principal: `{"op":"enviar","arg":{"text":"…"}}`, `mic`, `live`, `ao_vivo` (modo ao vivo, F28), `parar`, `abrir` (janela principal)
//! e `face` (toque na ilha do Face ID: começa ou cancela a leitura na janela principal).
use crate::model::{Event, FacePhase};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

/// O que a ilha mostra do núcleo: estado da voz, a última resposta e os anexos do compositor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub status: String,
    /// Microfone ou voz ao vivo ligados.
    pub active: bool,
    pub streaming: bool,
    pub mic: bool,
    pub live: bool,
    pub answer: Option<String>,
    pub notice: Option<String>,
    pub attached: Vec<String>,
}

impl State {
    pub fn from_json(v: &Value) -> Self {
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        let flag = |k: &str| v[k].as_bool().unwrap_or(false);
        Self {
            status: v["status"].as_str().unwrap_or("").into(),
            active: flag("active"),
            streaming: flag("streaming"),
            mic: flag("mic"),
            live: flag("live"),
            answer: text("answer"),
            notice: text("notice"),
            attached: v["attached"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default(),
        }
    }
}

/// O Face ID como a janela principal o mostra: fase e textos já no idioma da pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceView {
    pub phase: FacePhase,
    pub title: String,
    pub sub: String,
}

impl FaceView {
    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self { phase: FacePhase::parse(v["phase"].as_str()?)?, title: v["title"].as_str().unwrap_or("Face ID").into(), sub: v["sub"].as_str().unwrap_or("").into() })
    }
}

/// Luz da câmera na ilha (F18.06): acesa só enquanto a webcam está ligada, em qualquer modo da ilha.
/// (REGRAS.md: a câmera só liga por pedido seu, e cada uso fica registrado.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CameraLight {
    pub on: bool,
    /// Vídeo ao vivo (Face ID, módulo de câmera); `false` com a luz acesa é uma foto.
    pub video: bool,
}

impl CameraLight {
    pub fn from_json(v: &Value) -> Self {
        let on = v["on"].as_bool().unwrap_or(false);
        Self { on, video: on && v["video"].as_bool().unwrap_or(false) }
    }

    /// Texto da luz para o leitor de tela e a dica do mouse; `None` com a câmera desligada.
    pub fn label(self, en: bool) -> Option<&'static str> {
        self.on.then_some(match (self.video, en) {
            (true, false) => "Câmera ligada",
            (false, false) => "Câmera ligada para uma foto",
            (true, true) => "Camera on",
            (false, true) => "Camera on for a photo",
        })
    }
}

/// Mensagem do principal já interpretada.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Desk(Event),
    State(State),
    Face(Option<FaceView>),
    Camera(CameraLight),
    /// F28: estado da sessão do modo ao vivo (o mesmo da bolinha avulsa), mostrado na própria ilha.
    Live(Box<crate::overlay::LiveState>),
}

pub fn parse_incoming(line: &str) -> Option<Incoming> {
    parse_value(&serde_json::from_str(line.trim()).ok()?)
}

fn parse_value(v: &Value) -> Option<Incoming> {
    Some(match v["ev"].as_str()? {
        "logged" => Incoming::Desk(Event::Logged(v["value"].as_bool()?)),
        "context" => Incoming::Desk(Event::Context { desktop: v["desktop"].as_bool()?, locked: v["locked"].as_bool()? }),
        "focus" => Incoming::Desk(Event::Focus(v["value"].as_bool()?)),
        "wake" => Incoming::Desk(Event::Wake),
        "collapse" => Incoming::Desk(Event::Collapse),
        "state" => Incoming::State(State::from_json(v)),
        "face" => Incoming::Face(FaceView::from_json(&v["face"])),
        "main_focus" => Incoming::Desk(Event::MainFocus(v["value"].as_bool()?)),
        "hidden" => Incoming::Desk(Event::Hidden(v["value"].as_bool()?)),
        "camera" => Incoming::Camera(CameraLight::from_json(v)),
        "ao_vivo" => Incoming::Live(Box::new(crate::overlay::parse_live(v))),
        _ => return None,
    })
}

/// Pedido da ilha ao principal (não espera resposta: o estado volta em `state`).
pub fn notify(op: &str, arg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", json!({"id":0,"op":op,"arg":arg}));
    let _ = out.flush();
}

/// Lê a linha `init` e passa a entregar as mensagens seguintes por um canal.
pub fn connect() -> Result<(Value, UnboundedReceiver<Incoming>), String> {
    let stdin = std::io::stdin();
    let mut first = String::new();
    stdin.lock().read_line(&mut first).map_err(|e| e.to_string())?;
    let init: Value = serde_json::from_str(first.trim()).map_err(|e| e.to_string())?;
    let init = init.get("init").cloned().ok_or("falta a linha init")?;
    let (tx, rx) = unbounded_channel();
    // `json_lines` pula linha que não é UTF-8 nem JSON; com `lines()` uma linha estranha encerrava a leitura
    // e a ilha parava de receber eventos calada
    std::thread::spawn(move || {
        for v in orion_ui::ipc::json_lines(std::io::stdin().lock()) {
            if let Some(m) = parse_value(&v) {
                if tx.send(m).is_err() {
                    break;
                }
            }
        }
    });
    Ok((init, rx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eventos_do_principal() {
        assert_eq!(parse_incoming(r#"{"ev":"wake"}"#), Some(Incoming::Desk(Event::Wake)));
        assert_eq!(parse_incoming(r#"{"ev":"context","desktop":false,"locked":true}"#), Some(Incoming::Desk(Event::Context { desktop: false, locked: true })));
        assert_eq!(parse_incoming(r#"{"ev":"logged","value":true}"#), Some(Incoming::Desk(Event::Logged(true))));
        assert_eq!(parse_incoming(r#"{"ev":"main_focus","value":true}"#), Some(Incoming::Desk(Event::MainFocus(true))));
        assert_eq!(parse_incoming(r#"{"ev":"hidden","value":false}"#), Some(Incoming::Desk(Event::Hidden(false))));
        assert_eq!(
            parse_incoming(r#"{"ev":"face","face":{"phase":"reading","title":"Face ID","sub":"Olhe para a câmera"}}"#),
            Some(Incoming::Face(Some(FaceView { phase: FacePhase::Reading, title: "Face ID".into(), sub: "Olhe para a câmera".into() })))
        );
        assert_eq!(parse_incoming(r#"{"ev":"face","face":null}"#), Some(Incoming::Face(None)));
        assert!(parse_incoming(r#"{"ev":"nada"}"#).is_none());
        assert!(parse_incoming("lixo").is_none());
    }

    #[test]
    fn luz_da_camera() {
        let Some(Incoming::Camera(l)) = parse_incoming(r#"{"ev":"camera","on":true,"video":true}"#) else { panic!() };
        assert_eq!(l.label(false), Some("Câmera ligada"));
        let Some(Incoming::Camera(foto)) = parse_incoming(r#"{"ev":"camera","on":true}"#) else { panic!() };
        assert_eq!(foto.label(true), Some("Camera on for a photo"));
        // desligada não acende, mesmo que o vídeo venha marcado
        let Some(Incoming::Camera(off)) = parse_incoming(r#"{"ev":"camera","on":false,"video":true}"#) else { panic!() };
        assert_eq!(off, CameraLight::default());
        assert_eq!(off.label(false), None);
    }

    #[test]
    fn estado_com_campos_ausentes() {
        let Some(Incoming::State(s)) = parse_incoming(r#"{"ev":"state","status":"Pensando…","streaming":true,"attached":["a.md"]}"#) else { panic!() };
        assert!(s.streaming && !s.active);
        assert_eq!(s.attached, vec!["a.md"]);
        assert_eq!(s.answer, None);
    }
}
