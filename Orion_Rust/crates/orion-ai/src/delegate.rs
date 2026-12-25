//! Delegação de tarefa pesada às CLIs oficiais (`claude -p`, `codex exec`, `gemini -p`).
//!
//! Usa as assinaturas pelo caminho oficial, sem token extraído. Cada chamada tem pasta de
//! trabalho, tempo-limite e contador diário; se a cota de uma acabar, tenta a próxima. Nunca
//! passa por shell: o prompt vai como UM argumento. A CLI não herda `ORION_*`
//! (REGRAS.md: segredos nunca em log, audit ou processo filho).

use crate::{cli_usage, saidas};
use orion_store::Store;
use regex::Regex;
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

/// Nome de variável que costuma guardar segredo: não vai para a CLI (REGRAS.md: segredos nunca em
/// log, audit ou processo filho) (F27.01).
static NOME_DE_SEGREDO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(KEY|TOKEN|SECRET|PASSWORD|PASSWD|CREDENTIAL)").unwrap());

/// O login das próprias CLIs, quando a pessoa usa variável em vez do login interativo. Só estas passam.
const LOGIN_DAS_CLIS: &[&str] = &[
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
];

/// A variável vai para a CLI? Fora `ORION_*` e qualquer segredo que não seja o login de uma CLI.
pub fn repassa(nome: &str) -> bool {
    let n = nome.to_uppercase();
    !n.starts_with("ORION_") && (!NOME_DE_SEGREDO.is_match(&n) || LOGIN_DAS_CLIS.contains(&n.as_str()))
}

static VERSAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+\.\d+(?:\.\d+)?(?:[-+][0-9A-Za-z.]+)?").unwrap());
/// Quanto tempo a versão lida de uma CLI vale antes de perguntar de novo (F10.17).
const VERSAO_TTL: Duration = Duration::from_secs(3600);

static COTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)quota|rate.?limit|usage limit|too many requests|limit reached|\b429\b|exceeded").unwrap());

#[derive(Debug, Clone)]
pub struct CliAgent {
    pub name: String,
    /// `{prompt}` vira o texto da tarefa.
    pub argv: Vec<String>,
    pub daily_limit: i64,
}

/// O agente lógico "gemini" roda pelo Antigravity CLI (`agy`): o Gemini CLI saiu do ar em 18/06/2026.
pub fn default_agents() -> Vec<CliAgent> {
    let a = |n: &str, argv: &[&str]| CliAgent { name: n.into(), argv: argv.iter().map(|s| s.to_string()).collect(), daily_limit: 20 };
    vec![a("claude", &["claude", "-p", "{prompt}"]), a("codex", &["codex", "exec", "{prompt}"]), a("gemini", &["agy", "-p", "{prompt}"])]
}

