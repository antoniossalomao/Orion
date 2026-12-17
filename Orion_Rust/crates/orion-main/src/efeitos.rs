//! Efeitos visuais (F17): vidro fosco sob painéis e menus, brilho dos nós do grafo e corte automático fora da tomada.
//!
//! A janela só decide as classes da raiz; quem desenha é o CSS (`assets/efeitos.css`) e o script do grafo
//! (`orion-inicio/assets/efeitos.js`, WebGPU com shaders WGSL). Sem essas classes, ou sem WebGPU, tudo fica como antes.

use std::time::Duration;

/// Vidro fosco: quais superfícies desfocam o que está atrás e o fundo opaco que fica quando o efeito sai
/// (Desligados, bateria no modo Automático ou transparência desligada no Windows).
pub const CSS: &str = include_str!("../assets/efeitos.css");

/// Intervalo entre duas leituras da bateria. Trocar de tomada não pede resposta imediata.
pub const LEITURA: Duration = Duration::from_secs(30);

/// `true` quando o computador tem bateria e ela está descarregando (fora da tomada). Desktop sem bateria,
/// bateria cheia ou carregando e falha na leitura contam como na tomada: o visual padrão não muda por engano.
pub fn na_bateria() -> bool {
    let Ok(m) = starship_battery::Manager::new() else { return false };
    let Ok(baterias) = m.batteries() else { return false };
    let mut alguma = false;
    for b in baterias.flatten() {
        match b.state() {
            starship_battery::State::Discharging => alguma = true,
            starship_battery::State::Charging | starship_battery::State::Full => return false,
            _ => {}
        }
    }
    alguma
}

/// Classes da raiz para os efeitos: modo (`fx-0` automático, `fx-1` sempre, `fx-2` desligados), brilho
/// (`g-0` desligado, `g-1` sutil, `g-2` médio) e `bat` fora da tomada. O script decide o resto, porque a
/// preferência de transparência do Windows só aparece dentro da WebView.
pub fn classes(fx: usize, glow: usize, bateria: bool) -> String {
    format!("fx-{} g-{}{}", fx.min(2), glow.min(2), if bateria { " bat" } else { "" })
}
