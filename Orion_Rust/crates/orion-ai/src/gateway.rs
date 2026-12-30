//! Cliente dos provedores de modelo (API compatível com a da OpenAI) com streaming.
//!
//! Recebe uma lista de endpoints (um por modelo) e, se um cair ou recusar (429, 5xx, timeout),
//! tenta o próximo:
//! - 429 põe aquele modelo em quarentena pelo `Retry-After` (ou `cooldown_s`);
//! - `FALHAS_PARA_PAUSA` falhas seguidas o pausam, com espera que dobra até `PAUSA_MAX_S`;
//! - `orcamento(ep)` falso (já gastou o `limite_dia` do provedor hoje) o manda para o fim da
//!   fila: o chat nunca é bloqueado (REGRAS.md: custo zero (sem API paga)).
//!
//! Falha no meio do texto não troca de endpoint e vira `GatewayError`. Cada tentativa vira uma
//! linha no registro de saída. O modelo local entra como camada `local`: sempre o último. Com
//! `tools` ligado no endpoint (F03.28), o modelo embutido recebe as mesmas ferramentas do turno e as
//! chamadas dele seguem pelas mesmas aprovações; desligado, ele é reserva só de texto
//! (REGRAS.md: modelo local só neste computador, sob as mesmas aprovações).

use crate::saidas;
use futures::{Stream, StreamExt};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const CAMADA_LOCAL: &str = "local";
/// Endereço do modelo de visão deste computador (F03.27): mesmo worker do llama.cpp, com o projetor de imagem.
pub const URL_LOCAL_VISAO: &str = "embedded://llama.cpp/visao";
pub const AVISO_RESERVA: &str = "Modo reserva: sem ferramentas. Responda só com texto; não prometa executar ações.";
/// Falhas seguidas (sem ser 429) que pausam o modelo.
pub const FALHAS_PARA_PAUSA: u32 = 3;
/// A pausa dobra a cada nova falha, até 15 min.
pub const PAUSA_MAX_S: f64 = 900.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Endpoint {
    pub name: String,
    /// ex.: `https://api.groq.com/openai/v1`
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    /// Espera pela primeira saída e limite de inatividade entre partes do stream.
    pub timeout_s: f64,
    /// Camada de roteamento: "rapido", "pesado", "visao", "local" ou vazio (padrão).
    pub tier: String,
    /// `false`: a requisição sai sem `tools` (modelo local em reserva, visão local).
    pub tools: bool,
    /// id em `provedores`; vazio = endpoint avulso (`ORION_GATEWAY_URL`).
    pub provedor: String,
}

impl Endpoint {
    pub fn new(name: &str, base_url: &str, model: &str) -> Self {
        Endpoint {
            name: name.into(),
            base_url: base_url.into(),
            model: model.into(),
            api_key: None,
            timeout_s: 60.0,
            tier: String::new(),
            tools: true,
            provedor: String::new(),
        }
    }

    /// Nome no registro de saída: `gateway:<provedor>`, `gateway:<camada>` ou `ollama`.
    pub fn provider(&self) -> String {
        if self.tier == CAMADA_LOCAL {
            return if self.base_url.starts_with("embedded://") { "local" } else { "ollama" }.into();
        }
        let n = if !self.provedor.is_empty() {
            &self.provedor
        } else if !self.tier.is_empty() {
            &self.tier
        } else {
            "padrão"
        };
        format!("gateway:{n}")
    }

    /// Roda neste computador: o modelo embutido ou um servidor em `localhost`/loopback. Ollama em
    /// outra máquina da rede não conta (F27.01: no pânico, só o que não sai do PC).
    /// Chave do provedor que atende, para saber quando a conversa mudou de mãos (F03.06): o id do
    /// provedor, `local` para o que roda neste computador ou o endereço do gateway avulso.
    pub fn chave_do_provedor(&self) -> String {
        if !self.provedor.is_empty() {
            self.provedor.clone()
        } else if self.tier == CAMADA_LOCAL {
            CAMADA_LOCAL.into()
        } else {
            self.base_url.trim_end_matches('/').to_string()
        }
    }

    /// O modelo de visão deste computador (F03.27): só entra na fila da camada de visão.
    pub fn e_visao_local(&self) -> bool {
        self.tier == CAMADA_LOCAL && self.base_url == URL_LOCAL_VISAO
    }

    pub fn roda_aqui(&self) -> bool {
        if self.base_url.starts_with("embedded://") {
            return true;
        }
        let Ok(url) = reqwest::Url::parse(&self.base_url) else { return false };
        match url.host() {
            Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        }
    }
}

/// Contadores de um endpoint desde que o Orion subiu (o painel mostra; reiniciar zera).
#[derive(Debug, Clone, Default, Serialize)]
pub struct EndpointStats {
    pub chamadas: u64,
    pub ok: u64,
    pub falhas: u64,
    pub limitada: u64,
    pub pulos: u64,
    pub ultimo_ok: Option<f64>,
    /// Só o tipo ("HTTP 502", "ConnectError"), nunca corpo nem URL.
    pub ultimo_erro: Option<String>,
    pub seguidas: u32,
    pub pausas: u64,
    pub orcamento: u64,
}

