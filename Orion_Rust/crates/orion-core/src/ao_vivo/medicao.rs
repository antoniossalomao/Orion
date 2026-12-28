//! Medição de cada pedido do modo ao vivo (F28.01): cinco tempos, para ver qual etapa atrasa.
//! Fim da fala → texto pronto → decisão (regra ou agente) → ação → janela relida. Só números e o tipo do
//! pedido; nada do que foi dito ou digitado (REGRAS.md: toda saída de dado fica registrada, sem conteúdo).
//!
//! Bancada (F28): p50 e p95 de cada etapa por caminho (regra ou agente) e os tempos de dentro do agente com os
//! modelos do Orion (primeiro texto, primeira chamada, primeira ação, resposta), na memória da sessão (no
//! máximo [`GUARDADAS`] de cada). A gravação em JSONL na pasta de dados é opcional e começa desligada: só
//! números e o tipo, com teto de tamanho e uma cópia anterior.

use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

pub const ETAPAS: [&str; 5] = ["fim_da_fala", "texto_pronto", "decisao", "acao", "janela_relida"];
/// Tempos de dentro do agente com os modelos do Orion, contados de quando o pedido chega a ele.
pub const ETAPAS_MODELO: [&str; 5] = ["primeiro_texto", "primeira_chamada", "primeira_acao", "resposta", "verificacao"];
pub const GUARDADAS: usize = 50;
/// Teto do arquivo de tempos; passou, ele vira `tempos.1.jsonl` (a cópia anterior sai) e começa outro.
pub const MAX_REGISTRO: u64 = 1024 * 1024;

/// Um pedido em andamento.
#[derive(Debug, Clone)]
pub struct Cronometro {
    inicio: Instant,
    marcas: [Option<u128>; 5],
    pub origem: &'static str,
    pub caminho: &'static str,
}

impl Cronometro {
    /// Começa no fim da fala (voz) ou no envio do texto.
    pub fn novo(origem: &'static str) -> Self {
        let mut c = Self { inicio: Instant::now(), marcas: [None; 5], origem, caminho: "" };
        c.marcas[0] = Some(0);
        c
    }

    /// Para a voz: o fim da fala foi antes de o texto ficar pronto.
    pub fn desde(origem: &'static str, fim_da_fala: Instant) -> Self {
        let mut c = Self { inicio: fim_da_fala, marcas: [None; 5], origem, caminho: "" };
        c.marcas[0] = Some(0);
        c
    }

    pub fn marcar(&mut self, etapa: usize) {
        if let Some(m) = self.marcas.get_mut(etapa) {
            *m = Some(self.inicio.elapsed().as_millis());
        }
    }

    pub fn json(&self) -> Value {
        let mut v = json!({"origem": self.origem, "caminho": self.caminho, "memoria_mb": memoria_mb()});
        for (i, e) in ETAPAS.iter().enumerate() {
            v[*e] = json!(self.marcas[i]);
        }
        v
    }

    /// Do fim da fala até a ação (meta da fase 3: até 1 s num comando simples).
    pub fn ate_a_acao(&self) -> Option<u128> {
        self.marcas[3]
    }
}

/// Tempos de um pedido dentro do agente com os modelos do Orion. Só números.
#[derive(Debug, Clone, Default)]
pub struct TemposModelo {
    inicio: Option<Instant>,
    marcas: [Option<u128>; 5],
    pub rodadas: u32,
    pub chamadas: u32,
}

impl TemposModelo {
    pub fn novo() -> Self {
        Self { inicio: Some(Instant::now()), ..Default::default() }
    }

    /// Marca a etapa só na primeira vez (o primeiro texto, a primeira chamada).
    pub fn primeira(&mut self, etapa: usize) {
        if self.marcas.get(etapa).is_some_and(Option::is_none) {
            self.marcar(etapa);
        }
    }

    pub fn marcar(&mut self, etapa: usize) {
        if let (Some(i), Some(m)) = (self.inicio, self.marcas.get_mut(etapa)) {
            *m = Some(i.elapsed().as_millis());
        }
    }

    pub fn json(&self) -> Value {
        let mut v = json!({"origem": "agente", "caminho": "modelo", "rodadas": self.rodadas, "chamadas": self.chamadas});
        for (i, e) in ETAPAS_MODELO.iter().enumerate() {
            v[*e] = json!(self.marcas[i]);
        }
        v
    }
}

#[derive(Debug, Default)]
pub struct Medicoes {
    feitas: VecDeque<Value>,
    modelo: VecDeque<Value>,
}

