//! Catálogo curado de servidores MCP (F19.05): a tela Configurações › Conectores e Extensões mostra
//! estes conectores prontos, com o endereço oficial, o que pedem para entrar e a classe de risco de
//! cada ferramenta conhecida. Adicionar cria uma conexão revisada comum (`host::parse_config`), com o
//! segredo no cofre do SO e as classes daqui (REGRAS.md: MCP: a classe de risco é sua, não do
//! servidor). Ferramenta que o servidor anunciar e não estiver aqui fica de fora até você classificar.
//!
//! As listas de ferramentas são as documentadas pelos fornecedores; nomes que um servidor não tiver
//! não fazem nada. Leitura roda direto; o resto pede confirmação no chat (conexão revisada confirma
//! tudo que não é leitura).
//!
//! Slack e Notion entram por login OAuth na janela (`orion-server/src/rotas/conectores.rs`): a conta
//! fica em `oauth_accounts` com os tokens no cofre (`orion-core/src/accounts.rs`), e o retorno do
//! navegador chega num ouvinte temporário só em `127.0.0.1`, aberto para aquele login e fechado no fim.

use orion_policy::Risk;
use serde_json::{json, Map, Value};
use std::path::Path;

/// Como o conector entra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acesso {
    /// Servidor remoto oficial com `Authorization: Bearer` (token guardado no cofre como `segredo`).
    Token { segredo: &'static str, rotulo: &'static str, dica: &'static str },
    /// Programa local que você instalou; um valor vai do cofre para a variável `var` ao subir.
    Local { executavel: &'static str, args: &'static [&'static str], var: &'static str, segredo: &'static str, rotulo: &'static str, dica: &'static str },
    /// Login OAuth no navegador do sistema, com retorno num ouvinte temporário em `127.0.0.1`.
    OAuth {
        /// Escopos pedidos; vazio quando o servidor não usa escopos (a permissão é escolhida na tela dele).
        escopos: &'static [&'static str],
        /// Precisa de um app seu no fornecedor (ID do cliente e, se não for PKCE, a chave).
        app_proprio: bool,
        /// Endereços fixos de autorização e de token, quando o fornecedor não oferece registro dinâmico.
        fixo: Option<(&'static str, &'static str)>,
        /// Domínios em que a página de login pode estar (o próprio ou subdomínio).
        dominios: &'static [&'static str],
        /// Porta fixa do retorno, para fornecedor que só aceita endereço de retorno cadastrado; 0 = livre.
        porta: u16,
        dica: &'static str,
    },
}

/// Porta fixa do retorno do login do Slack: o endereço `http://localhost:47826/accounts/callback` vai
/// cadastrado no app Slack, que confere o endereço de retorno pelo prefixo.
pub const PORTA_SLACK: u16 = 47826;

/// Escopos de usuário do Slack para as ferramentas abaixo (documentação do servidor MCP do Slack).
const ESCOPOS_SLACK: &[&str] = &[
    "search:read.public", "search:read.private", "search:read.mpim", "search:read.im", "search:read.files", "search:read.users", "channels:history", "groups:history",
    "mpim:history", "im:history", "channels:read", "groups:read", "im:read", "mpim:read", "users:read", "users:read.email", "files:read", "canvases:read", "chat:write",
    "canvases:write",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conector {
    pub id: &'static str,
    pub nome: &'static str,
    pub descricao: &'static str,
    /// Endereço do servidor remoto (vazio para programa local).
    pub url: &'static str,
    pub acesso: Acesso,
    /// Ferramentas de leitura: rodam sem pergunta.
    pub leitura: &'static [&'static str],
    /// Ferramentas que mudam algo: pedem confirmação.
    pub escrita: &'static [&'static str],
    /// Página oficial do fornecedor sobre o servidor.
    pub docs: &'static str,
}

