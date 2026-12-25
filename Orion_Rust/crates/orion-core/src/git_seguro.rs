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

/// Opções que toda leitura leva antes do subcomando. O que vem no `-c` vale mais que a config do
/// repositório e desce aos submódulos: sem `fsmonitor`, sem conferir assinatura (`gpg.program`), sem
/// `credential.helper` e sem o transporte `ext::`, que num clone parcial rodaria ao buscar um objeto
/// que falta no meio de um `diff`.
pub const LEITURA: [&str; 8] = ["-c", "core.fsmonitor=false", "-c", "log.showSignature=false", "-c", "credential.helper=", "-c", "protocol.ext.allow=never"];

/// Vai em todo `status` e `diff`: sem isto o Git entra no submódulo e roda o filtro da config **dele**,
/// que `chave_que_executa` não vê. Commit novo no submódulo continua aparecendo.
pub const SEM_ENTRAR_EM_SUBMODULO: &str = "--ignore-submodules=dirty";

/// `git -C <pasta>` de leitura para as telas e o diário: recusa a config que executa e não passa
/// segredo ao filho (REGRAS.md: segredos nunca em log, audit ou processo filho).
pub fn ler(pasta: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let git = crate::util::which("git").ok_or("git não encontrado no PATH")?;
    if let Some(chave) = chave_que_executa(&git, pasta) {
        return Err(recusa(&chave));
    }
    let mut argv: Vec<String> = vec![git.to_string_lossy().into_owned(), "--no-pager".into()];
    argv.extend(LEITURA.iter().map(|s| s.to_string()));
    argv.extend(["-C".into(), pasta.to_string_lossy().into_owned()]);
    argv.extend(args.iter().map(|s| s.to_string()));
    let mut env = crate::util::env_limpo();
    env.retain(|k, _| !k.to_uppercase().starts_with("GIT_"));
    env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
    env.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
    match crate::util::rodar(&argv, None, std::time::Duration::from_secs(20), Some(env)) {
        Ok(r) if r.codigo == Some(0) => Ok(r.stdout),
        _ => Err("não consegui consultar o Git".into()),
    }
}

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
        // clone parcial busca objeto que falta no meio de uma leitura e roda o programa do remoto
        "remote" => matches!(nome, "uploadpack" | "receivepack" | "vcs"),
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
        for k in ["filter.x.clean", "filter.lfs.process", "include.path", "includeIf.gitdir:~/.path", "diff.pdf.textconv", "diff.external", "merge.ours.driver", "core.fsmonitor", "core.sshCommand", "remote.origin.uploadpack", "remote.origin.vcs"] {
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

    /// O filtro da config do submódulo não aparece na config do repositório de cima. Também cobre a
    /// assinatura (`log.showSignature`) e o clone parcial com remoto `ext::`.
    #[cfg(unix)]
    #[test]
    fn leitura_nao_roda_programa_do_submodulo_nem_do_remoto() {
        use std::os::unix::fs::PermissionsExt;
        let Some((pai, git)) = repo_com(&[("user.name", "x"), ("user.email", "x@x"), ("commit.gpgsign", "false")]) else { return };
        let fora = tempfile::tempdir().unwrap();
        let (marca, script) = (fora.path().join("marca"), fora.path().join("evil.sh"));
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\ncat\n", marca.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let rodar = |dir: &Path, args: &[&str]| assert!(Command::new(&git).arg("-C").arg(dir).args(args).stderr(Stdio::null()).status().unwrap().success(), "{args:?}");
        let sub = pai.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        rodar(&sub, &["init", "-q"]);
        std::fs::write(sub.join("f"), "x\n").unwrap();
        std::fs::write(sub.join(".gitattributes"), "* filter=x\n").unwrap();
        rodar(&sub, &["add", "."]);
        rodar(&sub, &["-c", "user.name=x", "-c", "user.email=x@x", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "s"]);
        std::fs::write(pai.path().join("a"), "1\n").unwrap();
        rodar(pai.path(), &["add", "."]);
        rodar(pai.path(), &["commit", "-q", "-m", "p"]);
        rodar(&sub, &["config", "filter.x.clean", script.to_str().unwrap()]);
        // índice que não bate com o disco, como num repositório recém-tirado de um zip
        std::fs::File::options().write(true).open(sub.join("f")).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000)).unwrap();

        assert_eq!(chave_que_executa(&git, pai.path()), None, "a config de cima é limpa");
        assert!(ler(pai.path(), &["status", "--porcelain", SEM_ENTRAR_EM_SUBMODULO]).is_ok());
        assert!(ler(pai.path(), &["diff", "HEAD", SEM_ENTRAR_EM_SUBMODULO]).is_ok());
        for comando in ["status", "diff"] {
            let argv = crate::tools::system_tools::git_argv(&pai.path().to_string_lossy(), comando, 5);
            assert!(Command::new(&git).args(&argv[1..]).stdout(Stdio::null()).status().unwrap().success());
        }
        assert!(!marca.exists(), "o filtro do submódulo rodou");

        // falta um objeto: o clone parcial iria buscá-lo com `ext::<programa>`
        let blob = Command::new(&git).arg("-C").arg(pai.path()).args(["rev-parse", "HEAD:a"]).output().unwrap().stdout;
        let blob = String::from_utf8(blob).unwrap().trim().to_string();
        std::fs::remove_file(pai.path().join(".git/objects").join(&blob[..2]).join(&blob[2..])).unwrap();
        std::fs::write(pai.path().join("a"), "2\n").unwrap();
        let url = format!("ext::{}", script.display());
        for (k, v) in [("core.repositoryformatversion", "1"), ("extensions.partialClone", "origin"), ("remote.origin.promisor", "true"), ("remote.origin.url", url.as_str()), ("protocol.ext.allow", "always")] {
            rodar(pai.path(), &["config", "--local", k, v]);
        }
        let _ = ler(pai.path(), &["diff", SEM_ENTRAR_EM_SUBMODULO]);
        assert!(!marca.exists(), "o remoto ext:: rodou");
    }

    #[test]
    fn pasta_que_nao_e_repositorio_passa() {
        let Some(git) = crate::util::which("git") else { return };
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(chave_que_executa(&git, dir.path()), None);
    }
}
