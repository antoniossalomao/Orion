//! F11.06: revisão antes do commit. Lê o que vai entrar no commit e aponta segredo, código
//! inseguro e deslizes de boas práticas. Roda neste computador, sem rede e sem modelo: o diff não
//! sai daqui por causa da revisão.
//!
//! O relatório nunca repete um segredo: o achado diz o tipo, o arquivo e a linha, e o trecho de uma
//! linha suspeita fica de fora (REGRAS.md: nada de segredo em log).
//! O Git roda como em `development.rs`: sem hooks, sem fsmonitor, sem pager, sem diff externo nem
//! textconv e sem a configuração global.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Bytes de diff lidos; acima disso só os nomes dos arquivos são revisados.
pub const LIMITE_DIFF: usize = 4 * 1024 * 1024;
/// Achados no relatório (cada um já agrupa as ocorrências de uma regra num arquivo).
const LIMITE_ACHADOS: usize = 200;
/// Arquivos novos (fora do `.gitignore`) lidos quando o comando roda `git add` antes do commit.
const LIMITE_NOVOS: usize = 200;
const LIMITE_ARQUIVO_NOVO: u64 = 1_000_000;
const ARQUIVO_GRANDE: u64 = 5 * 1024 * 1024;
const PRAZO_GIT: Duration = Duration::from_secs(15);
/// Árvore vazia do Git: base do diff num repositório ainda sem commit.
const ARVORE_VAZIA: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severidade {
    Aviso,
    Alto,
    Critico,
}

impl Severidade {
    pub fn as_str(self) -> &'static str {
        match self {
            Severidade::Aviso => "aviso",
            Severidade::Alto => "alto",
            Severidade::Critico => "critico",
        }
    }
}

/// O que o commit vai levar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Escopo {
    /// Só o que está preparado (`git commit`).
    Preparado,
    /// Todo arquivo rastreado (`git commit -a` ou `git commit <caminhos>`).
    Rastreado,
    /// Rastreados e arquivos novos fora do `.gitignore` (`git add` antes do commit no mesmo comando).
    ComNovos,
}