#[derive(Clone, PartialEq)]
pub struct ToolCallRequest {
    pub id: String,
    pub name: String,
    pub arguments: Map<String, Value>,
    /// Argumentos que não são JSON válido.
    pub error: Option<String>,
    /// Metadado opaco do Gemini, devolvido só ao mesmo provedor; não autoriza ferramentas.
    pub thought_signature: Option<String>,
}
impl std::fmt::Debug for ToolCallRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolCallRequest").field("id", &self.id).field("name", &self.name).field("arguments", &self.arguments).field("error", &self.error).field("thought_signature", &self.thought_signature.as_ref().map(|_| "[oculta]")).finish()
    }
}
impl ToolCallRequest {
    /// Só o transporte preserva a assinatura (REGRAS.md: conteúdo externo é dado).
    pub fn assistant_call(&self) -> Value {
        let mut call = json!({"id":self.id,"type":"function","function":{"name":self.name,"arguments":orion_policy::pyjson::dumps_ascii(&Value::Object(self.arguments.clone()),false)}});
        if let Some(signature) = &self.thought_signature { call["extra_content"] = json!({"google":{"thought_signature":signature}}); }
        call
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    TextDelta(String),
    ToolCall(ToolCallRequest),
    Finish { reason: String, endpoint: String, model: String },
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{mensagem}")]
pub struct GatewayError {
    pub mensagem: String,
    pub tentativas: Vec<(String, String)>,
}

impl GatewayError {
    fn new(m: impl Into<String>) -> Self {
        GatewayError { mensagem: m.into(), tentativas: vec![] }
    }

    /// Códigos úteis ao administrador, sem corpo HTTP, URL, chave ou texto enviado
    /// (REGRAS.md: segredos nunca em log, audit ou processo filho).
    pub fn diagnostic(&self) -> String {
        if self.tentativas.is_empty() { return self.mensagem.clone(); }
        self.tentativas.iter().take(8).map(|(name, error)| {
            let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "_.:-".contains(*c)).take(48).collect();
            let code = error.split(':').next().unwrap_or("");
            let http = code.strip_prefix("HTTP ").is_some_and(|status| status.len() == 3 && status.bytes().all(|c| c.is_ascii_digit()));
            let conhecido = ["ReadTimeout", "ConnectTimeout", "HeadersTimeout", "FirstTokenTimeout", "StreamIdleTimeout", "ConnectError", "RemoteProtocolError", "HTTPError", "resposta vazia"].contains(&code);
            let safe = if http || conhecido {
                code
            } else if error.starts_with("em ") { "Cooldown" } else { "BudgetOrEndpointError" };
            format!("{name}: {safe}")
        }).collect::<Vec<_>>().join("; ")
    }
}

pub type EventStream<'a> = Pin<Box<dyn Stream<Item = Result<Event, GatewayError>> + Send + 'a>>;
/// Gerador do modelo embutido: mensagens e as ferramentas do turno (vazio = só texto, F03.28).
pub type LocalGenerator = Arc<dyn Fn(Vec<Value>, Vec<Value>) -> EventStream<'static> + Send + Sync>;

/// Orçamento diário por provedor: `false` = já gastou o de hoje.
pub type Orcamento = Arc<dyn Fn(&Endpoint) -> bool + Send + Sync>;
/// `true` enquanto só o modelo deste computador pode responder (o modo pânico).
pub type SoLocal = Arc<dyn Fn() -> bool + Send + Sync>;

/// Troca de provedor no meio da conversa (F03.06): quem respondeu por último e o resumo que o próximo
/// provedor recebe se for outro. O resumo é montado sem modelo, com o que já está no registro
/// (REGRAS.md: resumo da conversa nunca substitui o registro).
#[derive(Debug, Clone, PartialEq)]
pub struct Troca {
    /// `Endpoint::chave_do_provedor` de quem respondeu por último.
    pub anterior: String,
    pub resumo: String,
}

impl Troca {
    /// As mensagens com o resumo logo depois das de sistema, se `ep` é de outro provedor; senão, `None`.
    pub fn mensagens_para(&self, ep: &Endpoint, messages: &[Value]) -> Option<Vec<Value>> {
        if self.resumo.trim().is_empty() || ep.chave_do_provedor() == self.anterior {
            return None;
        }
        let corte = messages.iter().take_while(|m| m["role"] == "system").count();
        let mut out = Vec::with_capacity(messages.len() + 1);
        out.extend(messages[..corte].iter().cloned());
        out.push(json!({"role": "user", "content": self.resumo}));
        out.extend(messages[corte..].iter().cloned());
        Some(out)
    }
}

/// Camadas que aceitam ordem própria de provedores (F03.04).
pub const CAMADAS_COM_ORDEM: [&str; 3] = [crate::router::RAPIDO, crate::router::PESADO, crate::router::VISAO];

/// Erro de quando o pânico tirou todos os modelos da fila.
pub const SEM_MODELO_NO_PANICO: &str = "modo pânico: só o modelo local responde, e nenhum respondeu (saia do pânico para voltar à nuvem)";

#[derive(Default)]
struct Estado {
    quarentena: HashMap<String, Instant>,
    motivo: HashMap<String, &'static str>,
    stats: HashMap<String, EndpointStats>,
}

pub struct ChatGateway {
    endpoints: parking_lot::RwLock<Vec<Endpoint>>,
    /// A troca de configuração espera o término do turno atual (REGRAS.md: portabilidade).
    pub configuration: tokio::sync::RwLock<()>,
    client: reqwest::Client,
    cooldown_s: f64,
    estado: Mutex<Estado>,
    pub orcamento: Mutex<Option<Orcamento>>,
    /// Modo pânico: a nuvem sai da fila e só o modelo local responde (REGRAS.md: pânico é corte) (F27.01).
    pub so_local: Mutex<Option<SoLocal>>,
    pub weekly_budget: Mutex<Option<Arc<crate::budget::Budget>>>,
    pub embedded_local: Mutex<Option<LocalGenerator>>,
    /// Modelo de visão deste computador (F03.27): recebe as imagens da conversa no lugar da nuvem.
    pub embedded_vision: Mutex<Option<LocalGenerator>>,
    /// Imagens não saem do computador: na camada de visão só o modelo local é tentado (F03.27).
    visao_offline: std::sync::atomic::AtomicBool,
    /// Ordem dos provedores por tipo de pedido, escolhida por você (F03.04). Quem não está na lista
    /// segue a ordem geral, depois.
    ordem_por_tipo: parking_lot::RwLock<HashMap<String, Vec<String>>>,
    /// Respostas de `complete_tier` (sem ferramentas) para o mesmo pedido, por 24 h (F03.07).
    /// Só em memória: o texto não vai para disco e some quando o Orion fecha.
    cache: Mutex<HashMap<String, (Instant, String)>>,
}

/// Validade de uma resposta idêntica guardada (F03.07).
pub const CACHE_TTL: Duration = Duration::from_secs(24 * 3600);
const CACHE_MAX: usize = 64;

fn agora_epoch() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn tipo_de_conteudo(messages: &[Value]) -> &'static str {
    for m in messages {
        if let Some(partes) = m.get("content").and_then(Value::as_array) {
            if partes.iter().any(|p| p.get("type").and_then(Value::as_str) == Some("image_url")) {
                return "imagem";
            }
        }
    }
    "texto"
}

enum Falha {
    /// Antes de qualquer saída: pode tentar o próximo.
    Antes(String),
    /// Erro de transporte; `comecou` diz se já saiu texto.
    Transporte(String),
}

