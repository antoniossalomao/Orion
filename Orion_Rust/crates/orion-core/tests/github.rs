//! F11.05: cliente do GitHub contra servidor local de mentira (sem rede e sem token real).

use orion_core::github::{GhError, Github, NovoComentario, Repo};
use orion_testkit::http::{servidor, Resp};
use serde_json::json;
use zeroize::Zeroizing;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn repo() -> Repo {
    Repo { owner: "dono".into(), name: "repo".into() }
}

fn api() -> orion_testkit::http::Servidor {
    servidor(|r| {
        let p = r.path.as_str();
        if p == "/repos/dono/repo/pulls" && r.method == "POST" {
            let b = r.json();
            return Resp::json(201, json!({"number":42,"title":b["title"],"user":{"login":"antonio"},"head":{"ref":b["head"],"sha":SHA,"repo":{"full_name":"dono/repo"}},"base":{"ref":b["base"],"repo":{"full_name":"dono/repo"}},"draft":b["draft"],"html_url":"https://github.com/dono/repo/pull/42"}));
        }
        if p.starts_with("/repos/dono/repo/pulls?") {
            return Resp::json(200, json!([
                {"number":7,"title":"Painel do GitHub","user":{"login":"antonio"},"head":{"ref":"feat/gh","sha":SHA},"base":{"ref":"main"},"draft":false,"updated_at":"2026-12-16T10:00:00Z","html_url":"https://github.com/dono/repo/pull/7"},
                {"number":6,"title":"Outro","user":{"login":"ana"},"head":{"ref":"outro","sha":"x"},"base":{"ref":"main"},"draft":true,"html_url":"https://github.com/dono/repo/pull/6"}]));
        }
        if p.starts_with(&format!("/repos/dono/repo/commits/{SHA}/check-runs")) {
            return Resp::json(200, json!({"check_runs":[{"name":"windows","status":"completed","conclusion":"failure","html_url":"https://github.com/dono/repo/runs/1"}]}));
        }
        if p.starts_with(&format!("/repos/dono/repo/commits/{SHA}/status")) {
            return Resp::json(200, json!({"statuses":[]}));
        }
        if p == "/repos/dono/repo/pulls/7" {
            return Resp::json(200, json!({"number":7,"title":"Painel do GitHub","body":"Descrição","user":{"login":"antonio"},"head":{"ref":"feat/gh","sha":SHA},"base":{"ref":"main"}}));
        }
        if p.starts_with("/repos/dono/repo/pulls/7/files") {
            return Resp::json(200, json!([{"filename":"src/a.rs","status":"modified","additions":1,"deletions":1,"patch":"@@ -1,2 +1,2 @@\n-a\n+b\n c"},{"filename":"img.png","status":"added","additions":0,"deletions":0}]));
        }
        if p.starts_with("/repos/dono/repo/pulls/7/comments/5/replies") {
            return Resp::json(201, json!({"id":6,"body":"feito","user":{"login":"antonio"},"created_at":"2026-12-16T11:00:00Z"}));
        }
        if p.starts_with("/repos/dono/repo/pulls/7/comments") && r.method == "POST" {
            if r.json()["line"] == 99 {
                return Resp::json(422, json!({"message":"pull_request_review_thread.line must be part of the diff"}));
            }
            return Resp::json(201, json!({"id":9,"body":r.json()["body"],"user":{"login":"antonio"},"created_at":"2026-12-16T11:00:00Z","html_url":"https://github.com/dono/repo/pull/7#discussion_r9"}));
        }
        if p.starts_with("/repos/dono/repo/pulls/7/comments") {
            return Resp::json(200, json!([{"id":5,"path":"src/a.rs","line":1,"original_line":1,"side":"RIGHT","body":"por quê?","user":{"login":"ana"},"created_at":"2026-12-16T09:00:00Z"}]));
        }
        Resp::json(404, json!({"message":"Not Found"}))
    })
}

#[tokio::test]
async fn lista_prs_com_ci_e_token_no_cabecalho() {
    let srv = api();
    let gh = Github::com_base(&srv.url(""), Some(Zeroizing::new("tok-de-teste".into())));
    let prs = gh.prs(&repo(), "feat/gh").await.unwrap();
    assert_eq!(prs.len(), 2);
    assert_eq!((prs[0].numero, prs[0].ci.as_str(), prs[0].head.as_str()), (7, "falha", "feat/gh"));
    assert_eq!(prs[1].ci, "nenhum", "commit inválido não sai para o GitHub");
    assert!(prs[1].rascunho);
    let r = srv.req(0);
    assert_eq!(r.header("authorization"), "Bearer tok-de-teste");
    assert_eq!(r.header("user-agent"), "Orion");
    assert!(srv.caminhos().iter().all(|c| !c.contains("/commits/x/")));
}

