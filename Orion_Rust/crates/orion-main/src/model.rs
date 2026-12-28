//! Estado e regras da janela principal, sem interface.

use serde_json::Value;

// ---------- Face ID (ilha) ----------

/// Fase da ilha (REGRAS.md: o Face ID é opt-in, só vale na janela nativa e a senha continua como alternativa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Pílula discreta: Face ID disponível.
    Standby,
    /// Câmera ligada, lendo o rosto.
    Reading,
    Success,
    Error,
}

impl Phase {
    /// Classe CSS da fase; o tamanho de cada uma fica em `main.css`.
    pub fn class(self) -> &'static str {
        match self {
            Phase::Standby => "standby",
            Phase::Reading => "reading",
            Phase::Success => "success",
            Phase::Error => "error",
        }
    }
}

/// O que a câmera está vendo enquanto lê.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    Starting,
    NoFace,
    LowLight,
    Reading,
}

/// Por que o Face ID não deu certo; em todos os casos a senha continua valendo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Inactive,
    Locked,
    NoCamera,
    LowLight,
    NotRecognized,
    Other(String),
}

impl Failure {
    pub fn from_key(key: &str, detail: &str) -> Self {
        match key {
            "inactive" => Failure::Inactive,
            "locked" => Failure::Locked,
            "no_camera" => Failure::NoCamera,
            "low_light" => Failure::LowLight,
            "not_recognized" => Failure::NotRecognized,
            _ => Failure::Other(detail.to_string()),
        }
    }

    /// Texto da ilha (pt-BR ou en).
    pub fn message(&self, en: bool) -> String {
        let (pt, e) = match self {
            Failure::Inactive => ("Face ID desligado. Use a senha.", "Face ID is off. Use your password."),
            Failure::Locked => ("Face ID travado. Entre com a senha.", "Face ID is locked. Sign in with your password."),
            Failure::NoCamera => ("Sem câmera. Use a senha.", "No camera. Use your password."),
            Failure::LowLight => ("Pouca luz. Use a senha.", "Too dark. Use your password."),
            Failure::NotRecognized => ("Não reconheci. Use a senha.", "Not recognized. Use your password."),
            Failure::Other(d) => return d.clone(),
        };
        (if en { e } else { pt }).to_string()
    }
}

/// Resultado de um passo da leitura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaceEvent {
    Searching(Hint),
    LoggedIn,
    Failed(Failure),
}

/// Lê a resposta do núcleo a `face_passo`: `{"event":"searching","hint":"no_face"}`, `{"event":"logged_in"}`
/// ou `{"event":"failed","failure":"not_recognized","detail":"…"}`. Resposta desconhecida conta como falha.
pub fn parse_face_event(v: &Value) -> FaceEvent {
    match v["event"].as_str() {
        Some("searching") => FaceEvent::Searching(match v["hint"].as_str() {
            Some("no_face") => Hint::NoFace,
            Some("low_light") => Hint::LowLight,
            Some("reading") => Hint::Reading,
            _ => Hint::Starting,
        }),
        Some("logged_in") => FaceEvent::LoggedIn,
        _ => FaceEvent::Failed(Failure::from_key(v["failure"].as_str().unwrap_or(""), v["detail"].as_str().unwrap_or("Face ID indisponível."))),
    }
}

