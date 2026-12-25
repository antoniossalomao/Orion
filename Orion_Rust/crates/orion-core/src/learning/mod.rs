//! Automelhoria de inteligência (F26.05, ADR 0012): o Orion ajusta sozinho o roteador por tipo de
//! tarefa e os pesos da busca da memória a partir do próprio uso, medido por uma avaliação local.
//!
//! O ciclo: relê os sinais do banco (👍/👎, pedido refeito ou editado, `#pesado`/`#rapido` escrito
//! por você, trecho de memória que a resposta aprovada usou) → monta casos de avaliação na memória do
//! processo, junto dos casos fixos → mede os parâmetros em uso → procura vizinhos melhores → aplica só
//! o candidato que melhora a validação sem piorar nenhum caso → grava a versão no histórico.
//!
//! O que nunca acontece aqui (REGRAS.md: código, persona e política imutáveis para as ferramentas):
//! trocar código, prompt, persona ou política. Os parâmetros têm faixa fixa no código. A avaliação não
//! chama modelo nem rede: a busca roda só com a parte local (palavra-chave e reranker do computador).
//! O histórico guarda números e nomes de parâmetro, nunca o texto das conversas.

pub mod cases;
pub mod evidence;
pub mod history;
pub mod score;
pub mod tuner;

use crate::self_improve::scan::SelfImprove;
use orion_ai::router::RouterParams;
use orion_store::search::SearchTuning;
use orion_store::Store;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub use history::{Historico, Rodada, Versao};
pub use score::Notas;

/// Chave da `meta` que liga e desliga o aprendizado (ausente = ligado).
pub const LIGADO_KEY: &str = "aprendizado:ligado";

/// Tudo o que a automelhoria de inteligência pode ajustar.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Knobs {
    pub roteador: RouterParams,
    pub busca: SearchTuning,
}

impl Knobs {
    /// Os mesmos valores, cortados para as faixas do código.
    pub fn limitado(&self) -> Self {
        Knobs { roteador: self.roteador.limitado(), busca: self.busca.limitado() }
    }

    /// O que mudou de `self` para `outro`, em linhas curtas ("limiar_pesado: 3 → 4").
    pub fn diferencas(&self, outro: &Knobs) -> Vec<String> {
        let mut out = vec![];
        for (i, (a, b)) in self.roteador.campos().iter().zip(outro.roteador.campos()).enumerate() {
            if *a != b {
                out.push(format!("roteador.{}: {a} → {b}", orion_ai::router::FAIXAS[i].0));
            }
        }
        for (i, (a, b)) in self.busca.campos().iter().zip(outro.busca.campos()).enumerate() {
            if (a - b).abs() > 1e-9 {
                out.push(format!("busca.{}: {} → {}", orion_store::search::FAIXAS_BUSCA[i].0, num(*a), num(b)));
            }
        }
        out
    }
}

fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

/// Parâmetros em uso no turno: o agente lê daqui a cada pedido.
#[derive(Default)]
pub struct Live {
    roteador: RwLock<RouterParams>,
}

impl Live {
    pub fn roteador(&self) -> RouterParams {
        *self.roteador.read()
    }
}

/// O ciclo inteiro, com o banco, os parâmetros vivos e a condição de parada.
pub struct Learner {
    memory: Arc<Store>,
    pub live: Arc<Live>,
    /// Interrompe a rodada entre uma medição e outra (conversa em andamento, pânico). F26.03.
    parar: RwLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Fila de automelhoria (F26.01) que recebe o que os parâmetros não resolveram.
    fila: RwLock<Option<Arc<SelfImprove>>>,
    /// Só uma rodada por vez.
    rodando: AtomicBool,
}

impl Learner {
    pub fn new(memory: Arc<Store>) -> Self {
        Learner { memory, live: Arc::new(Live::default()), parar: RwLock::new(Arc::new(|| false)), fila: RwLock::new(None), rodando: AtomicBool::new(false) }
    }

    /// Condição de parada (o núcleo liga depois de criar o agente, que sabe se há conversa).
    pub fn set_parada(&self, parar: Arc<dyn Fn() -> bool + Send + Sync>) {
        *self.parar.write() = parar;
    }

