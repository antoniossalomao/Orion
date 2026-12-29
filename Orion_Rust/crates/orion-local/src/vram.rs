//! Gerente único de VRAM: um orçamento só, no processo do Orion, para o modelo local (worker do
//! llama.cpp), o Whisper e o ONNX Runtime (DirectML). Antes de pôr algo na placa, quem carrega pede uma
//! reserva; se não couber, carrega na CPU (ou, no modelo local, só as camadas que cabem). A reserva sai
//! do orçamento quando o `Lease` é descartado, junto com o que ela segura.
//!
//! A conta usa o menor entre o que a placa diz ter livre agora e o total menos o que já foi reservado,
//! e deixa uma margem para o Windows e a janela (WebView2). Nada é medido por estimativa da tela: o que
//! o painel de saúde mostra como "reservado" é exatamente o que entrou aqui.
use crate::gguf::Shape;
use serde::Serialize;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const MIB: u64 = 1024 * 1024;
/// "Todas as camadas" para o llama.cpp (acima do número real, ele põe também a saída na GPU).
pub const ALL_LAYERS: u32 = 999;
/// Buffers de cálculo do llama.cpp (lote de 256 tokens, saída do vocabulário) além de pesos e cache.
pub const COMPUTE_RESERVE: u64 = 512 * MIB;
/// Camadas que se supõem quando o GGUF não informa o formato.
const LAYERS_GUESS: u32 = 32;
/// Por quanto tempo uma leitura da placa vale antes de perguntar de novo.
const DETECT_TTL: Duration = Duration::from_secs(2);

/// A placa de vídeo usada pelo Orion: a de mais memória dedicada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gpu {
    pub name: String,
    pub total: u64,
    pub free: u64,
    pub nvidia: bool,
}

/// Quem segura a reserva.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Llm,
    Whisper,
    Onnx,
}

/// Uma reserva viva, como o painel de saúde mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeaseInfo {
    pub id: u64,
    pub owner: Owner,
    pub label: String,
    pub bytes: u64,
    /// Camadas na GPU e total do modelo (só o modelo local); `None` no total quando o GGUF não informa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layers: Option<(u32, Option<u32>)>,
}

#[derive(Default)]
struct Ledger {
    next: u64,
    leases: Vec<LeaseInfo>,
}

static LEDGER: LazyLock<Mutex<Ledger>> = LazyLock::new(Default::default);

fn ledger() -> std::sync::MutexGuard<'static, Ledger> {
    LEDGER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reserva no orçamento; sai dele ao ser descartada.
#[derive(Debug)]
pub struct Lease {
    id: u64,
}

impl Lease {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// O que de fato foi para a placa (o worker caiu para menos camadas ou para a CPU, por exemplo).
    pub fn update(&self, bytes: u64, layers: Option<(u32, Option<u32>)>) {
        if let Some(l) = ledger().leases.iter_mut().find(|l| l.id == self.id) {
            l.bytes = bytes;
            l.layers = layers;
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        ledger().leases.retain(|l| l.id != self.id);
    }
}

fn insert(g: &mut Ledger, owner: Owner, label: &str, bytes: u64, layers: Option<(u32, Option<u32>)>) -> Lease {
    g.next += 1;
    let id = g.next;
    g.leases.push(LeaseInfo { id, owner, label: label.chars().take(120).collect(), bytes, layers });
    Lease { id }
}

pub fn leases() -> Vec<LeaseInfo> {
    ledger().leases.clone()
}

pub fn leased_total() -> u64 {
    ledger().leases.iter().map(|l| l.bytes).sum()
}

/// Folga que fica sempre livre: Windows, composição das janelas e a WebView2 também usam a placa.
pub fn margin(total: u64) -> u64 {
    (total / 16).max(512 * MIB)
}

/// O que ainda pode entrar na placa, dado o que ela diz ter livre e o que já foi reservado.
pub fn available_with(gpu: &Gpu, leased: u64) -> u64 {
    gpu.free.min(gpu.total.saturating_sub(leased)).saturating_sub(margin(gpu.total))
}

/// O que ainda pode entrar na placa agora; `None` sem placa conhecida.
pub fn available() -> Option<u64> {
    let gpu = detect()?;
    Some(available_with(&gpu, leased_total()))
}

/// Reserva `bytes` para o Whisper ou o ONNX se couber agora. `None` quando não cabe: quem pediu carrega
/// na CPU. Sem placa conhecida (o Windows não informou), a reserva entra mesmo assim, como antes do
/// gerente: não há como saber, e a falha de carga na GPU continua caindo para a CPU.
pub fn reserve(owner: Owner, label: &str, bytes: u64) -> Option<Lease> {
    let gpu = detect();
    let mut g = ledger();
    let leased: u64 = g.leases.iter().map(|l| l.bytes).sum();
    if let Some(gpu) = gpu {
        if bytes > available_with(&gpu, leased) {
            return None;
        }
    }
    Some(insert(&mut g, owner, label, bytes, None))
}

/// Plano do modelo local: quantas camadas vão para a GPU e quanto isso reserva.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LlmPlan {
    /// 0 = só CPU; `ALL_LAYERS` = o modelo inteiro na GPU.
    pub layers: u32,
    pub total_layers: Option<u32>,
    pub bytes: u64,
}