impl Hint {
    pub fn text(self, en: bool) -> &'static str {
        match (self, en) {
            (Hint::Starting, false) => "Ligando a câmera…",
            (Hint::Starting, true) => "Starting the camera…",
            (Hint::NoFace, false) => "Olhe para a câmera",
            (Hint::NoFace, true) => "Look at the camera",
            (Hint::LowLight, false) => "Pouca luz",
            (Hint::LowLight, true) => "Low light",
            (Hint::Reading, false) => "Lendo o rosto…",
            (Hint::Reading, true) => "Reading your face…",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceState {
    pub phase: Phase,
    pub hint: Hint,
    pub failure: Option<Failure>,
    /// Geração da leitura: passos de leituras canceladas ou antigas são ignorados.
    pub generation: u64,
}

impl Default for FaceState {
    fn default() -> Self {
        Self { phase: Phase::Standby, hint: Hint::Starting, failure: None, generation: 0 }
    }
}

impl FaceState {
    pub fn busy(&self) -> bool {
        self.phase == Phase::Reading
    }

    /// Começa uma leitura nova e devolve a geração dela. Já lendo, não começa outra.
    pub fn begin(&mut self) -> Option<u64> {
        if self.busy() || self.phase == Phase::Success {
            return None;
        }
        self.generation += 1;
        self.phase = Phase::Reading;
        self.hint = Hint::Starting;
        self.failure = None;
        Some(self.generation)
    }

    /// Cancela a leitura (toque na ilha lendo): volta à pílula e invalida os passos em voo.
    pub fn cancel(&mut self) {
        if self.busy() {
            self.generation += 1;
            self.phase = Phase::Standby;
        }
    }

    /// Aplica o resultado de um passo da leitura `generation`; devolve `true` se mudou algo.
    pub fn apply(&mut self, generation: u64, ev: FaceEvent) -> bool {
        if generation != self.generation || !self.busy() {
            return false;
        }
        match ev {
            FaceEvent::Searching(h) => self.hint = h,
            FaceEvent::LoggedIn => self.phase = Phase::Success,
            FaceEvent::Failed(f) => {
                self.failure = Some(f);
                self.phase = Phase::Error;
            }
        }
        true
    }

    /// Título e linha de baixo da ilha (pt-BR ou en); `who` é o usuário, para a saudação do sucesso.
    pub fn texts(&self, who: &str, en: bool) -> (String, String) {
        let t = |pt: &str, e: &str| if en { e.to_string() } else { pt.to_string() };
        match self.phase {
            Phase::Standby => ("Face ID".into(), String::new()),
            Phase::Reading => ("Face ID".into(), self.hint.text(en).to_string()),
            Phase::Success => (if who.is_empty() { t("Pronto", "Done") } else { format!("{} {who}", t("Olá,", "Hi,")) }, t("Rosto reconhecido", "Face recognized")),
            Phase::Error => (t("Não deu certo", "Didn't work"), self.failure.as_ref().map(|f| f.message(en)).unwrap_or_default()),
        }
    }

    /// Fim do brilho de sucesso: a ilha volta à pílula (e some fora da entrada) quando a janela segue para a Home.
    pub fn finish(&mut self) {
        if self.phase == Phase::Success {
            self.phase = Phase::Standby;
        }
    }

    /// Fim do aviso de erro: volta à pílula (só se a leitura ainda for a mesma).
    pub fn collapse(&mut self, generation: u64) {
        if generation == self.generation && self.phase == Phase::Error {
            self.phase = Phase::Standby;
        }
    }
}

// ---------- conversas ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conv {
    pub id: String,
    pub title: String,
    /// `"Hoje"`, `"Ontem"`, `"7 dias"` ou `"Mais antigos"`.
    pub day: String,
    pub pinned: bool,
}

pub const DAYS: [&str; 4] = ["Hoje", "Ontem", "7 dias", "Mais antigos"];

/// Recentes em grupos: fixadas primeiro, depois por dia. Grupos vazios não aparecem.
pub fn group_recents(convs: &[Conv]) -> Vec<(&'static str, Vec<&Conv>)> {
    let mut out = vec![("Fixadas", convs.iter().filter(|c| c.pinned).collect::<Vec<_>>())];
    for d in DAYS {
        out.push((d, convs.iter().filter(|c| !c.pinned && c.day == d).collect()));
    }
    out.retain(|(_, v)| !v.is_empty());
    out
}

pub fn greeting(hour: u32, en: bool) -> &'static str {
    match (hour, en) {
        (5..=11, false) => "Bom dia",
        (12..=17, false) => "Boa tarde",
        (_, false) => "Boa noite",
        (5..=11, true) => "Good morning",
        (12..=17, true) => "Good afternoon",
        (_, true) => "Good evening",
    }
}

