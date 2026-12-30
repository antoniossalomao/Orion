//! llama.cpp estático no worker; pesos/contexto são liberados quando ele termina.
//! F03.14: o worker atende um pedido por linha e mantém o modelo carregado entre eles; quem decide
//! quando ele termina é o Orion, fechando a entrada depois do prazo sem uso.
//! F03.27: com o projetor de imagem (`mmproj`), o mesmo worker lê imagens (Moondream 2, MiniCPM-V)
//! pelo `mtmd` do llama.cpp. A imagem chega pela entrada e nunca sai do processo.
//! F03.28: com ferramentas, o texto vai em ChatML com as definições; a resposta sai como texto e o Orion
//! separa as chamadas (o worker nunca executa nada).
use anyhow::ensure;
use llama_cpp_2::{
    context::params::{KvCacheType, LlamaContextParams},
    context::LlamaContext,
    token::LlamaToken,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaChatMessage, LlamaChatTemplate, LlamaModel},
    mtmd::{MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText},
    sampling::LlamaSampler,
};
use base64::Engine as _;
use orion_local::protocol::{Request, Response, MAX_IMAGE_BYTES, MAX_REQUEST, MAX_VISION_REQUEST, MEDIA_MARKER};
use orion_local::vram::ALL_LAYERS;
use orion_local::tools;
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

