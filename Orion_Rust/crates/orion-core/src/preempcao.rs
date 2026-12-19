//! Preempção de tarefas pesadas (F13.04): enquanto você conversa com o Orion, o trabalho em
//! segundo plano cede a vez para não disputar cota nem máquina com a conversa.
//!
//! Cada turno interativo (chat, voz, Telegram, canvas) segura uma guarda enquanto o fluxo de
//! eventos vive. Com uma guarda ativa, ou até `FOLGA` depois da última, o Orion está
//! "conversando": a fila de tarefas em segundo plano não começa nada novo, as tarefas que já
//! rodam param no próximo passo (nunca no meio de uma resposta do modelo nem de uma ferramenta)
//! e a pesquisa noturna espera antes do próximo assunto. Quando a conversa esfria, tudo retoma
//! de onde parou. Pausar não cancela nada e o tempo parado não conta no teto de minutos.

use crate::agent::EventStream;
use futures::StreamExt;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Quanto tempo depois do último turno a conversa ainda conta como em andamento: dá tempo de ler
/// a resposta e escrever a próxima mensagem sem que as tarefas pesadas voltem no meio.
pub const FOLGA: Duration = Duration::from_secs(120);
/// De quanto em quanto tempo quem está cedendo confere se a conversa já esfriou.
const CONFERIR: Duration = Duration::from_secs(1);

pub struct Preempcao {
    ativas: AtomicUsize,
    ultima: Mutex<Option<Instant>>,
    folga: Duration,
    /// Modo jogo ligado (F25.05): o trabalho de fundo cede como cede à conversa.
    jogo: AtomicBool,
}

impl Default for Preempcao {
    fn default() -> Self {
        Preempcao::new(FOLGA)
    }
}

/// Mantém a conversa marcada como em andamento enquanto existir.
pub struct Guarda {
    dono: Arc<Preempcao>,
}

impl Drop for Guarda {
    fn drop(&mut self) {
        *self.dono.ultima.lock() = Some(Instant::now());
        self.dono.ativas.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Preempcao {
    pub fn new(folga: Duration) -> Self {
        Preempcao { ativas: AtomicUsize::new(0), ultima: Mutex::new(None), folga, jogo: AtomicBool::new(false) }
    }

    /// Marca o começo de um turno interativo; a conversa fica em andamento até a guarda cair.
    pub fn guarda(self: &Arc<Self>) -> Guarda {
        self.ativas.fetch_add(1, Ordering::SeqCst);
        *self.ultima.lock() = Some(Instant::now());
        Guarda { dono: self.clone() }
    }

    /// Embrulha o fluxo de um turno interativo: a guarda vive enquanto o fluxo viver.
    pub fn acompanhar(self: &Arc<Self>, mut fluxo: EventStream) -> EventStream {
        let guarda = self.guarda();
        Box::pin(async_stream::stream! {
            let _guarda = guarda;
            while let Some(ev) = fluxo.next().await {
                yield ev;
            }
        })
    }

    /// Há turno interativo rodando ou o último terminou há menos de `folga`.
    pub fn conversando(&self) -> bool {
        if self.ativas.load(Ordering::SeqCst) > 0 {
            return true;
        }
        self.ultima.lock().is_some_and(|t| t.elapsed() < self.folga)
    }

    /// Liga ou desliga o modo jogo (F25.05).
    pub fn set_jogando(&self, on: bool) {
        self.jogo.store(on, Ordering::SeqCst);
    }

    pub fn jogando(&self) -> bool {
        self.jogo.load(Ordering::SeqCst)
    }

    /// O trabalho pesado precisa dar a vez: há conversa em andamento ou você está jogando.
    pub fn deve_ceder(&self) -> bool {
        self.jogando() || self.conversando()
    }

    /// Espera a conversa esfriar (e o jogo acabar) e devolve quanto tempo ficou parado (zero se nem
    /// precisou).
    pub async fn ceder(&self) -> Duration {
        let inicio = Instant::now();
        while self.deve_ceder() {
            tokio::time::sleep(CONFERIR).await;
        }
        inicio.elapsed()
    }
}

