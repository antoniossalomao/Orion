//! `orion-main`: janela principal do Orion em Dioxus Desktop (WebView2), no desenho do instalador.
//!
//! O núcleo continua no processo principal; esta interface roda num processo filho e fala com ele por
//! linhas JSON em stdin/stdout, como o primeiro uso (`orion-onboarding`).
//! - [`model`]: estado e regras sem interface (Face ID, conversas, mensagens), testáveis sem janela
//! - [`host`]: lado do processo principal (abre o filho e atende os pedidos com o núcleo)
//! - [`link`]: protocolo e cliente; sem processo principal responde com dados de exemplo
//! - [`notes`]/[`extras`]: editor de notas, menus, painel de contexto do chat e conflito do vault
//! - [`term`]/[`terminal`]: tela e teclas do PowerShell ao vivo do painel do chat (F11.02)
//! - [`ui`]: ilha com Face ID, entrada, início, barra lateral e chat
//! - [`efeitos`]: vidro fosco, brilho do grafo e corte de efeitos fora da tomada (F17)
//! - [`ilha`]: com a ilha de desktop aberta, o Face ID vai para ela, que some com o Orion em foco
//! - [`mcp_app`]: interface de MCP App no chat, isolada e sem rede (F19.04)

pub mod host;
pub mod arquivadas;
pub mod chatmd;
pub mod efeitos;
pub mod ilha;
pub mod conhecimento;
pub mod study;
pub mod extras;
pub mod github;
pub mod link;
pub mod lista;
pub mod maestro;
pub mod mcp_app;
pub mod model;
pub mod overlays;
pub mod palette;
pub mod segundo_plano;
pub mod splash;
pub mod vida;
pub mod web;
pub mod automelhoria;
pub mod notes;
pub mod term;
pub mod terminal;
pub mod ui;
pub mod work;

/// Variável de ambiente que faz o `orion.exe` abrir só esta interface (processo filho da janela principal).
pub const CHILD_ENV: &str = "ORION_JANELA_UI";

/// Ponto de entrada do processo filho do `orion.exe`: lê o `init` do principal e abre a janela. Só volta quando ela fecha.
pub fn run_child() -> Result<(), String> {
    let (link, init) = link::Link::connect()?;
    let english = init["language"].as_str() == Some("en");
    ui::run(ui::Launch { init, link, scene: String::new(), english });
    Ok(())
}
