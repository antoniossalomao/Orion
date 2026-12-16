//! F11.05: GitHub do projeto no painel do chat: pull requests abertos, CI e comentários por linha.
//!
//! O repositório vem do remoto `origin` da pasta do projeto. Só a janela chama estas rotas, por clique seu;
//! o modelo não as alcança (REGRAS.md: a janela só mostra e pede; o núcleo decide e grava). No pânico nada
//! sai (REGRAS.md: pânico é corte). Cada chamada vai ao registro de saídas sem conteúdo, e o comentário
//! publicado entra no audit sem o texto (REGRAS.md: toda saída de dado fica registrada, sem conteúdo).

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, Query, State};
use axum::Json;
use orion_core::github::{self, GhError, Github, NovoComentario, Repo};
use orion_core::projects::Projects;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Consulta {
    projeto: Option<String>,
}

fn erro_gh(e: GhError) -> ApiError {
    let status = match e {
        GhError::SemToken | GhError::Invalido(_) | GhError::Recusado => 422,
        GhError::NaoEncontrado => 404,
        GhError::TokenRecusado | GhError::SemPermissao => 403,
        GhError::Limite => 429,
        GhError::Rede | GhError::Status(_) => 502,
    };
    ApiError::new(status, e.to_string())
}

/// Repositório e branch do projeto, com as travas antes de qualquer saída.
fn alvo(st: &Estado, projeto: &str) -> ApiResult<(Repo, String)> {
    if st.modos.panico() {
        return erro(409, "Modo pânico: o GitHub fica desligado.");
    }
    if projeto.is_empty() {
        return erro(422, "Esta conversa não está num projeto.");
    }
    let p = Projects::new(st.memory.clone()).get(projeto).map_err(|_| ApiError::new(404, "Projeto não encontrado."))?;
    if p.get("archived").and_then(Value::as_bool) == Some(true) {
        return erro(409, "O projeto está arquivado.");
    }
    let raiz = p.get("root").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if raiz.is_empty() {
        return erro(422, "O projeto não tem pasta no computador.");
    }
    let raiz = std::path::PathBuf::from(raiz);
    let repo = github::repo_do_projeto(&raiz).ok_or_else(|| ApiError::new(422, "A pasta do projeto não tem remoto do GitHub (origin)."))?;
    Ok((repo, github::branch_do_projeto(&raiz)))
}

fn cabecalho(repo: &Repo, branch: &str, gh: &Github) -> Value {
    json!({"repo": repo.slug(), "url": format!("https://github.com/{}", repo.slug()), "branch": branch, "autenticado": gh.autenticado()})
}

/// `GET /github/prs?projeto=` → `{repo,url,branch,autenticado,prs}`.
pub async fn listar(_: Admin, State(st): State<Estado>, Query(q): Query<Consulta>) -> ApiResult<Json<Value>> {
    let (repo, branch) = alvo(&st, q.projeto.as_deref().unwrap_or(""))?;
    let gh = Github::novo();
    let prs = gh.prs(&repo, &branch).await.map_err(erro_gh)?;
    let mut r = cabecalho(&repo, &branch, &gh);
    r["prs"] = json!(prs);
    Ok(Json(r))
}

/// `GET /github/prs/:n?projeto=` → cabeçalho, `pr`, `corpo`, `ci`, `arquivos` e `conversas`.
pub async fn detalhe(_: Admin, State(st): State<Estado>, Path(n): Path<u64>, Query(q): Query<Consulta>) -> ApiResult<Json<Value>> {
    let (repo, branch) = alvo(&st, q.projeto.as_deref().unwrap_or(""))?;
    let gh = Github::novo();
    let d = gh.detalhe(&repo, n).await.map_err(erro_gh)?;
    let mut r = cabecalho(&repo, &branch, &gh);
    if let (Value::Object(r), Value::Object(d)) = (&mut r, json!(d)) {
        r.extend(d);
    }
    Ok(Json(r))
}

/// `POST /github/prs/:n/comentarios {projeto, corpo, responder_a}` responde numa conversa;
/// `{projeto, corpo, sha, caminho, linha, lado}` abre conversa nova numa linha do diff.
pub async fn comentar(_: Admin, State(st): State<Estado>, Path(n): Path<u64>, Json(b): Json<Value>) -> ApiResult<Json<Value>> {
    let (repo, _) = alvo(&st, b["projeto"].as_str().unwrap_or(""))?;
    let corpo = b["corpo"].as_str().unwrap_or("");
    let gh = Github::novo();
    let c = match b["responder_a"].as_u64() {
        Some(id) => gh.responder(&repo, n, id, corpo).await,
        None => {
            let novo = NovoComentario {
                sha: b["sha"].as_str().unwrap_or("").into(),
                caminho: b["caminho"].as_str().unwrap_or("").into(),
                linha: b["linha"].as_u64().unwrap_or(0),
                lado: b["lado"].as_str().unwrap_or("RIGHT").into(),
                corpo: corpo.into(),
            };
            gh.comentar(&repo, n, &novo).await
        }
    }
    .map_err(erro_gh)?;
    tracing::info!(target: "orion.audit", pr = n, "github_comentario");
    Ok(Json(json!({"comentario": c})))
}
