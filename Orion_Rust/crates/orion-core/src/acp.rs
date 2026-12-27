//! Agentes de código pelo Agent Client Protocol (ACP): o Orion é o cliente e conversa com o Claude Code, o
//! Codex e o Antigravity por JSON-RPC no stdin e no stdout, uma mensagem por linha.
//!
//! O agente roda na pasta do projeto, com o login da própria assinatura e sem herdar segredo
//! (REGRAS.md: segredos nunca em log, audit ou processo filho). Aqui fica só o protocolo: o que cada pedido de
//! permissão vira é decidido pela política, em quem chama. Duas travas valem aqui dentro:
//!
//! - a sessão só recebe pedido depois de confirmar o modo em que o agente **pergunta antes de agir**; sem esse
//!   modo, ou se ele mudar no meio, a sessão acaba;
//! - a resposta a um pedido é sempre "só desta vez": as opções "sempre" do agente nunca são escolhidas.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::mpsc;

/// Versão do protocolo que este cliente fala.
const PROTOCOL: i64 = 1;
/// Abrir o adaptador, fazer o aperto de mão e criar a sessão.
const OPEN_TIMEOUT: Duration = Duration::from_secs(120);
/// Silêncio máximo do agente no meio de um turno (uma compilação longa cabe).
const IDLE_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// Uma mensagem maior que isto não é conversa: a sessão acaba em vez de encher a memória.
const MAX_LINE: usize = 16 * 1024 * 1024;
/// Ferramentas lembradas por sessão (o pedido de permissão pode vir só com o id).
const MAX_TOOLS: usize = 2000;
/// Maior mudança que cabe num cartão; acima disso o pedido é recusado.
const MAX_DETAIL: usize = 40_000;
/// Pedaço do detalhe: abaixo do limite em que o cartão corta o texto.
const CHUNK: usize = 1_800;

/// Um agente que o Orion sabe abrir. Nada aqui vem do modelo nem da janela, só o `id`.
#[derive(Debug, PartialEq, Eq)]
pub struct AgentSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub env: &'static [(&'static str, &'static str)],
    /// Modo em que o agente pergunta antes de editar e de rodar comandos.
    pub safe_mode: &'static str,
    pub install: &'static str,
    pub login: &'static str,
}

pub static AGENTS: [AgentSpec; 3] = [
    AgentSpec {
        id: "claude",
        label: "Claude Code",
        program: "claude-agent-acp",
        args: &[],
        env: &[],
        safe_mode: "default",
        install: "npm install -g @agentclientprotocol/claude-agent-acp",
        login: "claude",
    },
    AgentSpec {
        id: "codex",
        label: "Codex",
        program: "codex-acp",
        args: &[],
        env: &[("INITIAL_AGENT_MODE", "read-only")],
        safe_mode: "read-only",
        install: "npm install -g @agentclientprotocol/codex-acp",
        login: "codex login",
    },
    // O Gemini CLI saiu do ar para contas pessoais; o agente do Google é o Antigravity (`agy`).
    AgentSpec {
        id: "gemini",
        label: "Gemini (Antigravity)",
        program: "agy",
        args: &["acp", "--process-per-session"],
        env: &[],
        safe_mode: "default",
        install: "o Antigravity CLI (comando `agy`), pelo site oficial do Google Antigravity",
        login: "agy",
    },
];

pub fn agent(id: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|a| a.id == id)
}

/// Chaves de API que as CLIs aceitam no lugar do login: ficam de fora para o turno sair sempre pela assinatura
/// (REGRAS.md: custo zero (sem API paga)).
const PAID_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "OPENAI_API_KEY", "CODEX_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"];

fn passes_to_agent(name: &str) -> bool {
    orion_ai::delegate::repassa(name) && !PAID_KEYS.contains(&name.to_uppercase().as_str())
}