// ---------- mensagens ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub detail: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// `None` = aguardando; `Some(true)` = aprovada; `Some(false)` = negada.
    pub decision: Option<bool>,
    /// Revisão antes do commit (F11.06), quando o pedido faz um `git commit`.
    pub review: Option<Review>,
    /// Pedido de um agente de código (ACP): o cartão mostra o comando ou a mudança inteira.
    pub code: Option<CodeAsk>,
}

/// O que um agente de código pede para fazer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeAsk {
    pub agent: String,
    /// `command`, `edit`, `vault` (plano de reorganização do vault, F06.25) ou `other`.
    pub kind: String,
    /// Pasta do comando, arquivo da edição ou descrição do pedido.
    pub target: String,
    pub full: String,
    /// O texto não coube inteiro: só dá para negar.
    pub truncated: bool,
}

impl CodeAsk {
    fn from_json(v: &Value) -> Option<Self> {
        let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
        v.is_object().then(|| Self { agent: t("agent"), kind: t("kind"), target: t("target"), full: t("full"), truncated: v["truncated"].as_bool() == Some(true) })
    }

    pub fn title(&self, en: bool) -> String {
        match (self.kind.as_str(), en) {
            ("command", false) => format!("{} quer rodar um comando", self.agent),
            ("command", true) => format!("{} wants to run a command", self.agent),
            ("edit", false) => format!("{} quer mudar um arquivo", self.agent),
            ("edit", true) => format!("{} wants to change a file", self.agent),
            ("vault", false) => "Reorganizar o vault".to_string(),
            ("vault", true) => "Reorganize the vault".to_string(),
            (_, false) => format!("{} pede permissão", self.agent),
            (_, true) => format!("{} asks for permission", self.agent),
        }
    }
}

/// Revisão local do que o commit vai levar: resumo e os achados mais graves primeiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// `confirmar` (crítico), `atencao` (alto) ou `ok`.
    pub verdict: String,
    pub summary: String,
    pub items: Vec<ReviewItem>,
    /// Achados além dos mostrados.
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    /// `critico`, `alto` ou `aviso`.
    pub severity: String,
    pub place: String,
    pub text: String,
}

impl Review {
    pub fn from_json(v: &Value) -> Option<Self> {
        let o = v.as_object()?;
        let txt = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let items = o
            .get("items")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|i| ReviewItem {
                        severity: i["severity"].as_str().unwrap_or("aviso").into(),
                        place: i["place"].as_str().unwrap_or("").into(),
                        text: i["text"].as_str().unwrap_or("").into(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Review { verdict: txt("verdict"), summary: txt("summary"), items, more: o.get("more").and_then(Value::as_u64).unwrap_or(0) as usize })
    }
}

/// Pedido de confirmação do núcleo: só há provedores que treinam e o conteúdo é privado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateAsk {
    /// Texto do pedido, reenviado se a pessoa confirmar.
    pub text: String,
    pub decision: Option<bool>,
}

/// Arquivo já enviado ao núcleo, esperando o próximo pedido (`kind`: `documento`, `imagem` ou `audio`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub kind: String,
}

impl Attachment {
    /// Resposta de `anexar`: `{id,name,kind}`; `null` (seletor cancelado) ou sem id não vira anexo.
    pub fn from_json(v: &Value) -> Option<Self> {
        let id = v["id"].as_str().filter(|i| !i.is_empty())?;
        Some(Self { id: id.into(), name: v["name"].as_str().unwrap_or("").into(), kind: v["kind"].as_str().unwrap_or("documento").into() })
    }
}

