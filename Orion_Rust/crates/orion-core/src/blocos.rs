//! Diff por blocos com aceite parcial (F11.03): a escrita pendente de `escrever_arquivo` vira uma lista de
//! blocos alterados (cada trecho contínuo de linhas que entram ou saem), e você aceita ou recusa cada um.
//!
//! O conteúdo final nunca vem da janela: é recomposto aqui, a partir do arquivo atual e da proposta do
//! modelo, só com os blocos aceitos. A prévia leva o SHA-256 do arquivo que ela mostrou; se o arquivo
//! mudou até a decisão, os blocos não batem mais e o aceite parcial é recusado
//! (REGRAS.md: só se aprova o que se vê inteiro).
use sha2::{Digest, Sha256};
use similar::{DiffTag, TextDiff};
use std::ops::Range;

/// Teto de linhas mostradas somando todos os blocos (o mesmo da aba Diff).
pub const MAX_LINHAS: usize = 400;
/// Linhas de contexto antes e depois de cada bloco.
pub const CONTEXTO: usize = 3;
/// Base de um arquivo que ainda não existe.
pub const BASE_NOVO: &str = "novo";

/// Um trecho contínuo alterado, como a janela mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bloco {
    /// Linhas com `+`, `-` ou espaço (contexto) na frente, sem a quebra de linha.
    pub linhas: Vec<String>,
    pub mais: usize,
    pub menos: usize,
    /// `true` quando o bloco não coube inteiro no teto de [`MAX_LINHAS`]: só se aprova a escrita inteira ou se nega.
    pub cortado: bool,
}

/// Prévia de uma escrita pendente, dividida em blocos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Previa {
    /// SHA-256 do arquivo que a prévia leu, ou [`BASE_NOVO`].
    pub base: String,
    pub blocos: Vec<Bloco>,
    /// Modo acréscimo (`modo: "a"`): só vale aceitar inteiro ou negar.
    pub acrescentar: bool,
}

impl Previa {
    /// Aceite por bloco só faz sentido com mais de um bloco, sem corte e fora do modo acréscimo.
    pub fn parcial_possivel(&self) -> bool {
        self.blocos.len() > 1 && !self.acrescentar && self.blocos.iter().all(|b| !b.cortado)
    }
}

/// O que a decisão por blocos significa para a aprovação pendente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decisao {
    /// Todos os blocos aceitos: aprova a escrita como o modelo pediu.
    Tudo,
    /// Nenhum bloco aceito: nega.
    Nada,
    /// Parte dos blocos: novo conteúdo inteiro do arquivo, `aceitos` de `total`.
    Parcial { conteudo: String, aceitos: Vec<usize>, total: usize },
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Conteúdo atual do arquivo e a base. Arquivo inexistente é vazio com base [`BASE_NOVO`].
fn ler(path: &str) -> Result<(String, String), String> {
    let alvo = crate::util::expanduser(path);
    match std::fs::metadata(&alvo) {
        Ok(m) if m.len() > crate::desfazer::MAX_COPIA => Err("arquivo grande demais para mostrar o diff".into()),
        Ok(_) => {
            let b = std::fs::read(&alvo).map_err(|e| format!("não consegui ler {path}: {e}"))?;
            let base = sha(&b);
            let t = String::from_utf8(b).map_err(|_| format!("{path} não é texto UTF-8; só dá para aprovar inteiro ou negar"))?;
            Ok((t, base))
        }
        Err(_) => Ok((String::new(), BASE_NOVO.into())),
    }
}

/// Trechos alterados: cada sequência de operações que não são iguais, com o intervalo no antigo e no novo.
fn trechos(d: &TextDiff<'_, '_, '_, str>) -> Vec<(Range<usize>, Range<usize>)> {
    let mut l: Vec<(Range<usize>, Range<usize>)> = vec![];
    let mut aberto = false;
    for op in d.ops() {
        let (tag, velho, novo) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            aberto = false;
            continue;
        }
        match l.last_mut() {
            Some((v, n)) if aberto => {
                v.end = velho.end;
                n.end = novo.end;
            }
            _ => l.push((velho, novo)),
        }
        aberto = true;
    }
    l
}

fn sem_quebra(s: &str) -> &str {
    s.trim_end_matches(['\r', '\n'])
}

