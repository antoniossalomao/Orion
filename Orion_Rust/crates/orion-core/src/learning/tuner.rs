//! Busca de parâmetros melhores e a porta que decide se um candidato entra.
//!
//! Busca por coordenadas: um parâmetro por vez, passos pequenos dentro da faixa, aceitando o passo só
//! se a nota de treino sobe e nenhum caso (fixo ou aprendido, de treino ou de validação) fica abaixo
//! da nota que tinha com a versão ativa. No fim, o candidato só vale se a validação, que a busca não
//! usou para escolher, também subir pelo menos `MIN_GANHO`. Determinístico: mesmos casos, mesmo
//! resultado.

use super::cases::{Case, Familia, Origem};
use super::score::{nota_do_caso, resumir, Ambiente, Notas};
use super::Knobs;
use orion_ai::router::RouterParams;
use orion_store::search::SearchTuning;
use serde::{Deserialize, Serialize};

/// Mínimo de casos aprendidos para tentar ajustar (abaixo disso, só mede).
pub const MIN_APRENDIDOS: usize = 8;
/// Quanto a validação precisa subir (de 0 a 1) para o candidato entrar.
pub const MIN_GANHO: f64 = 0.01;
/// Voltas da busca por coordenadas.
pub const VOLTAS: usize = 3;

const PASSOS_INT: [i32; 4] = [-1, 1, -2, 2];
const PASSOS_PESO: [f64; 4] = [-0.15, 0.15, -0.3, 0.3];
const PASSOS_RRF: [f64; 4] = [-15.0, 15.0, -30.0, 30.0];

/// Casos aprendidos que nenhum candidato acertou: viram proposta para a fila de automelhoria.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SemSolucao {
    pub rota: usize,
    pub memoria: usize,
}

#[derive(Debug, Clone)]
pub struct Resultado {
    pub antes: Notas,
    pub candidato_notas: Option<Notas>,
    pub aceito: Option<Knobs>,
    pub motivo: String,
    pub sem_solucao: SemSolucao,
}

/// Um passo numa coordenada; `None` se cai fora da faixa ou não muda nada.
fn vizinho(k: &Knobs, coord: usize, passo: usize) -> Option<(Knobs, Familia)> {
    let mut novo = *k;
    if coord < 9 {
        let mut c = k.roteador.campos();
        c[coord] += PASSOS_INT[passo];
        novo.roteador = RouterParams::de_campos(c);
        (novo.roteador != k.roteador).then_some((novo, Familia::Rota))
    } else {
        let i = coord - 9;
        let mut c = k.busca.campos();
        c[i] += if i == 3 { PASSOS_RRF[passo] } else { PASSOS_PESO[passo] };
        c[i] = (c[i] * 100.0).round() / 100.0;
        novo.busca = SearchTuning::de_campos(c);
        (novo.busca != k.busca).then_some((novo, Familia::Memoria))
    }
}

fn subconjunto(casos: &[&Case], notas: &[f64], validacao: bool) -> Notas {
    let (c, n): (Vec<&Case>, Vec<f64>) = casos.iter().zip(notas).filter(|(c, _)| c.validacao() == validacao).map(|(c, n)| (*c, *n)).unzip();
    resumir(&c, &n)
}

