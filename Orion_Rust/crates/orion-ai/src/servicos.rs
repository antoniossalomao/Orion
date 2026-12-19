//! Serviços de nuvem por papel que não são chat: embeddings, rerank, imagem, transcrição e voz.
//!
//! Cada serviço lê a chave de `ORION_KEY_<ID>` (cofre do SO ou ambiente), igual aos provedores de
//! modelo. A chave vai só em cabeçalho, nunca na URL nem em mensagem de erro, e toda chamada entra
//! no registro de saída sem o conteúdo (REGRAS.md: toda saída de dado fica registrada; segredos
//! nunca em log). Funções bloqueantes: quem chama de código assíncrono usa `spawn_blocking`.

use crate::saidas;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const RETENTAVEL: [u16; 5] = [429, 500, 502, 503, 504];

fn cliente(segundos: u64) -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder().timeout(Duration::from_secs(segundos)).build().unwrap_or_default()
}

fn curto(corpo: &[u8]) -> String {
    String::from_utf8_lossy(corpo).chars().take(200).collect()
}

/// Uma chamada com registro de saída e nova tentativa em 429/5xx (espera crescente). Devolve o corpo
/// só com 2xx; o erro nunca leva a chave nem a URL.
#[allow(clippy::too_many_arguments)]
fn chamar(
    provedor: &str,
    tipo: &str,
    modelo: &str,
    conteudo: &str,
    tentativas: u32,
    espera_s: f64,
    montar: &dyn Fn() -> reqwest::blocking::RequestBuilder,
    enviados: usize,
) -> Result<(Vec<u8>, Option<String>), String> {
    for tentativa in 0..=tentativas {
        let inicio = Instant::now();
        // F27.02: no modo offline o pedido não sai (nem para a contagem de tentativas)
        let (cliente, pedido) = montar().build_split();
        let pedido = pedido.map_err(|_| format!("{provedor}: pedido inválido"))?;
        crate::rede::exigir_url(pedido.url().as_str()).map_err(|e| e.to_string())?;
        let r = cliente.execute(pedido);
        let (erro, ra) = match r {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let ra = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<f64>().ok());
                let mime = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(|v| v.split(';').next().unwrap_or("").trim().to_lowercase());
                let corpo = resp.bytes().unwrap_or_default();
                saidas::registrar(provedor, tipo, status < 400, inicio.elapsed().as_secs_f64() * 1000.0, modelo, enviados, corpo.len(), conteudo);
                if status < 400 {
                    return Ok((corpo.to_vec(), mime));
                }
                if !RETENTAVEL.contains(&status) {
                    return Err(format!("{provedor} recusou (HTTP {status}): {}", curto(&corpo)));
                }
                (format!("HTTP {status}"), ra.unwrap_or(0.0))
            }
            Err(e) => {
                saidas::registrar(provedor, tipo, false, inicio.elapsed().as_secs_f64() * 1000.0, modelo, enviados, 0, conteudo);
                (if e.is_timeout() { "ReadTimeout".into() } else { "ConnectError".into() }, 0.0)
            }
        };
        if tentativa == tentativas {
            return Err(format!("{provedor} indisponível depois de {} tentativas ({erro})", tentativa + 1));
        }
        // `Retry-After` vem de fora: infinito ou enorme travaria a thread (ou daria pânico)
        let ra = if ra.is_finite() { ra.clamp(0.0, 60.0) } else { 0.0 };
        std::thread::sleep(Duration::from_secs_f64((espera_s * 2f64.powi(tentativa as i32)).max(ra)));
    }
    Err("inalcançável".into())
}

// ── embeddings e rerank (Jina, Voyage, Cohere) ──────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motor {
    Jina,
    Voyage,
    Cohere,
}

impl Motor {
    pub fn de_id(id: &str) -> Option<Self> {
        match id {
            "jina" => Some(Motor::Jina),
            "voyage" => Some(Motor::Voyage),
            "cohere" => Some(Motor::Cohere),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Motor::Jina => "jina",
            Motor::Voyage => "voyage",
            Motor::Cohere => "cohere",
        }
    }