impl Escopo {
    pub fn as_str(self) -> &'static str {
        match self {
            Escopo::Preparado => "preparado",
            Escopo::Rastreado => "rastreado",
            Escopo::ComNovos => "com_novos",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Achado {
    pub severidade: Severidade,
    pub categoria: &'static str,
    pub regra: &'static str,
    pub arquivo: String,
    pub linha: Option<u64>,
    pub mensagem: String,
    /// Linha do código, cortada. Nunca existe em achado de segredo.
    pub trecho: Option<String>,
    pub ocorrencias: usize,
}

impl Achado {
    pub fn lugar(&self) -> String {
        match self.linha {
            Some(l) => format!("{}:{l}", self.arquivo),
            None => self.arquivo.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Relatorio {
    pub raiz: PathBuf,
    pub escopo: Escopo,
    pub arquivos: usize,
    pub linhas_adicionadas: usize,
    pub achados: Vec<Achado>,
    pub notas: Vec<String>,
}

impl Relatorio {
    pub fn contar(&self, s: Severidade) -> usize {
        self.achados.iter().filter(|a| a.severidade == s).count()
    }

    /// `confirmar` (há achado crítico), `atencao` (há achado alto), `ok` ou `vazio` (nada a commitar).
    pub fn veredito(&self) -> &'static str {
        if self.arquivos == 0 && self.achados.is_empty() {
            "vazio"
        } else if self.contar(Severidade::Critico) > 0 {
            "confirmar"
        } else if self.contar(Severidade::Alto) > 0 {
            "atencao"
        } else {
            "ok"
        }
    }

    /// Uma linha para o cartão: contagem e o achado mais grave.
    pub fn resumo(&self) -> String {
        if self.veredito() == "vazio" {
            return "Nada preparado para o commit.".into();
        }
        let (c, a, v) = (self.contar(Severidade::Critico), self.contar(Severidade::Alto), self.contar(Severidade::Aviso));
        if c + a + v == 0 {
            return format!("Nenhum problema em {} arquivo(s).", self.arquivos);
        }
        let mut partes = vec![];
        if c > 0 {
            partes.push(format!("{c} crítico{}", if c > 1 { "s" } else { "" }));
        }
        if a > 0 {
            partes.push(format!("{a} alto{}", if a > 1 { "s" } else { "" }));
        }
        if v > 0 {
            partes.push(format!("{v} aviso{}", if v > 1 { "s" } else { "" }));
        }
        let contagem = match partes.len() {
            1 => partes[0].clone(),
            n => format!("{} e {}", partes[..n - 1].join(", "), partes[n - 1]),
        };
        match self.achados.first() {
            Some(p) => format!("{contagem}. O mais grave: {} ({}).", p.mensagem, p.lugar()),
            None => contagem,
        }
    }

    /// Relatório estruturado. `com_trechos` só onde o leitor pode ver o código (a consulta Git, que já
    /// é conteúdo externo); o cartão de aprovação e o resultado do commit levam só lugar e mensagem.
    pub fn json(&self, com_trechos: bool) -> Value {
        let achados: Vec<Value> = self
            .achados
            .iter()
            .map(|a| {
                let mut v = json!({
                    "severidade": a.severidade.as_str(), "categoria": a.categoria, "regra": a.regra,
                    "arquivo": a.arquivo, "linha": a.linha, "mensagem": a.mensagem, "ocorrencias": a.ocorrencias,
                });
                if com_trechos {
                    if let Some(t) = &a.trecho {
                        v["trecho"] = json!(t);
                    }
                }
                v
            })
            .collect();
        json!({
            "veredito": self.veredito(),
            "resumo": self.resumo(),
            "escopo": self.escopo.as_str(),
            "arquivos": self.arquivos,
            "linhas_adicionadas": self.linhas_adicionadas,
            "contagem": {"critico": self.contar(Severidade::Critico), "alto": self.contar(Severidade::Alto), "aviso": self.contar(Severidade::Aviso)},
            "achados": achados,
            "notas": self.notas,
        })
    }

    /// Texto em Markdown para o modelo mostrar ao Antônio.
    pub fn markdown(&self) -> String {
        let mut s = format!("**Revisão antes do commit** · {}\n", self.resumo());
        for (sev, titulo) in [(Severidade::Critico, "Crítico"), (Severidade::Alto, "Alto"), (Severidade::Aviso, "Aviso")] {
            let itens: Vec<&Achado> = self.achados.iter().filter(|a| a.severidade == sev).collect();
            if itens.is_empty() {
                continue;
            }
            s.push_str(&format!("\n{titulo}\n"));
            for a in itens {
                let vezes = if a.ocorrencias > 1 { format!(" ({} ocorrências)", a.ocorrencias) } else { String::new() };
                s.push_str(&format!("- `{}`: {}{vezes}\n", a.lugar(), a.mensagem));
            }
        }
        for n in &self.notas {
            s.push_str(&format!("\n_{n}_\n"));
        }
        s
    }
}

// ── regras ──────────────────────────────────────────────────────────────

struct Regra {
    id: &'static str,
    sev: Severidade,
    categoria: &'static str,
    /// Linha que casa pode conter segredo: o trecho nunca vai ao relatório.
    segredo: bool,
    /// Extensões em que a regra vale (minúsculas, sem ponto); vazio = todas.
    extensoes: &'static [&'static str],
    /// Regra de código de produção: não vale em teste, exemplo nem benchmark.
    so_producao: bool,
    re: Regex,
    /// Condição extra sobre a linha (descarta exemplo, `localhost` etc.).
    filtro: Option<fn(&str) -> bool>,
    msg: &'static str,
}

const RS: &[&str] = &["rs"];
const JS: &[&str] = &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "html", "htm"];
const PY: &[&str] = &["py"];
const CODIGO: &[&str] = &["rs", "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "go", "java", "kt", "cs", "c", "cc", "cpp", "h", "hpp", "rb", "php", "swift", "ps1", "sh", "bash", "lua", "dart"];

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex fixa da revisão")
}

/// Valor de exemplo (`${VAR}`, `<sua-chave>`, `changeme`): não é segredo de verdade.
fn parece_exemplo(linha: &str) -> bool {
    static EXEMPLO: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)(\$\{|\{\{|<[a-z_ -]+>|example|exemplo|changeme|change_me|placeholder|your[_-]|sua[_-]|seu[_-]|xxxx|\*\*\*|dummy|fake|redacted|process\.env|os\.environ|env::var|getenv)")
    });
    EXEMPLO.is_match(linha)
}

fn nao_exemplo(linha: &str) -> bool {
    !parece_exemplo(linha)
}

fn http_externo(linha: &str) -> bool {
    static LOCAL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)http://(localhost|127\.|0\.0\.0\.0|\[::1\]|10\.|192\.168\.|[a-z0-9.-]*\.local\b|[a-z0-9.-]*example\.|schemas\.|www\.w3\.org|xmlns)"));
    static TODOS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)http://[^\s'\x22)]+"));
    TODOS.find_iter(linha).any(|m| !LOCAL.is_match(m.as_str()))
}

fn yaml_inseguro(linha: &str) -> bool {
    !linha.contains("SafeLoader") && !linha.contains("safe_load")
}