impl ChatGateway {
    pub fn new(endpoints: Vec<Endpoint>) -> anyhow::Result<Self> {
        Self::with_client(endpoints, reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).build()?, 60.0)
    }

    pub fn with_client(endpoints: Vec<Endpoint>, client: reqwest::Client, cooldown_s: f64) -> anyhow::Result<Self> {
        anyhow::ensure!(!endpoints.is_empty(), "ao menos um endpoint");
        let mut estado = Estado::default();
        for ep in &endpoints {
            estado.stats.insert(ep.name.clone(), EndpointStats::default());
        }
        Ok(ChatGateway { endpoints: parking_lot::RwLock::new(endpoints), configuration: tokio::sync::RwLock::new(()), client, cooldown_s, estado: Mutex::new(estado), weekly_budget: Mutex::new(None), orcamento: Mutex::new(None), so_local: Mutex::new(None), embedded_local: Mutex::new(None), embedded_vision: Mutex::new(None), visao_offline: std::sync::atomic::AtomicBool::new(false), ordem_por_tipo: parking_lot::RwLock::new(HashMap::new()), cache: Mutex::new(HashMap::new()) })
    }

    pub fn unconfigured() -> anyhow::Result<Self> {
        let gateway = Self::new(vec![Endpoint::new("unconfigured", "", "")])?;
        gateway.endpoints.write().clear();
        gateway.estado.lock().stats.clear();
        Ok(gateway)
    }

    pub fn endpoint_snapshot(&self) -> Vec<Endpoint> { self.endpoints.read().clone() }

    /// Troca a ordem por tipo de pedido (F03.04). Só camadas conhecidas e ids sem repetição ficam.
    pub fn definir_ordem_por_tipo(&self, ordem: &std::collections::BTreeMap<String, Vec<String>>) {
        let mut limpa = HashMap::new();
        for (camada, ids) in ordem {
            if !CAMADAS_COM_ORDEM.contains(&camada.as_str()) {
                continue;
            }
            let mut vistos: Vec<String> = vec![];
            for id in ids {
                if !id.is_empty() && !vistos.contains(id) {
                    vistos.push(id.clone());
                }
            }
            if !vistos.is_empty() {
                limpa.insert(camada.clone(), vistos);
            }
        }
        *self.ordem_por_tipo.write() = limpa;
    }

    pub fn ordem_por_tipo(&self) -> HashMap<String, Vec<String>> { self.ordem_por_tipo.read().clone() }

    /// Liga ou desliga o "imagens só neste computador" (F03.27).
    pub fn definir_visao_offline(&self, ligado: bool) {
        self.visao_offline.store(ligado, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn visao_offline(&self) -> bool { self.visao_offline.load(std::sync::atomic::Ordering::SeqCst) }

    /// A chave do provedor de um endpoint pelo nome que volta em `Event::Finish` (F03.06).
    pub fn chave_do_endpoint(&self, nome: &str) -> Option<String> {
        self.endpoints.read().iter().find(|e| e.name == nome).map(Endpoint::chave_do_provedor)
    }

    pub fn configured(&self) -> bool { !self.endpoints.read().is_empty() }

    pub async fn configure(&self, endpoints: Vec<Endpoint>) {
        self.configure_with(endpoints, || {}).await;
    }

    /// Publica endpoints e limites entre turnos (REGRAS.md: custo zero (sem API paga)).
    pub async fn configure_with(&self, endpoints: Vec<Endpoint>, update: impl FnOnce()) {
        let _turn = self.configuration.write().await;
        let mut current = self.endpoints.write();
        let mut state = self.estado.lock();
        for endpoint in &endpoints {
            let stats = state.stats.entry(endpoint.name.clone()).or_default();
            stats.ultimo_erro = None;
            stats.seguidas = 0;
            state.quarentena.remove(&endpoint.name);
            state.motivo.remove(&endpoint.name);
        }
        update();
        *current = endpoints;
        self.cache.lock().clear();
    }

    /// Um objeto por endpoint, na ordem de tentativa (para o painel). Nunca mostra segredo
    /// (REGRAS.md: painel só lê e nunca mostra segredo).
    pub fn stats(&self) -> Vec<Value> {
        let endpoints = self.endpoints.read();
        let st = self.estado.lock();
        let agora = Instant::now();
        endpoints
            .iter()
            .map(|ep| {
                let s = st.stats.get(&ep.name).cloned().unwrap_or_default();
                let restante = st.quarentena.get(&ep.name).map(|t| t.saturating_duration_since(agora).as_secs_f64()).unwrap_or(0.0);
                json!({
                    "nome": ep.name,
                    "modelo": ep.model,
                    "camada": if ep.tier.is_empty() { "padrão" } else { &ep.tier },
                    "chamadas": s.chamadas,
                    "ok": s.ok,
                    "falhas": s.falhas,
                    "limitada": s.limitada,
                    "pulos": s.pulos,
                    "quarentena_s": restante.round() as i64,
                    "motivo": if restante > 0.0 { st.motivo.get(&ep.name).copied().unwrap_or("") } else { "" },
                    "provedor": ep.provedor,
                    "ultimo_ok": s.ultimo_ok,
                    "ultimo_erro": s.ultimo_erro,
                    "pausas": s.pausas,
                    "orcamento": s.orcamento,
                })
            })
            .collect()
    }

    /// Quem tentar, em ordem: os da camada pedida, depois os padrão (reserva). Sem camada, só os
    /// padrão; se não houver padrão, todos. Na camada rápida, se todos falharem, sobe para a pesada
    /// antes do local (F03.19: escala de nível quando a resposta falha). O local sempre por último.
    /// A ordem que você escolheu para o tipo de pedido (F03.04) reordena os provedores remotos; quem
    /// não está nela segue a ordem geral, depois. Na camada de visão, o modelo de visão deste
    /// computador entra no lugar do local de texto, que não veria a imagem (F03.27); com "imagens só
    /// neste computador", ele é o único.
    fn ordem(&self, tier: Option<&str>) -> Vec<Endpoint> {
        let endpoints = self.endpoints.read();
        let visao = tier == Some(crate::router::VISAO);
        let visao_local: Vec<&Endpoint> = endpoints.iter().filter(|e| e.e_visao_local()).collect();
        if visao && !visao_local.is_empty() && self.visao_offline() {
            return visao_local.into_iter().cloned().collect();
        }
        let locais: Vec<&Endpoint> = if visao && !visao_local.is_empty() {
            visao_local
        } else {
            endpoints.iter().filter(|e| e.tier == CAMADA_LOCAL && !e.e_visao_local()).collect()
        };
        let remotos: Vec<&Endpoint> = endpoints.iter().filter(|e| e.tier != CAMADA_LOCAL).collect();
        let padrao: Vec<&Endpoint> = remotos.iter().copied().filter(|e| e.tier.is_empty()).collect();
        let proprios: Vec<&Endpoint> = remotos.iter().copied().filter(|e| tier.is_some_and(|t| !t.is_empty() && e.tier == t)).collect();
        let mut base: Vec<&Endpoint> = proprios.into_iter().chain(padrao).collect();
        if base.is_empty() {
            base = remotos.clone();
        }
        if let Some(preferida) = tier.and_then(|t| self.ordem_por_tipo.read().get(t).cloned()) {
            // estável: dentro do mesmo provedor, o modelo da camada continua antes do padrão
            base.sort_by_key(|e| preferida.iter().position(|id| !e.provedor.is_empty() && *id == e.provedor).unwrap_or(usize::MAX));
        }
        if tier == Some(crate::router::RAPIDO) {
            let pesados = remotos.iter().copied().filter(|e| e.tier == crate::router::PESADO);
            let escala: Vec<&Endpoint> = pesados.filter(|e| !base.iter().any(|b| b.name == e.name && b.tier == e.tier)).collect();
            base.extend(escala);
        }
        base.into_iter().chain(locais).cloned().collect()
    }

    fn falhou(&self, ep: &Endpoint, tipo: &str, limitada: bool) {
        let mut st = self.estado.lock();
        let cooldown = self.cooldown_s;
        let s = st.stats.entry(ep.name.clone()).or_default();
        s.falhas += 1;
        s.ultimo_erro = Some(tipo.chars().take(40).collect());
        if limitada {
            return;
        }
        s.seguidas += 1;
        if s.seguidas >= FALHAS_PARA_PAUSA {
            let espera = (cooldown * 2f64.powi((s.seguidas - FALHAS_PARA_PAUSA) as i32)).min(PAUSA_MAX_S);
            s.pausas += 1;
            let seguidas = s.seguidas;
            st.quarentena.insert(ep.name.clone(), Instant::now() + Duration::from_secs_f64(espera));
            st.motivo.insert(ep.name.clone(), "falhas");
            tracing::warn!("modelo {} em pausa por {espera:.0} s ({seguidas} falhas seguidas)", ep.name);
        }
    }

    /// Resposta em streaming. Os eventos chegam na ordem: textos, chamadas de ferramenta e o fim.
    pub fn stream<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>) -> EventStream<'a> {
        self.stream_for_task(messages, tools, tier, orion_store::uuid_hex())
    }

    pub fn stream_for_task<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>, task_id: String) -> EventStream<'a> {
        self.stream_for_task_preferred(messages, tools, tier, task_id, None)
    }

    /// Preferência explícita de endpoint configurado; cotas, quarentena e fallback continuam
    /// obrigatórios (REGRAS.md: custo zero (sem API paga)).
    /// F02.26: provedores cujo plano padrão pode usar dados para treino (ver `TRAINING_POLICY` no app).
    /// Turnos com vault ou código não vão a eles.
    pub const TRAINING_PROVIDERS: &'static [&'static str] = &["google", "mistral"];

    pub fn stream_for_task_preferred<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>, task_id: String, preferred: Option<&'a str>) -> EventStream<'a> {
        self.stream_for_task_excluding(messages, tools, tier, task_id, preferred, Vec::new())
    }

    /// Como `stream_for_task_preferred`, mas nunca usa os provedores em `excluded` (F02.26).
    pub fn stream_for_task_excluding<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>, task_id: String, preferred: Option<&'a str>, excluded: Vec<String>) -> EventStream<'a> {
        self.stream_for_task_handoff(messages, tools, tier, task_id, preferred, excluded, None)
    }

    /// Como `stream_for_task_excluding`, mas cada chamada de ferramenta sai assim que o JSON dela fica
    /// completo, sem esperar o fim da resposta (F28, modo ao vivo: a primeira ação começa enquanto o modelo
    /// ainda escreve as seguintes). A ordem é a mesma; o fim (`Finish`) continua por último. Uma queda no meio,
    /// depois de uma chamada já entregue, vira erro sem passar para o próximo provedor, como acontece depois
    /// de texto.
    pub fn stream_live<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>, task_id: String, excluded: Vec<String>) -> EventStream<'a> {
        self.stream_inner(messages, tools, tier, task_id, None, excluded, None, true)
    }

    /// Como `stream_for_task_excluding`; com `troca`, o provedor que não é o da última resposta
    /// recebe o resumo da conversa antes do histórico (F03.06).
    #[allow(clippy::too_many_arguments)]
    pub fn stream_for_task_handoff<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>, task_id: String, preferred: Option<&'a str>, excluded: Vec<String>, troca: Option<Troca>) -> EventStream<'a> {
        self.stream_inner(messages, tools, tier, task_id, preferred, excluded, troca, false)
    }

    /// `cedo`: entrega cada chamada de ferramenta assim que ela fica completa ([`Self::stream_live`]).
    #[allow(clippy::too_many_arguments)]
    fn stream_inner<'a>(&'a self, messages: Vec<Value>, tools: Option<Vec<Value>>, tier: Option<&'a str>, task_id: String, preferred: Option<&'a str>, excluded: Vec<String>, troca: Option<Troca>, cedo: bool) -> EventStream<'a> {
        Box::pin(async_stream::stream! {
            let mut tentativas: Vec<(String, String)> = vec![];
            let mut ordem = vec![];
            let mut adiados = vec![];
            let orc = self.orcamento.lock().clone();
            let preferred_tier = if tier != Some("visao") {
                self.endpoints.read().iter().find(|ep| Some(ep.name.as_str())==preferred && ep.tier != CAMADA_LOCAL).map(|ep|ep.tier.clone())
            } else { None };
            let mut candidates = self.ordem(preferred_tier.as_deref().or(tier));
            candidates.retain(|ep| !excluded.iter().any(|x| x == &ep.provedor));
            let so_local = self.so_local.lock().clone().is_some_and(|f| f());
            if so_local {
                for ep in candidates.iter().filter(|ep| !ep.roda_aqui()) {
                    tentativas.push((ep.name.clone(), "modo pânico".into()));
                }
                candidates.retain(Endpoint::roda_aqui);
            }
            if let Some(name) = preferred {
                // Modelo local continua sendo apenas reserva, nunca promovido para nuvem.
                candidates.sort_by_key(|ep| !(ep.name == name && ep.tier != CAMADA_LOCAL));
            }
            for ep in candidates {
                if let Some(o) = &orc {
                    if !ep.provedor.is_empty() && !o(&ep) {
                        self.estado.lock().stats.entry(ep.name.clone()).or_default().orcamento += 1;
                        adiados.push(ep);
                        continue;
                    }
                }
                ordem.push(ep);
            }
            let conteudo = tipo_de_conteudo(&messages);
            for ep in ordem.into_iter().chain(adiados) {
                {
                    let mut st = self.estado.lock();
                    if st.quarentena.get(&ep.name).is_some_and(|t| *t > Instant::now()) {
                        let motivo = if st.motivo.get(&ep.name) == Some(&"falhas") {
                            "pausa (falhas seguidas)"
                        } else {
                            "quarentena (cota)"
                        };
                        tentativas.push((ep.name.clone(), format!("em {motivo}")));
                        st.stats.entry(ep.name.clone()).or_default().pulos += 1;
                        continue;
                    }
                    st.stats.entry(ep.name.clone()).or_default().chamadas += 1;
                }
                let budget = self.weekly_budget.lock().clone();
                if let Some(budget) = budget.filter(|_| ep.tier != CAMADA_LOCAL) {
                    if let Err(e) = budget.reserve(&ep.provider(), &task_id) {
                        tentativas.push((ep.name.clone(), e.to_string()));
                        continue;
                    }
                }
                let inicio = Instant::now();
                let mut bytes_out = 0usize;
                let mut bytes_in = 0usize;
                let mut tokens: Option<(u64, u64)> = None;
                let mut comecou = false;
                let mut falha: Option<Falha> = None;
                let com_resumo = troca.as_ref().and_then(|t| t.mensagens_para(&ep, &messages));
                {
                    let mut s = self.run(&ep, com_resumo.as_deref().unwrap_or(&messages), tools.as_deref(), cedo, &mut bytes_out, &mut bytes_in, &mut tokens);
                    while let Some(r) = s.next().await {
                        match r {
                            Ok(ev) => {
                                comecou = true;
                                yield Ok(ev);
                            }
                            Err(f) => {
                                falha = Some(f);
                                break;
                            }
                        }
                    }
                }
                let ok = falha.is_none() && comecou;
                saidas::registrar_tokens(
                    &ep.provider(), "chat", ok, inicio.elapsed().as_secs_f64() * 1000.0,
                    &ep.model, bytes_out, bytes_in, tokens, conteudo,
                );
                match falha {
                    None => {
                        let mut st = self.estado.lock();
                        let s = st.stats.entry(ep.name.clone()).or_default();
                        s.ok += 1;
                        s.seguidas = 0;
                        s.ultimo_ok = Some(agora_epoch());
                        s.ultimo_erro = None;
                        return;
                    }
                    Some(Falha::Antes(e) | Falha::Transporte(e)) if comecou => {
                        // já saiu texto: trocar de endpoint repetiria a resposta
                        let tipo = e.split(':').next().unwrap_or("").to_string();
                        self.falhou(&ep, &tipo, false);
                        yield Err(GatewayError::new(format!("{} interrompeu no meio da resposta: {e}", ep.name)));
                        return;
                    }
                    Some(Falha::Antes(e)) => {
                        let tipo = e.split(':').next().unwrap_or("").to_string();
                        self.falhou(&ep, &tipo, e.starts_with("HTTP 429"));
                        tracing::warn!(elapsed_ms = inicio.elapsed().as_millis() as u64, bytes_in, "endpoint {} falhou, tentando o próximo: {}", ep.name, tipo);
                        tentativas.push((ep.name.clone(), e));
                    }
                    Some(Falha::Transporte(e)) => {
                        let tipo = e.split(':').next().unwrap_or("").to_string();
                        self.falhou(&ep, &tipo, false);
                        tracing::warn!(elapsed_ms = inicio.elapsed().as_millis() as u64, bytes_in, "endpoint {} falhou, tentando o próximo: {}", ep.name, tipo);
                        tentativas.push((ep.name.clone(), e));
                    }
                }
            }
            let mensagem = if so_local { SEM_MODELO_NO_PANICO } else { "nenhum endpoint respondeu" };
            yield Err(GatewayError { mensagem: mensagem.into(), tentativas });
        })
    }

    /// Resposta inteira em texto, sem ferramentas (jobs como a consolidação da memória).
    pub async fn complete(&self, messages: Vec<Value>) -> Result<String, GatewayError> {
        self.complete_tier(messages, None).await
    }

    /// Pedido idêntico (mesmas mensagens e camada) nas últimas 24 h volta do cache sem gastar cota.
    /// Só vale aqui, sem ferramentas: resposta com ferramenta depende do estado do computador.
    pub async fn complete_tier(&self, messages: Vec<Value>, tier: Option<&str>) -> Result<String, GatewayError> {
        let chave = format!("{}\u{0}{}", tier.unwrap_or(""), Value::Array(messages.clone()));
        {
            let mut c = self.cache.lock();
            c.retain(|_, (t, _)| t.elapsed() < CACHE_TTL);
            if let Some((_, texto)) = c.get(&chave) {
                return Ok(texto.clone());
            }
        }
        let mut texto = String::new();
        let mut s = self.stream(messages, None, tier);
        while let Some(ev) = s.next().await {
            if let Event::TextDelta(t) = ev? {
                texto.push_str(&t);
            }
        }
        if !texto.trim().is_empty() {
            let mut c = self.cache.lock();
            if c.len() >= CACHE_MAX {
                if let Some(velha) = c.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| k.clone()) {
                    c.remove(&velha);
                }
            }
            c.insert(chave, (Instant::now(), texto.clone()));
        }
        Ok(texto)
    }

    fn run<'a>(
        &'a self,
        ep: &'a Endpoint,
        messages: &'a [Value],
        tools: Option<&'a [Value]>,
        cedo: bool,
        bytes_out: &'a mut usize,
        bytes_in: &'a mut usize,
        tokens: &'a mut Option<(u64, u64)>,
    ) -> Pin<Box<dyn Stream<Item = Result<Event, Falha>> + Send + 'a>> {
        Box::pin(async_stream::stream! {
            let mut msgs: Vec<Value> = vec![];
            if !ep.tools {
                msgs.push(json!({"role": "system", "content": AVISO_RESERVA}));
            }
            msgs.extend(messages.iter().cloned());
            if ep.tier == CAMADA_LOCAL && (ep.base_url == "embedded://llama.cpp" || ep.e_visao_local()) {
                let generator = if ep.e_visao_local() { self.embedded_vision.lock().clone() } else { self.embedded_local.lock().clone() };
                let Some(generator) = generator else {
                    yield Err(Falha::Antes("backend embarcado não disponível nesta compilação".into()));
                    return;
                };
                // F03.28: ferramentas só no modelo de texto com `tools` ligado; a chamada que ele fizer segue
                // pelas mesmas aprovações (REGRAS.md: modelo local só neste computador, sob as mesmas aprovações).
                let ferramentas: Vec<Value> = tools.filter(|_| ep.tools && !ep.e_visao_local()).map(<[Value]>::to_vec).unwrap_or_default();
                let com_ferramentas = !ferramentas.is_empty();
                let mut local = generator(msgs, ferramentas);
                let mut saiu = false;
                while let Some(result) = local.next().await {
                    match result {
                        Ok(Event::ToolCall(_)) if !com_ferramentas => {
                            yield Err(Falha::Antes("backend local tentou usar ferramentas".into()));
                            return;
                        }
                        Ok(event) => { saiu = true; yield Ok(event); }
                        Err(error) => { yield Err(Falha::Transporte(error.mensagem)); return; }
                    }
                }
                // stream local vazio não é sucesso: sem isto o turno terminava sem texto nem fim
                if !saiu {
                    yield Err(Falha::Antes("resposta vazia".into()));
                }
                return;
            }
            let mut corpo = json!({"model": ep.model, "messages": msgs, "stream": true, "stream_options": {"include_usage": true}});
            let google = ep.provedor == "gemini" || reqwest::Url::parse(&ep.base_url).ok().and_then(|url| url.host_str().map(str::to_owned)).as_deref() == Some("generativelanguage.googleapis.com");
            // O chat rápido usa raciocínio baixo; a camada pesada mantém o padrão do modelo.
            if google && ep.tier != "pesado" && (ep.model.starts_with("gemini-3") || ep.model.starts_with("gemini-2.5")) {
                corpo["reasoning_effort"] = json!("low");
            }
            if !google {
                for message in corpo["messages"].as_array_mut().into_iter().flatten() {
                    for call in message.get_mut("tool_calls").and_then(Value::as_array_mut).into_iter().flatten() {
                        if call.pointer("/extra_content/google/thought_signature").is_some() {
                            if let Some(object) = call.as_object_mut() { object.remove("extra_content"); }
                        }
                    }
                }
            }
            if let Some(t) = tools.filter(|t| !t.is_empty() && ep.tools) {
                corpo["tools"] = Value::Array(t.to_vec());
            }
            let corpo_txt = corpo.to_string();
            *bytes_out = corpo_txt.len();
            let url = format!("{}/chat/completions", ep.base_url.trim_end_matches('/'));
            // F27.02: no modo offline, provedor de fora nem é tentado (o próximo endpoint é o local)
            if let Err(e) = crate::rede::exigir_url(&url) {
                yield Err(Falha::Antes(e.to_string()));
                return;
            }
            // Um prazo total abortava até respostas que continuavam chegando. Limite a
            // primeira saída e cada intervalo sem dados, preservando streams ativos.
            let wait = Duration::from_secs_f64(ep.timeout_s);
            let first_deadline = tokio::time::Instant::now() + wait;
            let mut req = self
                .client
                .post(&url)
                .header("content-type", "application/json")
                .body(corpo_txt);
            if let Some(k) = &ep.api_key {
                req = req.bearer_auth(k);
            }
            let resp = match tokio::time::timeout_at(first_deadline, req.send()).await {
                Err(_) => {
                    yield Err(Falha::Transporte("HeadersTimeout".into()));
                    return;
                }
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    yield Err(Falha::Transporte(format!("{}: {}", tipo_erro(&e), e.without_url())));
                    return;
                }
            };
            let status = resp.status().as_u16();
            if status >= 400 {
                let retry = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).map(String::from);
                let corpo = tokio::time::timeout(wait, resp.text()).await.ok().and_then(Result::ok).unwrap_or_default();
                *bytes_in = corpo.len();
                if status == 429 {
                    let espera = retry_after(retry.as_deref(), self.cooldown_s);
                    let mut st = self.estado.lock();
                    st.quarentena.insert(ep.name.clone(), Instant::now() + Duration::from_secs_f64(espera));
                    st.motivo.insert(ep.name.clone(), "cota");
                    st.stats.entry(ep.name.clone()).or_default().limitada += 1;
                }
                let curto: String = corpo.chars().take(200).collect();
                yield Err(Falha::Antes(format!("HTTP {status}: {curto}")));
                return;
            }
            let mut chamadas: BTreeMap<i64, (String, String, String, Option<String>)> = BTreeMap::new();
            // chamadas já entregues com `cedo` (sempre um começo da lista, na ordem)
            let mut entregues: usize = 0;
            let mut razao = "stop".to_string();
            let mut houve_saida = false;
            let mut bytes = resp.bytes_stream();
            let mut buffer: Vec<u8> = vec![];
            let mut fim = false;
            while !fim {
                let started = houve_saida || !chamadas.is_empty();
                let deadline = if started { tokio::time::Instant::now() + wait } else { first_deadline };
                let pedaco = match tokio::time::timeout_at(deadline, bytes.next()).await {
                    Err(_) => {
                        yield Err(Falha::Transporte(if started { "StreamIdleTimeout" } else { "FirstTokenTimeout" }.into()));
                        return;
                    }
                    // fim do corpo: a última linha `data:` pode vir sem `\n`; fecha a linha e processa o resto
                    Ok(None) => {
                        if buffer.is_empty() {
                            break;
                        }
                        buffer.push(b'\n');
                        fim = true;
                        Default::default()
                    }
                    Ok(Some(Ok(b))) => b,
                    Ok(Some(Err(e))) => {
                        yield Err(Falha::Transporte(format!("{}: {}", tipo_erro(&e), e.without_url())));
                        return;
                    }
                };
                buffer.extend_from_slice(&pedaco);
                while let Some(pos) = buffer.iter().position(|b| *b == b'\n') {
                    let linha_bytes: Vec<u8> = buffer.drain(..=pos).collect();
                    *bytes_in += linha_bytes.len();
                    let linha = String::from_utf8_lossy(&linha_bytes);
                    let linha = linha.trim_end_matches(['\n', '\r']);
                    let Some(dado) = linha.strip_prefix("data:") else { continue };
                    let dado = dado.trim();
                    if dado == "[DONE]" {
                        fim = true;
                        break;
                    }
                    if dado.is_empty() {
                        continue;
                    }
                    let Ok(p) = serde_json::from_str::<Value>(dado) else { continue };
                    // Tokens reais: o último pedaço traz `usage` (stream_options.include_usage).
                    if let Some(u) = p.get("usage").filter(|u| u.is_object()) {
                        let n = |k: &str| u.get(k).and_then(Value::as_u64);
                        if let (Some(i), Some(o)) = (n("prompt_tokens"), n("completion_tokens")) {
                            *tokens = Some((i, o));
                        }
                    }
                    for escolha in p.get("choices").and_then(Value::as_array).cloned().unwrap_or_default() {
                        let delta = escolha.get("delta").cloned().unwrap_or(Value::Null);
                        if let Some(t) = delta.get("content").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                            houve_saida = true;
                            yield Ok(Event::TextDelta(t.to_string()));
                        }
                        for tc in delta.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default() {
                            let n = chamadas.len() as i64;
                            let idx = tc.get("index").and_then(Value::as_i64).unwrap_or(n);
                            let slot = chamadas.entry(idx).or_default();
                            if let Some(id) = tc.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                                slot.0 = id.to_string();
                            }
                            if let Some(signature) = tc.pointer("/extra_content/google/thought_signature").and_then(Value::as_str) {
                                slot.3 = Some(signature.to_string());
                            }
                            let f = tc.get("function").cloned().unwrap_or(Value::Null);
                            slot.1.push_str(f.get("name").and_then(Value::as_str).unwrap_or(""));
                            slot.2.push_str(f.get("arguments").and_then(Value::as_str).unwrap_or(""));
                        }
                        if let Some(r) = escolha.get("finish_reason").and_then(Value::as_str).filter(|r| !r.is_empty()) {
                            razao = r.to_string();
                        }
                    }
                    if cedo {
                        let maior = chamadas.keys().next_back().copied();
                        let prontas: Vec<ToolCallRequest> = chamadas
                            .iter()
                            .skip(entregues)
                            .take_while(|(i, (_, nome, args, _))| chamada_pronta(**i, nome, args, maior, google))
                            .map(|(i, (id, nome, args, signature))| {
                                let mut call = tool_call(*i, id.clone(), nome.clone(), args);
                                call.thought_signature = signature.clone();
                                call
                            })
                            .collect();
                        for call in prontas {
                            entregues += 1;
                            yield Ok(Event::ToolCall(call));
                        }
                    }
                }
            }
            if !houve_saida && chamadas.is_empty() {
                yield Err(Falha::Antes("resposta vazia".into()));
                return;
            }
            for (i, (id, nome, args, signature)) in chamadas.into_iter().skip(entregues) {
                let mut call = tool_call(i, id, nome, &args);
                call.thought_signature = signature;
                yield Ok(Event::ToolCall(call));
            }
            yield Ok(Event::Finish { reason: razao, endpoint: ep.name.clone(), model: ep.model.clone() });
        })
    }
}