    pub fn base(self) -> &'static str {
        match self {
            Motor::Jina => "https://api.jina.ai/v1",
            Motor::Voyage => "https://api.voyageai.com/v1",
            Motor::Cohere => "https://api.cohere.com/v2",
        }
    }

    pub fn modelo_embed(self) -> &'static str {
        match self {
            Motor::Jina => "jina-embeddings-v3",
            Motor::Voyage => "voyage-3.5",
            Motor::Cohere => "embed-v4.0",
        }
    }

    pub fn modelo_rerank(self) -> &'static str {
        match self {
            Motor::Jina => "jina-reranker-v2-base-multilingual",
            Motor::Voyage => "rerank-2.5",
            Motor::Cohere => "rerank-v3.5",
        }
    }

    fn lote(self) -> usize {
        match self {
            Motor::Jina => 64,
            Motor::Voyage => 128,
            Motor::Cohere => 96,
        }
    }
}

pub struct RemoteEmbedder {
    motor: Motor,
    key: String,
    model: String,
    dim: usize,
    base: String,
    client: reqwest::blocking::Client,
    retries: u32,
    backoff_s: f64,
}

impl RemoteEmbedder {
    pub fn new(motor: Motor, api_key: &str, model: &str, dim: usize) -> anyhow::Result<Self> {
        anyhow::ensure!(!api_key.is_empty(), "chave da API de embeddings vazia");
        Ok(RemoteEmbedder {
            motor,
            key: api_key.into(),
            model: if model.is_empty() { motor.modelo_embed().into() } else { model.into() },
            dim,
            base: motor.base().into(),
            client: cliente(30),
            retries: 3,
            backoff_s: 1.0,
        })
    }

    pub fn com_base(mut self, base: &str, retries: u32, backoff_s: f64) -> Self {
        self.base = base.trim_end_matches('/').into();
        self.retries = retries;
        self.backoff_s = backoff_s;
        self
    }

    fn corpo(&self, textos: &[String], consulta: bool) -> (String, Value) {
        match self.motor {
            Motor::Jina => (
                format!("{}/embeddings", self.base),
                json!({"model": self.model, "task": if consulta {"retrieval.query"} else {"retrieval.passage"}, "dimensions": self.dim, "input": textos}),
            ),
            Motor::Voyage => (
                format!("{}/embeddings", self.base),
                json!({"model": self.model, "input_type": if consulta {"query"} else {"document"}, "output_dimension": self.dim, "input": textos}),
            ),
            Motor::Cohere => (
                format!("{}/embed", self.base),
                json!({"model": self.model, "input_type": if consulta {"search_query"} else {"search_document"}, "embedding_types": ["float"], "output_dimension": self.dim, "texts": textos}),
            ),
        }
    }

    fn vetores(&self, corpo: &[u8], esperados: usize) -> anyhow::Result<Vec<Vec<f32>>> {
        let v: Value = serde_json::from_slice(corpo).map_err(|e| anyhow::anyhow!("resposta de embeddings fora do formato: {e}"))?;
        let lista: Vec<&Value> = match self.motor {
            Motor::Cohere => v["embeddings"]["float"].as_array().map(|a| a.iter().collect()).unwrap_or_default(),
            _ => v["data"].as_array().map(|a| a.iter().map(|e| &e["embedding"]).collect()).unwrap_or_default(),
        };
        let vetores: Vec<Vec<f32>> = lista.iter().map(|e| e.as_array().map(|a| a.iter().filter_map(Value::as_f64).map(|x| x as f32).collect()).unwrap_or_default()).collect();
        if vetores.len() != esperados || vetores.iter().any(|v| v.len() != self.dim) {
            anyhow::bail!("esperava {esperados} vetores de {} dimensões, veio {}", self.dim, vetores.len());
        }
        Ok(vetores)
    }

    fn embed_task(&self, textos: &[String], consulta: bool) -> anyhow::Result<Vec<Vec<f32>>> {
        let mut saida = vec![];
        for lote in textos.chunks(self.motor.lote()) {
            let (url, corpo) = self.corpo(lote, consulta);
            let enviados = corpo.to_string().len();
            let montar = || self.client.post(&url).bearer_auth(&self.key).json(&corpo);
            let (resp, _) = chamar(self.motor.id(), "embed", &self.model, "texto", self.retries, self.backoff_s, &montar, enviados).map_err(anyhow::Error::msg)?;
            saida.extend(self.vetores(&resp, lote.len())?);
        }
        Ok(saida)
    }
}

impl orion_store::Embedder for RemoteEmbedder {
    fn dim(&self) -> usize {
        self.dim
    }
    fn embed(&self, texts: &[String]) -> anyhow::Result<Vec<Vec<f32>>> {
        self.embed_task(texts, false)
    }
    fn embed_query(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        Ok(self.embed_task(&[text.to_string()], true)?.remove(0))
    }
}