fn empurrar(fila: &mut VecDeque<Value>, v: Value) {
    if fila.len() >= GUARDADAS {
        fila.pop_front();
    }
    fila.push_back(v);
}

/// Percentil pelo posto mais próximo (sempre um valor medido de verdade). `None` sem amostras.
pub fn percentil(ordenados: &[u64], p: usize) -> Option<u64> {
    let posto = (ordenados.len() * p).div_ceil(100);
    posto.checked_sub(1).and_then(|i| ordenados.get(i)).copied()
}

/// `n`, p50 e p95 de uma etapa entre as medições dadas.
fn estatistica<'a>(medidas: impl Iterator<Item = &'a Value>, etapa: &str) -> Value {
    let mut v: Vec<u64> = medidas.filter_map(|m| m[etapa].as_u64()).collect();
    v.sort_unstable();
    json!({"n": v.len(), "p50": percentil(&v, 50), "p95": percentil(&v, 95)})
}

impl Medicoes {
    pub fn guardar(&mut self, c: &Cronometro) {
        empurrar(&mut self.feitas, c.json());
    }

    pub fn guardar_modelo(&mut self, t: &TemposModelo) {
        empurrar(&mut self.modelo, t.json());
    }

    pub fn ultimas(&self, n: usize) -> Vec<Value> {
        self.feitas.iter().rev().take(n).cloned().collect()
    }

    /// Mediana de cada etapa, em ms, por caminho (regra ou agente).
    pub fn resumo(&self) -> Value {
        let mut out = json!({});
        for caminho in ["regra", "agente"] {
            let mut etapas = json!({});
            for e in ETAPAS.iter().skip(1) {
                let mut v: Vec<u64> = self.feitas.iter().filter(|m| m["caminho"] == caminho).filter_map(|m| m[*e].as_u64()).collect();
                v.sort_unstable();
                etapas[*e] = if v.is_empty() { Value::Null } else { json!(v[v.len() / 2]) };
            }
            out[caminho] = etapas;
        }
        out
    }

    /// Bancada: `n`, p50 e p95 de cada etapa por caminho e os tempos de dentro do agente, em ms.
    pub fn bancada(&self) -> Value {
        let mut out = json!({});
        for caminho in ["regra", "agente"] {
            let mut etapas = json!({});
            for e in ETAPAS.iter().skip(1) {
                etapas[*e] = estatistica(self.feitas.iter().filter(|m| m["caminho"] == caminho), e);
            }
            out[caminho] = etapas;
        }
        let mut modelo = json!({});
        for e in ETAPAS_MODELO {
            modelo[e] = estatistica(self.modelo.iter(), e);
        }
        for e in ["rodadas", "chamadas"] {
            modelo[e] = estatistica(self.modelo.iter(), e);
        }
        out["modelo"] = modelo;
        // memória do processo no fim de cada pedido: mostra se a sessão cresce sem parar
        let mut mem = estatistica(self.feitas.iter(), "memoria_mb");
        mem["max"] = json!(self.feitas.iter().filter_map(|m| m["memoria_mb"].as_u64()).max());
        out["memoria_mb"] = mem;
        out["amostras"] = json!({"pedidos": self.feitas.len(), "modelo": self.modelo.len(), "teto": GUARDADAS});
        out
    }
}

