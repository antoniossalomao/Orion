//! Provedores de modelo ligados direto no Orion (sem gateway externo).
//!
//! Cada provedor do catálogo fala a API compatível com a da OpenAI. Quem você liga e em que ordem
//! é `ORION_PROVEDORES` (lista JSON; a ordem é a prioridade); a chave vem do cofre do SO ou do
//! ambiente, em `ORION_KEY_<ID>`. Modelos e limites ficam na configuração, não no código.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub struct Catalogado {
    pub nome: &'static str,
    pub base_url: &'static str,
}

/// Endereços conferidos na documentação de cada provedor. Todos falam o formato da OpenAI
/// (`/chat/completions`). `{VAR}` ou `{VAR|padrão}` vira a variável de ambiente `VAR` (ou o cofre);
/// sem valor nem padrão, o provedor fica de fora até a variável existir.
pub const CATALOGO: &[(&str, Catalogado)] = &[
    ("gemini", Catalogado { nome: "Google AI Studio (Gemini)", base_url: "https://generativelanguage.googleapis.com/v1beta/openai" }),
    ("groq", Catalogado { nome: "Groq", base_url: "https://api.groq.com/openai/v1" }),
    ("openrouter", Catalogado { nome: "OpenRouter", base_url: "https://openrouter.ai/api/v1" }),
    ("nvidia", Catalogado { nome: "NVIDIA NIM", base_url: "https://integrate.api.nvidia.com/v1" }),
    ("zai", Catalogado { nome: "Z.ai (GLM)", base_url: "https://api.z.ai/api/paas/v4" }),
    // Região em ORION_BEDROCK_REGION (padrão us-east-1); a chave é uma Amazon Bedrock API key.
    ("bedrock", Catalogado { nome: "Amazon Bedrock", base_url: "https://bedrock-runtime.{ORION_BEDROCK_REGION|us-east-1}.amazonaws.com/openai/v1" }),
    ("cohere", Catalogado { nome: "Cohere", base_url: "https://api.cohere.ai/compatibility/v1" }),
    // ID da conta em ORION_CLOUDFLARE_ACCOUNT_ID; a chave é um API token com permissão de Workers AI.
    ("cloudflare", Catalogado { nome: "Cloudflare Workers AI", base_url: "https://api.cloudflare.com/client/v4/accounts/{ORION_CLOUDFLARE_ACCOUNT_ID}/ai/v1" }),
    ("huggingface", Catalogado { nome: "Hugging Face", base_url: "https://router.huggingface.co/v1" }),
    ("ollama_cloud", Catalogado { nome: "Ollama (nuvem)", base_url: "https://ollama.com/v1" }),
    ("vercel", Catalogado { nome: "Vercel AI Gateway", base_url: "https://ai-gateway.vercel.sh/v1" }),
    ("pollinations", Catalogado { nome: "Pollinations", base_url: "https://gen.pollinations.ai/v1" }),
    ("siliconflow", Catalogado { nome: "SiliconFlow", base_url: "https://api.siliconflow.com/v1" }),
    ("llm7", Catalogado { nome: "LLM7", base_url: "https://api.llm7.io/v1" }),
    ("ovh", Catalogado { nome: "OVHcloud AI Endpoints", base_url: "https://oai.endpoints.kepler.ai.cloud.ovh.net/v1" }),
    ("kilo", Catalogado { nome: "Kilo Code", base_url: "https://api.kilo.ai/api/gateway" }),
    ("aionlabs", Catalogado { nome: "AionLabs", base_url: "https://api.aionlabs.ai/v1" }),
    // A Gonka é uma rede descentralizada: o endereço é o do broker que você usa (ORION_GONKA_URL, https, termina em /v1).
    ("gonka", Catalogado { nome: "Gonka", base_url: "{ORION_GONKA_URL}" }),
    ("opencode", Catalogado { nome: "OpenCode Zen", base_url: "https://opencode.ai/zen/v1" }),
];

/// Serviços de nuvem que não são chat (voz, embeddings, imagem): a chave vive no mesmo lugar
/// (`ORION_KEY_<ID>`), mas eles não entram na ordem de provedores de modelo.
pub const SERVICOS: &[(&str, &str, &str)] = &[
    ("elevenlabs", "ElevenLabs", "voz (TTS) e transcrição"),
    ("assemblyai", "AssemblyAI", "transcrição"),
    ("deepgram", "Deepgram", "transcrição"),
    ("gladia", "Gladia", "transcrição"),
    ("jina", "Jina AI", "embeddings e rerank"),
    ("voyage", "Voyage AI", "embeddings e rerank"),
    ("stability", "Stability AI", "imagem"),
];

/// Troca `{VAR}` / `{VAR|padrão}` pelo valor do ambiente ou do cofre. Sem valor, o token fica.
pub fn resolver(url: &str) -> String {
    let mut out = String::new();
    let mut resto = url;
    while let Some(i) = resto.find('{') {
        out.push_str(&resto[..i]);
        let Some(f) = resto[i..].find('}') else { break };
        let token = &resto[i + 1..i + f];
        let (nome, padrao) = token.split_once('|').map_or((token, None), |(n, p)| (n, Some(p)));
        match crate::secrets::get_secret(nome).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).or(padrao.map(String::from)) {
            Some(v) => out.push_str(v.trim_end_matches('/')),
            None => out.push_str(&resto[i..=i + f]),
        }
        resto = &resto[i + f + 1..];
    }
    out.push_str(resto);
    out
}

