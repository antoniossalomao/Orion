//! PathGuard: onde as ferramentas podem escrever sem confirmação.
//!
//! REGRAS.md: código, persona e política imutáveis para as ferramentas. Escrever dentro de
//! `protected_roots` (a raiz do projeto) sempre pede confirmação, o que também cobre a
//! auto-modificação. Caminhos são resolvidos (symlinks e `..`) antes de comparar.
//!
//! F02.23: pastas do sistema (`system_roots`) pedem aprovação caso a caso também para ler,
//! nem a autorização persistente dispensa (`check_system`, `command_touches_system`).

use std::path::{Component, Path, PathBuf};

const EXT_SENSIVEIS: &[&str] = &[
    ".exe", ".dll", ".ps1", ".psm1", ".bat", ".cmd", ".msi", ".sys", ".reg", ".vbs", ".lnk",
    ".scr", ".app", ".command", ".plist", ".desktop",
    // F27.01: o Windows executa ao abrir (`.hta`, `.wsf`, `.cpl`...) ou busca um ícone na rede
    // (`.url`, `.scf`, `.library-ms`), vazando o hash NTLM
    ".hta", ".jse", ".wsf", ".wsh", ".vbe", ".pif", ".com", ".cpl", ".msc", ".url", ".scf",
    ".jar", ".library-ms", ".appref-ms", ".inf", ".application", ".settingcontent-ms",
];
const NOMES_SENSIVEIS: &[&str] = &[
    ".env", ".bashrc", ".zshrc", ".profile", ".bash_profile", "profile.ps1", "authorized_keys",
    "known_hosts", "credentials.json", "token.json",
    // do próprio Orion: o hash da senha e a lista de programas que o Orion sobe sozinho
    "auth.db", "auth.db-wal", "auth.db-shm", "mcp.json", ".mcp.json",
    // F27.01: quem pode usar as ferramentas sem cartão, o banco e o atualizador
    "tool-permissions.json", "orion.db", "update.json",
];
/// Arquivos que mudam o que o próprio Orion faz (programas que sobe, classes, permissões). A
/// autorização persistente não dispensa a confirmação de quem grava neles: é auto-modificação
/// (REGRAS.md: auto-modificação do código exige aprovação explícita).
pub const ARQUIVOS_DO_ORION: &[&str] = &[
    "auth.db", "auth.db-wal", "auth.db-shm", "mcp.json", ".mcp.json", "tool-permissions.json",
    "orion.db", "update.json",
];
// `.git` (config com fsmonitor e filtros, hooks) e `.vscode` (tarefa que roda ao abrir a pasta)
// viram execução depois (F27.01)
const COMPONENTES_SENSIVEIS: &[&str] =
    &[".ssh", ".aws", ".gnupg", "startup", "launchagents", "launchdaemons", ".git", ".vscode"];
// Leitura que vaza segredo para o modelo (REGRAS.md: ler segredo ou chave pede confirmação).
const NOMES_LEITURA_EXTRA: &[&str] = &[
    "id_rsa", "id_ed25519", "id_ecdsa", "id_dsa", ".netrc", ".npmrc", ".pgpass",
    ".git-credentials", ".pypirc", "secrets.json", "secret.json",
    // F27.01: login da CLI do Claude
    ".credentials.json",
];
/// Credenciais das CLIs que o próprio Orion usa, pelo fim do caminho (F27.01).
const SUFIXOS_LEITURA_SENSIVEL: &[&str] = &[".codex/auth.json", "gh/hosts.yml", "github cli/hosts.yml"];
const EXT_LEITURA_SENSIVEL: &[&str] =
    &[".pem", ".key", ".pfx", ".p12", ".kdbx", ".keystore", ".jks", ".ppk"];
const COMPONENTES_LEITURA_SENSIVEL: &[&str] =
    &[".ssh", ".aws", ".gnupg", ".kube", ".docker", "google_auth", "gcloud", ".azure"];
const MODELOS_DE_ENV: &[&str] = &[".example", ".sample", ".template"];

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn expanduser(p: &str) -> PathBuf {
    if p == "~" {
        return home();
    }
    if let Some(resto) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        return home().join(resto);
    }
    PathBuf::from(p)
}

/// `os.path.realpath`: absoluto, segue symlinks do prefixo que existe e resolve `..`,
/// mesmo quando o final do caminho ainda não existe.
pub fn realpath(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    realpath_saltos(&abs, 0)
}