/// Cache de atenção do contexto inteiro: chave e valor por camada, em 8 bits (Q8_0) ou 16 bits.
pub fn kv_bytes(shape: &Shape, context: u32, q8: bool) -> u64 {
    let per_head = u64::from(shape.embd / shape.heads);
    let width = per_head * u64::from(shape.heads_kv);
    let elems = u64::from(shape.layers) * u64::from(context) * 2 * width;
    if q8 {
        elems * 34 / 32
    } else {
        elems * 2
    }
}

/// Conta pura: com `available` bytes livres na placa, quanto do modelo cabe. `extra` é o que vai inteiro
/// para a GPU com qualquer número de camadas (o projetor de imagem do modelo de visão).
pub fn plan_llm(model_bytes: u64, shape: Option<Shape>, extra: u64, context: u32, kv_q8: bool, available: Option<u64>) -> LlmPlan {
    let total_layers = shape.map(|s| s.layers);
    let layers = total_layers.unwrap_or(LAYERS_GUESS).max(1);
    let kv = shape.map(|s| kv_bytes(&s, context, kv_q8)).unwrap_or(model_bytes / 16);
    let fixed = COMPUTE_RESERVE.saturating_add(extra);
    let full = model_bytes.saturating_add(kv).saturating_add(fixed);
    let Some(available) = available else {
        // placa desconhecida: como antes do gerente, tenta tudo na GPU; o worker cai para a CPU se falhar
        return LlmPlan { layers: ALL_LAYERS, total_layers, bytes: full };
    };
    if available >= full {
        return LlmPlan { layers: ALL_LAYERS, total_layers, bytes: full };
    }
    // a saída e as embeddings contam como mais uma "camada" de pesos
    let per_layer = model_bytes / (u64::from(layers) + 1) + kv / u64::from(layers);
    let fit = available.saturating_sub(fixed).checked_div(per_layer.max(1)).unwrap_or(0).min(u64::from(layers)) as u32;
    // poucas camadas na placa custam mais em cópia do que ganham: abaixo de 1/10 fica tudo na CPU
    if fit == 0 || fit < layers.div_ceil(10) {
        return LlmPlan { layers: 0, total_layers, bytes: 0 };
    }
    LlmPlan { layers: fit, total_layers, bytes: u64::from(fit) * per_layer + fixed }
}

/// Planeja e reserva o modelo local de uma vez (outra carga não entra no meio da conta).
pub fn reserve_llm(label: &str, model: &Path, extra: u64, context: u32, kv_q8: bool) -> (LlmPlan, Option<Lease>) {
    let bytes = model.metadata().map(|m| m.len()).unwrap_or(0);
    let shape = crate::gguf::shape(model);
    let gpu = detect();
    let mut g = ledger();
    let leased: u64 = g.leases.iter().map(|l| l.bytes).sum();
    let plan = plan_llm(bytes, shape, extra, context, kv_q8, gpu.as_ref().map(|gpu| available_with(gpu, leased)));
    if plan.layers == 0 {
        return (plan, None);
    }
    let lease = insert(&mut g, Owner::Llm, label, plan.bytes, Some((plan.layers.min(plan.total_layers.unwrap_or(plan.layers)), plan.total_layers)));
    (plan, Some(lease))
}

/// Linha do `nvidia-smi --query-gpu=name,memory.total,memory.free --format=csv,noheader,nounits` (MiB).
pub fn parse_nvidia_smi(out: &str) -> Option<Gpu> {
    let line = out.lines().find(|l| !l.trim().is_empty())?;
    let mut parts = line.split(',').map(str::trim);
    let name = parts.next().filter(|n| !n.is_empty())?.replace("NVIDIA GeForce ", "");
    let total: u64 = parts.next()?.parse().ok()?;
    let free: u64 = parts.next()?.parse().ok()?;
    (total > 0 && free <= total).then(|| Gpu { name, total: total * MIB, free: free * MIB, nvidia: true })
}

/// A placa agora (lida no máximo a cada 2 s). `None` sem placa dedicada ou fora do Windows.
pub fn detect() -> Option<Gpu> {
    static CACHE: Mutex<Option<(Instant, Option<Gpu>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, gpu)) = cache.as_ref() {
        if at.elapsed() < DETECT_TTL {
            return gpu.clone();
        }
    }
    let gpu = detect_now();
    *cache = Some((Instant::now(), gpu.clone()));
    gpu
}

#[cfg(windows)]
fn detect_now() -> Option<Gpu> {
    nvidia_smi().or_else(dxgi)
}

#[cfg(not(windows))]
fn detect_now() -> Option<Gpu> {
    None
}

#[cfg(windows)]
fn nvidia_smi() -> Option<Gpu> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=name,memory.total,memory.free", "--format=csv,noheader,nounits"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    out.status.success().then(|| parse_nvidia_smi(&String::from_utf8_lossy(&out.stdout)))?
}