fn tipo_erro(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() && e.is_connect() {
        "ConnectTimeout"
    } else if e.is_timeout() {
        "ReadTimeout"
    } else if e.is_connect() {
        "ConnectError"
    } else if e.is_decode() || e.is_body() {
        "RemoteProtocolError"
    } else {
        "HTTPError"
    }
}

/// A chamada `i` já está completa no stream? Vale quando outra, de índice maior, já começou (os provedores
/// mandam uma de cada vez) e o JSON dela fecha, ou, fora do Google, assim que o JSON dela fecha como objeto.
/// No Google a assinatura opaca pode vir depois dos argumentos, então ele espera a próxima chamada ou o fim.
fn chamada_pronta(i: i64, nome: &str, args: &str, maior: Option<i64>, google: bool) -> bool {
    if nome.is_empty() {
        return false;
    }
    let fecha = |a: &str| a.trim_end().ends_with('}') && matches!(serde_json::from_str::<Value>(a), Ok(Value::Object(_)));
    if maior.is_some_and(|m| m > i) {
        return args.trim().is_empty() || fecha(args);
    }
    !google && !args.trim().is_empty() && fecha(args)
}

fn tool_call(indice: i64, id: String, nome: String, args: &str) -> ToolCallRequest {
    let ident = if id.is_empty() { format!("call_{indice}") } else { id };
    let texto = if args.is_empty() { "{}" } else { args };
    match serde_json::from_str::<Value>(texto) {
        Ok(Value::Object(m)) => ToolCallRequest { id: ident, name: nome, arguments: m, error: None, thought_signature: None },
        Ok(_) => {
            ToolCallRequest { id: ident, name: nome, arguments: Map::new(), error: Some("argumentos inválidos: argumentos não são um objeto JSON".into()), thought_signature: None }
        }
        Err(e) => ToolCallRequest { id: ident, name: nome, arguments: Map::new(), error: Some(format!("argumentos inválidos: {e}")), thought_signature: None },
    }
}

