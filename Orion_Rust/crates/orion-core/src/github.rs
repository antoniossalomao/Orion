//! F11.05: GitHub dentro do app. Pull requests do repositório do projeto, status de CI e comentários
//! por linha de código, com resposta e comentário novo.
//!
//! Só a janela pede, por clique seu; o modelo não chama nada daqui. Não é ferramenta do agente, por isso
//! não entra no registro de classes (REGRAS.md: ferramenta sem classe é negada). O que o GitHub devolve é
//! conteúdo externo: vai só para a tela, nunca para o prompt (REGRAS.md: conteúdo externo é dado).
//! Toda chamada vai ao registro de saídas, sem conteúdo nem URL (REGRAS.md: toda saída de dado fica
//! registrada, sem conteúdo). O token (D06) vem do cofre (`ORION_GITHUB_TOKEN`) e nunca aparece em erro,
//! em log ou na resposta.

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;
use zeroize::Zeroizing;

/// Nome do segredo no cofre do sistema (o mesmo da entrada do primeiro uso).
pub const SEGREDO: &str = "ORION_GITHUB_TOKEN";
const API: &str = "https://api.github.com";
/// Pull requests abertos lidos de uma vez.
const MAX_PRS: usize = 30;
/// PRs da lista que recebem o status de CI (cada um custa duas chamadas).
const MAX_CI_LISTA: usize = 10;
/// Arquivos do diff mostrados por PR e linhas por arquivo.
const MAX_ARQUIVOS: usize = 100;
const MAX_LINHAS: usize = 1500;
/// Linhas de diff no PR inteiro: 100 arquivos de 1500 linhas viravam 150 mil linhas na tela e cada tecla
/// no comentário redesenhava tudo.
const MAX_LINHAS_PR: usize = 6000;
/// Corpo do PR e do comentário mostrados na tela.
const MAX_CORPO: usize = 6000;
/// Comentário novo: o GitHub aceita mais, o painel não precisa.
pub const MAX_COMENTARIO: usize = 8000;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GhError {
    #[error("Guarde o token do GitHub em Configurações para comentar.")]
    SemToken,
    #[error("O GitHub recusou o token. Confira o token em Configurações.")]
    TokenRecusado,
    #[error("O limite de pedidos ao GitHub acabou. Tente de novo mais tarde.")]
    Limite,
    #[error("O token do GitHub não tem permissão para isso.")]
    SemPermissao,
    #[error("Repositório ou PR não encontrado, ou o token não tem acesso a ele.")]
    NaoEncontrado,
    #[error("O GitHub recusou o comentário: a linha precisa estar no diff do PR.")]
    Recusado,
    #[error("O GitHub respondeu com erro {0}.")]
    Status(u16),
    #[error("Não consegui falar com o GitHub.")]
    Rede,
    #[error("{0}")]
    Invalido(String),
}

// ---------- repositório do projeto ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Repo {
    pub owner: String,
    pub name: String,
}

impl Repo {
    /// `dono/repo`, como o GitHub mostra.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    /// Remoto do Git apontando para o github.com: `https://github.com/d/r(.git)`, `git@github.com:d/r.git`
    /// ou `ssh://git@github.com/d/r.git`. Usuário e senha embutidos na URL são descartados, nunca guardados.
    pub fn from_remote(url: &str) -> Option<Repo> {
        let u = url.trim();
        let caminho = if let Some(r) = u.strip_prefix("git@github.com:") {
            r.to_string()
        } else if let Some(r) = u.strip_prefix("ssh://git@github.com/").or_else(|| u.strip_prefix("ssh://git@github.com:22/")) {
            r.to_string()
        } else {
            let p = url::Url::parse(u).ok()?;
            if !matches!(p.scheme(), "https" | "http") || !p.host_str()?.eq_ignore_ascii_case("github.com") || p.port().is_some() {
                return None;
            }
            p.path().trim_start_matches('/').to_string()
        };
        let v = orion_vault::GithubRepo::parse(&format!("https://github.com/{caminho}")).ok()?;
        Some(Repo { owner: v.owner, name: v.name })
    }
}