/// Sem `nvidia-smi` (AMD, Intel ou driver sem a ferramenta): o DXGI informa a memória dedicada e o
/// orçamento que o Windows dá a este processo; livre = orçamento menos o que o processo já usa.
#[cfg(windows)]
fn dxgi() -> Option<Gpu> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO};
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<Gpu> = None;
    let mut index = 0;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
        index += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (desc.DedicatedVideoMemory as u64) < 1024 * MIB {
            continue;
        }
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
        let total = desc.DedicatedVideoMemory as u64;
        let free = adapter
            .cast::<IDXGIAdapter3>()
            .ok()
            .and_then(|a3| {
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                unsafe { a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.ok().map(|_| info)
            })
            .map(|info| info.Budget.saturating_sub(info.CurrentUsage).min(total))
            .unwrap_or(total);
        if best.as_ref().is_none_or(|b| total > b.total) {
            best = Some(Gpu { name, total, free, nvidia: desc.VendorId == 0x10DE });
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * MIB;
    /// Qwen 3 8B: 36 camadas, 4096 de largura, 32 cabeças, 8 de chave e valor.
    const QWEN8: Shape = Shape { layers: 36, embd: 4096, heads: 32, heads_kv: 8 };

    #[test]
    fn le_o_nvidia_smi() {
        let gpu = parse_nvidia_smi("NVIDIA GeForce RTX 2060 SUPER, 8192, 7012\n").unwrap();
        assert_eq!(gpu, Gpu { name: "RTX 2060 SUPER".into(), total: 8 * GIB, free: 7012 * MIB, nvidia: true });
        assert!(parse_nvidia_smi("").is_none());
        assert!(parse_nvidia_smi("RTX, N/A, N/A").is_none());
        assert!(parse_nvidia_smi("RTX, 100, 200").is_none(), "livre acima do total");
    }

    #[test]
    fn margem_e_disponivel() {
        assert_eq!(margin(8 * GIB), 512 * MIB);
        assert_eq!(margin(24 * GIB), 24 * GIB / 16);
        let gpu = Gpu { name: "x".into(), total: 8 * GIB, free: 6 * GIB, nvidia: true };
        assert_eq!(available_with(&gpu, 0), 6 * GIB - 512 * MIB);
        // reservado e ainda não carregado: o livre da placa não mostra, o orçamento sim
        assert_eq!(available_with(&gpu, 4 * GIB), 4 * GIB - 512 * MIB);
        assert_eq!(available_with(&gpu, 9 * GIB), 0);
    }

    #[test]
    fn cache_de_atencao_do_qwen() {
        // 36 × 2048 × 2 × 1024 bytes em 8 bits (com a escala do Q8_0)
        assert_eq!(kv_bytes(&QWEN8, 2048, false), 36 * 2048 * 2 * 1024 * 2);
        assert_eq!(kv_bytes(&QWEN8, 2048, true), 36 * 2048 * 2 * 1024 * 34 / 32);
    }

    #[test]
    fn plano_inteiro_parcial_ou_cpu() {
        let peso = 5 * GIB;
        // cabe tudo
        let tudo = plan_llm(peso, Some(QWEN8), 0, 2048, true, Some(7 * GIB));
        assert_eq!(tudo.layers, ALL_LAYERS);
        assert!(tudo.bytes > peso + COMPUTE_RESERVE);
        // RTX 2060 Super com o Whisper na placa: parte das camadas
        let parcial = plan_llm(peso, Some(QWEN8), 0, 2048, true, Some(4 * GIB));
        assert!(parcial.layers > 0 && parcial.layers < 36, "{parcial:?}");
        assert!(parcial.bytes <= 4 * GIB, "a reserva cabe no que havia");
        assert_eq!(parcial.total_layers, Some(36));
        // quase nada livre: CPU
        let cpu = plan_llm(peso, Some(QWEN8), 0, 2048, true, Some(700 * MIB));
        assert_eq!((cpu.layers, cpu.bytes), (0, 0));
        // placa desconhecida: tenta tudo, como antes
        assert_eq!(plan_llm(peso, None, 0, 2048, true, None).layers, ALL_LAYERS);
        // o projetor de imagem vai inteiro e entra na parte fixa
        let visao = plan_llm(peso, Some(QWEN8), 900 * MIB, 4096, false, Some(4 * GIB));
        assert!(visao.layers < parcial.layers);
    }

    #[test]
    fn reserva_sai_do_orcamento_ao_soltar() {
        let antes = leased_total();
        let a = insert(&mut ledger(), Owner::Whisper, "Whisper small", 700 * MIB, None);
        assert_eq!(leased_total(), antes + 700 * MIB);
        assert!(leases().iter().any(|l| l.id == a.id() && l.owner == Owner::Whisper));
        a.update(300 * MIB, None);
        assert_eq!(leased_total(), antes + 300 * MIB);
        drop(a);
        assert_eq!(leased_total(), antes);
    }

    #[test]
    fn plano_le_o_gguf_do_disco() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.gguf");
        std::fs::write(&p, crate::gguf::tests::sintetico(36, false)).unwrap();
        assert_eq!(crate::gguf::shape(&p), Some(QWEN8));
    }
}
