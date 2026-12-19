//! Avaliação determinística e local: cada caso tem nota de 0 a 1 sob um conjunto de parâmetros.
//!
//! - rota: 1 se o roteador escolhe a camada esperada, 0 se não;
//! - memória: 1/posição do item esperado entre os `K` primeiros da busca, 0 se não aparece.
//!
//! A busca roda com `local_only` (sem a parte vetorial, que pode ser uma API) e com o reranker do
//! computador atrás de um cache: a mesma pergunta e o mesmo trecho não são reavaliados a cada medição.

use super::cases::{Case, Esperado, Familia};
use super::Knobs;
use orion_ai::router::classificar_com;
use orion_store::search::{Kind, RerankerChoice, SearchOptions};
use orion_store::{DataScope, Reranker, Store};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Quantos itens da busca contam (o mesmo `memory_k` do agente).
pub const K: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notas {
    /// Média das famílias presentes, de 0 a 1.
    pub geral: f64,
    pub rota: Option<f64>,
    pub memoria: Option<f64>,
    pub casos: usize,
    /// Casos com nota acima de zero.
    pub acertos: usize,
}

impl Notas {
    /// "82,5" (geral em pontos de 0 a 100).
    pub fn pontos(&self) -> String {
        format!("{:.1}", self.geral * 100.0).replace('.', ",")
    }
}

/// Reranker com memória das notas já calculadas nesta rodada.
pub struct RerankerComCache {
    dentro: Arc<dyn Reranker>,
    notas: Mutex<HashMap<(String, String), f32>>,
}

impl Reranker for RerankerComCache {
    fn score(&self, pergunta: &str, trechos: &[String]) -> anyhow::Result<Vec<f32>> {
        let faltam: Vec<String> = {
            let n = self.notas.lock();
            trechos.iter().filter(|t| !n.contains_key(&(pergunta.to_string(), (*t).clone()))).cloned().collect()
        };
        if !faltam.is_empty() {
            let novas = self.dentro.score(pergunta, &faltam)?;
            anyhow::ensure!(novas.len() == faltam.len(), "reranker devolveu notas a menos");
            let mut n = self.notas.lock();
            for (t, v) in faltam.into_iter().zip(novas) {
                n.insert((pergunta.to_string(), t), v);
            }
        }
        let n = self.notas.lock();
        Ok(trechos.iter().map(|t| n[&(pergunta.to_string(), t.clone())]).collect())
    }
}

/// Onde os casos de memória rodam: a base fixa (em memória, populada com `memory::eval`) para os
/// casos fixos e o banco de verdade para os aprendidos.
pub struct Ambiente {
    fixa: Store,
    real: Option<Arc<Store>>,
    reranker_real: Option<Arc<dyn Reranker>>,
}

impl Ambiente {
    pub fn novo(real: Option<Arc<Store>>) -> Self {
        let fixa = Store::open(":memory:").expect("banco em memória da avaliação");
        if let Err(e) = crate::memory::eval::popular(&fixa) {
            tracing::warn!("automelhoria: base fixa incompleta: {e}");
        }
        let reranker_real = real.as_ref().and_then(|s| s.reranker.lock().clone()).map(|r| {
            Arc::new(RerankerComCache { dentro: r, notas: Mutex::new(HashMap::new()) }) as Arc<dyn Reranker>
        });
        Ambiente { fixa, real, reranker_real }
    }
}

fn posicao(hits: &[orion_store::search::Hit], esperado: &Esperado) -> Option<usize> {
    hits.iter().position(|h| match esperado {
        Esperado::Item(k, id) => h.kind == *k && h.id == *id,
        Esperado::Texto(k, t) => h.kind == *k && h.text.to_lowercase().contains(&t.to_lowercase()),
        Esperado::Camada(_) => false,
    })
}

