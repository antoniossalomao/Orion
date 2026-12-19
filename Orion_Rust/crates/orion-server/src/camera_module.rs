//! Módulo de câmera da janela nativa: vídeo com HUD, rosto e gestos com as mãos (REGRAS.md: a
//! câmera só liga por pedido seu; gesto só abre e navega; nunca aprova nem executa).
//!
//! A câmera liga ao abrir o módulo e desliga ao fechar. Um fio lê ~30 quadros por segundo só para
//! o vídeo; gestos, rosto e objetos rodam cada um no seu fio, no ritmo da própria inferência, e o
//! vídeo nunca espera por eles. A janela só pede o último resultado; nada vai a disco nem sai do
//! computador.

use orion_client::net::{CameraSnapshot, DetectedObject};
use orion_core::camera::{CameraStream, FrameSource, GrayFrame};
use orion_core::hand_gestures::{self, GestureEngine, HandModels};
use orion_core::visao_local::Avistamentos;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// ~30 quadros por segundo para o vídeo; a análise pesada não passa por este laço.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// Objetos: o limiar do detector (confiança já multiplicada pela de objeto).
const OBJECT_THRESHOLD: f64 = 0.3;
/// A caixa some se o detector ficar este tempo sem confirmá-la.
const OBJECT_MAX_AGE: Duration = Duration::from_millis(1500);
/// O resultado da mão vale por este tempo; depois disso a mão some do vídeo.
const HAND_MAX_AGE: Duration = Duration::from_millis(300);
const PREVIEW_W: u32 = 320;
const MAX_PENDING: usize = 8;

#[derive(Default)]
struct Shared {
    snapshot: Option<CameraSnapshot>,
    gestures: Vec<String>,
    object_input: Option<Arc<GrayFrame>>,
    objects: Option<(Instant, Vec<DetectedObject>, String, f32)>,
    /// Gestos também rodam em fio próprio: a inferência da mão nunca atrasa o vídeo.
    gesture_input: Option<Arc<GrayFrame>>,
    hand: Option<HandOut>,
    gesture_note: Option<String>,
    /// Último quadro entregue à janela: sem quadro novo, `poll` não copia o vídeo de novo.
    polled_seq: u64,
    object_note: Option<String>,
    /// Rosto roda em fio próprio, como os objetos: a inferência nunca trava a leitura dos quadros.
    face_input: Option<Arc<GrayFrame>>,
    face: Option<(Instant, Option<orion_core::face_neural::Face>)>,
    face_accel: Option<String>,
    face_note: Option<String>,
}

#[derive(Clone, Default)]
struct HandOut {
    at: Option<Instant>,
    accel: Option<String>,
    awake: bool,
    infer_ms: Option<f32>,
    points: Option<Vec<[f32; 2]>>,
}

struct Worker {
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<Shared>>,
    stream: Option<Arc<CameraStream>>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

pub fn is_open() -> bool {
    WORKER.lock().is_some()
}

/// Liga a câmera e o fio de análise. Bloqueante (abre o dispositivo): rode em `spawn_blocking`.
/// Com `sightings` (vigia de objetos ligada), os objetos confirmados no vídeo também entram no
/// "Onde eu deixei?" (F18.04), sem foto: só rótulo, hora e zona.
pub fn open(device: i32, object_model: Option<std::path::PathBuf>, sightings: Option<Arc<Avistamentos>>) -> Result<(), String> {
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Mutex::new(Shared::default()));
    {
        let mut slot = WORKER.lock();
        if slot.is_some() { return Ok(()); }
        // Reserva antes de abrir o driver; fechar nunca espera pela inicialização do dispositivo.
        *slot = Some(Worker { stop: stop.clone(), shared: shared.clone(), stream: None });
    }
    let result = (|| {
        let stream = Arc::new(CameraStream::open_with(device, Duration::from_secs(4), FRAME_INTERVAL, true).map_err(|e| e.to_string())?);
        {
            let mut slot = WORKER.lock();
            match slot.as_mut() {
                Some(worker) if Arc::ptr_eq(&worker.stop, &stop) && !stop.load(Ordering::Relaxed) => {
                    worker.stream = Some(stream.clone());
                }
                _ => {
                    stream.cancel();
                    return Err("leitura encerrada".into());
                }
            }
        }
        let (s, sh) = (stop.clone(), shared.clone());
        std::thread::Builder::new()
            .name("orion-camera-module".into())
            .spawn(move || run(stream, s, sh, object_model, sightings))
            .map_err(|e| format!("não foi possível iniciar o módulo de câmera: {e}"))?;
        tracing::info!(target: "orion.audit", "camera_modulo_aberto");
        Ok(())
    })();
    if result.is_err() {
        let mut slot = WORKER.lock();
        if slot.as_ref().is_some_and(|w| Arc::ptr_eq(&w.stop, &stop)) {
            if let Some(w) = slot.take() {
                w.stop.store(true, Ordering::Relaxed);
                if let Some(stream) = w.stream { stream.cancel(); }
            }
        }
    }
    result
}