fn realpath_saltos(p: &Path, saltos_iniciais: usize) -> PathBuf {
    let mut out = PathBuf::new();
    let comps: Vec<Component> = p.components().collect();
    for (i, c) in comps.iter().enumerate() {
        match c {
            Component::Prefix(_) | Component::RootDir => out.push(c.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => {
                out.push(n);
                if saltos_iniciais < 40 {
                    if let Ok(alvo) = std::fs::read_link(&out) {
                        out.pop();
                        let mut novo = if alvo.is_absolute() { alvo } else { out.join(alvo) };
                        for r in &comps[i + 1..] {
                            novo.push(r.as_os_str());
                        }
                        return realpath_saltos(&novo, saltos_iniciais + 1);
                    }
                }
            }
        }
    }
    out
}

/// `os.path.normcase(os.path.realpath(os.path.expanduser(p)))`.
///
/// No Windows o caminho passa ainda pelo sistema (nome 8.3, junção e maiúsculas, no maior trecho
/// que existe) e por [`windows_canonico`] (prefixo `\\?\`, ponto ou espaço no fim, fluxo `:ADS`).
pub fn norm(p: &str) -> String {
    let r = realpath(&expanduser(p));
    #[cfg(windows)]
    let r = longo(r);
    let s = r.to_string_lossy().into_owned();
    if cfg!(windows) {
        windows_canonico(&s)
    } else {
        s
    }
}

/// `canonicalize` no maior prefixo que existe, com o resto colado de volta: o Windows resolve nome
/// 8.3 (`PRIVAD~1`), junção e ponto no fim, que o `realpath` em texto não vê.
#[cfg(windows)]
fn longo(p: PathBuf) -> PathBuf {
    let mut base = p.clone();
    let mut resto: Vec<std::ffi::OsString> = vec![];
    loop {
        if let Ok(c) = std::fs::canonicalize(&base) {
            let mut out = c;
            for r in resto.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(n), Some(pai)) => {
                resto.push(n);
                base = pai.to_path_buf();
            }
            _ => return p,
        }
    }
}

/// Forma de comparação de um caminho do Windows, em minúsculas e com `\`: tira o prefixo literal
/// (`\\?\C:\x` e `\\.\C:\x` viram `c:\x`; `\\?\UNC\h\s` vira `\\h\s`), o ponto e o espaço do
/// fim de cada parte (o Windows os ignora ao abrir) e o fluxo alternativo (`a.env::$DATA` é o
/// próprio `a.env`). Sem isso, `check_blocked`, `check_read` e `check_system` comparavam texto que o
/// Windows abre como outro caminho (F27.01). Pura e testável em qualquer sistema.
pub fn windows_canonico(caminho: &str) -> String {
    let mut s = caminho.replace('/', "\\").to_lowercase();
    for (prefixo, troca) in [("\\\\?\\unc\\", "\\\\"), ("\\\\?\\", ""), ("\\\\.\\", ""), ("\\??\\", "")] {
        if let Some(resto) = s.strip_prefix(prefixo) {
            s = format!("{troca}{resto}");
            break;
        }
    }
    let unc = s.starts_with("\\\\");
    let corpo = if unc { &s[2..] } else { s.as_str() };
    let partes: Vec<String> = corpo
        .split('\\')
        .enumerate()
        .map(|(i, parte)| {
            // `c:` é a unidade, não um fluxo
            let drive = i == 0 && !unc && parte.len() == 2 && parte.ends_with(':');
            let sem_fluxo = if drive { parte } else { parte.split(':').next().unwrap_or("") };
            if sem_fluxo == "." || sem_fluxo == ".." {
                sem_fluxo.to_string()
            } else {
                sem_fluxo.trim_end_matches(['.', ' ']).to_string()
            }
        })
        .collect();
    let junto = partes.join("\\");
    if unc {
        format!("\\\\{junto}")
    } else {
        junto
    }
}

/// Caminho de rede ou de dispositivo (`\\host\share`, `//host`): a comparação com as pastas locais não
/// vale para ele, e abrir já manda o nome pelo DNS e o hash NTLM pelo SMB.
pub fn e_de_rede(caminho: &str) -> bool {
    let c = caminho.trim();
    if !(c.starts_with("\\\\") || c.starts_with("//")) {
        return false;
    }
    windows_canonico(c).starts_with("\\\\")
}

/// Caminho como ele de fato fica (`~`, `..` e links resolvidos), mantendo maiúsculas para mostrar.
pub fn resolved_display(p: &str) -> String {
    let s = realpath(&expanduser(p)).to_string_lossy().into_owned();
    if cfg!(windows) {
        s.replace('/', "\\")
    } else {
        s
    }
}

