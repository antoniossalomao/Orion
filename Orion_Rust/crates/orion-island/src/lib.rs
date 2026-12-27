//! `orion-island`: o que fica por cima do desktop e da câmera, em Dioxus (WebView2), fiel ao app anterior.
//! - [`model`]: modos da ilha, regras de foco/recolher, quadro e telemetria do HUD, formas SVG (testável sem janela)
//! - [`ui`]: componentes reaproveitáveis (`DeskIsland`, `Hud`, `CameraPanel`, `VoicePill`) e o [`CSS`] deles
//! - [`link`]: eventos que o processo principal manda (JSON por linha) e pedidos que a ilha devolve
//!
//! - [`overlay`]: barra de voz flutuante (F15.07) e legendas sobre a tela (F15.08), cada uma num processo filho
//!
//! A ilha de desktop roda como processo filho próprio (`orion-island`); o HUD e a voz também são
//! componentes para a janela principal (`orion-main`) embutir.

pub mod link;
pub mod model;
pub mod ui;

pub mod app;
pub mod overlay;

/// CSS dos componentes (prefixos `isl-`, `ih-`, `icam-`, `ivoz-`: não colide com as outras telas).
pub const CSS: &str = include_str!("../assets/island.css");

/// F28.14: a esfera de pontinhos da página Início, em miniatura, para a bolinha do modo ao vivo.
/// Liga sozinha em todo `canvas.isl-esfera` (estado em `data-st` e `data-lv`).
pub const ESFERA_JS: &str = include_str!("../assets/esfera.js");

/// Cabeçalho das janelas da ilha: o visual comum, o CSS da ilha e a esfera.
pub fn head(extra_css: &str) -> String {
    format!("{}<script>{ESFERA_JS}</script>", orion_ui::head_html(&format!("{CSS}{extra_css}")))
}

/// Variável de ambiente que faz o `orion.exe` abrir só a ilha (processo filho).
pub const CHILD_ENV: &str = "ORION_ILHA_UI";
