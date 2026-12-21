//! Canais por onde o Antônio fala com o Orion além da interface web.

pub mod telegram;

/// O canal do Telegram está fora por enquanto (M3 adiada em 20/12/2026): o bot não sobe e a janela
/// não mostra as opções dele. O código continua aqui; para religar, troque para `true` aqui e em
/// `orion_ui::TELEGRAM_LIGADO` (um teste do `orion-server` confere que os dois andam juntos).
pub const TELEGRAM_LIGADO: bool = false;