/// `shutil.which`.
pub fn which(nome: &str) -> Option<PathBuf> {
    let p = PathBuf::from(nome);
    if p.components().count() > 1 {
        return p.is_file().then_some(p);
    }
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into()).split(';').map(|s| s.to_lowercase()).collect()
    } else {
        vec![String::new()]
    };
    // Binário de verdade primeiro, em todo o PATH; shim `.cmd`/`.bat` só se não houver outro. Um shim do npm
    // numa pasta anterior não pode esconder o `.exe` oficial de uma pasta posterior (a delegação recusa shim).
    let dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let shim = |e: &str| e == ".cmd" || e == ".bat";
    for shims in [false, true] {
        for dir in &dirs {
            for e in exts.iter().filter(|e| shim(e) == shims) {
                let c = dir.join(format!("{nome}{e}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}

pub struct Delegator {
    store: Arc<Store>,
    agents: Vec<CliAgent>,
    timeout: Duration,
    max_output: usize,
    pub weekly_budget: parking_lot::Mutex<Option<Arc<crate::budget::Budget>>>,
    versoes: parking_lot::Mutex<std::collections::HashMap<String, (Instant, Option<String>)>>,
}

struct Saida {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Delegator {
    pub fn new(store: Arc<Store>, agents: Vec<CliAgent>, timeout_s: f64, max_output: usize) -> Self {
        Delegator { store, agents, timeout: Duration::from_secs_f64(timeout_s), max_output, weekly_budget: parking_lot::Mutex::new(None), versoes: parking_lot::Mutex::new(Default::default()) }
    }

    fn chave(&self, nome: &str) -> String {
        let dia = chrono::DateTime::from_timestamp(self.store.now() as i64, 0).unwrap_or_default().with_timezone(&chrono::Local).format("%Y%m%d");
        format!("delegar:{nome}:{dia}")
    }

    /// Uso de hoje e versão instalada por CLI (para o painel).
    pub fn status(&self) -> Vec<Value> {
        self.agents
            .iter()
            .map(|ag| {
                let usadas = self.store.counter_get(&self.chave(&ag.name));
                let instalada = which(&ag.argv[0]).is_some();
                let versao = if instalada { self.versao(&ag.argv[0]) } else { None };
                json!({"nome": ag.name, "instalada": instalada, "versao": versao, "usadas_hoje": usadas,
                       "limite_diario": ag.daily_limit, "restante": (ag.daily_limit - usadas).max(0)})
            })
            .collect()
    }

    /// `<cli> --version`, sem shell e sem `ORION_*`, guardado por uma hora. As CLIs se atualizam
    /// pelo próprio canal oficial; o Orion só mostra a versão que encontrou (F10.17).
    pub fn versao(&self, programa: &str) -> Option<String> {
        if let Some((t, v)) = self.versoes.lock().get(programa) {
            if t.elapsed() < VERSAO_TTL {
                return v.clone();
            }
        }
        let pasta = std::env::temp_dir();
        let lida = self
            .rodar_com(&[programa.to_string(), "--version".into()], &pasta, Duration::from_secs(5), None)
            .ok()
            .flatten()
            .filter(|s| s.code == Some(0))
            .and_then(|s| VERSAO.find(&format!("{}\n{}", s.stdout, s.stderr)).map(|m| m.as_str().to_string()));
        self.versoes.lock().insert(programa.to_string(), (Instant::now(), lida.clone()));
        lida
    }

    fn rodar(&self, argv: &[String], pasta: &PathBuf, parar: Option<&dyn Fn() -> bool>) -> std::io::Result<Option<Saida>> {
        self.rodar_com(argv, pasta, self.timeout, parar)
    }

    fn rodar_com(&self, argv: &[String], pasta: &PathBuf, limite: Duration, parar: Option<&dyn Fn() -> bool>) -> std::io::Result<Option<Saida>> {
        // F27.02: a CLI da assinatura fala com a nuvem dela (e confere atualização ao abrir)
        crate::rede::exigir_online("a CLI da assinatura").map_err(|e| std::io::Error::other(e.to_string()))?;
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..]).current_dir(pasta).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.env_clear();
        for (k, v) in std::env::vars_os() {
            if repassa(&k.to_string_lossy()) {
                cmd.env(k, v);
            }
        }
        // Windows: sem isso o app gráfico abre uma janela de console para a CLI.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        // Windows: CLI em Python escreve no pipe com a codepage local; força UTF-8.
        cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
        let mut filho = cmd.spawn()?;
        let mut out = filho.stdout.take();
        let mut err = filho.stderr.take();
        let t_out = std::thread::spawn(move || {
            let mut b = vec![];
            if let Some(o) = out.as_mut() {
                let _ = o.read_to_end(&mut b);
            }
            b
        });
        let t_err = std::thread::spawn(move || {
            let mut b = vec![];
            if let Some(o) = err.as_mut() {
                let _ = o.read_to_end(&mut b);
            }
            b
        });
        // com `parar`, confere a cada segundo; parar conta como tempo-limite (a CLI morre e nada é lido)
        let inicio = Instant::now();
        let fim = loop {
            let falta = limite.saturating_sub(inicio.elapsed());
            let passo = if parar.is_some() { falta.min(Duration::from_secs(1)) } else { falta };
            match filho.wait_timeout(passo)? {
                Some(st) => break Some(st),
                None if inicio.elapsed() >= limite || parar.is_some_and(|p| p()) => break None,
                None => {}
            }
        };
        match fim {
            Some(st) => Ok(Some(Saida {
                code: st.code(),
                stdout: String::from_utf8_lossy(&t_out.join().unwrap_or_default()).into_owned(),
                stderr: String::from_utf8_lossy(&t_err.join().unwrap_or_default()).into_owned(),
            })),
            None => {
                let _ = filho.kill();
                let _ = filho.wait();
                Ok(None)
            }
        }
    }

    /// Só o agente pedido, sem passar para outro se ele falhar: usado quando o usuário escolheu uma
    /// assinatura específica (nunca trocar de provedor às escondidas).
    /// `depois` entra logo após o subcomando (ex.: opções de `codex exec`).
    pub fn delegate_only(&self, tarefa: &str, pasta: &str, agente: &str, extras: &dyn Fn(&str) -> Vec<String>, depois: &dyn Fn(&str) -> Vec<String>) -> Value {
        self.delegate_only_cancelavel(tarefa, pasta, agente, extras, depois, None)
    }

    /// Como [`delegate_only`](Self::delegate_only), com `parar` conferido a cada segundo: quando ele
    /// devolve `true`, a CLI morre na hora e a resposta é a de tempo-limite (F26.03: a automelhoria
    /// devolve o PC assim que você precisa dele).
    pub fn delegate_only_cancelavel(
        &self,
        tarefa: &str,
        pasta: &str,
        agente: &str,
        extras: &dyn Fn(&str) -> Vec<String>,
        depois: &dyn Fn(&str) -> Vec<String>,
        parar: Option<&dyn Fn() -> bool>,
    ) -> Value {
        let mut r = self.delegate_with_filter(tarefa, pasta, Some(agente), extras, depois, true, parar);
        if r["ok"] != true && r.get("erro").is_none() {
            r["erro"] = json!("indisponível");
        }
        r
    }

    pub fn delegate(&self, tarefa: &str, pasta: &str, agente: Option<&str>) -> Value {
        self.delegate_with(tarefa, pasta, agente, &|_| vec![])
    }

    /// Como [`delegate`](Self::delegate), com argumentos extras por CLI logo depois do programa
    /// (modelo ou esforço escolhidos pelo Maestro, ex.: `--model sonnet`). Os extras vêm do código,
    /// nunca do modelo, e também não passam por shell.
    pub fn delegate_with(&self, tarefa: &str, pasta: &str, agente: Option<&str>, extras: &dyn Fn(&str) -> Vec<String>) -> Value {
        self.delegate_with_filter(tarefa, pasta, agente, extras, &|_| vec![], false, None)
    }

    fn delegate_with_filter(
        &self,
        tarefa: &str,
        pasta: &str,
        agente: Option<&str>,
        extras: &dyn Fn(&str) -> Vec<String>,
        depois: &dyn Fn(&str) -> Vec<String>,
        so_ele: bool,
        parar: Option<&dyn Fn() -> bool>,
    ) -> Value {
        if tarefa.trim().is_empty() {
            return json!({"ok": false, "erro": "tarefa vazia"});
        }
        let raiz = PathBuf::from(orion_policy::paths::norm(pasta));
        if !raiz.is_dir() {
            return json!({"ok": false, "erro": format!("pasta inexistente: {pasta}")});
        }
        let nomes: Vec<&str> = self.agents.iter().map(|a| a.name.as_str()).collect();
        if let Some(a) = agente {
            if !nomes.contains(&a) {
                return json!({"ok": false, "erro": format!("agente desconhecido: {a} (use {})", nomes.join(", "))});
            }
        }
        let mut ordem: Vec<&str> = agente.into_iter().collect();
        if !so_ele {
            ordem.extend(nomes.iter().copied().filter(|n| Some(*n) != agente));
        }
        let mut tentativas: Vec<Value> = vec![];
        for nome in ordem {
            let ag = self.agents.iter().find(|a| a.name == nome).unwrap();
            let Some(exe) = which(&ag.argv[0]) else {
                tentativas.push(json!({"agente": nome, "motivo": "CLI não instalada"}));
                continue;
            };
            let low = exe.to_string_lossy().to_lowercase();
            if low.ends_with(".cmd") || low.ends_with(".bat") {
                // Shims .cmd/.bat passam o argumento pelo cmd.exe: um prompt com aspas ou % vira
                // injeção de comando. Só binário de verdade.
                tentativas.push(json!({"agente": nome, "motivo": "shim .cmd/.bat recusado (use o .exe)"}));
                continue;
            }
            let chave = self.chave(nome);
            if self.store.counter_get(&chave) >= ag.daily_limit {
                tentativas.push(json!({"agente": nome, "motivo": "limite diário atingido"}));
                continue;
            }
            if let Some(budget) = self.weekly_budget.lock().clone() {
                if let Err(e) = budget.reserve(&format!("cli:{nome}"), &orion_store::uuid_hex()) {
                    tentativas.push(json!({"agente": nome, "motivo": e.to_string()}));
                    continue;
                }
            }
            let _ = self.store.counter_incr(&chave, 1);
            // "Tarefa:" evita que um prompt iniciado por "-" vire opção da CLI.
            let mut argv = vec![exe.to_string_lossy().into_owned()];
            argv.extend(extras(nome));
            let prompt = format!("Tarefa: {tarefa}");
            // `depois` entra após o subcomando; agente sem subcomando (argv de 1 item) não tem onde.
            if let Some(sub) = ag.argv.get(1) {
                argv.push(sub.replace("{prompt}", &prompt));
            }
            if ag.argv.get(1).is_some_and(|a| !a.contains("{prompt}")) {
                argv.extend(depois(nome));
            }
            argv.extend(ag.argv.iter().skip(2).map(|a| a.replace("{prompt}", &prompt)));
            // Claude Code de verdade: eventos JSON trazem a cota oficial (F13.02); a resposta sai do `result`.
            let claude_stream = nome == "claude"
                && exe.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("claude"))
                && !argv.iter().any(|a| a == "--output-format");
            if claude_stream {
                argv.extend(["--output-format", "stream-json", "--verbose"].map(String::from));
            }
            let inicio = Instant::now();
            let reg = |r: Option<&Saida>| {
                saidas::registrar(
                    &format!("cli:{nome}"),
                    "cli",
                    r.is_some_and(|r| r.code == Some(0)),
                    inicio.elapsed().as_secs_f64() * 1000.0,
                    "",
                    tarefa.len(),
                    r.map(|r| r.stdout.len()).unwrap_or(0),
                    "texto",
                )
            };
            let r = match self.rodar(&argv, &raiz, parar) {
                Ok(Some(r)) => r,
                Ok(None) => {
                    reg(None);
                    return json!({"ok": false, "agente": nome, "erro": format!("tempo-limite de {:.0}s", self.timeout.as_secs_f64()), "tentativas": tentativas});
                }
                Err(e) => {
                    reg(None);
                    tentativas.push(json!({"agente": nome, "motivo": format!("não executou: {e}")}));
                    continue;
                }
            };
            reg(Some(&r));
            let mut r = r;
            if claude_stream {
                let lido = cli_usage::parse_claude_stream(&r.stdout, self.store.now() as i64);
                if let Some(budget) = self.weekly_budget.lock().clone() {
                    budget.record_official("cli:claude", lido.windows);
                }
                // Saída que não veio em eventos (versão antiga, erro antes de começar) fica como veio.
                if lido.json {
                    // erro relatado no `result` (cota, login) segue o caminho de falha, como no modo texto
                    if lido.is_error && r.code == Some(0) {
                        r.code = Some(1);
                    }
                    r.stdout = lido.result.unwrap_or_default();
                }
            }
            if nome == "codex" {
                if let Some(budget) = self.weekly_budget.lock().clone() {
                    budget.refresh_codex_now();
                }
            }
            let saida = r.stdout.trim().to_string();
            if r.code == Some(0) {
                let truncado = saida.chars().count() > self.max_output;
                return json!({"ok": true, "agente": nome, "saida": saida.chars().take(self.max_output).collect::<String>(),
                              "truncado": truncado, "tentativas": tentativas});
            }
            let erro = if r.stderr.trim().is_empty() { saida.clone() } else { r.stderr.trim().to_string() };
            if COTA.is_match(&erro) {
                let _ = self.store.counter_set(&chave, ag.daily_limit); // esgotada até amanhã
                tentativas.push(json!({"agente": nome, "motivo": "cota esgotada"}));
                tracing::warn!("cota da CLI {nome} esgotada; tentando a próxima");
                continue;
            }
            let erro: String = erro.chars().take(2000).collect();
            let erro = if erro.is_empty() { format!("código {}", r.code.unwrap_or(-1)) } else { erro };
            return json!({"ok": false, "agente": nome, "erro": erro, "tentativas": tentativas});
        }
        json!({"ok": false, "erro": "nenhum agente disponível", "tentativas": tentativas})
    }
}

#[cfg(test)]
mod tests {
    use super::repassa;

    /// F27.01: a CLI recebe o próprio login, mas não os segredos de outros serviços nem o `ORION_*`.
    #[test]
    fn cli_recebe_o_proprio_login_e_nao_outros_segredos() {
        for n in ["PATH", "HOME", "LANG", "CLAUDE_CODE_OAUTH_TOKEN", "openai_api_key", "GEMINI_API_KEY", "SSH_AUTH_SOCK"] {
            assert!(repassa(n), "{n}");
        }
        for n in ["GITHUB_TOKEN", "GH_TOKEN", "AWS_SECRET_ACCESS_KEY", "TELEGRAM_BOT_TOKEN", "DB_PASSWORD", "ORION_VAULT_KEY", "orion_qualquer"] {
            assert!(!repassa(n), "{n}");
        }
    }
}
