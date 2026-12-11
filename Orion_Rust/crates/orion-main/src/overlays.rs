//! Camadas por cima da janela: pílula da voz ao vivo (topo) e painel do módulo de câmera (canto
//! inferior direito). Os componentes são do `orion-island`; aqui só se pergunta ao principal o que mostrar.
//!
//! Protocolo (fase 2 do núcleo): `overlay_estado` → `{"voice":null|{status,reply,transcript,level},
//! "camera":null|{frame:{…},gesture:null|"OPEN PALM",error:null|"…"}}`; avisos sem resposta:
//! `voz_parar`, `camera_fechar` e `visao_instalar`. O formato do quadro está em `orion_island::model::Frame::from_json`.
use crate::link::Link;
use dioxus::prelude::*;
use orion_island::model::Frame;
use orion_island::ui::{CameraPanel, VoicePill};
use serde_json::Value;
use std::time::Duration;

pub const CSS: &str = ".ovl-voice{position:absolute;z-index:30;top:10px;left:50%;translate:-50% 0}.ovl-cam{position:absolute;z-index:30;right:16px;bottom:16px}";

#[derive(Clone, PartialEq)]
struct Voice {
    status: String,
    reply: Option<String>,
    transcript: Option<String>,
    level: f64,
}

#[derive(Clone, PartialEq)]
struct Cam {
    frame: Option<Frame>,
    gesture: Option<String>,
    error: Option<String>,
}

fn text(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().filter(|s| !s.is_empty()).map(String::from)
}

fn parse(v: &Value) -> (Option<Voice>, Option<Cam>) {
    let voice = v["voice"].is_object().then(|| Voice { status: text(&v["voice"], "status").unwrap_or_default(), reply: text(&v["voice"], "reply"), transcript: text(&v["voice"], "transcript"), level: v["voice"]["level"].as_f64().unwrap_or(0.0) });
    let cam = v["camera"].is_object().then(|| Cam { frame: v["camera"]["frame"].is_object().then(|| Frame::from_json(&v["camera"]["frame"])), gesture: text(&v["camera"], "gesture"), error: text(&v["camera"], "error") });
    (voice, cam)
}

#[component]
pub fn Overlays(link: Link, en: bool) -> Element {
    let mut voice = use_signal(|| None::<Voice>);
    let mut cam = use_signal(|| None::<Cam>);
    {
        let link = link.clone();
        use_future(move || {
            let link = link.clone();
            async move {
                loop {
                    let wait = match link.call("overlay_estado", Value::Null).await {
                        Ok(v) => {
                            let (nv, nc) = parse(&v);
                            // só escreve quando mudou, para não redesenhar a janela à toa
                            if *voice.peek() != nv {
                                voice.set(nv);
                            }
                            let fast = nc.is_some();
                            if *cam.peek() != nc {
                                cam.set(nc);
                            }
                            if fast {
                                120
                            } else {
                                500
                            }
                        }
                        Err(_) => 2000,
                    };
                    tokio::time::sleep(Duration::from_millis(wait)).await;
                }
            }
        });
    }
    let (l1, l2, l3) = (link.clone(), link.clone(), link);
    rsx! {
        if let Some(v) = voice() {
            div { class: "ovl-voice", VoicePill { status: v.status, reply: v.reply, transcript: v.transcript, level: v.level, en, on_close: move |_| l1.notify("voz_parar", Value::Null) } }
        }
        if let Some(c) = cam() {
            div { class: "ovl-cam",
                CameraPanel { frame: c.frame, error: c.error, gesture: c.gesture, en,
                    on_close: move |_| l2.notify("camera_fechar", Value::Null),
                    on_install: { let l = l3.clone(); move |_| l.notify("visao_instalar", Value::Null) } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn estado_vazio_nao_mostra_nada() {
        let (v, c) = parse(&json!({"voice":null,"camera":null}));
        assert!(v.is_none() && c.is_none());
    }

    #[test]
    fn voz_e_camera_do_principal() {
        let (v, c) = parse(&json!({"voice":{"status":"speaking","reply":"Oi","level":0.4},"camera":{"gesture":"OPEN PALM","frame":{"w":640,"h":480}}}));
        let v = v.unwrap();
        assert_eq!((v.status.as_str(), v.reply.as_deref()), ("speaking", Some("Oi")));
        let c = c.unwrap();
        assert_eq!(c.gesture.as_deref(), Some("OPEN PALM"));
        assert_eq!(c.frame.map(|f| f.w), Some(640));
    }
}