/// Separa os ids dos anexos em documentos/áudios e imagens, como o `/chat` espera.
pub fn split_attachments(a: &[Attachment]) -> (Vec<String>, Vec<String>) {
    let (img, docs): (Vec<&Attachment>, Vec<&Attachment>) = a.iter().partition(|x| x.kind == "imagem");
    (docs.into_iter().map(|x| x.id.clone()).collect(), img.into_iter().map(|x| x.id.clone()).collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub text: String,
    pub tools: Vec<Tool>,
    pub approval: Option<Approval>,
    pub private: Option<PrivateAsk>,
    /// Modelo que respondeu, como o núcleo informou (vazio se não informou).
    pub model: String,
    /// Interfaces de MCP App que as ferramentas do turno mostraram (F19.04), por id.
    pub apps: Vec<String>,
}

impl Message {
    pub fn user(text: &str) -> Self {
        Self { role: Role::User, text: text.to_string(), tools: vec![], approval: None, private: None, model: String::new(), apps: vec![] }
    }

    /// Resposta do núcleo a `enviar`: `{"text":"…","tools":[{"name","detail"}],"approval":{"id","title","detail"},"private_confirm":bool}`.
    /// `asked` é o pedido da pessoa, guardado para reenviar se ela confirmar o envio privado.
    pub fn from_reply(v: &Value, asked: &str) -> Self {
        let private = (v["private_confirm"].as_bool() == Some(true)).then(|| PrivateAsk { text: asked.to_string(), decision: None });
        Self { role: Role::Assistant, private, ..Self::from_json(v) }
    }

    /// Mensagem de erro do lado da janela (sem ferramentas nem aprovação).
    pub fn error(text: String) -> Self {
        Self { role: Role::Assistant, text, tools: vec![], approval: None, private: None, model: String::new(), apps: vec![] }
    }

    /// Mensagem do histórico: como a resposta, com `"role":"user"` para as do usuário.
    pub fn from_json(v: &Value) -> Self {
        let tools = v["tools"]
            .as_array()
            .map(|a| a.iter().map(|t| Tool { name: t["name"].as_str().unwrap_or("").into(), detail: t["detail"].as_str().unwrap_or("").into(), done: true }).collect())
            .unwrap_or_default();
        let approval = v.get("approval").filter(|a| a.is_object()).map(|a| Approval {
            id: a["id"].as_str().unwrap_or("").into(),
            title: a["title"].as_str().unwrap_or("").into(),
            detail: a["detail"].as_str().unwrap_or("").into(),
            decision: None,
            review: Review::from_json(&a["review"]),
            code: CodeAsk::from_json(&a["code"]),
        });
        let role = if v["role"].as_str() == Some("user") { Role::User } else { Role::Assistant };
        let apps = v["apps"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).take(8).map(String::from).collect())
            .unwrap_or_default();
        Self { role, text: v["text"].as_str().unwrap_or("").into(), tools, approval, private: None, model: model_label(v["model"].as_str().unwrap_or("")), apps }
    }
}

/// Pedido em andamento: a conversa como a janela a conhecia ao enviar e, se era nova, o id real do núcleo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub id: String,
    pub real: Option<String>,
}

impl Turn {
    pub fn new(conv: &str) -> Self {
        Self { id: conv.to_string(), real: None }
    }

    /// O turno é da conversa `conv` (por qualquer um dos dois ids)?
    pub fn is(&self, conv: &str) -> bool {
        !conv.is_empty() && (self.id == conv || self.real.as_deref() == Some(conv))
    }
}

/// Id provisório de uma conversa nova. O núcleo guarda o par provisório → real enquanto está aberto, então
/// o id não pode se repetir nem depois de apagar conversas ou de reabrir a janela.
pub fn new_conv_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("novo-{ms}-{}", N.fetch_add(1, Ordering::Relaxed))
}

/// Texto do compositor pronto para enviar: sem espaços nas pontas e nunca vazio.
pub fn sendable(draft: &str) -> Option<String> {
    let t = draft.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Divide o texto em trechos `(negrito, texto)` pelos pares de `**`. Marca sem par fica como texto.
pub fn bold_spans(text: &str) -> Vec<(bool, String)> {
    let parts: Vec<&str> = text.split("**").collect();
    let paired = parts.len() % 2 == 1;
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() {
            continue;
        }
        let bold = i % 2 == 1 && (paired || i + 1 < parts.len());
        out.push((bold, p.to_string()));
    }
    if !paired {
        // número par de partes: o último `**` não fechou, então o final volta a ser texto simples
        if let Some(last) = out.last_mut() {
            last.0 = false;
        }
    }
    out
}