/// Programa e argumentos de um agente nesta máquina.
#[derive(Debug, Clone)]
pub struct Launch {
    pub agent: &'static AgentSpec,
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl Launch {
    /// Acha o adaptador no PATH. O Orion não instala nem baixa nada: sem ele, diz o que rodar.
    pub fn find(agent: &'static AgentSpec) -> Result<Launch, String> {
        let program = orion_ai::delegate::which(agent.program)
            .ok_or_else(|| format!("{} não está instalado para o Orion. Instale com: {}", agent.label, agent.install))?;
        Ok(Launch { agent, program, args: agent.args.iter().map(|a| a.to_string()).collect() })
    }
}

/// Como abrir a sessão. O chat abre sem servidor MCP; o modo ao vivo (F28.09) abre com o canal de
/// ferramentas de tela, válido só enquanto a sessão ao vivo existir, e pede o modelo mais rápido.
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Entradas `mcpServers` do `session/new` (stdio: `{name, command, args, env}`).
    pub mcp_servers: Vec<Value>,
    /// Modelo pedido pelo id; vazio escolhe o mais rápido que o agente oferecer quando `fastest`.
    pub model: String,
    pub fastest: bool,
    /// Modos preferidos, em ordem, no lugar do que pergunta antes de agir. Só o modo ao vivo com acesso total
    /// pede (o Codex em `auto`, para poder escrever); o chat nunca. Sem nenhum oferecido, vale `safe_mode`.
    pub modes: Vec<&'static str>,
}

/// Servidor MCP por stdio no formato do ACP.
pub fn stdio_server(name: &str, command: &Path, args: &[&str], env: &[(&str, &str)]) -> Value {
    json!({
        "name": name,
        "command": command.to_string_lossy(),
        "args": args,
        "env": env.iter().map(|(k, v)| json!({"name": k, "value": v})).collect::<Vec<_>>(),
    })
}

/// Preferência de modelo rápido, na ordem: o primeiro que aparecer no id ganha.
const FAST_HINTS: &[&str] = &["haiku", "flash-lite", "flash", "mini", "fast", "low"];

/// O modelo mais rápido entre os ids oferecidos (`None` se nenhum parecer rápido).
pub fn fastest_model(ids: &[String]) -> Option<String> {
    FAST_HINTS.iter().find_map(|h| ids.iter().find(|id| id.to_lowercase().contains(h)).cloned())
}

/// O que acontece durante um turno.
#[derive(Debug)]
pub enum Event {
    Text(String),
    /// Ferramenta do agente: `{call_id, name, label, summary, state}`.
    Tool(Value),
    Permission(PermissionRequest),
    /// Fim do turno, com o motivo do protocolo (`end_turn`, `cancelled`, `refusal`…).
    End(String),
}

/// Pedido de permissão do agente, já com o que ele disse antes sobre a mesma ferramenta.
#[derive(Debug, Clone)]
pub struct PermissionRequest {
    rpc_id: Value,
    pub tool: Map<String, Value>,
    options: Vec<Value>,
}

impl PermissionRequest {
    /// O pedido é para usar uma ferramenta do servidor MCP `server` que o Orion passou na sessão? Confere o
    /// título e o nome que o Claude Code e o Codex mandam (`mcp__server__ferramenta`, `server.ferramenta`,
    /// `server/ferramenta`), nunca o texto que a ferramenta recebe.
    pub fn is_mcp_tool_of(&self, server: &str) -> bool {
        let names = [
            self.tool.get("title").and_then(Value::as_str).unwrap_or(""),
            self.tool.get("_meta").and_then(|m| m["claudeCode"]["toolName"].as_str()).unwrap_or(""),
            self.tool.get("rawInput").and_then(|r| r["server"].as_str()).unwrap_or(""),
        ];
        let s = server.to_lowercase();
        names.iter().map(|n| n.trim().to_lowercase()).any(|n| {
            n.starts_with(&format!("mcp__{s}__")) || n.starts_with(&format!("{s}.")) || n.starts_with(&format!("{s}/")) || n.starts_with(&format!("{s}:")) || n == s
        })
    }
}

/// Processo do agente. Sair de escopo mata a árvore inteira (adaptador, agente e o que ele abriu).
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(pid) = self.0.id() {
            crate::automelhoria_pr::processo::matar_arvore_pid(pid);
        }
        let _ = self.0.start_kill();
    }
}

