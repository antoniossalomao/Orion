//! llama.cpp estático no worker; pesos/contexto são liberados quando ele termina.
//! F03.14: o worker atende um pedido por linha e mantém o modelo carregado entre eles; quem decide
//! quando ele termina é o Orion, fechando a entrada depois do prazo sem uso.
use anyhow::ensure;
use llama_cpp_2::{
    context::params::{KvCacheType, LlamaContextParams},
    context::LlamaContext,
    token::LlamaToken,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaChatMessage, LlamaModel},
    sampling::LlamaSampler,
};
use orion_local::protocol::{Request, Response, MAX_REQUEST};
use std::io::{BufRead, Read, Write};
use std::num::NonZeroU32;
use std::path::PathBuf;

fn emit(event: Response) -> anyhow::Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &event)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

/// Pesos carregados e com que escolha de GPU; outro modelo ou outra escolha recarrega.
struct Loaded {
    path: PathBuf,
    gpu: bool,
    model: LlamaModel,
}

pub fn worker() -> anyhow::Result<()> {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let limit = orion_local::ram_limit(system.total_memory());
    let mut backend: Option<LlamaBackend> = None;
    let mut loaded: Option<Loaded> = None;
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    // Fim da entrada encerra o worker e devolve pesos e contexto ao sistema.
    while let Some(request) = next_request(&mut input)? {
        orion_local::job::require_current_limit(limit)?;
        let result = serve(&mut backend, &mut loaded, &request);
        if result.is_err() {
            // Nunca imprimir prompt, caminho, pesos ou erro nativo no protocolo/log.
            emit(Response::Error {
                message: "inferência local falhou; confira modelo, memória e suporte Vulkan".into(),
            })?;
            return result;
        }
    }
    Ok(())
}

/// Lê o próximo pedido: uma linha JSON. Sem quebra de linha antes do fim da entrada também vale (um
/// pedido só, o formato antigo). `None` quando a entrada acabou.
fn next_request(input: &mut impl BufRead) -> anyhow::Result<Option<Request>> {
    let mut line = Vec::new();
    if input.take(MAX_REQUEST + 2).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    if line.is_empty() {
        return Ok(None);
    }
    ensure!(line.len() as u64 <= MAX_REQUEST, "pedido local grande demais");
    let request: Request = serde_json::from_slice(&line)?;
    request.validate()?;
    Ok(Some(request))
}

/// Carrega o modelo só quando chega o primeiro pedido, que só vem depois de o teto estar aplicado.
fn serve(backend: &mut Option<LlamaBackend>, loaded: &mut Option<Loaded>, r: &Request) -> anyhow::Result<()> {
    if backend.is_none() {
        let mut fresh = LlamaBackend::init()?;
        fresh.void_logs();
        *backend = Some(fresh);
    }
    let Some(backend) = backend.as_ref() else {
        anyhow::bail!("backend local indisponível");
    };
    let gpu = r.gpu && cfg!(feature = "vulkan") && backend.supports_gpu_offload();
    ensure!(!r.gpu || gpu, "Vulkan indisponível; selecione CPU explicitamente");
    if !loaded.as_ref().is_some_and(|l| l.path == r.model && l.gpu == gpu) {
        // Libera os pesos anteriores antes de carregar outros: os dois juntos podem passar do teto.
        *loaded = None;
        // Sem mmap: a memória comprometida dos pesos entra no teto imposto pelo Windows.
        let params = LlamaModelParams::default()
            .with_n_gpu_layers(if gpu { 999 } else { 0 })
            .with_use_mmap(false);
        let model = LlamaModel::load_from_file(backend, &r.model, &params)?;
        *loaded = Some(Loaded {
            path: r.model.clone(),
            gpu,
            model,
        });
    }
    let Some(current) = loaded.as_ref() else {
        anyhow::bail!("modelo local não carregado");
    };
    generate(backend, &current.model, r)
}

