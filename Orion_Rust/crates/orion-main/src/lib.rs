//! `orion-main`: janela principal do Orion em Dioxus Desktop (WebView2), no desenho do instalador.
//!
//! O núcleo continua no processo principal; esta interface roda num processo filho e fala com ele por
//! linhas JSON em stdin/stdout, como o primeiro uso (`orion-onboarding`).
//! - [`model`]: estado e regras sem interface (Face ID, conversas, mensagens), testáveis sem janela
//! - [`link`]: protocolo e cliente; sem processo principal responde com dados de exemplo
//! - [`ui`]: ilha com Face ID, entrada, início, barra lateral e chat

pub mod link;
pub mod model;
pub mod overlays;
pub mod ui;
pub mod work;

/// Variável de ambiente que faz o `orion.exe` abrir só esta interface (processo filho da janela principal).
pub const CHILD_ENV: &str = "ORION_JANELA_UI";
