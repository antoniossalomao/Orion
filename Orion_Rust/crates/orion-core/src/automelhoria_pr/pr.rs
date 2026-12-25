//! Título e corpo do PR. O corpo traz o que você precisa para decidir sem abrir o código: evidência
//! (o que rodou e deu o quê), mudança (arquivos e linhas) e risco (o que não deu para verificar aqui).
//! Nada do texto vem do modelo: é montado pelo Orion a partir dos resultados.

use super::regras::{Analise, Prova};
use super::Item;

/// Marca invisível que liga o PR ao item da fila.
pub fn marca(item: &Item) -> String {
    format!("<!-- orion-automelhoria:{} -->", item.id)
}

pub fn titulo(item: &Item) -> String {
    let t: String = item.titulo.trim().chars().filter(|c| !c.is_control()).collect();
    let mut s = format!("Automelhoria ({}): {t}", item.categoria.rotulo());
    if s.chars().count() > 90 {
        s = s.chars().take(89).collect::<String>() + "…";
    }
    s
}

#[derive(Debug, Clone, Default)]
pub struct Evidencia {
    /// Nomes completos dos testes (ou da medição) que o Orion criou na primeira etapa.
    pub testes_novos: Vec<String>,
    /// (falhas, rodadas) antes da correção.
    pub falhas_antes: (u32, u32),
    /// (passes, rodadas) depois.
    pub passes_depois: (u32, u32),
    /// Medições em nanossegundos, antes e depois.
    pub medidas: Option<(Vec<u64>, Vec<u64>)>,
    /// Crates cujos testes rodaram inteiros, antes e depois (ou "workspace").
    pub suite: Vec<String>,
    pub testes_na_suite: usize,
    /// Testes que já falhavam antes e continuam falhando iguais.
    pub falhas_preexistentes: Vec<String>,
    /// Alvo do clippy (crates ou "workspace").
    pub clippy: Vec<String>,
    /// Telas em que a mudança aparece, da que mais mudou para a que menos mudou.
    pub prints: Vec<Print>,
    /// Telas em que a mudança aparece, de quantas fotografadas.
    pub telas: (usize, usize),
}

/// Uma tela antes e depois (links ou nomes das imagens).
#[derive(Debug, Clone, Default)]
pub struct Print {
    pub tela: String,
    pub antes: String,
    pub depois: String,
}

pub fn mediana(v: &[u64]) -> u64 {
    let mut s = v.to_vec();
    s.sort_unstable();
    s.get(s.len() / 2).copied().unwrap_or(0)
}

fn ms(ns: u64) -> String {
    format!("{:.1} ms", ns as f64 / 1e6)
}

fn linhas_de_arquivos(a: &Analise) -> String {
    a.arquivos.iter().map(|(p, mais, menos)| format!("- `{p}` (+{mais} −{menos})")).collect::<Vec<_>>().join("\n")
}