/// C2: o cartão de aprovação mostra onde a ação cai de verdade. Quando o caminho pedido difere do
/// resolvido (`sandbox\..\x.txt`, link, `~`), o motivo leva o caminho resolvido e a pasta de destino.
pub fn with_resolved(reason: String, requested: &str) -> String {
    if requested.trim().is_empty() {
        return reason;
    }
    let resolved = resolved_display(requested);
    let same = if cfg!(windows) { resolved.eq_ignore_ascii_case(requested) } else { resolved == requested };
    if same {
        return reason;
    }
    let folder = Path::new(&resolved).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    // o motivo vai para o cartão, que é Markdown: o caminho entra como código, literal (sem `_` virar itálico)
    format!("{reason}. Caminho resolvido: {} (pasta: {})", code_span(&resolved), code_span(&folder))
}

/// Trecho de código Markdown que mostra `s` literalmente, com cerca maior que qualquer sequência de crases dentro.
fn code_span(s: &str) -> String {
    let longest = s.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{s}{pad}{fence}")
}

fn sep() -> char {
    std::path::MAIN_SEPARATOR
}

fn dentro(caminho: &str, raiz: &str) -> bool {
    if raiz.is_empty() {
        return false;
    }
    let raiz = format!("{}{}", raiz.trim_end_matches(['\\', '/']), sep());
    format!("{caminho}{}", sep()).starts_with(&raiz)
}

fn basename(p: &str) -> String {
    p.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase()
}

fn ext(nome: &str) -> String {
    // os.path.splitext: ponto inicial não conta como extensão (".env" não tem extensão)
    let nome = nome.trim_start_matches('.');
    match nome.rfind('.') {
        Some(i) => nome[i..].to_lowercase(),
        None => String::new(),
    }
}

fn partes(p: &str) -> Vec<String> {
    p.replace('\\', "/").split('/').filter(|x| !x.is_empty()).map(str::to_lowercase).collect()
}

pub fn system_roots() -> Vec<String> {
    if cfg!(windows) {
        let v = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
        vec![
            norm(&v("SystemRoot", r"C:\Windows")),
            norm(&v("ProgramFiles", r"C:\Program Files")),
            norm(&v("ProgramFiles(x86)", r"C:\Program Files (x86)")),
            norm(&v("ProgramData", r"C:\ProgramData")),
        ]
    } else {
        // `/proc` e `/sys` expõem o ambiente dos processos (variáveis com chaves) e o kernel
        ["/bin", "/sbin", "/usr", "/etc", "/System", "/Library", "/private/etc", "/boot", "/lib", "/proc", "/sys"]
            .iter()
            .map(|p| norm(p))
            .collect()
    }
}

/// Pastas de trabalho padrão do sistema: Documentos, Downloads e Área de trabalho. A pasta dos projetos
/// (F10.23) entra por cima delas em [`trusted_roots`], porque vem da configuração.
pub fn default_safe_roots() -> Vec<PathBuf> {
    let h = home();
    ["Documents", "Downloads", "Desktop"].iter().map(|d| h.join(d)).collect()
}

/// F10.23: pastas confiáveis (o Orion grava nelas sem pedir confirmação) = padrões do sistema, a pasta dos
/// projetos e as que você adicionou nas Configurações, sem repetição.
pub fn trusted_roots(projects: &[PathBuf], extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    let mut vistos: Vec<String> = vec![];
    for p in default_safe_roots().into_iter().chain(projects.iter().cloned()).chain(extra.iter().cloned()) {
        let chave = norm(&p.to_string_lossy());
        if p.as_os_str().is_empty() || vistos.contains(&chave) {
            continue;
        }
        vistos.push(chave);
        out.push(p);
    }
    out
}

/// Variáveis que apontam para pastas do sistema no Windows (cmd e PowerShell), já em minúsculas.
const VARIAVEIS_DE_SISTEMA: &[&str] = &[
    "%systemroot%", "%windir%", "%programfiles%", "%programfiles(x86)%", "%programdata%", "%systemdrive%\\windows",
    "$env:systemroot", "$env:windir", "$env:programfiles", "${env:programfiles(x86)}", "$env:programdata",
];

/// `raiz` aparece em `texto` como caminho inteiro: começa no início, depois de espaço, aspas ou separador
/// do shell, e termina no fim, numa barra ou num separador. Assim `/usr` não casa com `~/meu/usr2` nem
/// `/bin` com `projeto/bin`.
fn cita_caminho(texto: &str, raiz: &str) -> bool {
    if raiz.is_empty() {
        return false;
    }
    let mut inicio = 0;
    while let Some(i) = texto[inicio..].find(raiz) {
        let pos = inicio + i;
        let fim = pos + raiz.len();
        let antes = texto[..pos].chars().next_back();
        let depois = texto[fim..].chars().next();
        let borda_antes = antes.is_none_or(|c| c.is_whitespace() || "\"'=:(;|&<>`,".contains(c));
        let borda_depois = depois.is_none_or(|c| c == '/' || c.is_whitespace() || "\"';|&)<>`,".contains(c));
        if borda_antes && borda_depois {
            return true;
        }
        inicio = fim;
    }
    false
}

