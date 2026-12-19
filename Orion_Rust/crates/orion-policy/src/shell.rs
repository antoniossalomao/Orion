//! Classificador de comandos de shell: leitura segura ou precisa de confirmação.
//!
//! Inverte a lógica da antiga blocklist: só roda sem confirmação o que for provadamente
//! leitura; todo o resto pede confirmação (REGRAS.md: shell só roda sem confirmação o que é
//! leitura provada). Erros caem sempre para o lado seguro. Cobre PowerShell e shell POSIX.

use regex::Regex;
use std::sync::LazyLock;

// Qualquer um destes impede a prova de "só leitura": redirecionamento, substituição de
// comando, subexpressão, bloco de script, chamada de método, acesso estático (::), escape e
// variáveis.
static PROIBIDOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[<>`$(){}\[\]]|::").unwrap());
static SEPARADORES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|\||&&|[;|&\n\r]").unwrap());
// Leitura que vaza segredo para o modelo.
static SEGREDOS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\.env\b|credentials|token\.json|id_rsa|id_ed25519|id_ecdsa|\.ssh|\.aws|\.gnupg|\.kube|\.docker|\.netrc|\.npmrc|\.pgpass|\.pypirc|\.git-credentials|\.pem\b|\.key\b|\.pfx\b|\.p12\b|\.ppk\b|\.kdbx\b|auth\.db|orion\.db|auth\.json|hosts\.yml|\bsecrets?\b|keychain|\benv:",
    )
    .unwrap()
});

const POSIX_LEITURA: &[&str] = &[
    "ls", "pwd", "cat", "head", "tail", "wc", "whoami", "hostname", "uname", "uptime", "df", "du",
    "free", "ps", "which", "echo", "id", "stat", "file", "grep", "ver", "cal",
];
const PS_ALIASES_LEITURA: &[&str] = &[
    "gci", "gc", "gl", "gps", "gsv", "gm", "gcm", "gi", "gp", "gu", "dir", "type", "ls", "pwd",
    "cat", "echo", "where", "select", "measure", "ft", "fl", "fw", "write-output",
    "select-object", "where-object", "sort-object", "measure-object", "format-table",
    "format-list", "format-wide", "out-string", "convertto-json", "convertto-csv",
    "select-string", "test-path", "resolve-path", "split-path", "join-path",
];
const GET_NEGADOS: &[&str] = &["get-credential", "get-secret", "get-secretinfo"];
const VERSAO: &[&str] = &["--version", "-v", "-version", "-V"];
const RUNTIMES: &[&str] = &[
    "python", "python3", "pip", "pip3", "node", "npm", "uv", "git", "cargo", "rustc", "java",
    "javac", "dotnet", "go",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellVerdict {
    pub read_only: bool,
    pub reason: String,
}

impl ShellVerdict {
    fn nao(motivo: impl Into<String>) -> Self {
        ShellVerdict { read_only: false, reason: motivo.into() }
    }
}

fn strip_aspas(s: &str) -> &str {
    s.trim_matches(['"', '\''])
}

fn first_token(segmento: &str) -> (String, Vec<String>) {
    let mut partes = segmento.split_whitespace();
    let Some(primeiro) = partes.next() else { return (String::new(), vec![]) };
    let mut cmd = strip_aspas(primeiro).to_lowercase();
    if let Some(sem) = cmd.strip_suffix(".exe") {
        cmd = sem.to_string();
    }
    (cmd, partes.map(|p| strip_aspas(p).to_string()).collect())
}

/// `None` se o segmento é leitura; senão o motivo.
fn segmento_leitura(cmd: &str, args: &[String]) -> Option<String> {
    if cmd.is_empty() {
        return Some("comando vazio".into());
    }
    if GET_NEGADOS.contains(&cmd) {
        return Some(format!("'{cmd}' expõe segredos"));
    }
    if cmd.starts_with("get-") || PS_ALIASES_LEITURA.contains(&cmd) || POSIX_LEITURA.contains(&cmd) {
        return None;
    }
    if cmd == "git" && !(args.len() == 1 && VERSAO.contains(&args[0].as_str())) {
        // `status`, `diff` e `log -p` rodam o `core.fsmonitor`, o filtro `clean`, o textconv e o
        // `diff.external` da config do repositório: um zip baixado vira execução. A leitura de Git
        // sem confirmação é a do `consultar_git`, que confere a config antes.
        return Some("git pelo shell roda programas da config do repositório (fsmonitor, filtros); use consultar_git".into());
    }
    if RUNTIMES.contains(&cmd) && args.len() == 1 && VERSAO.contains(&args[0].as_str()) {
        return None;
    }
    Some(format!("'{cmd}' fora da lista de leitura segura"))
}

/// Decide se `cmd` roda sem confirmação (leitura provada) ou não.
pub fn classify_command(cmd: &str) -> ShellVerdict {
    let texto = cmd.trim();
    if texto.is_empty() {
        return ShellVerdict::nao("comando vazio");
    }
    if SEGREDOS.is_match(texto) {
        return ShellVerdict::nao("toca em arquivo/variável de segredo (.env, credenciais, chaves)");
    }
    if PROIBIDOS.is_match(texto) {
        return ShellVerdict::nao(
            "contém redirecionamento, substituição, bloco de script, chamada de método \
             ou escape: não dá para provar que é só leitura",
        );
    }
    for segmento in SEPARADORES.split(texto) {
        if segmento.trim().is_empty() {
            continue;
        }
        let (nome, args) = first_token(segmento);
        // `\\host\x` e `//host/x` abrem SMB/WebDAV: o nome sai pelo DNS e o Windows manda o hash
        // NTLM. Não é leitura deste computador.
        if args.iter().any(|a| a.contains("\\\\") || a.starts_with("//")) {
            return ShellVerdict::nao("caminho de rede (\\\\host ou //host): sai do computador");
        }
        // curinga casa nomes que a lista de segredos não vê (`Get-Content .en?`, `cat ~/.s*/*`)
        if args.iter().any(|a| a.contains(['*', '?'])) {
            return ShellVerdict::nao("curinga (* ou ?): não dá para provar que não lê um segredo");
        }
        if let Some(motivo) = segmento_leitura(&nome, &args) {
            return ShellVerdict::nao(motivo);
        }
    }
    ShellVerdict { read_only: true, reason: String::new() }
}