/// Desliga: o fio para no próximo quadro e solta a câmera.
pub fn close() {
    if let Some(w) = WORKER.lock().take() {
        w.stop.store(true, Ordering::Relaxed);
        if let Some(stream) = w.stream { stream.cancel(); }
        tracing::info!(target: "orion.audit", "camera_modulo_fechado");
    }
}

/// Último quadro e os gestos acumulados desde a leitura anterior.
pub fn poll(cpu: Option<f32>) -> Option<CameraSnapshot> {
    let guard = WORKER.lock();
    let w = guard.as_ref()?;
    let mut sh = w.shared.lock();
    let seq = sh.snapshot.as_ref()?.seq;
    // mesmo quadro de antes: manda só as camadas (HUD, gestos), sem copiar os pixels do vídeo
    let mut snap = if seq == sh.polled_seq {
        let stored = sh.snapshot.as_mut()?;
        let pixels = std::mem::take(&mut stored.rgba);
        let mut copy = stored.clone();
        stored.rgba = pixels;
        copy.w = 0;
        copy.h = 0;
        copy
    } else {
        sh.snapshot.clone()?
    };
    sh.polled_seq = seq;
    snap.gestures = std::mem::take(&mut sh.gestures);
    snap.cpu = cpu;
    Some(snap)
}

fn load_engine() -> (Option<GestureEngine>, Option<String>) {
    let Some(dir) = hand_gestures::runtime_dir() else { return (None, Some("pasta do motor de gestos indisponível".into())) };
    if !hand_gestures::available(&dir) {
        return (None, Some("Gestos indisponíveis: instale os recursos de visão no instalador".into()));
    }
    match HandModels::load(&dir) {
        Ok(models) => (Some(GestureEngine::new(models)), None),
        Err(e) => {
            tracing::info!("gestos indisponíveis: {e}");
            (None, Some("Gestos indisponíveis: confira a instalação dos recursos de visão".into()))
        }
    }
}