#[derive(Debug, Clone)]
pub struct PathGuard {
    pub protected_roots: Vec<PathBuf>,
    pub safe_roots: Vec<PathBuf>,
    pub system_roots: Vec<String>,
    /// Pastas que você bloqueou (F02.23): nem ler nem escrever, com ou sem autorização persistente.
    pub blocked_roots: Vec<PathBuf>,
}

impl Default for PathGuard {
    fn default() -> Self {
        PathGuard { protected_roots: vec![], safe_roots: default_safe_roots(), system_roots: system_roots(), blocked_roots: vec![] }
    }
}

impl PathGuard {
    pub fn new(protected_roots: Vec<PathBuf>) -> Self {
        PathGuard { protected_roots, ..Default::default() }
    }

    /// `Some(motivo)` se o caminho está numa pasta bloqueada por você: a ação é negada, não confirmada.
    /// O caminho é resolvido antes (symlink e `..` não furam o bloqueio).
    pub fn check_blocked(&self, path: &str) -> Option<String> {
        if self.blocked_roots.is_empty() || path.trim().is_empty() {
            return None;
        }
        // `\\localhost\c$\...` aponta para uma pasta local sem casar com o texto dela
        if cfg!(windows) && e_de_rede(path) {
            return Some("caminho de rede: com pastas bloqueadas, o Orion não abre caminho que não consegue conferir".to_string());
        }
        let alvo = norm(path);
        self.blocked_roots
            .iter()
            .any(|raiz| dentro(&alvo, &norm(&raiz.to_string_lossy())))
            .then(|| "pasta bloqueada nas Configurações: nada dela é lido nem escrito pelo Orion".to_string())
    }

    /// Alguma pasta bloqueada está **dentro** de `path` (reorganizar a pasta de cima mexeria nela).
    pub fn blocked_inside(&self, path: &str) -> Option<String> {
        if self.blocked_roots.is_empty() || path.trim().is_empty() {
            return None;
        }
        let alvo = norm(path);
        self.blocked_roots
            .iter()
            .any(|raiz| dentro(&norm(&raiz.to_string_lossy()), &alvo))
            .then(|| "há uma pasta bloqueada dentro desta: reorganizar mexeria nela".to_string())
    }

    /// Comando de shell que cita uma pasta bloqueada (com `/` ou `\`, maiúsculas ou minúsculas, ou como
    /// `~/...`). É uma checagem de texto: não pega `cd` seguido de caminho relativo nem variáveis, por isso,
    /// com pastas bloqueadas, o motor também tira a execução automática de comandos de shell.
    pub fn command_touches_blocked(&self, cmd: &str) -> Option<String> {
        if self.blocked_roots.is_empty() {
            return None;
        }
        let texto = cmd.replace('\\', "/").to_lowercase();
        let h = norm(&home().to_string_lossy()).replace('\\', "/").to_lowercase();
        let citada = self.blocked_roots.iter().any(|raiz| {
            let r = norm(&raiz.to_string_lossy()).replace('\\', "/").to_lowercase();
            if r.is_empty() {
                return false;
            }
            let til = r.strip_prefix(&format!("{h}/")).map(|rel| format!("~/{rel}"));
            texto.contains(&r) || til.is_some_and(|t| texto.contains(&t))
        });
        citada.then(|| "o comando cita uma pasta bloqueada nas Configurações".to_string())
    }

    /// F02.23: `Some(motivo)` se o caminho cai numa pasta do sistema. Ler ou gravar ali pede aprovação a
    /// cada vez, mesmo com a autorização persistente ligada (o motor não deixa a concessão dispensar).
    pub fn check_system(&self, path: &str) -> Option<String> {
        if path.trim().is_empty() {
            return None;
        }
        let alvo = norm(path);
        self.system_roots
            .iter()
            .any(|r| dentro(&alvo, r))
            .then(|| "pasta do sistema: cada leitura ou gravação aqui pede sua aprovação".to_string())
    }

