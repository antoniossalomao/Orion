//! Chave geral e luz da câmera (F18.06; REGRAS.md: a câmera só liga por pedido seu, e cada uso fica
//! registrado).
//!
//! **Ponto único de consulta:** [`camera_allowed`]. Quem pensa em ligar a webcam (detecção de objetos,
//! "Onde eu deixei?", presença na mesa, Face ID, foto avulsa) pergunta aqui antes. Além disso, toda abertura
//! real passa por `camera.rs`, que pede [`begin_use`] antes de ligar o sensor: com a chave cortada, nada abre,
//! mesmo que alguém esqueça de perguntar. Ao cortar, os fluxos abertos param no próximo quadro e uma foto
//! que estava sendo tirada é descartada.
//!
//! **Luz:** [`status`] diz se a câmera está ligada agora (algum uso aberto) e para quê. A janela mostra
//! essa luz enquanto a câmera estiver ligada.
//!
//! A escolha fica em `camera-privacidade.json`, na pasta de dados, e vale já na abertura do Orion (antes do
//! login, quando o Face ID usa a câmera). Arquivo ilegível conta como câmera cortada: na dúvida, fecha.

use crate::camera::CameraError;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Arquivo da chave geral, na pasta de dados.
pub const FILE: &str = "camera-privacidade.json";

/// Mensagem de quem tenta ligar a câmera com a chave cortada.
pub const CUT_MESSAGE: &str = "câmera desligada pela chave geral (Configurações › Voz e câmera)";

static CUT: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static FILE_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Usos abertos agora: `(id, tipo)`. A trava também serializa o corte com a abertura, para que nenhum uso
/// novo entre depois de `set_camera_allowed(false)` voltar.
static USES: Mutex<Vec<(u64, UseKind)>> = Mutex::new(Vec::new());

/// O que está usando a câmera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UseKind {
    /// Uma foto: liga, tira um quadro e desliga.
    Photo,
    /// Vídeo ao vivo: Face ID, cadastro de rosto, módulo de câmera.
    Stream,
}

impl UseKind {
    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (UseKind::Photo, false) => "foto",
            (UseKind::Photo, true) => "photo",
            (UseKind::Stream, false) => "vídeo ao vivo",
            (UseKind::Stream, true) => "live video",
        }
    }
}

/// Estado para a luz e para as Configurações.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CameraStatus {
    /// A chave geral deixa a câmera ligar (o recurso ainda precisa estar ligado e ser pedido).
    pub allowed: bool,
    /// A webcam está ligada agora.
    pub in_use: bool,
    /// Tipos de uso abertos agora, sem repetição.
    pub uses: Vec<UseKind>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    cortada: bool,
}

/// A câmera pode ligar? Consulta barata (um atômico), pode ser chamada a cada quadro.
pub fn camera_allowed() -> bool {
    !CUT.load(Ordering::SeqCst)
}

/// Erro pronto para quem precisa recusar quando a chave está cortada.
pub fn ensure_allowed() -> Result<(), CameraError> {
    if camera_allowed() {
        Ok(())
    } else {
        Err(CameraError(CUT_MESSAGE.into()))
    }
}

fn read_cut(path: &Path) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => bytes.len() > 4096 || serde_json::from_slice::<Saved>(&bytes).map(|s| s.cortada).unwrap_or(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => true,
    }
}

/// Lê a escolha guardada em `data_dir` e passa a gravar nela. Chame uma vez, ao abrir.
pub fn configure(data_dir: &Path) {
    let path = data_dir.join(FILE);
    let cut = read_cut(&path);
    let _uses = USES.lock();
    CUT.store(cut, Ordering::SeqCst);
    *FILE_PATH.lock() = Some(path);
    if cut {
        tracing::info!("câmera desligada pela chave geral");
    }
}

