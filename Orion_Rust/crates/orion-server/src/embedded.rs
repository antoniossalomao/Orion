//! REGRAS.md: modelo local só neste computador, sob as mesmas aprovações; segredos nunca em processo filho.
//! F03.28: com ferramentas no turno, o modelo de texto recebe as definições compactadas, contexto de
//! até 16 mil tokens (cache em 8 bits) e o histórico com chamadas e resultados; o texto que volta passa
//! pelo `CallParser`, e cada chamada vira `Event::ToolCall` para o agente aplicar a política de sempre.
//! F03.14: o worker pode ficar com o modelo carregado por alguns minutos depois da resposta
//! (`local_model_keep_min`); 0 encerra o processo ao fim de cada resposta e devolve a memória na hora.
//! O teto de 30% da RAM (Job Object) vale o tempo todo em que o processo existe.
use orion_ai::gateway::{Event, EventStream, GatewayError, LocalGenerator, ToolCallRequest};
use orion_local::tools::Piece;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Maior prazo aceito para manter o modelo carregado sem uso, em minutos.
pub const KEEP_MAX_MIN: u32 = 60;

/// Segundos que o modelo fica carregado sem uso. Vale o do gerador mais recente: a recarga das
/// Configurações cria outro gerador, e o relógio de inatividade em curso passa a usar o valor novo.
static KEEP_SECS: AtomicU64 = AtomicU64::new(0);

fn failure(message: &str) -> GatewayError {
    GatewayError {
        mensagem: message.into(),
        tentativas: vec![],
    }
}

pub fn generator(model: PathBuf, gpu: bool, keep_min: u32) -> LocalGenerator {
    gerador(model, None, gpu, keep_min)
}

/// F03.27: o modelo de visão deste computador (o GGUF do modelo e o `mmproj` dele). As imagens da
/// última mensagem que tem imagem vão ao worker; nada sai do computador.
pub fn vision_generator(model: PathBuf, mmproj: PathBuf, gpu: bool, keep_min: u32) -> LocalGenerator {
    gerador(model, Some(mmproj), gpu, keep_min)
}

/// Texto e imagens das mensagens no formato do worker. Só a última mensagem com imagem leva as
/// imagens (até `MAX_IMAGES`, as últimas); nas outras, a imagem vira a palavra "[imagem]". Marcador de
/// imagem escrito no texto sai, para ninguém forjar uma imagem.
/// F03.28: com `com_ferramentas`, as chamadas do assistente entram no texto dele (`<tool_call>`) e os
/// resultados viram mensagens `tool`; sem, os dois ficam de fora, como antes.
#[cfg_attr(not(windows), allow(dead_code))] // só o worker do Windows usa; os testes rodam em todo sistema
pub fn mensagens_do_worker(messages: &[serde_json::Value], com_imagem: bool, com_ferramentas: bool) -> (Vec<orion_local::protocol::Message>, Vec<String>) {
    use orion_local::protocol::{Message, MAX_IMAGES, MEDIA_MARKER};
    let partes_de_imagem = |m: &serde_json::Value| -> Vec<String> {
        m["content"].as_array().map(|p| p.iter().filter(|x| x["type"] == "image_url").filter_map(|x| x["image_url"]["url"].as_str()).filter_map(|u| u.split_once(";base64,").filter(|(cab, _)| cab.starts_with("data:image/")).map(|(_, b)| b.to_string())).collect()).unwrap_or_default()
    };
    let alvo = if com_imagem { messages.iter().rposition(|m| !partes_de_imagem(m).is_empty()) } else { None };
    let mut chat = Vec::new();
    let mut imagens = Vec::new();
    for (i, message) in messages.iter().enumerate() {
        let role = message["role"].as_str().unwrap_or("");
        if !(["system", "assistant", "user"].contains(&role) || (com_ferramentas && role == "tool")) { continue; }
        let chamadas = message["tool_calls"].as_array().filter(|_| com_ferramentas && role == "assistant");
        let mut texto = match &message["content"] {
            serde_json::Value::String(t) => t.replace(MEDIA_MARKER, ""),
            serde_json::Value::Array(partes) => {
                let mut linhas: Vec<String> = vec![];
                if Some(i) == alvo {
                    let todas = partes_de_imagem(message);
                    let escolhidas: Vec<String> = todas.iter().skip(todas.len().saturating_sub(MAX_IMAGES)).cloned().collect();
                    for _ in &escolhidas { linhas.push(MEDIA_MARKER.into()); }
                    imagens.extend(escolhidas);
                }
                for p in partes {
                    match p["type"].as_str() {
                        Some("text") => linhas.push(p["text"].as_str().unwrap_or("").replace(MEDIA_MARKER, "")),
                        Some("image_url") if Some(i) != alvo => linhas.push("[imagem]".into()),
                        _ => {}
                    }
                }
                linhas.join("\n")
            }
            serde_json::Value::Null if chamadas.is_some() => String::new(),
            _ => continue,
        };
        for call in chamadas.into_iter().flatten() {
            let nome = call["function"]["name"].as_str().unwrap_or("");
            let argumentos = call["function"]["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok()).unwrap_or_else(|| serde_json::json!({}));
            if !texto.is_empty() { texto.push('\n'); }
            texto.push_str(&orion_local::tools::render_call(nome, &argumentos));
        }
        if role == "assistant" && texto.is_empty() { continue; }
        chat.push(Message { role: role.into(), content: texto });
    }
    (chat, imagens)
}

/// Os pedaços do `CallParser` como eventos do gateway. `chamadas` conta as chamadas desta resposta (o
/// id de cada uma).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn eventos(pieces: Vec<Piece>, chamadas: &mut usize) -> Vec<Event> {
    pieces
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => Event::TextDelta(text),
            Piece::Call(call) => {
                *chamadas += 1;
                Event::ToolCall(ToolCallRequest { id: format!("local_{}", *chamadas), name: call.name, arguments: call.arguments, error: call.error, thought_signature: None })
            }
        })
        .collect()
}