static REGRAS: LazyLock<Vec<Regra>> = LazyLock::new(|| {
    let r = |id, sev, categoria, segredo, extensoes, so_producao, p: &str, filtro, msg| Regra { id, sev, categoria, segredo, extensoes, so_producao, re: re(p), filtro, msg };
    use Severidade::*;
    vec![
        // segredos: o commit leva o valor para sempre no histórico
        r("chave_privada", Critico, "seguranca", true, &[], false, r"-----BEGIN ([A-Z]+ )*PRIVATE KEY( BLOCK)?-----", None, "chave privada no código"),
        r("chave_aws", Critico, "seguranca", true, &[], false, r"\b(AKIA|ASIA)[0-9A-Z]{16}\b", None, "possível chave de acesso da AWS"),
        r("token_github", Critico, "seguranca", true, &[], false, r"\b(gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{60,})\b", None, "possível token do GitHub"),
        r("chave_anthropic", Critico, "seguranca", true, &[], false, r"\bsk-ant-[A-Za-z0-9_-]{20,}", None, "possível chave da API da Anthropic"),
        r("chave_openai", Critico, "seguranca", true, &[], false, r"\bsk-(proj-)?[A-Za-z0-9]{8}[A-Za-z0-9_-]{24,}", Some(nao_exemplo), "possível chave da API da OpenAI"),
        r("chave_google", Critico, "seguranca", true, &[], false, r"\bAIza[0-9A-Za-z_-]{35}\b", None, "possível chave de API do Google"),
        r("token_slack", Critico, "seguranca", true, &[], false, r"\bxox[abposr]-[A-Za-z0-9-]{10,}", None, "possível token do Slack"),
        r("chave_stripe", Critico, "seguranca", true, &[], false, r"\b(sk|rk)_live_[A-Za-z0-9]{20,}", None, "possível chave de produção do Stripe"),
        r("token_telegram", Critico, "seguranca", true, &[], false, r"\b[0-9]{8,10}:AA[A-Za-z0-9_-]{33}\b", None, "possível token de bot do Telegram"),
        r("jwt", Critico, "seguranca", true, &[], false, r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}", None, "token JWT no código"),
        r("url_com_senha", Critico, "seguranca", true, &[], false, r"\b[a-zA-Z][a-zA-Z0-9+.-]*://[^/\s:@'\x22]+:[^/\s@'\x22]{3,}@", Some(nao_exemplo), "endereço com usuário e senha embutidos"),
        r(
            "segredo_atribuido",
            Alto,
            "seguranca",
            true,
            &[],
            false,
            r#"(?i)\b(password|passwd|pwd|senha|secret|segredo|token|api[_-]?key|access[_-]?key|private[_-]?key|client[_-]?secret)\w*\s*[:=]+\s*["'][^"'\s]{8,}["']"#,
            Some(nao_exemplo),
            "senha ou chave escrita direto no código; leia de variável de ambiente ou do cofre",
        ),
        // código inseguro
        r("tls_desligado", Alto, "seguranca", false, &[], false, r"(danger_accept_invalid_(certs|hostnames)\(\s*true|verify\s*=\s*False|rejectUnauthorized\s*:\s*false|NODE_TLS_REJECT_UNAUTHORIZED\s*=\s*['\x22]?0|InsecureSkipVerify\s*:\s*true|ServerCertificateValidationCallback)", None, "verificação de certificado TLS desligada"),
        r("sql_montado", Alto, "seguranca", false, &[], false, r#"(?i)(format!\(\s*"|f"|f'|`|\$")[^"'`]*\b(select\s.+\sfrom|insert\s+into|update\s+\w+\s+set|delete\s+from)\b[^"'`]*(\{|\$\{)"#, None, "SQL montado com texto interpolado; use parâmetros (?) para evitar injeção"),
        r("shell_python", Alto, "seguranca", false, PY, false, r"(subprocess\.(run|call|Popen|check_output|check_call)\(.*shell\s*=\s*True|\bos\.(system|popen)\()", None, "comando passado ao shell; prefira lista de argumentos sem shell=True"),
        r("shell_js", Alto, "seguranca", false, JS, false, r"\bexec(Sync)?\(\s*`[^`]*\$\{", None, "comando de shell montado com texto interpolado"),
        r("eval", Alto, "seguranca", false, &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "html", "htm", "py"], false, r"(\beval\(|\bnew Function\(|\bexec\(\s*compile\()", None, "eval executa texto como código"),
        r("html_inseguro", Alto, "seguranca", false, &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "html", "htm", "rs"], false, r"(\.innerHTML\s*=|\.outerHTML\s*=|dangerouslySetInnerHTML|dangerous_inner_html|document\.write\(|v-html=)", None, "HTML inserido sem escapar; risco de XSS se o texto vier de fora"),
        r("desserializacao", Alto, "seguranca", false, PY, false, r"\b(pickle\.loads?|marshal\.loads?|yaml\.load)\(", Some(yaml_inseguro), "desserialização que executa código se o dado vier de fora"),
        r("permissao_777", Alto, "seguranca", false, &[], false, r"(chmod\s+(-R\s+)?0?777\b|0o777\b)", None, "permissão 777 deixa qualquer usuário alterar o arquivo"),
        r("http_sem_tls", Aviso, "seguranca", false, CODIGO, true, r"(?i)http://", Some(http_externo), "endereço http:// sem TLS"),
        r("shell_rust", Aviso, "seguranca", false, RS, true, r#"Command::new\(\s*"(sh|bash|cmd|cmd\.exe|powershell|pwsh)"\s*\)"#, None, "comando passa pelo shell; se o texto vier de fora, vira injeção. Prefira argv fixo"),
        // boas práticas
        r("conflito", Alto, "qualidade", false, &[], false, r"^(<<<<<<<|>>>>>>>)( |$)", None, "marcador de conflito do merge esquecido"),
        r("inacabado", Alto, "qualidade", false, RS, true, r"\b(todo|unimplemented)!\(", None, "código inacabado (todo!/unimplemented!) quebra em execução"),
        r("panic", Aviso, "qualidade", false, RS, true, r"\bpanic!\(", None, "panic! derruba o processo; devolva um erro"),
        r("unwrap", Aviso, "qualidade", false, RS, true, r"\.(unwrap|expect)\(", None, "unwrap/expect derruba o processo se falhar; trate o erro"),
        r("dbg", Aviso, "qualidade", false, RS, false, r"\bdbg!\(", None, "dbg! de depuração esquecido"),
        r("allow", Aviso, "qualidade", false, RS, false, r"#!?\[allow\(", None, "aviso do compilador silenciado com #[allow]"),
        r("console_log", Aviso, "qualidade", false, JS, true, r"\bconsole\.(log|debug)\(", None, "console.log de depuração esquecido"),
        r("debugger", Aviso, "qualidade", false, JS, false, r"^\s*debugger\s*;?\s*$", None, "debugger esquecido"),
        r("pendencia", Aviso, "qualidade", false, &[], false, r"\b(TODO|FIXME|XXX|HACK)\b", None, "comentário de pendência (TODO/FIXME)"),
    ]
});