/// Nome do modelo para mostrar sob a resposta: `assinatura:claude` vira "Claude (assinatura)", `assinatura:claude:opus-5-5`
/// vira "Claude opus-5-5 (assinatura)"; o resto (o que o núcleo chama de tier ou modelo) fica como veio.
pub fn model_label(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(id) = raw.strip_prefix("agente:") {
        // o fluxo diz `agente:claude/acp`; o histórico, `agente:claude`
        let id = id.split('/').next().unwrap_or("");
        return CODE_AGENTS.iter().find(|(_, i)| *i == id).map_or_else(|| raw.to_string(), |(l, _)| l.to_string());
    }
    match raw.strip_prefix("assinatura:") {
        Some(rest) => {
            let mut p = rest.splitn(2, ':');
            let agente = p.next().unwrap_or("");
            let mut nome: String = agente.chars().take(1).flat_map(char::to_uppercase).chain(agente.chars().skip(1)).collect();
            if let Some(m) = p.next().filter(|m| !m.is_empty()) {
                nome = format!("{nome} {m}");
            }
            format!("{nome} (assinatura)")
        }
        None => raw.to_string(),
    }
}

/// Agentes de código do seletor (ACP): rótulo e id do núcleo.
pub const CODE_AGENTS: [(&str, &str); 3] = [("Claude Code", "claude"), ("Codex CLI", "codex"), ("Gemini (Antigravity)", "gemini")];

/// Agente de código escolhido no seletor, se for um.
pub fn code_agent(label: &str) -> Option<&'static str> {
    CODE_AGENTS.iter().find(|(l, _)| *l == label).map(|(_, id)| *id)
}

