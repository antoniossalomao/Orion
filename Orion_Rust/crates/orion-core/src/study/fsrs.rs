//! FSRS-5 (Free Spaced Repetition Scheduler), com os 19 parâmetros padrão publicados pelo projeto
//! open-spaced-repetition (F24.01). Só matemática: sem rede, sem modelo e sem dependência nova.
//!
//! O cartão guarda a memória em dois números, estabilidade (dias até a lembrança cair para 90%) e
//! dificuldade (1 a 10). Cada revisão recebe uma nota (1: Esqueci, 2: Difícil, 3: Bom, 4: Fácil) e o
//! próximo prazo sai da curva de esquecimento `R(t, S) = (1 + FATOR·t/S)^DECAIMENTO`, no ponto em que a
//! lembrança prevista cai para a retenção desejada (90%).
//!
//! Escolha (registro de decisões, 21/12/2026): a crate `fsrs` puxa o `burn` (treino dos parâmetros), pesado
//! demais para o executável. O agendamento é só esta conta, então fica aqui; otimizar os parâmetros com o
//! histórico de revisões (`card_reviews`) fica para quando houver revisões suficientes.

/// Parâmetros padrão do FSRS-5.
pub const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925, 1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];
const DECAY: f64 = -0.5;
/// `0,9^(1/DECAY) - 1`: com ele, `R(S, S) = 0,9`.
const FACTOR: f64 = 19.0 / 81.0;
/// Retenção desejada: a lembrança prevista no dia da revisão.
pub const DESIRED_RETENTION: f64 = 0.9;
/// Teto do intervalo, em dias (100 anos).
pub const MAX_INTERVAL_DAYS: f64 = 36_500.0;
/// "Esqueci" volta na mesma sessão, depois deste tempo.
pub const RELEARN_SECONDS: f64 = 10.0 * 60.0;
const DAY: f64 = 86_400.0;

/// Nota da revisão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Rating {
    pub const ALL: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

    pub fn from_i64(n: i64) -> Option<Rating> {
        match n {
            1 => Some(Rating::Again),
            2 => Some(Rating::Hard),
            3 => Some(Rating::Good),
            4 => Some(Rating::Easy),
            _ => None,
        }
    }

    fn g(self) -> f64 {
        self as i64 as f64
    }
}

/// Fase do cartão, como a do Anki: novo, aprendendo (primeiro contato no dia), em revisão e reaprendendo
/// (esqueceu e volta na mesma sessão).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    New = 0,
    Learning = 1,
    Review = 2,
    Relearning = 3,
}

impl Phase {
    pub fn from_i64(n: i64) -> Phase {
        match n {
            1 => Phase::Learning,
            2 => Phase::Review,
            3 => Phase::Relearning,
            _ => Phase::New,
        }
    }
}

/// Memória de um cartão já revisado.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Memory {
    /// Dias até a lembrança prevista cair para 90%.
    pub stability: f64,
    /// 1 (fácil) a 10 (difícil).
    pub difficulty: f64,
}

/// O que o agendador precisa saber de um cartão.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CardState {
    /// `None` em cartão novo.
    pub memory: Option<Memory>,
    /// Hora da última revisão (segundos desde 1970).
    pub last_review: Option<f64>,
}

/// Resultado de uma revisão: a memória nova e quando o cartão volta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    pub memory: Memory,
    pub phase: Phase,
    /// Hora em que o cartão vence (segundos desde 1970).
    pub due: f64,
    /// Intervalo em dias (fração para o "Esqueci", que volta em minutos).
    pub interval_days: f64,
}

/// Lembrança prevista depois de `days` dias com estabilidade `stability`.
pub fn retrievability(stability: f64, days: f64) -> f64 {
    if stability <= 0.0 {
        return 0.0;
    }
    (1.0 + FACTOR * days.max(0.0) / stability).powf(DECAY)
}

/// Dias até a lembrança cair para `retention`, arredondado e dentro de 1..=36500.
pub fn interval_days(stability: f64, retention: f64) -> f64 {
    let i = stability / FACTOR * (retention.powf(1.0 / DECAY) - 1.0);
    i.round().clamp(1.0, MAX_INTERVAL_DAYS)
}

fn initial_stability(r: Rating) -> f64 {
    W[r as usize - 1].max(0.1)
}

fn initial_difficulty(r: Rating) -> f64 {
    (W[4] - (W[5] * (r.g() - 1.0)).exp() + 1.0).clamp(1.0, 10.0)
}