/// Reordena os candidatos da busca pelo rerank do provedor. Nota entre 0 e 1 por trecho, na ordem de entrada.
pub struct RemoteReranker {
    motor: Motor,
    key: String,
    model: String,
    base: String,
    client: reqwest::blocking::Client,
}

impl RemoteReranker {
    pub fn new(motor: Motor, api_key: &str, model: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(!api_key.is_empty(), "chave da API de rerank vazia");
        Ok(RemoteReranker {
            motor,
            key: api_key.into(),
            model: if model.is_empty() { motor.modelo_rerank().into() } else { model.into() },
            base: motor.base().into(),
            client: cliente(30),
        })
    }

    pub fn com_base(mut self, base: &str) -> Self {
        self.base = base.trim_end_matches('/').into();
        self
    }
}

impl orion_store::Reranker for RemoteReranker {
    fn score(&self, pergunta: &str, trechos: &[String]) -> anyhow::Result<Vec<f32>> {
        if trechos.is_empty() {
            return Ok(vec![]);
        }
        let corpo = match self.motor {
            Motor::Voyage => json!({"model": self.model, "query": pergunta, "documents": trechos, "top_k": trechos.len()}),
            _ => json!({"model": self.model, "query": pergunta, "documents": trechos, "top_n": trechos.len()}),
        };
        let url = format!("{}/rerank", self.base);
        let enviados = corpo.to_string().len();
        let montar = || self.client.post(&url).bearer_auth(&self.key).json(&corpo);
        let (resp, _) = chamar(self.motor.id(), "rerank", &self.model, "texto", 2, 1.0, &montar, enviados).map_err(anyhow::Error::msg)?;
        let v: Value = serde_json::from_slice(&resp).map_err(|e| anyhow::anyhow!("resposta de rerank fora do formato: {e}"))?;
        let itens = v["results"].as_array().or_else(|| v["data"].as_array()).ok_or_else(|| anyhow::anyhow!("resposta de rerank fora do formato: 'results'"))?;
        let mut notas = vec![0f32; trechos.len()];
        for it in itens {
            let (Some(i), Some(n)) = (it["index"].as_u64(), it["relevance_score"].as_f64()) else { continue };
            if (i as usize) < notas.len() {
                notas[i as usize] = (n as f32).clamp(0.0, 1.0);
            }
        }
        Ok(notas)
    }
}

// ── imagem (Stability, Pollinations) ────────────────────────────────────────

pub struct Imagem {
    pub bytes: Vec<u8>,
    pub mime: String,
}

pub const STABILITY_BASE: &str = "https://api.stability.ai";
pub const POLLINATIONS_BASE: &str = "https://gen.pollinations.ai";

/// `provedor`: `stability` ou `pollinations`. A resposta é validada por quem chama (assinatura e tamanho).
pub fn gerar_imagem(provedor: &str, chave: &str, pedido: &str, base: Option<&str>) -> Result<Imagem, String> {
    let c = cliente(90);
    match provedor {
        "stability" => {
            let url = format!("{}/v2beta/stable-image/generate/core", base.unwrap_or(STABILITY_BASE).trim_end_matches('/'));
            let montar = || {
                let form = reqwest::blocking::multipart::Form::new().text("prompt", pedido.to_string()).text("output_format", "png");
                c.post(&url).bearer_auth(chave).header("accept", "image/*").multipart(form)
            };
            let (bytes, mime) = chamar("stability", "image", "stable-image-core", "texto", 0, 0.0, &montar, pedido.len())?;
            Ok(Imagem { bytes, mime: mime.filter(|m| m.starts_with("image/")).unwrap_or_else(|| "image/png".into()) })
        }
        "pollinations" => {
            let mut url = reqwest::Url::parse(base.unwrap_or(POLLINATIONS_BASE)).map_err(|_| "endereço de imagem inválido".to_string())?;
            url.path_segments_mut().map_err(|_| "endereço de imagem inválido".to_string())?.pop_if_empty().extend(["image", pedido]);
            url.query_pairs_mut().append_pair("model", "flux").append_pair("width", "1024").append_pair("height", "1024").append_pair("nologo", "true");
            let montar = || c.get(url.clone()).bearer_auth(chave);
            let (bytes, mime) = chamar("pollinations", "image", "flux", "texto", 0, 0.0, &montar, pedido.len())?;
            Ok(Imagem { bytes, mime: mime.filter(|m| m.starts_with("image/")).unwrap_or_else(|| "image/jpeg".into()) })
        }
        outro => Err(format!("provedor de imagem desconhecido: {outro}")),
    }
}

