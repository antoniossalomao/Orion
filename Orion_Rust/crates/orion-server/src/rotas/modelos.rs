//! Modelos locais (GGUF e voz): o que o catálogo oferece, o que já está no disco, baixar e remover.
//! Tudo é pedido seu na tela; o download confere tamanho e SHA-256 (`orion_local::download`).

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

/// Estado de um download: avanço, falha (`erro`) e se foi pausado por você. O `.part` fica no disco
/// e `baixar` retoma de onde parou (F10.11).
#[derive(Clone)]
struct Baixa {
    feito: u64,
    erro: Option<String>,
    pausado: bool,
    cancela: Arc<AtomicBool>,
}
impl Baixa {
    fn rodando(&self) -> bool {
        self.erro.is_none() && !self.pausado
    }
}

/// id → estado enquanto baixa, está pausado ou depois de falhar.
static ANDAMENTO: LazyLock<Mutex<HashMap<String, Baixa>>> = LazyLock::new(Default::default);

/// Pasta dos modelos: a do modelo ativo, a do manifesto do instalador ou `<dados>/modelos`.
fn pasta(st: &Estado) -> PathBuf {
    if let Some(d) = st.settings.local_model_path.as_ref().and_then(|p| p.parent()) {
        return d.to_path_buf();
    }
    let manifesto = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("orion-install.json")));
    if let Some(d) = manifesto.and_then(|m| std::fs::read(m).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["models_dir"].as_str().map(PathBuf::from)) {
        return d;
    }
    st.settings.data_dir.join("modelos")
}

pub async fn listar(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let dir = pasta(&st);
    // placa detectada agora (nvidia-smi ou DXGI): cada modelo diz se cabe inteiro nela
    let placa = tokio::task::spawn_blocking(orion_local::vram::detect).await.ok().flatten();
    let andamento = ANDAMENTO.lock().map(|g| g.clone()).unwrap_or_default();
    let itens: Vec<Value> = orion_local::catalog::all()
        .into_iter()
        // motor de gestos e de visão não são modelo de conversa nem de voz (e moram em outra pasta): ficam fora
        .filter(|a| a.kind != "gestures" && a.kind != "vision")
        .map(|a| {
            let caminho = dir.join(&a.filename);
            let instalado = caminho.metadata().is_ok_and(|m| m.len() == a.final_digest().1);
            let ativo = st.settings.local_model_path.as_ref().is_some_and(|p| p == &caminho);
            let (baixados, erro) = andamento.get(&a.id).map(|b| (b.feito, b.erro.clone())).unwrap_or((0, None));
            let baixando = andamento.get(&a.id).is_some_and(Baixa::rodando) && !instalado;
            let pausado = andamento.get(&a.id).is_some_and(|b| b.pausado) && !instalado;
            // sem placa conhecida (ou fora do Windows), `cabe` fica nulo: a tela não afirma nada
            let cabe = placa.as_ref().map(|g| a.fits_vram(g.total));
            json!({"id": a.id, "nome": a.name, "tipo": a.kind, "bytes": a.bytes, "vram_mb": a.vram_mb, "cabe": cabe, "instalado": instalado, "ativo": ativo, "baixando": baixando, "pausado": pausado, "baixados": baixados, "erro": erro})
        })
        .collect();
    // pacote CUDA (só placas NVIDIA): instalado e desta versão, baixando ou com erro
    let cuda = placa.as_ref().filter(|g| g.nvidia).map(|_| {
        let b = andamento.get(CUDA);
        json!({"pronto": crate::embedded::cuda_ready(), "baixando": b.is_some_and(Baixa::rodando), "erro": b.and_then(|b| b.erro.clone())})
    });
    let gpu = placa.map(|g| json!({"nome": g.name, "vram_total": g.total, "vram_livre": g.free, "nvidia": g.nvidia}));
    Json(json!({"pasta": dir.display().to_string(), "modelos": itens, "gpu": gpu, "cuda": cuda}))
}