fn next_difficulty(d: f64, r: Rating) -> f64 {
    let delta = -W[6] * (r.g() - 3.0);
    // amortecimento linear do FSRS-5: perto de 10 a dificuldade sobe devagar
    let d1 = d + delta * (10.0 - d) / 9.0;
    // volta à média: puxa um pouco para a dificuldade inicial de um "Fácil"
    (W[7] * initial_difficulty(Rating::Easy) + (1.0 - W[7]) * d1).clamp(1.0, 10.0)
}

fn stability_after_success(m: Memory, retr: f64, r: Rating) -> f64 {
    let hard_penalty = if r == Rating::Hard { W[15] } else { 1.0 };
    let easy_bonus = if r == Rating::Easy { W[16] } else { 1.0 };
    m.stability * (W[8].exp() * (11.0 - m.difficulty) * m.stability.powf(-W[9]) * ((W[10] * (1.0 - retr)).exp() - 1.0) * hard_penalty * easy_bonus + 1.0)
}

fn stability_after_failure(m: Memory, retr: f64) -> f64 {
    let s = W[11] * m.difficulty.powf(-W[12]) * ((m.stability + 1.0).powf(W[13]) - 1.0) * (W[14] * (1.0 - retr)).exp();
    // FSRS-5: esquecer nunca deixa a estabilidade maior do que a revisão curta deixaria
    s.min(m.stability / (W[17] * W[18]).exp())
}

/// Revisão no mesmo dia (aprendendo ou reaprendendo): o FSRS-5 ajusta só pela nota.
fn stability_short_term(s: f64, r: Rating) -> f64 {
    s * (W[17] * (r.g() - 3.0 + W[18])).exp()
}

/// Memória depois da revisão `r`, feita `days` dias depois da anterior.
pub fn next_memory(state: &CardState, r: Rating, days: f64) -> Memory {
    let Some(m) = state.memory else {
        return Memory { stability: initial_stability(r), difficulty: initial_difficulty(r) };
    };
    let difficulty = next_difficulty(m.difficulty, r);
    let stability = if days < 1.0 {
        stability_short_term(m.stability, r)
    } else {
        let retr = retrievability(m.stability, days);
        match r {
            Rating::Again => stability_after_failure(m, retr),
            _ => stability_after_success(m, retr, r),
        }
    };
    Memory { stability: stability.clamp(0.01, MAX_INTERVAL_DAYS), difficulty }
}

/// Agenda as quatro notas de uma vez, com os intervalos em ordem (Difícil ≤ Bom < Fácil), como o FSRS faz.
pub fn preview(state: &CardState, now: f64) -> [Schedule; 4] {
    let days = state.last_review.map(|t| ((now - t) / DAY).max(0.0)).unwrap_or(0.0);
    let mem = Rating::ALL.map(|r| next_memory(state, r, days));
    let mut ivl = mem.map(|m| interval_days(m.stability, DESIRED_RETENTION));
    ivl[1] = ivl[1].min(ivl[2]);
    ivl[2] = ivl[2].max(ivl[1] + 1.0).min(MAX_INTERVAL_DAYS);
    ivl[3] = ivl[3].max(ivl[2] + 1.0).min(MAX_INTERVAL_DAYS);
    let new = state.memory.is_none();
    let again_phase = if new { Phase::Learning } else { Phase::Relearning };
    let mut out = [Schedule { memory: mem[0], phase: again_phase, due: now + RELEARN_SECONDS, interval_days: RELEARN_SECONDS / DAY }; 4];
    for i in 1..4 {
        out[i] = Schedule { memory: mem[i], phase: Phase::Review, due: now + ivl[i] * DAY, interval_days: ivl[i] };
    }
    out
}

/// Agenda a revisão `r` feita agora.
pub fn schedule(state: &CardState, r: Rating, now: f64) -> Schedule {
    preview(state, now)[r as usize - 1]
}