// ── transcrição (Deepgram, AssemblyAI, Gladia, ElevenLabs) ──────────────────

pub const DEEPGRAM_BASE: &str = "https://api.deepgram.com";
pub const ASSEMBLYAI_BASE: &str = "https://api.assemblyai.com";
pub const GLADIA_BASE: &str = "https://api.gladia.io";
pub const ELEVENLABS_BASE: &str = "https://api.elevenlabs.io";

pub const MOTORES_STT: [&str; 4] = ["deepgram", "assemblyai", "gladia", "elevenlabs"];

fn esperar_resultado(provedor: &str, url: &str, cabecalho: (&str, &str), pronto: &[&str], falha: &str, extrair: &dyn Fn(&Value) -> Option<String>) -> Result<String, String> {
    let c = cliente(30);
    for _ in 0..90 {
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 20 } else { 2000 }));
        let montar = || c.get(url).header(cabecalho.0, cabecalho.1);
        let (corpo, _) = chamar(provedor, "transcribe", "", "audio", 1, 1.0, &montar, 0)?;
        let v: Value = serde_json::from_slice(&corpo).map_err(|_| "resposta da transcrição inválida".to_string())?;
        let status = v["status"].as_str().unwrap_or("");
        if pronto.contains(&status) {
            return extrair(&v).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).ok_or_else(|| "não entendi nada neste áudio".to_string());
        }
        if status == falha {
            return Err(format!("a transcrição falhou em {provedor}"));
        }
    }
    Err(format!("a transcrição em {provedor} demorou demais"))
}