/// Pesos carregados e com quantas camadas na GPU foram pedidas; outro modelo ou outro plano recarrega.
/// O projetor de imagem vem antes dos pesos: é descartado primeiro, porque aponta para eles.
struct Loaded {
    path: PathBuf,
    wanted: u32,
    gpu: bool,
    projector: Option<(PathBuf, MtmdContext)>,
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
                message: "inferência local falhou; confira modelo, memória e o driver da placa".into(),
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
    // Pedido com imagem pode ser maior; sem imagem, o teto de texto vale depois de ler.
    if input.take(MAX_VISION_REQUEST + 2).read_until(b'\n', &mut line)? == 0 {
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
    ensure!(line.len() as u64 <= MAX_VISION_REQUEST, "pedido local grande demais");
    let request: Request = serde_json::from_slice(&line)?;
    ensure!(!request.images.is_empty() || line.len() as u64 <= MAX_REQUEST, "pedido local grande demais");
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
    // Sem placa compatível (ou build sem GPU) o pedido de GPU vira CPU em vez de falhar: o gerente de VRAM
    // do Orion já conta com isso e lê o que ficou de fato na placa pela resposta `Loaded`.
    let offload = cfg!(any(feature = "vulkan", feature = "cuda")) && backend.supports_gpu_offload();
    let wanted = if r.gpu && offload { r.gpu_layers.unwrap_or(ALL_LAYERS) } else { 0 };
    if !loaded.as_ref().is_some_and(|l| l.path == r.model && l.wanted == wanted) {
        // Libera os pesos anteriores antes de carregar outros: os dois juntos podem passar do teto.
        *loaded = None;
        let (model, layers) = load_model(backend, &r.model, wanted)?;
        emit(Response::Loaded { gpu_layers: layers })?;
        *loaded = Some(Loaded {
            path: r.model.clone(),
            wanted,
            gpu: layers > 0,
            projector: None,
            model,
        });
    }
    let Some(current) = loaded.as_mut() else {
        anyhow::bail!("modelo local não carregado");
    };
    let Some(mmproj) = r.mmproj.as_ref() else {
        return generate(backend, &current.model, r);
    };
    if !current.projector.as_ref().is_some_and(|(p, _)| p == mmproj) {
        current.projector = None;
        let params = MtmdContextParams {
            use_gpu: current.gpu,
            print_timings: false,
            n_threads: threads(),
            media_marker: std::ffi::CString::new(MEDIA_MARKER)?,
            image_min_tokens: -1,
            image_max_tokens: -1,
        };
        let path = mmproj.to_str().ok_or_else(|| anyhow::anyhow!("caminho do projetor inválido"))?;
        let projector = MtmdContext::init_from_file(path, &current.model, &params)?;
        ensure!(projector.support_vision(), "o projetor não lê imagens");
        current.projector = Some((mmproj.clone(), projector));
    }
    let Some((_, projector)) = current.projector.as_mut() else {
        anyhow::bail!("projetor de imagem não carregado");
    };
    generate_vision(backend, &current.model, projector, r)
}

/// Carrega com as camadas pedidas; se a placa recusar (memória de vídeo acabou no meio), tenta com metade
/// e por fim na CPU. Devolve o modelo e quantas camadas ficaram de fato na GPU.
fn load_model(backend: &LlamaBackend, path: &std::path::Path, wanted: u32) -> anyhow::Result<(LlamaModel, u32)> {
    let mut attempts = vec![wanted];
    if wanted > 0 {
        attempts.push(wanted.min(256) / 2);
        attempts.push(0);
    }
    attempts.dedup();
    let mut last = None;
    for layers in attempts {
        // Sem mmap: a memória comprometida dos pesos entra no teto imposto pelo Windows.
        let params = LlamaModelParams::default().with_n_gpu_layers(layers).with_use_mmap(false);
        match LlamaModel::load_from_file(backend, path, &params) {
            Ok(model) => {
                let on_gpu = layers.min(model.n_layer());
                return Ok((model, on_gpu));
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.map(anyhow::Error::from).unwrap_or_else(|| anyhow::anyhow!("modelo local não carregou")))
}

fn threads() -> i32 {
    std::thread::available_parallelism().map(|v| v.get().min(8) as i32).unwrap_or(2)
}

/// Maior lado da imagem entregue ao projetor; acima disso ela é reduzida (memória dentro do teto).
const MAX_SIDE: u32 = 2048;

/// Decodifica a imagem para RGB (JPEG, PNG e WebP pelo `image`; o resto pelo leitor do llama.cpp).
fn bitmap(projector: &MtmdContext, b64: &str) -> anyhow::Result<MtmdBitmap> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
    ensure!(!bytes.is_empty() && bytes.len() <= MAX_IMAGE_BYTES, "imagem fora do teto");
    match image::load_from_memory(&bytes) {
        Ok(img) => {
            let img = if img.width() > MAX_SIDE || img.height() > MAX_SIDE { img.thumbnail(MAX_SIDE, MAX_SIDE) } else { img };
            let rgb = img.to_rgb8();
            Ok(MtmdBitmap::from_image_data(rgb.width(), rgb.height(), rgb.as_raw())?)
        }
        Err(_) => Ok(MtmdBitmap::from_buffer(projector, &bytes, false)?),
    }
}

/// O texto do pedido no formato do modelo. Sem modelo de conversa no GGUF (o Moondream 2 não traz),
/// vai no formato de pergunta e resposta que ele aprendeu.
fn vision_prompt(model: &LlamaModel, r: &Request) -> anyhow::Result<String> {
    let messages = r.messages.iter().map(|m| LlamaChatMessage::new(m.role.clone(), m.content.clone())).collect::<Result<Vec<_>, _>>()?;
    if let Ok(template) = model.chat_template(None) {
        if let Ok(prompt) = model.apply_chat_template(&template, &messages, true) {
            return Ok(prompt);
        }
    }
    let mut prompt = String::new();
    for m in &r.messages {
        match m.role.as_str() {
            "system" => prompt.push_str(&format!("{}\n\n", m.content)),
            "assistant" => prompt.push_str(&format!(" {}\n\n", m.content)),
            _ => {
                let (midia, pergunta): (Vec<&str>, Vec<&str>) = m.content.split('\n').partition(|l| l.trim() == MEDIA_MARKER);
                for marcador in midia {
                    prompt.push_str(marcador);
                    prompt.push_str("\n\n");
                }
                prompt.push_str(&format!("Question: {}\n\nAnswer:", pergunta.join("\n").trim()));
            }
        }
    }
    Ok(prompt)
}

/// Uma resposta sobre imagens: texto e imagens passam pelo projetor, depois a geração segue como
/// no texto (gulosa, sem rascunho). O contexto é desta resposta só.
fn generate_vision(backend: &LlamaBackend, model: &LlamaModel, projector: &mut MtmdContext, r: &Request) -> anyhow::Result<()> {
    let prompt = vision_prompt(model, r)?;
    let bitmaps = r.images.iter().map(|b| bitmap(projector, b)).collect::<anyhow::Result<Vec<_>>>()?;
    let refs: Vec<&MtmdBitmap> = bitmaps.iter().collect();
    let chunks = projector.tokenize(MtmdInputText { text: prompt, add_special: true, parse_special: true }, &refs)?;
    ensure!(
        chunks.total_tokens() + r.max_tokens as usize <= r.context as usize,
        "imagem e conversa excedem o contexto local; reduza-as antes de reenviar"
    );
    let threads = threads();
    // A imagem entra num lote só: alguns projetores pedem atenção não causal sobre ela inteira.
    let n_batch = r.context.min(2048);
    let params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(r.context))
        .with_n_batch(n_batch)
        .with_n_ubatch(n_batch)
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    let mut context = model.new_context(backend, params)?;
    let mut n_past = chunks.eval_chunks(projector, &mut context, 0, 0, n_batch as i32, true)?;
    let vocab = model.vocab();
    let mut sampler = LlamaSampler::greedy();
    let mut batch = LlamaBatch::new(1, 1);
    let mut pending = Vec::new();
    let mut produced = 0u32;
    let mut next_token = sampler.sample(&context, -1);
    while produced < r.max_tokens && !vocab.is_eog(next_token) {
        emit_piece(&vocab.token_to_piece(next_token, false, None), &mut pending)?;
        produced += 1;
        if produced >= r.max_tokens {
            break;
        }
        batch.clear();
        batch.add(next_token, n_past, &[0], true)?;
        n_past += 1;
        context.decode(&mut batch)?;
        next_token = sampler.sample(&context, -1);
    }
    if !pending.is_empty() {
        emit(Response::Text {
            text: String::from_utf8_lossy(&pending).into_owned(),
        })?;
    }
    emit(Response::Done)
}

/// Uma resposta com o modelo já carregado. O contexto (cache de atenção) é desta resposta só e sai
/// da memória ao terminar; os pesos ficam.
fn generate(backend: &LlamaBackend, model: &LlamaModel, r: &Request) -> anyhow::Result<()> {
    let template = model.chat_template(None)?;
    let prompt = text_prompt(model, &template, r)?;
    let vocab = model.vocab();
    let tokens = vocab.tokenize(prompt.as_bytes(), true, true);
    ensure!(
        !tokens.is_empty() && tokens.len() + r.max_tokens as usize <= r.context as usize,
        "conversa excede o contexto local; reduza-a antes de reenviar"
    );
    let threads = threads();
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

/// O texto do pedido no formato do modelo. F03.28: com ferramentas e modelo ChatML (Qwen, Hermes), o
/// Orion monta o texto com as ferramentas, porque o llama.cpp embutido não aplica o modelo Jinja com
/// ferramentas; em outro modelo, segue só com texto, com o aviso de reserva e os resultados como dado.
fn text_prompt(model: &LlamaModel, template: &LlamaChatTemplate, r: &Request) -> anyhow::Result<String> {
    let chat = |messages: &[orion_local::protocol::Message]| {
        messages.iter().map(|m| LlamaChatMessage::new(m.role.clone(), m.content.clone())).collect::<Result<Vec<_>, _>>()
    };
    if r.tools.is_empty() {
        return Ok(model.apply_chat_template(template, &chat(&r.messages)?, true)?);
    }
    let text = template.to_str().unwrap_or("");
    if tools::is_chatml(text) {
        return Ok(tools::chatml_prompt(&r.messages, &r.tools, tools::has_thinking(text)));
    }
    Ok(model.apply_chat_template(template, &chat(tools::reserve_messages(&r.messages).as_slice())?, true)?)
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
