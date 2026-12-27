//! Limites próprios da sessão ao vivo (F28.03). Os de `app_ler` e `app_agir` (60 leituras e 40 ações a cada
//! 5 minutos) foram pensados para o chat e acabam numa conversa por voz. Aqui vale uma janela deslizante por
//! sessão, maior, e o agente ainda tem teto de passos por tarefa (risco: gastar a cota do plano).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const JANELA: Duration = Duration::from_secs(300);
pub const MAX_LEITURAS: usize = 600;
pub const MAX_ACOES: usize = 240;
/// Passos do agente (chamadas de ferramenta) numa tarefa, antes de parar e perguntar se continua.
pub const MAX_PASSOS_TAREFA: u32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Leitura,
    Acao,
}

#[derive(Debug, Default)]
pub struct Limites {
    leituras: VecDeque<Instant>,
    acoes: VecDeque<Instant>,
}

impl Limites {
    /// Conta um uso; `Err` com a espera quando a janela está cheia.
    pub fn usar(&mut self, t: Tipo, agora: Instant) -> Result<(), Duration> {
        let (fila, max) = match t {
            Tipo::Leitura => (&mut self.leituras, MAX_LEITURAS),
            Tipo::Acao => (&mut self.acoes, MAX_ACOES),
        };
        while fila.front().is_some_and(|x| agora.duration_since(*x) >= JANELA) {
            fila.pop_front();
        }
        if fila.len() >= max {
            let falta = fila.front().map(|x| JANELA.saturating_sub(agora.duration_since(*x))).unwrap_or(JANELA);
            return Err(falta);
        }
        fila.push_back(agora);
        Ok(())
    }

    pub fn contagem(&self) -> (usize, usize) {
        (self.leituras.len(), self.acoes.len())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn janela_deslizante_por_tipo() {
        let mut l = Limites::default();
        let t = Instant::now();
        for _ in 0..MAX_ACOES {
            assert!(l.usar(Tipo::Acao, t).is_ok());
        }
        assert!(l.usar(Tipo::Acao, t).is_err());
        assert!(l.usar(Tipo::Leitura, t).is_ok(), "leitura tem fila própria");
        assert!(l.usar(Tipo::Acao, t + JANELA).is_ok(), "a janela anda");
    }
}
