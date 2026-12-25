//! Propostas de uma rodada como evidência medida para a fila de automelhoria (F26.01, ADR 0010 e 0012).
//!
//! Só contagens e proporções saem daqui, nunca o texto dos pedidos. O limiar é o de [`super::propostas`]; a
//! fila ainda exige as amostras mínimas dela e calcula a confiança pela fórmula fixa. O local é o código
//! avaliado, com a linha achada na compilação: se a função mudar de nome, o Orion não compila.

use super::{Motivo, Proposta, Rodada};
use crate::self_improve::capture::BUILD_COMMIT;
use crate::self_improve::evidence::{Evidence, Location};

/// Linha (1 = primeira) em que `alvo` começa em `texto`. Roda na compilação.
const fn linha_de(texto: &str, alvo: &str) -> u32 {
    let (t, a) = (texto.as_bytes(), alvo.as_bytes());
    let (mut i, mut linha) = (0, 1);
    while i + a.len() <= t.len() {
        let mut j = 0;
        while j < a.len() && t[i + j] == a[j] {
            j += 1;
        }
        if j == a.len() {
            return linha;
        }
        if t[i] == b'\n' {
            linha += 1;
        }
        i += 1;
    }
    panic!("o código avaliado mudou de nome: atualize learning/evidence.rs")
}

const ROTEADOR: (&str, u32) = ("crates/orion-ai/src/router.rs", linha_de(include_str!("../../../orion-ai/src/router.rs"), "pub fn classificar_com("));
const BUSCA: (&str, u32) = ("crates/orion-store/src/search.rs", linha_de(include_str!("../../../orion-store/src/search.rs"), "pub fn search_with("));
/// A persona só é apontada: é núcleo imutável e quem a muda é você (REGRAS.md: núcleo imutável).
const PERSONA: (&str, u32) = ("crates/orion-core/src/persona.rs", linha_de(include_str!("../persona.rs"), "pub const PERSONA:"));

fn fracao(certos: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        certos as f64 / total as f64
    }
}

/// Uma evidência por proposta da rodada.
pub fn evidencias(r: &Rodada) -> Vec<Evidence> {
    super::propostas(r).iter().map(|p| evidencia(p, r)).collect()
}

fn evidencia(p: &Proposta, r: &Rodada) -> Evidence {
    // (acertos, total, referência, local)
    let (certos, total, reference, (path, line)) = match p.motivo {
        Motivo::Rota => (r.aprendidos.rota.saturating_sub(r.sem_solucao.rota), r.aprendidos.rota, 1.0, ROTEADOR),
        Motivo::Memoria => (r.aprendidos.memoria.saturating_sub(r.sem_solucao.memoria), r.aprendidos.memoria, 1.0, BUSCA),
        // empate entre aprovadas e rejeitadas é a referência: abaixo dela há mais rejeição
        Motivo::Rejeicoes => (r.sinais.positivos, r.sinais.positivos + r.sinais.ruins(), 0.5, PERSONA),
    };
    Evidence::Evaluation {
        name: p.titulo.clone(),
        value: fracao(certos, total),
        reference,
        higher_is_better: true,
        samples: total as u32,
        location: Location::new(path, line),
        commit: BUILD_COMMIT.map(String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::cases::{PorFamilia, Sinais};
    use crate::learning::tuner::SemSolucao;
    use crate::self_improve::evidence::{Aggregate, Verdict};

    fn rodada(rota: (usize, usize), memoria: (usize, usize), sinais: Sinais) -> Rodada {
        Rodada {
            em: 0.0,
            origem: "diaria".into(),
            antes: Default::default(),
            candidato: None,
            aplicada: None,
            motivo: String::new(),
            sinais,
            casos_fixos: 0,
            casos_aprendidos: rota.1 + memoria.1,
            aprendidos: PorFamilia { rota: rota.1, memoria: memoria.1 },
            sem_solucao: SemSolucao { rota: rota.0, memoria: memoria.0 },
        }
    }

    #[test]
    fn linha_e_a_do_texto() {
        assert_eq!(linha_de("a\nb\nfn x()", "fn x("), 3);
        assert_eq!(linha_de("fn x()", "fn x("), 1);
    }

    #[test]
    fn so_vira_evidencia_o_que_e_proposta() {
        assert!(evidencias(&rodada((2, 40), (0, 40), Sinais::default())).is_empty());
        let evs = evidencias(&rodada((4, 40), (3, 60), Sinais { positivos: 10, negativos: 15, refeitas: 5, ..Default::default() }));
        let medidas: Vec<(f64, u32, String)> = evs
            .iter()
            .map(|e| match e {
                Evidence::Evaluation { value, samples, location, .. } => (*value, *samples, location.path.clone()),
                outra => panic!("{outra:?}"),
            })
            .collect();
        assert_eq!(medidas, [(0.9, 40, ROTEADOR.0.to_string()), (0.95, 60, BUSCA.0.to_string()), (10.0 / 30.0, 30, PERSONA.0.to_string())]);
        assert_eq!(evs[0].verdict(1, &Aggregate::default(), false), Verdict::Confidence(0.75));
    }

    #[test]
    fn pouca_amostra_a_fila_nao_aceita() {
        let evs = evidencias(&rodada((5, 12), (0, 0), Sinais::default()));
        assert_eq!(evs[0].verdict(1, &Aggregate::default(), false), Verdict::Nothing);
    }
}
