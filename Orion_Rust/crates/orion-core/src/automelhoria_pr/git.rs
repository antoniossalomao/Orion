//! Git da automelhoria. Tudo acontece num clone próprio do Orion (`<dados>/automelhoria/repo`) e em
//! worktrees dele: a sua cópia de trabalho nunca é tocada.
//!
//! O Git local roda sem configuração global nem do sistema, sem hooks, sem fsmonitor, sem filtros e sem
//! assinatura, como em `commit_review.rs`. Só clone, fetch e push usam a sua configuração global (é nela
//! que mora o login do Git deste computador), ainda sem hooks e sem perguntar nada no terminal.

use super::processo::{self, Pedido};
use super::Interrupcao;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const PRAZO_LOCAL: Duration = Duration::from_secs(120);
const PRAZO_REDE: Duration = Duration::from_secs(600);
const LIMITE: usize = 8 * 1024 * 1024;
/// Autor dos commits do Orion (`.invalid`: domínio que não existe, não atribui a ninguém no GitHub).
pub const AUTOR: (&str, &str) = ("Orion (automelhoria)", "automelhoria@orion.invalid");

pub struct Git {
    exe: PathBuf,
}

fn comuns() -> Vec<String> {
    [
        "--no-pager",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.quotepath=false",
        "-c",
        "core.autocrlf=false",
        "-c",
        "core.safecrlf=false",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "tag.gpgsign=false",
        "-c",
        "protocol.ext.allow=never",
        "-c",
        "submodule.recurse=false",
        "-c",
        "color.ui=false",
        "-c",
        "diff.external=",
        "-c",
        "advice.detachedHead=false",
    ]
    .map(String::from)
    .to_vec()
}

impl Git {
    pub fn achar() -> Option<Self> {
        crate::util::which("git").map(|exe| Git { exe })
    }

    pub fn com_exe(exe: PathBuf) -> Self {
        Git { exe }
    }

    fn env_local(&self) -> HashMap<String, String> {
        let mut e = HashMap::new();
        let pasta = self.exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let path = std::env::var("PATH").map(|p| format!("{pasta}{}{p}", if cfg!(windows) { ';' } else { ':' })).unwrap_or(pasta);
        e.insert("PATH".into(), path);
        for (k, v) in [("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_TERMINAL_PROMPT", "0"), ("GIT_OPTIONAL_LOCKS", "0"), ("LC_ALL", "C"), ("GIT_LFS_SKIP_SMUDGE", "1")] {
            e.insert(k.into(), v.into());
        }
        for k in ["SYSTEMROOT", "SystemRoot", "TEMP", "TMP", "TMPDIR"] {
            if let Ok(v) = std::env::var(k) {
                e.insert(k.into(), v);
            }
        }
        e
    }

    /// Ambiente com a configuração global (login do Git), sem segredos do Orion e sem perguntas.
    fn env_rede(&self) -> HashMap<String, String> {
        let mut e = crate::util::env_limpo();
        // o filtro de segredos tira GIT_CONFIG_KEY_n e deixaria GIT_CONFIG_COUNT órfão (o Git recusa); e um
        // GIT_DIR ou índice herdado apontaria o comando para outro repositório
        e.retain(|k, _| {
            let k = k.to_uppercase();
            !(k.starts_with("GIT_CONFIG_") || matches!(k.as_str(), "GIT_DIR" | "GIT_WORK_TREE" | "GIT_INDEX_FILE" | "GIT_OBJECT_DIRECTORY" | "GIT_ALTERNATE_OBJECT_DIRECTORIES" | "GIT_NAMESPACE" | "GIT_COMMON_DIR"))
        });
        for (k, v) in [("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never"), ("GIT_LFS_SKIP_SMUDGE", "1"), ("LC_ALL", "C")] {
            e.insert(k.into(), v.into());
        }
        e
    }

    fn rodar(&self, cwd: &Path, args: &[&str], rede: bool, parar: &dyn Interrupcao) -> Result<String, String> {
        self.rodar_env(cwd, args, if rede { self.env_rede() } else { self.env_local() }, rede, parar)
    }

    fn rodar_env(&self, cwd: &Path, args: &[&str], env: HashMap<String, String>, rede: bool, parar: &dyn Interrupcao) -> Result<String, String> {
        let mut a = comuns();
        a.extend(args.iter().map(|s| s.to_string()));
        let pedido = Pedido {
            exe: &self.exe,
            args: a,
            cwd,
            env,
            prazo: if rede { PRAZO_REDE } else { PRAZO_LOCAL },
            limite: LIMITE,
            baixa_prioridade: false,
        };
        let o_que = format!("git {}", args.first().unwrap_or(&""));
        match processo::rodar(&pedido, parar) {
            Ok(s) if s.ok() => Ok(s.stdout),
            Ok(s) => {
                let e: String = s.stderr.trim().lines().last().unwrap_or("").chars().take(200).collect();
                Err(format!("{o_que} falhou{}", if e.is_empty() { String::new() } else { format!(": {e}") }))
            }
            Err(f) => Err(f.texto(&o_que)),
        }
    }

    pub fn local(&self, cwd: &Path, args: &[&str], parar: &dyn Interrupcao) -> Result<String, String> {
        self.rodar(cwd, args, false, parar)
    }

    /// Git local com um índice próprio (montar o commit dos prints sem tocar em área nenhuma).
    pub fn local_com_indice(&self, cwd: &Path, indice: &Path, args: &[&str], parar: &dyn Interrupcao) -> Result<String, String> {
        let mut env = self.env_local();
        env.insert("GIT_INDEX_FILE".into(), indice.to_string_lossy().into_owned());
        self.rodar_env(cwd, args, env, false, parar)
    }

