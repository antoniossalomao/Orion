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

/// Quanto tempo sem a sua mão no mouse e no teclado até o Orion voltar sozinho (opção desligada por padrão;
/// ideia do `RESUME_AFTER` do opensky, MIT).
pub const RETOMAR_APOS: Duration = Duration::from_millis(1500);
/// Voltas sozinhas por tarefa: passou disso, fica pausado até você dizer "continua".
pub const RETOMADAS_MAX: u32 = 3;

/// Só a pausa pela sua mão volta sozinha; Esc duas vezes, "para", o botão Pausar, o pânico, o prazo e a tela
/// bloqueada nunca.
pub fn retomavel(m: Motivo) -> bool {
    matches!(m, Motivo::Mouse | Motivo::Teclado)
}

/// O que fazer agora com a pausa pela sua mão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Volta {
    Nada,
    /// Soltar o freio e, se havia tarefa, continuar a mesma.
    Retomar { tarefa: Option<String> },
    /// Já voltou [`RETOMADAS_MAX`] vezes nesta tarefa: fica pausado e avisa.
    Esgotou,
}

/// Volta sozinha depois que você larga o mouse e o teclado (F28: opção das Configurações, desligada por padrão).
#[derive(Debug, Default)]
pub struct Retomada {
    ultima_entrada: Option<Instant>,
    /// A pausa pela mão espera a volta.
    pendente: bool,
    tarefa: Option<String>,
    vezes: u32,
}

impl Retomada {
    /// Entrada sua (mouse ou teclado), mesmo com o freio puxado: adia a volta.
    pub fn entrada(&mut self, agora: Instant) {
        self.ultima_entrada = Some(agora);
    }

    /// O freio puxou pela sua mão, com esta tarefa rodando (ou nenhuma).
    pub fn pausou_pela_mao(&mut self, tarefa: Option<String>, agora: Instant) {
        self.ultima_entrada = Some(agora);
        if tarefa.is_none() || tarefa != self.tarefa {
            self.vezes = 0;
        }
        self.tarefa = tarefa;
        self.pendente = true;
    }

    /// Qualquer outro freio (Esc duas vezes, "para", Pausar, pânico, prazo) ou "cancela": nada volta sozinho.
    pub fn esquecer(&mut self) {
        self.pendente = false;
        self.tarefa = None;
    }

    /// Chamado a cada volta do vigia da sessão.
    pub fn decidir(&mut self, ligado: bool, pausado: bool, motivo: Option<Motivo>, agora: Instant) -> Volta {
        if !self.pendente {
            return Volta::Nada;
        }
        // você disse "continua" antes, ou a pausa mudou de motivo: não é mais esta volta
        if !ligado || !pausado || !motivo.is_some_and(retomavel) {
            self.pendente = false;
            return Volta::Nada;
        }
        if self.ultima_entrada.is_some_and(|t| agora.saturating_duration_since(t) < RETOMAR_APOS) {
            return Volta::Nada;
        }
        self.pendente = false;
        if self.tarefa.is_some() {
            if self.vezes >= RETOMADAS_MAX {
                return Volta::Esgotou;
            }
            self.vezes += 1;
        }
        Volta::Retomar { tarefa: self.tarefa.clone() }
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
    fn volta_sozinho_so_depois_de_largar_e_so_pela_mao() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut r = Retomada::default();
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), ms(5000)), Volta::Nada, "sem pausa pela mão, nada");
        r.pausou_pela_mao(Some("arruma a planilha".into()), t);
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), ms(1000)), Volta::Nada, "ainda mexendo");
        r.entrada(ms(1200));
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), ms(2000)), Volta::Nada, "a entrada nova adia");
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), ms(2700)), Volta::Retomar { tarefa: Some("arruma a planilha".into()) });
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), ms(9000)), Volta::Nada, "volta uma vez por pausa");
        // desligada, nunca
        r.pausou_pela_mao(None, ms(10_000));
        assert_eq!(r.decidir(false, true, Some(Motivo::Teclado), ms(20_000)), Volta::Nada);
        // Esc duas vezes depois do mouse: o motivo guardado ainda é o mouse, mas a volta foi esquecida
        r.pausou_pela_mao(None, ms(30_000));
        r.esquecer();
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), ms(40_000)), Volta::Nada);
        // nunca para voz, pânico, prazo
        for m in [Motivo::Voz, Motivo::Panico, Motivo::Prazo, Motivo::EscDuasVezes, Motivo::Botao, Motivo::TelaBloqueada] {
            r.pausou_pela_mao(None, ms(50_000));
            assert_eq!(r.decidir(true, true, Some(m), ms(60_000)), Volta::Nada, "{m:?}");
        }
        // "continua" antes da volta: nada a fazer
        r.pausou_pela_mao(None, ms(70_000));
        assert_eq!(r.decidir(true, false, None, ms(80_000)), Volta::Nada);
    }

    #[test]
    fn mesma_tarefa_volta_no_maximo_tres_vezes() {
        let t = Instant::now();
        let mut r = Retomada::default();
        for n in 0..RETOMADAS_MAX {
            let base = t + Duration::from_secs(u64::from(n) * 10);
            r.pausou_pela_mao(Some("x".into()), base);
            assert!(matches!(r.decidir(true, true, Some(Motivo::Mouse), base + Duration::from_secs(2)), Volta::Retomar { .. }));
        }
        r.pausou_pela_mao(Some("x".into()), t + Duration::from_secs(100));
        assert_eq!(r.decidir(true, true, Some(Motivo::Mouse), t + Duration::from_secs(102)), Volta::Esgotou);
        // tarefa nova zera a conta
        r.pausou_pela_mao(Some("y".into()), t + Duration::from_secs(200));
        assert!(matches!(r.decidir(true, true, Some(Motivo::Mouse), t + Duration::from_secs(202)), Volta::Retomar { .. }));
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
