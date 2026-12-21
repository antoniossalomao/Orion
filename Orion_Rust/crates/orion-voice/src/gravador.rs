//! Gravação de reunião (F20.06): microfone e som do computador num WAV mono de 16 kHz.
//!
//! Só começa por clique seu na janela (REGRAS.md: captura contínua exige aprovação). O microfone padrão e o
//! som que sai do computador (loopback do WASAPI, no Windows) são misturados numa trilha só, no formato que
//! o Whisper local lê. O arquivo fica numa pasta fixa que quem chama escolhe; nada sai do computador aqui.
//! Os fluxos de áudio vivem numa thread própria, do começo ao fim, porque o `cpal::Stream` não pode trocar
//! de thread; `parar` fecha os dois fluxos e fecha o WAV.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Gravação terminada.
#[derive(Debug, Clone, PartialEq)]
pub struct Gravado {
    pub arquivo: PathBuf,
    pub segundos: f64,
    /// O som do computador entrou (a voz dos outros na reunião); sem ele, só o microfone.
    pub com_sistema: bool,
}

/// Gravação em andamento.
pub struct Gravador {
    parar: Arc<AtomicBool>,
    amostras: Arc<AtomicU64>,
    com_sistema: bool,
    inicio: Instant,
    thread: Option<std::thread::JoinHandle<anyhow::Result<Gravado>>>,
}

impl Gravador {
    /// Começa a gravar em `destino` (WAV). Para sozinho em `maximo`.
    pub fn iniciar(destino: &Path, maximo: Duration) -> anyhow::Result<Self> {
        imp::iniciar(destino, maximo)
    }

    /// Segundos já gravados.
    pub fn segundos(&self) -> f64 {
        self.amostras.load(Ordering::Relaxed) as f64 / crate::RATE as f64
    }

    /// O som do computador está entrando junto com o microfone.
    pub fn com_sistema(&self) -> bool {
        self.com_sistema
    }

    /// Desde quando grava.
    pub fn inicio(&self) -> Instant {
        self.inicio
    }

    /// A gravação terminou sozinha (tempo máximo ou dispositivo removido).
    pub fn terminou(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }

    /// Para, fecha o arquivo e devolve o que foi gravado.
    pub fn parar(mut self) -> anyhow::Result<Gravado> {
        self.parar.store(true, Ordering::SeqCst);
        match self.thread.take() {
            Some(t) => t.join().map_err(|_| anyhow::anyhow!("a gravação travou"))?,
            None => anyhow::bail!("a gravação já tinha terminado"),
        }
    }
}

impl Drop for Gravador {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Mistura o microfone (`a`) com o som do computador (`b`), amostra a amostra, sem estourar.
pub fn misturar(a: &[i16], b: &[i16]) -> Vec<i16> {
    let n = a.len().max(b.len());
    (0..n).map(|i| (*a.get(i).unwrap_or(&0) as i32 + *b.get(i).unwrap_or(&0) as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16).collect()
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::Resampler;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::collections::VecDeque;
    use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

    /// ~20 s de áudio por fila: a escrita no disco nunca segura o callback.
    const FILA: usize = 400;
    /// Som do computador além disto, sem microfone para acompanhar, é descartado (evita deriva).
    const MAX_SOBRA: usize = 2 * crate::RATE as usize;

    fn abrir(device: &cpal::Device, supported: cpal::SupportedStreamConfig, tx: SyncSender<Vec<i16>>) -> anyhow::Result<cpal::Stream> {
        let config: cpal::StreamConfig = supported.clone().into();
        let canais = config.channels.max(1) as usize;
        let mut resample = Resampler::new(config.sample_rate)?;
        let mut lote: Vec<i16> = Vec::with_capacity(1024);
        let mut empurrar = move |amostra: f32| {
            if let Some(v) = resample.push(amostra) {
                lote.push(v);
                if lote.len() >= 800 {
                    let cheio = std::mem::replace(&mut lote, Vec::with_capacity(1024));
                    let _ = tx.try_send(cheio);
                }
            }
        };
        let erro = |_: cpal::Error| {};
        let s = match supported.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                config,
                move |d: &[f32], _| {
                    for c in d.chunks_exact(canais) {
                        empurrar(c.iter().sum::<f32>() / canais as f32);
                    }
                },
                erro,
                None,
            )?,
            cpal::SampleFormat::I16 => device.build_input_stream(
                config,
                move |d: &[i16], _| {
                    for c in d.chunks_exact(canais) {
                        empurrar(c.iter().map(|v| *v as f32 / 32768.0).sum::<f32>() / canais as f32);
                    }
                },
                erro,
                None,
            )?,
            cpal::SampleFormat::U16 => device.build_input_stream(
                config,
                move |d: &[u16], _| {
                    for c in d.chunks_exact(canais) {
                        empurrar(c.iter().map(|v| (*v as f32 - 32768.0) / 32768.0).sum::<f32>() / canais as f32);
                    }
                },
                erro,
                None,
            )?,
            _ => anyhow::bail!("formato de áudio não suportado"),
        };
        s.play()?;
        Ok(s)
    }

