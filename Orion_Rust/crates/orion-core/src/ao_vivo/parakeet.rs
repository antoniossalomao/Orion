//! Parakeet TDT 0.6B v3 (NVIDIA, CC-BY-4.0) no computador, pelo ONNX Runtime que o Orion já usa (F28 voz).
//! Opção das Configurações ao lado do Whisper; o padrão continua sendo o Whisper.
//!
//! Formato esperado: a exportação `nemo-conformer-tdt` usada pelo onnx-asr (a mesma que o opensky e o
//! Freefall baixam, repositório `istupakov/parakeet-tdt-0.6b-v3-onnx`), numa pasta com:
//! `encoder-model.int8.onnx` (ou `encoder-model.onnx`), `decoder_joint-model.int8.onnx` (ou sem `.int8`),
//! `vocab.txt` e, se houver, `config.json`. O Orion não baixa nada: a pasta é escolhida nas Configurações.
//!
//! O caminho, reescrito em Rust a partir do formato do NeMo:
//! 1. características: pré-ênfase 0,97, STFT (janela Hann de 400, passo 160, FFT de 512, centrada com zeros),
//!    potência, 128 filtros mel (escala e normalização Slaney, 0–8 kHz), `ln(x + 2^-24)` e normalização por
//!    filtro (média e desvio dos quadros válidos);
//! 2. encoder: `audio_signal` [1, 128, T] e `length` → `outputs` [1, D, T/8] e `encoded_lengths`;
//! 3. decodificação TDT gulosa: a cada quadro, o `decoder_joint` dá os logits dos tokens (o último é o branco)
//!    e os das durações (0..4 quadros); token não branco entra no texto e avança o estado da rede de predição;
//!    a duração diz quantos quadros pular (zero com branco vira um).
//!
//! Áudio e texto ficam na memória deste processo (REGRAS.md: áudio só existe no quadro atual).

use super::stt::Reconhecedor;
use std::path::{Path, PathBuf};

pub const TAXA: usize = 16_000;
const N_FFT: usize = 512;
const JANELA: usize = 400;
const PASSO: usize = 160;
const PRE_ENFASE: f32 = 0.97;
/// `2^-24`, a guarda do log do NeMo.
const GUARDA_LOG: f32 = 5.960_464_5e-8;
const DESVIO_MIN: f32 = 1e-5;
const MELS_PADRAO: usize = 128;
/// Tokens seguidos no mesmo quadro, no máximo (o mesmo teto do onnx-asr).
const MAX_TOKENS_POR_QUADRO: usize = 10;
/// Áudio mais longo que isto é cortado (a frase do modo ao vivo tem no máximo 20 s).
const MAX_AMOSTRAS: usize = TAXA * 30;
/// Menos que um quarto de segundo: nada foi dito.
const MIN_AMOSTRAS: usize = TAXA / 4;

/// Os arquivos do modelo numa pasta.
#[derive(Debug, Clone)]
pub struct Arquivos {
    pub encoder: PathBuf,
    pub decoder: PathBuf,
    pub vocab: PathBuf,
    pub config: Option<PathBuf>,
}

impl Arquivos {
    pub fn achar(dir: &Path) -> Result<Self, String> {
        let um = |nomes: &[&str]| nomes.iter().map(|n| dir.join(n)).find(|p| p.is_file());
        let encoder = um(&["encoder-model.int8.onnx", "encoder-model.onnx"]).ok_or("falta encoder-model.int8.onnx na pasta do Parakeet")?;
        let decoder = um(&["decoder_joint-model.int8.onnx", "decoder_joint-model.onnx"]).ok_or("falta decoder_joint-model.int8.onnx na pasta do Parakeet")?;
        let vocab = um(&["vocab.txt"]).ok_or("falta vocab.txt na pasta do Parakeet")?;
        Ok(Self { encoder, decoder, vocab, config: um(&["config.json"]) })
    }
}

// ── vocabulário ────────────────────────────────────────────────────────────

