//! Homologação da palavra "Orion" no microfone e na sala do usuário (F15.06; REGRAS.md: wake word é só
//! local; captura começa desligada).
//!
//! É um comando explícito (`orion wake-homologar`): nada roda sozinho. Os quadros passam pelo mesmo
//! detector da escuta e são descartados em seguida; nenhum áudio é gravado, enviado ou registrado, só a
//! contagem de acertos e de ativações.
//! - positivos: o Orion pede "diga Orion" N vezes e conta em quantas o detector disparou;
//! - negativos: o Orion escuta o ambiente por horas (TV, música, conversa, sem dizer "Orion") e conta
//!   os disparos, que viram falsos alarmes por hora.
use crate::wake::{AudioSource, Detector, FRAME_S};
use std::sync::atomic::{AtomicBool, Ordering};

/// Variações pedidas nas tentativas, para não medir só a fala "de estúdio".
pub const JEITOS: [&str; 6] = ["normal", "mais baixo", "de mais longe", "mais rápido", "com a TV ou música ligada", "como você falaria no dia a dia"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Positivos {
    pub tentativas: usize,
    pub acertos: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Negativos {
    pub ativacoes: usize,
    pub segundos: f64,
}

impl Negativos {
    pub fn por_hora(&self) -> f64 {
        if self.segundos <= 0.0 {
            return f64::INFINITY;
        }
        self.ativacoes as f64 * 3600.0 / self.segundos
    }
}

/// Avisos ao usuário durante a medição.
pub enum Evento<'a> {
    /// Tentativa `n` de `total`: diga "Orion" do jeito pedido.
    Pedir { n: usize, total: usize, jeito: &'a str },
    Resultado { n: usize, acertou: bool },
    /// Disparo na fase de negativos, em segundos desde o início.
    FalsoAlarme { segundos: f64, total: usize },
    Progresso { segundos: f64 },
}

fn ler(src: &mut dyn AudioSource) -> Result<Vec<u8>, String> {
    src.read_frame().ok_or_else(|| "o microfone parou de entregar áudio".to_string())
}

/// Lê e passa pelo detector `segundos` de áudio; devolve se disparou alguma vez.
fn escutar(detector: &mut dyn Detector, src: &mut dyn AudioSource, segundos: f64, parar: &AtomicBool) -> Result<bool, String> {
    let quadros = (segundos / FRAME_S).ceil() as usize;
    let mut disparou = false;
    for _ in 0..quadros {
        if parar.load(Ordering::SeqCst) {
            break;
        }
        disparou |= detector.feed(&ler(src)?);
    }
    Ok(disparou)
}

/// Fase de positivos: `total` pedidos, cada um com `janela_s` para dizer a palavra e `pausa_s` de
/// intervalo (o oww-rs só dispara de novo depois de 2 s).
pub fn medir_positivos(
    detector: &mut dyn Detector,
    src: &mut dyn AudioSource,
    total: usize,
    janela_s: f64,
    pausa_s: f64,
    parar: &AtomicBool,
    aviso: &mut dyn FnMut(Evento),
) -> Result<Positivos, String> {
    let mut r = Positivos { tentativas: 0, acertos: 0 };
    detector.reset();
    // Aquece o detector: o oww-rs ignora os primeiros 2 s depois de carregado.
    escutar(detector, src, 2.5, parar)?;
    for n in 1..=total {
        if parar.load(Ordering::SeqCst) {
            break;
        }
        aviso(Evento::Pedir { n, total, jeito: JEITOS[(n - 1) % JEITOS.len()] });
        let acertou = escutar(detector, src, janela_s, parar)?;
        if parar.load(Ordering::SeqCst) {
            break;
        }
        r.tentativas += 1;
        r.acertos += usize::from(acertou);
        aviso(Evento::Resultado { n, acertou });
        // A confirmação pelo Whisper pode chegar logo depois da janela: ela ainda conta para esta vez.
        let tarde = escutar(detector, src, pausa_s, parar)?;
        if tarde && !acertou {
            r.acertos += 1;
            aviso(Evento::Resultado { n, acertou: true });
        }
    }
    Ok(r)
}

/// Fase de negativos: escuta `segundos` sem ninguém dizer "Orion" e conta os disparos.
pub fn medir_negativos(detector: &mut dyn Detector, src: &mut dyn AudioSource, segundos: f64, parar: &AtomicBool, aviso: &mut dyn FnMut(Evento)) -> Result<Negativos, String> {
    detector.reset();
    escutar(detector, src, 2.5, parar)?;
    let mut r = Negativos { ativacoes: 0, segundos: 0.0 };
    let mut proximo_aviso = 60.0;
    while r.segundos < segundos && !parar.load(Ordering::SeqCst) {
        if detector.feed(&ler(src)?) {
            r.ativacoes += 1;
            aviso(Evento::FalsoAlarme { segundos: r.segundos, total: r.ativacoes });
        }
        r.segundos += FRAME_S;
        if r.segundos >= proximo_aviso {
            aviso(Evento::Progresso { segundos: r.segundos });
            proximo_aviso += 60.0;
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wake::FRAME_BYTES;

    struct Fonte(usize);
    impl AudioSource for Fonte {
        fn read_frame(&mut self) -> Option<Vec<u8>> {
            if self.0 == 0 {
                return None;
            }
            self.0 -= 1;
            Some(vec![0u8; FRAME_BYTES])
        }
        fn close(&mut self) {}
    }

    /// Dispara a cada `cada` quadros.
    struct Periodico {
        cada: usize,
        visto: usize,
    }
    impl Detector for Periodico {
        fn reset(&mut self) {}
        fn feed(&mut self, _: &[u8]) -> bool {
            self.visto += 1;
            self.visto.is_multiple_of(self.cada)
        }
    }

    #[test]
    fn conta_acertos_e_falhas_dos_pedidos() {
        // 4 s por pedido (125 quadros) e disparo a cada 250 quadros: acerta um pedido sim, outro não.
        let mut det = Periodico { cada: 250, visto: 0 };
        let mut src = Fonte(100_000);
        let mut pedidos = 0;
        let r = medir_positivos(&mut det, &mut src, 10, 4.0, 0.0, &AtomicBool::new(false), &mut |e| {
            if let Evento::Pedir { .. } = e {
                pedidos += 1;
            }
        })
        .unwrap();
        assert_eq!(pedidos, 10);
        assert_eq!(r.tentativas, 10);
        assert!((4..=6).contains(&r.acertos), "{r:?}");
    }

    #[test]
    fn conta_falsos_alarmes_por_hora() {
        // 10 minutos com um disparo a cada ~2 min.
        let mut det = Periodico { cada: 3750, visto: 0 };
        let mut src = Fonte(100_000);
        let r = medir_negativos(&mut det, &mut src, 600.0, &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(r.ativacoes, 5);
        assert!((r.segundos - 600.0).abs() < 0.1);
        assert!((r.por_hora() - 30.0).abs() < 0.5);
    }

    #[test]
    fn microfone_que_some_vira_erro_e_parar_encerra() {
        let mut det = Periodico { cada: 10, visto: 0 };
        assert!(medir_negativos(&mut det, &mut Fonte(50), 600.0, &AtomicBool::new(false), &mut |_| {}).is_err());
        let r = medir_negativos(&mut det, &mut Fonte(1000), 600.0, &AtomicBool::new(true), &mut |_| {}).unwrap();
        assert_eq!(r.ativacoes, 0);
        assert_eq!(Negativos { ativacoes: 1, segundos: 0.0 }.por_hora(), f64::INFINITY);
    }
}