/// Pasta do Git do projeto: `.git` como pasta ou, em worktree e submódulo, o arquivo `gitdir: …`.
fn pasta_git(raiz: &Path) -> Option<PathBuf> {
    let g = raiz.join(".git");
    if g.is_dir() {
        return Some(g);
    }
    let txt = std::fs::read_to_string(&g).ok()?;
    let alvo = txt.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let p = PathBuf::from(alvo);
    Some(if p.is_absolute() { p } else { raiz.join(p) })
}

/// `url` do `[remote "origin"]` no texto de um `config` do Git.
pub fn origin_do_config(config: &str) -> Option<String> {
    let mut no_origin = false;
    for l in config.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            let sec: String = l.chars().filter(|c| !c.is_whitespace()).collect();
            no_origin = sec == "[remote\"origin\"]";
            continue;
        }
        if no_origin {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim().eq_ignore_ascii_case("url") {
                    return Some(v.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    None
}

/// Repositório do GitHub do projeto, lido do `config` do Git sem rodar o Git.
pub fn repo_do_projeto(raiz: &Path) -> Option<Repo> {
    let git = pasta_git(raiz)?;
    // worktree: o config fica na pasta comum
    let comum = std::fs::read_to_string(git.join("commondir")).ok().map(|c| {
        let p = PathBuf::from(c.trim());
        if p.is_absolute() { p } else { git.join(p) }
    });
    let config = std::fs::read_to_string(comum.unwrap_or_else(|| git.clone()).join("config")).ok()?;
    Repo::from_remote(&origin_do_config(&config)?)
}

/// Branch atual do projeto pelo `HEAD`; vazio com HEAD destacado.
pub fn branch_do_projeto(raiz: &Path) -> String {
    pasta_git(raiz)
        .and_then(|g| std::fs::read_to_string(g.join("HEAD")).ok())
        .and_then(|h| h.trim().strip_prefix("ref: refs/heads/").map(str::to_string))
        .unwrap_or_default()
}

// ---------- o que a tela mostra ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pr {
    pub numero: u64,
    pub titulo: String,
    pub autor: String,
    /// Branch do PR (`head.ref`) e o commit dele.
    pub head: String,
    pub sha: String,
    pub base: String,
    /// O branch do PR mora noutro repositório (fork, ou o fork já apagado): o `head` com o mesmo nome
    /// do seu branch (quase sempre `main`) não é o seu.
    pub fork: bool,
    pub rascunho: bool,
    pub atualizado: String,
    pub url: String,
    /// `ok`, `falha`, `pendente`, `nenhum`; vazio quando a lista não leu o CI deste PR.
    pub ci: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub nome: String,
    /// `ok`, `falha`, `pendente` ou `neutro`.
    pub estado: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ci {
    pub estado: String,
    pub itens: Vec<Check>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Linha {
    /// `+`, `-`, ` ` ou `@` (cabeçalho do trecho).
    pub tipo: String,
    pub texto: String,
    pub antiga: Option<u64>,
    pub nova: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Arquivo {
    pub caminho: String,
    pub estado: String,
    pub adicoes: u64,
    pub remocoes: u64,
    pub linhas: Vec<Linha>,
    /// Diff grande demais (o GitHub não manda o trecho ou passou do teto): só no GitHub.
    pub truncado: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comentario {
    pub id: u64,
    pub autor: String,
    pub corpo: String,
    pub quando: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conversa {
    /// Id do primeiro comentário (é nele que a resposta entra).
    pub id: u64,
    pub caminho: String,
    /// Linha no diff atual; `None` quando o código mudou e o comentário ficou desatualizado.
    pub linha: Option<u64>,
    pub linha_original: Option<u64>,
    /// `RIGHT` (versão nova) ou `LEFT` (versão antiga).
    pub lado: String,
    pub comentarios: Vec<Comentario>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Detalhe {
    pub pr: Pr,
    pub corpo: String,
    pub ci: Ci,
    pub arquivos: Vec<Arquivo>,
    pub conversas: Vec<Conversa>,
}

/// Comentário novo numa linha do diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NovoComentario {
    pub sha: String,
    pub caminho: String,
    pub linha: u64,
    pub lado: String,
    pub corpo: String,
}

impl NovoComentario {
    /// Formato antes de sair do computador: o GitHub decide o resto (linha fora do diff volta 422).
    pub fn validar(&self) -> Result<(), GhError> {
        validar_corpo(&self.corpo)?;
        if self.sha.len() != 40 || !self.sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(GhError::Invalido("commit do PR inválido".into()));
        }
        let c = &self.caminho;
        if c.is_empty() || c.len() > 4096 || c.starts_with('/') || c.split('/').any(|p| p == ".." || p.is_empty()) || c.chars().any(char::is_control) {
            return Err(GhError::Invalido("caminho do arquivo inválido".into()));
        }
        if self.linha == 0 {
            return Err(GhError::Invalido("linha inválida".into()));
        }
        if !matches!(self.lado.as_str(), "LEFT" | "RIGHT") {
            return Err(GhError::Invalido("lado do diff inválido".into()));
        }
        Ok(())
    }
}

pub fn validar_corpo(corpo: &str) -> Result<(), GhError> {
    if corpo.trim().is_empty() {
        return Err(GhError::Invalido("Escreva o comentário.".into()));
    }
    if corpo.chars().count() > MAX_COMENTARIO {
        return Err(GhError::Invalido(format!("Comentário longo demais (até {MAX_COMENTARIO} caracteres).")));
    }
    Ok(())
}

// ---------- conversão das respostas ----------

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn cortar(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        return t.to_string();
    }
    let mut r: String = t.chars().take(max).collect();
    r.push('…');
    r
}

/// Só endereço do próprio GitHub vira link na tela.
fn url_github(v: &Value, k: &str) -> String {
    let u = s(v, k);
    if u.starts_with("https://github.com/") { u } else { String::new() }
}

pub fn pr_de(v: &Value) -> Pr {
    Pr {
        numero: v["number"].as_u64().unwrap_or(0),
        titulo: cortar(&s(v, "title"), 300),
        autor: s(&v["user"], "login"),
        head: s(&v["head"], "ref"),
        sha: s(&v["head"], "sha"),
        base: s(&v["base"], "ref"),
        fork: {
            let (h, b) = (s(&v["head"]["repo"], "full_name"), s(&v["base"]["repo"], "full_name"));
            h.is_empty() || !h.eq_ignore_ascii_case(&b)
        },
        rascunho: v["draft"].as_bool().unwrap_or(false),
        atualizado: s(v, "updated_at"),
        url: url_github(v, "html_url"),
        ci: String::new(),
    }
}

/// Estado de um check run (`status` + `conclusion`) no vocabulário da tela.
fn estado_check(status: &str, conclusao: &str) -> &'static str {
    if status != "completed" {
        return "pendente";
    }
    match conclusao {
        "success" => "ok",
        "failure" | "timed_out" | "cancelled" | "action_required" | "startup_failure" => "falha",
        _ => "neutro",
    }
}

fn estado_status(state: &str) -> &'static str {
    match state {
        "success" => "ok",
        "failure" | "error" => "falha",
        "pending" => "pendente",
        _ => "neutro",
    }
}

/// Junta os check runs (Actions e apps) e os status antigos (`/status`) num resumo só.
pub fn ci_de(check_runs: &Value, status: &Value) -> Ci {
    let mut itens: Vec<Check> = check_runs["check_runs"]
        .as_array()
        .map(|a| a.iter().map(|c| Check { nome: s(c, "name"), estado: estado_check(c["status"].as_str().unwrap_or(""), c["conclusion"].as_str().unwrap_or("")).into(), url: url_github(c, "html_url") }).collect())
        .unwrap_or_default();
    if let Some(a) = status["statuses"].as_array() {
        itens.extend(a.iter().map(|c| Check {
            nome: s(c, "context"),
            estado: estado_status(c["state"].as_str().unwrap_or("")).into(),
            url: url_github(c, "target_url"),
        }));
    }
    itens.sort_by_key(|c| (match c.estado.as_str() { "falha" => 0, "pendente" => 1, "ok" => 2, _ => 3 }, c.nome.to_lowercase()));
    let tem = |e: &str| itens.iter().any(|c| c.estado == e);
    let estado = if tem("falha") {
        "falha"
    } else if tem("pendente") {
        "pendente"
    } else if tem("ok") {
        "ok"
    } else {
        "nenhum"
    };
    Ci { estado: estado.into(), itens }
}

static TRECHO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@").expect("regex do trecho"));

/// Linhas do `patch` de um arquivo, com o número na versão antiga e na nova (é o que o comentário usa).
pub fn linhas_do_patch(patch: &str) -> (Vec<Linha>, bool) {
    let (mut antiga, mut nova) = (0u64, 0u64);
    let mut r = vec![];
    for l in patch.lines() {
        if r.len() >= MAX_LINHAS {
            return (r, true);
        }
        if let Some(c) = TRECHO.captures(l) {
            antiga = c[1].parse().unwrap_or(0);
            nova = c[2].parse().unwrap_or(0);
            r.push(Linha { tipo: "@".into(), texto: l.to_string(), antiga: None, nova: None });
            continue;
        }
        if l.starts_with('\\') {
            continue;
        }
        let (tipo, texto) = match l.chars().next() {
            Some('+') => ("+", &l[1..]),
            Some('-') => ("-", &l[1..]),
            Some(' ') => (" ", &l[1..]),
            _ => (" ", l),
        };
        let linha = match tipo {
            "+" => {
                nova += 1;
                Linha { tipo: "+".into(), texto: texto.into(), antiga: None, nova: Some(nova - 1) }
            }
            "-" => {
                antiga += 1;
                Linha { tipo: "-".into(), texto: texto.into(), antiga: Some(antiga - 1), nova: None }
            }
            _ => {
                antiga += 1;
                nova += 1;
                Linha { tipo: " ".into(), texto: texto.into(), antiga: Some(antiga - 1), nova: Some(nova - 1) }
            }
        };
        r.push(linha);
    }
    (r, false)
}

pub fn arquivos_de(v: &Value) -> Vec<Arquivo> {
    v.as_array()
        .map(|a| {
            a.iter()
                .take(MAX_ARQUIVOS)
                .scan(MAX_LINHAS_PR, |resta, f| {
                    let (mut linhas, mut cortado) = f["patch"].as_str().map(linhas_do_patch).unwrap_or((vec![], true));
                    if linhas.len() > *resta {
                        linhas.truncate(*resta);
                        cortado = true;
                    }
                    *resta -= linhas.len();
                    Some((f, linhas, cortado))
                })
                .map(|(f, linhas, cortado)| {
                    Arquivo {
                        caminho: s(f, "filename"),
                        estado: s(f, "status"),
                        adicoes: f["additions"].as_u64().unwrap_or(0),
                        remocoes: f["deletions"].as_u64().unwrap_or(0),
                        linhas,
                        truncado: cortado,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn comentario_de(c: &Value) -> Comentario {
    Comentario { id: c["id"].as_u64().unwrap_or(0), autor: s(&c["user"], "login"), corpo: cortar(&s(c, "body"), MAX_CORPO), quando: s(c, "created_at"), url: url_github(c, "html_url") }
}

/// Comentários de revisão agrupados por conversa: o primeiro abre, as respostas (`in_reply_to_id`) seguem.
pub fn conversas_de(v: &Value) -> Vec<Conversa> {
    let todos = v.as_array().cloned().unwrap_or_default();
    let mut conversas: Vec<Conversa> = vec![];
    for c in todos.iter().filter(|c| c["in_reply_to_id"].is_null()) {
        conversas.push(Conversa {
            id: c["id"].as_u64().unwrap_or(0),
            caminho: s(c, "path"),
            linha: c["line"].as_u64(),
            linha_original: c["original_line"].as_u64(),
            lado: if s(c, "side") == "LEFT" { "LEFT".into() } else { "RIGHT".into() },
            comentarios: vec![comentario_de(c)],
        });
    }
    for c in todos.iter().filter(|c| !c["in_reply_to_id"].is_null()) {
        let pai = c["in_reply_to_id"].as_u64();
        if let Some(cv) = conversas.iter_mut().find(|cv| Some(cv.id) == pai) {
            cv.comentarios.push(comentario_de(c));
        }
    }
    for cv in &mut conversas {
        cv.comentarios.sort_by(|a, b| a.quando.cmp(&b.quando).then(a.id.cmp(&b.id)));
    }
    conversas
}

// ---------- cliente ----------

pub struct Github {
    http: reqwest::Client,
    base: String,
    token: Option<Zeroizing<String>>,
}

impl Github {
    /// Cliente do api.github.com com o token do cofre, se houver (sem token: só repositório público).
    pub fn novo() -> Self {
        let token = orion_ai::secrets::get_secret(SEGREDO).map(|t| Zeroizing::new(t.trim().to_string())).filter(|t| !t.is_empty());
        Self::com_base(API, token)
    }

    /// Outro endereço da API (testes contra servidor local).
    pub fn com_base(base: &str, token: Option<Zeroizing<String>>) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().unwrap_or_default();
        Self { http, base: base.trim_end_matches('/').to_string(), token }
    }

    pub fn autenticado(&self) -> bool {
        self.token.is_some()
    }

    async fn pedir(&self, metodo: reqwest::Method, caminho: &str, corpo: Option<&Value>, kind: &str) -> Result<Value, GhError> {
        orion_ai::rede::exigir_url(&self.base).map_err(|_| GhError::Rede)?; // F27.02
        let bytes = corpo.map(|c| serde_json::to_vec(c).unwrap_or_default()).unwrap_or_default();
        let mut m = orion_ai::saidas::medir("github", kind, "", bytes.len(), if corpo.is_some() { "comentario" } else { "" });
        let mut req = self
            .http
            .request(metodo, format!("{}{caminho}", self.base))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "Orion");
        if let Some(t) = &self.token {
            req = req.bearer_auth(t.as_str());
        }
        if corpo.is_some() {
            req = req.header("Content-Type", "application/json").body(bytes);
        }
        let r = req.send().await.map_err(|_| GhError::Rede)?;
        let status = r.status().as_u16();
        let sem_cota = r.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0");
        let texto = r.bytes().await.map_err(|_| GhError::Rede)?;
        m.bytes_in = texto.len();
        match status {
            200..=299 => {
                m.ok = true;
                Ok(serde_json::from_slice(&texto).unwrap_or(Value::Null))
            }
            401 => Err(GhError::TokenRecusado),
            403 | 429 if sem_cota || status == 429 => Err(GhError::Limite),
            403 => Err(GhError::SemPermissao),
            404 => Err(GhError::NaoEncontrado),
            422 => Err(GhError::Recusado),
            s => Err(GhError::Status(s)),
        }
    }

    async fn get(&self, caminho: &str, kind: &str) -> Result<Value, GhError> {
        self.pedir(reqwest::Method::GET, caminho, None, kind).await
    }

    fn raiz(repo: &Repo) -> String {
        format!("/repos/{}/{}", repo.owner, repo.name)
    }

    /// Status de CI de um commit: check runs e status antigos.
    pub async fn ci(&self, repo: &Repo, sha: &str) -> Result<Ci, GhError> {
        if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(Ci { estado: "nenhum".into(), itens: vec![] });
        }
        let r = Self::raiz(repo);
        let (u_runs, u_status) = (format!("{r}/commits/{sha}/check-runs?per_page=100"), format!("{r}/commits/{sha}/status?per_page=100"));
        let (runs, status) = futures::join!(self.get(&u_runs, "github_ci"), self.get(&u_status, "github_ci"));
        // sem permissão de leitura dos checks (token fino) o status antigo ainda vale, e vice-versa
        match (runs, status) {
            (Err(e), Err(_)) => Err(e),
            (a, b) => Ok(ci_de(&a.unwrap_or(Value::Null), &b.unwrap_or(Value::Null))),
        }
    }

    /// F26.01: anotações dos checks de um commit (falhas e avisos, com arquivo e linha), para a fila de
    /// automelhoria. `None` enquanto algum check roda ou se o commit não tem checks. Só leitura.
    pub async fn anotacoes(&self, repo: &Repo, sha: &str) -> Result<Option<Vec<Value>>, GhError> {
        if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let r = Self::raiz(repo);
        let runs = match self.get(&format!("{r}/commits/{sha}/check-runs?per_page=100"), "github_ci").await {
            Ok(v) => v,
            Err(GhError::NaoEncontrado) => return Ok(None),
            Err(e) => return Err(e),
        };
        let lista = runs["check_runs"].as_array().cloned().unwrap_or_default();
        if lista.is_empty() || lista.iter().any(|c| c["status"].as_str() != Some("completed")) {
            return Ok(None);
        }
        let mut out = vec![];
        for c in lista.iter().filter(|c| c["output"]["annotations_count"].as_u64().unwrap_or(0) > 0).take(10) {
            let Some(id) = c["id"].as_u64() else { continue };
            let v = self.get(&format!("{r}/check-runs/{id}/annotations?per_page=100"), "github_ci").await?;
            out.extend(v.as_array().cloned().unwrap_or_default());
        }
        Ok(Some(out))
    }

    /// PRs abertos, do mais recente ao mais antigo. Com token, os primeiros já vêm com o CI; o PR do
    /// branch atual recebe o CI sempre.
    pub async fn prs(&self, repo: &Repo, branch: &str) -> Result<Vec<Pr>, GhError> {
        let v = self.get(&format!("{}/pulls?state=open&sort=updated&direction=desc&per_page={MAX_PRS}", Self::raiz(repo)), "github_prs").await?;
        let mut prs: Vec<Pr> = v.as_array().map(|a| a.iter().map(pr_de).collect()).unwrap_or_default();
        let ler: Vec<usize> = prs.iter().enumerate().filter(|(i, p)| (self.autenticado() && *i < MAX_CI_LISTA) || (!branch.is_empty() && p.head == branch && !p.fork)).map(|(i, _)| i).collect();
        let cis = futures::future::join_all(ler.iter().map(|&i| self.ci(repo, &prs[i].sha))).await;
        for (i, c) in ler.into_iter().zip(cis) {
            prs[i].ci = c.map(|c| c.estado).unwrap_or_default();
        }
        Ok(prs)
    }

    /// Um PR com CI, arquivos alterados e as conversas por linha.
    pub async fn detalhe(&self, repo: &Repo, numero: u64) -> Result<Detalhe, GhError> {
        let r = Self::raiz(repo);
        let (u_pr, u_arquivos, u_comentarios) = (format!("{r}/pulls/{numero}"), format!("{r}/pulls/{numero}/files?per_page={MAX_ARQUIVOS}"), format!("{r}/pulls/{numero}/comments?per_page=100"));
        let (pr, arquivos, comentarios) = futures::join!(self.get(&u_pr, "github_pr"), self.get(&u_arquivos, "github_pr"), self.get(&u_comentarios, "github_pr"));
        let pr_v = pr?;
        let mut pr = pr_de(&pr_v);
        let ci = self.ci(repo, &pr.sha).await.unwrap_or(Ci { estado: "nenhum".into(), itens: vec![] });
        pr.ci = ci.estado.clone();
        Ok(Detalhe { pr, corpo: cortar(&s(&pr_v, "body"), MAX_CORPO), ci, arquivos: arquivos_de(&arquivos?), conversas: conversas_de(&comentarios?) })
    }

    /// Comentário novo numa linha do diff (o clique em Publicar é o pedido).
    pub async fn comentar(&self, repo: &Repo, numero: u64, c: &NovoComentario) -> Result<Comentario, GhError> {
        c.validar()?;
        if !self.autenticado() {
            return Err(GhError::SemToken);
        }
        let corpo = json!({"body": c.corpo, "commit_id": c.sha, "path": c.caminho, "line": c.linha, "side": c.lado});
        let v = self.pedir(reqwest::Method::POST, &format!("{}/pulls/{numero}/comments", Self::raiz(repo)), Some(&corpo), "github_comentario").await?;
        Ok(comentario_de(&v))
    }

    /// F26.02: PR novo de uma branch que a automelhoria acabou de enviar. Nunca faz merge; o PR espera
    /// a sua revisão.
    pub async fn abrir_pr(&self, repo: &Repo, titulo: &str, corpo: &str, head: &str, base: &str) -> Result<Pr, GhError> {
        if !self.autenticado() {
            return Err(GhError::SemToken);
        }
        let nome_ok = |b: &str| !b.is_empty() && b.len() <= 200 && b.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c)) && !b.contains("..");
        if titulo.trim().is_empty() || titulo.chars().count() > 256 || corpo.chars().count() > 60_000 || !nome_ok(head) || !nome_ok(base) {
            return Err(GhError::Invalido("PR com título, corpo ou branch fora do formato".into()));
        }
        let c = json!({"title": titulo, "body": corpo, "head": head, "base": base, "draft": false, "maintainer_can_modify": false});
        let v = self.pedir(reqwest::Method::POST, &format!("{}/pulls", Self::raiz(repo)), Some(&c), "github_pr_novo").await?;
        Ok(pr_de(&v))
    }

    /// Resposta numa conversa que já existe.
    pub async fn responder(&self, repo: &Repo, numero: u64, conversa: u64, texto: &str) -> Result<Comentario, GhError> {
        validar_corpo(texto)?;
        if !self.autenticado() {
            return Err(GhError::SemToken);
        }
        let corpo = json!({"body": texto});
        let v = self.pedir(reqwest::Method::POST, &format!("{}/pulls/{numero}/comments/{conversa}/replies", Self::raiz(repo)), Some(&corpo), "github_comentario").await?;
        Ok(comentario_de(&v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remoto_https_ssh_e_com_credencial() {
        let r = Repo { owner: "antoniossalomao".into(), name: "Orion".into() };
        assert_eq!(Repo::from_remote("https://github.com/antoniossalomao/Orion.git"), Some(r.clone()));
        assert_eq!(Repo::from_remote("git@github.com:antoniossalomao/Orion.git"), Some(r.clone()));
        assert_eq!(Repo::from_remote("ssh://git@github.com/antoniossalomao/Orion"), Some(r.clone()));
        assert_eq!(Repo::from_remote("https://x-access-token:abc@github.com/antoniossalomao/Orion"), Some(r.clone()));
        assert_eq!(r.slug(), "antoniossalomao/Orion");
        assert_eq!(Repo::from_remote("https://gitlab.com/a/b.git"), None);
        assert_eq!(Repo::from_remote("https://github.com.evil.io/a/b"), None);
        assert_eq!(Repo::from_remote("https://github.com/a"), None);
        assert_eq!(Repo::from_remote("https://github.com:8443/a/b"), None);
        assert_eq!(Repo::from_remote("file:///github.com/a/b"), None);
    }

    #[test]
    fn origin_e_branch_lidos_da_pasta_git() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join(".git")).unwrap();
        std::fs::write(d.path().join(".git/config"), "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = https://github.com/o/u.git\n[remote \"origin\"]\n\turl = git@github.com:dono/repo.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n").unwrap();
        std::fs::write(d.path().join(".git/HEAD"), "ref: refs/heads/feat/painel\n").unwrap();
        assert_eq!(repo_do_projeto(d.path()), Some(Repo { owner: "dono".into(), name: "repo".into() }));
        assert_eq!(branch_do_projeto(d.path()), "feat/painel");
        std::fs::write(d.path().join(".git/HEAD"), "1bda05d0000000000000000000000000000000ff\n").unwrap();
        assert_eq!(branch_do_projeto(d.path()), "");
        let sem = tempfile::tempdir().unwrap();
        assert_eq!(repo_do_projeto(sem.path()), None);
    }

    #[test]
    fn patch_numera_as_duas_versoes() {
        let (l, cortado) = linhas_do_patch("@@ -10,3 +10,4 @@ fn a()\n x\n-y\n+z\n+w\n\\ No newline at end of file\n q");
        assert!(!cortado);
        assert_eq!(l[0].tipo, "@");
        assert_eq!((l[1].antiga, l[1].nova), (Some(10), Some(10)));
        assert_eq!((l[2].tipo.as_str(), l[2].antiga, l[2].nova), ("-", Some(11), None));
        assert_eq!((l[3].tipo.as_str(), l[3].antiga, l[3].nova), ("+", None, Some(11)));
        assert_eq!((l[4].nova, l[5].antiga, l[5].nova), (Some(12), Some(12), Some(13)));
        assert_eq!(l.len(), 6);
    }

    #[test]
    fn ci_junta_checks_e_status_com_falha_primeiro() {
        let runs = json!({"check_runs":[
            {"name":"build","status":"completed","conclusion":"success","html_url":"https://github.com/o/r/runs/1"},
            {"name":"windows","status":"in_progress","conclusion":null,"html_url":"https://evil.example/x"}]});
        let st = json!({"statuses":[{"context":"lint","state":"failure","target_url":"https://github.com/o/r/s"}]});
        let c = ci_de(&runs, &st);
        assert_eq!(c.estado, "falha");
        assert_eq!(c.itens[0].nome, "lint");
        assert_eq!(c.itens[1].estado, "pendente");
        assert_eq!(c.itens[1].url, "", "link fora do github.com não vira botão");
        assert_eq!(ci_de(&Value::Null, &Value::Null).estado, "nenhum");
        assert_eq!(ci_de(&json!({"check_runs":[{"name":"a","status":"queued"}]}), &Value::Null).estado, "pendente");
    }

    #[test]
    fn conversas_agrupam_respostas_e_marcam_desatualizadas() {
        let v = json!([
            {"id":1,"path":"a.rs","line":5,"original_line":5,"side":"RIGHT","body":"isso quebra","user":{"login":"ana"},"created_at":"2026-12-01T10:00:00Z"},
            {"id":3,"in_reply_to_id":1,"path":"a.rs","line":5,"body":"corrigido","user":{"login":"antonio"},"created_at":"2026-12-01T11:00:00Z"},
            {"id":2,"path":"b.rs","line":null,"original_line":9,"side":"LEFT","body":"velho","user":{"login":"bot"},"created_at":"2026-12-01T09:00:00Z"}]);
        let c = conversas_de(&v);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].comentarios.iter().map(|x| x.autor.as_str()).collect::<Vec<_>>(), ["ana", "antonio"]);
        assert_eq!((c[1].linha, c[1].linha_original, c[1].lado.as_str()), (None, Some(9), "LEFT"));
    }

    #[test]
    fn comentario_novo_valida_antes_de_sair() {
        let ok = NovoComentario { sha: "a".repeat(40), caminho: "src/a.rs".into(), linha: 3, lado: "RIGHT".into(), corpo: "ok".into() };
        assert!(ok.validar().is_ok());
        for ruim in [
            NovoComentario { corpo: "  ".into(), ..ok.clone() },
            NovoComentario { sha: "xyz".into(), ..ok.clone() },
            NovoComentario { caminho: "../etc/passwd".into(), ..ok.clone() },
            NovoComentario { linha: 0, ..ok.clone() },
            NovoComentario { lado: "MEIO".into(), ..ok.clone() },
            NovoComentario { corpo: "x".repeat(MAX_COMENTARIO + 1), ..ok.clone() },
        ] {
            assert!(ruim.validar().is_err(), "{ruim:?}");
        }
    }
}