/// Memória em uso pelo processo do Orion agora, em MB (conjunto de trabalho no Windows, residente no Linux).
/// `None` se o sistema não disser. Custa microssegundos: dá para medir a cada pedido.
pub fn memoria_mb() -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut c = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        // SAFETY: estrutura do tamanho declarado em `cb`, do próprio processo.
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) }.ok()?;
        Some(c.WorkingSetSize as u64 / (1024 * 1024))
    }
    #[cfg(target_os = "linux")]
    {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let paginas: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
        Some(paginas * 4096 / (1024 * 1024))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

// ── gravação opcional (desligada por padrão) ────────────────────────────────

static REGISTRO: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Liga (com a pasta de dados) ou desliga a gravação dos tempos em `ao-vivo/tempos.jsonl`.
pub fn definir_registro(dados: Option<PathBuf>) {
    *REGISTRO.lock() = dados.map(|d| d.join("ao-vivo").join("tempos.jsonl"));
}

pub fn registro_ligado() -> bool {
    REGISTRO.lock().is_some()
}

/// Só os campos de número e o tipo: nunca texto do pedido, mesmo que alguém ponha um campo novo na medição.
fn so_numeros(v: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(o) = v.as_object() {
        for (k, x) in o {
            let tipo = matches!(k.as_str(), "origem" | "caminho") && x.as_str().is_some_and(|t| t.len() <= 24 && t.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
            if x.is_number() || x.is_null() || tipo {
                out.insert(k.clone(), x.clone());
            }
        }
    }
    out.insert("t".into(), json!(chrono::Utc::now().timestamp()));
    Value::Object(out)
}

/// Acrescenta uma linha ao arquivo, se a gravação está ligada. Bloqueante (arquivo): quem chama do runtime usa
/// `spawn_blocking`. Falha de disco não derruba o pedido.
pub fn gravar(v: &Value) {
    let Some(caminho) = REGISTRO.lock().clone() else { return };
    let _ = gravar_em(&caminho, &so_numeros(v));
}

fn gravar_em(caminho: &std::path::Path, linha: &Value) -> std::io::Result<()> {
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    if std::fs::metadata(caminho).is_ok_and(|m| m.len() >= MAX_REGISTRO) {
        std::fs::rename(caminho, caminho.with_extension("1.jsonl"))?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(caminho)?;
    writeln!(f, "{linha}")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn memoria_do_processo_vem_em_mb() {
        let m = memoria_mb().expect("statm");
        assert!(m > 0 && m < 64 * 1024, "{m} MB");
        assert!(Cronometro::novo("texto").json()["memoria_mb"].is_u64());
    }

    #[test]
    fn so_numeros_e_mediana_por_caminho() {
        let mut m = Medicoes::default();
        for _ in 0..3 {
            let mut c = Cronometro::novo("texto");
            c.caminho = "regra";
            c.marcar(1);
            c.marcar(2);
            c.marcar(3);
            m.guardar(&c);
        }
        let r = m.resumo();
        assert!(r["regra"]["acao"].is_u64());
        assert!(r["agente"]["acao"].is_null());
        let u = &m.ultimas(1)[0];
        assert_eq!(u.as_object().unwrap().len(), 8, "origem, caminho, memória e cinco tempos: nada do pedido");
    }

    #[test]
    fn percentil_pelo_posto_mais_proximo() {
        let v: Vec<u64> = (1..=20).collect();
        assert_eq!((percentil(&v, 50), percentil(&v, 95)), (Some(10), Some(19)));
        assert_eq!(percentil(&[7], 95), Some(7));
        assert_eq!(percentil(&[], 50), None);
    }

    #[test]
    fn bancada_por_caminho_e_do_modelo_com_teto() {
        let mut m = Medicoes::default();
        for i in 0..(GUARDADAS + 10) {
            let mut c = Cronometro::novo("voz");
            c.caminho = if i % 2 == 0 { "regra" } else { "agente" };
            c.marcar(2);
            m.guardar(&c);
            let mut t = TemposModelo::novo();
            t.primeira(0);
            t.primeira(0);
            t.rodadas = 2;
            m.guardar_modelo(&t);
        }
        let b = m.bancada();
        assert_eq!(b["amostras"]["pedidos"], GUARDADAS, "teto na memória");
        assert_eq!(b["regra"]["decisao"]["n"], GUARDADAS / 2);
        assert!(b["regra"]["decisao"]["p95"].is_u64());
        assert_eq!(b["modelo"]["rodadas"]["p50"], 2);
        assert!(b["modelo"]["primeiro_texto"]["p50"].is_u64());
        assert!(b["modelo"]["resposta"]["p50"].is_null(), "etapa não marcada fica sem número");
    }

    #[test]
    fn registro_so_leva_numeros_e_roda_no_teto() {
        let v = so_numeros(&json!({"origem": "voz", "caminho": "regra", "acao": 120, "texto": "segredo", "outro": {"x": 1}, "caminho_falso": "abc"}));
        let o = v.as_object().unwrap();
        assert!(o.get("texto").is_none() && o.get("outro").is_none() && o.get("caminho_falso").is_none());
        assert_eq!((o["origem"].as_str(), o["acao"].as_u64()), (Some("voz"), Some(120)));
        let estranho = so_numeros(&json!({"origem": "Fala do Antônio: abre o banco"}));
        assert!(estranho.get("origem").is_none(), "texto livre no tipo não passa");

        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("ao-vivo").join("tempos.jsonl");
        std::fs::create_dir_all(arq.parent().unwrap()).unwrap();
        std::fs::write(&arq, vec![b'x'; MAX_REGISTRO as usize]).unwrap();
        gravar_em(&arq, &json!({"acao": 1})).unwrap();
        assert!(arq.with_extension("1.jsonl").exists(), "passou do teto: vira a cópia anterior");
        assert_eq!(std::fs::read_to_string(&arq).unwrap().lines().count(), 1);
    }
}
