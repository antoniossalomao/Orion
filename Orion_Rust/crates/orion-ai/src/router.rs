//! Roteamento por tipo de tarefa: pergunta curta vai ao modelo rápido, trabalho pesado ao forte.
//!
//! Pontuação explicável: cada sinal soma pontos e o motivo acompanha a decisão. Sem modelo no
//! meio: decidir qual modelo usar não pode gastar cota. `#pesado`, `#rapido` ou `#visao` no
//! começo da mensagem força a camada.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

pub const RAPIDO: &str = "rapido";
pub const PESADO: &str = "pesado";
pub const VISAO: &str = "visao";
pub const CAMADAS: [&str; 3] = [RAPIDO, PESADO, VISAO];
pub const LIMIAR_PESADO: i32 = 3;

pub fn sem_acento(s: &str) -> String {
    s.nfd().filter(|c| c.is_ascii()).collect::<String>().to_lowercase()
}

static FORCA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*#(pesado|rapido|visao)\b").unwrap());
static CODIGO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)```|\bTraceback\b|\bStack ?trace\b|^\s*at \S+\(.*:\d+\)|\bException\b|\bError:").unwrap()
});
static ITEM_NUMERADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*\d+[.)]\s+\S").unwrap());

const TRABALHO: &[&str] = &[
    "analis", "compar", "refator", "arquitet", "planej", "otimiz", "depur", "debug", "implement",
    "audit", "revis", "projet", "diagnostic", "migr", "passo a passo", "em detalhe",
    "detalhadamente", "escreva um", "escreva uma", "elabor", "estrateg", "trade-off", "tradeoff",
    "pros e contras",
];
const TEMA_TECNICO: &[&str] = &["codigo", "algoritmo", "diagrama", "uml", "arquitetura", "banco de dados", "sql"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rota {
    pub camada: String,
    pub motivo: String,
}

/// Pontos de cada sinal e o limiar da camada pesada. O padrão é o roteador escrito à mão; a
/// automelhoria de inteligência (F26.05, ADR 0010) só troca estes números, dentro de `FAIXAS`,
/// quando a avaliação local melhora sem piorar nenhum caso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RouterParams {
    pub limiar_pesado: i32,
    pub texto_longo: i32,
    pub texto_medio: i32,
    pub texto_curto: i32,
    pub codigo: i32,
    pub por_pedido: i32,
    pub teto_pedido: i32,
    pub varios_itens: i32,
    pub tema_tecnico: i32,
}

impl Default for RouterParams {
    fn default() -> Self {
        RouterParams {
            limiar_pesado: LIMIAR_PESADO,
            texto_longo: 3,
            texto_medio: 2,
            texto_curto: 1,
            codigo: 2,
            por_pedido: 2,
            teto_pedido: 4,
            varios_itens: 1,
            tema_tecnico: 1,
        }
    }
}

/// Faixa permitida de cada parâmetro, na ordem de `RouterParams::campos`.
pub const FAIXAS: [(&str, i32, i32); 9] = [
    ("limiar_pesado", 2, 6),
    ("texto_longo", 1, 5),
    ("texto_medio", 0, 4),
    ("texto_curto", 0, 3),
    ("codigo", 0, 5),
    ("por_pedido", 1, 4),
    ("teto_pedido", 2, 8),
    ("varios_itens", 0, 3),
    ("tema_tecnico", 0, 3),
];

impl RouterParams {
    /// Valores na ordem de `FAIXAS`.
    pub fn campos(&self) -> [i32; 9] {
        [
            self.limiar_pesado,
            self.texto_longo,
            self.texto_medio,
            self.texto_curto,
            self.codigo,
            self.por_pedido,
            self.teto_pedido,
            self.varios_itens,
            self.tema_tecnico,
        ]
    }

    /// Monta a partir dos valores na ordem de `FAIXAS`, já cortados para a faixa.
    pub fn de_campos(v: [i32; 9]) -> Self {
        let c = |i: usize| v[i].clamp(FAIXAS[i].1, FAIXAS[i].2);
        RouterParams {
            limiar_pesado: c(0),
            texto_longo: c(1),
            texto_medio: c(2),
            texto_curto: c(3),
            codigo: c(4),
            por_pedido: c(5),
            teto_pedido: c(6),
            varios_itens: c(7),
            tema_tecnico: c(8),
        }
    }

    /// Os mesmos valores, cortados para a faixa (o que veio do banco nunca sai dela).
    pub fn limitado(&self) -> Self {
        Self::de_campos(self.campos())
    }
}

/// Escolhe a camada para a mensagem com os pontos padrão. Determinístico.
pub fn classificar(texto: &str, imagens: usize) -> Rota {
    classificar_com(texto, imagens, &RouterParams::default())
}

/// Escolhe a camada com os pontos dados. Determinístico; `#pesado`, `#rapido`, `#visao` e imagem
/// continuam mandando, qualquer que seja o ajuste.
pub fn classificar_com(texto: &str, imagens: usize, p: &RouterParams) -> Rota {
    let p = p.limitado();
    let t = sem_acento(texto);
    if let Some(m) = FORCA.captures(&t) {
        return Rota { camada: m[1].to_string(), motivo: format!("forçado por #{}", &m[1]) };
    }
    if imagens > 0 {
        return Rota { camada: VISAO.into(), motivo: format!("{imagens} imagem(ns) na mensagem") };
    }
    let mut pontos = 0;
    let mut sinais: Vec<String> = vec![];
    let mut somar = |n: i32, sinal: String| {
        if n == 0 {
            return; // sinal desligado pelo ajuste não entra no motivo
        }
        pontos += n;
        sinais.push(format!("{sinal} (+{n})"));
    };
    let n = texto.trim().chars().count();
    if n > 1200 {
        somar(p.texto_longo, format!("texto longo ({n} caracteres)"));
    } else if n > 500 {
        somar(p.texto_medio, format!("texto médio ({n} caracteres)"));
    } else if n > 250 {
        somar(p.texto_curto, format!("texto de {n} caracteres"));
    }
    if CODIGO.is_match(texto) {
        somar(p.codigo, "código ou erro colado".into());
    }
    let mut achados: Vec<&str> = TRABALHO.iter().copied().filter(|r| t.contains(r)).collect();
    if !achados.is_empty() {
        achados.sort();
        let n = (p.por_pedido * achados.len() as i32).min(p.teto_pedido);
        somar(n, format!("pede {}", achados.iter().take(3).copied().collect::<Vec<_>>().join(", ")));
    }
    if ITEM_NUMERADO.find_iter(texto).count() >= 3 || texto.matches('?').count() >= 3 {
        somar(p.varios_itens, "várias perguntas ou itens".into());
    }
    if TEMA_TECNICO.iter().any(|x| t.contains(x)) {
        somar(p.tema_tecnico, "tema técnico".into());
    }
    if pontos >= p.limiar_pesado {
        return Rota { camada: PESADO.into(), motivo: sinais.join("; ") };
    }
    let motivo = if sinais.is_empty() { "pergunta ou comando curto".to_string() } else { sinais.join("; ") };
    Rota { camada: RAPIDO.into(), motivo }
}