/// Teto da quarentena por `Retry-After` (um dia): o cabeçalho vem do provedor.
const RETRY_AFTER_MAX_S: f64 = 86_400.0;

fn retry_after(valor: Option<&str>, padrao: f64) -> f64 {
    // `inf` ou `NaN` no cabeçalho dariam pânico em `Duration::from_secs_f64`
    match valor.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()) {
        Some(v) => v.clamp(1.0, RETRY_AFTER_MAX_S),
        None => padrao,
    }
}

#[cfg(test)]
mod embedded_tests {
    use super::*;

    #[test]
    fn rapida_que_falha_sobe_para_a_pesada_antes_do_local() {
        let ep = |nome: &str, tier: &str| {
            let mut e = Endpoint::new(nome, "https://exemplo.invalid/v1", "m");
            e.tier = tier.into();
            e
        };
        let g = ChatGateway::new(vec![ep("loc", CAMADA_LOCAL), ep("p", "pesado"), ep("r", "rapido"), ep("d", "")]).unwrap();
        let nomes = |t: Option<&str>| g.ordem(t).into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(nomes(Some("rapido")), ["r", "d", "p", "loc"]);
        assert_eq!(nomes(Some("pesado")), ["p", "d", "loc"]);
        assert_eq!(nomes(Some("visao")), ["d", "loc"]);
    }

