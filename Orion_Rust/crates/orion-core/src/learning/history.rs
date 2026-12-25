//! Histórico versionado dos parâmetros, na tabela `meta` do próprio banco.
//!
//! Cada versão guarda os parâmetros, de onde veio (automelhoria ou volta), as notas antes e depois e o
//! que mudou. Voltar cria uma versão nova: nada some. As rodadas (com ou sem mudança) ficam numa lista
//! curta à parte, para a tela mostrar o que o Orion mediu e por que não mudou. Só números e nomes de
//! parâmetro, nunca texto de conversa.

use super::cases::{PorFamilia, Sinais};
use super::score::Notas;
use super::tuner::SemSolucao;
use super::Knobs;
use orion_store::Store;
use serde::{Deserialize, Serialize};

pub const CHAVE: &str = "aprendizado:historico";
pub const MAX_VERSOES: usize = 30;
pub const MAX_RODADAS: usize = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Versao {
    pub numero: u32,
    pub criada_em: f64,
    /// "automelhoria" ou "voltar".
    pub origem: String,
    pub knobs: Knobs,
    #[serde(default)]
    pub antes: Option<Notas>,
    #[serde(default)]
    pub depois: Option<Notas>,
    #[serde(default)]
    pub mudancas: Vec<String>,
    #[serde(default)]
    pub nota: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rodada {
    pub em: f64,
    /// "diaria" ou "manual".
    pub origem: String,
    pub antes: Notas,
    #[serde(default)]
    pub candidato: Option<Notas>,
    /// Número da versão criada, se o ajuste entrou.
    #[serde(default)]
    pub aplicada: Option<u32>,
    pub motivo: String,
    #[serde(default)]
    pub sinais: Sinais,
    #[serde(default)]
    pub casos_fixos: usize,
    #[serde(default)]
    pub casos_aprendidos: usize,
    /// Os aprendidos, separados por família (ausente nas rodadas antigas).
    #[serde(default)]
    pub aprendidos: PorFamilia,
    #[serde(default)]
    pub sem_solucao: SemSolucao,
}

impl Rodada {
    /// A rodada parou no meio porque você voltou a usar o computador: as contagens não valem como prova.
    pub fn interrompida(&self) -> bool {
        self.motivo.starts_with("interrompida")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Historico {
    pub versoes: Vec<Versao>,
    /// Versão em uso; 0 é o padrão do código.
    pub ativa: u32,
    pub rodadas: Vec<Rodada>,
}

impl Historico {
    /// Parâmetros de uma versão (0 = padrão).
    pub fn knobs_da(&self, numero: u32) -> Option<Knobs> {
        if numero == 0 {
            return Some(Knobs::default());
        }
        self.versoes.iter().find(|v| v.numero == numero).map(|v| v.knobs.limitado())
    }

    /// Parâmetros em uso; versão ativa que sumiu do histórico volta ao padrão.
    pub fn ativa_knobs(&self) -> Knobs {
        self.knobs_da(self.ativa).unwrap_or_default()
    }

    /// Acrescenta e ativa uma versão; devolve o número dela.
    #[allow(clippy::too_many_arguments)]
    pub fn nova_versao(&mut self, em: f64, origem: &str, knobs: Knobs, antes: Option<Notas>, depois: Option<Notas>, mudancas: Vec<String>, nota: String) -> u32 {
        let numero = self.versoes.iter().map(|v| v.numero).max().unwrap_or(0) + 1;
        self.versoes.push(Versao { numero, criada_em: em, origem: origem.into(), knobs: knobs.limitado(), antes, depois, mudancas, nota });
        self.ativa = numero;
        // a ativa nunca sai, mesmo passando do limite
        while self.versoes.len() > MAX_VERSOES {
            let Some(i) = self.versoes.iter().position(|v| v.numero != self.ativa) else { break };
            self.versoes.remove(i);
        }
        numero
    }

    pub fn registrar_rodada(&mut self, r: Rodada) {
        self.rodadas.push(r);
        let sobra = self.rodadas.len().saturating_sub(MAX_RODADAS);
        self.rodadas.drain(..sobra);
    }
}

/// Lê o histórico; ausente ou ilegível vira o padrão (e avisa no log).
pub fn carregar(store: &Store) -> Historico {
    match store.meta_get(CHAVE) {
        None => Historico::default(),
        Some(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
            tracing::warn!("automelhoria: histórico ilegível, usando o padrão: {e}");
            Historico::default()
        }),
    }
}

pub fn gravar(store: &Store, h: &Historico) -> orion_store::Result<()> {
    let t = serde_json::to_string(h).map_err(|e| orion_store::StoreError::Other(e.to_string()))?;
    store.meta_set(CHAVE, Some(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versao_nova_ativa_e_ida_e_volta_no_banco() {
        let st = Store::open(":memory:").unwrap();
        let mut h = carregar(&st);
        assert_eq!(h.ativa, 0);
        let mut k = Knobs::default();
        k.roteador.codigo = 3;
        let n = h.nova_versao(1.0, "automelhoria", k, None, None, vec!["roteador.codigo: 2 → 3".into()], String::new());
        assert_eq!((n, h.ativa), (1, 1));
        gravar(&st, &h).unwrap();
        let lido = carregar(&st);
        assert_eq!(lido.ativa_knobs().roteador.codigo, 3);
        assert_eq!(lido.knobs_da(0), Some(Knobs::default()));
    }

    #[test]
    fn limite_de_versoes_preserva_a_ativa() {
        let mut h = Historico::default();
        for i in 0..(MAX_VERSOES + 5) {
            h.nova_versao(i as f64, "automelhoria", Knobs::default(), None, None, vec![], String::new());
        }
        assert_eq!(h.versoes.len(), MAX_VERSOES);
        assert!(h.versoes.iter().any(|v| v.numero == h.ativa));
    }
}