/// Prazo curto em palavras: "10 min", "3 d", "2 m" (meses), "1,5 a".
pub fn short_label(interval_days: f64, en: bool) -> String {
    if interval_days < 1.0 {
        return format!("{} min", (interval_days * 24.0 * 60.0).round().max(1.0));
    }
    if interval_days < 30.0 {
        return format!("{} d", interval_days.round());
    }
    if interval_days < 365.0 {
        return format!("{} {}", (interval_days / 30.0).round(), if en { "mo" } else { "m" });
    }
    let anos = (interval_days / 365.0 * 10.0).round() / 10.0;
    let t = if anos.fract() == 0.0 { format!("{anos:.0}") } else if en { format!("{anos:.1}") } else { format!("{anos:.1}").replace('.', ",") };
    format!("{t} {}", if en { "y" } else { "a" })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: f64 = 1_766_000_000.0;

    #[test]
    fn lembranca_e_90_por_cento_no_dia_da_estabilidade() {
        assert!((retrievability(10.0, 10.0) - 0.9).abs() < 1e-9);
        assert!((retrievability(3.0, 0.0) - 1.0).abs() < 1e-12);
        assert!(retrievability(5.0, 20.0) < retrievability(5.0, 10.0));
        // com retenção de 90%, o intervalo é a própria estabilidade
        assert_eq!(interval_days(12.4, 0.9), 12.0);
        assert_eq!(interval_days(0.2, 0.9), 1.0);
    }

    #[test]
    fn cartao_novo_usa_os_parametros_iniciais() {
        let p = preview(&CardState::default(), T0);
        assert_eq!(p[0].phase, Phase::Learning);
        assert!((p[0].due - (T0 + RELEARN_SECONDS)).abs() < 1e-6);
        assert!((p[2].memory.stability - 3.173).abs() < 1e-9);
        assert_eq!(p[1].interval_days, 1.0);
        assert_eq!(p[2].interval_days, 3.0);
        assert_eq!(p[3].interval_days, 16.0);
        // dificuldade inicial: Esqueci > Difícil > Bom > Fácil
        assert!(p[0].memory.difficulty > p[1].memory.difficulty && p[1].memory.difficulty > p[2].memory.difficulty && p[2].memory.difficulty > p[3].memory.difficulty);
        assert!((p[0].memory.difficulty - 7.1949).abs() < 1e-9);
    }

    #[test]
    fn revisao_no_prazo_cresce_e_esquecer_derruba() {
        let s0 = schedule(&CardState::default(), Rating::Good, T0);
        let st = CardState { memory: Some(s0.memory), last_review: Some(T0) };
        let quando = T0 + s0.interval_days * DAY;
        let bom = schedule(&st, Rating::Good, quando);
        let esqueci = schedule(&st, Rating::Again, quando);
        assert!(bom.memory.stability > s0.memory.stability * 2.0, "Bom no prazo deve mais que dobrar: {}", bom.memory.stability);
        assert!(esqueci.memory.stability < s0.memory.stability);
        assert_eq!(esqueci.phase, Phase::Relearning);
        assert!(esqueci.memory.difficulty > s0.memory.difficulty);
        // atrasar a revisão e lembrar rende mais estabilidade (lembrou com R menor)
        let atrasado = schedule(&st, Rating::Good, quando + 10.0 * DAY);
        assert!(atrasado.memory.stability > bom.memory.stability);
    }

    #[test]
    fn intervalos_sempre_em_ordem() {
        let mut st = CardState::default();
        let mut agora = T0;
        for r in [Rating::Good, Rating::Hard, Rating::Again, Rating::Good, Rating::Easy, Rating::Hard] {
            let p = preview(&st, agora);
            assert!(p[0].interval_days < p[1].interval_days);
            assert!(p[1].interval_days < p[2].interval_days, "{:?}", p.map(|x| x.interval_days));
            assert!(p[2].interval_days < p[3].interval_days);
            let s = p[r as usize - 1];
            assert!((1.0..=10.0).contains(&s.memory.difficulty));
            st = CardState { memory: Some(s.memory), last_review: Some(agora) };
            agora = s.due;
        }
    }

    #[test]
    fn rodada_de_dez_cartoes_bate_com_a_conta() {
        // critério de aceite da Implementação G: o prazo de cada cartão sai da curva de esquecimento
        for i in 0..10 {
            let nota = Rating::ALL[i % 4];
            let s = schedule(&CardState::default(), nota, T0);
            if nota == Rating::Again {
                assert!(s.interval_days < 1.0);
            } else {
                let m = next_memory(&CardState::default(), nota, 0.0);
                assert!(s.interval_days >= interval_days(m.stability, DESIRED_RETENTION));
                assert!((retrievability(m.stability, m.stability) - DESIRED_RETENTION).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn rotulos_curtos() {
        assert_eq!(short_label(10.0 / 1440.0, false), "10 min");
        assert_eq!(short_label(3.0, false), "3 d");
        assert_eq!(short_label(90.0, true), "3 mo");
        assert_eq!(short_label(547.5, false), "1,5 a");
        assert_eq!(short_label(730.0, true), "2 y");
    }
}