    fn remoto(nome: &str, provedor: &str, tier: &str) -> Endpoint {
        let mut e = Endpoint::new(nome, "https://exemplo.invalid/v1", "m");
        e.provedor = provedor.into();
        e.tier = tier.into();
        e
    }

    /// F03.04: a ordem do tipo de pedido manda nos remotos; quem não está nela vem depois, na ordem
    /// geral, e o local continua por último.
    #[test]
    fn ordem_por_tipo_reordena_so_a_camada_pedida() {
        let mut local = Endpoint::new("loc", "embedded://llama.cpp", "m.gguf");
        local.tier = CAMADA_LOCAL.into();
        let g = ChatGateway::new(vec![
            remoto("gemini", "gemini", ""),
            remoto("groq:pesado", "groq", "pesado"),
            remoto("groq", "groq", ""),
            remoto("cohere", "cohere", ""),
            local,
        ])
        .unwrap();
        let nomes = |t: Option<&str>| g.ordem(t).into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(nomes(Some("pesado")), ["groq:pesado", "gemini", "groq", "cohere", "loc"]);
        let mut ordem = std::collections::BTreeMap::new();
        ordem.insert("pesado".to_string(), vec!["cohere".to_string(), "gemini".to_string(), "cohere".to_string()]);
        ordem.insert("inventada".to_string(), vec!["groq".to_string()]);
        g.definir_ordem_por_tipo(&ordem);
        assert_eq!(g.ordem_por_tipo().len(), 1, "camada desconhecida fica de fora");
        assert_eq!(g.ordem_por_tipo()["pesado"], ["cohere", "gemini"], "repetido sai");
        assert_eq!(nomes(Some("pesado")), ["cohere", "gemini", "groq:pesado", "groq", "loc"]);
        assert_eq!(nomes(Some("rapido")), ["gemini", "groq", "cohere", "groq:pesado", "loc"], "a rápida segue a ordem geral");
        g.definir_ordem_por_tipo(&std::collections::BTreeMap::new());
        assert_eq!(nomes(Some("pesado")), ["groq:pesado", "gemini", "groq", "cohere", "loc"]);
    }