/// Corpo em Markdown. `teste` é a análise da etapa do teste, quando houve.
pub fn corpo(item: &Item, gerador: &str, sistema: &str, ev: &Evidencia, teste: Option<&Analise>, mudanca: &Analise, max_linhas: usize) -> String {
    let pol = item.categoria.politica();
    let mut s = String::new();
    s.push_str(&marca(item));
    s.push_str("\n\n## O item\n\n");
    let descricao: String = item.descricao.trim().chars().take(600).collect();
    s.push_str(&format!("**{}**, categoria {}.\n\n{}\n", item.titulo.trim(), item.categoria.rotulo(), descricao));

    s.push_str("\n## Evidência\n\n");
    match pol.prova {
        Prova::TesteNovo => {
            let nomes = ev.testes_novos.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ");
            s.push_str(&format!(
                "- Teste novo: {nomes}.\n- Antes da correção: falhou {} de {} vezes (compilando).\n- Depois: passou {} de {} vezes.\n",
                ev.falhas_antes.0, ev.falhas_antes.1, ev.passes_depois.0, ev.passes_depois.1
            ));
        }
        Prova::Medicao => {
            if let (Some((a, d)), Some(nome)) = (&ev.medidas, ev.testes_novos.first()) {
                let (ma, md) = (mediana(a), mediana(d));
                let ganho = if ma > 0 { 100.0 * (ma as f64 - md as f64) / ma as f64 } else { 0.0 };
                s.push_str(&format!(
                    "- Medição `{nome}` em `--release`, {} rodadas de cada lado.\n- Antes: mediana {}, de {} a {}.\n- Depois: mediana {}, de {} a {}.\n- Ganho na mediana: {ganho:.0}%; a rodada mais lenta de depois é mais rápida que a mais rápida de antes.\n",
                    a.len(),
                    ms(ma),
                    ms(*a.iter().min().unwrap_or(&0)),
                    ms(*a.iter().max().unwrap_or(&0)),
                    ms(md),
                    ms(*d.iter().min().unwrap_or(&0)),
                    ms(*d.iter().max().unwrap_or(&0)),
                ));
            }
        }
        Prova::Preservacao => s.push_str("- Comportamento preservado: os mesmos testes existem e passam antes e depois.\n"),
        Prova::Workspace => s.push_str("- `cargo check`, `cargo clippy` e `cargo test` do workspace inteiro, antes e depois.\n"),
        Prova::Prints => {
            s.push_str("- Testes dos crates tocados passam antes e depois.\n");
            s.push_str(&format!("- A mudança aparece em {} de {} telas fotografadas, com dados de exemplo{}.\n", ev.telas.0, ev.telas.1, if ev.telas.0 > ev.prints.len() { format!(" (abaixo, as {} que mais mudaram)", ev.prints.len()) } else { String::new() }));
            for Print { tela, antes, depois } in &ev.prints {
                s.push_str(&format!("\n{tela}\n\n| Antes | Depois |\n|---|---|\n| ![antes]({antes}) | ![depois]({depois}) |\n"));
            }
            s.push('\n');
        }
    }
    s.push_str(&format!("- Suíte de {} ({} testes) sem falha nova.\n", ev.suite.join(", "), ev.testes_na_suite));
    s.push_str(&format!("- `cargo clippy --all-targets -D warnings` limpo em {}.\n", ev.clippy.join(", ")));
    s.push_str("- `cargo check --workspace --all-targets --locked` (o mesmo do CI) passou.\n");
    s.push_str("- Sem segredo nem dado pessoal no diff e neste texto.\n");

    s.push_str("\n## Mudança\n\n");
    if let Some(t) = teste {
        s.push_str(&format!("Commit 1, só o teste:\n{}\n\n", linhas_de_arquivos(t)));
        s.push_str(&format!("Commit 2, a correção (+{} −{}, limite {max_linhas}):\n{}\n", mudanca.mais, mudanca.menos, linhas_de_arquivos(mudanca)));
    } else {
        s.push_str(&format!("+{} −{} linhas (limite {max_linhas}):\n{}\n", mudanca.mais, mudanca.menos, linhas_de_arquivos(mudanca)));
    }
    if !mudanca.dependencias.is_empty() {
        s.push_str(&format!("\nDependências com versão trocada: {}.\n", mudanca.dependencias.iter().cloned().collect::<Vec<_>>().join(", ")));
    }

    s.push_str("\n## Risco\n\n");
    s.push_str(&format!("- Crates tocados: {}.\n", mudanca.crates.iter().cloned().collect::<Vec<_>>().join(", ")));
    if sistema != "windows" {
        s.push_str(&format!("- Verificado em {sistema}. O check do Windows deste PR roda no CI.\n"));
    }
    if !ev.falhas_preexistentes.is_empty() {
        let l = ev.falhas_preexistentes.iter().take(10).map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ");
        s.push_str(&format!("- Já falhavam antes e continuam iguais neste PC: {l}.\n"));
    }
    s.push_str(&format!("- Código escrito por {gerador} e conferido pelo Orion; revise como revisaria o de outra pessoa.\n"));
    s.push_str("\nAberto pelo Orion (F26.02). O merge é seu: o Orion nunca faz merge sozinho.\n");
    s
}

#[cfg(test)]
mod tests {
    use super::super::regras::Categoria;
    use super::*;

    #[test]
    fn titulo_curto_e_corpo_com_as_tres_partes() {
        let item = Item { id: "x9".into(), categoria: Categoria::Codigo, titulo: "Dobro soma um a mais\n".into(), descricao: "dobro(2) dá 5".into(), arquivos: vec![] };
        assert_eq!(titulo(&item), "Automelhoria (código): Dobro soma um a mais");
        let ev = Evidencia { testes_novos: vec!["tests::dobro".into()], falhas_antes: (2, 2), passes_depois: (3, 3), suite: vec!["demo".into()], testes_na_suite: 4, clippy: vec!["demo".into()], ..Default::default() };
        let a = Analise { arquivos: vec![("Orion_Rust/crates/demo/src/lib.rs".into(), 1, 1)], crates: ["demo".to_string()].into(), mais: 1, menos: 1, ..Default::default() };
        let c = corpo(&item, "Claude Code", "linux", &ev, Some(&a), &a, 80);
        assert!(c.starts_with("<!-- orion-automelhoria:x9 -->"));
        for parte in ["## Evidência", "## Mudança", "## Risco", "falhou 2 de 2", "passou 3 de 3", "Commit 2, a correção (+1 −1, limite 80)", "check do Windows", "nunca faz merge"] {
            assert!(c.contains(parte), "{parte}");
        }
        let longo = Item { titulo: "a".repeat(200), ..item };
        assert_eq!(titulo(&longo).chars().count(), 90);
    }

    #[test]
    fn mediana_e_medicao() {
        assert_eq!(mediana(&[5, 1, 3]), 3);
        let item = Item { id: "p".into(), categoria: Categoria::Performance, titulo: "t".into(), descricao: "d".into(), arquivos: vec![] };
        let ev = Evidencia { testes_novos: vec!["tests::medida_x".into()], medidas: Some((vec![10_000_000; 7], vec![5_000_000; 7])), ..Default::default() };
        let c = corpo(&item, "Codex", "windows", &ev, Some(&Analise::default()), &Analise::default(), 120);
        assert!(c.contains("Ganho na mediana: 50%") && !c.contains("check do Windows"));
    }
}
