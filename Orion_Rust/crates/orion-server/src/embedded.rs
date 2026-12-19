//! REGRAS.md: modelo local é reserva sem ferramentas; segredos nunca em processo filho.
//! F03.14: o worker pode ficar com o modelo carregado por alguns minutos depois da resposta
//! (`local_model_keep_min`); 0 encerra o processo ao fim de cada resposta e devolve a memória na hora.
//! O teto de 30% da RAM (Job Object) vale o tempo todo em que o processo existe.
use orion_ai::gateway::{EventStream, GatewayError, LocalGenerator};
#[cfg(windows)]
use orion_ai::gateway::Event;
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
    KEEP_SECS.store(u64::from(keep_min.min(KEEP_MAX_MIN)) * 60, Ordering::SeqCst);
    Arc::new(move |messages| {
        let (model, messages) = (model.clone(), messages);
        Box::pin(async_stream::stream! {
            #[cfg(windows)]
            {
                use orion_local::protocol::{Message, Request, Response, MAX_REQUEST, MAX_RESPONSE};
                use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
                // Um modelo por vez: o lugar do worker fica reservado durante toda a resposta.
                let mut slot = resident::acquire().await;
                let mut chat = Vec::new();
                for message in messages {
                    let role = message["role"].as_str().unwrap_or("");
                    if !["system", "assistant", "user"].contains(&role) { continue; }
                    let Some(content) = message["content"].as_str() else { continue; };
                    chat.push(Message { role: role.into(), content: content.into() });
                }
                let request = Request { model: model.clone(), messages: chat, gpu, context: 2048, max_tokens: 512, kv_q8: true, draft_len: 8 };
                if request.validate().is_err() {
                    yield Err(failure("pedido local inválido")); return;
                }
                let mut input = serde_json::to_vec(&request).unwrap_or_default();
                if input.is_empty() || input.len() as u64 > MAX_REQUEST {
                    yield Err(failure("conversa grande demais para o modelo local")); return;
                }
                // O JSON não tem quebra de linha (o texto vai escapado): a linha é o pedido inteiro.
                input.push(b'\n');
                // O worker sai do lugar durante a resposta e só volta se ela terminar limpa: se a conversa for
                // cancelada no meio, ele é descartado (e morto) junto com o que ainda ia escrever.
                let mut worker = match slot.take() {
                    Some(w) if w.serves(&model, gpu) => w,
                    other => {
                        if let Some(old) = other { old.close().await; }
                        match resident::spawn(&model, gpu).await {
                            Ok(w) => w,
                            Err(message) => { yield Err(failure(message)); return; }
                        }
                    }
                };
                // O primeiro pedido autoriza carregar; ele só sai daqui com o teto já aplicado.
                if worker.stdin.write_all(&input).await.is_err() || worker.stdin.flush().await.is_err() {
                    yield Err(failure("worker local indisponível")); return;
                }
                let deadline = tokio::time::sleep(std::time::Duration::from_secs(180));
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
                        Ok(Response::Text { text }) => yield Ok(Event::TextDelta(text)),
                        Ok(Response::Done) => { done = true; break; },
                        _ => { problem = "inferência local falhou; confira modelo, RAM e Vulkan"; break; }
                    }
                }
                if !done {
                    // Resposta incompleta: o worker pode estar em qualquer estado, então sai de cena.
                    drop(worker);
                    drop(slot);
                    yield Err(failure(problem)); return;
                }
                let finish = Event::Finish { reason: "stop".into(), endpoint: "local".into(), model: model.file_name().unwrap_or_default().to_string_lossy().into_owned() };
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
                let _ = (model, messages, gpu);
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
    }

    impl Worker {
        pub fn serves(&self, model: &Path, gpu: bool) -> bool {
            self.model == model && self.gpu == gpu
        }

        pub fn holds(&self, model: &Path) -> bool {
            self.model == model
        }

        /// Fecha a entrada: o worker termina sozinho e o Windows recolhe os pesos. Se não sair em 5 s, é
        /// morto. `true` quando saiu limpo.
        pub async fn close(self) -> bool {
            // O teto (`_job`) só sai no fim, depois de o processo ter terminado.
            let Worker { mut child, stdin, stdout, job: _job, .. } = self;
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
    pub async fn spawn(model: &Path, gpu: bool) -> Result<Worker, &'static str> {
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        let bytes = model.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
        if !orion_local::admitted(bytes, system.total_memory(), system.available_memory()) {
            return Err("modelo não cabe no teto de 30% da RAM ou na memória disponível");
        }
        let executable = std::env::current_exe().map(|p| p.with_file_name("orion-llama.exe")).map_err(|_| "executável do Orion não encontrado")?;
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
        Ok(Worker { child, stdin, stdout: BufReader::new(stdout), job, model: model.to_path_buf(), gpu })
    }
}
