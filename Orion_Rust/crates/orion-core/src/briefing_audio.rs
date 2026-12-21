//! F15.09: briefing do dia em áudio, no formato de um podcast curto.
//!
//! O roteiro sai dos mesmos dados do briefing em texto (`briefing::coletar`), sem modelo (REGRAS.md:
//! captura rápida e briefing não passam pelo modelo): nada de conteúdo externo vira instrução e nada
//! gasta cota. A narração é a voz instalada no próprio computador (no Windows, `System.Speech`; no
//! macOS, `say`; no Linux, `espeak-ng`), então o texto não sai da máquina. Entre os blocos entra uma
//! vinheta instrumental sintetizada aqui mesmo (senos e sinos, sem arquivo de música nem licença).
//!
//! O arquivo fica em `<dados>/briefings/briefing-AAAA-MM-DD.wav`, com o roteiro ao lado (`.txt`); só os
//! últimos sete dias ficam guardados.

use crate::briefing::{coletar, dia_da_semana, Agenda, Clima, DadosBriefing};
use crate::modos::Modos;
use crate::util::local;
use chrono::{Datelike, Timelike};
use orion_store::ops::Operations;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Taxa do arquivo final (mono, 16 bits).
pub const TAXA: u32 = 24_000;
/// Teto do roteiro inteiro, em caracteres (cerca de seis minutos de fala).
pub const MAX_ROTEIRO: usize = 6_000;
/// Itens falados por seção; o resto vira "e mais N".
pub const MAX_ITENS: usize = 5;
/// Quantos dias de briefing em áudio ficam na pasta.
pub const MANTER_DIAS: usize = 7;
/// Teto de uma fala WAV vinda do narrador.
const MAX_FALA_BYTES: usize = 50 * 1024 * 1024;
const PASTA: &str = "briefings";

const MESES: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

// ---------------------------------------------------------------- roteiro

/// Hora para ser lida em voz alta: "às 14 horas", "às 9 e 5", "ao meio-dia", "à 1 e 30".
pub fn hora_falada(ts: f64) -> String {
    let dt = local(ts);
    let (h, m) = (dt.hour(), dt.minute());
    match (h, m) {
        (0, 0) => "à meia-noite".into(),
        (12, 0) => "ao meio-dia".into(),
        (1, 0) => "à 1 hora".into(),
        (1, m) => format!("à 1 e {m}"),
        (h, 0) => format!("às {h} horas"),
        (h, m) => format!("às {h} e {m}"),
    }
}

/// Data para ser lida em voz alta: "21 de dezembro".
pub fn data_falada(ts: f64) -> String {
    let dt = local(ts);
    format!("{} de {}", dt.day(), MESES[dt.month0() as usize])
}

/// Título de lembrete, tarefa ou evento pronto para a voz: sem formatação, emoji nem símbolos soltos.
pub fn limpar(texto: &str) -> String {
    let base = crate::voice::falavel(texto, 140);
    let limpo: String = base
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() || ",.;:!?-'()%/°…".contains(c) { c } else { ' ' })
        .collect();
    limpo.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(|c: char| c == '-' || c == ',' || c == ';').trim().to_string()
}

