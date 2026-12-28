//! Abertura (F01.16): o cinturão curto, as três estrelas de Órion acendendo uma a uma e a linha fina que as
//! liga, sobre o preto da janela. Dura pouco mais de um segundo, não pega clique nem foco e some sozinha.
//! Com movimento reduzido (sistema ou Configurações) as estrelas já aparecem prontas e só o sumiço fica.
use dioxus::prelude::*;
use std::time::Duration;

pub const CSS: &str = include_str!("../assets/splash.css");

/// Quanto a abertura fica na tela antes de sair do DOM (o CSS já a apagou um pouco antes).
pub const DURATION: Duration = Duration::from_millis(1350);

/// Só o app de verdade (cena vazia) e a cena `splash` da prévia mostram a abertura; as outras cenas de captura
/// começam direto na tela pedida.
pub fn shows(scene: &str) -> bool {
    scene.is_empty() || scene == "splash"
}

/// A cena `splash` segura a abertura parada no fim do desenho, para capturar.
pub fn holds(scene: &str) -> bool {
    scene == "splash"
}

/// O cinturão em escala grande: a mesma inclinação do ícone ([`orion_ui::BELT_SVG`]), com halo e linha que se desenha.
const BELT: &str = r##"<svg viewBox="0 0 160 100" xmlns="http://www.w3.org/2000/svg"><defs><radialGradient id="sp-halo"><stop offset="0" stop-color="#eef2ff" stop-opacity=".22"/><stop offset="1" stop-color="#eef2ff" stop-opacity="0"/></radialGradient></defs><path class="sp-line" d="M40 66L80 50L120 34"/><g class="sp-star s1"><circle class="sp-halo" cx="40" cy="66" r="13"/><circle cx="40" cy="66" r="3.1"/></g><g class="sp-star s2"><circle class="sp-halo" cx="80" cy="50" r="15"/><circle cx="80" cy="50" r="3.7"/></g><g class="sp-star s3"><circle class="sp-halo" cx="120" cy="34" r="13"/><circle cx="120" cy="34" r="3.1"/></g></svg>"##;

#[component]
pub fn Splash(hold: bool) -> Element {
    rsx! {
        div { class: if hold { "splash hold" } else { "splash" }, aria_hidden: "true",
            span { class: "sp-belt", dangerous_inner_html: BELT }
            div { class: "sp-word", "Orion" }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn so_o_app_e_a_cena_propria_abrem_com_o_cinturao() {
        assert!(super::shows(""));
        assert!(super::shows("splash"));
        assert!(!super::shows("login"));
        assert!(!super::shows("home"));
        assert!(super::holds("splash"));
        assert!(!super::holds(""));
    }

    #[test]
    fn a_abertura_e_curta() {
        assert!(super::DURATION <= std::time::Duration::from_millis(1500));
    }
}
