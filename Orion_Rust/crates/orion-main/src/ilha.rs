//! A ilha de desktop vista da janela principal. Com ela aberta (Windows), a verificação do Face ID sai do
//! topo da janela e aparece na ilha; a ilha some enquanto o Orion está em foco; e a paleta (Ctrl K) tem
//! "Ocultar a ilha" / "Mostrar a ilha". Quem fala com a ilha é o principal (`orion-server/src/ilha.rs`):
//! `ilha_face {phase,title,sub}` (ou `{}` sem verificação), `ilha_foco {value}` e `ilha_ocultar {value}`.
//! (REGRAS.md: o Face ID é opt-in e a senha continua como alternativa; a leitura segue nesta janela.)
use crate::link::Link;
use crate::model::{FaceState, Phase};
use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::{use_wry_event_handler, window};
use dioxus::prelude::*;
use serde_json::{json, Value};

/// `None`: sem ilha de desktop (fora do Windows, `ORION_ILHA=0` ou prévia); `Some(oculta)` com ela aberta.
pub static DESK: GlobalSignal<Option<bool>> = Signal::global(|| None);

/// Lê do `init` se a ilha de desktop está aberta e se a pessoa a ocultou.
pub fn init(v: &Value) {
    *DESK.write() = (v["desk_island"].as_bool() == Some(true)).then(|| v["island_hidden"].as_bool().unwrap_or(false));
}

/// O Face ID vai para a ilha de desktop (e sai do topo da janela)?
pub fn active() -> bool {
    DESK.read().is_some()
}

/// O que a ilha mostra do Face ID: `None` quando não há verificação na tela.
/// Na entrada aparece a pílula (Face ID cadastrado); fora dela, só durante uma leitura.
pub fn face_view(face: &FaceState, login: bool, available: bool, who: &str, en: bool) -> Option<(Phase, String, String)> {
    if !(login && available || face.phase != Phase::Standby) {
        return None;
    }
    let (title, sub) = face.texts(who, en);
    Some((face.phase, title, sub))
}

fn phase_key(p: Phase) -> &'static str {
    p.class()
}

/// Manda ao principal o Face ID da tela sempre que ele muda.
pub fn report_face(link: &Link, view: Option<&(Phase, String, String)>) {
    let arg = match view {
        Some((p, title, sub)) => json!({"phase":phase_key(*p),"title":title,"sub":sub}),
        None => json!({}),
    };
    link.notify("ilha_face", arg);
}

/// Avisa o principal quando esta janela ganha ou perde o foco (a ilha some com o Orion em primeiro plano).
pub fn use_focus_report(link: Link) {
    let id = window().id();
    // a janela abre já em foco e o evento de foco não chega: sem este aviso a ilha ficava por cima do Orion
    use_hook({
        let link = link.clone();
        move || {
            if DESK.peek().is_some() {
                link.notify("ilha_foco", json!({"value": window().is_focused()}));
            }
        }
    });
    use_wry_event_handler(move |event, _| {
        if let Event::WindowEvent { window_id, event: WindowEvent::Focused(f), .. } = event {
            if *window_id == id && DESK.peek().is_some() {
                link.notify("ilha_foco", json!({"value": *f}));
            }
        }
    });
}

/// Comando da paleta: oculta a ilha ou volta a mostrá-la (fica guardado para a próxima vez).
pub fn toggle(link: Link, on_done: impl FnOnce(Result<bool, String>) + 'static) {
    let Some(hidden) = *DESK.peek() else { return };
    dioxus::core::spawn_forever(async move {
        let r = link.call("ilha_ocultar", json!({"value": !hidden})).await.map(|v| v["hidden"].as_bool().unwrap_or(!hidden));
        if let Ok(h) = r {
            *DESK.write() = Some(h);
        }
        on_done(r);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Failure, Hint};

    #[test]
    fn ilha_mostra_o_face_id_so_na_entrada_ou_lendo() {
        let pilula = FaceState::default();
        assert_eq!(face_view(&pilula, true, true, "antonio", false).map(|v| v.0), Some(Phase::Standby));
        assert_eq!(face_view(&pilula, true, false, "antonio", false), None, "sem Face ID cadastrado, nada na ilha");
        assert_eq!(face_view(&pilula, false, true, "antonio", false), None, "fora da entrada, só lendo");
        let lendo = FaceState { phase: Phase::Reading, hint: Hint::NoFace, ..Default::default() };
        assert_eq!(face_view(&lendo, false, true, "antonio", false), Some((Phase::Reading, "Face ID".into(), "Olhe para a câmera".into())));
        let erro = FaceState { phase: Phase::Error, failure: Some(Failure::NotRecognized), ..Default::default() };
        assert_eq!(face_view(&erro, true, true, "", true).map(|v| v.2), Some("Not recognized. Use your password.".into()));
    }
}