/// "a, b e c", até `MAX_ITENS`, depois "e mais N".
fn lista(itens: &[String]) -> String {
    let mut v: Vec<String> = itens.iter().filter(|i| !i.is_empty()).take(MAX_ITENS).cloned().collect();
    let resto = itens.iter().filter(|i| !i.is_empty()).count().saturating_sub(MAX_ITENS);
    if resto > 0 {
        v.push(if resto == 1 { "mais uma".into() } else { format!("mais {resto}") });
    }
    match v.len() {
        0 => String::new(),
        1 => v.remove(0),
        n => format!("{} e {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("um {um}")
    } else {
        format!("{n} {varios}")
    }
}

/// Seção de clima do briefing em texto ("🌤️ Tempo em …" e linhas com "•") como frases faladas.
fn clima_falado(clima: &str) -> String {
    let mut linhas = clima.lines().map(|l| l.trim().trim_start_matches('•').trim()).filter(|l| !l.is_empty());
    let Some(titulo) = linhas.next() else { return String::new() };
    let lugar = limpar(titulo.split_once("Tempo em").map_or(titulo, |(_, l)| l));
    let frases: Vec<String> = linhas
        .map(|l| l.replace("°C", " graus").replace('%', " por cento"))
        .map(|l| limpar(&l))
        .filter(|l| !l.is_empty())
        .map(|l| format!("{l}."))
        .collect();
    if frases.is_empty() {
        return String::new();
    }
    let abre = if lugar.is_empty() { "Primeiro, o tempo.".to_string() } else { format!("Primeiro, o tempo em {lugar}.") };
    format!("{abre} {}", frases.join(" "))
}

/// Roteiro falado do briefing: um bloco por seção, na ordem do texto, com abertura e encerramento.
/// Cada bloco vira uma fala e a vinheta de transição entra entre eles.
pub fn roteiro(d: &DadosBriefing, nome: &str) -> Vec<String> {
    let nome = limpar(nome);
    let mut blocos = vec![format!(
        "Bom dia{}. Aqui é o Orion, com o seu briefing de {}, {}.",
        if nome.is_empty() { String::new() } else { format!(", {nome}") },
        dia_da_semana(d.agora),
        data_falada(d.agora)
    )];
    let tempo = clima_falado(&d.clima);
    if !tempo.is_empty() {
        blocos.push(tempo);
    }
    if let Some(agenda) = &d.agenda {
        let itens: Vec<String> = agenda.lines().map(limpar).filter(|l| !l.is_empty()).collect();
        if !itens.is_empty() {
            blocos.push(format!("Na sua agenda de hoje: {}.", lista(&itens)));
        }
    }
    if !d.atrasados.is_empty() {
        let itens: Vec<String> = d.atrasados.iter().map(|(t, x)| format!("{}, desde {}", limpar(x), data_falada(*t))).collect();
        blocos.push(format!("Ficaram para trás {}: {}.", plural(d.atrasados.len(), "lembrete", "lembretes"), lista(&itens)));
    }
    if !d.lembretes.is_empty() {
        let itens: Vec<String> = d.lembretes.iter().map(|(t, x)| format!("{}, {}", hora_falada(*t), limpar(x))).collect();
        blocos.push(format!("Para hoje, {}: {}.", plural(d.lembretes.len(), "lembrete", "lembretes"), lista(&itens)));
    }
    if !d.agendados.is_empty() {
        let itens: Vec<String> = d.agendados.iter().map(|(t, x)| format!("{}, {}", hora_falada(*t), limpar(x))).collect();
        blocos.push(format!("Também está agendado: {}.", lista(&itens)));
    }
    if !d.tarefas.is_empty() {
        let andamento: Vec<String> = d.tarefas.iter().filter(|(_, a)| *a).map(|(t, _)| limpar(t)).collect();
        let fila: Vec<String> = d.tarefas.iter().filter(|(_, a)| !*a).map(|(t, _)| limpar(t)).collect();
        let mut b = format!("Nas tarefas, {} em aberto.", plural(d.tarefas.len(), "item", "itens"));
        if !andamento.is_empty() {
            b += &format!(" Em andamento: {}.", lista(&andamento));
        }
        if !fila.is_empty() {
            b += &format!(" {}: {}.", if andamento.is_empty() { "São elas" } else { "Na fila" }, lista(&fila));
        }
        blocos.push(b);
    }
    if d.vazio() {
        blocos.push("Nada pendente por aqui. O dia está livre.".into());
    }
    blocos.push("Esse foi o seu briefing. Bom dia, e até amanhã.".into());
    // teto do roteiro inteiro: corta os blocos do meio, nunca a abertura nem o encerramento
    let mut total: usize = blocos.iter().map(|b| b.chars().count()).sum();
    while total > MAX_ROTEIRO && blocos.len() > 2 {
        let i = blocos.len() - 2;
        total -= blocos.remove(i).chars().count();
    }
    blocos
}

// ---------------------------------------------------------------- áudio

/// Lê uma fala WAV (qualquer taxa, canais e formato que o `hound` lê) como mono em `TAXA`.
pub fn ler_wav(bytes: &[u8]) -> anyhow::Result<Vec<f32>> {
    anyhow::ensure!(bytes.len() <= MAX_FALA_BYTES, "fala grande demais");
    let mut r = hound::WavReader::new(std::io::Cursor::new(bytes))?;
    let spec = r.spec();
    let canais = spec.channels.max(1) as usize;
    let amostras: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let escala = (1i64 << (spec.bits_per_sample.clamp(8, 32) - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|v| v as f32 / escala)).collect::<Result<_, _>>()?
        }
    };
    let mono: Vec<f32> = amostras.chunks(canais).map(|q| q.iter().sum::<f32>() / q.len() as f32).collect();
    Ok(reamostrar(&mono, spec.sample_rate, TAXA))
}

