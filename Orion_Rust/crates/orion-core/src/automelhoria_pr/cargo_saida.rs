//! Leitura da saída do `cargo test`: lista de testes, resultado de cada um e se compilou. É o que decide
//! se o teste novo falhou antes e passou depois, então a leitura é estrita: linha que não segue o formato
//! do libtest é ignorada, e "não compilou" nunca vira "falhou".

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    Passou,
    Falhou,
    Ignorado,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rodada {
    /// Algum binário de teste chegou a rodar (`running N tests`).
    pub rodou: bool,
    /// O cargo acusou erro de compilação.
    pub erro_de_compilacao: bool,
    pub resultados: BTreeMap<String, Estado>,
}

impl Rodada {
    pub fn compilou(&self) -> bool {
        self.rodou && !self.erro_de_compilacao
    }
    pub fn falhas(&self) -> std::collections::BTreeSet<String> {
        self.resultados.iter().filter(|(_, e)| **e == Estado::Falhou).map(|(n, _)| n.clone()).collect()
    }
    pub fn passaram(&self) -> std::collections::BTreeSet<String> {
        self.resultados.iter().filter(|(_, e)| **e == Estado::Passou).map(|(n, _)| n.clone()).collect()
    }
}

/// Nomes de `cargo test -- --list` (`caminho::teste: test`).
pub fn lista(stdout: &str) -> Vec<String> {
    let mut v: Vec<String> = stdout.lines().filter_map(|l| l.trim_end().strip_suffix(": test")).filter(|n| !n.is_empty() && !n.contains(' ')).map(String::from).collect();
    v.sort();
    v.dedup();
    v
}

pub fn rodada(stdout: &str, stderr: &str) -> Rodada {
    let mut r = Rodada { erro_de_compilacao: stderr.lines().any(|l| l.starts_with("error: could not compile") || l.starts_with("error[E") || l.starts_with("error: aborting")), ..Default::default() };
    for l in stdout.lines() {
        let l = l.trim_end();
        if l.starts_with("running ") && l.ends_with(" tests") || l == "running 1 test" {
            r.rodou = true;
            continue;
        }
        let Some(resto) = l.strip_prefix("test ") else { continue };
        let Some((nome, fim)) = resto.split_once(" ... ") else { continue };
        if nome.contains(' ') {
            continue;
        }
        let e = if fim == "ok" {
            Estado::Passou
        } else if fim == "FAILED" {
            Estado::Falhou
        } else if fim.starts_with("ignored") {
            Estado::Ignorado
        } else {
            continue;
        };
        // o mesmo nome em dois binários: falha vence
        let atual = r.resultados.entry(nome.to_string()).or_insert(e);
        if e == Estado::Falhou {
            *atual = e;
        }
    }
    r
}

/// Último `ORION_MEDIDA_NS=<n>` da saída da medição. Com `--nocapture` o libtest escreve o nome do teste
/// na mesma linha, antes do que o teste imprime (`test x ... ORION_MEDIDA_NS=123`).
pub fn medida(stdout: &str) -> Option<u64> {
    stdout
        .lines()
        .rev()
        .find_map(|l| {
            let (_, depois) = l.rsplit_once("ORION_MEDIDA_NS=")?;
            let num: String = depois.trim_start().chars().take_while(char::is_ascii_digit).collect();
            num.parse::<u64>().ok()
        })
        .filter(|n| *n > 0)
}

/// `src/a/b.rs` → `a::b`; `src/a/mod.rs` → `a`; `src/lib.rs` → `` (relativo à pasta do crate).
pub fn modulo_do_arquivo(rel_crate: &str) -> Option<String> {
    let r = rel_crate.strip_prefix("src/")?.strip_suffix(".rs")?;
    let mut partes: Vec<&str> = r.split('/').collect();
    if matches!(partes.last(), Some(&"mod")) || partes.len() == 1 && matches!(partes[0], "lib" | "main") {
        partes.pop();
    }
    Some(partes.join("::"))
}

/// Acha o nome completo de cada função de teste na lista do binário. `modulo` restringe ao módulo do
/// arquivo (o teste fica em `<modulo>::…::nome`). Nome que não aparece, ou aparece mais de uma vez,
/// é erro: o Orion não chuta qual teste rodar.
pub fn resolver(funcoes: &[String], lista: &[String], modulo: Option<&str>) -> Result<Vec<String>, String> {
    let mut v = vec![];
    for f in funcoes {
        let achados: Vec<&String> = lista
            .iter()
            .filter(|n| n.as_str() == f || n.ends_with(&format!("::{f}")))
            .filter(|n| match modulo {
                Some("") | None => true,
                Some(m) => n.starts_with(&format!("{m}::")),
            })
            .collect();
        match achados.as_slice() {
            [um] => v.push((*um).clone()),
            [] => return Err(format!("o teste {f} não aparece na lista do cargo")),
            _ => return Err(format!("o nome {f} casa com mais de um teste")),
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lista_e_resultados() {
        let l = lista("a::tests::x: test\nb::y: test\n\n2 tests, 0 benchmarks\nz: benchmark\n");
        assert_eq!(l, ["a::tests::x", "b::y"]);
        let r = rodada("\nrunning 3 tests\ntest a::x ... ok\ntest a::y ... FAILED\ntest a::z ... ignored, lento\ntest a::w has been running for over 60 seconds\n\nrunning 1 test\ntest a::x ... FAILED\n", "");
        assert!(r.compilou());
        assert_eq!(r.resultados["a::x"], Estado::Falhou, "falha em qualquer binário vence");
        assert_eq!(r.resultados["a::z"], Estado::Ignorado);
        assert!(!r.resultados.contains_key("a::w"));
        assert_eq!(r.falhas().len(), 2);
    }

    #[test]
    fn erro_de_compilacao_nao_e_falha() {
        let r = rodada("", "error[E0425]: cannot find function `x`\nerror: could not compile `demo` (lib test) due to 1 previous error\n");
        assert!(!r.compilou() && r.resultados.is_empty());
    }

    #[test]
    fn medida_e_modulo() {
        assert_eq!(medida("x\nORION_MEDIDA_NS=10\nORION_MEDIDA_NS= 1234 \n"), Some(1234));
        assert_eq!(medida("ORION_MEDIDA_NS=0"), None);
        assert_eq!(medida("test tests::medida_x ... ORION_MEDIDA_NS=21025539\nok\n"), Some(21025539));
        assert_eq!(modulo_do_arquivo("src/lib.rs").as_deref(), Some(""));
        assert_eq!(modulo_do_arquivo("src/memory/mod.rs").as_deref(), Some("memory"));
        assert_eq!(modulo_do_arquivo("src/memory/sleep.rs").as_deref(), Some("memory::sleep"));
        assert_eq!(modulo_do_arquivo("tests/a.rs"), None);
    }

    #[test]
    fn resolver_nao_chuta() {
        let l: Vec<String> = ["a::tests::soma", "b::tests::soma", "b::tests::outra"].map(String::from).to_vec();
        assert_eq!(resolver(&["soma".into()], &l, Some("b")).unwrap(), ["b::tests::soma"]);
        assert!(resolver(&["soma".into()], &l, None).is_err());
        assert!(resolver(&["nada".into()], &l, None).is_err());
        assert!(resolver(&["oma".into()], &l, None).is_err(), "sufixo sem :: não casa");
    }
}
