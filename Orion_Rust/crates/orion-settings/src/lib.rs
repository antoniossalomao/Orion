//! Configurações do Orion em Dioxus Desktop (WebView2), no mesmo visual do instalador e do primeiro uso.
//!
//! - [`model`]: as 10 páginas como dados (seções, linhas, controles), busca por palavra-chave e valores
//! - [`en`]: o par em inglês de cada texto
//! - [`link`]: protocolo com o processo principal (linhas JSON em stdin/stdout, como o primeiro uso)
//! - [`ui`]: a janela em Dioxus
//!
//! O estado real (chaves no cofre, permissões, modelos) continua no núcleo: esta interface só pede
//! `set` (valor mudou) e `action` (botão) ao principal e mostra o que ele devolve.

pub mod en;
pub mod link;
pub mod model;
pub mod ui;

/// Variável de ambiente que faz o `orion.exe` abrir só esta interface (processo filho das Configurações).
pub const CHILD_ENV: &str = "ORION_CONFIGURACOES_UI";