/// Escolha do seletor de modelo que vai ao núcleo: só Claude e Codex rodam pela CLI oficial da assinatura
/// (REGRAS.md: nada de API paga). Auto, Orion e Antigravity seguem a ordem das Configurações.
pub fn assinatura(label: &str, effort: usize) -> Option<Value> {
    const CLAUDE: [(&str, &str); 4] = [("Fable 5.2", "fable-5-2"), ("Opus 5.5", "opus-5-5"), ("Sonnet 5.5", "sonnet-5-5"), ("Haiku 5.5", "haiku-5-5")];
    const CODEX: [(&str, &str); 4] = [("GPT-6.2 Astra", "gpt-6.2-astra"), ("GPT-6.2 Sol", "gpt-6.2-sol"), ("GPT-6.1 Terra", "gpt-6.1-terra"), ("GPT-6 Luna", "gpt-6-luna")];
    let (agente, nome) = label.split_once(' ')?;
    let tabela: &[(&str, &str)] = match agente {
        "Claude" => &CLAUDE,
        "Codex" => &CODEX,
        _ => return None,
    };
    let modelo = tabela.iter().find(|(n, _)| *n == nome)?.1;
    let esforco = ["baixo", "medio", "alto"].get(effort).copied().unwrap_or("medio");
    Some(serde_json::json!({"agente": agente.to_lowercase(), "modelo": modelo, "esforco": esforco}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_do_modelo_sob_a_resposta() {
        assert_eq!(model_label("assinatura:claude"), "Claude (assinatura)");
        assert_eq!(model_label("assinatura:codex:gpt-6.2-sol"), "Codex gpt-6.2-sol (assinatura)");
        assert_eq!(model_label("groq/llama-4"), "groq/llama-4");
        assert_eq!(model_label(""), "");
        let m = Message::from_reply(&serde_json::json!({"text":"oi","model":"assinatura:claude"}), "x");
        assert_eq!(m.model, "Claude (assinatura)");
    }

    #[test]
    fn agente_de_codigo_tem_rotulo_proprio_e_nao_vira_assinatura() {
        for (label, id) in CODE_AGENTS {
            assert_eq!(code_agent(label), Some(id));
            assert!(assinatura(label, 1).is_none(), "{label}");
            assert_eq!(model_label(&format!("agente:{id}/acp")), label);
        }
        assert!(code_agent("Claude Opus 5.5").is_none());
        let m = Message::from_json(&serde_json::json!({"approval":{"id":"a","title":"t","code":{"agent":"Codex","kind":"command","target":"/p","full":"cargo test","truncated":false}}}));
        assert_eq!(m.approval.unwrap().code.unwrap().full, "cargo test");
    }

    #[test]
    fn seletor_de_modelo_vira_assinatura_so_para_claude_e_codex() {
        let a = assinatura("Claude Opus 5.5", 2).unwrap();
        assert_eq!(a, serde_json::json!({"agente":"claude","modelo":"opus-5-5","esforco":"alto"}));
        assert_eq!(assinatura("Codex GPT-6.2 Sol", 1).unwrap()["modelo"], "gpt-6.2-sol");
        assert!(assinatura("Auto", 1).is_none());
        assert!(assinatura("Orion", 1).is_none());
        assert!(assinatura("Antigravity Neon", 1).is_none());
    }
    use serde_json::json;

    fn conv(id: &str, day: &str, pinned: bool) -> Conv {
        Conv { id: id.into(), title: id.into(), day: day.into(), pinned }
    }

    #[test]
    fn recentes_agrupam_fixadas_primeiro_e_omitem_grupos_vazios() {
        let c = [conv("a", "Ontem", false), conv("b", "Hoje", true), conv("c", "Hoje", false)];
        let g = group_recents(&c);
        let nomes: Vec<_> = g.iter().map(|(n, _)| *n).collect();
        assert_eq!(nomes, ["Fixadas", "Hoje", "Ontem"]);
        assert_eq!(g[0].1[0].id, "b");
        assert_eq!(g[1].1[0].id, "c");
    }

    #[test]
    fn turno_reconhece_a_conversa_pelos_dois_ids() {
        let mut t = Turn::new("novo-1");
        assert!(t.is("novo-1") && !t.is("s9") && !t.is(""));
        t.real = Some("s9".into());
        assert!(t.is("s9") && t.is("novo-1"));
        assert!(!Turn::default().is(""), "sem conversa, nada é do turno");
    }

    #[test]
    fn conversa_nova_nunca_repete_o_id() {
        let ids: std::collections::HashSet<String> = (0..50).map(|_| new_conv_id()).collect();
        assert_eq!(ids.len(), 50);
        assert!(ids.iter().all(|i| i.starts_with("novo-")), "o núcleo reconhece a conversa nova por este começo");
    }

    #[test]
    fn saudacao_por_hora() {
        assert_eq!(greeting(8, false), "Bom dia");
        assert_eq!(greeting(15, false), "Boa tarde");
        assert_eq!(greeting(23, false), "Boa noite");
        assert_eq!(greeting(3, true), "Good evening");
    }

    #[test]
    fn evento_do_face_id() {
        assert_eq!(parse_face_event(&json!({"event":"searching","hint":"no_face"})), FaceEvent::Searching(Hint::NoFace));
        assert_eq!(parse_face_event(&json!({"event":"logged_in"})), FaceEvent::LoggedIn);
        assert_eq!(parse_face_event(&json!({"event":"failed","failure":"locked"})), FaceEvent::Failed(Failure::Locked));
        // resposta desconhecida nunca entra: vira falha
        assert!(matches!(parse_face_event(&json!({"event":"talvez"})), FaceEvent::Failed(_)));
        assert!(matches!(parse_face_event(&Value::Null), FaceEvent::Failed(_)));
    }

    #[test]
    fn leitura_segue_o_fluxo_e_ignora_passos_antigos() {
        let mut f = FaceState::default();
        let g1 = f.begin().unwrap();
        assert!(f.begin().is_none(), "já lendo: não abre outra leitura");
        assert!(f.apply(g1, FaceEvent::Searching(Hint::Reading)));
        assert_eq!(f.hint, Hint::Reading);
        f.cancel();
        assert_eq!(f.phase, Phase::Standby);
        // passo em voo da leitura cancelada chega tarde: não muda nada
        assert!(!f.apply(g1, FaceEvent::LoggedIn));
        assert_eq!(f.phase, Phase::Standby);
        let g2 = f.begin().unwrap();
        assert_ne!(g1, g2);
        assert!(f.apply(g2, FaceEvent::LoggedIn));
        assert_eq!(f.phase, Phase::Success);
        assert!(f.begin().is_none(), "sucesso não reabre a leitura");
        f.finish();
        assert_eq!(f.phase, Phase::Standby, "ao entrar a ilha volta à pílula");
    }

    #[test]
    fn erro_mostra_a_causa_e_volta_para_a_pilula() {
        let mut f = FaceState::default();
        let g = f.begin().unwrap();
        f.apply(g, FaceEvent::Failed(Failure::NotRecognized));
        assert_eq!(f.phase, Phase::Error);
        assert!(f.failure.as_ref().unwrap().message(false).contains("senha"));
        f.collapse(g + 1);
        assert_eq!(f.phase, Phase::Error, "geração diferente não fecha o aviso");
        f.collapse(g);
        assert_eq!(f.phase, Phase::Standby);
        assert!(f.begin().is_some(), "depois do erro dá para tentar de novo");
    }

    #[test]
    fn resposta_do_chat_com_ferramenta_e_aprovacao() {
        let m = Message::from_reply(&json!({"text":"Feito.","tools":[{"name":"vault.ler","detail":"Memória/Orion.md"}],"approval":{"id":"a1","title":"Gravar nota","detail":"Memória/Orion.md"}}), "oi");
        assert_eq!(m.role, Role::Assistant);
        assert_eq!(m.tools.len(), 1);
        assert_eq!(m.approval.as_ref().unwrap().decision, None);
        let vazio = Message::from_reply(&json!({"text":"Oi"}), "oi");
        assert!(vazio.tools.is_empty() && vazio.approval.is_none() && vazio.private.is_none());
        let com_app = Message::from_reply(&json!({"text":"","apps":["0123456789abcdef0123456789abcdef","<script>",1]}), "oi");
        assert_eq!(com_app.apps, vec!["0123456789abcdef0123456789abcdef"], "só ids de interface");
    }

    #[test]
    fn envio_privado_guarda_o_pedido_para_reenviar() {
        let m = Message::from_reply(&json!({"text":"","private_confirm":true}), "resuma meu exame");
        assert_eq!(m.private, Some(PrivateAsk { text: "resuma meu exame".into(), decision: None }));
    }

    #[test]
    fn anexos_separam_imagens_dos_documentos() {
        assert!(Attachment::from_json(&Value::Null).is_none());
        assert!(Attachment::from_json(&json!({"id":""})).is_none());
        let a = [Attachment::from_json(&json!({"id":"d1","name":"a.pdf","kind":"documento"})).unwrap(), Attachment::from_json(&json!({"id":"i1","name":"b.png","kind":"imagem"})).unwrap(), Attachment::from_json(&json!({"id":"s1","name":"c.mp3","kind":"audio"})).unwrap()];
        assert_eq!(split_attachments(&a), (vec!["d1".to_string(), "s1".to_string()], vec!["i1".to_string()]));
    }

    #[test]
    fn compositor_nao_envia_vazio() {
        assert_eq!(sendable("   \n"), None);
        assert_eq!(sendable("  oi  ").as_deref(), Some("oi"));
    }

    #[test]
    fn negrito_so_com_par_fechado() {
        assert_eq!(bold_spans("a **b** c"), vec![(false, "a ".into()), (true, "b".into()), (false, " c".into())]);
        assert_eq!(bold_spans("sem marca"), vec![(false, "sem marca".into())]);
        assert_eq!(bold_spans("aberto **fim"), vec![(false, "aberto ".into()), (false, "fim".into())]);
    }

    #[test]
    fn historico_distingue_quem_falou() {
        assert_eq!(Message::from_json(&json!({"role":"user","text":"oi"})).role, Role::User);
        assert_eq!(Message::from_json(&json!({"text":"oi"})).role, Role::Assistant);
    }
}
