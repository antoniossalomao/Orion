//! Índice vetorial em memória sobre vetores guardados em tabela comum.
//!
//! Os vetores moram na tabela `vectors` (a fonte da verdade, vai no backup); a matriz só é
//! carregada na primeira busca e invalidada a cada escrita. Força bruta: para uma memória
//! pessoal responde em milissegundos.

use std::collections::HashMap;

/// float32 de norma 1: o produto interno passa a ser o cosseno.
pub fn normalizar(v: &[f32]) -> Vec<f32> {
    let norma = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norma > 0.0 { v.iter().map(|x| x / norma).collect() } else { v.to_vec() }
}

/// Bytes little-endian iguais aos do `numpy.tobytes()` do Python.
pub fn para_blob(v: &[f32]) -> Vec<u8> {
    normalizar(v).iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn de_blob(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

/// Vetores de um tipo numa matriz contígua (linha `i` = `dados[i*dim..(i+1)*dim]`): uma alocação só,
/// em vez de uma por vetor, e leitura sequencial na busca.
struct Matriz {
    ids: Vec<i64>,
    dim: usize,
    dados: Vec<f32>,
}

impl Matriz {
    /// Vetores de outra dimensão (modelo trocado sem `reset_vectors`) ficam de fora em vez de
    /// desalinhar a matriz.
    fn de_linhas(linhas: Vec<(i64, Vec<u8>)>) -> Self {
        let dim = linhas.first().map_or(0, |(_, b)| b.len() / 4);
        let mut m = Matriz { ids: Vec::with_capacity(linhas.len()), dim, dados: Vec::with_capacity(linhas.len() * dim) };
        for (id, b) in linhas {
            if b.len() / 4 != dim {
                continue;
            }
            m.ids.push(id);
            m.dados.extend(b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])));
        }
        m
    }
}

/// Produto interno com 8 somas independentes: o compilador consegue usar instruções vetoriais
/// (a soma única em sequência obriga a somar um termo por vez).
fn produto_interno(a: &[f32], b: &[f32]) -> f32 {
    let (ca, cb) = (a.chunks_exact(8), b.chunks_exact(8));
    let resto: f32 = ca.remainder().iter().zip(cb.remainder()).map(|(x, y)| x * y).sum();
    let mut acc = [0f32; 8];
    for (x, y) in ca.zip(cb) {
        for i in 0..8 {
            acc[i] += x[i] * y[i];
        }
    }
    acc.iter().sum::<f32>() + resto
}

#[derive(Default)]
pub struct VectorIndex {
    dados: HashMap<String, Matriz>,
}

impl VectorIndex {
    pub fn invalidar(&mut self, kind: Option<&str>) {
        match kind {
            None => self.dados.clear(),
            Some(k) => {
                let prefixo = format!("{k}@");
                self.dados.retain(|key, _| key != k && !key.starts_with(&prefixo))
            }
        }
    }

    /// Ids dos `k` vetores mais parecidos com `consulta` (do mais para o menos). Se `carregar`
    /// falha (banco ocupado, por exemplo), devolve vazio sem guardar nada: a próxima busca tenta
    /// de novo em vez de ficar com um índice vazio até a próxima escrita.
    pub fn topk(
        &mut self,
        kind: &str,
        consulta: &[f32],
        k: usize,
        carregar: impl FnOnce() -> Option<Vec<(i64, Vec<u8>)>>,
    ) -> Vec<i64> {
        let m = match self.dados.entry(kind.to_string()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => match carregar() {
                Some(linhas) => e.insert(Matriz::de_linhas(linhas)),
                None => return vec![],
            },
        };
        let q = normalizar(consulta);
        if m.ids.is_empty() || k == 0 || m.dim != q.len() {
            return vec![];
        }
        let mut notas: Vec<(usize, f32)> = m.dados.chunks_exact(m.dim).map(|v| produto_interno(v, &q)).enumerate().collect();
        // só os `k` melhores precisam de ordem: seleção parcial em O(n) e ordenação de `k`
        let mais_parecido = |a: &(usize, f32), b: &(usize, f32)| b.1.total_cmp(&a.1);
        if notas.len() > k {
            notas.select_nth_unstable_by(k - 1, mais_parecido);
            notas.truncate(k);
        }
        notas.sort_by(mais_parecido);
        notas.into_iter().map(|(i, _)| m.ids[i]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linha(id: i64, v: &[f32]) -> (i64, Vec<u8>) {
        (id, para_blob(v))
    }

    #[test]
    fn carga_que_falha_nao_fica_guardada() {
        let mut idx = VectorIndex::default();
        assert!(idx.topk("chunk", &[1.0, 0.0], 2, || None).is_empty());
        assert_eq!(idx.topk("chunk", &[1.0, 0.0], 2, || Some(vec![linha(7, &[1.0, 0.0])])), vec![7]);
    }

    #[test]
    fn vetor_de_outra_dimensao_fica_fora_da_matriz() {
        let mut idx = VectorIndex::default();
        let linhas = vec![linha(1, &[1.0, 0.0]), linha(2, &[1.0, 0.0, 0.0]), linha(3, &[0.0, 1.0])];
        assert_eq!(idx.topk("fact", &[0.0, 1.0], 5, || Some(linhas)), vec![3, 1]);
        assert!(idx.topk("fact", &[1.0, 0.0, 0.0], 5, || panic!("recarregou")).is_empty());
    }
}