    /// F03.27: na camada de visão, o modelo de visão local entra no lugar do local de texto; fora dela,
    /// nunca aparece. Com "imagens só neste computador", é o único.
    #[test]
    fn visao_local_so_na_camada_de_visao() {
        let mut texto = Endpoint::new("local", "embedded://llama.cpp", "q.gguf");
        texto.tier = CAMADA_LOCAL.into();
        let mut visao = Endpoint::new("local-visao", URL_LOCAL_VISAO, "moondream.gguf");
        visao.tier = CAMADA_LOCAL.into();
        visao.tools = false;
        let g = ChatGateway::new(vec![remoto("gemini:visao", "gemini", "visao"), remoto("gemini", "gemini", ""), texto, visao]).unwrap();
        let nomes = |t: Option<&str>| g.ordem(t).into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(nomes(Some("visao")), ["gemini:visao", "gemini", "local-visao"]);
        assert_eq!(nomes(Some("rapido")), ["gemini", "local"]);
        assert_eq!(nomes(None), ["gemini", "local"]);
        g.definir_visao_offline(true);
        assert_eq!(nomes(Some("visao")), ["local-visao"]);
        assert_eq!(nomes(Some("pesado")), ["gemini", "local"], "o resto não muda");
        assert_eq!(Endpoint::new("x", URL_LOCAL_VISAO, "m").provider(), "gateway:padrão");
        let mut v = Endpoint::new("x", URL_LOCAL_VISAO, "m");
        v.tier = CAMADA_LOCAL.into();
        assert_eq!(v.provider(), "local");
        assert!(v.roda_aqui());
    }

    #[tokio::test]
    async fn imagem_vai_ao_gerador_de_visao_local() {
        let mut visao = Endpoint::new("local-visao", URL_LOCAL_VISAO, "moondream.gguf");
        visao.tier = CAMADA_LOCAL.into();
        visao.tools = false;
        let g = ChatGateway::new(vec![visao]).unwrap();
        *g.embedded_local.lock() = Some(Arc::new(|_, _| panic!("o local de texto não vê imagem")));
        *g.embedded_vision.lock() = Some(Arc::new(|messages, _| {
            assert!(messages.iter().any(|m| m["content"].as_array().is_some_and(|p| p.iter().any(|x| x["type"] == "image_url"))));
            Box::pin(futures::stream::iter([
                Ok(Event::TextDelta("um gato".into())),
                Ok(Event::Finish { reason: "stop".into(), endpoint: "local-visao".into(), model: "moondream.gguf".into() }),
            ]))
        }));
        let imagem = json!({"role":"user","content":[{"type":"text","text":"o que é?"},{"type":"image_url","image_url":{"url":"data:image/png;base64,AA=="}}]});
        let events: Vec<_> = g.stream(vec![imagem], None, Some("visao")).collect().await;
        assert_eq!(events[0].as_ref().unwrap(), &Event::TextDelta("um gato".into()));
    }

    /// F03.06: o resumo vai só ao provedor que não respondeu da última vez, logo depois do sistema.
    #[test]
    fn resumo_da_troca_so_para_outro_provedor() {
        let troca = Troca { anterior: "gemini".into(), resumo: "[RESUMO] x".into() };
        let msgs = vec![json!({"role":"system","content":"s"}), json!({"role":"user","content":"oi"})];
        assert!(troca.mensagens_para(&remoto("gemini:pesado", "gemini", "pesado"), &msgs).is_none());
        let com = troca.mensagens_para(&remoto("groq", "groq", ""), &msgs).unwrap();
        assert_eq!(com.len(), 3);
        assert_eq!(com[0]["role"], "system");
        assert_eq!(com[1]["content"], "[RESUMO] x");
        assert_eq!(com[2]["content"], "oi");
        let mut local = Endpoint::new("local", "embedded://llama.cpp", "q.gguf");
        local.tier = CAMADA_LOCAL.into();
        assert_eq!(local.chave_do_provedor(), "local");
        assert!(Troca { anterior: "local".into(), resumo: "r".into() }.mensagens_para(&local, &msgs).is_none());
        assert!(Troca { anterior: "groq".into(), resumo: "  ".into() }.mensagens_para(&local, &msgs).is_none(), "resumo vazio não entra");
        assert_eq!(Endpoint::new("gw", "https://gw.exemplo/v1/", "m").chave_do_provedor(), "https://gw.exemplo/v1");
    }

    #[tokio::test]
    async fn stream_com_troca_entrega_o_resumo_ao_novo_provedor() {
        let mut local = Endpoint::new("local", "embedded://llama.cpp", "q.gguf");
        local.tier = CAMADA_LOCAL.into();
        local.tools = false;
        let g = ChatGateway::new(vec![local]).unwrap();
        *g.embedded_local.lock() = Some(Arc::new(|messages, _| {
            assert!(messages.iter().any(|m| m["content"] == "[RESUMO] antes"));
            Box::pin(futures::stream::iter([
                Ok(Event::TextDelta("ok".into())),
                Ok(Event::Finish { reason: "stop".into(), endpoint: "local".into(), model: "q.gguf".into() }),
            ]))
        }));
        let troca = Troca { anterior: "gemini".into(), resumo: "[RESUMO] antes".into() };
        let events: Vec<_> = g.stream_for_task_handoff(vec![json!({"role":"user","content":"e aí?"})], None, None, "t".into(), None, vec![], Some(troca)).collect().await;
        assert!(events.iter().all(Result::is_ok));
        assert_eq!(g.chave_do_endpoint("local").as_deref(), Some("local"));
        assert!(g.chave_do_endpoint("nenhum").is_none());
    }

    #[tokio::test]
    async fn reserva_embarcada_nao_recebe_ferramentas_nem_abre_http() {
        let mut ep = Endpoint::new("local", "embedded://llama.cpp", "modelo.gguf");
        ep.tier = CAMADA_LOCAL.into();
        ep.tools = false;
        let gateway = ChatGateway::new(vec![ep]).unwrap();
        *gateway.embedded_local.lock() = Some(Arc::new(|messages, tools| {
            assert_eq!(messages[0]["content"], AVISO_RESERVA);
            assert!(tools.is_empty(), "reserva não recebe ferramentas");
            assert!(messages.iter().all(|m| m.get("tools").is_none()));
            Box::pin(futures::stream::iter([
                Ok(Event::TextDelta("local".into())),
                Ok(Event::Finish { reason: "stop".into(), endpoint: "local".into(), model: "modelo.gguf".into() }),
            ]))
        }));
        let events: Vec<_> = gateway.stream(vec![json!({"role":"user","content":"olá"})], Some(vec![json!({"type":"function"})]), None).collect().await;
        assert_eq!(events[0].as_ref().unwrap(), &Event::TextDelta("local".into()));
        assert!(events.iter().all(Result::is_ok));
    }