/// Vocabulário do `vocab.txt` (`<token> <id>` por linha). O branco é `<blk>`; sem ele, o último id.
#[derive(Debug, Clone)]
pub struct Vocab {
    tokens: Vec<String>,
    pub branco: usize,
}

impl Vocab {
    pub fn ler(texto: &str) -> Result<Self, String> {
        let mut pares: Vec<(usize, String)> = vec![];
        for linha in texto.lines() {
            let linha = linha.trim_end_matches(['\r', '\n']);
            if linha.trim().is_empty() {
                continue;
            }
            let (tok, id) = linha.rsplit_once(' ').ok_or("vocab.txt fora do formato <token> <id>")?;
            let id: usize = id.trim().parse().map_err(|_| "vocab.txt com id inválido")?;
            pares.push((id, tok.to_string()));
        }
        if pares.is_empty() || pares.len() > 100_000 {
            return Err("vocab.txt vazio ou grande demais".into());
        }
        let n = pares.iter().map(|p| p.0).max().unwrap_or(0) + 1;
        let mut tokens = vec![String::new(); n];
        for (id, t) in pares {
            tokens[id] = t;
        }
        let branco = tokens.iter().position(|t| t == "<blk>").unwrap_or(n - 1);
        Ok(Self { tokens, branco })
    }

    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Junta os tokens: `▁` vira espaço; tokens especiais (`<unk>`, `<|...|>`) saem.
    pub fn texto(&self, ids: &[usize]) -> String {
        let mut s = String::new();
        for &i in ids {
            let Some(t) = self.tokens.get(i) else { continue };
            if i == self.branco || (t.starts_with('<') && t.ends_with('>')) {
                continue;
            }
            s.push_str(&t.replace('\u{2581}', " "));
        }
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

// ── características ────────────────────────────────────────────────────────

fn hz_para_mel(f: f64) -> f64 {
    // escala Slaney (a do librosa sem `htk`): linear até 1 kHz, logarítmica depois
    let f_sp = 200.0 / 3.0;
    let (min_log_hz, min_log_mel, passo_log) = (1000.0, 1000.0 / f_sp, (6.4f64).ln() / 27.0);
    if f < min_log_hz { f / f_sp } else { min_log_mel + (f / min_log_hz).ln() / passo_log }
}

fn mel_para_hz(m: f64) -> f64 {
    let f_sp = 200.0 / 3.0;
    let (min_log_hz, min_log_mel, passo_log) = (1000.0, 1000.0 / f_sp, (6.4f64).ln() / 27.0);
    if m < min_log_mel { m * f_sp } else { min_log_hz * ((m - min_log_mel) * passo_log).exp() }
}

/// Filtros mel triangulares com normalização Slaney (`librosa.filters.mel(norm="slaney")`), guardados só no
/// trecho não nulo de cada um.
#[derive(Debug, Clone)]
pub struct FiltrosMel {
    /// `(primeiro bin, pesos)` de cada filtro.
    filtros: Vec<(usize, Vec<f32>)>,
}

impl FiltrosMel {
    pub fn novos(n_mels: usize, n_fft: usize, taxa: usize) -> Self {
        let bins = n_fft / 2 + 1;
        let freqs: Vec<f64> = (0..bins).map(|k| k as f64 * taxa as f64 / n_fft as f64).collect();
        let (m0, m1) = (hz_para_mel(0.0), hz_para_mel(taxa as f64 / 2.0));
        let pontos: Vec<f64> = (0..n_mels + 2).map(|i| mel_para_hz(m0 + (m1 - m0) * i as f64 / (n_mels + 1) as f64)).collect();
        let filtros = (0..n_mels)
            .map(|i| {
                let (a, b, c) = (pontos[i], pontos[i + 1], pontos[i + 2]);
                let norma = 2.0 / (c - a);
                let pesos: Vec<f32> = freqs
                    .iter()
                    .map(|&f| {
                        let subida = (f - a) / (b - a);
                        let descida = (c - f) / (c - b);
                        (subida.min(descida).max(0.0) * norma) as f32
                    })
                    .collect();
                let ini = pesos.iter().position(|w| *w > 0.0).unwrap_or(0);
                let fim = pesos.iter().rposition(|w| *w > 0.0).map(|p| p + 1).unwrap_or(ini);
                (ini, pesos[ini..fim].to_vec())
            })
            .collect();
        Self { filtros }
    }

    pub fn len(&self) -> usize {
        self.filtros.len()
    }

    pub fn is_empty(&self) -> bool {
        self.filtros.is_empty()
    }

    fn aplicar(&self, potencia: &[f32], saida: &mut [f32]) {
        for (s, (ini, pesos)) in saida.iter_mut().zip(&self.filtros) {
            *s = pesos.iter().zip(&potencia[*ini..]).map(|(w, p)| w * p).sum();
        }
    }

    /// Pesos completos de um filtro (para os testes).
    #[cfg(test)]
    fn pesos(&self, i: usize, bins: usize) -> Vec<f32> {
        let mut v = vec![0.0; bins];
        let (ini, p) = &self.filtros[i];
        v[*ini..*ini + p.len()].copy_from_slice(p);
        v
    }
}

/// FFT complexa radix-2 no lugar, com a tabela de senos e cossenos pronta.
#[derive(Debug, Clone)]
pub struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    inversao: Vec<usize>,
}

impl Fft {
    pub fn nova(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2);
        let bits = n.trailing_zeros();
        let cos = (0..n / 2).map(|k| (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos() as f32).collect();
        let sin = (0..n / 2).map(|k| (2.0 * std::f64::consts::PI * k as f64 / n as f64).sin() as f32).collect();
        let inversao = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        Self { n, cos, sin, inversao }
    }