/// Reamostragem linear (fala; suficiente para voz sintetizada).
fn reamostrar(x: &[f32], de: u32, para: u32) -> Vec<f32> {
    if de == para || x.is_empty() || de == 0 {
        return x.to_vec();
    }
    let n = (x.len() as f64 * para as f64 / de as f64).round() as usize;
    (0..n)
        .map(|i| {
            let p = i as f64 * de as f64 / para as f64;
            let j = p.floor() as usize;
            let t = (p - j as f64) as f32;
            let a = x[j.min(x.len() - 1)];
            let b = x[(j + 1).min(x.len() - 1)];
            a + (b - a) * t
        })
        .collect()
}

fn amostras(seg: f64) -> usize {
    (seg * TAXA as f64).round() as usize
}

fn somar(dest: &mut Vec<f32>, src: &[f32], inicio: usize) {
    if dest.len() < inicio + src.len() {
        dest.resize(inicio + src.len(), 0.0);
    }
    for (d, s) in dest[inicio..].iter_mut().zip(src) {
        *d += *s;
    }
}

/// Sino suave: fundamental com um parcial inarmônico, ataque curto e queda exponencial.
fn sino(freq: f64, amp: f32, queda_s: f64) -> Vec<f32> {
    let n = amostras(queda_s * 5.0);
    let ataque = amostras(0.006) as f64;
    (0..n)
        .map(|i| {
            let t = i as f64 / TAXA as f64;
            let env = (i as f64 / ataque).min(1.0) * (-t / queda_s).exp();
            let w = std::f64::consts::TAU * freq * t;
            (amp as f64 * env * (w.sin() + 0.35 * (2.76 * w).sin() * (-t / (queda_s * 0.4)).exp())) as f32
        })
        .collect()
}

/// Acorde de fundo (pad): senos com um pouco de segundo harmônico, entrada e saída em cosseno.
fn pad(freqs: &[f64], amp: f32, dur_s: f64, entrada_s: f64, saida_s: f64) -> Vec<f32> {
    let n = amostras(dur_s);
    let (ne, ns) = (amostras(entrada_s).max(1) as f64, amostras(saida_s).max(1) as f64);
    (0..n)
        .map(|i| {
            let t = i as f64 / TAXA as f64;
            let fi = (i as f64 / ne).min(1.0);
            let fo = ((n - i) as f64 / ns).min(1.0);
            let env = (0.5 - 0.5 * (std::f64::consts::PI * fi).cos()) * (0.5 - 0.5 * (std::f64::consts::PI * fo).cos());
            // respiração lenta, para o fundo não soar parado
            let lfo = 1.0 + 0.15 * (std::f64::consts::TAU * 0.11 * t).sin();
            let s: f64 = freqs
                .iter()
                .enumerate()
                .map(|(k, f)| {
                    let w = std::f64::consts::TAU * f * t + k as f64;
                    w.sin() + 0.25 * (2.0 * w).sin()
                })
                .sum();
            (amp as f64 * env * lfo * s) as f32
        })
        .collect()
}

// Ré maior com nona: calmo, sem drama.
const ACORDE: [f64; 4] = [146.83, 220.00, 329.63, 369.99];
const ACORDE_FUNDO: [f64; 2] = [146.83, 220.00];

/// Vinheta de abertura: o acorde sobe e três sinos sobem em arpejo.
fn abertura() -> Vec<f32> {
    let mut v = pad(&ACORDE, 0.045, 3.6, 0.9, 1.6);
    for (k, f) in [587.33, 739.99, 880.00, 1174.66].iter().enumerate() {
        somar(&mut v, &sino(*f, 0.10, 0.55), amostras(0.25 + 0.28 * k as f64));
    }
    v
}