/// Contexto e resposta do pedido: visão, ferramentas (16 mil na GPU, 8 mil na CPU) ou só texto.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn tamanho(visao: bool, com_ferramentas: bool, gpu: bool) -> (u32, u32) {
    use orion_local::tools::{TEXT_CONTEXT, TOOLS_CONTEXT_CPU, TOOLS_CONTEXT_GPU, TOOLS_MAX_TOKENS};
    match (visao, com_ferramentas) {
        (true, _) => (4096, 512),
        (false, true) => (if gpu { TOOLS_CONTEXT_GPU } else { TOOLS_CONTEXT_CPU }, TOOLS_MAX_TOKENS),
        (false, false) => (TEXT_CONTEXT, 512),
    }
}

fn gerador(model: PathBuf, mmproj: Option<PathBuf>, gpu: bool, keep_min: u32) -> LocalGenerator {
    KEEP_SECS.store(u64::from(keep_min.min(KEEP_MAX_MIN)) * 60, Ordering::SeqCst);
    Arc::new(move |messages, tools: Vec<serde_json::Value>| {
        let (model, mmproj, messages) = (model.clone(), mmproj.clone(), messages);
        // O modelo de visão continua só com texto.
        let schemas = if mmproj.is_some() { Vec::new() } else { orion_local::tools::compact_tools(&tools) };
        Box::pin(async_stream::stream! {
            #[cfg(windows)]
            {
                use orion_local::protocol::{Request, Response, MAX_REQUEST, MAX_RESPONSE, MAX_VISION_REQUEST};
                use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
                // Um modelo por vez: o lugar do worker fica reservado durante toda a resposta.
                let mut slot = resident::acquire().await;
                let com_ferramentas = !schemas.is_empty();
                let (chat, images) = mensagens_do_worker(&messages, mmproj.is_some(), com_ferramentas);
                let visao = mmproj.is_some();
                let teto = if images.is_empty() { MAX_REQUEST } else { MAX_VISION_REQUEST };
                let (context, max_tokens) = tamanho(visao, com_ferramentas, gpu);
                let kv_q8 = !visao;
                let mut request = Request {
                    model: model.clone(), messages: chat, gpu,
                    // a imagem sozinha ocupa centenas de tokens; o rascunho de repetição não vale na visão
                    context, max_tokens, kv_q8, draft_len: if visao { 0 } else { 8 },
                    mmproj: mmproj.clone(), images, tools: schemas.clone(), gpu_layers: None,
                };
                if request.validate().is_err() {
                    yield Err(failure("pedido local inválido")); return;
                }
                // folga para as camadas que o plano acrescenta logo abaixo
                if !serde_json::to_vec(&request).is_ok_and(|v| v.len() as u64 + 32 <= teto) {
                    yield Err(failure("conversa grande demais para o modelo local")); return;
                }
                // O worker sai do lugar durante a resposta e só volta se ela terminar limpa: se a conversa for
                // cancelada no meio, ele é descartado (e morto) junto com o que ainda ia escrever.
                let mut worker = match slot.take() {
                    Some(w) if w.serves(&model, gpu) => w,
                    other => {
                        // o anterior sai antes do plano novo: a VRAM dele volta ao orçamento
                        if let Some(old) = other { old.close().await; }
                        let extra = mmproj.as_ref().and_then(|p| p.metadata().ok()).map_or(0, |m| m.len());
                        match resident::spawn(&model, gpu, extra, context, kv_q8).await {
                            Ok(w) => w,
                            Err(message) => { yield Err(failure(message)); return; }
                        }
                    }
                };
                // o gerente de VRAM decidiu quantas camadas cabem na placa (0 = CPU)
                let layers = worker.planned_layers();
                request.gpu = layers > 0;
                request.gpu_layers = request.gpu.then_some(layers);
                let mut input = serde_json::to_vec(&request).unwrap_or_default();
                // O JSON não tem quebra de linha (o texto vai escapado): a linha é o pedido inteiro.
                input.push(b'\n');
                // O primeiro pedido autoriza carregar; ele só sai daqui com o teto já aplicado.
                if worker.stdin.write_all(&input).await.is_err() || worker.stdin.flush().await.is_err() {
                    yield Err(failure("worker local indisponível")); return;
                }
                // Com ferramentas o texto do pedido é bem maior: a leitura dele na CPU leva mais tempo.
                let deadline = tokio::time::sleep(std::time::Duration::from_secs(if com_ferramentas { 300 } else { 180 }));
                let mut parser = orion_local::tools::CallParser::new();
                let mut chamadas = 0usize;
                tokio::pin!(deadline);
                let mut budget = (MAX_RESPONSE * 2) as u64;
                let mut done = false;
                let mut problem = "worker local foi encerrado ou atingiu o teto de memória";
                loop {
                    if budget == 0 { problem = "resposta local grande demais"; break; }
                    let mut line = Vec::new();
                    let mut reader = (&mut worker.stdout).take(budget);
                    let read = tokio::select! {
                        _ = &mut deadline => { problem = "modelo local excedeu o tempo limite"; break; },
                        read = reader.read_until(b'\n', &mut line) => read,
                    };
                    let Ok(size) = read else { break; };
                    if size == 0 { break; }
                    budget = budget.saturating_sub(size as u64);
                    if line.last() != Some(&b'\n') { problem = "resposta local grande demais"; break; }
                    match serde_json::from_slice::<Response>(&line) {
                        Ok(Response::Loaded { gpu_layers }) => worker.loaded(gpu_layers),
                        Ok(Response::Text { text }) if com_ferramentas => {
                            for event in eventos(parser.push(&text), &mut chamadas) { yield Ok(event); }
                        }
                        Ok(Response::Text { text }) => yield Ok(Event::TextDelta(text)),
                        Ok(Response::Done) => { done = true; break; },
                        _ => { problem = "inferência local falhou; confira modelo, RAM e o driver da placa"; break; }
                    }
                }
                if !done {
                    // Resposta incompleta: o worker pode estar em qualquer estado, então sai de cena.
                    drop(worker);
                    drop(slot);
                    yield Err(failure(problem)); return;
                }
                for event in eventos(parser.finish(), &mut chamadas) { yield Ok(event); }
                let reason = if chamadas > 0 { "tool_calls" } else { "stop" };
                let finish = Event::Finish { reason: reason.into(), endpoint: "local".into(), model: model.file_name().unwrap_or_default().to_string_lossy().into_owned() };
                if resident::keep().is_zero() {
                    // Como antes: ao fim da resposta o processo termina e devolve a memória.
                    let clean = worker.close().await;
                    drop(slot);
                    if clean { yield Ok(finish); } else { yield Err(failure("worker local foi encerrado ou atingiu o teto de memória")); }
                } else {
                    *slot = Some(worker);
                    drop(slot);
                    resident::arm_idle_timer();
                    yield Ok(finish);
                }
            }
            #[cfg(not(windows))]
            {
                let _ = (model, mmproj, messages, gpu, schemas);
                yield Err(failure("inferência embarcada disponível no Windows"));
            }
        }) as EventStream<'static>
    })
}

