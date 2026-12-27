//! Medição de cada pedido do modo ao vivo (F28.01): cinco tempos, para ver qual etapa atrasa.
//! Fim da fala → texto pronto → decisão (regra ou agente) → ação → janela relida. Só números e o tipo do
//! pedido; nada do que foi dito ou digitado (REGRAS.md: toda saída de dado fica registrada, sem conteúdo).

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Instant;

pub const ETAPAS: [&str; 5] = ["fim_da_fala", "texto_pronto", "decisao", "acao", "janela_relida"];
const GUARDADAS: usize = 50;

/// Um pedido em andamento.
#[derive(Debug, Clone)]
pub struct Cronometro {
    inicio: Instant,
    marcas: [Option<u128>; 5],
    pub origem: &'static str,
    pub caminho: &'static str,
}

impl Cronometro {
    /// Começa no fim da fala (voz) ou no envio do texto.
    pub fn novo(origem: &'static str) -> Self {
        let mut c = Self { inicio: Instant::now(), marcas: [None; 5], origem, caminho: "" };
        c.marcas[0] = Some(0);
        c
    }

    /// Para a voz: o fim da fala foi antes de o texto ficar pronto.
    pub fn desde(origem: &'static str, fim_da_fala: Instant) -> Self {
        let mut c = Self { inicio: fim_da_fala, marcas: [None; 5], origem, caminho: "" };
        c.marcas[0] = Some(0);
        c
    }

    pub fn marcar(&mut self, etapa: usize) {
        if let Some(m) = self.marcas.get_mut(etapa) {
            *m = Some(self.inicio.elapsed().as_millis());
        }
    }

    pub fn json(&self) -> Value {
        let mut v = json!({"origem": self.origem, "caminho": self.caminho});
        for (i, e) in ETAPAS.iter().enumerate() {
            v[*e] = json!(self.marcas[i]);
        }
        v
    }

    /// Do fim da fala até a ação (meta da fase 3: até 1 s num comando simples).
    pub fn ate_a_acao(&self) -> Option<u128> {
        self.marcas[3]
    }
}

#[derive(Debug, Default)]
pub struct Medicoes {
    feitas: VecDeque<Value>,
}

impl Medicoes {
    pub fn guardar(&mut self, c: &Cronometro) {
        if self.feitas.len() >= GUARDADAS {
            self.feitas.pop_front();
        }
        self.feitas.push_back(c.json());
    }

    pub fn ultimas(&self, n: usize) -> Vec<Value> {
        self.feitas.iter().rev().take(n).cloned().collect()
    }

    /// Mediana de cada etapa, em ms, por caminho (regra ou agente).
    pub fn resumo(&self) -> Value {
        let mut out = json!({});
        for caminho in ["regra", "agente"] {
            let mut etapas = json!({});
            for e in ETAPAS.iter().skip(1) {
                let mut v: Vec<u64> = self.feitas.iter().filter(|m| m["caminho"] == caminho).filter_map(|m| m[*e].as_u64()).collect();
                v.sort_unstable();
                etapas[*e] = if v.is_empty() { Value::Null } else { json!(v[v.len() / 2]) };
            }
            out[caminho] = etapas;
        }
        out
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_numeros_e_mediana_por_caminho() {
        let mut m = Medicoes::default();
        for _ in 0..3 {
            let mut c = Cronometro::novo("texto");
            c.caminho = "regra";
            c.marcar(1);
            c.marcar(2);
            c.marcar(3);
            m.guardar(&c);
        }
        let r = m.resumo();
        assert!(r["regra"]["acao"].is_u64());
        assert!(r["agente"]["acao"].is_null());
        let u = &m.ultimas(1)[0];
        assert_eq!(u.as_object().unwrap().len(), 7, "origem, caminho e cinco tempos: nada do pedido");
    }
}