    pub fn rodar(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        for i in 0..n {
            let j = self.inversao[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut tam = 2;
        while tam <= n {
            let meio = tam / 2;
            let passo = n / tam;
            for ini in (0..n).step_by(tam) {
                for k in 0..meio {
                    let (wr, wi) = (self.cos[k * passo], -self.sin[k * passo]);
                    let (a, b) = (ini + k, ini + k + meio);
                    let tr = wr * re[b] - wi * im[b];
                    let ti = wr * im[b] + wi * re[b];
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            tam *= 2;
        }
    }
}

/// Pré-processador do NeMo (o `nemo128` do onnx-asr), em Rust.
#[derive(Debug, Clone)]
pub struct Caracteristicas {
    mel: FiltrosMel,
    fft: Fft,
    janela: Vec<f32>,
}

impl Caracteristicas {
    pub fn novas(n_mels: usize) -> Self {
        // Hann simétrica de 400 (`torch.hann_window(400, periodic=False)`), centrada na FFT de 512
        let desloc = (N_FFT - JANELA) / 2;
        let mut janela = vec![0.0f32; N_FFT];
        for n in 0..JANELA {
            janela[desloc + n] = (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / (JANELA - 1) as f64).cos()) as f32;
        }
        Self { mel: FiltrosMel::novos(n_mels, N_FFT, TAXA), fft: Fft::nova(N_FFT), janela }
    }

    pub fn n_mels(&self) -> usize {
        self.mel.len()
    }

    /// `(características [n_mels × quadros], quadros, quadros válidos)`, filtro a filtro (linha = filtro).
    pub fn calcular(&self, amostras: &[f32]) -> (Vec<f32>, usize, usize) {
        let n = amostras.len();
        let meio = N_FFT / 2;
        // pré-ênfase e borda de zeros dos dois lados (STFT centrada, `pad_mode="constant"`)
        let mut x = vec![0.0f32; n + N_FFT];
        for i in 0..n {
            x[meio + i] = if i == 0 { amostras[0] } else { amostras[i] - PRE_ENFASE * amostras[i - 1] };
        }
        let quadros = 1 + n / PASSO;
        let validos = (n / PASSO).max(1).min(quadros);
        let n_mels = self.mel.len();
        let bins = N_FFT / 2 + 1;
        let mut feats = vec![0.0f32; n_mels * quadros];
        let (mut re, mut im) = (vec![0.0f32; N_FFT], vec![0.0f32; N_FFT]);
        let mut potencia = vec![0.0f32; bins];
        let mut coluna = vec![0.0f32; n_mels];
        for q in 0..quadros {
            let ini = q * PASSO;
            for k in 0..N_FFT {
                re[k] = x.get(ini + k).copied().unwrap_or(0.0) * self.janela[k];
                im[k] = 0.0;
            }
            self.fft.rodar(&mut re, &mut im);
            for k in 0..bins {
                potencia[k] = re[k] * re[k] + im[k] * im[k];
            }
            self.mel.aplicar(&potencia, &mut coluna);
            for (m, v) in coluna.iter().enumerate() {
                feats[m * quadros + q] = (v + GUARDA_LOG).ln();
            }
        }
        // normalização por filtro, nos quadros válidos; o que passa deles fica zero
        for m in 0..n_mels {
            let linha = &mut feats[m * quadros..(m + 1) * quadros];
            let media = linha[..validos].iter().sum::<f32>() / validos as f32;
            let var = if validos > 1 { linha[..validos].iter().map(|v| (v - media).powi(2)).sum::<f32>() / (validos - 1) as f32 } else { 0.0 };
            let desvio = var.sqrt() + DESVIO_MIN;
            for (i, v) in linha.iter_mut().enumerate() {
                *v = if i < validos { (*v - media) / desvio } else { 0.0 };
            }
        }
        (feats, quadros, validos)
    }
}

// ── decodificação TDT ──────────────────────────────────────────────────────

/// Um passo da rede conjunta: logits (tokens e depois durações) do quadro `t` dado o último token, com o
/// estado novo guardado à parte até [`Juntor::aceitar`].
pub trait Juntor {
    fn passo(&mut self, t: usize, anterior: usize) -> Result<Vec<f32>, String>;
    /// O token saiu: o estado novo da rede de predição passa a valer.
    fn aceitar(&mut self);
}

fn maior(v: &[f32]) -> usize {
    v.iter().enumerate().fold((0, f32::NEG_INFINITY), |(bi, bv), (i, x)| if *x > bv { (i, *x) } else { (bi, bv) }).0
}

/// Decodificação TDT gulosa (a do onnx-asr, `_AsrWithTransducerDecoding`), sobre `quadros` quadros do encoder.
pub fn decodificar_tdt(quadros: usize, n_vocab: usize, branco: usize, j: &mut dyn Juntor) -> Result<Vec<usize>, String> {
    let mut tokens: Vec<usize> = vec![];
    let mut t = 0usize;
    let mut no_quadro = 0usize;
    while t < quadros {
        let logits = j.passo(t, tokens.last().copied().unwrap_or(branco))?;
        if logits.len() <= n_vocab {
            return Err("saída do decoder_joint sem as durações do TDT".into());
        }
        let token = maior(&logits[..n_vocab]);
        let duracao = maior(&logits[n_vocab..]);
        if token != branco {
            j.aceitar();
            tokens.push(token);
            no_quadro += 1;
        }
        if duracao > 0 {
            t += duracao;
            no_quadro = 0;
        } else if token == branco || no_quadro >= MAX_TOKENS_POR_QUADRO {
            t += 1;
            no_quadro = 0;
        }
    }
    Ok(tokens)
}

// ── modelo ─────────────────────────────────────────────────────────────────

/// O que o `config.json` da exportação diz (opcional).
fn n_mels_do_config(caminho: Option<&Path>) -> usize {
    caminho
        .and_then(|p| std::fs::read(p).ok())
        .filter(|b| b.len() < 65_536)
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["features_size"].as_u64())
        .map(|n| n as usize)
        .filter(|n| (40..=256).contains(n))
        .unwrap_or(MELS_PADRAO)
}

/// Parakeet carregado: encoder, rede conjunta, vocabulário e o pré-processador.
pub struct Parakeet {
    encoder: ort::session::Session,
    decoder: ort::session::Session,
    vocab: Vocab,
    feats: Caracteristicas,
    /// Formas dos dois estados da rede de predição (`[camadas, 1, oculto]`).
    formas: [Vec<usize>; 2],
    /// `targets` e `target_length` em int32 (a exportação do NeMo) ou int64.
    alvo_i32: bool,
}

fn forma_de(s: &ort::session::Session, nome: &str) -> Result<Vec<usize>, String> {
    let i = s.inputs().iter().find(|i| i.name() == nome).ok_or_else(|| format!("decoder_joint sem a entrada {nome}: não é a exportação esperada"))?;
    let forma = i.dtype().tensor_shape().ok_or_else(|| format!("{nome} não é tensor"))?;
    Ok(forma.iter().map(|d| if *d > 0 { *d as usize } else { 1 }).collect())
}

impl Parakeet {
    /// Carrega da pasta, na CPU (4 threads no encoder, 1 na rede conjunta). `gpu` fica para depois: o
    /// DirectML com as formas dinâmicas do conformer ainda não foi medido no Windows, e uma falha só apareceria
    /// na hora de transcrever.
    pub fn carregar(dir: &Path, gpu: bool) -> Result<Self, String> {
        let _ = gpu;
        let a = Arquivos::achar(dir)?;
        let vocab = Vocab::ler(&std::fs::read_to_string(&a.vocab).map_err(|e| format!("vocab.txt: {e}"))?)?;
        if !crate::vision_runtime::runtime_disponivel(&a.encoder) {
            return Err("motor ONNX (onnxruntime) não instalado: instale os recursos de visão ou ponha o onnxruntime na pasta do Parakeet".into());
        }
        let encoder = crate::vision_runtime::sessao_com_threads(&a.encoder, true, 4)?;
        let decoder = crate::vision_runtime::sessao_com_threads(&a.decoder, true, 1)?;
        let tem = |s: &ort::session::Session, nome: &str| s.inputs().iter().any(|i| i.name() == nome) || s.outputs().iter().any(|o| o.name() == nome);
        for n in ["audio_signal", "length", "outputs", "encoded_lengths"] {
            if !tem(&encoder, n) {
                return Err(format!("encoder sem {n}: não é a exportação nemo-conformer-tdt"));
            }
        }
        for n in ["encoder_outputs", "targets", "target_length", "input_states_1", "input_states_2", "outputs", "output_states_1", "output_states_2"] {
            if !tem(&decoder, n) {
                return Err(format!("decoder_joint sem {n}: não é a exportação nemo-conformer-tdt"));
            }
        }
        let alvo_i32 = decoder.inputs().iter().find(|i| i.name() == "targets").and_then(|i| i.dtype().tensor_type()) == Some(ort::value::TensorElementType::Int32);
        let formas = [forma_de(&decoder, "input_states_1")?, forma_de(&decoder, "input_states_2")?];
        Ok(Self { encoder, decoder, vocab, feats: Caracteristicas::novas(n_mels_do_config(a.config.as_deref())), formas, alvo_i32 })
    }

    fn inteiro(&self, forma: Vec<usize>, v: i64) -> Result<ort::value::DynValue, String> {
        let r = if self.alvo_i32 { ort::value::Tensor::from_array((forma, vec![v as i32])).map(|t| t.into_dyn()) } else { ort::value::Tensor::from_array((forma, vec![v])).map(|t| t.into_dyn()) };
        r.map_err(|e| e.to_string())
    }
}

/// A rede conjunta sobre a saída do encoder, com o estado da rede de predição.
struct Conjunta<'a> {
    p: &'a mut Parakeet,
    saida: &'a [f32],
    d: usize,
    t_total: usize,
    estado: [Vec<f32>; 2],
    novo: Option<[Vec<f32>; 2]>,
}

impl Juntor for Conjunta<'_> {
    fn passo(&mut self, t: usize, anterior: usize) -> Result<Vec<f32>, String> {
        // [1, D, T] → o quadro t, como [1, D, 1]
        let quadro: Vec<f32> = (0..self.d).map(|i| self.saida[i * self.t_total + t]).collect();
        let enc = ort::value::Tensor::from_array(([1usize, self.d, 1], quadro)).map_err(|e| e.to_string())?;
        let alvo = self.p.inteiro(vec![1, 1], anterior as i64)?;
        let tam = self.p.inteiro(vec![1], 1)?;
        let s1 = ort::value::Tensor::from_array((self.p.formas[0].clone(), self.estado[0].clone())).map_err(|e| e.to_string())?;
        let s2 = ort::value::Tensor::from_array((self.p.formas[1].clone(), self.estado[1].clone())).map_err(|e| e.to_string())?;
        let out = self
            .p
            .decoder
            .run(ort::inputs!["encoder_outputs" => enc, "targets" => alvo, "target_length" => tam, "input_states_1" => s1, "input_states_2" => s2])
            .map_err(|e| e.to_string())?;
        let ler = |nome: &str| -> Result<Vec<f32>, String> {
            let v = out.get(nome).ok_or_else(|| format!("decoder_joint sem a saída {nome}"))?;
            v.try_extract_tensor::<f32>().map(|(_, d)| d.to_vec()).map_err(|e| e.to_string())
        };
        let logits = ler("outputs")?;
        self.novo = Some([ler("output_states_1")?, ler("output_states_2")?]);
        Ok(logits)
    }

