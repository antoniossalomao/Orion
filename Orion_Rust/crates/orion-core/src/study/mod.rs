//! Estudo (F24, marco M8): repetição espaçada com FSRS, cartões tirados de notas e PDFs, modo tutor
//! socrático no chat e mapa de lacunas. Tudo local: os cartões e as revisões ficam no banco do Orion, as
//! regras rodam sem modelo e a geração pelo modelo usa só o modelo local.
pub mod cards;
pub mod deck;
pub mod fsrs;
pub mod gaps;
pub mod tutor;

pub use deck::{Study, StudyError};