const CATALOGO: &[Conector] = &[
    Conector {
        id: "github",
        nome: "GitHub",
        descricao: "Repositórios, issues e pull requests pelo servidor oficial do GitHub.",
        url: "https://api.githubcopilot.com/mcp/",
        acesso: Acesso::Token { segredo: "ORION_MCP_GITHUB_TOKEN", rotulo: "Token de acesso pessoal", dica: "Crie em github.com › Settings › Developer settings › Personal access tokens, só com o que o Orion deve ler." },
        leitura: &[
            "get_me", "search_repositories", "search_code", "search_issues", "search_pull_requests", "get_file_contents", "list_branches", "list_commits", "get_commit",
            "list_issues", "get_issue", "issue_read", "get_issue_comments", "list_pull_requests", "get_pull_request", "pull_request_read", "get_pull_request_files",
            "get_pull_request_status", "list_tags", "list_releases", "get_latest_release",
        ],
        escrita: &["create_issue", "update_issue", "issue_write", "add_issue_comment", "create_pull_request", "update_pull_request", "create_branch", "create_or_update_file", "push_files"],
        docs: "https://docs.github.com/en/copilot/how-tos/provide-context/use-mcp-in-your-ide/set-up-the-github-mcp-server",
    },
    Conector {
        id: "slack",
        nome: "Slack",
        descricao: "Canais, conversas e busca de mensagens pelo servidor oficial do Slack.",
        url: "https://mcp.slack.com/mcp",
        acesso: Acesso::OAuth {
            escopos: ESCOPOS_SLACK,
            app_proprio: true,
            fixo: Some(("https://slack.com/oauth/v2_user/authorize", "https://slack.com/api/oauth.v2.user.access")),
            dominios: &["slack.com"],
            porta: PORTA_SLACK,
            dica: "O Slack só aceita app registrado por você (app interno do seu workspace). Em api.slack.com/apps, crie o app, ligue o PKCE em OAuth & Permissions, cadastre o endereço de retorno http://localhost:47826/accounts/callback e copie o Client ID.",
        },
        // nomes do servidor oficial; os que ele não tiver não fazem nada
        leitura: &[
            "slack_search_public", "slack_search_public_and_private", "slack_search_channels", "slack_search_users", "slack_read_channel", "slack_read_thread",
            "slack_read_canvas", "slack_read_user_profile",
        ],
        escrita: &["slack_send_message", "slack_send_message_draft", "slack_schedule_message", "slack_create_canvas", "slack_update_canvas"],
        docs: "https://docs.slack.dev/ai/slack-mcp-server",
    },
    Conector {
        id: "postgres",
        nome: "PostgreSQL",
        descricao: "Esquemas, consultas e saúde do banco pelo Postgres MCP Pro, em modo restrito (só leitura).",
        url: "",
        acesso: Acesso::Local {
            executavel: "postgres-mcp",
            args: &["--access-mode=restricted"],
            var: "DATABASE_URI",
            segredo: "ORION_MCP_POSTGRES_URI",
            rotulo: "Endereço do banco",
            dica: "Instale com `uv tool install postgres-mcp` (ou `pipx install postgres-mcp`) e use o caminho completo do postgres-mcp.exe.",
        },
        leitura: &["list_schemas", "list_objects", "get_object_details", "explain_query", "get_top_queries", "analyze_workload_indexes", "analyze_query_indexes", "analyze_db_health"],
        // modo restrito: o servidor só roda SQL de leitura, mas a consulta é texto livre; confirma
        escrita: &["execute_sql"],
        docs: "https://github.com/crystaldba/postgres-mcp",
    },
    Conector {
        id: "notion",
        nome: "Notion",
        descricao: "Páginas e bancos de dados pelo servidor oficial da Notion.",
        url: "https://mcp.notion.com/mcp",
        acesso: Acesso::OAuth {
            escopos: &[],
            app_proprio: false,
            fixo: None,
            dominios: &["notion.com", "notion.so"],
            porta: 0,
            dica: "Login na Notion pelo navegador; você escolhe lá quais páginas o Orion vê. O Orion se registra sozinho no servidor oficial.",
        },
        leitura: &["notion-search", "notion-fetch", "notion-get-comments", "notion-get-users", "notion-get-teams", "notion-get-self"],
        escrita: &["notion-create-pages", "notion-update-page", "notion-move-pages", "notion-duplicate-page", "notion-create-database", "notion-create-comment"],
        docs: "https://developers.notion.com/docs/mcp",
    },
    Conector {
        id: "linear",
        nome: "Linear",
        descricao: "Issues, projetos e times pelo servidor oficial do Linear.",
        url: "https://mcp.linear.app/mcp",
        acesso: Acesso::Token { segredo: "ORION_MCP_LINEAR_TOKEN", rotulo: "Chave de API", dica: "Crie em Linear › Settings › Security & access › Personal API keys." },
        leitura: &[
            "list_issues", "get_issue", "list_comments", "list_projects", "get_project", "list_teams", "get_team", "list_users", "get_user", "list_issue_statuses",
            "list_issue_labels", "list_cycles", "list_documents", "get_document", "search_documentation",
        ],
        escrita: &["create_issue", "update_issue", "save_issue", "create_comment", "create_project", "update_project", "save_project"],
        docs: "https://linear.app/docs/mcp",
    },
];

pub fn catalogo() -> &'static [Conector] {
    CATALOGO
}