/// Nota de um caso sob `knobs`.
pub fn nota_do_caso(knobs: &Knobs, c: &Case, amb: &Ambiente) -> f64 {
    match (&c.familia, &c.esperado) {
        (Familia::Rota, Esperado::Camada(camada)) => {
            if classificar_com(&c.consulta, 0, &knobs.roteador).camada == *camada {
                1.0
            } else {
                0.0
            }
        }
        (Familia::Memoria, esperado @ (Esperado::Item(..) | Esperado::Texto(..))) => {
            let (store, reranker): (&Store, RerankerChoice) = match esperado {
                Esperado::Texto(..) => (&amb.fixa, RerankerChoice::Nenhum),
                _ => match &amb.real {
                    Some(s) => (s.as_ref(), amb.reranker_real.clone().map_or(RerankerChoice::Nenhum, RerankerChoice::Este)),
                    None => return 0.0,
                },
            };
            let opcoes = SearchOptions { tuning: knobs.busca, local_only: true, reranker };
            let escopo = DataScope::project(c.projeto.clone(), true);
            let hits = orion_store::with_scope(escopo, || store.search_with(&c.consulta, K, &Kind::ALL, &opcoes)).unwrap_or_default();
            posicao(&hits, esperado).map_or(0.0, |p| 1.0 / (p as f64 + 1.0))
        }
        _ => 0.0,
    }
}

/// Junta as notas por caso em notas por família (média ponderada pelo peso do caso).
pub fn resumir(casos: &[&Case], notas: &[f64]) -> Notas {
    let mut soma: HashMap<Familia, (f64, f64)> = HashMap::new();
    let mut acertos = 0;
    for (c, n) in casos.iter().zip(notas) {
        let e = soma.entry(c.familia).or_insert((0.0, 0.0));
        e.0 += c.peso * n;
        e.1 += c.peso;
        if *n > 0.0 {
            acertos += 1;
        }
    }
    let media = |f: Familia| soma.get(&f).filter(|(_, w)| *w > 0.0).map(|(s, w)| s / w);
    let (rota, memoria) = (media(Familia::Rota), media(Familia::Memoria));
    let presentes: Vec<f64> = [rota, memoria].into_iter().flatten().collect();
    let geral = if presentes.is_empty() { 0.0 } else { presentes.iter().sum::<f64>() / presentes.len() as f64 };
    Notas { geral, rota, memoria, casos: casos.len(), acertos }
}

/// Nota de cada caso e o resumo.
pub fn avaliar(knobs: &Knobs, casos: &[&Case], amb: &Ambiente) -> (Notas, Vec<f64>) {
    let notas: Vec<f64> = casos.iter().map(|c| nota_do_caso(knobs, c, amb)).collect();
    (resumir(casos, &notas), notas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::cases::fixos;

    #[test]
    fn padrao_acerta_a_memoria_fixa_e_mede_as_rotas() {
        let amb = Ambiente::novo(None);
        let fixos = fixos();
        let todos: Vec<&Case> = fixos.iter().collect();
        let (n, _) = avaliar(&Knobs::default(), &todos, &amb);
        assert!(n.memoria.unwrap() >= 0.8, "memória fixa: {:?}", n.memoria);
        assert!(n.rota.unwrap() > 0.5, "rotas fixas: {:?}", n.rota);
        assert_eq!(n.casos, fixos.len());
    }

    #[test]
    fn reranker_com_cache_nao_recalcula() {
        struct Conta(Mutex<usize>);
        impl Reranker for Conta {
            fn score(&self, _: &str, t: &[String]) -> anyhow::Result<Vec<f32>> {
                *self.0.lock() += t.len();
                Ok(t.iter().map(|x| x.len() as f32).collect())
            }
        }
        let dentro = Arc::new(Conta(Mutex::new(0)));
        let c = RerankerComCache { dentro: dentro.clone(), notas: Mutex::new(HashMap::new()) };
        let t = vec!["a".to_string(), "bb".to_string()];
        assert_eq!(c.score("q", &t).unwrap(), vec![1.0, 2.0]);
        assert_eq!(c.score("q", &t).unwrap(), vec![1.0, 2.0]);
        assert_eq!(*dentro.0.lock(), 2);
    }
}