/// Divide a diferença entre `antes` e `depois` em blocos, com contexto que não se repete entre blocos vizinhos.
pub fn dividir(antes: &str, depois: &str, max: usize) -> Vec<Bloco> {
    let d = TextDiff::from_lines(antes, depois);
    let (velhas, novas) = (d.old_slices(), d.new_slices());
    let t = trechos(&d);
    let mut blocos = vec![];
    let mut resta = max;
    let mut usado_ate = 0;
    for (i, (v, n)) in t.iter().enumerate() {
        let inicio_ctx = v.start.saturating_sub(CONTEXTO).max(usado_ate);
        let proximo = t.get(i + 1).map(|x| x.0.start).unwrap_or(velhas.len());
        let fim_ctx = (v.end + CONTEXTO).min(proximo);
        usado_ate = fim_ctx;
        let mut linhas: Vec<String> = velhas[inicio_ctx..v.start].iter().map(|l| format!(" {}", sem_quebra(l))).collect();
        linhas.extend(velhas[v.clone()].iter().map(|l| format!("-{}", sem_quebra(l))));
        linhas.extend(novas[n.clone()].iter().map(|l| format!("+{}", sem_quebra(l))));
        linhas.extend(velhas[v.end..fim_ctx].iter().map(|l| format!(" {}", sem_quebra(l))));
        let cortado = linhas.len() > resta;
        if cortado {
            linhas.truncate(resta);
            linhas.push(" … (bloco cortado)".into());
        }
        resta = resta.saturating_sub(linhas.len());
        blocos.push(Bloco { linhas, mais: n.len(), menos: v.len(), cortado });
    }
    blocos
}

/// Recompõe o arquivo com os trechos `aceitos` da proposta; os recusados ficam como estão no arquivo atual.
pub fn recompor(antes: &str, depois: &str, aceitos: &[usize]) -> String {
    let d = TextDiff::from_lines(antes, depois);
    let (velhas, novas) = (d.old_slices(), d.new_slices());
    let mut out = String::with_capacity(antes.len().max(depois.len()));
    let mut cursor = 0;
    for (i, (v, n)) in trechos(&d).into_iter().enumerate() {
        out.extend(velhas[cursor..v.start].iter().copied());
        if aceitos.contains(&i) {
            out.extend(novas[n].iter().copied());
        } else {
            out.extend(velhas[v.clone()].iter().copied());
        }
        cursor = v.end;
    }
    out.extend(velhas[cursor..].iter().copied());
    out
}

fn proposta(antes: &str, conteudo: &str, acrescentar: bool) -> String {
    if acrescentar {
        format!("{antes}{conteudo}")
    } else {
        conteudo.to_string()
    }
}

/// Prévia em blocos da escrita pendente (`path`, `conteudo`, modo acréscimo), até `max` linhas no total.
pub fn previa(path: &str, conteudo: &str, acrescentar: bool, max: usize) -> Result<Previa, String> {
    let (antes, base) = ler(path)?;
    let depois = proposta(&antes, conteudo, acrescentar);
    Ok(Previa { base, blocos: dividir(&antes, &depois, max), acrescentar })
}

/// Decide a escrita pendente por blocos. Recusa se o arquivo mudou desde a prévia (`base`), se um índice
/// não existe, ou se o aceite parcial não é possível (bloco cortado, modo acréscimo).
pub fn decidir(path: &str, conteudo: &str, acrescentar: bool, base: &str, aceitos: &[usize], max: usize) -> Result<Decisao, String> {
    let (antes, atual) = ler(path)?;
    if atual != base {
        return Err(format!("{path} mudou desde que o diff foi mostrado; abra a aba Diff de novo"));
    }
    let depois = proposta(&antes, conteudo, acrescentar);
    let blocos = dividir(&antes, &depois, max);
    let total = blocos.len();
    let mut aceitos: Vec<usize> = aceitos.to_vec();
    aceitos.sort_unstable();
    aceitos.dedup();
    if let Some(i) = aceitos.iter().find(|i| **i >= total) {
        return Err(format!("o bloco {} não existe nesta alteração", i + 1));
    }
    if aceitos.is_empty() {
        return Ok(Decisao::Nada);
    }
    if aceitos.len() == total {
        return Ok(Decisao::Tudo);
    }
    let p = Previa { base: atual, blocos, acrescentar };
    if !p.parcial_possivel() {
        return Err("esta alteração só pode ser aprovada inteira ou negada".into());
    }
    Ok(Decisao::Parcial { conteudo: recompor(&antes, &depois, &aceitos), aceitos, total })
}

