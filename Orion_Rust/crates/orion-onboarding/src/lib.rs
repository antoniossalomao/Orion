//! Primeiro uso do Orion em Dioxus Desktop (WebView2), no mesmo desenho do instalador.
//!
//! O núcleo (conta, testes de chave, gravação) fica no processo principal; esta interface roda num
//! processo filho e fala com ele por linhas JSON em stdin/stdout:
//! - [`form`]: estado e validação do assistente, sem interface (rascunho, pedido de criação da conta)
//! - [`ipc`]: protocolo e cliente usado pela interface
//! - [`host`]: lado do processo principal (abre o filho e atende os pedidos)
//! - [`ui`]: telas em Dioxus

pub mod form;
pub mod host;
pub mod ipc;
pub mod ui;

/// Variável de ambiente que faz o `orion.exe` abrir só esta interface (processo filho do primeiro uso).
pub const CHILD_ENV: &str = "ORION_PRIMEIRO_USO_UI";

/// Ponto de entrada do processo filho: lê o `init` do principal e abre a janela. Só volta com erro.
pub fn run_child() -> Result<(), String> {
    let (link, defaults) = ipc::Link::connect()?;
    ui::run(ui::Launch { defaults, link, start_step: 0, preview: false, english: false });
    Ok(())
}
