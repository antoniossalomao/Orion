//! Automelhoria (M9, F26). Desenho na ADR 0010 (`docs/decisoes/0010-fila-de-automelhoria-e-pausa.md`).
//!
//! - [`queue`] (F26.01): a fila de sugestões. Só entra o que nasce de evidência de um tipo conhecido e
//!   aponta código que existe no repositório do Orion, com o trecho lido; sem duplicata e com confiança
//!   calculada por fórmula fixa ([`evidence`]).
//! - [`pause`] (F26.03): o guardião que dá a vez a um trabalho de automelhoria só com o computador livre e
//!   interrompe na hora (matando os processos filhos) quando você precisa dele.
//! - [`capture`]: o que o app em uso registra (pânico, erro repetido, ferramenta que faltou, métrica).
//! - [`parsers`]: leitura da saída do clippy, do `cargo test`, do `cargo audit`, do `cargo outdated` e das
//!   anotações do CI.
//! - [`scan`]: a varredura que roda esses comandos dentro da vez dada pela pausa.
//! - [`source`]: resolve o caminho relatado para um arquivo do repositório e lê o trecho e a função em volta.
//!
//! Nada aqui muda código (REGRAS.md: auto-modificação do código exige aprovação explícita): a fila só
//! propõe. Branch e PR são da F26.02, que usa a API de [`queue::Queue`] e de [`pause::Pause`].

pub mod capture;
pub mod evidence;
pub mod parsers;
pub mod pause;
pub mod queue;
pub mod scan;
pub mod source;

pub use evidence::{Area, Category, Evidence, Source};
pub use pause::{Pause, Reason, Turn};
pub use queue::{Item, Queue, Registered, Rejection, Status};

/// Chave do `meta`: automelhoria ligada (`1`). Começa desligada (REGRAS.md: opt-in não liga sozinho).
pub const META_ENABLED: &str = "automelhoria:ligada";
/// Chave do `meta`: pasta do repositório do Orion (a raiz do Git, onde está `Orion_Rust/`).
pub const META_REPO: &str = "automelhoria:repo";