fn run(stream: Arc<CameraStream>, stop: Arc<AtomicBool>, shared: Arc<Mutex<Shared>>, object_model: Option<std::path::PathBuf>, sightings: Option<Arc<Avistamentos>>) {
    let (object_stop, object_shared) = (stop.clone(), shared.clone());
    let objects = std::thread::Builder::new().name("orion-camera-objects".into())
        .spawn(move || object_worker(object_model, object_stop, object_shared, sightings));
    let (face_stop, face_shared) = (stop.clone(), shared.clone());
    let faces = std::thread::Builder::new().name("orion-camera-face".into())
        .spawn(move || face_worker(face_stop, face_shared));
    let (gesture_stop, gesture_shared) = (stop.clone(), shared.clone());
    let gestures = std::thread::Builder::new().name("orion-camera-gestures".into())
        .spawn(move || gesture_worker(gesture_stop, gesture_shared));
    let mut seen = 0u64;
    while !stop.load(Ordering::Relaxed) {
        if let Some(err) = stream.error() {
            let mut sh = shared.lock();
            let snap = sh.snapshot.get_or_insert_with(CameraSnapshot::default);
            snap.note = Some(format!("A câmera parou: {err}"));
            break;
        }
        let Some(frame) = stream.latest(seen) else {
            std::thread::sleep(Duration::from_millis(4));
            continue;
        };
        seen = frame.seq;
        if stop.load(Ordering::Relaxed) { break; }
        // a presença na mesa (F18.05) lê este quadro em vez de abrir a câmera, que está ocupada aqui
        orion_core::camera::publish_shared_frame(frame.clone());
        // o vídeo é montado fora do lock; a análise entra só pelos resultados prontos
        let (preview_w, preview_h, preview) = preview(&frame);
        let mut sh = shared.lock();
        sh.object_input = Some(frame.clone());
        sh.face_input = Some(frame.clone());
        sh.gesture_input = Some(frame.clone());
        let mut snap = CameraSnapshot { seq: frame.seq, w: preview_w, h: preview_h, rgba: preview, ..Default::default() };
        let (fw, fh) = (frame.w as f32, frame.h as f32);
        if let Some((at, face)) = &sh.face {
            if at.elapsed() < Duration::from_millis(600) {
                if let Some(f) = face {
                    let r = f.rect;
                    let (x, y, rw, rh) = (r.x as f32 / fw, r.y as f32 / fh, r.w as f32 / fw, r.h as f32 / fh);
                    snap.face = Some([1.0 - x - rw, y, rw, rh]);
                    snap.face_landmarks = Some(f.points.iter().map(|p| [1.0 - p[0] / fw, p[1] / fh]).collect());
                }
            }
        }
        snap.face_accel = sh.face_accel.clone();
        if let Some(hand) = &sh.hand {
            snap.accel = hand.accel.clone();
            snap.awake = hand.awake;
            snap.infer_ms = hand.infer_ms;
            if hand.at.is_some_and(|at| at.elapsed() < HAND_MAX_AGE) {
                snap.hand = hand.points.as_ref().map(|pts| pts.iter().map(|p| [1.0 - p[0] / fw, p[1] / fh]).collect());
            }
        }
        if let Some((at, detected, backend, ms)) = &sh.objects {
            if at.elapsed() < OBJECT_MAX_AGE {
                snap.objects = detected.clone();
            }
            snap.object_accel = Some(backend.clone());
            snap.object_ms = Some(*ms);
        }
        for message in [sh.gesture_note.clone(), sh.face_note.clone(), sh.object_note.clone()].into_iter().flatten() {
            snap.note = Some(match snap.note { Some(note) => format!("{note} · {message}"), None => message });
        }
        sh.snapshot = Some(snap);
    }
    // soltar o fluxo desliga a câmera
    orion_core::camera::clear_shared_frame();
    drop(stream);
    stop.store(true, Ordering::Relaxed);
    if let Ok(thread) = objects { let _ = thread.join(); }
    if let Ok(thread) = faces { let _ = thread.join(); }
    if let Ok(thread) = gestures { let _ = thread.join(); }
}