    /// Liga as propostas à fila de automelhoria. Só entram com ela ligada (REGRAS.md: opt-in não liga sozinho).
    pub fn set_fila(&self, fila: Arc<SelfImprove>) {
        *self.fila.write() = Some(fila);
    }

    /// Aprendizado ligado? Ligado por padrão (pedido do Antônio: "automaticamente").
    pub fn ligado(&self) -> bool {
        self.memory.meta_get(LIGADO_KEY).as_deref() != Some("0")
    }

    pub fn set_ligado(&self, on: bool) -> orion_store::Result<()> {
        self.memory.meta_set(LIGADO_KEY, Some(if on { "1" } else { "0" }))
    }

    /// Aplica a versão ativa do histórico (chamado ao subir o núcleo).
    pub fn carregar(&self) -> Knobs {
        let k = history::carregar(&self.memory).ativa_knobs();
        self.aplicar(&k);
        k
    }

    fn aplicar(&self, k: &Knobs) {
        let k = k.limitado();
        *self.live.roteador.write() = k.roteador;
        self.memory.set_search_tuning(k.busca);
    }

    pub fn historico(&self) -> Historico {
        history::carregar(&self.memory)
    }

    /// Uma rodada completa. Devolve `None` se outra rodada já está em andamento.
    pub fn rodar(&self, origem: &str) -> Option<Rodada> {
        if self.rodando.swap(true, Ordering::SeqCst) {
            return None;
        }
        let _solta = Solta(&self.rodando);
        let mut hist = history::carregar(&self.memory);
        let atual = hist.ativa_knobs();
        let colheita = cases::colher(&self.memory);
        let fixos = cases::fixos();
        let ambiente = score::Ambiente::novo(Some(self.memory.clone()));
        let parar = self.parar.read().clone();
        let r = tuner::otimizar(&atual, &colheita.casos, &fixos, &ambiente, &*parar);
        let agora = self.memory.now();
        let mut rodada = Rodada {
            em: agora,
            origem: origem.into(),
            antes: r.antes.clone(),
            candidato: r.candidato_notas.clone(),
            aplicada: None,
            motivo: r.motivo.clone(),
            sinais: colheita.sinais.clone(),
            casos_fixos: fixos.len(),
            casos_aprendidos: colheita.casos.len(),
            aprendidos: colheita.por_familia(),
            sem_solucao: r.sem_solucao.clone(),
        };
        if let Some(novo) = r.aceito {
            let mudancas = atual.diferencas(&novo);
            let numero = hist.nova_versao(agora, "automelhoria", novo, Some(r.antes.clone()), r.candidato_notas.clone(), mudancas, format!("{} casos aprendidos, {} fixos", colheita.casos.len(), fixos.len()));
            rodada.aplicada = Some(numero);
            self.aplicar(&novo);
        }
        hist.registrar_rodada(rodada.clone());
        if let Err(e) = history::gravar(&self.memory, &hist) {
            tracing::warn!("automelhoria: histórico não gravado: {e}");
        }
        let fila = self.fila.read().clone();
        if let Some(f) = fila.filter(|_| !rodada.interrompida()) {
            f.register_evaluations(evidence::evidencias(&rodada));
        }
        Some(rodada)
    }

    /// Volta para a versão `numero` (0 = padrão) criando uma versão nova; nada some do histórico.
    pub fn voltar(&self, numero: u32) -> Result<Versao, String> {
        let mut hist = history::carregar(&self.memory);
        let alvo = hist.knobs_da(numero).ok_or_else(|| format!("versão {numero} não existe"))?;
        if hist.ativa == numero {
            return Err(format!("a versão {numero} já está em uso"));
        }
        let antes = hist.ativa_knobs();
        let mudancas = antes.diferencas(&alvo);
        let n = hist.nova_versao(self.memory.now(), "voltar", alvo, None, None, mudancas, format!("volta para a versão {numero}"));
        history::gravar(&self.memory, &hist).map_err(|e| e.to_string())?;
        self.aplicar(&alvo);
        hist.versoes.iter().find(|v| v.numero == n).cloned().ok_or_else(|| "versão não gravada".into())
    }

