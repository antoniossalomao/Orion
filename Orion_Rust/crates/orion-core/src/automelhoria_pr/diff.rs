//! Leitura do `git diff -U0` que o Orion mesmo gera. Nada aqui roda o Git: o texto chega pronto e vira
//! arquivos, trechos e linhas numeradas, para as regras decidirem o que pode entrar num PR.

/// Um arquivo do diff. Caminho com espaço, aspas ou fora do formato esperado vira `estranho`: as regras
/// descartam (o Orion não escreve nomes assim, então algo fora do comum aconteceu).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArquivoDiff {
    /// Caminho novo; num arquivo apagado, o antigo.
    pub caminho: String,
    pub novo_arquivo: bool,
    pub excluido: bool,
    pub binario: bool,
    /// Modo novo quando o diff mostra um (`100644`, `100755`, `120000` para link simbólico).
    pub modo: Option<String>,
    pub mudou_modo: bool,
    pub estranho: bool,
    pub linhas: Vec<LinhaDiff>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Mais,
    Menos,
}

/// Uma linha mudada, com o número dela no lado a que pertence (novo para `Mais`, antigo para `Menos`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinhaDiff {
    pub tipo: Tipo,
    pub numero: u32,
    pub texto: String,
}

impl ArquivoDiff {
    pub fn mais(&self) -> usize {
        self.linhas.iter().filter(|l| l.tipo == Tipo::Mais).count()
    }
    pub fn menos(&self) -> usize {
        self.linhas.iter().filter(|l| l.tipo == Tipo::Menos).count()
    }
}

fn caminho_ok(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('"')
        && !p.starts_with('/')
        && !p.contains(['\\', '\t', ' ', '\n', '\r'])
        && !p.split('/').any(|c| c.is_empty() || c == "." || c == "..")
}

/// `@@ -a[,b] +c[,d] @@` → (a, c).
fn cabecalho(l: &str) -> Option<(u32, u32)> {
    let r = l.strip_prefix("@@ -")?;
    let (antigo, resto) = r.split_once(" +")?;
    let (novo, _) = resto.split_once(" @@")?;
    let ini = |s: &str| s.split(',').next().and_then(|n| n.parse::<u32>().ok());
    Some((ini(antigo)?, ini(novo)?))
}

/// Lê um diff unificado gerado com `--no-renames -U0 --src-prefix=a/ --dst-prefix=b/`.
pub fn analisar(diff: &str) -> Vec<ArquivoDiff> {
    let mut arquivos: Vec<ArquivoDiff> = vec![];
    let (mut antigo_n, mut novo_n) = (0u32, 0u32);
    let mut em_trecho = false;
    for l in diff.split('\n') {
        if let Some(r) = l.strip_prefix("diff --git ") {
            em_trecho = false;
            let mut a = ArquivoDiff::default();
            // "a/x b/x": com --no-renames os dois lados têm o mesmo caminho
            match r.strip_prefix("a/").and_then(|r| r.split_once(" b/")) {
                Some((x, y)) if x == y && caminho_ok(x) => a.caminho = x.to_string(),
                _ => {
                    a.estranho = true;
                    a.caminho = r.to_string();
                }
            }
            arquivos.push(a);
            continue;
        }
        let Some(a) = arquivos.last_mut() else { continue };
        if !em_trecho {
            if let Some(m) = l.strip_prefix("new file mode ") {
                a.novo_arquivo = true;
                a.modo = Some(m.trim().to_string());
            } else if l.starts_with("deleted file mode ") {
                a.excluido = true;
            } else if let Some(m) = l.strip_prefix("new mode ") {
                a.mudou_modo = true;
                a.modo = Some(m.trim().to_string());
            } else if l.starts_with("old mode ") {
                a.mudou_modo = true;
            } else if let Some(m) = l.strip_prefix("index ") {
                if let Some(modo) = m.split_whitespace().nth(1) {
                    a.modo.get_or_insert_with(|| modo.to_string());
                }
            } else if l.starts_with("Binary files ") || l.starts_with("GIT binary patch") {
                a.binario = true;
            } else if let Some(p) = l.strip_prefix("+++ ") {
                if p != "/dev/null" && p.strip_prefix("b/") != Some(a.caminho.as_str()) {
                    a.estranho = true;
                }
            } else if let Some(p) = l.strip_prefix("--- ") {
                if p != "/dev/null" && p.strip_prefix("a/") != Some(a.caminho.as_str()) {
                    a.estranho = true;
                }
            }
        }
        if let Some((x, y)) = cabecalho(l) {
            em_trecho = true;
            (antigo_n, novo_n) = (x, y);
            continue;
        }
        if !em_trecho {
            continue;
        }
        if let Some(t) = l.strip_prefix('+') {
            a.linhas.push(LinhaDiff { tipo: Tipo::Mais, numero: novo_n, texto: t.to_string() });
            novo_n += 1;
        } else if let Some(t) = l.strip_prefix('-') {
            a.linhas.push(LinhaDiff { tipo: Tipo::Menos, numero: antigo_n, texto: t.to_string() });
            antigo_n += 1;
        }
        // "\ No newline at end of file" e linha vazia final não contam
    }
    arquivos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_arquivos_trechos_e_numeros() {
        let d = "diff --git a/src/a.rs b/src/a.rs\nindex 1111111..2222222 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,0 +4,2 @@ fn x()\n+let a = 1;\n+let b = 2;\n@@ -10 +12 @@\n-velho\n+novo\n\\ No newline at end of file\ndiff --git a/tests/t.rs b/tests/t.rs\nnew file mode 100644\nindex 0000000..3333333\n--- /dev/null\n+++ b/tests/t.rs\n@@ -0,0 +1 @@\n+#[test]\n";
        let a = analisar(d);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].caminho, "src/a.rs");
        assert_eq!(a[0].modo.as_deref(), Some("100644"));
        assert_eq!(a[0].linhas.iter().map(|l| (l.tipo, l.numero)).collect::<Vec<_>>(), [(Tipo::Mais, 4), (Tipo::Mais, 5), (Tipo::Menos, 10), (Tipo::Mais, 12)]);
        assert_eq!((a[0].mais(), a[0].menos()), (3, 1));
        assert!(a[1].novo_arquivo && !a[1].estranho);
    }

    #[test]
    fn binario_link_exclusao_e_caminho_estranho() {
        let d = "diff --git a/x.png b/x.png\nnew file mode 100644\nindex 0000000..1\nBinary files /dev/null and b/x.png differ\ndiff --git a/l b/l\nnew file mode 120000\n--- /dev/null\n+++ b/l\n@@ -0,0 +1 @@\n+/etc/passwd\ndiff --git a/v.rs b/v.rs\ndeleted file mode 100644\n--- a/v.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\ndiff --git a/um b/outro\ndiff --git \"a/com espaco\" \"b/com espaco\"\n";
        let a = analisar(d);
        assert!(a[0].binario);
        assert_eq!(a[1].modo.as_deref(), Some("120000"));
        assert!(a[2].excluido);
        assert!(a[3].estranho && a[4].estranho);
        assert!(!caminho_ok("a/../b") && !caminho_ok("/abs") && !caminho_ok("a//b") && caminho_ok("Orion_Rust/crates/x/src/lib.rs"));
    }
}