/// Encerra o worker se ele estiver com este modelo carregado (antes de apagar o arquivo, por exemplo).
pub async fn unload(model: &std::path::Path) {
    #[cfg(windows)]
    {
        let mut slot = resident::acquire().await;
        if slot.as_ref().is_some_and(|w| w.holds(model)) {
            if let Some(worker) = slot.take() {
                worker.close().await;
            }
        }
    }
    #[cfg(not(windows))]
    let _ = model;
}

/// O modelo local como o painel de saúde mostra.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LocalStatus {
    /// Nome do arquivo do modelo (nunca o caminho inteiro).
    pub modelo: String,
    pub pid: Option<u32>,
    /// Camadas na GPU (0 = CPU) e total do modelo, quando o GGUF informa.
    pub camadas: u32,
    pub total_camadas: Option<u32>,
    /// Respondendo agora: não dá para descarregar até terminar.
    pub ocupado: bool,
    /// Qual worker está de pé: "CUDA", "Vulkan" ou "CPU" (vazio enquanto responde).
    pub motor: &'static str,
}

/// Onde fica o pacote CUDA do modelo local: `<runtime>\cuda`, ao lado dos recursos de visão.
pub fn cuda_dir() -> Option<PathBuf> {
    orion_core::vision_runtime::runtime_dir().map(|d| d.join("cuda"))
}