#[tokio::test]
async fn sem_token_le_so_o_ci_do_branch_atual() {
    let srv = api();
    let gh = Github::com_base(&srv.url(""), None);
    let prs = gh.prs(&repo(), "outro-branch").await.unwrap();
    assert!(prs.iter().all(|p| p.ci.is_empty()));
    assert_eq!(srv.n(), 1);
    assert_eq!(srv.req(0).header("authorization"), "");
}

#[tokio::test]
async fn detalhe_traz_diff_numerado_ci_e_conversas() {
    let srv = api();
    let gh = Github::com_base(&srv.url(""), Some(Zeroizing::new("t".into())));
    let d = gh.detalhe(&repo(), 7).await.unwrap();
    assert_eq!(d.corpo, "Descrição");
    assert_eq!(d.ci.estado, "falha");
    assert_eq!(d.arquivos[0].linhas.len(), 4);
    assert!(d.arquivos[1].truncado, "sem patch o diff fica só no GitHub");
    assert_eq!(d.conversas[0].comentarios[0].autor, "ana");
}

#[tokio::test]
async fn comentar_e_responder_exigem_token() {
    let srv = api();
    let c = NovoComentario { sha: SHA.into(), caminho: "src/a.rs".into(), linha: 1, lado: "RIGHT".into(), corpo: "olhar isso".into() };
    let anon = Github::com_base(&srv.url(""), None);
    assert_eq!(anon.comentar(&repo(), 7, &c).await.unwrap_err(), GhError::SemToken);
    assert_eq!(anon.responder(&repo(), 7, 5, "x").await.unwrap_err(), GhError::SemToken);
    assert_eq!(srv.n(), 0, "nada sai sem token");

    let gh = Github::com_base(&srv.url(""), Some(Zeroizing::new("t".into())));
    let novo = gh.comentar(&repo(), 7, &c).await.unwrap();
    assert_eq!((novo.id, novo.corpo.as_str()), (9, "olhar isso"));
    let enviado = srv.req(0).json();
    assert_eq!(enviado, json!({"body":"olhar isso","commit_id":SHA,"path":"src/a.rs","line":1,"side":"RIGHT"}));
    assert_eq!(gh.responder(&repo(), 7, 5, "feito").await.unwrap().id, 6);
    let fora = NovoComentario { linha: 99, ..c };
    assert_eq!(gh.comentar(&repo(), 7, &fora).await.unwrap_err(), GhError::Recusado);
}

#[tokio::test]
async fn erros_do_github_viram_mensagem_sem_detalhe_externo() {
    let srv = servidor(|r| match r.path.as_str() {
        p if p.contains("/pulls/1") => Resp::json(401, json!({"message":"Bad credentials"})),
        p if p.contains("/pulls/2") => Resp::json(403, json!({"message":"API rate limit exceeded"})).com_header("x-ratelimit-remaining", "0"),
        p if p.contains("/pulls/3") => Resp::json(403, json!({"message":"Resource not accessible"})),
        _ => Resp::json(500, json!({})),
    });
    let gh = Github::com_base(&srv.url(""), Some(Zeroizing::new("t".into())));
    assert_eq!(gh.detalhe(&repo(), 1).await.unwrap_err(), GhError::TokenRecusado);
    assert_eq!(gh.detalhe(&repo(), 2).await.unwrap_err(), GhError::Limite);
    assert_eq!(gh.detalhe(&repo(), 3).await.unwrap_err(), GhError::SemPermissao);
    assert_eq!(gh.prs(&repo(), "").await.unwrap_err(), GhError::Status(500));
}

#[tokio::test]
async fn abre_pr_da_automelhoria_sem_rascunho_e_sem_merge() {
    let srv = api();
    let gh = Github::com_base(&srv.url(""), Some(Zeroizing::new("tok-de-teste".into())));
    let pr = gh.abrir_pr(&repo(), "Automelhoria (código): x", "corpo", "orion/automelhoria/codigo-a1", "main").await.unwrap();
    assert_eq!((pr.numero, pr.head.as_str(), pr.url.as_str()), (42, "orion/automelhoria/codigo-a1", "https://github.com/dono/repo/pull/42"));
    let r = srv.req(0);
    assert_eq!((r.method.as_str(), r.json()["draft"].as_bool(), r.json()["maintainer_can_modify"].as_bool()), ("POST", Some(false), Some(false)));
    assert_eq!(srv.n(), 1, "uma chamada só: nada de merge");
    // branch fora do formato nem sai
    let e = gh.abrir_pr(&repo(), "t", "c", "../main", "main").await.unwrap_err();
    assert!(matches!(e, GhError::Invalido(_)));
    let sem = Github::com_base(&srv.url(""), None);
    assert_eq!(sem.abrir_pr(&repo(), "t", "c", "a", "main").await.unwrap_err(), GhError::SemToken);
}