/// Unsafe novo sem o comentário `SAFETY:` por perto (o padrão do Orion explica cada unsafe).
static UNSAFE: LazyLock<Regex> = LazyLock::new(|| re(r"\bunsafe\s*(\{|fn\b|impl\b)"));

fn extensao(arquivo: &str) -> String {
    Path::new(arquivo).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn nome(arquivo: &str) -> String {
    Path::new(arquivo).file_name().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Teste, exemplo, benchmark ou script de build: `unwrap`, `println!` e afins são normais ali.
fn fora_de_producao(arquivo: &str) -> bool {
    let a = format!("/{}", arquivo.replace('\\', "/").to_lowercase());
    ["/tests/", "/test/", "/benches/", "/examples/", "/spikes/", "/__tests__/", "/fixtures/"].iter().any(|p| a.contains(p))
        || a.ends_with("_test.rs")
        || a.ends_with("/tests.rs")
        || a.ends_with("/build.rs")
        || a.ends_with(".test.ts")
        || a.ends_with(".test.js")
        || a.ends_with(".spec.ts")
        || a.ends_with(".spec.js")
        || nome(arquivo).starts_with("test_")
}

/// Arquivo que nunca deveria entrar num commit (pelo nome).
fn arquivo_sensivel(arquivo: &str) -> Option<(Severidade, &'static str, &'static str)> {
    let n = nome(arquivo);
    let e = extensao(arquivo);
    let exemplo = ["example", "exemplo", "sample", "template", "dist", "modelo"].iter().any(|x| n.contains(x));
    if (n == ".env" || n.starts_with(".env.")) && !exemplo {
        return Some((Severidade::Critico, "arquivo_env", "arquivo .env com variáveis do ambiente (costuma ter chaves)"));
    }
    if ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"].contains(&n.as_str()) {
        return Some((Severidade::Critico, "chave_ssh", "chave SSH privada"));
    }
    if ["pem", "key", "p12", "pfx", "jks", "keystore", "ppk"].contains(&e.as_str()) && !exemplo {
        return Some((Severidade::Critico, "arquivo_chave", "arquivo de chave ou certificado com chave privada"));
    }
    if [".netrc", "_netrc", ".git-credentials", ".pgpass"].contains(&n.as_str()) {
        return Some((Severidade::Critico, "credenciais", "arquivo de credenciais"));
    }
    if n.starts_with("orion.db") {
        return Some((Severidade::Critico, "banco_orion", "banco do Orion (orion.db) com dados pessoais"));
    }
    if (n == "credentials.json" || n.starts_with("client_secret") || n.starts_with("service-account") || n == "token.json") && !exemplo {
        return Some((Severidade::Critico, "credenciais", "arquivo de credenciais OAuth ou de conta de serviço"));
    }
    if [".npmrc", ".pypirc"].contains(&n.as_str()) {
        return Some((Severidade::Alto, "config_registro", "configuração de registro de pacotes pode ter token"));
    }
    if ["db", "sqlite", "sqlite3"].contains(&e.as_str()) {
        return Some((Severidade::Alto, "banco_local", "banco de dados local no commit"));
    }
    None
}

fn binario_compilado(arquivo: &str) -> bool {
    ["exe", "dll", "so", "dylib", "pdb", "o", "obj", "a", "lib", "class", "jar", "zip", "7z", "rar", "tar", "gz", "tgz", "msi"].contains(&extensao(arquivo).as_str())
}

fn cortar_trecho(linha: &str) -> String {
    let t = linha.trim();
    if t.chars().count() > 160 {
        t.chars().take(160).collect::<String>() + "…"
    } else {
        t.to_string()
    }
}

/// Junta as ocorrências de uma regra num arquivo: o relatório mostra a primeira e conta as outras.
#[derive(Default)]
struct Coletor {
    por_chave: BTreeMap<(String, &'static str), Achado>,
    ordem: Vec<(String, &'static str)>,
}

impl Coletor {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, sev: Severidade, categoria: &'static str, regra: &'static str, arquivo: &str, linha: Option<u64>, mensagem: &str, trecho: Option<String>) {
        let chave = (arquivo.to_string(), regra);
        if let Some(a) = self.por_chave.get_mut(&chave) {
            a.ocorrencias += 1;
            return;
        }
        self.ordem.push(chave.clone());
        self.por_chave.insert(
            chave,
            Achado { severidade: sev, categoria, regra, arquivo: arquivo.to_string(), linha, mensagem: mensagem.to_string(), trecho, ocorrencias: 1 },
        );
    }

    fn fim(mut self) -> Vec<Achado> {
        let mut v: Vec<Achado> = self.ordem.iter().filter_map(|k| self.por_chave.remove(k)).collect();
        // estável: dentro da mesma severidade fica a ordem do diff
        v.sort_by_key(|a| std::cmp::Reverse(a.severidade));
        v.truncate(LIMITE_ACHADOS);
        v
    }
}

/// Analisa uma linha adicionada. `recentes` são as linhas adicionadas logo antes no mesmo arquivo.
fn analisar_linha(c: &mut Coletor, arquivo: &str, numero: u64, linha: &str, recentes: &[String], em_teste: bool) {
    let ext = extensao(arquivo);
    let producao = !em_teste && !fora_de_producao(arquivo);
    let mut segredo_na_linha = false;
    for r in REGRAS.iter() {
        if !r.extensoes.is_empty() && !r.extensoes.contains(&ext.as_str()) {
            continue;
        }
        if r.so_producao && !producao {
            continue;
        }
        if !r.re.is_match(linha) || r.filtro.is_some_and(|f| !f(linha)) {
            continue;
        }
        segredo_na_linha |= r.segredo;
        let trecho = (!r.segredo).then(|| cortar_trecho(linha));
        c.add(r.sev, r.categoria, r.id, arquivo, Some(numero), r.msg, trecho);
    }
    if ext == "rs" && UNSAFE.is_match(linha) && !linha.contains("SAFETY") && !recentes.iter().any(|l| l.contains("SAFETY")) {
        c.add(Severidade::Alto, "seguranca", "unsafe_sem_safety", arquivo, Some(numero), "unsafe novo sem comentário SAFETY explicando por que é seguro", Some(cortar_trecho(linha)));
    }
    // um trecho já guardado de outra regra nesta linha não pode levar o segredo junto
    if segredo_na_linha {
        for a in c.por_chave.values_mut() {
            if a.arquivo == arquivo && a.linha == Some(numero) {
                a.trecho = None;
            }
        }
    }
}

/// Estado da análise de um arquivo do diff.
struct ArquivoAtual {
    nome: String,
    linha: u64,
    recentes: Vec<String>,
    em_teste: bool,
}

/// Lê um diff unificado (`-U0`) e analisa só as linhas adicionadas. Devolve as linhas adicionadas.
fn analisar_diff(c: &mut Coletor, diff: &str) -> usize {
    static HUNK: LazyLock<Regex> = LazyLock::new(|| re(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@"));
    let mut atual: Option<ArquivoAtual> = None;
    let mut no_hunk = false;
    let mut adicionadas = 0;
    for linha in diff.split('\n') {
        let linha = linha.strip_suffix('\r').unwrap_or(linha);
        if linha.starts_with("diff --git ") {
            atual = None;
            no_hunk = false;
            continue;
        }
        if !no_hunk {
            if let Some(p) = linha.strip_prefix("+++ ") {
                let p = desaspar(p);
                atual = p.strip_prefix("b/").map(|n| ArquivoAtual { nome: n.to_string(), linha: 0, recentes: vec![], em_teste: false });
                continue;
            }
        }
        if let Some(m) = HUNK.captures(linha) {
            no_hunk = true;
            if let Some(a) = atual.as_mut() {
                a.linha = m[1].parse().unwrap_or(1);
                a.recentes.clear();
            }
            continue;
        }
        if !no_hunk {
            continue;
        }
        let Some(a) = atual.as_mut() else { continue };
        if let Some(conteudo) = linha.strip_prefix('+') {
            adicionadas += 1;
            if conteudo.contains("#[cfg(test)]") || conteudo.contains("mod tests") {
                a.em_teste = true;
            }
            analisar_linha(c, &a.nome, a.linha, conteudo, &a.recentes, a.em_teste);
            a.recentes.push(conteudo.to_string());
            if a.recentes.len() > 3 {
                a.recentes.remove(0);
            }
            a.linha += 1;
        } else if linha.starts_with(' ') {
            a.linha += 1;
        }
    }
    adicionadas
}

/// Caminho entre aspas do Git (`"b/caf\303\251.rs"`): tira as aspas e desfaz os escapes.
fn desaspar(p: &str) -> String {
    let Some(dentro) = p.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else { return p.to_string() };
    let mut bytes = vec![];
    let mut it = dentro.bytes().peekable();
    while let Some(b) = it.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match it.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(d @ b'0'..=b'7') => {
                let mut v = (d - b'0') as u32;
                for _ in 0..2 {
                    match it.peek() {
                        Some(&o @ b'0'..=b'7') => {
                            v = v * 8 + (o - b'0') as u32;
                            it.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(v as u8);
            }
            Some(o) => bytes.push(o),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

// ── Git ─────────────────────────────────────────────────────────────────

enum FalhaGit {
    Indisponivel,
    Limite,
    Tempo,
    Comando(String),
}

impl FalhaGit {
    fn texto(&self) -> String {
        match self {
            FalhaGit::Indisponivel => "git não encontrado no PATH".into(),
            FalhaGit::Limite => "saída do git grande demais".into(),
            FalhaGit::Tempo => format!("git passou de {}s", PRAZO_GIT.as_secs()),
            FalhaGit::Comando(e) => e.clone(),
        }
    }
}

fn git(git: &Path, pasta: &Path, args: &[&str], limite: usize) -> Result<Vec<u8>, FalhaGit> {
    let saida = tempfile::tempfile().map_err(|_| FalhaGit::Indisponivel)?;
    let erro = tempfile::tempfile().map_err(|_| FalhaGit::Indisponivel)?;
    let mut cmd = Command::new(git);
    cmd.args([
        "--no-pager",
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.quotepath=false",
        "-c",
        "core.untrackedCache=false",
        "-c",
        "submodule.recurse=false",
        "-c",
        "diff.noprefix=false",
        "-c",
        "diff.mnemonicPrefix=false",
        "-c",
        "color.ui=false",
    ])
    .args(args)
    .current_dir(pasta)
    .env_clear()
    .env("PATH", git.parent().unwrap_or(Path::new("/usr/bin")))
    .env("GIT_CONFIG_NOSYSTEM", "1")
    .env("GIT_CONFIG_GLOBAL", "/dev/null")
    .env("GIT_OPTIONAL_LOCKS", "0")
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("LC_ALL", "C.UTF-8")
    .stdin(Stdio::null())
    .stdout(saida.try_clone().map_err(|_| FalhaGit::Indisponivel)?)
    .stderr(erro.try_clone().map_err(|_| FalhaGit::Indisponivel)?);
    if let Ok(v) = std::env::var("SYSTEMROOT") {
        cmd.env("SYSTEMROOT", v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // sem janela de console
    }
    let mut filho = cmd.spawn().map_err(|_| FalhaGit::Indisponivel)?;
    let prazo = Instant::now() + PRAZO_GIT;
    let r = loop {
        match filho.try_wait() {
            Ok(Some(st)) => break Ok(st),
            Ok(None) => {}
            Err(e) => break Err(FalhaGit::Comando(format!("git falhou: {:?}", e.kind()))),
        }
        if Instant::now() >= prazo {
            break Err(FalhaGit::Tempo);
        }
        if saida.metadata().map(|m| m.len()).unwrap_or(0) as usize > limite {
            break Err(FalhaGit::Limite);
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let status = match r {
        Ok(st) => st,
        Err(e) => {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(e);
        }
    };
    let ler = |mut f: std::fs::File, max: usize| -> Vec<u8> {
        let mut b = vec![];
        let _ = f.seek(SeekFrom::Start(0));
        let _ = (&mut f).take(max as u64 + 1).read_to_end(&mut b);
        b
    };
    if !status.success() {
        let e = String::from_utf8_lossy(&ler(erro, 2000)).trim().chars().take(300).collect::<String>();
        return Err(FalhaGit::Comando(if e.is_empty() { "git falhou".into() } else { e }));
    }
    let b = ler(saida, limite);
    if b.len() > limite {
        return Err(FalhaGit::Limite);
    }
    Ok(b)
}

fn texto(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).into_owned()
}

/// Revisa o que um commit feito em `pasta` levaria. `pode_ler` decide se a raiz e cada arquivo novo
/// podem ser lidos (a política de caminhos: pasta bloqueada e arquivo de segredo ficam de fora).
pub fn revisar(pasta: &Path, escopo: Escopo, pode_ler: &dyn Fn(&Path) -> bool) -> Result<Relatorio, String> {
    // F26.01: o tempo da revisão antes do commit vira métrica da automelhoria
    let _m = crate::measure!("revisão antes do commit", 3000);
    let exe = crate::util::which("git").ok_or_else(|| "git não encontrado no PATH".to_string())?;
    let topo = git(&exe, pasta, &["rev-parse", "--show-toplevel"], 8192).map_err(|e| match e {
        FalhaGit::Comando(_) => "a pasta não está num repositório Git".to_string(),
        outra => outra.texto(),
    })?;
    let raiz = PathBuf::from(texto(topo).trim());
    if !pode_ler(&raiz) {
        return Err("repositório em pasta protegida: a revisão não lê".into());
    }
    // o `git diff` da árvore de trabalho roda o filtro `clean` e afins do `.git/config` do repositório:
    // repositório que executa programa não é lido antes de você aprovar (F27.01)
    if let Some(chave) = crate::git_seguro::chave_que_executa(&exe, &raiz) {
        return Err(format!("o repositório tem configuração que executa programa ({chave})"));
    }
    let tem_head = git(&exe, &raiz, &["rev-parse", "--verify", "-q", "HEAD"], 8192).is_ok();
    let base = if tem_head { "HEAD" } else { ARVORE_VAZIA };
    let mut comum: Vec<&str> = vec!["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames", "--ignore-submodules=all"];
    match escopo {
        Escopo::Preparado => comum.push("--cached"),
        Escopo::Rastreado | Escopo::ComNovos => comum.push(base),
    }
    fn junto<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<&'a str> {
        a.iter().chain(b.iter()).copied().collect()
    }
    let com = |extra: &[&'static str]| junto(&comum, extra);

    let mut c = Coletor::default();
    let mut notas = vec![];
    // nome e estado de cada arquivo (-z: sem aspas nem escapes)
    let estado = texto(git(&exe, &raiz, &com(&["--name-status", "-z"]), LIMITE_DIFF).map_err(|e| e.texto())?);
    let partes: Vec<&str> = estado.split('\0').filter(|p| !p.is_empty()).collect();
    let mut arquivos: BTreeSet<String> = BTreeSet::new();
    for par in partes.chunks(2) {
        let [st, arq] = par else { continue };
        if st.starts_with('D') {
            continue;
        }
        arquivos.insert(arq.to_string());
    }
    // binários (-z no --numstat: "-\t-\tcaminho\0")
    let numstat = texto(git(&exe, &raiz, &com(&["--numstat", "-z"]), LIMITE_DIFF).map_err(|e| e.texto())?);
    let binarios: BTreeSet<String> = numstat
        .split('\0')
        .filter_map(|l| l.strip_prefix("-\t-\t"))
        .map(String::from)
        .collect();

    let mut novos: Vec<String> = vec![];
    if escopo == Escopo::ComNovos {
        let lista = texto(git(&exe, &raiz, &["ls-files", "--others", "--exclude-standard", "-z"], LIMITE_DIFF).map_err(|e| e.texto())?);
        novos = lista.split('\0').filter(|p| !p.is_empty() && !p.ends_with('/')).map(String::from).collect();
        if novos.len() > LIMITE_NOVOS {
            notas.push(format!("{} arquivos novos; só os {LIMITE_NOVOS} primeiros foram lidos.", novos.len()));
        }
        arquivos.extend(novos.iter().cloned());
        notas.push("O comando roda git add antes do commit: a revisão incluiu alterações ainda não preparadas e arquivos novos.".into());
    }

    // conjunto: com uma pasta grande sem .gitignore (node_modules), procurar numa lista era quadrático
    let novos_set: BTreeSet<&str> = novos.iter().map(String::as_str).collect();
    for arq in &arquivos {
        if let Some((sev, regra, msg)) = arquivo_sensivel(arq) {
            c.add(sev, "seguranca", regra, arq, None, msg, None);
        }
        let tamanho = std::fs::symlink_metadata(raiz.join(arq)).map(|m| m.len()).unwrap_or(0);
        if tamanho > ARQUIVO_GRANDE {
            c.add(Severidade::Alto, "qualidade", "arquivo_grande", arq, None, &format!("arquivo de {:.1} MB; considere Git LFS", tamanho as f64 / 1_048_576.0), None);
        } else if binario_compilado(arq) && (binarios.contains(arq) || novos_set.contains(arq.as_str())) {
            c.add(Severidade::Aviso, "qualidade", "binario", arq, None, "binário compilado ou compactado no commit", None);
        }
    }

    let mut adicionadas = 0;
    match git(&exe, &raiz, &com(&["-U0", "--src-prefix=a/", "--dst-prefix=b/"]), LIMITE_DIFF) {
        Ok(d) => adicionadas += analisar_diff(&mut c, &texto(d)),
        Err(FalhaGit::Limite) => {
            c.add(Severidade::Alto, "qualidade", "diff_grande", ".", None, "diff grande demais para revisar por inteiro (mais de 4 MB); só os nomes dos arquivos foram conferidos", None);
        }
        Err(e) => return Err(e.texto()),
    }

    for arq in novos.iter().take(LIMITE_NOVOS) {
        let caminho = raiz.join(arq);
        if arquivo_sensivel(arq).is_some() || binarios.contains(arq) || !pode_ler(&caminho) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&caminho) else { continue };
        if !meta.is_file() || meta.len() > LIMITE_ARQUIVO_NOVO {
            continue;
        }
        let Ok(bytes) = std::fs::read(&caminho) else { continue };
        if bytes.iter().take(8000).any(|b| *b == 0) {
            if binario_compilado(arq) {
                c.add(Severidade::Aviso, "qualidade", "binario", arq, None, "binário compilado ou compactado no commit", None);
            }
            continue;
        }
        let conteudo = String::from_utf8_lossy(&bytes);
        let mut a = ArquivoAtual { nome: arq.clone(), linha: 1, recentes: vec![], em_teste: false };
        for linha in conteudo.lines() {
            adicionadas += 1;
            if linha.contains("#[cfg(test)]") || linha.contains("mod tests") {
                a.em_teste = true;
            }
            analisar_linha(&mut c, &a.nome, a.linha, linha, &a.recentes, a.em_teste);
            a.recentes.push(linha.to_string());
            if a.recentes.len() > 3 {
                a.recentes.remove(0);
            }
            a.linha += 1;
        }
    }

    let mut achados = c.fim();
    // arquivo sensível ou que a política esconde não mostra nenhuma linha, nem de outra regra
    for a in achados.iter_mut() {
        if a.trecho.is_some() && (arquivo_sensivel(&a.arquivo).is_some() || !pode_ler(&raiz.join(&a.arquivo))) {
            a.trecho = None;
        }
    }
    Ok(Relatorio { raiz, escopo, arquivos: arquivos.len(), linhas_adicionadas: adicionadas, achados, notas })
}

// ── o comando faz commit? ───────────────────────────────────────────────

/// Divide um comando de shell em trechos (`;`, `&&`, `||`, `|`, quebra de linha) e palavras,
/// respeitando aspas simples e duplas. Basta para achar `git commit`; não interpreta o shell.
fn trechos(cmd: &str) -> Vec<Vec<String>> {
    let mut todos = vec![];
    let mut atual: Vec<String> = vec![];
    let mut palavra = String::new();
    let mut tem_palavra = false;
    let mut aspas: Option<char> = None;
    let fechar_palavra = |atual: &mut Vec<String>, palavra: &mut String, tem: &mut bool| {
        if *tem {
            atual.push(std::mem::take(palavra));
            *tem = false;
        }
    };
    for ch in cmd.chars() {
        if let Some(q) = aspas {
            if ch == q {
                aspas = None;
            } else {
                palavra.push(ch);
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                aspas = Some(ch);
                tem_palavra = true;
            }
            ';' | '&' | '|' | '\n' | '\r' => {
                fechar_palavra(&mut atual, &mut palavra, &mut tem_palavra);
                if !atual.is_empty() {
                    todos.push(std::mem::take(&mut atual));
                }
            }
            c if c.is_whitespace() => fechar_palavra(&mut atual, &mut palavra, &mut tem_palavra),
            c => {
                palavra.push(c);
                tem_palavra = true;
            }
        }
    }
    fechar_palavra(&mut atual, &mut palavra, &mut tem_palavra);
    if !atual.is_empty() {
        todos.push(atual);
    }
    todos
}

fn eh_git(palavra: &str) -> bool {
    // as duas barras: o comando pode vir do PowerShell (`C:\Git\bin\git.exe`) em qualquer sistema
    let n = palavra.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    n == "git" || n == "git.exe"
}

fn mudar_pasta(atual: &Path, destino: &str) -> PathBuf {
    let d = crate::util::expanduser(destino);
    if d.is_absolute() {
        d
    } else {
        atual.join(d)
    }
}

/// O comando fala em `git` e em `commit` (mesmo dentro de `cmd /c`, `bash -c`, `powershell`). Quando
/// [`commit_no_comando`] não acompanha, este é o sinal de que um commit pode sair sem revisão (F27.01).
pub fn menciona_commit(cmd: &str) -> bool {
    static GIT: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)(^|[^a-z0-9_.-])git(\.exe)?([^a-z0-9_-]|$)"));
    static COMMIT: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)(^|[^a-z0-9_-])commit([^a-z0-9_-]|$)"));
    GIT.is_match(cmd) && COMMIT.is_match(cmd)
}

/// Se `cmd` faz um commit, devolve a pasta onde o Git roda e o que o commit leva.
/// Configuração fora do comum (`--git-dir`, `--work-tree`) fica sem revisão automática.
pub fn commit_no_comando(cmd: &str, pasta: &Path) -> Option<(PathBuf, Escopo)> {
    let mut cwd = pasta.to_path_buf();
    let mut viu_add = false;
    for t in trechos(cmd) {
        let mut i = 0;
        while i < t.len() && (t[i].contains('=') && !t[i].starts_with('-') || ["sudo", "command", "time", "nohup", "env"].contains(&t[i].as_str())) {
            i += 1;
        }
        let Some(primeira) = t.get(i) else { continue };
        let p = primeira.to_lowercase();
        if ["cd", "set-location", "sl", "pushd", "chdir"].contains(&p.as_str()) {
            if let Some(dest) = t[i + 1..].iter().find(|w| !w.starts_with('-')) {
                cwd = mudar_pasta(&cwd, dest);
            }
            continue;
        }
        if !eh_git(primeira) {
            continue;
        }
        let mut dir = cwd.clone();
        let mut j = i + 1;
        while let Some(w) = t.get(j) {
            match w.as_str() {
                "-C" => {
                    dir = mudar_pasta(&dir, t.get(j + 1)?);
                    j += 2;
                }
                "-c" | "--config-env" | "--exec-path" => j += 2,
                "--git-dir" | "--work-tree" | "--namespace" => return None,
                s if s.starts_with("--git-dir=") || s.starts_with("--work-tree=") || s.starts_with("--namespace=") => return None,
                s if s.starts_with('-') => j += 1,
                _ => break,
            }
        }
        match t.get(j).map(String::as_str) {
            Some("add") | Some("stage") => viu_add = true,
            Some("commit") => {
                let mut escopo = Escopo::Preparado;
                let mut k = j + 1;
                let mut so_caminhos = false;
                const COM_VALOR: &[&str] = &["--message", "--file", "--reuse-message", "--reedit-message", "--fixup", "--squash", "--author", "--date", "--template", "--cleanup", "--trailer", "--pathspec-from-file"];
                while let Some(w) = t.get(k) {
                    k += 1;
                    if so_caminhos {
                        escopo = Escopo::Rastreado;
                        continue;
                    }
                    if w == "--" {
                        so_caminhos = true;
                    } else if w == "--all" {
                        escopo = Escopo::Rastreado;
                    } else if COM_VALOR.contains(&w.as_str()) {
                        k += 1;
                    } else if w.starts_with("--") {
                    } else if let Some(curtas) = w.strip_prefix('-') {
                        for ch in curtas.chars() {
                            if ch == 'a' {
                                escopo = Escopo::Rastreado;
                            }
                            if "mFCctS".contains(ch) {
                                // valor colado (-mtexto) ou na próxima palavra (-m texto)
                                if curtas.ends_with(ch) && !"S".contains(ch) {
                                    k += 1;
                                }
                                break;
                            }
                        }
                    } else {
                        // `git commit caminho`: leva o conteúdo atual desses arquivos
                        escopo = Escopo::Rastreado;
                    }
                }
                if viu_add {
                    escopo = Escopo::ComNovos;
                }
                return Some((dir, escopo));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod testes {
    use super::menciona_commit;

    #[test]
    fn reconhece_commit_escondido_em_outro_shell() {
        for c in ["git commit -m x", "cmd /c \"git commit\"", "C:\\Git\\bin\\git.exe commit", "bash -c 'git -C repo commit -am x'", "GIT COMMIT"] {
            assert!(menciona_commit(c), "{c}");
        }
        for c in ["echo commit", "git status", "gitk commit", "legit commit-msg", "git log --format=%H"] {
            assert!(!menciona_commit(c), "{c}");
        }
    }
}
