//! Inferência local compartilhada por rosto, objetos e gestos (REGRAS.md: rosto é local;
//! a câmera só liga por pedido seu). Modelos são instalados por escolha explícita, sem rede aqui.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(windows)]
pub const ORT_LIB: &str = "onnxruntime.dll";
#[cfg(target_os = "macos")]
pub const ORT_LIB: &str = "libonnxruntime.dylib";
#[cfg(all(unix, not(target_os = "macos")))]
pub const ORT_LIB: &str = "libonnxruntime.so";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accel { DirectMl, CoreMl, Cpu, Hybrid }

impl Accel {
    pub fn label(self) -> &'static str {
        match self { Self::DirectMl => "DirectML", Self::CoreMl => "CoreML", Self::Cpu => "CPU", Self::Hybrid => "GPU + CPU" }
    }
}

pub fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("ORION_RUNTIME_DIR").map(PathBuf::from)
        .or_else(|| {
            let values = crate::config::local_defaults(None)?;
            let path = values.get("ORION_RUNTIME_DIR").or_else(|| values.get("ORION_GESTURES_RUNTIME"))?.as_str()?.trim();
            (!path.is_empty()).then(|| PathBuf::from(path))
        })
        .or_else(|| dirs::data_local_dir().map(|d| d.join("Orion").join("runtime")))
}

/// Há ONNX Runtime para um modelo em `modelo`: na pasta dele ou na pasta dos recursos de visão.
pub fn runtime_disponivel(modelo: &Path) -> bool {
    modelo.parent().is_some_and(|d| d.join(ORT_LIB).is_file()) || runtime_dir().is_some_and(|d| d.join(ORT_LIB).is_file())
}

static ENV: OnceLock<ort::environment::Environment> = OnceLock::new();
static INIT: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

fn environment(dir: &Path) -> Result<&'static ort::environment::Environment, String> {
    let _guard = INIT.lock();
    if let Some(env) = ENV.get() { return Ok(env); }
    let lib = dir.join(ORT_LIB);
    if !lib.is_file() { return Err(format!("motor de visão não instalado: falta {ORT_LIB}")); }
    verify_model(&lib)?;
    #[cfg(windows)]
    if dir.join("DirectML.dll").is_file() {
        verify_model(&dir.join("DirectML.dll"))?;
        ort::util::preload_dylib(dir.join("DirectML.dll")).map_err(|e| e.to_string())?;
    }
    let env = ort::init_from(&lib).map_err(|e| e.to_string())?.with_name("orion-visao").build().map_err(|e| e.to_string())?;
    let _ = ENV.set(env);
    ENV.get().ok_or_else(|| "ambiente de visão indisponível".into())
}

/// Confere os pesos conhecidos antes da primeira carga, incluindo os usados na autenticação.
pub fn verify_model(path: &Path) -> Result<(), String> {
    if !path.is_file() { return Err(format!("modelo de visão não instalado: {}", path.file_name().unwrap_or_default().to_string_lossy())); }
    if let Some(mut artifact) = orion_local::catalog::all().into_iter().find(|a| Some(a.filename.as_str()) == path.file_name().and_then(|n| n.to_str())) {
        let (sha, bytes) = artifact.final_digest();
        let sha = sha.to_string();
        artifact.sha256 = sha;
        artifact.bytes = bytes;
        orion_local::download::verify(path, &artifact).map_err(|_| "modelo de visão alterado; reinstale os recursos de visão".to_string())?;
    }
    Ok(())
}

/// DirectML/CoreML quando a sessão aceita o modelo; CPU como alternativa. Reusa o ambiente e
/// mantém a sessão pronta entre quadros (REGRAS.md: portabilidade; rosto é local).
pub fn session(path: &Path) -> Result<(ort::session::Session, Accel), String> {
    load_session(path, false, 2)
}

pub fn cpu_session(path: &Path) -> Result<ort::session::Session, String> {
    load_session(path, true, 2).map(|(s, _)| s)
}

/// F28 voz: sessão com mais threads para um modelo grande (o reconhecedor Parakeet); `cpu_only` como acima.
pub fn sessao_com_threads(path: &Path, cpu_only: bool, threads: usize) -> Result<ort::session::Session, String> {
    load_session(path, cpu_only, threads.clamp(1, 8)).map(|(s, _)| s)
}

fn warm(session: &mut ort::session::Session, path: &Path) -> Result<(), String> {
    let shape = match path.file_name().and_then(|n| n.to_str()).unwrap_or("") {
        "face_detection_yunet_2023mar.onnx" | "object_detection_yolox_2022nov.onnx" => [1usize,3,640,640],
        "face_recognition_sface_2021dec.onnx" => [1,3,112,112],
        "palm_detection_mediapipe_2023feb.onnx" => [1,192,192,3],
        "handpose_estimation_mediapipe_2023feb.onnx" => [1,224,224,3],
        _ => return Ok(()),
    };
    // Compila kernels/aloca buffers antes de usar a câmera. Não usa nem guarda um rosto real.
    let tensor = ort::value::Tensor::from_array((shape,vec![0.0f32;shape.iter().product()])).map_err(|e|e.to_string())?;
    session.run(ort::inputs![tensor]).map_err(|e|e.to_string())?;
    Ok(())
}

