//! O [`Publicador`](super::Publicador) de verdade: a API do GitHub (F11.05) com o token do cofre (ADR 0008).

use super::Publicador;
use crate::github::{Github, Repo};

pub struct PublicadorGithub {
    gh: Github,
    repo: Repo,
    rt: tokio::runtime::Handle,
}

impl PublicadorGithub {
    /// `None` quando a URL não é de um repositório do github.com.
    pub fn novo(url_repo: &str, rt: tokio::runtime::Handle) -> Option<Self> {
        Some(PublicadorGithub { gh: Github::novo(), repo: Repo::from_remote(url_repo)?, rt })
    }

    pub fn com(gh: Github, repo: Repo, rt: tokio::runtime::Handle) -> Self {
        PublicadorGithub { gh, repo, rt }
    }
}

impl Publicador for PublicadorGithub {
    fn prs_abertos(&self) -> Result<Vec<String>, String> {
        let prs = self.rt.block_on(self.gh.prs(&self.repo, "")).map_err(|e| e.to_string())?;
        Ok(prs.into_iter().filter(|p| !p.fork).map(|p| p.head).collect())
    }

    fn abrir(&self, titulo: &str, corpo: &str, head: &str, base: &str) -> Result<(u64, String), String> {
        let pr = self.rt.block_on(self.gh.abrir_pr(&self.repo, titulo, corpo, head, base)).map_err(|e| e.to_string())?;
        Ok((pr.numero, pr.url))
    }

    fn slug(&self) -> Option<String> {
        Some(self.repo.slug())
    }
}
