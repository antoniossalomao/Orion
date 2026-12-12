//! Biblioteca do instalador `Orion Setup`: interface em Dioxus Desktop (WebView2), lógica em Rust.
//!
//! Reúne:
//! - [`i18n`]: textos em português do Brasil e inglês
//! - [`audio`]: sintetizador ambiente opcional (`cpal`)
//! - [`register`]: registro em Apps instalados, Menu Iniciar, início automático e desinstalação
//! - [`sky`]: constelação de Orion procedural com PRNG Park–Miller (`seed = 7`)
//! - [`system`]: detecção de hardware, recomendação de modelos e plano transacional
//! - [`state`]: máquina de estados das 5 etapas (sem dependência de interface)
//! - [`ui`]: interface Dioxus (HTML/CSS) e constelação em canvas na densidade real da tela
//! - [`uninstall_ui`] e [`whats_new_ui`]: desinstalação e "O que mudou", na mesma base Dioxus

pub mod audio;
pub mod i18n;
pub mod identity;
pub mod register;
pub use orion_sky as sky;
pub mod state;
pub mod system;
pub mod uninstall_ui;
pub mod ui;
pub mod whats_new_ui;

pub use state::SetupState;