    pub fn rede(&self, cwd: &Path, args: &[&str], parar: &dyn Interrupcao) -> Result<String, String> {
        // F27.02: no modo offline nem o clone nem o push saem do computador
        orion_ai::rede::exigir_online("o Git da automelhoria").map_err(|e| e.to_string())?;
        self.rodar(cwd, args, true, parar)
    }

    /// Garante o clone próprio e traz a ponta da branch base; devolve o SHA dela.
    pub fn preparar_clone(&self, pasta: &Path, url: &str, base: &str, parar: &dyn Interrupcao) -> Result<String, String> {
        if !pasta.join(".git").is_dir() {
            if pasta.exists() {
                std::fs::remove_dir_all(pasta).map_err(|e| format!("não consegui limpar o clone antigo: {}", e.kind()))?;
            }
            if let Some(pai) = pasta.parent() {
                std::fs::create_dir_all(pai).map_err(|e| format!("pasta da automelhoria: {}", e.kind()))?;
            }
            let destino = pasta.to_string_lossy().into_owned();
            let pai = pasta.parent().unwrap_or(Path::new("."));
            self.rede(pai, &["clone", "--no-tags", "--single-branch", "--branch", base, "--depth", "1", "--", url, &destino], parar)?;
        }
        // o remoto do clone é sempre o configurado (um clone antigo apontando para outro lugar é corrigido)
        self.local(pasta, &["remote", "set-url", "origin", url], parar)?;
        self.rede(pasta, &["fetch", "--no-tags", "--depth", "1", "origin", &format!("+refs/heads/{base}:refs/remotes/origin/{base}")], parar)?;
        let sha = self.local(pasta, &["rev-parse", "--verify", &format!("refs/remotes/origin/{base}^{{commit}}")], parar)?;
        Ok(sha.trim().to_string())
    }

    /// Área isolada em `arvore`, na branch local `branch`, a partir de `base`.
    pub fn criar_arvore(&self, repo: &Path, arvore: &Path, branch: &str, base: &str, parar: &dyn Interrupcao) -> Result<(), String> {
        self.remover_arvore(repo, arvore, branch);
        let alvo = arvore.to_string_lossy().into_owned();
        self.local(repo, &["worktree", "add", "--force", "-B", branch, &alvo, base], parar).map(|_| ())
    }

    /// Some com a área isolada e a branch local, sem perguntar (só existem dentro da pasta da automelhoria).
    pub fn remover_arvore(&self, repo: &Path, arvore: &Path, branch: &str) {
        let nunca = super::Nunca;
        let alvo = arvore.to_string_lossy().into_owned();
        let _ = self.local(repo, &["worktree", "remove", "--force", "--force", &alvo], &nunca);
        if arvore.exists() {
            let _ = std::fs::remove_dir_all(arvore);
        }
        let _ = self.local(repo, &["worktree", "prune"], &nunca);
        let _ = self.local(repo, &["branch", "-D", branch], &nunca);
    }

    /// Commit de tudo o que mudou na área isolada. `None` quando nada mudou.
    pub fn commit_tudo(&self, arvore: &Path, mensagem: &str, parar: &dyn Interrupcao) -> Result<Option<String>, String> {
        self.local(arvore, &["add", "-A", "--", "."], parar)?;
        if self.local(arvore, &["diff", "--cached", "--quiet"], parar).is_ok() {
            return Ok(None);
        }
        let (nome, email) = AUTOR;
        let (n, e) = (format!("user.name={nome}"), format!("user.email={email}"));
        self.local(arvore, &["-c", &n, "-c", &e, "commit", "--no-verify", "-q", "-m", mensagem], parar)?;
        Ok(Some(self.sha(arvore, "HEAD", parar)?))
    }

    pub fn sha(&self, cwd: &Path, rev: &str, parar: &dyn Interrupcao) -> Result<String, String> {
        Ok(self.local(cwd, &["rev-parse", "--verify", &format!("{rev}^{{commit}}")], parar)?.trim().to_string())
    }

    pub fn diff(&self, cwd: &Path, de: &str, para: &str, parar: &dyn Interrupcao) -> Result<String, String> {
        self.local(cwd, &["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames", "--ignore-submodules=all", "-U0", "--src-prefix=a/", "--dst-prefix=b/", de, para], parar)
    }

    /// Conteúdo de um arquivo numa revisão (`None` se não existe nela ou não é texto UTF-8).
    pub fn mostrar(&self, cwd: &Path, rev: &str, caminho: &str) -> Option<String> {
        self.local(cwd, &["show", &format!("{rev}:{caminho}")], &super::Nunca).ok()
    }

    pub fn ir_para(&self, arvore: &Path, sha: &str, parar: &dyn Interrupcao) -> Result<(), String> {
        self.local(arvore, &["checkout", "-q", "--detach", "--force", sha], parar).map(|_| ())
    }

    /// A branch já existe no remoto?
    pub fn existe_no_remoto(&self, repo: &Path, branch: &str, parar: &dyn Interrupcao) -> Result<bool, String> {
        let r = self.rede(repo, &["ls-remote", "--heads", "origin", &format!("refs/heads/{branch}")], parar)?;
        Ok(!r.trim().is_empty())
    }

    /// Envia exatamente `sha` para a branch nova no remoto. Sem `--force`: branch que já existe recusa.
    pub fn enviar(&self, repo: &Path, sha: &str, branch: &str, parar: &dyn Interrupcao) -> Result<(), String> {
        self.rede(repo, &["push", "--no-verify", "--porcelain", "origin", &format!("{sha}:refs/heads/{branch}")], parar).map(|_| ())
    }
}