fn load_session(path: &Path, cpu_only: bool, threads: usize) -> Result<(ort::session::Session, Accel), String> {
    verify_model(path)?;
    let dir = path.parent().filter(|d| d.join(ORT_LIB).is_file()).map(Path::to_path_buf)
        .or_else(runtime_dir).ok_or("pasta do motor de visão indisponível")?;
    let env = environment(&dir)?;
    // O SFace original declara pesos também como entradas. Removê-los dessa lista mantém os
    // pesos e operações idênticos e permite fusão de convoluções/BN pelo runtime, inclusive GPU.
    let optimized = if path.file_name().is_some_and(|n| n == "face_recognition_sface_2021dec.onnx") {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        Some(pb::sem_pesos_nas_entradas(&bytes)?)
    } else { None };
    let commit = |mut builder: ort::session::builder::SessionBuilder| {
        if let Some(bytes) = &optimized { builder.commit_from_memory(bytes) } else { builder.commit_from_file(path) }
    };
    let ready = |builder| -> Result<ort::session::Session,String> {
        let mut session = commit(builder).map_err(|e|e.to_string())?;
        warm(&mut session,path)?;
        Ok(session)
    };
    let builder = || -> Result<ort::session::builder::SessionBuilder, String> {
        ort::session::Session::builder(env).map_err(|e| e.to_string())?
            .with_intra_threads(threads).map_err(|e| e.to_string())
    };
    // o erro grande é o `ort::Error<SessionBuilder>` da biblioteca, convertido em texto logo abaixo
    // Gerente de VRAM: o DirectML só entra se o espaço do modelo couber no orçamento; senão, CPU.
    #[cfg(windows)]
    let lease = if cpu_only { None } else { onnx_lease(path) };
    #[cfg(windows)]
    #[allow(clippy::result_large_err)]
    if let Some(lease) = lease {
        let accelerated = builder()?.with_memory_pattern(false)
            .and_then(|b| b.with_parallel_execution(false))
            .and_then(|b| b.with_execution_providers([ort::ep::DirectML::default().with_performance_preference(ort::ep::directml::PerformancePreference::HighPerformance).build().error_on_failure()]))
            .map_err(|e| e.to_string()).and_then(ready);
        match accelerated {
            Ok(s) => {
                hold(path, Some(lease));
                return Ok((s, Accel::DirectMl));
            }
            Err(e) => tracing::info!("visão: DirectML indisponível ({e}); usando CPU"),
        }
    }
    // na CPU (pedido ou queda da GPU), a reserva deste modelo sai do orçamento
    #[cfg(windows)]
    hold(path, None);
    #[cfg(target_os = "macos")]
    if !cpu_only {
        if let Ok(b) = builder()?.with_execution_providers([ort::ep::CoreML::default().build().error_on_failure()]) {
            if let Ok(s) = ready(b) { return Ok((s, Accel::CoreMl)); }
        }
    }
    let _ = cpu_only;
    ready(builder()?).map(|s| (s, Accel::Cpu))
}

/// Reservas de VRAM dos modelos na GPU, uma por arquivo. Quem segura a sessão não precisa guardar a
/// reserva: ela é trocada quando o mesmo modelo carrega de novo e sai quando ele volta para a CPU.
#[cfg(windows)]
static LEASES: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashMap<PathBuf, orion_local::vram::Lease>>> = std::sync::LazyLock::new(Default::default);

/// Espaço que o DirectML ocupa com um modelo: os pesos em dobro (cópia de trabalho) e uma folga fixa.
pub fn onnx_vram(path: &Path) -> u64 {
    let bytes = path.metadata().map(|m| m.len()).unwrap_or(0);
    bytes.saturating_mul(2) + 128 * orion_local::vram::MIB
}

#[cfg(windows)]
fn onnx_lease(path: &Path) -> Option<orion_local::vram::Lease> {
    // recarga do mesmo modelo: a reserva antiga sai antes de pedir a nova
    hold(path, None);
    let label = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    orion_local::vram::reserve(orion_local::vram::Owner::Onnx, &label, onnx_vram(path))
}

#[cfg(windows)]
fn hold(path: &Path, lease: Option<orion_local::vram::Lease>) {
    let mut g = LEASES.lock();
    match lease {
        Some(lease) => {
            g.insert(path.to_path_buf(), lease);
        }
        None => {
            g.remove(path);
        }
    }
}

/// Edição mínima do protobuf ONNX, direto no formato binário (sem decodificar o modelo inteiro): tira das
/// entradas do grafo as que são pesos (`initializer`) e sobe `ir_version` para no mínimo 4. O resto dos
/// bytes passa intacto, na ordem original.
pub(crate) mod pb {
    // ModelProto: ir_version = 1, graph = 7. GraphProto: initializer = 5, input = 11.
    // TensorProto.name = 8. ValueInfoProto.name = 1.
    const MODEL_IR_VERSION: u64 = 1;
    const MODEL_GRAPH: u64 = 7;
    const GRAPH_INITIALIZER: u64 = 5;
    const GRAPH_INPUT: u64 = 11;
    const TENSOR_NAME: u64 = 8;
    const VALUE_INFO_NAME: u64 = 1;