/// O pacote CUDA está completo e é desta versão do Orion (o protocolo do worker muda entre versões).
pub fn cuda_ready() -> bool {
    cuda_dir().is_some_and(|d| orion_updater::cuda::ready(&d, env!("CARGO_PKG_VERSION")))
}

/// O que está carregado agora, sem esperar uma resposta em curso terminar. `None` sem worker de pé.
pub fn status() -> Option<LocalStatus> {
    #[cfg(windows)]
    {
        resident::status()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Descarrega o modelo local agora (painel de saúde). `Ok(true)` quando havia um carregado; `Err` quando
/// ele está respondendo: a resposta não é cortada pelo painel.
pub async fn unload_now() -> Result<bool, &'static str> {
    #[cfg(windows)]
    {
        resident::unload_now().await
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

/// O worker que fica de pé entre respostas, com o relógio de inatividade.
#[cfg(windows)]
mod resident {
    use std::path::{Path, PathBuf};
    use std::process::Stdio;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, LazyLock};
    use std::time::Duration;
    use tokio::io::BufReader;
    use tokio::process::{Child, ChildStdin, ChildStdout};
    use tokio::sync::{Mutex, OwnedMutexGuard};

    /// De quanto em quanto tempo o relógio confere o prazo (e um prazo novo vindo das Configurações).
    const CHECK: Duration = Duration::from_secs(15);

    pub struct Worker {
        // Ordem de descarte: o processo morre primeiro (kill_on_drop), depois os canais e o teto.
        child: Child,
        pub stdin: ChildStdin,
        pub stdout: BufReader<ChildStdout>,
        job: orion_local::job::MemoryJob,
        model: PathBuf,
        gpu: bool,
        /// Plano do gerente de VRAM e a reserva que ele segura (sai do orçamento junto com o worker).
        plan: orion_local::vram::LlmPlan,
        lease: Option<orion_local::vram::Lease>,
        /// "CUDA", "Vulkan" ou "CPU": qual worker subiu.
        motor: &'static str,
    }

    impl Worker {
        pub fn serves(&self, model: &Path, gpu: bool) -> bool {
            self.model == model && self.gpu == gpu
        }

        /// Camadas que o worker deve pôr na placa (0 = CPU; `ALL_LAYERS` = o modelo inteiro).
        pub fn planned_layers(&self) -> u32 {
            self.plan.layers
        }

        /// O worker contou quantas camadas ficaram de fato na GPU: a reserva passa a ser só essa parte.
        pub fn loaded(&mut self, gpu_layers: u32) {
            let planned = self.plan.total_layers.map_or(self.plan.layers, |t| self.plan.layers.min(t));
            if gpu_layers == 0 {
                self.lease = None;
                self.motor = "CPU";
            } else if gpu_layers < planned {
                if let Some(lease) = &self.lease {
                    lease.update(self.plan.bytes / u64::from(planned) * u64::from(gpu_layers), Some((gpu_layers, self.plan.total_layers)));
                }
            }
        }

        pub fn holds(&self, model: &Path) -> bool {
            self.model == model
        }

        /// Fecha a entrada: o worker termina sozinho e o Windows recolhe os pesos. Se não sair em 5 s, é
        /// morto. `true` quando saiu limpo.
        pub async fn close(self) -> bool {
            // O teto (`_job`) só sai no fim, depois de o processo ter terminado.
            let Worker { mut child, stdin, stdout, job: _job, lease: _lease, .. } = self;
            drop(stdin);
            drop(stdout);
            let clean = match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
                Ok(Ok(status)) => status.success(),
                _ => {
                    let _ = child.kill().await;
                    false
                }
            };
            clean
        }
    }

    static SLOT: LazyLock<Arc<Mutex<Option<Worker>>>> = LazyLock::new(|| Arc::new(Mutex::new(None)));
    /// Muda a cada uso: um relógio só encerra o worker se ninguém o usou depois de ele começar a contar.
    static USES: AtomicU64 = AtomicU64::new(0);

    pub async fn acquire() -> OwnedMutexGuard<Option<Worker>> {
        let slot = SLOT.clone().lock_owned().await;
        USES.fetch_add(1, Ordering::SeqCst);
        slot
    }

    pub fn status() -> Option<super::LocalStatus> {
        let Ok(slot) = SLOT.clone().try_lock_owned() else {
            return Some(super::LocalStatus { modelo: String::new(), pid: None, camadas: 0, total_camadas: None, ocupado: true, motor: "" });
        };
        let w = slot.as_ref()?;
        let (camadas, total) = match w.lease.as_ref().and_then(|l| orion_local::vram::leases().into_iter().find(|i| i.id == l.id())).and_then(|i| i.layers) {
            Some((on, total)) => (on, total),
            None if w.lease.is_none() => (0, w.plan.total_layers),
            None => (w.plan.layers, w.plan.total_layers),
        };
        Some(super::LocalStatus {
            modelo: w.model.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            pid: w.child.id(),
            camadas,
            total_camadas: total,
            ocupado: false,
            motor: w.motor,
        })
    }

    pub async fn unload_now() -> Result<bool, &'static str> {
        let Ok(mut slot) = SLOT.clone().try_lock_owned() else {
            return Err("o modelo local está respondendo agora");
        };
        USES.fetch_add(1, Ordering::SeqCst);
        match slot.take() {
            Some(worker) => {
                worker.close().await;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn keep() -> Duration {
        Duration::from_secs(super::KEEP_SECS.load(Ordering::SeqCst))
    }

    /// Começa a contar a inatividade a partir de agora. Passado o prazo sem outro uso, fecha o worker.
    pub fn arm_idle_timer() {
        let ticket = USES.load(Ordering::SeqCst);
        let since = tokio::time::Instant::now();
        tokio::spawn(async move {
            loop {
                if USES.load(Ordering::SeqCst) != ticket {
                    return;
                }
                let left = keep().saturating_sub(since.elapsed());
                if left.is_zero() {
                    break;
                }
                tokio::time::sleep(left.min(CHECK)).await;
            }
            let mut slot = SLOT.clone().lock_owned().await;
            if USES.load(Ordering::SeqCst) != ticket {
                return;
            }
            if let Some(worker) = slot.take() {
                worker.close().await;
            }
        });
    }

    /// Sobe o worker sem segredos e o prende ao teto de 30% da RAM antes de qualquer pedido.
    /// `extra`: bytes que entram além dos pesos (o projetor de imagem do modelo de visão).
    /// Com GPU, o gerente de VRAM decide antes quantas camadas cabem e reserva esse espaço.
    pub async fn spawn(model: &Path, gpu: bool, extra: u64, context: u32, kv_q8: bool) -> Result<Worker, &'static str> {
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        let bytes = model.metadata().map(|m| m.len()).unwrap_or(u64::MAX).saturating_add(extra);
        if !orion_local::admitted(bytes, system.total_memory(), system.available_memory()) {
            return Err("modelo não cabe no teto de 30% da RAM ou na memória disponível");
        }
        let (plan, lease, cuda) = if gpu {
            let label = model.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let (model, label) = (model.to_path_buf(), label);
            // lê o cabeçalho do GGUF e talvez o nvidia-smi: fora da thread do tokio
            tokio::task::spawn_blocking(move || {
                let (plan, lease) = orion_local::vram::reserve_llm(&label, &model, extra, context, kv_q8);
                // placa NVIDIA com o pacote CUDA desta versão: o worker CUDA, mais rápido que o Vulkan
                let cuda = plan.layers > 0 && orion_local::vram::detect().is_some_and(|g| g.nvidia) && super::cuda_ready();
                (plan, lease, cuda)
            })
            .await
            .unwrap_or((orion_local::vram::LlmPlan { layers: 0, total_layers: None, bytes: 0 }, None, false))
        } else {
            (orion_local::vram::LlmPlan { layers: 0, total_layers: None, bytes: 0 }, None, false)
        };
        let executable = match super::cuda_dir().filter(|_| cuda) {
            Some(dir) => dir.join(orion_updater::cuda::EXE),
            None => std::env::current_exe().map(|p| p.with_file_name("orion-llama.exe")).map_err(|_| "executável do Orion não encontrado")?,
        };
        let motor = if plan.layers == 0 { "CPU" } else if cuda { "CUDA" } else { "Vulkan" };
        let mut command = tokio::process::Command::new(executable);
        command.arg("--resident").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).env_clear().kill_on_drop(true);
        // M10: sem SystemDrive/ProgramData o Windows não expande caminhos do registro como
        // "%SystemDrive%\ProgramData\Microsoft\Windows\Caches" e cria essa pasta literal no diretório de trabalho.
        for key in ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP", "SystemDrive", "ProgramData", "ALLUSERSPROFILE", "PUBLIC", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "CommonProgramFiles", "USERNAME", "COMPUTERNAME", "OS", "PATHEXT", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn().map_err(|_| "não foi possível iniciar o modelo local")?;
        // SAFETY: o handle vem do `child` recém-criado, que segue vivo (e não foi esperado) durante a chamada
        let job = match child.raw_handle().ok_or(()).and_then(|h| unsafe { orion_local::job::MemoryJob::attach(h, orion_local::ram_limit(system.total_memory())) }.map_err(|_| ())) {
            Ok(job) => job,
            Err(_) => {
                let _ = child.kill().await;
                return Err("Windows recusou o teto de memória; modelo não carregado");
            }
        };
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill().await;
            return Err("worker local indisponível");
        };
        Ok(Worker { child, stdin, stdout: BufReader::new(stdout), job, model: model.to_path_buf(), gpu, plan, lease, motor })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orion_local::protocol::{MAX_IMAGES, MEDIA_MARKER};
    use serde_json::json;

    fn imagem(b: &str) -> serde_json::Value {
        json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{b}")}})
    }

    /// F03.27: só a última mensagem com imagem leva imagens; marcador escrito à mão some.
    #[test]
    fn mensagens_do_worker_levam_so_a_ultima_imagem() {
        let msgs = vec![
            json!({"role": "system", "content": format!("persona {MEDIA_MARKER}")}),
            json!({"role": "user", "content": [{"type": "text", "text": "antes"}, imagem("QUFB")]}),
            json!({"role": "assistant", "content": "vi"}),
            json!({"role": "tool", "content": "ignorado"}),
            json!({"role": "user", "content": [{"type": "text", "text": "e esta?"}, imagem("QkJC"), imagem("Q0ND"), imagem("RERE")]}),
        ];
        let (chat, imagens) = mensagens_do_worker(&msgs, true, false);
        assert_eq!(chat.len(), 4, "papel fora da lista sai");
        assert_eq!(chat[0].content, "persona ");
        assert_eq!(chat[1].content, "antes\n[imagem]");
        assert_eq!(imagens.len(), MAX_IMAGES);
        assert_eq!(imagens, ["Q0ND", "RERE"], "ficam as últimas");
        assert_eq!(chat[3].content.matches(MEDIA_MARKER).count(), MAX_IMAGES);
        assert!(chat[3].content.ends_with("e esta?"));
        let (texto, nenhuma) = mensagens_do_worker(&msgs, false, false);
        assert!(nenhuma.is_empty());
        assert!(texto.iter().all(|m| !m.content.contains(MEDIA_MARKER)), "o modelo de texto não recebe marcador");
    }

    /// F03.28: com ferramentas, chamada do assistente e resultado entram no histórico do worker.
    #[test]
    fn historico_com_ferramentas_leva_chamada_e_resultado() {
        let msgs = vec![
            json!({"role": "user", "content": "leia a.txt"}),
            json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "ler_arquivo", "arguments": "{\"caminho\":\"a.txt\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "olá"}),
        ];
        let (chat, _) = mensagens_do_worker(&msgs, false, true);
        assert_eq!(chat.len(), 3);
        assert!(chat[1].content.starts_with("<tool_call>\n") && chat[1].content.contains("\"ler_arquivo\"") && chat[1].content.contains("a.txt"));
        assert_eq!((chat[2].role.as_str(), chat[2].content.as_str()), ("tool", "olá"));
        let (sem, _) = mensagens_do_worker(&msgs, false, false);
        assert_eq!(sem.len(), 1, "sem ferramentas, chamada e resultado ficam de fora");
    }

    #[test]
    fn eventos_e_tamanho_do_pedido() {
        let mut parser = orion_local::tools::CallParser::new();
        let mut n = 0;
        let mut ev = eventos(parser.push("Abrindo.\n<tool_call>{\"name\":\"abrir\",\"arguments\":{}}</tool_call>"), &mut n);
        ev.extend(eventos(parser.finish(), &mut n));
        assert_eq!(ev[0], Event::TextDelta("Abrindo.".into()));
        assert!(matches!(&ev[1], Event::ToolCall(c) if c.name == "abrir" && c.id == "local_1" && c.error.is_none()));
        assert_eq!(n, 1);
        assert_eq!(tamanho(false, true, true), (16384, 1024));
        assert_eq!(tamanho(false, true, false), (8192, 1024));
        assert_eq!(tamanho(false, false, true), (8192, 512));
        assert_eq!(tamanho(true, true, true).0, 4096, "visão não muda");
    }

    #[test]
    fn so_data_url_de_imagem_vira_imagem() {
        let msgs = vec![json!({"role": "user", "content": [{"type": "text", "text": "x"}, {"type": "image_url", "image_url": {"url": "https://exemplo.invalid/a.png"}}, {"type": "image_url", "image_url": {"url": "data:text/plain;base64,QQ=="}}]})];
        let (chat, imagens) = mensagens_do_worker(&msgs, true, false);
        assert!(imagens.is_empty(), "endereço de fora ou outro tipo não vira imagem");
        assert_eq!(chat[0].content, "x\n[imagem]\n[imagem]");
    }
}