pub struct Session {
    // a ordem importa: o processo cai antes dos canais
    _process: Process,
    stdin: ChildStdin,
    lines: mpsc::Receiver<Result<Value, String>>,
    stderr: Arc<parking_lot::Mutex<String>>,
    next_id: i64,
    prompt_id: Option<i64>,
    pub agent: &'static AgentSpec,
    pub id: String,
    pub root: PathBuf,
    /// A sessão anterior do agente continuou (ele lembra da conversa).
    pub resumed: bool,
    /// Modelos que o agente ofereceu e o que ficou valendo (vazio se o agente não informa).
    pub models: Vec<String>,
    pub model: Option<String>,
    /// Modo em que a sessão abriu: `safe_mode`, ou um dos `OpenOptions::modes`.
    pub mode: &'static str,
    tools: HashMap<String, Map<String, Value>>,
}

async fn read_lines(out: tokio::process::ChildStdout, tx: mpsc::Sender<Result<Value, String>>) {
    let mut reader = BufReader::new(out);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader).take(MAX_LINE as u64 + 1).read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => return,
            Ok(n) if n > MAX_LINE => {
                let _ = tx.send(Err("o agente mandou uma mensagem grande demais".into())).await;
                return;
            }
            Ok(_) => {}
        }
        // linha que não é JSON (aviso solto no stdout) é ignorada
        if let Ok(v) = serde_json::from_slice::<Value>(&line) {
            if tx.send(Ok(v)).await.is_err() {
                return;
            }
        }
    }
}

fn text_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

impl Session {
    /// Abre o agente em `root`, continua `previous` se ele souber, e confirma o modo que pergunta antes de agir.
    pub async fn open(launch: &Launch, root: &Path, previous: Option<&str>) -> Result<Session, String> {
        Self::open_with(launch, root, previous, &OpenOptions::default()).await
    }

    /// Como [`open`](Self::open), com servidores MCP e escolha de modelo.
    pub async fn open_with(launch: &Launch, root: &Path, previous: Option<&str>, opts: &OpenOptions) -> Result<Session, String> {
        orion_ai::rede::exigir_online("o agente de código").map_err(|e| e.to_string())?;
        match tokio::time::timeout(OPEN_TIMEOUT, Self::handshake(launch, root, previous, opts)).await {
            Ok(r) => r,
            Err(_) => Err(format!("{} não respondeu a tempo", launch.agent.label)),
        }
    }