/// Transição entre seções: dois sinos curtos e baixos.
fn transicao() -> Vec<f32> {
    let mut v = sino(880.00, 0.055, 0.3);
    somar(&mut v, &sino(1174.66, 0.045, 0.3), amostras(0.11));
    v
}

/// Vinheta de encerramento: o arpejo desce e o acorde some.
fn encerramento() -> Vec<f32> {
    let mut v = pad(&ACORDE, 0.040, 4.0, 0.4, 2.6);
    for (k, f) in [1174.66, 880.00, 739.99, 587.33].iter().enumerate() {
        somar(&mut v, &sino(*f, 0.09, 0.6), amostras(0.15 + 0.3 * k as f64));
    }
    v
}

/// Monta o episódio: vinheta, falas com transição entre elas, fundo baixo sob a voz e encerramento.
/// Devolve o WAV final (mono, `TAXA`, 16 bits).
pub fn montar(falas: &[Vec<f32>]) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(!falas.is_empty(), "nenhuma fala para montar");
    let mut out = abertura();
    let inicio_voz = amostras(2.4);
    let mut cursor = inicio_voz;
    for (i, fala) in falas.iter().enumerate() {
        if i > 0 {
            somar(&mut out, &transicao(), cursor);
            cursor += amostras(0.55);
        }
        // cada fala no mesmo volume (as vozes do sistema variam muito)
        let pico = fala.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let ganho = if pico > 1e-4 { (0.8 / pico).min(4.0) } else { 1.0 };
        let fala: Vec<f32> = fala.iter().map(|s| s * ganho).collect();
        somar(&mut out, &fala, cursor);
        cursor += fala.len() + amostras(0.35);
    }
    let fim_voz = cursor;
    somar(&mut out, &encerramento(), cursor);
    // fundo baixo do começo da voz até o encerramento
    let dur_fundo = (fim_voz + amostras(1.0)).saturating_sub(inicio_voz.saturating_sub(amostras(0.6))) as f64 / TAXA as f64;
    somar(&mut out, &pad(&ACORDE_FUNDO, 0.012, dur_fundo, 1.5, 1.5), inicio_voz.saturating_sub(amostras(0.6)));
    let pico = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let ganho = if pico > 0.98 { 0.98 / pico } else { 1.0 };
    let spec = hound::WavSpec { channels: 1, sample_rate: TAXA, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut cur = std::io::Cursor::new(Vec::with_capacity(out.len() * 2 + 44));
    {
        let mut w = hound::WavWriter::new(&mut cur, spec)?;
        for s in &out {
            w.write_sample(((s * ganho).clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
        }
        w.finalize()?;
    }
    Ok(cur.into_inner())
}

/// Duração para ler: "40 s", "1 min", "3 min".
pub fn minutos(segundos: f64) -> String {
    if segundos < 60.0 {
        format!("{} s", segundos.round().max(1.0))
    } else {
        format!("{} min", (segundos / 60.0).round().max(1.0))
    }
}

/// Duração de um WAV, em segundos.
pub fn duracao(bytes: &[u8]) -> Option<f64> {
    let r = hound::WavReader::new(std::io::Cursor::new(bytes)).ok()?;
    let spec = r.spec();
    Some(r.duration() as f64 / spec.sample_rate.max(1) as f64)
}

fn duracao_arquivo(p: &Path) -> Option<f64> {
    let r = hound::WavReader::open(p).ok()?;
    let spec = r.spec();
    Some(r.duration() as f64 / spec.sample_rate.max(1) as f64)
}

// ---------------------------------------------------------------- narrador

/// Quem lê o roteiro: uma fala WAV por bloco, na mesma ordem. Bloqueia.
pub trait Narrador: Send + Sync {
    fn narrar(&self, blocos: &[String]) -> Result<Vec<Vec<u8>>, String>;
}

/// Voz instalada no Windows (`System.Speech`), sem rede. Escolhe a voz pedida; sem ela, uma voz
/// masculina em português do Brasil; sem ela, qualquer voz pt-BR; sem nenhuma, a voz padrão.
#[cfg(windows)]
pub struct NarradorLocal {
    pub voz: String,
}

#[cfg(windows)]
impl Narrador for NarradorLocal {
    fn narrar(&self, blocos: &[String]) -> Result<Vec<Vec<u8>>, String> {
        use crate::util::{env_limpo, rodar, which};
        let dir = tempfile::tempdir().map_err(|_| "pasta temporária indisponível".to_string())?;
        let exe = which("powershell").ok_or("PowerShell indisponível")?;
        let mut env = env_limpo();
        env.insert("ORION_BRIEFING_BLOCOS".into(), serde_json::to_string(blocos).unwrap_or_default());
        env.insert("ORION_BRIEFING_PASTA".into(), dir.path().to_string_lossy().into_owned());
        env.insert("ORION_BRIEFING_VOZ".into(), self.voz.trim().to_string());
        let script = "Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; try { \
            $blocos=$env:ORION_BRIEFING_BLOCOS | ConvertFrom-Json; \
            $vozes=$s.GetInstalledVoices() | Where-Object { $_.Enabled } | ForEach-Object { $_.VoiceInfo }; $v=$null; \
            if ($env:ORION_BRIEFING_VOZ) { $v=$vozes | Where-Object { $_.Name -eq $env:ORION_BRIEFING_VOZ } | Select-Object -First 1 }; \
            if (-not $v) { $v=$vozes | Where-Object { $_.Culture.Name -eq 'pt-BR' -and $_.Gender -eq 'Male' } | Select-Object -First 1 }; \
            if (-not $v) { $v=$vozes | Where-Object { $_.Culture.Name -eq 'pt-BR' } | Select-Object -First 1 }; \
            if ($v) { $s.SelectVoice($v.Name) }; \
            $fmt=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(24000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono); \
            $i=0; foreach ($b in $blocos) { $s.SetOutputToWaveFile((Join-Path $env:ORION_BRIEFING_PASTA ('fala-' + $i + '.wav')), $fmt); $s.Speak([string]$b); $i++ }; \
            $s.SetOutputToNull() } finally { $s.Dispose() }";
        let limite = std::time::Duration::from_secs(30 + 20 * blocos.len() as u64);
        let out = rodar(&[exe.to_string_lossy().into_owned(), "-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.into()], None, limite, Some(env))
            .map_err(|_| "a voz instalada no Windows não respondeu".to_string())?;
        if out.codigo != Some(0) {
            return Err("nenhuma voz instalada disponível no Windows".into());
        }
        (0..blocos.len()).map(|i| std::fs::read(dir.path().join(format!("fala-{i}.wav"))).map_err(|_| "a síntese não gerou áudio".to_string())).collect()
    }
}

/// Voz do sistema fora do Windows, sem rede: `say` no macOS e `espeak-ng` (ou `espeak`) no Linux.
#[cfg(not(windows))]
pub struct NarradorLocal {
    pub voz: String,
}

#[cfg(not(windows))]
impl Narrador for NarradorLocal {
    fn narrar(&self, blocos: &[String]) -> Result<Vec<Vec<u8>>, String> {
        use crate::util::{rodar, which};
        let dir = tempfile::tempdir().map_err(|_| "pasta temporária indisponível".to_string())?;
        let mut falas = vec![];
        for (i, b) in blocos.iter().enumerate() {
            let arq = dir.path().join(format!("fala-{i}.wav")).to_string_lossy().into_owned();
            let argv: Vec<String> = if cfg!(target_os = "macos") {
                let exe = which("say").ok_or("a voz do sistema (say) não está disponível")?;
                let mut a = vec![exe.to_string_lossy().into_owned(), "-o".into(), arq.clone(), "--data-format=LEI16@24000".into()];
                if !self.voz.trim().is_empty() {
                    a.extend(["-v".into(), self.voz.trim().into()]);
                }
                a.push(b.clone());
                a
            } else {
                let exe = which("espeak-ng").or_else(|| which("espeak")).ok_or("nenhuma voz local instalada (espeak-ng)")?;
                let voz = if self.voz.trim().is_empty() { "pt-br" } else { self.voz.trim() };
                vec![exe.to_string_lossy().into_owned(), "-v".into(), voz.into(), "-s".into(), "165".into(), "-w".into(), arq.clone(), b.clone()]
            };
            let out = rodar(&argv, None, std::time::Duration::from_secs(60), None).map_err(|_| "a voz do sistema não respondeu".to_string())?;
            if out.codigo != Some(0) {
                return Err("a voz do sistema falhou".into());
            }
            falas.push(std::fs::read(&arq).map_err(|_| "a síntese não gerou áudio".to_string())?);
        }
        Ok(falas)
    }
}

// ---------------------------------------------------------------- serviço

/// Um briefing em áudio já gerado.
#[derive(Debug, Clone, PartialEq)]
pub struct Gerado {
    pub arquivo: PathBuf,
    /// `AAAA-MM-DD`.
    pub data: String,
    pub segundos: f64,
}

impl Gerado {
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({"arquivo": self.arquivo.display().to_string(), "data": self.data, "segundos": self.segundos.round()})
    }
}

/// Gera, guarda e acha o briefing em áudio. Usado pelos trabalhos (depois do briefing da manhã) e pelas
/// rotas (gerar agora, ouvir).
pub struct BriefingAudio {
    ops: Arc<Operations>,
    dir: PathBuf,
    nome: String,
    narrador: Arc<dyn Narrador>,
    agenda: Mutex<Option<Arc<Agenda>>>,
    clima: Option<Arc<Clima>>,
    modos: Option<Arc<Modos>>,
    em_curso: AtomicBool,
    /// Quem toca (a rota de ouvir) marca aqui; "Parar" pede a parada pelo outro.
    pub tocando: AtomicBool,
    pub parar: AtomicBool,
}

/// Solta a marca de "gerando" mesmo se a geração falhar no meio.
struct Vez<'a>(&'a AtomicBool);
impl Drop for Vez<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl BriefingAudio {
    pub fn new(ops: Arc<Operations>, data_dir: &Path, nome: &str, narrador: Arc<dyn Narrador>) -> Self {
        Self { ops, dir: data_dir.join(PASTA), nome: nome.to_string(), narrador, agenda: Mutex::new(None), clima: None, modos: None, em_curso: AtomicBool::new(false), tocando: AtomicBool::new(false), parar: AtomicBool::new(false) }
    }
    pub fn com_clima(mut self, c: Option<Arc<Clima>>) -> Self {
        self.clima = c;
        self
    }
    pub fn com_modos(mut self, m: Arc<Modos>) -> Self {
        self.modos = Some(m);
        self
    }
    /// A agenda sobe depois (precisa do MCP); troca a qualquer hora.
    pub fn definir_agenda(&self, a: Option<Arc<Agenda>>) {
        *self.agenda.lock() = a;
    }

    pub fn pasta(&self) -> &Path {
        &self.dir
    }

    pub fn gerando(&self) -> bool {
        self.em_curso.load(Ordering::Acquire)
    }

    fn arquivo_do_dia(&self, data: &str) -> PathBuf {
        self.dir.join(format!("briefing-{data}.wav"))
    }

    /// Gera o briefing de hoje em áudio e grava na pasta (substitui o de hoje, se já houver). Bloqueia:
    /// narrar leva de segundos a um minuto.
    pub fn gerar(&self, agora: f64) -> anyhow::Result<Gerado> {
        anyhow::ensure!(self.em_curso.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok(), "o briefing em áudio já está sendo gerado");
        let _vez = Vez(&self.em_curso);
        // pânico: nada de rede (agenda e clima ficam de fora), como no briefing em texto
        let panico = self.modos.as_ref().is_some_and(|m| m.panico());
        let agenda = if panico { None } else { self.agenda.lock().clone() };
        let clima = if panico { None } else { self.clima.clone() };
        let dados = coletar(&self.ops, agora, agenda.as_deref(), clima.as_deref());
        let blocos = roteiro(&dados, &self.nome);
        let falas = self.narrador.narrar(&blocos).map_err(|e| anyhow::anyhow!(e))?;
        anyhow::ensure!(falas.len() == blocos.len(), "a voz devolveu {} falas para {} blocos", falas.len(), blocos.len());
        let falas: Vec<Vec<f32>> = falas.iter().map(|f| ler_wav(f)).collect::<anyhow::Result<_>>()?;
        let wav = montar(&falas)?;
        let data = local(agora).format("%Y-%m-%d").to_string();
        std::fs::create_dir_all(&self.dir)?;
        let destino = self.arquivo_do_dia(&data);
        let tmp = self.dir.join(format!(".briefing-{data}.wav.tmp"));
        std::fs::write(&tmp, &wav)?;
        std::fs::rename(&tmp, &destino)?;
        let _ = std::fs::write(destino.with_extension("txt"), blocos.join("\n\n"));
        self.limpar_antigos();
        Ok(Gerado { arquivo: destino, data, segundos: duracao(&wav).unwrap_or(0.0) })
    }

    /// Só os últimos `MANTER_DIAS` dias ficam (o áudio e o roteiro de cada um).
    fn limpar_antigos(&self) {
        let mut datas: Vec<String> = self.listar().into_iter().map(|(d, _)| d).collect();
        datas.sort();
        let sobra = datas.len().saturating_sub(MANTER_DIAS);
        for d in &datas[..sobra] {
            let wav = self.arquivo_do_dia(d);
            let _ = std::fs::remove_file(wav.with_extension("txt"));
            let _ = std::fs::remove_file(wav);
        }
    }

    /// `(data, caminho)` dos briefings em áudio guardados.
    fn listar(&self) -> Vec<(String, PathBuf)> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return vec![] };
        rd.flatten()
            .filter_map(|e| {
                let nome = e.file_name().to_string_lossy().into_owned();
                let data = nome.strip_prefix("briefing-")?.strip_suffix(".wav")?.to_string();
                (data.len() == 10 && chrono::NaiveDate::parse_from_str(&data, "%Y-%m-%d").is_ok()).then(|| (data, e.path()))
            })
            .collect()
    }

    /// O mais recente guardado.
    pub fn ultimo(&self) -> Option<Gerado> {
        let (data, arquivo) = self.listar().into_iter().max_by(|a, b| a.0.cmp(&b.0))?;
        let segundos = duracao_arquivo(&arquivo)?;
        Some(Gerado { arquivo, data, segundos })
    }

    /// O de hoje, se já foi gerado.
    pub fn de_hoje(&self, agora: f64) -> Option<Gerado> {
        let data = local(agora).format("%Y-%m-%d").to_string();
        self.ultimo().filter(|g| g.data == data)
    }

    /// Roteiro guardado ao lado do áudio.
    pub fn roteiro_de(&self, g: &Gerado) -> String {
        std::fs::read_to_string(g.arquivo.with_extension("txt")).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_de_teste(seg: f64, taxa: u32, canais: u16) -> Vec<u8> {
        let spec = hound::WavSpec { channels: canais, sample_rate: taxa, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut cur = std::io::Cursor::new(vec![]);
        {
            let mut w = hound::WavWriter::new(&mut cur, spec).unwrap();
            for i in 0..(seg * taxa as f64) as usize {
                let v = ((i as f64 * 440.0 * std::f64::consts::TAU / taxa as f64).sin() * 8000.0) as i16;
                for _ in 0..canais {
                    w.write_sample(v).unwrap();
                }
            }
            w.finalize().unwrap();
        }
        cur.into_inner()
    }

    #[test]
    fn hora_e_data_faladas() {
        let base = chrono::Local::now().date_naive();
        let ts = |h, m| chrono::TimeZone::from_local_datetime(&chrono::Local, &base.and_hms_opt(h, m, 0).unwrap()).earliest().unwrap().timestamp() as f64;
        assert_eq!(hora_falada(ts(14, 0)), "às 14 horas");
        assert_eq!(hora_falada(ts(9, 5)), "às 9 e 5");
        assert_eq!(hora_falada(ts(12, 0)), "ao meio-dia");
        assert_eq!(hora_falada(ts(1, 30)), "à 1 e 30");
        assert!(data_falada(ts(10, 0)).contains(" de "));
    }

    #[test]
    fn roteiro_tem_abertura_secoes_e_encerramento() {
        let d = DadosBriefing {
            agora: crate::util::agora(),
            clima: "🌤️ Tempo em Marília, São Paulo\n• Agora 24 °C, céu limpo\n• Chance de chuva: 10%".into(),
            agenda: None,
            atrasados: vec![],
            lembretes: vec![(crate::util::agora(), "**Dentista** 🦷".into())],
            agendados: vec![],
            tarefas: vec![("Revisar PR".into(), true), ("Mercado".into(), false)],
        };
        let r = roteiro(&d, "Antônio");
        assert!(r[0].starts_with("Bom dia, Antônio. Aqui é o Orion"));
        assert!(r[1].contains("Marília") && r[1].contains("24 graus") && r[1].contains("10 por cento"));
        assert!(r.iter().any(|b| b.contains("Dentista") && !b.contains('*') && !b.contains('🦷')));
        assert!(r.iter().any(|b| b.contains("Em andamento: Revisar PR") && b.contains("Na fila: Mercado")));
        assert!(r.last().unwrap().starts_with("Esse foi o seu briefing"));
        let vazio = roteiro(&DadosBriefing { agora: crate::util::agora(), ..Default::default() }, "");
        assert!(vazio[0].starts_with("Bom dia. Aqui"));
        assert!(vazio.iter().any(|b| b.contains("Nada pendente")));
    }

    #[test]
    fn lista_corta_no_teto() {
        let itens: Vec<String> = (1..=8).map(|i| i.to_string()).collect();
        assert_eq!(lista(&itens), "1, 2, 3, 4, 5 e mais 3");
        assert_eq!(lista(&itens[..2]), "1 e 2");
    }

    #[test]
    fn monta_episodio_com_vinheta_e_falas() {
        let falas = vec![ler_wav(&wav_de_teste(1.0, 22_050, 1)).unwrap(), ler_wav(&wav_de_teste(2.0, 16_000, 2)).unwrap()];
        assert!((falas[1].len() as f64 / TAXA as f64 - 2.0).abs() < 0.01);
        let wav = montar(&falas).unwrap();
        let seg = duracao(&wav).unwrap();
        // 2,4 s até a voz + 1 s + transição + 2 s + encerramento
        assert!(seg > 8.0 && seg < 12.0, "duração {seg}");
    }

    struct Fake;
    impl Narrador for Fake {
        fn narrar(&self, blocos: &[String]) -> Result<Vec<Vec<u8>>, String> {
            Ok(blocos.iter().map(|_| wav_de_teste(0.3, 24_000, 1)).collect())
        }
    }

    #[test]
    fn gera_guarda_e_acha_o_de_hoje() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Arc::new(orion_store::Store::open(&tmp.path().join("orion.db")).unwrap());
        let ops = Arc::new(Operations::new(store));
        let b = BriefingAudio::new(ops, tmp.path(), "Antônio", Arc::new(Fake));
        let agora = crate::util::agora();
        let g = b.gerar(agora).unwrap();
        assert!(g.arquivo.exists() && g.segundos > 5.0);
        assert_eq!(b.de_hoje(agora), Some(g.clone()));
        assert!(b.roteiro_de(&g).contains("Aqui é o Orion"));
        assert!(!b.gerando());
        // velhos saem: só sete dias ficam
        for d in 1..=9 {
            std::fs::write(b.pasta().join(format!("briefing-2020-01-0{d}.wav")), b"x").unwrap();
        }
        b.gerar(agora).unwrap();
        assert_eq!(b.listar().len(), MANTER_DIAS);
        assert!(b.de_hoje(agora).is_some());
    }

    /// Com a voz do sistema de verdade: `ORION_BRIEFING_AUDIO_SAIDA=<pasta> cargo test -p orion-core
    /// briefing_audio::tests::narra_com_a_voz_do_sistema -- --ignored` deixa o episódio na pasta.
    #[test]
    #[ignore]
    fn narra_com_a_voz_do_sistema() {
        let pasta = std::env::var("ORION_BRIEFING_AUDIO_SAIDA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir().join("orion-briefing-audio"));
        let store = Arc::new(orion_store::Store::open(&pasta.join("orion.db")).unwrap());
        let ops = Arc::new(Operations::new(store));
        let agora = crate::util::agora();
        ops.add_reminder("Ligar para o dentista", &orion_store::ops::When::Epoch(agora + 3600.0), "", 0).ok();
        let b = BriefingAudio::new(ops, &pasta, "Antônio", Arc::new(NarradorLocal { voz: String::new() }))
            .com_clima(Some(Arc::new(|| Some(crate::briefing::texto_clima("Marília, São Paulo", Some(24.0), Some(1), Some(30.0), Some(18.0), Some(10.0)))) as Arc<Clima>));
        let g = b.gerar(agora).unwrap();
        println!("{} ({:.1} s)\n{}", g.arquivo.display(), g.segundos, b.roteiro_de(&g));
    }
}