    /// Medição sem otimizar: notas dos parâmetros em uso e quantos casos há.
    pub fn medir(&self) -> (Notas, usize, usize) {
        let atual = history::carregar(&self.memory).ativa_knobs();
        let colheita = cases::colher(&self.memory);
        let fixos = cases::fixos();
        let ambiente = score::Ambiente::novo(Some(self.memory.clone()));
        let todos: Vec<&cases::Case> = fixos.iter().chain(colheita.casos.iter()).collect();
        let (notas, _) = score::avaliar(&atual, &todos, &ambiente);
        (notas, fixos.len(), colheita.casos.len())
    }
}

/// O que a proposta mediu (define o local e a referência da evidência).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    Rota,
    Memoria,
    Rejeicoes,
}

/// Item para a fila de automelhoria (F26.01, categoria "inteligência"): o que os parâmetros não
/// resolveram. Só contagens, nunca o texto dos pedidos; a fila decide como mostrar e o que propor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Proposta {
    pub motivo: Motivo,
    pub categoria: &'static str,
    pub titulo: String,
    pub detalhe: String,
}

/// Propostas de uma rodada: casos aprendidos que nenhum ajuste acertou e sinais de resposta ruim
/// que não dizem o que estava certo (desaprovada, refeita, corrigida). Mudança de prompt ou de código só entra
/// por diff aprovado (REGRAS.md: auto-modificação do código exige aprovação explícita).
pub fn propostas(r: &Rodada) -> Vec<Proposta> {
    let mut out = vec![];
    if r.sem_solucao.rota >= 3 {
        out.push(Proposta {
            motivo: Motivo::Rota,
            categoria: "inteligência",
            titulo: "Roteador erra pedidos que os ajustes não alcançam".into(),
            detalhe: format!("{} pedidos com camada marcada por você continuam na camada errada com qualquer ajuste permitido. Pode faltar um sinal novo no roteador (palavra ou formato de pedido).", r.sem_solucao.rota),
        });
    }
    if r.sem_solucao.memoria >= 3 {
        out.push(Proposta {
            motivo: Motivo::Memoria,
            categoria: "inteligência",
            titulo: "Busca da memória não traz itens que as respostas aprovadas usaram".into(),
            detalhe: format!("{} perguntas não trazem entre os 5 primeiros o item que a resposta aprovada usou, nem com outros pesos. Pode faltar sinônimo, vetor ou um trecho menor no índice.", r.sem_solucao.memoria),
        });
    }
    let ruins = r.sinais.ruins();
    if ruins >= 5 && ruins > r.sinais.positivos {
        out.push(Proposta {
            motivo: Motivo::Rejeicoes,
            categoria: "inteligência",
            titulo: "Mais respostas rejeitadas do que aprovadas".into(),
            detalhe: format!("{} rejeitadas ({} desaprovadas, {} refeitas, {} corrigidas) contra {} aprovadas. Vale revisar o prompt ou o modelo padrão, que a automelhoria não muda sozinha.", ruins, r.sinais.negativos, r.sinais.refeitas, r.sinais.correcoes, r.sinais.positivos),
        });
    }
    out
}

/// Solta a trava de "rodando" mesmo se a rodada entrar em pânico.
struct Solta<'a>(&'a AtomicBool);

impl Drop for Solta<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diferencas_listam_so_o_que_mudou() {
        let a = Knobs::default();
        let mut b = a;
        b.roteador.limiar_pesado = 4;
        b.busca.peso_fato = 1.5;
        let d = a.diferencas(&b);
        assert_eq!(d, vec!["roteador.limiar_pesado: 3 → 4".to_string(), "busca.peso_fato: 1,25 → 1,5".to_string()]);
    }

    #[test]
    fn valor_fora_da_faixa_e_cortado() {
        let mut k = Knobs::default();
        k.roteador.limiar_pesado = 99;
        k.busca.rrf_k = f64::NAN;
        let l = k.limitado();
        assert_eq!(l.roteador.limiar_pesado, 6);
        assert_eq!(l.busca.rrf_k, orion_store::search::RRF_K);
    }

    #[test]
    fn ligado_por_padrao_e_desliga() {
        let st = Arc::new(Store::open(":memory:").unwrap());
        let l = Learner::new(st);
        assert!(l.ligado());
        l.set_ligado(false).unwrap();
        assert!(!l.ligado());
    }
}
