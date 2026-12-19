//! Camadas por cima da janela: pílula da voz ao vivo (topo), painel do módulo de câmera (canto
//! inferior direito) e a luz da câmera (canto superior direito, F18.06). Os componentes da voz e do painel
//! são do `orion-island`; aqui só se pergunta ao principal o que mostrar.
//!
//! Protocolo (fase 2 do núcleo): `overlay_estado` → `{"voice":null|{status,reply,transcript,level},
//! "camera":null|{frame:{…},gesture:null|"OPEN PALM",error:null|"…"},"camera_light":{on,allowed,video}}`;
//! avisos sem resposta: `voz_parar`, `camera_fechar`, `camera_cortar` e `visao_instalar`. O formato do quadro
//! está em `orion_island::model::Frame::from_json`.
//!
//! A luz acende sempre que a webcam está ligada, por qualquer recurso, e some quando ela desliga
//! (REGRAS.md: a câmera só liga por pedido seu). "Cortar" liga a chave geral: nada mais liga até liberar em
//! Configurações › Voz e câmera.
use crate::link::Link;
use dioxus::prelude::*;
use orion_island::model::Frame;
use orion_island::ui::{CameraPanel, VoicePill};
use serde_json::Value;
use std::time::Duration;

pub const CSS: &str = ".ovl-voice{position:absolute;z-index:30;top:10px;left:50%;translate:-50% 0}.ovl-cam{position:absolute;z-index:30;right:16px;bottom:16px}\
.ovl-luz{position:absolute;z-index:31;top:12px;right:16px;display:flex;align-items:center;gap:8px;padding:4px 4px 4px 11px;border-radius:99px;\
background:rgba(8,9,11,.92);border:1px solid rgba(255,255,255,.08);font-size:11.5px;color:var(--ink2,#aab0b8);animation:ovl-luz-in .18s ease-out both}\
.ovl-luz i{width:6px;height:6px;border-radius:50%;background:var(--danger,#f07c88);flex:none}\
.ovl-luz button{border:0;background:transparent;color:var(--mute,#7d838c);font:inherit;padding:3px 9px;border-radius:99px;cursor:pointer}\
.ovl-luz button:hover,.ovl-luz button:focus-visible{color:var(--ink,#e8eaed);background:rgba(255,255,255,.06);outline:none}\
@keyframes ovl-luz-in{from{opacity:0}to{opacity:1}}@media (prefers-reduced-motion:reduce){.ovl-luz{animation:none}}";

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

/// Luz da câmera: só existe enquanto a webcam está ligada.
#[derive(Clone, PartialEq, Debug)]
struct Light {
    video: bool,
}

fn parse_light(v: &Value) -> Option<Light> {
    let l = &v["camera_light"];
    l["on"].as_bool().unwrap_or(false).then(|| Light { video: l["video"].as_bool().unwrap_or(false) })
}

fn light_text(l: &Light, en: bool) -> &'static str {
    match (l.video, en) {
        (true, false) => "Câmera ligada",
        (false, false) => "Câmera ligada para uma foto",
        (true, true) => "Camera on",
        (false, true) => "Camera on for a photo",
    }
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
    let mut light = use_signal(|| None::<Light>);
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
                            let nl = parse_light(&v);
                            let fast = nc.is_some() || nl.is_some();
                            if *cam.peek() != nc {
                                cam.set(nc);
                            }
                            if *light.peek() != nl {
                                light.set(nl);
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
    let (l1, l2, l3, l4) = (link.clone(), link.clone(), link.clone(), link);
    rsx! {
        if let Some(l) = light() {
            div { class: "ovl-luz", role: "status", aria_live: "polite",
                i { aria_hidden: "true" }
                span { "{light_text(&l, en)}" }
                button { title: if en { "Turn the camera off everywhere in Orion" } else { "Desliga a câmera em todo o Orion" },
                    onclick: move |_| { light.set(None); l4.notify("camera_cortar", Value::Null) },
                    if en { "Cut" } else { "Cortar" } }
            }
        }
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
    fn luz_so_aparece_com_a_camera_ligada() {
        assert_eq!(parse_light(&json!({"camera_light":{"on":false,"allowed":true}})), None);
        assert_eq!(parse_light(&json!({})), None);
        let l = parse_light(&json!({"camera_light":{"on":true,"allowed":true,"video":true}})).unwrap();
        assert_eq!(light_text(&l, false), "Câmera ligada");
        let foto = parse_light(&json!({"camera_light":{"on":true,"video":false}})).unwrap();
        assert_eq!(light_text(&foto, true), "Camera on for a photo");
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