    fn aceitar(&mut self) {
        if let Some(n) = self.novo.take() {
            self.estado = n;
        }
    }
}

impl Reconhecedor for Parakeet {
    fn transcrever(&mut self, pcm: &[u8]) -> Result<String, String> {
        let mut amostras: Vec<f32> = pcm.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect();
        amostras.truncate(MAX_AMOSTRAS);
        if amostras.len() < MIN_AMOSTRAS || amostras.iter().all(|a| *a == 0.0) {
            return Ok(String::new());
        }
        let (feats, quadros, validos) = self.feats.calcular(&amostras);
        drop(amostras);
        let n_mels = self.feats.n_mels();
        let audio = ort::value::Tensor::from_array(([1usize, n_mels, quadros], feats)).map_err(|e| e.to_string())?;
        let tam = ort::value::Tensor::from_array(([1usize], vec![validos as i64])).map_err(|e| e.to_string())?;
        let (saida, d, t_total, t_validos) = {
            let out = self.encoder.run(ort::inputs!["audio_signal" => audio, "length" => tam]).map_err(|e| e.to_string())?;
            let (forma, dados) = out.get("outputs").ok_or("encoder sem a saída outputs")?.try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
            if forma.len() != 3 || forma[0] != 1 {
                return Err("saída do encoder com formato inesperado".into());
            }
            let (d, t) = (forma[1] as usize, forma[2] as usize);
            let validos = out
                .get("encoded_lengths")
                .and_then(|v| v.try_extract_tensor::<i64>().ok().map(|(_, l)| l.first().copied().unwrap_or(t as i64)))
                .map(|l| (l.max(0) as usize).min(t))
                .unwrap_or(t);
            (dados.to_vec(), d, t, validos)
        };
        let n_vocab = self.vocab.len();
        let branco = self.vocab.branco;
        let estado = [vec![0.0f32; self.formas[0].iter().product()], vec![0.0f32; self.formas[1].iter().product()]];
        let mut j = Conjunta { p: self, saida: &saida, d, t_total, estado, novo: None };
        let ids = decodificar_tdt(t_validos, n_vocab, branco, &mut j)?;
        Ok(self.vocab.texto(&ids))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fft_igual_a_dft_ingenua() {
        let n = 64;
        let f = Fft::nova(n);
        let x: Vec<f32> = (0..n).map(|i| ((i * 7919) % 97) as f32 / 97.0 - 0.5).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        f.rodar(&mut re, &mut im);
        for k in 0..n {
            let (mut r, mut i) = (0.0f64, 0.0f64);
            for (t, v) in x.iter().enumerate() {
                let a = -2.0 * std::f64::consts::PI * (k * t) as f64 / n as f64;
                r += f64::from(*v) * a.cos();
                i += f64::from(*v) * a.sin();
            }
            assert!((f64::from(re[k]) - r).abs() < 1e-3 && (f64::from(im[k]) - i).abs() < 1e-3, "bin {k}");
        }
    }

    #[test]
    fn filtros_mel_slaney() {
        let m = FiltrosMel::novos(128, 512, 16_000);
        assert_eq!(m.len(), 128);
        let bins = 257;
        // os filtros largos (agudos) têm área ~1 em Hz: é o que a normalização Slaney faz
        for i in [80, 100, 127] {
            let area: f32 = m.pesos(i, bins).iter().sum::<f32>() * (16_000.0 / 512.0);
            assert!((area - 1.0).abs() < 0.05, "filtro {i}: área {area}");
        }
        // os picos andam para o agudo
        let pico = |i: usize| maior(&m.pesos(i, bins));
        assert!(pico(10) < pico(60) && pico(60) < pico(120));
        assert!((hz_para_mel(mel_para_hz(30.0)) - 30.0).abs() < 1e-9);
        assert!((hz_para_mel(1000.0) - 15.0).abs() < 1e-9);
    }

    #[test]
    fn caracteristicas_normalizadas_por_filtro() {
        let c = Caracteristicas::novas(128);
        let amostras: Vec<f32> = (0..16_000).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16_000.0).sin() * 0.3 + ((i * 31) % 17) as f32 * 1e-3).collect();
        let (f, quadros, validos) = c.calcular(&amostras);
        assert_eq!(quadros, 101);
        assert_eq!(validos, 100);
        assert_eq!(f.len(), 128 * 101);
        for m in [5, 40, 100] {
            let linha = &f[m * quadros..m * quadros + validos];
            let media: f32 = linha.iter().sum::<f32>() / validos as f32;
            assert!(media.abs() < 1e-3, "média ~0 no filtro {m}: {media}");
            assert_eq!(f[m * quadros + quadros - 1], 0.0, "quadro além dos válidos fica zero");
        }
        assert!(f.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn vocab_junta_tokens_e_tira_especiais() {
        let v = Vocab::ler("<unk> 0\n\u{2581}abre 1\n\u{2581}o 2\n\u{2581}bloc 3\no 4\n\u{2581}de 5\n\u{2581}notas 6\n<blk> 7\n").unwrap();
        assert_eq!(v.len(), 8);
        assert_eq!(v.branco, 7);
        assert_eq!(v.texto(&[1, 2, 3, 4, 0, 5, 6]), "abre o bloco de notas");
        assert!(Vocab::ler("").is_err());
        assert!(Vocab::ler("semid\n").is_err());
    }

    /// Rede falsa: em cada quadro dá o token do roteiro (ou branco) e a duração pedida.
    struct Roteiro {
        passos: Vec<(usize, usize)>,
        i: usize,
        aceitos: usize,
        vistos: Vec<(usize, usize)>,
    }

    impl Juntor for Roteiro {
        fn passo(&mut self, t: usize, anterior: usize) -> Result<Vec<f32>, String> {
            self.vistos.push((t, anterior));
            let (tok, dur) = self.passos.get(self.i).copied().unwrap_or((4, 1));
            self.i += 1;
            let mut v = vec![0.0f32; 5 + 5];
            v[tok] = 1.0;
            v[5 + dur] = 1.0;
            Ok(v)
        }
        fn aceitar(&mut self) {
            self.aceitos += 1;
        }
    }

    #[test]
    fn tdt_emite_tokens_e_pula_pelas_duracoes() {
        // vocab de 5 (branco = 4): token 1 sem pular, token 2 pulando 2, branco pulando 0 (vira 1), token 3
        let mut r = Roteiro { passos: vec![(1, 0), (2, 2), (4, 0), (3, 1)], i: 0, aceitos: 0, vistos: vec![] };
        let ids = decodificar_tdt(4, 5, 4, &mut r).unwrap();
        assert_eq!(ids, vec![1, 2, 3]);
        assert_eq!(r.aceitos, 3);
        assert_eq!(r.vistos, vec![(0, 4), (0, 1), (2, 2), (3, 2)], "o anterior é o último token emitido");
    }

    #[test]
    fn tdt_nao_fica_preso_no_mesmo_quadro() {
        let mut r = Roteiro { passos: vec![(1, 0); 50], i: 0, aceitos: 0, vistos: vec![] };
        let ids = decodificar_tdt(2, 5, 4, &mut r).unwrap();
        assert_eq!(ids.len(), 2 * MAX_TOKENS_POR_QUADRO);
    }

    #[test]
    fn tdt_sem_duracoes_e_erro() {
        struct SemDur;
        impl Juntor for SemDur {
            fn passo(&mut self, _: usize, _: usize) -> Result<Vec<f32>, String> {
                Ok(vec![0.0; 5])
            }
            fn aceitar(&mut self) {}
        }
        assert!(decodificar_tdt(3, 5, 4, &mut SemDur).is_err());
    }

    #[test]
    fn pasta_sem_arquivos_e_recusada() {
        let d = tempfile::tempdir().unwrap();
        assert!(Arquivos::achar(d.path()).unwrap_err().contains("encoder"));
        for n in ["encoder-model.int8.onnx", "decoder_joint-model.onnx", "vocab.txt"] {
            std::fs::write(d.path().join(n), b"x").unwrap();
        }
        let a = Arquivos::achar(d.path()).unwrap();
        assert!(a.decoder.ends_with("decoder_joint-model.onnx"));
        assert!(a.config.is_none());
        assert_eq!(n_mels_do_config(None), 128);
    }

    /// Com o modelo de verdade (o CI não baixa pesos): `ORION_TEST_PARAKEET=<pasta>` com o onnxruntime ao
    /// lado e `ORION_TEST_PARAKEET_WAV=<wav 16 kHz mono>`. Mostra o texto e o tempo.
    #[test]
    #[ignore]
    fn parakeet_instalado_transcreve() {
        let (Some(dir), Some(wav)) = (std::env::var_os("ORION_TEST_PARAKEET"), std::env::var_os("ORION_TEST_PARAKEET_WAV")) else { return };
        let mut p = Parakeet::carregar(Path::new(&dir), false).expect("Parakeet carregado");
        let bytes = std::fs::read(wav).unwrap();
        let pcm = &bytes[44..];
        let t0 = std::time::Instant::now();
        let texto = p.transcrever(pcm).unwrap();
        println!("{texto:?} em {} ms", t0.elapsed().as_millis());
    }

    /// Custo do pré-processador em 5 s de áudio (rodar com `--ignored --nocapture`).
    #[test]
    #[ignore]
    fn mede_caracteristicas() {
        let c = Caracteristicas::novas(128);
        let amostras: Vec<f32> = (0..TAXA * 5).map(|i| ((i * 31) % 200) as f32 / 200.0 - 0.5).collect();
        let mut t = vec![];
        for _ in 0..20 {
            let t0 = std::time::Instant::now();
            let _ = c.calcular(&amostras);
            t.push(t0.elapsed().as_micros());
        }
        t.sort_unstable();
        println!("características de 5 s: p50={} µs p95={} µs", t[t.len() / 2], t[t.len() * 95 / 100]);
    }
}