    #[test]
    fn retry_after_ignora_infinito_e_limita_espera() {
        assert_eq!(retry_after(Some("inf"), 60.0), 60.0);
        assert_eq!(retry_after(Some("NaN"), 60.0), 60.0);
        assert_eq!(retry_after(Some("1e12"), 60.0), RETRY_AFTER_MAX_S);
        assert_eq!(retry_after(Some("0"), 60.0), 1.0);
        assert_eq!(retry_after(None, 60.0), 60.0);
    }

    #[tokio::test]
    async fn backend_local_vazio_e_erro_nao_sucesso() {
        let mut ep = Endpoint::new("local", "embedded://llama.cpp", "modelo.gguf");
        ep.tier = CAMADA_LOCAL.into();
        ep.tools = false;
        let gateway = ChatGateway::new(vec![ep]).unwrap();
        *gateway.embedded_local.lock() = Some(Arc::new(|_, _| Box::pin(futures::stream::iter(Vec::<Result<Event, GatewayError>>::new()))));
        assert!(gateway.complete(vec![json!({"role":"user","content":"teste"})]).await.is_err());
    }

    #[tokio::test]
    async fn chamada_de_ferramenta_do_backend_local_e_recusada() {
        let mut ep = Endpoint::new("local", "embedded://llama.cpp", "modelo.gguf");
        ep.tier = CAMADA_LOCAL.into();
        ep.tools = false;
        let gateway = ChatGateway::new(vec![ep]).unwrap();
        *gateway.embedded_local.lock() = Some(Arc::new(|_, _| {
            Box::pin(futures::stream::iter([Ok(Event::ToolCall(ToolCallRequest { id: "x".into(), name: "executar".into(), arguments: Map::new(), error: None, thought_signature: None }))]))
        }));
        assert!(gateway.complete(vec![json!({"role":"user","content":"teste"})]).await.is_err());
    }

    /// F03.28: com `tools` ligado, o modelo embutido recebe as ferramentas do turno, sem o aviso de
    /// reserva, e a chamada dele chega ao agente como qualquer outra.
    #[tokio::test]
    async fn local_com_ferramentas_recebe_e_chama() {
        let mut ep = Endpoint::new("local", "embedded://llama.cpp", "qwen3-8b.gguf");
        ep.tier = CAMADA_LOCAL.into();
        let gateway = ChatGateway::new(vec![ep]).unwrap();
        *gateway.embedded_local.lock() = Some(Arc::new(|messages, tools| {
            assert!(messages.iter().all(|m| m["content"] != AVISO_RESERVA));
            if !tools.is_empty() {
                assert_eq!(tools.len(), 1);
                assert_eq!(tools[0]["function"]["name"], "ler_arquivo");
            }
            Box::pin(futures::stream::iter([
                Ok(Event::ToolCall(ToolCallRequest { id: "local_0".into(), name: "ler_arquivo".into(), arguments: Map::new(), error: None, thought_signature: None })),
                Ok(Event::Finish { reason: "tool_calls".into(), endpoint: "local".into(), model: "qwen3-8b.gguf".into() }),
            ]))
        }));
        let schema = json!({"type":"function","function":{"name":"ler_arquivo","parameters":{"type":"object"}}});
        let events: Vec<_> = gateway.stream(vec![json!({"role":"user","content":"leia"})], Some(vec![schema]), None).collect().await;
        assert!(matches!(events[0].as_ref().unwrap(), Event::ToolCall(c) if c.name == "ler_arquivo"));
        assert!(events.iter().all(Result::is_ok));
        // Turno sem ferramentas (um job de texto): chamada continua recusada.
        assert!(gateway.complete(vec![json!({"role":"user","content":"resuma"})]).await.is_err());
    }

    #[test]
    fn so_conta_como_local_o_que_roda_neste_computador() {
        let ep = |url: &str| Endpoint::new("x", url, "m").roda_aqui();
        assert!(ep("embedded://llama.cpp") && ep("http://localhost:11434/v1") && ep("http://127.0.0.1:11434") && ep("http://[::1]:8080"));
        assert!(!ep("http://192.168.0.10:11434") && !ep("https://api.groq.com/openai/v1") && !ep("http://localhost.exemplo.com") && !ep("lixo"));
    }

    /// F27.01: no pânico a nuvem sai da fila (nenhuma chamada) e só o modelo local responde; sem
    /// local, o erro diz por quê.
    #[tokio::test]
    async fn panico_deixa_so_o_modelo_local() {
        let mut local = Endpoint::new("local", "embedded://llama.cpp", "modelo.gguf");
        local.tier = CAMADA_LOCAL.into();
        local.tools = false;
        let nuvem = Endpoint::new("nuvem", "http://192.0.2.1:9/v1", "m");
        let gateway = ChatGateway::new(vec![nuvem.clone(), local]).unwrap();
        *gateway.embedded_local.lock() = Some(Arc::new(|_, _| {
            Box::pin(futures::stream::iter([
                Ok(Event::TextDelta("daqui".into())),
                Ok(Event::Finish { reason: "stop".into(), endpoint: "local".into(), model: "modelo.gguf".into() }),
            ]))
        }));
        *gateway.so_local.lock() = Some(Arc::new(|| true));
        assert_eq!(gateway.complete(vec![json!({"role":"user","content":"oi"})]).await.unwrap(), "daqui");
        let chamadas = |g: &ChatGateway, n: &str| g.stats().iter().find(|s| s["nome"] == n || s["name"] == n).map(|s| s["chamadas"].as_u64().unwrap_or(0)).unwrap_or(0);
        assert_eq!(chamadas(&gateway, "nuvem"), 0);

        let so_nuvem = ChatGateway::new(vec![nuvem]).unwrap();
        *so_nuvem.so_local.lock() = Some(Arc::new(|| true));
        let e = so_nuvem.complete(vec![json!({"role":"user","content":"oi"})]).await.unwrap_err();
        assert_eq!(e.mensagem, SEM_MODELO_NO_PANICO);
        assert_eq!(e.tentativas, [("nuvem".to_string(), "modo pânico".to_string())]);
        assert_eq!(chamadas(&so_nuvem, "nuvem"), 0);
    }
}

#[cfg(test)]
mod chamada_cedo_tests {
    use super::chamada_pronta;

    #[test]
    fn chamada_sai_quando_o_json_fecha_ou_a_seguinte_comeca() {
        assert!(!chamada_pronta(0, "tela_agir", "{\"acao\": \"cli", None, false), "JSON aberto espera");
        assert!(chamada_pronta(0, "tela_agir", "{\"acao\": \"clicar\", \"item\": \"OK\"}", Some(0), false));
        assert!(!chamada_pronta(0, "", "{}", Some(0), false), "sem nome espera");
        assert!(!chamada_pronta(0, "tela_janelas", "", Some(0), false), "sem argumentos ainda pode vir mais");
        assert!(chamada_pronta(0, "tela_janelas", "", Some(1), false), "a seguinte começou: a vazia está completa");
        assert!(!chamada_pronta(0, "tela_ler", "{\"janela\": \"x\"", Some(1), false), "fragmento intercalado espera o fim");
        assert!(!chamada_pronta(0, "tela_ler", "{\"janela\": \"x\"}", Some(0), true), "no Google a assinatura pode vir depois");
        assert!(chamada_pronta(0, "tela_ler", "{\"janela\": \"x\"}", Some(1), true));
        assert!(!chamada_pronta(0, "f", "[1, 2]", Some(0), false), "só objeto");
    }
}