/// Motor de gestos em fio próprio: roda no ritmo da inferência e publica o último resultado.
fn gesture_worker(stop: Arc<AtomicBool>, shared: Arc<Mutex<Shared>>) {
    // o motor carrega aqui: a janela abre a câmera na hora, os gestos chegam logo depois
    let (engine, note) = load_engine();
    let Some(mut engine) = engine else {
        shared.lock().gesture_note = note;
        return;
    };
    let accel = engine.accel().label().to_string();
    shared.lock().hand = Some(HandOut { accel: Some(accel), ..Default::default() });
    while !stop.load(Ordering::Relaxed) {
        let frame = shared.lock().gesture_input.take();
        let Some(frame) = frame else { std::thread::sleep(Duration::from_millis(4)); continue; };
        let Some(rgb) = frame.rgb.as_ref() else { continue; };
        match engine.process(rgb, &frame.luma, Instant::now()) {
            Ok(r) => {
                let mut sh = shared.lock();
                sh.gesture_note = None;
                sh.hand = Some(HandOut {
                    at: Some(Instant::now()),
                    accel: Some(engine.accel().label().into()),
                    awake: r.awake,
                    infer_ms: r.awake.then_some(r.infer_ms),
                    points: r.hand.map(|hand| hand.points.iter().map(|p| [p[0], p[1]]).collect()),
                });
                if let Some(g) = r.gesture {
                    tracing::info!(target: "orion.audit", "gesto={}", g.label());
                    sh.gestures.push(g.label().to_string());
                    let excess = sh.gestures.len().saturating_sub(MAX_PENDING);
                    sh.gestures.drain(..excess);
                }
            }
            Err(e) => {
                tracing::debug!("gestos pausados: {e}");
                shared.lock().gesture_note = Some("Gestos indisponíveis: confira a instalação dos recursos de visão".into());
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// Detecta o rosto num fio separado (GPU quando há DirectML); o laço dos quadros só lê o último resultado.
fn face_worker(stop: Arc<AtomicBool>, shared: Arc<Mutex<Shared>>) {
    let engine = match orion_core::face_neural::shared() {
        Ok(engine) => engine,
        Err(e) => {
            tracing::info!("rosto indisponível: {e}");
            shared.lock().face_note = Some("Rosto indisponível: confira a instalação dos recursos de visão".into());
            return;
        }
    };
    shared.lock().face_accel = Some(engine.lock().accel.label().to_string());
    while !stop.load(Ordering::Relaxed) {
        let frame = shared.lock().face_input.take();
        let Some(frame) = frame else { std::thread::sleep(Duration::from_millis(8)); continue; };
        let Some(rgb) = &frame.rgb else { continue; };
        let found = engine.lock().detect(rgb).ok().and_then(|v| v.into_iter().next());
        shared.lock().face = Some((Instant::now(), found));
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn object_worker(model: Option<std::path::PathBuf>, stop: Arc<AtomicBool>, shared: Arc<Mutex<Shared>>, sightings: Option<Arc<Avistamentos>>) {
    let detector = orion_core::visao_local::Detector::new(model, OBJECT_THRESHOLD);
    if let Err(e) = detector.warm() {
        tracing::info!("objetos indisponíveis: {e}");
        shared.lock().object_note = Some("Objetos indisponíveis: confira a instalação dos recursos de visão".into());
        return;
    }
    let mut tracks: Vec<Track> = vec![];
    let mut last = Instant::now() - Duration::from_millis(500);
    while !stop.load(Ordering::Relaxed) {
        let interval = if detector.accel() == orion_core::vision_runtime::Accel::Cpu { Duration::from_millis(350) } else { Duration::from_millis(80) };
        if last.elapsed() < interval { std::thread::sleep(Duration::from_millis(8)); continue; }
        let frame = shared.lock().object_input.take();
        let Some(frame) = frame else { std::thread::sleep(Duration::from_millis(8)); continue; };
        let Some(rgb) = &frame.rgb else { continue; };
        last = Instant::now();
        match detector.detect_rgb(rgb) {
            Ok(found) => {
                let (w, h) = (frame.w as f64, frame.h as f64);
                let raw = found.clone();
                let found = found.into_iter().map(|d| DetectedObject {
                    label: d.label, confidence: d.confidence as f32,
                    bbox: [(1.0-d.bbox.2/w) as f32, (d.bbox.1/h) as f32, ((d.bbox.2-d.bbox.0)/w) as f32, ((d.bbox.3-d.bbox.1)/h) as f32],
                }).collect();
                let stable = track_objects(&mut tracks, found);
                if let Some(av) = &sightings {
                    // só o que o rastreio confirmou vira avistamento; a imagem fica aqui
                    let confirmed: Vec<_> = raw.into_iter().filter(|d| stable.iter().any(|s| s.label == d.label)).collect();
                    if !confirmed.is_empty() && av.registrar_no_quadro(&confirmed, Some((frame.w, frame.h)), None) > 0 {
                        tracing::info!(target: "orion.audit", "camera_modulo_avistamento objetos={}", confirmed.len());
                    }
                }
                let mut sh = shared.lock();
                sh.object_note = None;
                sh.objects = Some((Instant::now(), stable, detector.accel().label().into(), last.elapsed().as_secs_f32()*1000.0));
            }
            Err(e) => {
                let mut sh = shared.lock();
                if sh.object_note.is_none() { tracing::info!("objetos indisponíveis: {e}"); }
                sh.object_note = Some("Objetos indisponíveis: confira a instalação dos recursos de visão".into());
            }
        }
    }
}

/// Objeto acompanhado entre detecções: só aparece depois de confirmado, e a caixa se move suave.
struct Track {
    object: DetectedObject,
    hits: u32,
    misses: u32,
}

fn box_iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let (x1, y1) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x2, y2) = ((a[0] + a[2]).min(b[0] + b[2]), (a[1] + a[3]).min(b[1] + b[3]));
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = a[2] * a[3] + b[2] * b[3] - inter;
    if union > 0.0 { inter / union } else { 0.0 }
}

/// Junta a detecção nova ao que já se via: tira caixas duplicadas de rótulos diferentes sobre o
/// mesmo objeto, exige duas leituras seguidas (ou confiança alta) e suaviza o movimento da caixa.
fn track_objects(tracks: &mut Vec<Track>, mut found: Vec<DetectedObject>) -> Vec<DetectedObject> {
    found.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<DetectedObject> = Vec::with_capacity(found.len());
    for d in found {
        if kept.iter().all(|k| box_iou(&k.bbox, &d.bbox) < 0.7) { kept.push(d); }
        if kept.len() == 24 { break; }
    }
    let mut matched = vec![false; tracks.len()];
    for d in kept {
        let best = tracks.iter().enumerate()
            .filter(|(i, t)| !matched[*i] && t.object.label == d.label)
            .map(|(i, t)| (i, box_iou(&t.object.bbox, &d.bbox)))
            .filter(|(_, iou)| *iou >= 0.3)
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        match best {
            Some((i, _)) => {
                matched[i] = true;
                let t = &mut tracks[i];
                for k in 0..4 { t.object.bbox[k] = t.object.bbox[k] * 0.4 + d.bbox[k] * 0.6; }
                t.object.confidence = t.object.confidence * 0.4 + d.confidence * 0.6;
                t.hits += 1;
                t.misses = 0;
            }
            None => {
                tracks.push(Track { object: d, hits: 1, misses: 0 });
                matched.push(true);
            }
        }
    }
    for (i, t) in tracks.iter_mut().enumerate() {
        if !matched[i] { t.misses += 1; }
    }
    tracks.retain(|t| t.misses <= 2);
    tracks.iter()
        .filter(|t| t.misses <= 1 && (t.hits >= 2 || t.object.confidence >= 0.6))
        .map(|t| t.object.clone())
        .collect()
}

/// Vídeo para a janela: espelhado, em 320 de largura, cor levemente apagada para o HUD acender por cima.
fn preview(frame: &GrayFrame) -> (u32, u32, Vec<u8>) {
    let Some(rgb) = frame.rgb.as_ref() else { return (0, 0, Vec::new()) };
    let (sw, sh) = (rgb.width(), rgb.height());
    let (pw, ph) = (PREVIEW_W.min(sw), ((sh as u64 * PREVIEW_W.min(sw) as u64) / sw.max(1) as u64).max(1) as u32);
    let src = rgb.as_raw();
    let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
    let columns: Vec<usize> = (0..pw).map(|x| (((pw - 1 - x) as u64 * sw as u64 / pw as u64) as usize) * 3).collect();
    for y in 0..ph {
        let row = (y as u64 * sh as u64 / ph as u64) as usize * sw as usize * 3;
        for &c in &columns {
            let p = &src[row + c..row + c + 3];
            rgba.extend_from_slice(&[(p[0] as u16 * 80 / 100) as u8, (p[1] as u16 * 80 / 100) as u8, (p[2] as u16 * 84 / 100) as u8, 255]);
        }
    }
    (pw, ph, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(label: &str, conf: f32, bbox: [f32; 4]) -> DetectedObject {
        DetectedObject { label: label.into(), confidence: conf, bbox }
    }

    #[test]
    fn objeto_so_aparece_apos_duas_leituras_ou_confianca_alta() {
        let mut tracks = vec![];
        assert!(track_objects(&mut tracks, vec![obj("cup", 0.4, [0.1, 0.1, 0.2, 0.2])]).is_empty());
        let out = track_objects(&mut tracks, vec![obj("cup", 0.4, [0.12, 0.1, 0.2, 0.2])]);
        assert_eq!(out.len(), 1);
        let mut tracks = vec![];
        assert_eq!(track_objects(&mut tracks, vec![obj("book", 0.8, [0.5, 0.5, 0.2, 0.2])]).len(), 1);
    }

    #[test]
    fn caixas_de_rotulos_diferentes_no_mesmo_lugar_ficam_com_a_mais_confiante() {
        let mut tracks = vec![];
        let out = track_objects(&mut tracks, vec![obj("bowl", 0.7, [0.1, 0.1, 0.3, 0.3]), obj("cup", 0.9, [0.1, 0.1, 0.3, 0.3])]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].label, "cup");
    }

    #[test]
    fn objeto_perdido_some_depois_de_duas_leituras_sem_ele() {
        let mut tracks = vec![];
        track_objects(&mut tracks, vec![obj("cup", 0.9, [0.1, 0.1, 0.2, 0.2])]);
        assert_eq!(track_objects(&mut tracks, vec![]).len(), 1);
        assert!(track_objects(&mut tracks, vec![]).is_empty());
    }
}
