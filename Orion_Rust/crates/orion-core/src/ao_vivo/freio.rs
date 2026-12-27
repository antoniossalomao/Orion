//! Freio do modo ao vivo (F28.04): mexer no mouse, digitar ou apertar Esc duas vezes pausa na hora, e
//! nenhuma ação que estava na fila roda depois disso.
//!
//! Cada ação pega uma "geração" quando entra na fila e confere a mesma geração logo antes de agir. Pausar,
//! cancelar ou encerrar sobe a geração, então tudo o que foi decidido antes do freio perde a validade, mesmo
//! que já esteja a caminho (REGRAS.md: pânico é corte).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Por que o freio puxou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    Mouse,
    Teclado,
    EscDuasVezes,
    Voz,
    Botao,
    Panico,
    Prazo,
    TelaBloqueada,
}

impl Motivo {
    pub fn texto(&self) -> &'static str {
        match self {
            Motivo::Mouse => "você mexeu no mouse",
            Motivo::Teclado => "você digitou",
            Motivo::EscDuasVezes => "você apertou Esc duas vezes",
            Motivo::Voz => "você pediu para parar",
            Motivo::Botao => "você clicou em Pausar",
            Motivo::Panico => "modo pânico",
            Motivo::Prazo => "o tempo da sessão acabou",
            Motivo::TelaBloqueada => "a tela foi bloqueada",
        }
    }
}

/// Senha de uma ação na fila: só vale enquanto ninguém puxou o freio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vez(u64);

#[derive(Default)]
struct Dentro {
    geracao: AtomicU64,
    pausado: AtomicBool,
    motivo: parking_lot::Mutex<Option<(Motivo, Instant)>>,
}

#[derive(Clone, Default)]
pub struct Freio(Arc<Dentro>);

impl Freio {
    pub fn novo() -> Self {
        Self::default()
    }

    /// A vez de uma ação que entra na fila agora. Com o freio puxado, nenhuma.
    pub fn vez(&self) -> Option<Vez> {
        (!self.pausado()).then(|| Vez(self.0.geracao.load(Ordering::SeqCst)))
    }

    /// A ação ainda pode rodar? Confira imediatamente antes de mexer na tela.
    pub fn vale(&self, v: Vez) -> bool {
        !self.pausado() && self.0.geracao.load(Ordering::SeqCst) == v.0
    }

    /// Puxa o freio: invalida a fila e segura as próximas ações. Devolve `true` se mudou algo.
    pub fn puxar(&self, m: Motivo) -> bool {
        self.0.geracao.fetch_add(1, Ordering::SeqCst);
        let ja = self.0.pausado.swap(true, Ordering::SeqCst);
        let mut motivo = self.0.motivo.lock();
        if !ja {
            *motivo = Some((m, Instant::now()));
        }
        !ja
    }

    /// Esquece a fila sem pausar ("cancela").
    pub fn esvaziar(&self) {
        self.0.geracao.fetch_add(1, Ordering::SeqCst);
    }

    pub fn soltar(&self) {
        self.0.geracao.fetch_add(1, Ordering::SeqCst);
        self.0.pausado.store(false, Ordering::SeqCst);
        *self.0.motivo.lock() = None;
    }

    pub fn pausado(&self) -> bool {
        self.0.pausado.load(Ordering::SeqCst)
    }

    pub fn motivo(&self) -> Option<Motivo> {
        self.0.motivo.lock().map(|(m, _)| m)
    }

    /// Há quanto tempo o freio foi puxado (para medir a meta de 100 ms).
    pub fn desde(&self) -> Option<Duration> {
        self.0.motivo.lock().map(|(_, t)| t.elapsed())
    }
}

/// Detecta Esc duas vezes em até [`ESC_JANELA`].
pub const ESC_JANELA: Duration = Duration::from_millis(700);
/// Mouse que anda menos que isto (pixels) não conta: tremor da mão ou mesa batida.
pub const MOUSE_MINIMO: i32 = 12;

#[derive(Debug, Default)]
pub struct EscDuplo {
    ultimo: Option<Instant>,
}

impl EscDuplo {
    /// Recebe um Esc; `true` no segundo dentro da janela.
    pub fn esc(&mut self, agora: Instant) -> bool {
        match self.ultimo {
            Some(t) if agora.duration_since(t) <= ESC_JANELA => {
                self.ultimo = None;
                true
            }
            _ => {
                self.ultimo = Some(agora);
                false
            }
        }
    }
}

/// Soma o quanto o mouse andou desde a última ação do Orion; passa do mínimo, freia.
#[derive(Debug, Default)]
pub struct MouseVigia {
    origem: Option<(i32, i32)>,
}

impl MouseVigia {
    pub fn mexeu(&mut self, x: i32, y: i32) -> bool {
        let (ox, oy) = *self.origem.get_or_insert((x, y));
        let andou = (x - ox).abs().max((y - oy).abs());
        if andou >= MOUSE_MINIMO {
            self.origem = Some((x, y));
            true
        } else {
            false
        }
    }

    /// O Orion mexeu no cursor (clique por posição): a nova posição vira a origem.
    pub fn reposicionar(&mut self, x: i32, y: i32) {
        self.origem = Some((x, y));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acao_da_fila_nao_escapa_depois_do_freio() {
        let f = Freio::novo();
        let a = f.vez().unwrap();
        let b = f.vez().unwrap();
        assert!(f.vale(a) && f.vale(b));
        assert!(f.puxar(Motivo::Mouse));
        assert!(!f.vale(a) && !f.vale(b), "nenhuma ação da fila roda depois do freio");
        assert!(f.vez().is_none(), "pausado não entra nada");
        assert!(!f.puxar(Motivo::Teclado), "o primeiro motivo fica");
        assert_eq!(f.motivo(), Some(Motivo::Mouse));
        f.soltar();
        assert!(!f.vale(a), "soltar não ressuscita a fila antiga");
        let c = f.vez().unwrap();
        assert!(f.vale(c));
        f.esvaziar();
        assert!(!f.vale(c) && !f.pausado());
    }

    #[test]
    fn esc_duas_vezes_dentro_da_janela() {
        let mut e = EscDuplo::default();
        let t = Instant::now();
        assert!(!e.esc(t));
        assert!(e.esc(t + Duration::from_millis(300)));
        assert!(!e.esc(t + Duration::from_millis(400)), "o par se desfaz depois de valer");
        assert!(!e.esc(t + Duration::from_millis(2000)));
    }

    #[test]
    fn tremor_do_mouse_nao_freia() {
        let mut m = MouseVigia::default();
        assert!(!m.mexeu(100, 100));
        assert!(!m.mexeu(105, 103));
        assert!(m.mexeu(100, 120));
        m.reposicionar(500, 500);
        assert!(!m.mexeu(502, 501));
    }
}