    fn drenar(rx: &Receiver<Vec<i16>>, buf: &mut VecDeque<i16>) {
        while let Ok(v) = rx.try_recv() {
            buf.extend(v);
        }
    }

    pub fn iniciar(destino: &Path, maximo: Duration) -> anyhow::Result<Gravador> {
        if let Some(pasta) = destino.parent() {
            std::fs::create_dir_all(pasta)?;
        }
        let parar = Arc::new(AtomicBool::new(false));
        let amostras = Arc::new(AtomicU64::new(0));
        let (pronto_tx, pronto_rx) = sync_channel::<anyhow::Result<bool>>(1);
        let (p2, a2, arquivo) = (parar.clone(), amostras.clone(), destino.to_path_buf());
        let thread = std::thread::Builder::new().name("orion-reuniao".into()).spawn(move || -> anyhow::Result<Gravado> {
            let host = cpal::default_host();
            let (mic_tx, mic_rx) = sync_channel(FILA);
            let (sis_tx, sis_rx) = sync_channel(FILA);
            let mic = host.default_input_device().and_then(|d| {
                let c = d.default_input_config().ok()?;
                abrir(&d, c, mic_tx).ok()
            });
            // som do computador: no WASAPI, um fluxo de entrada no dispositivo de saída é o loopback
            let sistema = host.default_output_device().and_then(|d| {
                let c = d.default_output_config().ok()?;
                abrir(&d, c, sis_tx).ok()
            });
            if mic.is_none() && sistema.is_none() {
                let _ = pronto_tx.send(Err(anyhow::anyhow!("nenhum microfone nem saída de som disponível")));
                anyhow::bail!("sem áudio");
            }
            let com_sistema = sistema.is_some();
            let tem_mic = mic.is_some();
            let spec = hound::WavSpec { channels: 1, sample_rate: crate::RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
            let mut wav = match hound::WavWriter::create(&arquivo, spec) {
                Ok(w) => w,
                Err(e) => {
                    let _ = pronto_tx.send(Err(anyhow::anyhow!("não consegui criar o arquivo da gravação: {e}")));
                    anyhow::bail!("sem arquivo");
                }
            };
            let _ = pronto_tx.send(Ok(com_sistema));
            let inicio = Instant::now();
            let (mut bm, mut bs) = (VecDeque::new(), VecDeque::new());
            let mut escritas: u64 = 0;
            loop {
                std::thread::sleep(Duration::from_millis(100));
                drenar(&mic_rx, &mut bm);
                drenar(&sis_rx, &mut bs);
                // o microfone dita o ritmo; sem ele, o som do computador
                let n = if tem_mic { bm.len() } else { bs.len() };
                let a: Vec<i16> = bm.drain(..n.min(bm.len())).collect();
                let b: Vec<i16> = bs.drain(..n.min(bs.len())).collect();
                if bs.len() > MAX_SOBRA {
                    let sobra = bs.len() - MAX_SOBRA;
                    bs.drain(..sobra);
                }
                for v in misturar(&a, &b) {
                    wav.write_sample(v)?;
                    escritas += 1;
                }
                a2.store(escritas, Ordering::Relaxed);
                if p2.load(Ordering::SeqCst) || inicio.elapsed() >= maximo {
                    break;
                }
            }
            drop(mic);
            drop(sistema);
            wav.finalize()?;
            Ok(Gravado { arquivo, segundos: escritas as f64 / crate::RATE as f64, com_sistema })
        })?;
        let com_sistema = match pronto_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                let _ = thread.join();
                return Err(e);
            }
            Err(_) => {
                parar.store(true, Ordering::SeqCst);
                anyhow::bail!("o áudio não respondeu a tempo");
            }
        };
        Ok(Gravador { parar, amostras, com_sistema, inicio: Instant::now(), thread: Some(thread) })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn iniciar(_destino: &Path, _maximo: Duration) -> anyhow::Result<Gravador> {
        anyhow::bail!("gravar reunião, por enquanto, só no Windows")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistura_soma_sem_estourar_e_completa_o_mais_curto() {
        assert_eq!(misturar(&[100, -200, 30000], &[50, -50]), vec![150, -250, 30000]);
        assert_eq!(misturar(&[30000], &[30000]), vec![i16::MAX]);
        assert_eq!(misturar(&[-30000], &[-30000]), vec![i16::MIN]);
        assert!(misturar(&[], &[]).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn fora_do_windows_avisa() {
        let d = std::env::temp_dir().join("orion-teste-gravacao.wav");
        assert!(Gravador::iniciar(&d, Duration::from_secs(1)).is_err());
    }
}