    async fn handshake(launch: &Launch, root: &Path, previous: Option<&str>, opts: &OpenOptions) -> Result<Session, String> {
        let agent = launch.agent;
        let mut cmd = Command::new(&launch.program);
        cmd.args(&launch.args).current_dir(root).env_clear();
        for (k, v) in std::env::vars_os() {
            if passes_to_agent(&k.to_string_lossy()) {
                cmd.env(k, v);
            }
        }
        cmd.envs(agent.env.iter().copied()).env("PYTHONUTF8", "1").env("NO_BROWSER", "1");
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = cmd.spawn().map_err(|e| format!("não consegui abrir {}: {e}", agent.label))?;
        let (stdin, stdout, err) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let process = Process(child);
        let (Some(stdin), Some(stdout), Some(mut err)) = (stdin, stdout, err) else { return Err("sem canal com o agente".into()) };
        let (tx, lines) = mpsc::channel(256);
        tokio::spawn(read_lines(stdout, tx));
        let stderr = Arc::new(parking_lot::Mutex::new(String::new()));
        let tail = stderr.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            while let Ok(n) = err.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                let mut t = tail.lock();
                t.push_str(&String::from_utf8_lossy(&buf[..n]));
                let extra = t.chars().count().saturating_sub(2000);
                if extra > 0 {
                    *t = t.chars().skip(extra).collect();
                }
            }
        });
        let mut s = Session {
            _process: process,
            stdin,
            lines,
            stderr,
            next_id: 1,
            prompt_id: None,
            agent,
            id: String::new(),
            root: root.to_path_buf(),
            resumed: false,
            models: vec![],
            model: None,
            mode: agent.safe_mode,
            tools: HashMap::new(),
        };
        // sem `fs` nem `terminal`: o agente usa as próprias ferramentas, que pedem permissão
        let hello = s
            .request("initialize", json!({"protocolVersion": PROTOCOL, "clientCapabilities": {}, "clientInfo": {"name": "orion", "title": "Orion", "version": env!("CARGO_PKG_VERSION")}}))
            .await?;
        if hello["protocolVersion"].as_i64() != Some(PROTOCOL) {
            return Err(format!("{} fala outra versão do ACP ({}); o Orion fala a {PROTOCOL}", agent.label, hello["protocolVersion"]));
        }
        let mut params = json!({"cwd": root.to_string_lossy(), "mcpServers": opts.mcp_servers});
        if agent.id == "claude" {
            params["_meta"] = claude_meta();
        }
        let mut opened = None;
        if let Some(prev) = previous {
            let caps = &hello["agentCapabilities"];
            let method = if caps["sessionCapabilities"]["resume"].is_object() {
                Some("session/resume")
            } else if caps["loadSession"] == true {
                Some("session/load")
            } else {
                None
            };
            if let Some(method) = method {
                let mut p = params.clone();
                p["sessionId"] = json!(prev);
                // sessão apagada ou de outra versão: começa outra, com a conversa como contexto.
                // `session/load` repete o histórico em avisos, que `request` descarta
                if let Ok(r) = s.request(method, p).await {
                    s.id = prev.to_string();
                    s.resumed = true;
                    opened = Some(r);
                }
            }
        }
        let opened = match opened {
            Some(r) => r,
            None => {
                let r = s.request("session/new", params).await?;
                s.id = text_of(&r, "sessionId").to_string();
                if s.id.is_empty() {
                    return Err(format!("{} não abriu a sessão", agent.label));
                }
                r
            }
        };
        // Fecha em vez de seguir: sem o modo que pergunta, as Aprovações do Orion não valeriam nada.
        let offered = |id: &str| opened["modes"]["availableModes"].as_array().is_some_and(|m| m.iter().any(|m| m["id"] == id));
        s.mode = opts.modes.iter().copied().find(|m| offered(m)).unwrap_or(agent.safe_mode);
        if !offered(s.mode) {
            return Err(format!("{} não ofereceu o modo que pergunta antes de agir (\"{}\"); não abri a conversa", agent.label, agent.safe_mode));
        }
        let id = s.id.clone();
        s.request("session/set_mode", json!({"sessionId": id.clone(), "modeId": s.mode}))
            .await
            .map_err(|e| format!("{} não aceitou o modo {}: {e}", agent.label, s.mode))?;
        // modelo: o pedido ou o mais rápido oferecido. Falhar aqui não fecha a sessão (risco do plano: nem todo
        // agente troca o modelo pelo ACP; fica o da configuração dele)
        s.models = opened["models"]["availableModels"].as_array().map(|m| m.iter().filter_map(|x| x["modelId"].as_str().map(str::to_string)).collect()).unwrap_or_default();
        s.model = opened["models"]["currentModelId"].as_str().map(str::to_string);
        let want = if !opts.model.is_empty() { Some(opts.model.clone()).filter(|m| s.models.contains(m)) } else if opts.fastest { fastest_model(&s.models) } else { None };
        if let Some(m) = want.filter(|m| s.model.as_deref() != Some(m.as_str())) {
            if s.request("session/set_model", json!({"sessionId": id, "modelId": m.clone()})).await.is_ok() {
                s.model = Some(m);
            }
        }
        Ok(s)
    }

    async fn send(&mut self, msg: Value) -> Result<(), String> {
        let mut line = msg.to_string();
        line.push('\n');
        let sent = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.flush().await
        }
        .await;
        sent.map_err(|_| self.gone())
    }

    /// Mensagem para quando o agente some, com o fim do que ele escreveu no stderr (sem segredo).
    fn gone(&self) -> String {
        let tail = self.stderr.lock().trim().to_string();
        let tail: String = tail.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
        let tail = match orion_policy::redact(&json!(tail), 400) {
            Value::String(t) => t,
            _ => String::new(),
        };
        if tail.is_empty() { format!("{} fechou no meio da conversa", self.agent.label) } else { format!("{} fechou no meio da conversa: {tail}", self.agent.label) }
    }

    async fn recv(&mut self) -> Result<Value, String> {
        match self.lines.recv().await {
            Some(r) => r,
            None => Err(self.gone()),
        }
    }

    /// Como [`recv`](Self::recv), conferindo `gate` a cada mensagem e a cada meio segundo de silêncio.
    async fn recv_watched(&mut self, gate: &(dyn Fn() -> Result<(), String> + Send + Sync)) -> Result<Value, String> {
        let start = std::time::Instant::now();
        loop {
            gate()?;
            match tokio::time::timeout(Duration::from_millis(500), self.lines.recv()).await {
                Ok(Some(r)) => return r,
                Ok(None) => return Err(self.gone()),
                Err(_) if start.elapsed() > IDLE_TIMEOUT => return Err(format!("{} ficou {} minutos sem responder", self.agent.label, IDLE_TIMEOUT.as_secs() / 60)),
                Err(_) => {}
            }
        }
    }

    fn rpc_error(&self, e: &Value) -> String {
        if e["code"].as_i64() == Some(-32000) {
            return format!("{} precisa de login. Rode `{}` no terminal, entre com a sua conta e tente de novo.", self.agent.label, self.agent.login);
        }
        let msg = match orion_policy::redact(&json!(text_of(e, "message")), 400) {
            Value::String(t) if !t.is_empty() => t,
            _ => "erro sem descrição".into(),
        };
        format!("{}: {msg}", self.agent.label)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await?;
        loop {
            let msg = self.recv().await?;
            if msg.get("method").is_some() {
                // antes do pedido da pessoa, nada que o agente peça é atendido
                if let Some(rid) = msg.get("id") {
                    self.refuse(rid.clone(), &msg).await?;
                }
                continue;
            }
            if msg["id"].as_i64() == Some(id) {
                return match msg.get("error").filter(|e| !e.is_null()) {
                    Some(e) => Err(self.rpc_error(e)),
                    None => Ok(msg["result"].clone()),
                };
            }
        }
    }

    async fn refuse(&mut self, id: Value, msg: &Value) -> Result<(), String> {
        let answer = if msg["method"] == "session/request_permission" {
            json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": {"outcome": "cancelled"}}})
        } else {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}})
        };
        self.send(answer).await
    }

    /// Manda o pedido; as respostas saem por [`next`](Self::next).
    pub async fn prompt(&mut self, text: &str) -> Result<(), String> {
        let id = self.next_id;
        self.next_id += 1;
        self.prompt_id = Some(id);
        let session = self.id.clone();
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt", "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}})).await
    }

    /// Próximo acontecimento do turno. Erro encerra a sessão. `gate` diz se o agente ainda pode rodar (modo
    /// pânico, ferramentas desligadas): o erro dele corta o turno na hora.
    pub async fn next(&mut self, gate: &(dyn Fn() -> Result<(), String> + Send + Sync)) -> Result<Event, String> {
        loop {
            let msg = self.recv_watched(gate).await?;
            match (msg["method"].as_str(), msg.get("id").filter(|i| !i.is_null())) {
                (Some("session/request_permission"), Some(id)) if msg["params"]["sessionId"] == self.id.as_str() => {
                    let call = &msg["params"]["toolCall"];
                    let key = text_of(call, "toolCallId").to_string();
                    let tool = self.remember(&key, call);
                    let options = msg["params"]["options"].as_array().cloned().unwrap_or_default();
                    return Ok(Event::Permission(PermissionRequest { rpc_id: id.clone(), tool, options }));
                }
                (Some(_), Some(id)) => self.refuse(id.clone(), &msg).await?,
                (Some("session/update"), None) if msg["params"]["sessionId"] == self.id.as_str() => {
                    if let Some(ev) = self.update(&msg["params"]["update"])? {
                        return Ok(ev);
                    }
                }
                (Some(_), None) => {}
                (None, Some(id)) if id.as_i64().is_some() && id.as_i64() == self.prompt_id => {
                    self.prompt_id = None;
                    return match msg.get("error").filter(|e| !e.is_null()) {
                        Some(e) => Err(self.rpc_error(e)),
                        None => Ok(Event::End(text_of(&msg["result"], "stopReason").to_string())),
                    };
                }
                (None, _) => {}
            }
        }
    }

    fn update(&mut self, u: &Value) -> Result<Option<Event>, String> {
        match text_of(u, "sessionUpdate") {
            "agent_message_chunk" => {
                let t = text_of(&u["content"], "text");
                Ok((!t.is_empty()).then(|| Event::Text(t.to_string())))
            }
            "tool_call" | "tool_call_update" => {
                let key = text_of(u, "toolCallId").to_string();
                let known = self.tools.contains_key(&key);
                let tool = self.remember(&key, u);
                let state = tool.get("status").and_then(Value::as_str).unwrap_or("pending");
                // o meio do caminho (saída parcial) não vira linha nova na tela
                if known && !matches!(state, "completed" | "failed") && u.get("title").is_none_or(Value::is_null) {
                    return Ok(None);
                }
                Ok(Some(Event::Tool(tool_view(&key, &tool, state))))
            }
            "current_mode_update" => self.check_mode(text_of(u, "currentModeId")).map(|_| None),
            "config_option_update" => {
                let options = u["configOptions"].as_array().cloned().unwrap_or_default();
                match options.iter().find(|o| o["category"] == "mode").and_then(|o| o["currentValue"].as_str()) {
                    Some(mode) => self.check_mode(mode).map(|_| None),
                    None => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    fn check_mode(&self, mode: &str) -> Result<(), String> {
        if mode == self.mode {
            return Ok(());
        }
        Err(format!("{} saiu do modo que pergunta antes de agir; encerrei a conversa com ele", self.agent.label))
    }

    /// Junta o que chegou ao que já se sabia da ferramenta (campo ausente ou nulo não apaga).
    fn remember(&mut self, key: &str, v: &Value) -> Map<String, Value> {
        if self.tools.len() >= MAX_TOOLS && !self.tools.contains_key(key) {
            self.tools.clear();
        }
        let tool = self.tools.entry(key.to_string()).or_default();
        for (k, v) in v.as_object().into_iter().flatten().filter(|(k, v)| !v.is_null() && *k != "sessionUpdate") {
            tool.insert(k.clone(), v.clone());
        }
        tool.clone()
    }

    /// Responde a um pedido de permissão. `allow` só vale com uma opção "desta vez"; sem ela, a resposta é não.
    pub async fn answer(&mut self, req: &PermissionRequest, allow: bool) -> Result<(), String> {
        let outcome = match req.option(if allow { "allow_once" } else { "reject_once" }) {
            Some(o) => json!({"outcome": "selected", "optionId": o["optionId"]}),
            None => json!({"outcome": "cancelled"}),
        };
        self.send(json!({"jsonrpc": "2.0", "id": req.rpc_id, "result": {"outcome": outcome}})).await
    }

    /// Avisa o agente que o turno acabou por decisão da pessoa. Quem chama descarta a sessão em seguida.
    pub async fn cancel(&mut self, pending: Option<&PermissionRequest>) {
        if let Some(p) = pending {
            let _ = self.send(json!({"jsonrpc": "2.0", "id": p.rpc_id, "result": {"outcome": {"outcome": "cancelled"}}})).await;
        }
        let session = self.id.clone();
        let _ = self.send(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": session}})).await;
    }
}

/// Opções do Claude Code: sem as configurações da pessoa e do projeto, para uma regra "sempre permitir" ou um
/// gancho de lá não passar por fora das Aprovações. O `CLAUDE.md` deixa de entrar sozinho, então é pedido.
fn claude_meta() -> Value {
    json!({
        "claudeCode": {"options": {"settingSources": [], "allowDangerouslySkipPermissions": false}},
        "systemPrompt": {"append": "Se o projeto tiver CLAUDE.md ou AGENTS.md na raiz, leia antes de mudar qualquer arquivo e siga o que ele diz."}
    })
}

fn tool_view(key: &str, tool: &Map<String, Value>, state: &str) -> Value {
    let get = |k: &str| tool.get(k).and_then(Value::as_str).unwrap_or("");
    let label = match get("kind") {
        "read" => "Ler",
        "edit" => "Editar",
        "delete" => "Apagar",
        "move" => "Mover",
        "search" => "Buscar",
        "execute" => "Comando",
        "think" => "Pensar",
        "fetch" => "Web",
        _ => "Ferramenta",
    };
    let title: String = get("title").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(240).collect();
    let title = match orion_policy::redact(&json!(title), 300) {
        Value::String(t) => t,
        _ => String::new(),
    };
    json!({"name": "agente_de_codigo", "call_id": key, "label": label, "summary": title, "state": state})
}

/// O que um pedido de permissão vira para a política.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Vai à política com estes argumentos, que são tudo o que o cartão mostra.
    Tool { name: &'static str, args: Value },
    /// Recusado sem perguntar, com o motivo.
    Refuse(String),
}

pub const TOOL_EDIT: &str = "agente_codigo_editar";
pub const TOOL_COMMAND: &str = "agente_codigo_comando";
pub const TOOL_OTHER: &str = "agente_codigo_outro";

/// As três classes de pedido, para a política. `outro` confirma sempre, mesmo com a autorização persistente.
pub fn tool_specs() -> Vec<orion_policy::ToolSpec> {
    use orion_policy::{Risk, ToolSpec};
    let mut other = ToolSpec::new(TOOL_OTHER, Risk::Exec);
    other.always_confirm = true;
    vec![ToolSpec::new(TOOL_EDIT, Risk::Exec).path("path"), ToolSpec::new(TOOL_COMMAND, Risk::Exec).cmd("comando"), other]
}

/// Texto em pedaços que o cartão mostra inteiros, de preferência quebrando em fim de linha.
fn chunks(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut size = 0;
    for line in text.split_inclusive('\n') {
        let len = line.chars().count();
        if size > 0 && size + len > CHUNK {
            out.push(String::new());
            size = 0;
        }
        for c in line.chars() {
            if size == CHUNK {
                out.push(String::new());
                size = 0;
            }
            out.last_mut().expect("há sempre um pedaço").push(c);
            size += 1;
        }
    }
    out.retain(|c| !c.is_empty());
    out
}

impl PermissionRequest {
    fn option(&self, kind: &str) -> Option<&Value> {
        self.options.iter().find(|o| o["kind"] == kind && o["optionId"].is_string())
    }

    fn field(&self, k: &str) -> &str {
        self.tool.get(k).and_then(Value::as_str).unwrap_or("")
    }

    /// Classifica pelo conteúdo do pedido, nunca pelo título, que é texto livre do agente. O que não dá para
    /// mostrar inteiro é recusado (REGRAS.md: só se aprova o que se vê inteiro).
    pub fn ask(&self, agent: &AgentSpec, root: &Path) -> Ask {
        if self.option("allow_once").is_none() {
            return Ask::Refuse("o agente não ofereceu permitir só desta vez".into());
        }
        let raw = self.tool.get("rawInput").cloned().unwrap_or(Value::Null);
        let content = self.tool.get("content").and_then(Value::as_array).cloned().unwrap_or_default();
        let diffs: Vec<&Value> = content.iter().filter(|c| c["type"] == "diff").collect();
        // um pedido que traz comando nunca é tratado como edição, mesmo que mostre um diff junto
        if raw.get("command").is_none() && (!diffs.is_empty() || self.field("kind") == "edit") {
            return self.ask_edit(agent, root, &raw, &diffs);
        }
        if let Some(command) = plain_command(&raw) {
            let folder = Some(text_of(&raw, "cwd")).filter(|c| !c.is_empty()).map(str::to_string).unwrap_or_else(|| root.to_string_lossy().into_owned());
            return Ask::Tool { name: TOOL_COMMAND, args: json!({"agente": agent.label, "comando": command, "pasta": folder}) };
        }
        let mut detail = String::new();
        if !raw.is_null() {
            detail.push_str(&serde_json::to_string_pretty(&raw).unwrap_or_default());
        }
        for t in content.iter().filter_map(|c| c["content"]["text"].as_str()) {
            detail.push('\n');
            detail.push_str(t);
        }
        for p in self.locations() {
            detail.push('\n');
            detail.push_str(&p);
        }
        if detail.trim().is_empty() {
            return Ask::Refuse("o agente não disse o que quer fazer".into());
        }
        self.detailed(TOOL_OTHER, json!({"agente": agent.label, "acao": self.field("title"), "opcao": self.option("allow_once").map(|o| o["name"].clone())}), detail.trim())
    }

    fn locations(&self) -> Vec<String> {
        self.tool.get("locations").and_then(Value::as_array).into_iter().flatten().filter_map(|l| l["path"].as_str()).map(str::to_string).collect()
    }

    fn ask_edit(&self, agent: &AgentSpec, root: &Path, raw: &Value, diffs: &[&Value]) -> Ask {
        let place = |p: &str| {
            let p = Path::new(p);
            let full = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
            orion_policy::paths::norm(&full.to_string_lossy())
        };
        let base = orion_policy::paths::norm(&root.to_string_lossy());
        let shown: Vec<String> = diffs.iter().map(|d| place(text_of(d, "path"))).collect();
        let mut paths = shown.clone();
        paths.extend(self.locations().iter().map(|p| place(p)));
        // o caminho que a ferramenta recebeu vale tanto quanto o que o agente anuncia
        paths.extend(["file_path", "path", "notebook_path"].iter().map(|k| text_of(raw, k)).filter(|p| !p.is_empty()).map(place));
        paths.sort();
        paths.dedup();
        if let Some(out) = paths.iter().find(|p| !Path::new(p).starts_with(&base)) {
            return Ask::Refuse(format!("{out} fica fora da pasta do projeto"));
        }
        if diffs.is_empty() {
            return Ask::Refuse("o agente não mostrou a mudança".into());
        }
        if let Some(hidden) = paths.iter().find(|p| !shown.contains(p)) {
            return Ask::Refuse(format!("o agente não mostrou a mudança em {hidden}"));
        }
        let mut detail = String::new();
        for (d, path) in diffs.iter().zip(&shown) {
            let (old, new) = (text_of(d, "oldText"), text_of(d, "newText"));
            let name = Path::new(path).strip_prefix(&base).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.clone());
            let diff = similar::TextDiff::from_lines(old, new);
            detail.push_str(&format!("{} {name}\n{}\n", if d["oldText"].is_null() { "+++" } else { "***" }, diff.unified_diff().context_radius(3)));
        }
        // vários arquivos num pedido só: a política confere um caminho, então este confirma sempre
        if paths.len() > 1 {
            return self.detailed(TOOL_OTHER, json!({"agente": agent.label, "acao": "editar arquivos", "arquivos": paths}), &detail);
        }
        self.detailed(TOOL_EDIT, json!({"agente": agent.label, "path": paths[0]}), &detail)
    }

    fn detailed(&self, name: &'static str, mut args: Value, detail: &str) -> Ask {
        if detail.chars().count() > MAX_DETAIL {
            return Ask::Refuse("o pedido é grande demais para conferir num cartão; peça em partes menores".into());
        }
        args["detalhe"] = json!(chunks(detail));
        Ask::Tool { name, args }
    }
}

/// Comando de shell simples: só quando o pedido não traz mais nada que mude o que ele faz (rede, permissões).
fn plain_command(raw: &Value) -> Option<String> {
    let o = raw.as_object()?;
    if o.keys().any(|k| !matches!(k.as_str(), "command" | "cwd" | "description" | "timeout")) {
        return None;
    }
    match o.get("command")? {
        Value::String(c) if !c.trim().is_empty() => Some(c.clone()),
        Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_string) => Some(Value::Array(a.clone()).to_string()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "acp_tests.rs"]
mod tests;