/// Liga ou corta a câmera para o Orion inteiro. Vale na hora, mesmo se a gravação falhar; o erro só diz
/// que a escolha não vai sobreviver a reabrir o Orion.
pub fn set_camera_allowed(allowed: bool) -> std::io::Result<()> {
    {
        let _uses = USES.lock();
        CUT.store(!allowed, Ordering::SeqCst);
    }
    tracing::info!(target: "orion.audit", "camera_chave_geral {}", if allowed { "liberada" } else { "cortada" });
    let Some(path) = FILE_PATH.lock().clone() else { return Ok(()) };
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut out = tempfile::NamedTempFile::new_in(dir)?;
    out.write_all(&serde_json::to_vec(&Saved { cortada: !allowed }).map_err(std::io::Error::other)?)?;
    out.as_file().sync_all()?;
    out.persist(&path).map_err(|e| e.error)?;
    Ok(())
}

/// Uso aberto da câmera: a luz fica acesa enquanto ele existir. Solte quando o sensor desligar.
#[derive(Debug)]
pub struct UseGuard {
    id: u64,
}

impl Drop for UseGuard {
    fn drop(&mut self) {
        USES.lock().retain(|(id, _)| *id != self.id);
    }
}

/// Registra um uso antes de ligar o sensor. Com a chave cortada, recusa e nada liga.
pub fn begin_use(kind: UseKind) -> Result<UseGuard, CameraError> {
    let mut uses = USES.lock();
    if CUT.load(Ordering::SeqCst) {
        return Err(CameraError(CUT_MESSAGE.into()));
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    uses.push((id, kind));
    Ok(UseGuard { id })
}

/// Estado da chave e da luz agora.
pub fn status() -> CameraStatus {
    let uses = USES.lock();
    let mut kinds: Vec<UseKind> = Vec::new();
    for (_, k) in uses.iter() {
        if !kinds.contains(k) {
            kinds.push(*k);
        }
    }
    CameraStatus { allowed: camera_allowed(), in_use: !uses.is_empty(), uses: kinds }
}

/// Os testes mexem no mesmo estado global: um de cada vez.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() {
        *FILE_PATH.lock() = None;
        CUT.store(false, Ordering::SeqCst);
    }

    #[test]
    fn cortada_recusa_uso_novo_e_liberada_aceita() {
        let _vez = TEST_LOCK.lock();
        reset();
        assert!(camera_allowed());
        set_camera_allowed(false).unwrap();
        assert!(!camera_allowed());
        let err = begin_use(UseKind::Photo).unwrap_err();
        assert!(err.0.contains("chave geral"));
        assert!(ensure_allowed().is_err());
        set_camera_allowed(true).unwrap();
        let guard = begin_use(UseKind::Stream).unwrap();
        assert!(ensure_allowed().is_ok());
        drop(guard);
        reset();
    }

    #[test]
    fn luz_acende_com_uso_e_apaga_ao_soltar() {
        let _vez = TEST_LOCK.lock();
        reset();
        assert!(!status().in_use);
        let a = begin_use(UseKind::Stream).unwrap();
        let b = begin_use(UseKind::Stream).unwrap();
        let c = begin_use(UseKind::Photo).unwrap();
        let st = status();
        assert!(st.in_use && st.allowed);
        assert_eq!(st.uses, vec![UseKind::Stream, UseKind::Photo]);
        drop(c);
        assert_eq!(status().uses, vec![UseKind::Stream]);
        drop((a, b));
        assert!(!status().in_use);
        reset();
    }

    #[test]
    fn escolha_sobrevive_a_reabrir_e_arquivo_ruim_fecha() {
        let _vez = TEST_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        configure(dir.path());
        assert!(camera_allowed(), "sem arquivo, vale o padrão de antes");
        set_camera_allowed(false).unwrap();
        CUT.store(false, Ordering::SeqCst);
        configure(dir.path());
        assert!(!camera_allowed(), "cortada continua cortada ao reabrir");
        set_camera_allowed(true).unwrap();
        configure(dir.path());
        assert!(camera_allowed());
        std::fs::write(dir.path().join(FILE), b"{quebrado").unwrap();
        configure(dir.path());
        assert!(!camera_allowed(), "arquivo ilegível conta como cortada");
        reset();
    }
}