/// Transcreve `audio` pelo serviço `provedor`. `base` só existe para testes. A chave nunca entra
/// em erro. Idioma fixo em português.
pub fn transcrever(provedor: &str, chave: &str, modelo: &str, audio: &[u8], arquivo: &str, mime: &str, base: Option<&str>) -> Result<String, String> {
    let c = cliente(120);
    let b = |padrao: &'static str| base.unwrap_or(padrao).trim_end_matches('/').to_string();
    let texto = match provedor {
        "deepgram" => {
            let modelo = if modelo.is_empty() { "nova-3" } else { modelo };
            // o modelo vem da configuração: vai escapado na query, nunca colado na URL
            let mut url = reqwest::Url::parse(&format!("{}/v1/listen", b(DEEPGRAM_BASE))).map_err(|_| "endereço da transcrição inválido".to_string())?;
            url.query_pairs_mut().append_pair("model", modelo).append_pair("language", "pt-BR").append_pair("smart_format", "true");
            let montar = || c.post(url.clone()).header("authorization", format!("Token {chave}")).header("content-type", mime).body(audio.to_vec());
            let (corpo, _) = chamar("deepgram", "transcribe", modelo, "audio", 1, 1.0, &montar, audio.len())?;
            let v: Value = serde_json::from_slice(&corpo).map_err(|_| "resposta da transcrição inválida".to_string())?;
            v["results"]["channels"][0]["alternatives"][0]["transcript"].as_str().unwrap_or("").to_string()
        }
        "assemblyai" => {
            let base = b(ASSEMBLYAI_BASE);
            let montar = || c.post(format!("{base}/v2/upload")).header("authorization", chave).body(audio.to_vec());
            let (corpo, _) = chamar("assemblyai", "transcribe", "upload", "audio", 1, 1.0, &montar, audio.len())?;
            let url_audio = serde_json::from_slice::<Value>(&corpo).ok().and_then(|v| v["upload_url"].as_str().map(String::from)).ok_or("resposta do envio inválida")?;
            let mut pedido = json!({"audio_url": url_audio, "language_code": "pt"});
            if !modelo.is_empty() {
                pedido["speech_models"] = json!([modelo]);
            }
            let montar = || c.post(format!("{base}/v2/transcript")).header("authorization", chave).json(&pedido);
            let (corpo, _) = chamar("assemblyai", "transcribe", modelo, "audio", 1, 1.0, &montar, 0)?;
            let id = serde_json::from_slice::<Value>(&corpo).ok().and_then(|v| v["id"].as_str().map(String::from)).ok_or("resposta da transcrição inválida")?;
            esperar_resultado("assemblyai", &format!("{base}/v2/transcript/{id}"), ("authorization", chave), &["completed"], "error", &|v| v["text"].as_str().map(String::from))?
        }
        "gladia" => {
            let base = b(GLADIA_BASE);
            let montar = || {
                let parte = reqwest::blocking::multipart::Part::bytes(audio.to_vec()).file_name(arquivo.to_string()).mime_str(mime).unwrap_or_else(|_| reqwest::blocking::multipart::Part::bytes(audio.to_vec()));
                c.post(format!("{base}/v2/upload")).header("x-gladia-key", chave).multipart(reqwest::blocking::multipart::Form::new().part("audio", parte))
            };
            let (corpo, _) = chamar("gladia", "transcribe", "upload", "audio", 1, 1.0, &montar, audio.len())?;
            let url_audio = serde_json::from_slice::<Value>(&corpo).ok().and_then(|v| v["audio_url"].as_str().map(String::from)).ok_or("resposta do envio inválida")?;
            let pedido = json!({"audio_url": url_audio, "language_config": {"languages": ["pt"], "code_switching": false}});
            let montar = || c.post(format!("{base}/v2/pre-recorded")).header("x-gladia-key", chave).json(&pedido);
            let (corpo, _) = chamar("gladia", "transcribe", "", "audio", 1, 1.0, &montar, 0)?;
            let id = serde_json::from_slice::<Value>(&corpo).ok().and_then(|v| v["id"].as_str().map(String::from)).ok_or("resposta da transcrição inválida")?;
            esperar_resultado("gladia", &format!("{base}/v2/pre-recorded/{id}"), ("x-gladia-key", chave), &["done"], "error", &|v| v["result"]["transcription"]["full_transcript"].as_str().map(String::from))?
        }
        "elevenlabs" => {
            let modelo = if modelo.is_empty() { "scribe_v1" } else { modelo };
            let montar = || {
                let parte = reqwest::blocking::multipart::Part::bytes(audio.to_vec()).file_name(arquivo.to_string()).mime_str(mime).unwrap_or_else(|_| reqwest::blocking::multipart::Part::bytes(audio.to_vec()));
                let form = reqwest::blocking::multipart::Form::new().text("model_id", modelo.to_string()).text("language_code", "por").part("file", parte);
                c.post(format!("{}/v1/speech-to-text", b(ELEVENLABS_BASE))).header("xi-api-key", chave).multipart(form)
            };
            let (corpo, _) = chamar("elevenlabs", "transcribe", modelo, "audio", 1, 1.0, &montar, audio.len())?;
            let v: Value = serde_json::from_slice(&corpo).map_err(|_| "resposta da transcrição inválida".to_string())?;
            v["text"].as_str().unwrap_or("").to_string()
        }
        outro => return Err(format!("serviço de transcrição desconhecido: {outro}")),
    };
    let texto = texto.trim().to_string();
    if texto.is_empty() {
        return Err("não entendi nada neste áudio".into());
    }
    Ok(texto)
}

// ── voz (ElevenLabs) ────────────────────────────────────────────────────────

/// Voz padrão (Adam, calma e grave); troque por `ORION_VOICE_ELEVENLABS_VOICE`.
pub const ELEVENLABS_VOZ: &str = "pNInz6obpgDQGcFmaJgB";
pub const ELEVENLABS_MODELO: &str = "eleven_multilingual_v2";
/// PCM 16 bits mono, 24 kHz: o chamador põe o cabeçalho WAV.
pub const ELEVENLABS_PCM_HZ: u32 = 24_000;

pub fn elevenlabs_falar(chave: &str, voz: &str, modelo: &str, texto: &str, base: Option<&str>) -> Result<Vec<u8>, String> {
    if !voz.chars().all(|c| c.is_ascii_alphanumeric()) || voz.is_empty() {
        return Err("ID de voz do ElevenLabs inválido".into());
    }
    let c = cliente(60);
    let url = format!("{}/v1/text-to-speech/{voz}?output_format=pcm_{ELEVENLABS_PCM_HZ}", base.unwrap_or(ELEVENLABS_BASE).trim_end_matches('/'));
    let corpo = json!({"text": texto, "model_id": modelo});
    let montar = || c.post(&url).header("xi-api-key", chave).json(&corpo);
    let (pcm, _) = chamar("elevenlabs", "tts", modelo, "texto", 1, 1.0, &montar, texto.len())?;
    if pcm.is_empty() {
        return Err("o ElevenLabs não devolveu áudio".into());
    }
    Ok(pcm)
}