    /// F02.23: comando de shell que cita uma pasta do sistema (caminho inteiro, `/` ou `\`, maiúsculas ou
    /// minúsculas, ou as variáveis do Windows que apontam para elas). Checagem de texto, como a das pastas
    /// bloqueadas: não pega `cd` seguido de caminho relativo; serve para pedir aprovação, não para negar.
    pub fn command_touches_system(&self, cmd: &str) -> Option<String> {
        if cmd.trim().is_empty() {
            return None;
        }
        let texto = cmd.replace('\\', "/").to_lowercase();
        let variavel = VARIAVEIS_DE_SISTEMA.iter().any(|v| texto.contains(&v.replace('\\', "/")));
        let citada = variavel
            || self.system_roots.iter().any(|r| {
                let r = r.replace('\\', "/").to_lowercase();
                cita_caminho(&texto, r.trim_end_matches('/'))
            });
        citada.then(|| "o comando cita uma pasta do sistema: cada execução assim pede sua aprovação".to_string())
    }

    /// `None` se pode escrever sem confirmação; senão o motivo da confirmação.
    pub fn check_write(&self, path: &str) -> Option<String> {
        if path.trim().is_empty() {
            return Some("caminho vazio".into());
        }
        let alvo = norm(path);
        for raiz in &self.protected_roots {
            if dentro(&alvo, &norm(&raiz.to_string_lossy())) {
                return Some(
                    "escrita dentro do código/persona/política do Orion \
                     (núcleo imutável; auto-modificação exige aprovação)"
                        .into(),
                );
            }
        }
        if self.system_roots.iter().any(|r| dentro(&alvo, r)) {
            return Some("escrita em diretório de sistema".into());
        }
        let nome = basename(&alvo);
        let e = ext(&nome);
        if EXT_SENSIVEIS.contains(&e.as_str()) {
            return Some(format!("extensão sensível ({e})"));
        }
        let ps = partes(&alvo);
        if NOMES_SENSIVEIS.contains(&nome.as_str())
            || ps.iter().any(|p| COMPONENTES_SENSIVEIS.contains(&p.as_str()))
        {
            return Some("arquivo/pasta de segredo, configuração de shell ou autostart".into());
        }
        if !self.safe_roots.iter().any(|r| dentro(&alvo, &norm(&r.to_string_lossy()))) {
            return Some("fora das pastas confiáveis (Documentos, Downloads, Área de trabalho, projetos e as que você adicionou)".into());
        }
        None
    }

    /// `None` se pode ler sem confirmação; senão o motivo (arquivo ou pasta de segredo).
    ///
    /// O caminho é resolvido antes (symlink para `.env` continua sendo `.env`).
    pub fn check_read(&self, path: &str) -> Option<String> {
        if path.trim().is_empty() {
            return Some("caminho vazio".into());
        }
        if e_de_rede(path) {
            return Some("caminho de rede: abrir manda o nome e o hash NTLM para fora do computador".into());
        }
        let alvo = norm(path);
        let nome = basename(&alvo);
        let ps = partes(&alvo);
        let fim = ps.join("/");
        let env = nome == ".env"
            || (nome.starts_with(".env.") && !MODELOS_DE_ENV.iter().any(|m| nome.ends_with(m)));
        let e = ext(&nome);
        if env
            || NOMES_SENSIVEIS.contains(&nome.as_str())
            || NOMES_LEITURA_EXTRA.contains(&nome.as_str())
            || EXT_LEITURA_SENSIVEL.contains(&e.as_str())
            || ps.iter().any(|p| COMPONENTES_LEITURA_SENSIVEL.contains(&p.as_str()))
            || SUFIXOS_LEITURA_SENSIVEL.iter().any(|f| fim.ends_with(f))
        {
            return Some("arquivo/pasta de segredo ou chave: ler expõe o conteúdo ao modelo".into());
        }
        None
    }

    /// Reorganizar mexe em tudo dentro da pasta: raízes e sistema pedem confirmação.
    pub fn check_organize(&self, path: &str) -> Option<String> {
        if path.trim().is_empty() {
            return Some("caminho vazio".into());
        }
        let alvo = norm(path);
        if Path::new(&alvo).parent().is_none() {
            return Some("alvo é a raiz de um drive/sistema de arquivos".into());
        }
        let h = home();
        if alvo == norm(&h.to_string_lossy())
            || h.parent().is_some_and(|p| alvo == norm(&p.to_string_lossy()))
        {
            return Some("alvo é a pasta pessoal inteira".into());
        }
        if self.system_roots.iter().any(|r| dentro(&alvo, r)) {
            return Some("alvo é um diretório crítico do sistema".into());
        }
        if self.protected_roots.iter().any(|r| dentro(&alvo, &norm(&r.to_string_lossy()))) {
            return Some("alvo é o código do Orion".into());
        }
        None
    }
}