pub fn conector(id: &str) -> Option<&'static Conector> {
    CATALOGO.iter().find(|c| c.id == id)
}

/// Endereços fixos de autorização e de token do conector do catálogo com este endereço de servidor.
pub fn oauth_fixo(url: &str) -> Option<(&'static str, &'static str)> {
    CATALOGO.iter().find(|c| c.url == url).and_then(|c| match c.acesso {
        Acesso::OAuth { fixo, .. } => fixo,
        _ => None,
    })
}

/// ID e chave do seu app no fornecedor, conferidos antes de ir ao cofre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppProprio {
    pub client_id: String,
    pub client_secret: Option<String>,
}

impl Conector {
    pub fn disponivel(&self) -> bool {
        true
    }

    pub fn oauth(&self) -> bool {
        matches!(self.acesso, Acesso::OAuth { .. })
    }

    /// Só abre no navegador a página de login `https` de um dos domínios do conector.
    pub fn login_permitido(&self, endereco: &str) -> bool {
        let Acesso::OAuth { dominios, .. } = self.acesso else { return false };
        let Ok(u) = url::Url::parse(endereco) else { return false };
        let host = u.host_str().unwrap_or("").to_ascii_lowercase();
        u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.port().is_none() && !endereco.chars().any(|c| c.is_whitespace() || c.is_control())
            && dominios.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
    }

    /// O app próprio (Slack) a partir do que você digitou; `None` para conector que se registra sozinho.
    pub fn app_proprio(&self, campos: &Value) -> Result<Option<AppProprio>, String> {
        let Acesso::OAuth { app_proprio, .. } = self.acesso else { return Err("Este conector entra por chave, não por login.".into()) };
        if !app_proprio {
            return Ok(None);
        }
        let texto = |k: &str| campos[k].as_str().unwrap_or("").trim().to_string();
        let id = texto("client_id");
        let chave = texto("client_secret");
        let limpo = |v: &str| !v.is_empty() && v.len() <= 256 && v.chars().all(|c| c.is_ascii_graphic());
        if !limpo(&id) {
            return Err("Client ID: copie o valor inteiro de Basic Information no app Slack.".into());
        }
        if !chave.is_empty() && !limpo(&chave) {
            return Err("Client Secret: cole o valor inteiro, sem espaços (ou deixe vazio com o PKCE ligado).".into());
        }
        Ok(Some(AppProprio { client_id: id, client_secret: Some(chave).filter(|c| !c.is_empty()) }))
    }

    /// Escopos que a conta OAuth pede.
    pub fn escopos(&self) -> Vec<String> {
        match self.acesso {
            Acesso::OAuth { escopos, .. } => escopos.iter().map(|s| (*s).to_string()).collect(),
            _ => vec![],
        }
    }

    /// Porta fixa do retorno do login (0 = livre).
    pub fn porta_retorno(&self) -> u16 {
        match self.acesso {
            Acesso::OAuth { porta, .. } => porta,
            _ => 0,
        }
    }

    /// Configuração da conexão HTTP revisada que usa a conta OAuth `conta`.
    pub fn conexao_oauth(&self, conta: &str) -> Value {
        json!({"id": self.id, "transport": "http", "url": self.url, "enabled": true, "authorized": true, "account_id": conta, "classifications": self.classificacoes()})
    }

    /// Classes de risco que a conexão recebe.
    pub fn classificacoes(&self) -> Map<String, Value> {
        let mut m = Map::new();
        for t in self.escrita {
            m.insert((*t).into(), json!(Risk::Write.as_str()));
        }
        for t in self.leitura {
            m.insert((*t).into(), json!(Risk::Read.as_str()));
        }
        m
    }

    /// O que a tela mostra (sem segredo, nada que dependa do computador).
    pub fn publico(&self) -> Value {
        let (tipo, campos, motivo, dica) = match self.acesso {
            Acesso::Token { rotulo, dica, .. } => ("token", json!([{"key": "token", "label": rotulo, "secret": true}]), "", dica),
            Acesso::Local { rotulo, dica, .. } => ("local", json!([{"key": "programa", "label": "Programa", "secret": false}, {"key": "endereco", "label": rotulo, "secret": true}]), "", dica),
            Acesso::OAuth { app_proprio: true, dica, .. } => (
                "oauth",
                json!([{"key": "client_id", "label": "Client ID", "secret": false}, {"key": "client_secret", "label": "Client Secret (vazio com PKCE)", "secret": true}]),
                "",
                dica,
            ),
            Acesso::OAuth { dica, .. } => ("oauth", json!([]), "", dica),
        };
        json!({
            "id": self.id, "nome": self.nome, "descricao": self.descricao, "url": self.url, "acesso": tipo, "disponivel": self.disponivel(),
            "motivo": motivo, "dica": dica, "campos": campos, "leitura": self.leitura.len(), "escrita": self.escrita.len(), "docs": self.docs,
        })
    }