    fn varint(b: &[u8], i: &mut usize) -> Result<u64, String> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *b.get(*i).ok_or("protobuf truncado")?;
            *i += 1;
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("varint inválido".into())
    }

    fn put_varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    /// Um campo: (número, tipo, faixa do valor, faixa do campo inteiro).
    struct Campo {
        numero: u64,
        tipo: u64,
        valor: std::ops::Range<usize>,
        inteiro: std::ops::Range<usize>,
    }

    fn campos(b: &[u8]) -> Result<Vec<Campo>, String> {
        let mut i = 0;
        let mut out = vec![];
        while i < b.len() {
            let ini = i;
            let chave = varint(b, &mut i)?;
            let (numero, tipo) = (chave >> 3, chave & 7);
            let valor = match tipo {
                0 => {
                    let a = i;
                    varint(b, &mut i)?;
                    a..i
                }
                1 => i..i + 8,
                2 => {
                    let n = varint(b, &mut i)? as usize;
                    i..i.checked_add(n).ok_or("tamanho inválido")?
                }
                5 => i..i + 4,
                _ => return Err(format!("tipo de campo protobuf não suportado: {tipo}")),
            };
            if valor.end > b.len() {
                return Err("protobuf truncado".into());
            }
            i = valor.end;
            out.push(Campo { numero, tipo, valor, inteiro: ini..i });
        }
        Ok(out)
    }

    fn nome(b: &[u8], campo_nome: u64) -> Result<Option<Vec<u8>>, String> {
        Ok(campos(b)?.into_iter().find(|c| c.numero == campo_nome && c.tipo == 2).map(|c| b[c.valor].to_vec()))
    }

    fn put_len(out: &mut Vec<u8>, numero: u64, dados: &[u8]) {
        put_varint(out, numero << 3 | 2);
        put_varint(out, dados.len() as u64);
        out.extend_from_slice(dados);
    }

    fn grafo(b: &[u8]) -> Result<Vec<u8>, String> {
        let todos = campos(b)?;
        let mut pesos = std::collections::HashSet::new();
        for c in todos.iter().filter(|c| c.numero == GRAPH_INITIALIZER && c.tipo == 2) {
            if let Some(n) = nome(&b[c.valor.clone()], TENSOR_NAME)? {
                pesos.insert(n);
            }
        }
        let mut out = Vec::with_capacity(b.len());
        for c in &todos {
            if c.numero == GRAPH_INPUT && c.tipo == 2 && nome(&b[c.valor.clone()], VALUE_INFO_NAME)?.is_some_and(|n| pesos.contains(&n)) {
                continue;
            }
            out.extend_from_slice(&b[c.inteiro.clone()]);
        }
        Ok(out)
    }

    pub fn sem_pesos_nas_entradas(b: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(b.len());
        let mut tinha_versao = false;
        for c in campos(b)? {
            match (c.numero, c.tipo) {
                (MODEL_IR_VERSION, 0) => {
                    tinha_versao = true;
                    let mut i = c.valor.start;
                    put_varint(&mut out, MODEL_IR_VERSION << 3);
                    put_varint(&mut out, varint(b, &mut i)?.max(4));
                }
                (MODEL_GRAPH, 2) => put_len(&mut out, MODEL_GRAPH, &grafo(&b[c.valor])?),
                _ => out.extend_from_slice(&b[c.inteiro]),
            }
        }
        if !tinha_versao {
            put_varint(&mut out, MODEL_IR_VERSION << 3);
            put_varint(&mut out, 4);
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::pb::sem_pesos_nas_entradas;

    fn len(numero: u64, dados: &[u8]) -> Vec<u8> {
        let mut v = vec![(numero << 3 | 2) as u8, dados.len() as u8];
        v.extend_from_slice(dados);
        v
    }

    #[test]
    fn tira_pesos_das_entradas_e_sobe_a_versao() {
        // grafo: entradas "x" e "w", peso "w"; o nó (campo 1) passa intacto
        let entrada = |n: &str| len(11, &len(1, n.as_bytes()));
        let mut grafo = len(1, b"no");
        grafo.extend(len(5, &len(8, b"w")));
        grafo.extend(entrada("x"));
        grafo.extend(entrada("w"));
        let mut modelo = vec![1 << 3, 3];
        modelo.extend(len(7, &grafo));
        let mut esperado_grafo = len(1, b"no");
        esperado_grafo.extend(len(5, &len(8, b"w")));
        esperado_grafo.extend(entrada("x"));
        let mut esperado = vec![1 << 3, 4];
        esperado.extend(len(7, &esperado_grafo));
        assert_eq!(sem_pesos_nas_entradas(&modelo).unwrap(), esperado);
    }

    #[test]
    fn protobuf_truncado_vira_erro() {
        assert!(sem_pesos_nas_entradas(&[7 << 3 | 2, 50, 1]).is_err());
    }
}
