//! Camadas por cima da janela: pílula da voz ao vivo (topo), painel do módulo de câmera (canto
//! inferior direito) e a luz da câmera (canto superior direito, F18.06). Os componentes da voz e do painel
//! são do `orion-island`; aqui só se pergunta ao principal o que mostrar.
//!
//! Protocolo (fase 2 do núcleo): `overlay_estado` → `{"voice":null|{status,reply,transcript,level},"mic":null|{status,level},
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
@keyframes ovl-luz-in{from{opacity:0}to{opacity:1}}@media (prefers-reduced-motion:reduce){.ovl-luz,.ovl-meet{animation:none}}\
.ovl-rec{position:absolute;z-index:31;top:12px;left:16px;display:flex;align-items:center;gap:8px;padding:4px 4px 4px 11px;border-radius:99px;\
background:rgba(8,9,11,.92);border:1px solid rgba(255,255,255,.08);font-size:11.5px;color:var(--ink2,#aab0b8);font-variant-numeric:tabular-nums}\
.ovl-rec i{width:7px;height:7px;border-radius:50%;background:var(--danger,#f07c88);flex:none}.ovl-rec .dim{color:var(--mute,#7d838c)}\
.ovl-rec button,.ovl-meet button{border:0;background:transparent;color:var(--ink2,#aab0b8);font:inherit;padding:4px 10px;border-radius:99px;cursor:pointer}\
.ovl-rec button:hover,.ovl-rec button:focus-visible,.ovl-meet button:hover,.ovl-meet button:focus-visible{color:var(--ink,#e8eaed);background:rgba(255,255,255,.07);outline:none}\
.ovl-meet{position:absolute;z-index:31;left:16px;bottom:16px;width:min(340px,calc(100vw - 32px));padding:14px 14px 10px;border-radius:14px;\
background:rgba(8,9,11,.96);border:1px solid rgba(255,255,255,.09);box-shadow:0 18px 50px -14px #000;font-size:12.5px;color:var(--ink2,#aab0b8);animation:ovl-luz-in .18s ease-out both}\
.ovl-meet b{display:block;font-weight:500;font-size:13.5px;color:var(--ink,#e8eaed);margin-bottom:4px}.ovl-meet p{margin:0 0 10px;line-height:1.5}\
.ovl-meet .row{display:flex;flex-wrap:wrap;gap:4px;margin:0 -4px}.ovl-meet button.main{color:var(--ink,#e8eaed);background:rgba(255,255,255,.08)}\
.ovl-meet .err{color:#f0a3a3}.ovl-meet .dim{color:var(--mute,#7d838c)}";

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

/// Ditado em andamento no núcleo, para o botão de microfone.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Dictation {
    /// `starting`, `recording`, `transcribing`, `done`, `stopped`, `error` ou vazio (nenhum ditado).
    pub status: String,
    /// Volume do microfone, de 0 a 1.
    pub level: f64,
}

pub static DICTATION: GlobalSignal<Dictation> = Signal::global(Dictation::default);

fn parse_dictation(v: &Value) -> Dictation {
    let status = v["mic"]["status"].as_str().unwrap_or("").to_string();
    let level = if status == "recording" { v["mic"]["level"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) } else { 0.0 };
    // duas casas bastam para o anel e evitam redesenhar por ruído
    Dictation { status, level: (level * 100.0).round() / 100.0 }
}

/// Volume do ditado em `--mic` (0 a 1), que os botões de microfone ligados usam no anel. Fica à parte para
/// que cada leitura mude só esta linha, não o compositor.
#[component]
pub fn MicLevel() -> Element {
    let level = DICTATION.read().level;
    rsx! { style { ":root{{--mic:{level}}}" } }
}

/// Reunião (F20.06), de `overlay_estado.reuniao` (`GET /reunioes`): sugestão de gravar, gravação em
/// andamento e a ata da última gravação. Gravar e gerar a ata são sempre clique seu.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Reuniao {
    app: String,
    sugerir: bool,
    /// `(segundos, com o som do computador)`.
    gravando: Option<(f64, bool)>,
    /// `(arquivo, segundos)` da última gravação.
    gravada: Option<(String, f64)>,
    ata: String,
    passo: String,
    ata_arquivo: String,
    erro: String,
    pode_local: bool,
    pode_nuvem: bool,
    transcricao_sai: bool,
}

pub fn parse_reuniao(v: &Value) -> Option<Reuniao> {
    let r = &v["reuniao"];
    if !r.is_object() {
        return None;
    }
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let m = Reuniao {
        app: r["reuniao"]["app"].as_str().map(String::from).or_else(|| r["gravando"]["app"].as_str().map(String::from)).unwrap_or_default(),
        sugerir: r["sugerir"].as_bool().unwrap_or(false),
        gravando: r["gravando"].is_object().then(|| (r["gravando"]["segundos"].as_f64().unwrap_or(0.0), r["gravando"]["com_sistema"].as_bool().unwrap_or(false))),
        gravada: r["gravada"].is_object().then(|| (s(&r["gravada"], "arquivo"), r["gravada"]["segundos"].as_f64().unwrap_or(0.0))),
        ata: s(&r["ata"], "estado"),
        passo: s(&r["ata"], "passo"),
        ata_arquivo: s(&r["ata"], "arquivo"),
        erro: s(&r["ata"], "erro"),
        pode_local: r["pode"]["local"].as_bool().unwrap_or(false),
        pode_nuvem: r["pode"]["nuvem"].as_bool().unwrap_or(false),
        transcricao_sai: r["pode"]["transcricao_sai"].as_bool().unwrap_or(true),
    };
    (m.sugerir || m.gravando.is_some() || m.gravada.is_some()).then_some(m)
}

/// `12:34` ou `1:02:03`.
pub fn tempo(segundos: f64) -> String {
    let s = segundos.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Começa a gravar a reunião (paleta ou cartão): é o seu clique.
pub fn gravar_reuniao(link: Link, en: bool, avisar: impl FnOnce(String) + 'static) {
    dioxus::core::spawn_forever(async move {
        match link.call("reuniao_gravar", Value::Null).await {
            Ok(_) => avisar(if en { "Recording the meeting. The red pill shows the time; Stop ends it." } else { "Gravando a reunião. A pílula vermelha mostra o tempo; Parar encerra." }.into()),
            Err(e) => avisar(e),
        }
    });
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
    let mut reuniao = use_signal(|| None::<Reuniao>);
    let mut aviso = use_signal(|| None::<String>);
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
                            let nd = parse_dictation(&v);
                            // o nível só parece vivo com leitura rápida
                            let fast = nc.is_some() || nl.is_some() || voice.peek().is_some() || matches!(nd.status.as_str(), "starting" | "recording" | "transcribing");
                            if *DICTATION.peek() != nd {
                                *DICTATION.write() = nd;
                            }
                            if *cam.peek() != nc {
                                cam.set(nc);
                            }
                            if *light.peek() != nl {
                                light.set(nl);
                            }
                            let nr = parse_reuniao(&v);
                            if *reuniao.peek() != nr {
                                reuniao.set(nr);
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
    let (l1, l2, l3, l4) = (link.clone(), link.clone(), link.clone(), link.clone());
    // pedido de reunião: espera a resposta para mostrar o erro no cartão, se houver
    let pedir = move |op: &'static str, arg: Value| {
        let link = link.clone();
        aviso.set(None);
        dioxus::core::spawn_forever(async move {
            if let Err(e) = link.call(op, arg).await {
                aviso.set(Some(e));
            }
        });
    };
    let tr = move |pt: &'static str, e: &'static str| if en { e } else { pt };
    rsx! {
        MicLevel {}
        if let Some(r) = reuniao() {
            if let Some((seg, sistema)) = r.gravando {
                div { class: "ovl-rec", role: "status", aria_live: "polite",
                    i { aria_hidden: "true" }
                    span { {tr("Gravando reunião", "Recording meeting")} " · {tempo(seg)}" }
                    if !sistema { span { class: "dim", {tr("só o microfone", "microphone only")} } }
                    button { onclick: { let mut p = pedir.clone(); move |_| p("reuniao_parar", Value::Null) }, {tr("Parar", "Stop")} }
                }
            }
            if r.sugerir {
                div { class: "ovl-meet", role: "dialog", aria_label: tr("Reunião em andamento", "Meeting in progress"),
                    b { {tr("Reunião no ", "Meeting on ")} "{r.app}" }
                    p { {tr("Gravar o microfone e o som do computador para gerar a ata depois? Nada é gravado sem o seu clique.", "Record the microphone and computer sound to write the minutes later? Nothing is recorded without your click.")} }
                    if let Some(e) = aviso() { p { class: "err", "{e}" } }
                    div { class: "row",
                        button { class: "main", onclick: { let mut p = pedir.clone(); move |_| p("reuniao_gravar", Value::Null) }, {tr("Gravar", "Record")} }
                        button { onclick: { let mut p = pedir.clone(); move |_| p("reuniao_dispensar", Value::Null) }, {tr("Agora não", "Not now")} }
                    }
                }
            } else if let Some((arquivo, seg)) = r.gravada.clone() {
                div { class: "ovl-meet", role: "dialog", aria_label: tr("Gravação da reunião", "Meeting recording"),
                    match r.ata.as_str() {
                        "gerando" => rsx! {
                            b { {tr("Gerando a ata", "Writing the minutes")} }
                            p { class: "dim", "{r.passo}" }
                        },
                        "pronta" => rsx! {
                            b { {tr("Ata pronta", "Minutes ready")} }
                            p { "{r.ata_arquivo}" span { class: "dim", {tr(" em Documentos/Orion/Reuniões. Confira antes de mandar a alguém.", " in Documents/Orion/Reuniões. Check it before sending it to anyone.")} } }
                            div { class: "row",
                                button { class: "main", onclick: { let mut p = pedir.clone(); move |_| p("reuniao_pasta", Value::Null) }, {tr("Abrir pasta", "Open folder")} }
                                button { onclick: { let mut p = pedir.clone(); move |_| p("reuniao_esquecer", Value::Null) }, {tr("Fechar", "Close")} }
                            }
                        },
                        _ => rsx! {
                            b { {tr("Gravação salva", "Recording saved")} " · {tempo(seg)}" }
                            p { "{arquivo}" }
                            if r.ata == "falhou" { p { class: "err", "{r.erro}" } }
                            if r.pode_nuvem {
                                p { class: "dim", { if r.transcricao_sai { tr("Com a nuvem, o áudio vai ao provedor de transcrição e a transcrição ao modelo.", "With the cloud, the audio goes to the transcription provider and the transcript to the model.") } else { tr("Com a nuvem, só a transcrição vai ao modelo; o áudio fica aqui.", "With the cloud, only the transcript goes to the model; the audio stays here.") } } }
                            }
                            div { class: "row",
                                if r.pode_local { button { class: "main", onclick: { let mut p = pedir.clone(); move |_| p("reuniao_ata", serde_json::json!({"onde":"local"})) }, {tr("Gerar ata no computador", "Write minutes on this PC")} } }
                                if r.pode_nuvem { button { class: if r.pode_local { "" } else { "main" }, onclick: { let mut p = pedir.clone(); move |_| p("reuniao_ata", serde_json::json!({"onde":"nuvem"})) }, {tr("Gerar ata com a nuvem", "Write minutes with the cloud")} } }
                                button { onclick: { let mut p = pedir.clone(); move |_| p("reuniao_pasta", Value::Null) }, {tr("Abrir pasta", "Open folder")} }
                                button { onclick: { let mut p = pedir.clone(); move |_| p("reuniao_esquecer", Value::Null) }, {tr("Fechar", "Close")} }
                            }
                            if !r.pode_local && !r.pode_nuvem { p { class: "dim", {tr("Para a ata, instale o Whisper e o modelo local em Modelos, ou configure um modelo da nuvem.", "For the minutes, install Whisper and the local model in Models, or set up a cloud model.")} } }
                            if let Some(e) = aviso() { p { class: "err", "{e}" } }
                        },
                    }
                }
            }
        }
        if let Some(l) = light() {
            div { class: "ovl-luz", role: "status", aria_live: "polite",
                i { aria_hidden: "true" }
                span { "{light_text(&l, en)}" }
                button { title: if en { "Turn the camera off everywhere in Orion" } else { "Desliga a câmera em todo o Orion" },
                    onclick: move |_| { light.set(None); crate::lista::tell(&l4, "camera_cortar", Value::Null) },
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
                    on_install: { let l = l3.clone(); move |_| crate::lista::tell(&l, "visao_instalar", Value::Null) } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reuniao_so_aparece_com_algo_a_mostrar() {
        assert_eq!(parse_reuniao(&json!({})), None);
        assert_eq!(parse_reuniao(&json!({"reuniao":{"deteccao":true,"reuniao":null,"sugerir":false,"gravando":null,"gravada":null,"ata":{"estado":"nenhuma"}}})), None);
        let r = parse_reuniao(&json!({"reuniao":{"reuniao":{"app":"Zoom"},"sugerir":true,"gravando":null,"gravada":null,"ata":{"estado":"nenhuma"},"pode":{"local":true}}})).unwrap();
        assert!(r.sugerir && r.app == "Zoom" && r.pode_local && !r.pode_nuvem);
        let g = parse_reuniao(&json!({"reuniao":{"sugerir":false,"gravando":{"app":"Reunião","segundos":75.4,"com_sistema":true},"gravada":null,"ata":{"estado":"nenhuma"}}})).unwrap();
        assert_eq!(g.gravando, Some((75.4, true)));
        assert_eq!(tempo(75.4), "01:15");
        assert_eq!(tempo(3725.0), "1:02:05");
    }

    #[test]
    fn ditado_traz_estado_e_volume() {
        assert_eq!(parse_dictation(&json!({"mic":null})), Dictation::default());
        assert_eq!(parse_dictation(&json!({"mic":{"status":"recording","level":0.4567}})), Dictation { status: "recording".into(), level: 0.46 });
        assert_eq!(parse_dictation(&json!({"mic":{"status":"done","level":0.9}})).level, 0.0, "sem gravação, sem anel");
    }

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