pub fn catalogado(id: &str) -> Option<&'static Catalogado> {
    CATALOGO.iter().find(|(k, _)| *k == id).map(|(_, c)| c)
}

pub const CAMADAS_CONF: [&str; 4] = ["padrao", "rapido", "pesado", "visao"];
static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9_-]{0,23}$").unwrap());

/// Um item de `ORION_PROVEDORES`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProvedorConf {
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub padrao: String,
    #[serde(default)]
    pub rapido: String,
    #[serde(default)]
    pub pesado: String,
    #[serde(default)]
    pub visao: String,
    /// Chamadas por dia que o Orion se permite; 0 = sem teto.
    #[serde(default)]
    pub limite_dia: u64,
}

impl ProvedorConf {
    /// Normaliza e confere o item (equivale aos validadores do pydantic).
    pub fn validar(mut self) -> Result<Self, String> {
        self.id = self.id.trim().to_lowercase();
        if !ID.is_match(&self.id) {
            return Err("id: letras minúsculas, números, '-' ou '_' (até 24)".into());
        }
        if self.url.is_empty() && catalogado(&self.id).is_none() {
            return Err(format!("provedor '{}' fora do catálogo: informe 'url'", self.id));
        }
        if !self.url.is_empty()
            && !["https://", "http://127.0.0.1", "http://localhost"].iter().any(|p| self.url.starts_with(p))
        {
            return Err(format!("provedor '{}': url precisa ser https (ou local)", self.id));
        }
        if self.modelos().is_empty() {
            return Err(format!("provedor '{}': configure ao menos um modelo", self.id));
        }
        Ok(self)
    }

    pub fn base_url(&self) -> String {
        if !self.url.is_empty() {
            return self.url.clone();
        }
        catalogado(&self.id).map(|c| resolver(c.base_url)).unwrap_or_default()
    }

    /// Falta alguma variável do endereço (conta, região, broker): o provedor não pode ser chamado.
    pub fn endereco_completo(&self) -> bool {
        let u = self.base_url();
        !u.is_empty() && !u.contains('{') && u.starts_with("http")
    }

    /// (camada, modelo) configurados; camada "" é o padrão.
    pub fn modelos(&self) -> Vec<(String, String)> {
        [("", &self.padrao), ("rapido", &self.rapido), ("pesado", &self.pesado), ("visao", &self.visao)]
            .into_iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(c, m)| (c.to_string(), m.clone()))
            .collect()
    }
}

/// Lê `ORION_PROVEDORES` (lista JSON).
pub fn parse_provedores(json: &str) -> Result<Vec<ProvedorConf>, String> {
    if json.trim().is_empty() {
        return Ok(vec![]);
    }
    let lista: Vec<ProvedorConf> = serde_json::from_str(json).map_err(|e| format!("ORION_PROVEDORES: {e}"))?;
    let mut vistos = std::collections::HashSet::new();
    let mut out = vec![];
    for p in lista {
        // provedor que saiu do catálogo (sem 'url' própria): ignora em vez de quebrar a inicialização
        if p.url.is_empty() && REMOVIDOS.contains(&p.id.trim().to_lowercase().as_str()) {
            tracing::warn!("provedor '{}' saiu do catálogo e foi ignorado", p.id);
            continue;
        }
        let p = p.validar()?;
        if !vistos.insert(p.id.clone()) {
            return Err(format!("provedor repetido: {}", p.id));
        }
        out.push(p);
    }
    Ok(out)
}

pub fn chave_env(provedor_id: &str) -> String {
    format!("ORION_KEY_{}", provedor_id.to_uppercase().replace('-', "_"))
}

/// Modelos iniciais das cotas gratuitas; escolhas explícitas do ambiente têm precedência
/// (REGRAS.md: nuvem por padrão, custo zero; portabilidade).
pub fn defaults(id: &str) -> Option<ProvedorConf> {
    let model = match id {
        "gemini" => "gemini-3.5-flash-lite",
        "groq" => "llama-3.3-70b-versatile",
        "openrouter" => "openrouter/free",
        "nvidia" => "meta/llama-3.1-8b-instruct",
        "zai" => "glm-4.5-flash",
        "bedrock" => "openai.gpt-oss-120b-1:0",
        "cohere" => "command-a-03-2025",
        "cloudflare" => "@cf/openai/gpt-oss-120b",
        "huggingface" => "openai/gpt-oss-120b",
        "ollama_cloud" => "gpt-oss:120b",
        "vercel" => "openai/gpt-oss-120b",
        "pollinations" => "openai",
        "siliconflow" => "Qwen/Qwen3-8B",
        "llm7" => "gpt-4o-mini",
        "ovh" => "gpt-oss-120b",
        "kilo" => "kilo-auto/free",
        "aionlabs" => "aion-2.0",
        "gonka" => "Qwen/Qwen3-235B-A22B-Instruct-2507-FP8",
        "opencode" => "deepseek-v4-flash",
        _ => return None,
    };
    Some(ProvedorConf { id: id.into(), padrao: model.into(), ..Default::default() })
}

/// Ids que já existiram no catálogo e saíram (o Antônio não tem chave deles): quem os guardou no
/// banco ou no `.env` não deve quebrar a inicialização.
pub const REMOVIDOS: [&str; 4] = ["cerebras", "mistral", "github", "inception"];
