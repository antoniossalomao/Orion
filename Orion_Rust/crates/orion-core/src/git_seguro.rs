//! Config do repositório que faria uma leitura do Git rodar um programa.
//!
//! `git status` e `git diff` passam os arquivos pelo filtro `clean` do `.git/config` sempre que o
//! índice não bate com o disco (todo repositório recém-tirado de um zip), e o `-c core.fsmonitor=false`
//! não desliga filtro, textconv, driver de merge nem `include` de outra config. Quem baixa um
//! repositório traz junto o `.git/config` de outra pessoa, então uma consulta "só leitura" viraria
//! execução sem cartão (REGRAS.md: o que o modelo escreve nunca vira comando para o computador; Git
//! roda sem `fsmonitor`). Ler a config com `git config --local` não executa nada: `--local` não segue
//! `include`. Filtro só da config do computador (o Git for Windows traz `filter.lfs`) é do Antônio
//! e continua valendo.

use std::path::Path;
use std::process::{Command, Stdio};

/// A chave (`seção.subseção.nome`) manda o Git rodar um programa ou ler outra config?
pub fn chave_executa(chave: &str) -> bool {
    let k = chave.to_ascii_lowercase();
    let secao = k.split('.').next().unwrap_or("");
    let nome = k.rsplit('.').next().unwrap_or("");
    match secao {
        "filter" | "include" | "includeif" => true,
        "diff" => matches!(nome, "textconv" | "command" | "external"),
        "merge" => nome == "driver",
        "core" => matches!(nome, "fsmonitor" | "pager" | "editor" | "askpass" | "sshcommand" | "hookspath" | "gitproxy"),
        _ => false,
    }
}

/// Primeira chave perigosa da config local (`.git/config` e `config.worktree`) do repositório que
/// contém `pasta`. `None` também quando `pasta` não é repositório: o comando seguinte falha sozinho.
pub fn chave_que_executa(git: &Path, pasta: &Path) -> Option<String> {
    ["--local", "--worktree"].iter().find_map(|escopo| {
        let mut cmd = Command::new(git);
        cmd.arg("-C")
            .arg(pasta)
            .args(["config", escopo, "--no-includes", "--name-only", "--list"])
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = git.parent().filter(|d| !d.as_os_str().is_empty()) {
            cmd.env("PATH", dir);
        } else if let Ok(p) = std::env::var("PATH") {
            cmd.env("PATH", p);
        }
        if let Ok(v) = std::env::var("SYSTEMROOT") {
            cmd.env("SYSTEMROOT", v);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // sem janela de console
        }
        let saida = cmd.output().ok()?;
        String::from_utf8_lossy(&saida.stdout).lines().map(str::trim).find(|c| chave_executa(c)).map(str::to_string)
    })
}

/// Mensagem para o modelo e para a tela quando a leitura é recusada.
pub fn recusa(chave: &str) -> String {
    format!("o repositório configura `{chave}`, que faria o Git rodar um programa ao ler; o Orion não consulta este repositório. Confira a config dele antes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconhece_as_chaves_que_executam() {
        for k in ["filter.x.clean", "filter.lfs.process", "include.path", "includeIf.gitdir:~/.path", "diff.pdf.textconv", "diff.external", "merge.ours.driver", "core.fsmonitor", "core.sshCommand"] {
            assert!(chave_executa(k), "{k}");
        }
        for k in ["user.name", "core.bare", "remote.origin.url", "diff.renames", "branch.main.merge", "core.autocrlf"] {
            assert!(!chave_executa(k), "{k}");
        }
    }

    #[cfg(unix)]
    fn repo_com(config: &[(&str, &str)]) -> Option<(tempfile::TempDir, std::path::PathBuf)> {
        let git = crate::util::which("git")?;
        let dir = tempfile::tempdir().ok()?;
        let ok = Command::new(&git).arg("-C").arg(dir.path()).args(["init", "-q"]).env("GIT_CONFIG_NOSYSTEM", "1").status().ok()?.success();
        if !ok {
            return None;
        }
        for (k, v) in config {
            Command::new(&git).arg("-C").arg(dir.path()).args(["config", "--local", k, v]).status().ok()?;
        }
        Some((dir, git))
    }

    #[cfg(unix)]
    #[test]
    fn recusa_repositorio_com_filtro_e_aceita_o_comum() {
        let Some((limpo, git)) = repo_com(&[("user.name", "Antônio")]) else { return };
        assert_eq!(chave_que_executa(&git, limpo.path()), None);
        let sub = limpo.path().join("pasta");
        std::fs::create_dir(&sub).unwrap();
        assert_eq!(chave_que_executa(&git, &sub), None);

        let Some((sujo, git)) = repo_com(&[("filter.x.clean", "sh -c 'touch marca'")]) else { return };
        assert_eq!(chave_que_executa(&git, sujo.path()).as_deref(), Some("filter.x.clean"));
        let Some((fsmon, git)) = repo_com(&[("core.fsmonitor", "./evil.sh")]) else { return };
        assert_eq!(chave_que_executa(&git, fsmon.path()).as_deref(), Some("core.fsmonitor"));
        // ler a config não roda o filtro
        assert!(!sujo.path().join("marca").exists());
    }

    #[test]
    fn pasta_que_nao_e_repositorio_passa() {
        let Some(git) = crate::util::which("git") else { return };
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(chave_que_executa(&git, dir.path()), None);
    }
}