/// Procura um ajuste melhor que `atual`. `parar` é consultado antes de cada medição.
pub fn otimizar(atual: &Knobs, aprendidos: &[Case], fixos: &[Case], amb: &Ambiente, parar: &dyn Fn() -> bool) -> Resultado {
    let todos: Vec<&Case> = fixos.iter().chain(aprendidos.iter()).collect();
    let base: Vec<f64> = todos.iter().map(|c| nota_do_caso(atual, c, amb)).collect();
    let antes = resumir(&todos, &base);
    let zerados = |notas: &[f64]| {
        let mut s = SemSolucao::default();
        for (c, n) in todos.iter().zip(notas) {
            if c.origem == Origem::Aprendido && *n == 0.0 {
                match c.familia {
                    Familia::Rota => s.rota += 1,
                    Familia::Memoria => s.memoria += 1,
                }
            }
        }
        s
    };
    let sem_mudar = |motivo: String, s: SemSolucao| Resultado { antes: antes.clone(), candidato_notas: None, aceito: None, motivo, sem_solucao: s };
    if aprendidos.len() < MIN_APRENDIDOS {
        return sem_mudar(format!("poucos casos aprendidos ({} de {MIN_APRENDIDOS}); só medi", aprendidos.len()), zerados(&base));
    }
    let treino_base = subconjunto(&todos, &base, false).geral;
    let (mut cur, mut cur_notas, mut cur_treino) = (*atual, base.clone(), treino_base);
    for _ in 0..VOLTAS {
        let mut melhorou = false;
        for coord in 0..13 {
            for passo in 0..PASSOS_INT.len() {
                let Some((cand, familia)) = vizinho(&cur, coord, passo) else { continue };
                if parar() {
                    return sem_mudar("interrompida: você voltou a usar o computador".into(), zerados(&cur_notas));
                }
                let notas: Vec<f64> = todos
                    .iter()
                    .zip(&cur_notas)
                    .map(|(c, n)| if c.familia == familia { nota_do_caso(&cand, c, amb) } else { *n })
                    .collect();
                // nenhum caso abaixo do que tinha com a versão ativa
                if notas.iter().zip(&base).any(|(n, b)| *n < b - 1e-9) {
                    continue;
                }
                let treino = subconjunto(&todos, &notas, false).geral;
                if treino > cur_treino + 1e-9 {
                    (cur, cur_notas, cur_treino) = (cand, notas, treino);
                    melhorou = true;
                }
            }
        }
        if !melhorou {
            break;
        }
    }
    let s = zerados(&cur_notas);
    if cur == *atual {
        return sem_mudar("nenhum ajuste melhorou sem piorar algum caso".into(), s);
    }
    let depois = resumir(&todos, &cur_notas);
    let (val_base, val_cand) = (subconjunto(&todos, &base, true).geral, subconjunto(&todos, &cur_notas, true).geral);
    if val_cand < val_base + MIN_GANHO {
        return Resultado {
            antes,
            candidato_notas: Some(depois),
            aceito: None,
            motivo: format!("o ajuste melhorou o treino, mas não a validação ({:.3} → {:.3}); ficou de fora", val_base, val_cand),
            sem_solucao: s,
        };
    }
    Resultado {
        antes,
        candidato_notas: Some(depois),
        aceito: Some(cur),
        motivo: format!("validação {:.3} → {:.3}, treino {:.3} → {:.3}, nenhum caso piorou", val_base, val_cand, treino_base, cur_treino),
        sem_solucao: s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::cases::{fixos, Esperado};
    use orion_ai::router::{PESADO, RAPIDO};

    fn rota(texto: &str, camada: &str, i: usize) -> Case {
        Case {
            chave: format!("teste-{i}-{texto}"),
            familia: Familia::Rota,
            consulta: texto.into(),
            esperado: Esperado::Camada(camada.into()),
            peso: 1.0,
            origem: Origem::Aprendido,
            projeto: None,
        }
    }

    #[test]
    fn poucos_casos_so_mede() {
        let amb = Ambiente::novo(None);
        let r = otimizar(&Knobs::default(), &[rota("oi", RAPIDO, 0)], &fixos(), &amb, &|| false);
        assert!(r.aceito.is_none());
        assert!(r.motivo.contains("poucos casos"));
    }

    #[test]
    fn aprende_codigo_colado_como_pesado_sem_piorar_os_fixos() {
        // o Antônio mandou #pesado em vários erros colados que o roteador padrão mandava ao rápido
        let erros = [
            "Traceback (most recent call last):\n  File \"app.py\", line 3\nKeyError: 'id'",
            "Error: cannot find module 'react'",
            "Traceback (most recent call last):\n  File \"run.py\", line 9\nTypeError: x",
            "Exception in thread main java.lang.NullPointerException",
            "Error: ENOENT: no such file or directory, open 'a.txt'",
            "Traceback (most recent call last):\n  File \"b.py\", line 1\nImportError: y",
            "Error: listen EADDRINUSE: address already in use :::3000",
            "Traceback (most recent call last):\n  File \"c.py\", line 7\nValueError: z",
            "Error: Request failed with status code 500",
            "Traceback (most recent call last):\n  File \"d.py\", line 2\nOSError: w",
            "Exception: timeout while waiting for the database",
            "Error: unexpected end of JSON input",
        ];
        let aprendidos: Vec<Case> = erros.iter().enumerate().map(|(i, t)| rota(t, PESADO, i)).collect();
        let amb = Ambiente::novo(None);
        let fixos = fixos();
        let r = otimizar(&Knobs::default(), &aprendidos, &fixos, &amb, &|| false);
        let novo = r.aceito.expect(&r.motivo);
        assert!(novo.roteador.codigo > RouterParams::default().codigo || novo.roteador.limiar_pesado < RouterParams::default().limiar_pesado);
        // nenhum caso fixo piorou
        for c in &fixos {
            assert!(nota_do_caso(&novo, c, &amb) >= nota_do_caso(&Knobs::default(), c, &amb), "piorou: {}", c.consulta);
        }
        assert!(r.candidato_notas.unwrap().geral > r.antes.geral);
    }

    #[test]
    fn rotulos_contraditorios_nao_mudam_nada() {
        let mut aprendidos = vec![];
        for i in 0..10 {
            aprendidos.push(rota("me explica isso", PESADO, i));
            aprendidos.push(rota("me explica isso", RAPIDO, i + 100));
        }
        let amb = Ambiente::novo(None);
        let r = otimizar(&Knobs::default(), &aprendidos, &fixos(), &amb, &|| false);
        assert!(r.aceito.is_none(), "{}", r.motivo);
    }

    #[test]
    fn para_quando_pedido() {
        let aprendidos: Vec<Case> = (0..10).map(|i| rota(&format!("Error: falha {i}"), PESADO, i)).collect();
        let amb = Ambiente::novo(None);
        let r = otimizar(&Knobs::default(), &aprendidos, &fixos(), &amb, &|| true);
        assert!(r.aceito.is_none());
        assert!(r.motivo.starts_with("interrompida"));
    }
}