/// Uma resposta com o modelo já carregado. O contexto (cache de atenção) é desta resposta só e sai
/// da memória ao terminar; os pesos ficam.
fn generate(backend: &LlamaBackend, model: &LlamaModel, r: &Request) -> anyhow::Result<()> {
    let messages = r
        .messages
        .iter()
        .map(|m| LlamaChatMessage::new(m.role.clone(), m.content.clone()))
        .collect::<Result<Vec<_>, _>>()?;
    let template = model.chat_template(None)?;
    let prompt = model.apply_chat_template(&template, &messages, true)?;
    let vocab = model.vocab();
    let tokens = vocab.tokenize(prompt.as_bytes(), true, true);
    ensure!(
        !tokens.is_empty() && tokens.len() + r.max_tokens as usize <= r.context as usize,
        "conversa excede o contexto local; reduza-a antes de reenviar"
    );
    let threads = std::thread::available_parallelism().map(|v| v.get().min(8) as i32).unwrap_or(2);
    let base = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(r.context))
        .with_n_batch(256)
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    // L7: cache de atenção em 8 bits exige atenção "flash"; se o backend recusar, volta ao f16
    // em vez de falhar (a resposta é a mesma, só gasta mais memória).
    let mut context = match r.kv_q8 {
        true => model
            .new_context(
                backend,
                base.clone().with_type_k(KvCacheType::Q8_0).with_type_v(KvCacheType::Q8_0).with_flash_attention_policy(FLASH_ATTN_ENABLED),
            )
            .or_else(|_| model.new_context(backend, base))?,
        false => model.new_context(backend, base)?,
    };
    let mut batch = LlamaBatch::new(256, 1);
    let mut history: Vec<i32> = tokens.iter().map(|t| t.0).collect();
    prefill(&mut context, &mut batch, &tokens)?;
    let mut sampler = LlamaSampler::greedy();
    let mut pending = Vec::new();
    let mut draft_max = r.draft_len as usize;
    let mut produced = 0u32;
    let mut next_token = sampler.sample(&context, -1);
    while produced < r.max_tokens {
        if vocab.is_eog(next_token) {
            break;
        }
        emit_piece(&vocab.token_to_piece(next_token, false, None), &mut pending)?;
        history.push(next_token.0);
        produced += 1;
        if produced >= r.max_tokens {
            break;
        }
        // L1: propõe o que veio depois da última vez que estes tokens apareceram e confere tudo num
        // só passo. Só vale o que a amostragem gulosa escolheria; o resto é descartado do cache.
        let pos = history.len() as i32 - 1;
        let remaining = (r.max_tokens - produced) as usize;
        let proposal = orion_local::lookup::draft(&history, draft_max.min(remaining).min(200));
        batch.clear();
        batch.add(next_token, pos, &[0], true)?;
        for (i, d) in proposal.iter().enumerate() {
            batch.add(LlamaToken(*d), pos + 1 + i as i32, &[0], true)?;
        }
        context.decode(&mut batch)?;
        let mut accepted = 0usize;
        let mut following = sampler.sample(&context, 0);
        while accepted < proposal.len() && following.0 == proposal[accepted] && !vocab.is_eog(following) {
            emit_piece(&vocab.token_to_piece(following, false, None), &mut pending)?;
            history.push(following.0);
            produced += 1;
            accepted += 1;
            if produced >= r.max_tokens {
                break;
            }
            following = sampler.sample(&context, accepted as i32);
        }
        if accepted < proposal.len() {
            let first_dropped = (pos + 1 + accepted as i32) as u32;
            if context.kv_cache_seq_rm(0, Some(first_dropped), None).is_err() {
                // Este modelo não aceita cortar o cache pela metade: refaz o cache só com o texto
                // aceito e deixa de propor rascunhos nesta resposta.
                context.clear_kv_cache();
                let accepted_tokens: Vec<LlamaToken> = history.iter().map(|t| LlamaToken(*t)).collect();
                prefill(&mut context, &mut batch, &accepted_tokens)?;
                draft_max = 0;
            }
        }
        next_token = following;
    }
    if !pending.is_empty() {
        emit(Response::Text {
            text: String::from_utf8_lossy(&pending).into_owned(),
        })?;
    }
    emit(Response::Done)
}

/// Valor de `LLAMA_FLASH_ATTN_TYPE_ENABLED` (llama.h).
const FLASH_ATTN_ENABLED: i32 = 1;

/// Manda os tokens ao modelo em blocos de 256; só o último pede os números da próxima palavra.
fn prefill(context: &mut LlamaContext<'_>, batch: &mut LlamaBatch, tokens: &[LlamaToken]) -> anyhow::Result<()> {
    for (chunk_index, chunk) in tokens.chunks(256).enumerate() {
        batch.clear();
        for (i, token) in chunk.iter().enumerate() {
            let position = chunk_index * 256 + i;
            batch.add(*token, position as i32, &[0], position + 1 == tokens.len())?;
        }
        context.decode(batch)?;
    }
    Ok(())
}

/// Envia o texto de um token, segurando bytes de um caractere UTF-8 ainda incompleto.
fn emit_piece(piece: &[u8], pending: &mut Vec<u8>) -> anyhow::Result<()> {
    pending.extend_from_slice(piece);
    match std::str::from_utf8(pending) {
        Ok(text) => {
            if !text.is_empty() {
                emit(Response::Text { text: text.into() })?;
            }
            pending.clear();
        }
        Err(e) if e.error_len().is_some() => {
            emit(Response::Text {
                text: String::from_utf8_lossy(pending).into_owned(),
            })?;
            pending.clear();
        }
        Err(_) => {}
    }
    Ok(())
}
