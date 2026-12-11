//! Cliente do núcleo para as janelas e o processo principal: `Api` (chamadas dentro do processo ou por HTTP),
//! textos traduzidos (Fluent), atalhos, preferências da janela, seletores nativos e a folha de recuperação.
//! Não depende de nenhuma biblioteca de interface.
pub mod i18n;
pub mod keys;
pub mod live;
pub mod net;
pub mod onboarding;
pub mod recovery;
pub mod uiprefs;