    /// Configuração da conexão e os segredos a gravar no cofre, a partir do que você digitou.
    pub fn conexao(&self, campos: &Value) -> Result<(Value, Vec<(&'static str, String)>), String> {
        let texto = |k: &str| campos[k].as_str().unwrap_or("").trim().to_string();
        match self.acesso {
            Acesso::OAuth { .. } => Err("Este conector entra por login no navegador.".into()),
            Acesso::Token { segredo, rotulo, .. } => {
                let token = texto("token");
                if token.is_empty() || token.len() > 4096 || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(format!("{rotulo}: cole o valor inteiro, sem espaços."));
                }
                let cfg = json!({"id": self.id, "transport": "http", "url": self.url, "enabled": true, "authorized": true, "secret_ref": segredo, "classifications": self.classificacoes()});
                Ok((cfg, vec![(segredo, token)]))
            }
            Acesso::Local { executavel, args, var, segredo, rotulo, .. } => {
                let programa = texto("programa");
                let p = Path::new(&programa);
                let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                if !p.is_absolute() {
                    return Err("Programa: use o caminho completo (ex.: C:\\Users\\voce\\.local\\bin\\postgres-mcp.exe).".into());
                }
                // o catálogo só roda o programa que descreve; outro servidor entra por "Adicionar servidor"
                if nome != executavel && nome != format!("{executavel}.exe") {
                    return Err(format!("Programa: o arquivo precisa ser o {executavel}."));
                }
                let endereco = texto("endereco");
                if !(endereco.starts_with("postgresql://") || endereco.starts_with("postgres://")) || endereco.len() > 2048 || endereco.chars().any(char::is_control) {
                    return Err(format!("{rotulo}: use postgresql://usuario:senha@servidor:5432/banco."));
                }
                let cfg = json!({"id": self.id, "transport": "stdio", "command": programa, "args": args, "enabled": true, "trusted": true, "secret_env": {var: segredo}, "classifications": self.classificacoes()});
                Ok((cfg, vec![(segredo, endereco)]))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::host::{parse_config, ConnectionConfig};

    #[test]
    fn os_cinco_do_roteiro_estao_no_catalogo() {
        let ids: Vec<&str> = catalogo().iter().map(|c| c.id).collect();
        assert_eq!(ids, ["github", "slack", "postgres", "notion", "linear"]);
        for c in catalogo() {
            assert!(c.docs.starts_with("https://"), "{}", c.id);
            if !c.url.is_empty() {
                assert!(c.url.starts_with("https://") && crate::extensions::host::validar_endpoint(c.url).is_ok(), "{}", c.url);
            }
            for t in c.leitura {
                assert!(!c.escrita.contains(t), "{t} em leitura e escrita");
            }
            let p = c.publico();
            assert_eq!(p["disponivel"].as_bool(), Some(c.disponivel()));
            assert!(!p.to_string().contains("ORION_MCP_"), "a tela não vê o nome do segredo");
        }
        assert!(conector("slack").unwrap().oauth() && conector("notion").unwrap().oauth());
    }

    #[test]
    fn token_vira_conexao_http_com_segredo_no_cofre() {
        let gh = conector("github").unwrap();
        let (cfg, segredos) = gh.conexao(&json!({"token": " ghp_abc123 "})).unwrap();
        assert_eq!(segredos, vec![("ORION_MCP_GITHUB_TOKEN", "ghp_abc123".to_string())]);
        assert!(!cfg.to_string().contains("ghp_abc123"), "o token nunca fica na configuração");
        let ConnectionConfig::Http(h) = parse_config(&cfg).unwrap() else { panic!("http") };
        assert_eq!((h.url.as_str(), h.secret_ref.as_deref(), h.authorized, h.enabled), ("https://api.githubcopilot.com/mcp/", Some("ORION_MCP_GITHUB_TOKEN"), true, true));
        assert_eq!(h.classifications.get("get_me"), Some(&Risk::Read));
        assert_eq!(h.classifications.get("create_issue"), Some(&Risk::Write));
        assert!(gh.conexao(&json!({"token": "com espaço"})).is_err());
        assert!(gh.conexao(&json!({})).is_err());
    }

    #[test]
    fn postgres_local_so_com_o_programa_certo() {
        let pg = conector("postgres").unwrap();
        let prog = if cfg!(windows) { "C:\\Users\\a\\.local\\bin\\postgres-mcp.exe" } else { "/home/a/.local/bin/postgres-mcp" };
        let uri = "postgresql://orion:segredo@localhost:5432/app";
        let (cfg, segredos) = pg.conexao(&json!({"programa": prog, "endereco": uri})).unwrap();
        assert_eq!(segredos, vec![("ORION_MCP_POSTGRES_URI", uri.to_string())]);
        assert!(!cfg.to_string().contains("segredo@"), "a senha do banco não fica na configuração");
        let ConnectionConfig::Stdio(s) = parse_config(&cfg).unwrap() else { panic!("stdio") };
        assert_eq!(s.args, vec!["--access-mode=restricted"]);
        assert_eq!(s.secret_env.get("DATABASE_URI").map(String::as_str), Some("ORION_MCP_POSTGRES_URI"));
        assert_eq!(s.classifications.get("execute_sql"), Some(&Risk::Write), "SQL livre confirma");
        assert!(pg.conexao(&json!({"programa": "postgres-mcp", "endereco": uri})).is_err(), "caminho relativo");
        let outro = if cfg!(windows) { "C:\\x\\calc.exe" } else { "/usr/bin/sh" };
        assert!(pg.conexao(&json!({"programa": outro, "endereco": uri})).is_err(), "outro programa não entra pelo catálogo");
        assert!(pg.conexao(&json!({"programa": prog, "endereco": "mysql://x"})).is_err());
    }

    #[test]
    fn oauth_nao_cria_conexao_por_chave() {
        let e = conector("notion").unwrap().conexao(&json!({})).unwrap_err();
        assert!(e.contains("login"));
    }

    #[test]
    fn oauth_vira_conexao_com_a_conta() {
        let n = conector("notion").unwrap();
        let conta = "0123456789abcdef0123456789abcdef";
        let ConnectionConfig::Http(h) = parse_config(&n.conexao_oauth(conta)).unwrap() else { panic!("http") };
        assert_eq!((h.account_id.as_deref(), h.secret_ref.as_deref()), (Some(conta), None));
        assert_eq!(h.classifications.get("notion-search"), Some(&Risk::Read));
        assert!(n.app_proprio(&json!({})).unwrap().is_none(), "a Notion se registra sozinha");
        assert!(n.escopos().is_empty());
        assert_eq!(oauth_fixo("https://mcp.slack.com/mcp").map(|f| f.1), Some("https://slack.com/api/oauth.v2.user.access"));
        assert_eq!(oauth_fixo("https://mcp.notion.com/mcp"), None);
    }

    #[test]
    fn slack_pede_o_app_e_so_abre_login_do_slack() {
        let s = conector("slack").unwrap();
        assert!(s.app_proprio(&json!({})).is_err());
        assert_eq!(s.app_proprio(&json!({"client_id": " 123.456 "})).unwrap(), Some(AppProprio { client_id: "123.456".into(), client_secret: None }));
        assert!(s.app_proprio(&json!({"client_id": "1", "client_secret": "com espaço"})).is_err());
        assert_eq!(s.porta_retorno(), PORTA_SLACK);
        assert!(s.login_permitido("https://slack.com/oauth/v2_user/authorize?client_id=1"));
        assert!(!s.login_permitido("http://slack.com/oauth"));
        assert!(!s.login_permitido("https://slack.com.evil.example/oauth"));
        assert!(!s.login_permitido("https://evil.example/?u=https://slack.com"));
        assert!(conector("notion").unwrap().login_permitido("https://mcp.notion.com/authorize?x=1"));
        assert!(!conector("github").unwrap().login_permitido("https://github.com/login"));
    }

    #[test]
    fn secret_env_valida_nome_e_referencia() {
        let base = |env: Value| json!({"id": "x", "transport": "stdio", "command": if cfg!(windows) { "C:\\a.exe" } else { "/a" }, "enabled": true, "trusted": true, "secret_env": env});
        assert!(parse_config(&base(json!({"DATABASE_URI": "ORION_MCP_X"}))).is_ok());
        assert!(parse_config(&base(json!({"ORION_ADMIN": "ORION_MCP_X"}))).is_err(), "nada de ORION_* no servidor");
        assert!(parse_config(&base(json!({"database": "ORION_MCP_X"}))).is_err());
        assert!(parse_config(&base(json!({"DATABASE_URI": "GEMINI_API_KEY"}))).is_err(), "só segredos ORION_MCP_*");
        let sem = parse_config(&base(json!({}))).unwrap();
        assert!(sem.identidade_json().get("secret_env").is_none(), "conexão sem segredo mantém a identidade de antes");
    }
}