pub async fn baixar(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<(axum::http::StatusCode, Json<Value>)> {
    if let Err(e) = orion_ai::rede::exigir_online("o download de modelos") {
        return erro(503, e.to_string()); // F27.02
    }
    let Some(a) = orion_local::catalog::find(&id) else { return erro(404, "modelo desconhecido") };
    let dir = pasta(&st);
    if dir.join(&a.filename).metadata().is_ok_and(|m| m.len() == a.bytes) {
        return Ok((axum::http::StatusCode::OK, Json(json!({"id": id, "estado": "instalado"}))));
    }
    {
        let mut g = ANDAMENTO.lock().map_err(|_| ApiError::new(500, "estado dos downloads indisponível"))?;
        if g.values().any(Baixa::rodando) {
            return erro(409, "já há um download em andamento");
        }
        // retomar: o arquivo parcial já tem o que foi baixado; o estado novo começa dali
        let parcial = dir.join(format!("{}.part", a.filename)).metadata().map(|m| m.len()).unwrap_or(0).min(a.bytes);
        g.insert(id.clone(), Baixa { feito: parcial, erro: None, pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
    }
    let id2 = id.clone();
    let cancela = ANDAMENTO.lock().ok().and_then(|g| g.get(&id).map(|b| b.cancela.clone())).unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        let r = orion_local::download::install(&id2, &dir, &cancela, &|feito, _| {
            if let Ok(mut g) = ANDAMENTO.lock() {
                if let Some(b) = g.get_mut(&id2) {
                    b.feito = feito;
                }
            }
        });
        if let Ok(mut g) = ANDAMENTO.lock() {
            match r {
                Ok(_) => {
                    g.remove(&id2);
                }
                Err(_) if cancela.load(Ordering::SeqCst) => {
                    // pausa pedida por você: não é falha; o `.part` fica para retomar
                    if let Some(b) = g.get_mut(&id2) {
                        b.pausado = true;
                    }
                }
                Err(e) => {
                    let feito = g.get(&id2).map(|b| b.feito).unwrap_or(0);
                    g.insert(id2.clone(), Baixa { feito, erro: Some(e.to_string()), pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
                }
            }
        }
    });
    Ok((axum::http::StatusCode::ACCEPTED, Json(json!({"id": id, "estado": "baixando"}))))
}

/// Instala de uma vez o motor de visão (ONNX Runtime, DirectML e os modelos de mão, rosto e objetos), por
/// pedido seu no módulo de câmera. Cada peça confere tamanho e SHA-256 do catálogo fixado.
pub async fn baixar_visao(_: Admin, State(_st): State<Estado>) -> ApiResult<(axum::http::StatusCode, Json<Value>)> {
    if let Err(e) = orion_ai::rede::exigir_online("o download de modelos") {
        return erro(503, e.to_string()); // F27.02
    }
    const ID: &str = "visao";
    let Some(dir) = orion_core::vision_runtime::runtime_dir() else { return erro(409, "pasta dos recursos de visão indisponível") };
    {
        let mut g = ANDAMENTO.lock().map_err(|_| ApiError::new(500, "estado dos downloads indisponível"))?;
        if g.values().any(Baixa::rodando) {
            return erro(409, "já há um download em andamento");
        }
        g.insert(ID.into(), Baixa { feito: 0, erro: None, pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
    }
    let cancela = ANDAMENTO.lock().ok().and_then(|g| g.get(ID).map(|b| b.cancela.clone())).unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        let mut falha: Option<String> = None;
        for id in orion_local::catalog::VISION_RUNTIME {
            if let Err(e) = orion_local::download::install(id, &dir, &cancela, &|_, _| {}) {
                falha = Some(e.to_string());
                break;
            }
        }
        if let Ok(mut g) = ANDAMENTO.lock() {
            match falha {
                None => {
                    g.remove(ID);
                }
                Some(e) => {
                    g.insert(ID.into(), Baixa { feito: 0, erro: Some(e), pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
                }
            }
        }
    });
    Ok((axum::http::StatusCode::ACCEPTED, Json(json!({"id": ID, "estado": "baixando"}))))
}

/// Instala o detector de fala Silero (F15.05) por pedido seu em Configurações › Voz e câmera: o ONNX
/// Runtime vai para a pasta dos recursos de visão (se ainda não estiver lá) e o `silero_vad.onnx` para a
/// pasta dos modelos. Cada peça confere tamanho e SHA-256 do catálogo fixado; a escuta usa o Silero na
/// próxima vez que o Orion abrir e, sem ele, continua com o VAD de energia.
pub async fn baixar_vad(_: Admin, State(st): State<Estado>) -> ApiResult<(axum::http::StatusCode, Json<Value>)> {
    if let Err(e) = orion_ai::rede::exigir_online("o download de modelos") {
        return erro(503, e.to_string()); // F27.02
    }
    const ID: &str = "vad";
    let Some(runtime) = orion_core::vision_runtime::runtime_dir() else { return erro(409, "pasta dos recursos de visão indisponível") };
    let modelos = pasta(&st);
    {
        let mut g = ANDAMENTO.lock().map_err(|_| ApiError::new(500, "estado dos downloads indisponível"))?;
        if g.values().any(Baixa::rodando) {
            return erro(409, "já há um download em andamento");
        }
        g.insert(ID.into(), Baixa { feito: 0, erro: None, pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
    }
    let cancela = ANDAMENTO.lock().ok().and_then(|g| g.get(ID).map(|b| b.cancela.clone())).unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        let r = orion_local::download::install(orion_local::catalog::VAD_RUNTIME[0], &runtime, &cancela, &|_, _| {})
            .and_then(|_| orion_local::download::install(orion_local::catalog::VAD_RUNTIME[1], &modelos, &cancela, &|_, _| {}));
        if let Ok(mut g) = ANDAMENTO.lock() {
            match r {
                Ok(_) => {
                    g.remove(ID);
                }
                Err(e) => {
                    g.insert(ID.into(), Baixa { feito: 0, erro: Some(e.to_string()), pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
                }
            }
        }
    });
    Ok((axum::http::StatusCode::ACCEPTED, Json(json!({"id": ID, "estado": "baixando"}))))
}

/// Id do pacote CUDA no estado dos downloads (não é arquivo do catálogo: vem do release, `cuda.json`).
const CUDA: &str = "cuda";

/// Pacote CUDA do modelo local, por pedido seu (só placas NVIDIA): baixa do release do Orion o worker CUDA e
/// as DLLs dele, conferindo a assinatura minisign do `cuda.json` e o SHA-256 do pacote com a mesma chave das
/// atualizações (`update.json`, gravado pelo instalador). Sem essa chave, nada é baixado.
pub async fn baixar_cuda(_: Admin, State(st): State<Estado>) -> ApiResult<(axum::http::StatusCode, Json<Value>)> {
    if let Err(e) = orion_ai::rede::exigir_online("o download do pacote CUDA") {
        return erro(503, e.to_string()); // F27.02
    }
    let nvidia = tokio::task::spawn_blocking(orion_local::vram::detect).await.ok().flatten().is_some_and(|g| g.nvidia);
    if !nvidia {
        return erro(409, "o pacote CUDA só serve para placas NVIDIA");
    }
    let Some(dir) = crate::embedded::cuda_dir() else { return erro(409, "pasta dos recursos do Orion indisponível") };
    let config: orion_updater::UpdateConfig = match std::fs::read(st.settings.data_dir.join("update.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(c) => c,
        None => return erro(409, "sem a configuração de atualização do instalador: instale pelo Orion Setup para baixar o pacote CUDA"),
    };
    let (Some(feed), Some(chave)) = (config.feed_url.clone(), config.public_key.clone()) else {
        return erro(409, "sem o endereço ou a chave do release: nada é baixado sem conferir a assinatura");
    };
    {
        let mut g = ANDAMENTO.lock().map_err(|_| ApiError::new(500, "estado dos downloads indisponível"))?;
        if g.values().any(Baixa::rodando) {
            return erro(409, "já há um download em andamento");
        }
        g.insert(CUDA.into(), Baixa { feito: 0, erro: None, pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
    }
    tokio::spawn(async move {
        let r = tokio::task::spawn_blocking(move || orion_updater::cuda::install(&feed, &chave, &orion_updater::HttpFetch, &dir, env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string()))
            .await
            .unwrap_or_else(|_| Err("download interrompido".into()));
        if r.is_ok() {
            // o worker Vulkan de pé sai: a próxima resposta local já sobe o CUDA
            let _ = crate::embedded::unload_now().await;
        }
        if let Ok(mut g) = ANDAMENTO.lock() {
            match r {
                Ok(_) => {
                    g.remove(CUDA);
                }
                Err(e) => {
                    g.insert(CUDA.into(), Baixa { feito: 0, erro: Some(e), pausado: false, cancela: Arc::new(AtomicBool::new(false)) });
                }
            }
        }
    });
    Ok((axum::http::StatusCode::ACCEPTED, Json(json!({"id": CUDA, "estado": "baixando"}))))
}

pub async fn remover(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let Some(a) = orion_local::catalog::find(&id) else { return erro(404, "modelo desconhecido") };
    let caminho = pasta(&st).join(&a.filename);
    if st.settings.local_model_path.as_ref().is_some_and(|p| p == &caminho) {
        return erro(409, "esse modelo está em uso: troque o modelo antes de remover");
    }
    if let Ok(mut g) = ANDAMENTO.lock() {
        // download em andamento para antes de apagar, senão ele recria o arquivo depois
        if let Some(b) = g.remove(&id) {
            b.cancela.store(true, Ordering::SeqCst);
        }
    }
    // o modelo pode ainda estar carregado de antes da troca (F03.14): o worker sai antes do arquivo
    crate::embedded::unload(&caminho).await;
    // um download pausado ou interrompido deixa só o `.part`: remover descarta ele também
    let _ = std::fs::remove_file(caminho.with_file_name(format!("{}.part", a.filename)));
    let removido = std::fs::remove_file(&caminho).is_ok();
    Ok(Json(json!({"ok": true, "removido": removido})))
}

/// Pausa o download em andamento. O arquivo parcial continua no disco: `baixar` de novo retoma de onde parou.
pub async fn pausar(_: Admin, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let g = ANDAMENTO.lock().map_err(|_| ApiError::new(500, "estado dos downloads indisponível"))?;
    match g.get(&id) {
        Some(b) if b.rodando() => {
            b.cancela.store(true, Ordering::SeqCst);
            Ok(Json(json!({"id": id, "estado": "pausando"})))
        }
        _ => erro(409, "esse modelo não está sendo baixado"),
    }
}

/// Teste rápido de um modelo instalado: confere tamanho e SHA-256 contra o catálogo fixado e se ele
/// cabe no teto de 30% da RAM com a memória livre de agora. Não gera texto (isso só roda no Windows).
pub async fn testar(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let Some(a) = orion_local::catalog::find(&id) else { return erro(404, "modelo desconhecido") };
    let caminho = pasta(&st).join(&a.filename);
    // pacote extraído (motor de visão, por exemplo) tem outro tamanho e hash que o arquivo baixado
    if !caminho.metadata().is_ok_and(|m| m.len() == a.final_digest().1) {
        return erro(409, "o modelo não está instalado por inteiro");
    }
    let artefato = a.clone();
    let integridade = tokio::task::spawn_blocking(move || orion_local::download::verify_installed(&caminho, &artefato).map_err(|e| e.to_string()))
        .await
        .map_err(|_| ApiError::new(500, "teste interrompido"))?;
    let cabe = if a.kind == "llm" {
        let mut sistema = sysinfo::System::new();
        sistema.refresh_memory();
        Some(orion_local::admitted(a.bytes, sistema.total_memory(), sistema.available_memory()))
    } else {
        None
    };
    let ok = integridade.is_ok() && cabe != Some(false);
    let mensagem = match (&integridade, cabe) {
        (Err(e), _) => format!("arquivo alterado ou corrompido: {e}"),
        (Ok(()), Some(false)) => "arquivo íntegro, mas não cabe no teto de 30% da RAM ou na memória livre agora".to_string(),
        (Ok(()), _) => "arquivo íntegro".to_string(),
    };
    // `estado` é o código que a interface traduz; `mensagem` fica para quem usa a API direto
    let estado = match (&integridade, cabe) {
        (Err(_), _) => "corrompido",
        (Ok(()), Some(false)) => "sem_ram",
        (Ok(()), _) => "ok",
    };
    Ok(Json(json!({"id": id, "ok": ok, "estado": estado, "integro": integridade.is_ok(), "cabe": cabe, "mensagem": mensagem})))
}

/// Painel de saúde: a placa de vídeo (total e livre agora), o que o gerente de VRAM reservou, o modelo
/// local de pé e a RAM do computador e do Orion. Só leitura; números que o sistema não informa ficam nulos.
pub async fn saude(_: Admin, State(_st): State<Estado>) -> Json<Value> {
    let gpu = tokio::task::spawn_blocking(orion_local::vram::detect).await.ok().flatten();
    let reservas = orion_local::vram::leases();
    let local = crate::embedded::status();
    let worker_pid = local.as_ref().and_then(|l| l.pid);
    let ram = tokio::task::spawn_blocking(move || memoria_agora(worker_pid)).await.unwrap_or(Value::Null);
    Json(json!({
        "gpu": gpu.map(|g| json!({"nome": g.name, "total": g.total, "livre": g.free, "nvidia": g.nvidia})),
        "reservas": reservas.iter().map(|r| json!({
            "id": r.id, "dono": r.owner, "rotulo": r.label, "bytes": r.bytes,
            "camadas": r.layers.map(|l| l.0), "total_camadas": r.layers.and_then(|l| l.1),
        })).collect::<Vec<_>>(),
        "modelo_local": local,
        "ram": ram,
    }))
}

/// RAM do computador, do processo do Orion, das janelas filhas e do worker do modelo local, em bytes.
fn memoria_agora(worker_pid: Option<u32>) -> Value {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new().with_memory());
    let eu = Pid::from_u32(std::process::id());
    let worker = worker_pid.map(Pid::from_u32);
    let nucleo = sys.process(eu).map(|p| p.memory());
    let modelo = worker.and_then(|w| sys.process(w)).map(|p| p.memory());
    let janelas: u64 = sys.processes().iter().filter(|(pid, p)| p.parent() == Some(eu) && Some(**pid) != worker).map(|(_, p)| p.memory()).sum();
    json!({"total": sys.total_memory(), "usada": sys.used_memory(), "nucleo": nucleo, "janelas": janelas, "modelo_local": modelo})
}

/// Descarrega o modelo local agora, a pedido seu no painel de saúde. Não corta uma resposta em curso.
pub async fn descarregar(_: Admin, State(_st): State<Estado>) -> ApiResult<Json<Value>> {
    match crate::embedded::unload_now().await {
        Ok(havia) => Ok(Json(json!({"descarregado": havia}))),
        Err(e) => erro(409, e),
    }
}
