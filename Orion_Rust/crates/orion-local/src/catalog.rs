//! Fontes fixadas por revisão e SHA-256; não recebem URLs do modelo (REGRAS.md: conteúdo externo é dado).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub repository: String,
    pub revision: String,
    pub filename: String,
    pub sha256: String,
    pub bytes: u64,
    /// Fonte fora do Hugging Face (pacote NuGet oficial da Microsoft, wheel oficial do Silero no PyPI),
    /// também fixada por versão.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Arquivo de dentro do pacote baixado que vira `filename` (o pacote é conferido por `sha256`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract: Option<String>,
    /// SHA-256 e tamanho do arquivo extraído.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extracted_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extracted_bytes: Option<u64>,
}
impl Artifact {
    pub fn url(&self) -> String {
        self.url.clone().unwrap_or_else(|| format!("https://huggingface.co/{}/resolve/{}/{}", self.repository, self.revision, self.filename))
    }
    /// Hash e tamanho que o arquivo final (já extraído, se for pacote) precisa ter.
    pub fn final_digest(&self) -> (&str, u64) {
        match (&self.extracted_sha256, self.extracted_bytes) {
            (Some(sha), Some(bytes)) if self.extract.is_some() => (sha, bytes),
            _ => (&self.sha256, self.bytes),
        }
    }
}
/// Ids do motor de gestos (ONNX Runtime, DirectML e os dois modelos de mão), nesta ordem.
pub const GESTURE_RUNTIME: [&str; 4] = ["onnxruntime-directml-1.24.4", "directml-1.15.4", "mediapipe-palm-detection", "mediapipe-hand-landmarks"];
/// Recursos de visão instalados juntos, por escolha explícita, com revisão e SHA-256 fixados.
pub const VISION_RUNTIME: [&str; 7] = ["onnxruntime-directml-1.24.4", "directml-1.15.4", "mediapipe-palm-detection", "mediapipe-hand-landmarks", "yunet-face-detection", "sface-face-recognition", "yolox-object-detection"];
/// Detector de fala Silero (F15.05): o ONNX Runtime (pasta dos recursos de visão) e o modelo, nesta ordem.
pub const VAD_RUNTIME: [&str; 2] = ["onnxruntime-directml-1.24.4", "silero-vad"];
pub fn all() -> Vec<Artifact> {
    // Lido uma vez: o servidor e o instalador consultam o catálogo a cada pedido.
    static CATALOG: std::sync::OnceLock<Vec<Artifact>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(include_str!("catalog.json")).expect("catálogo fixado válido")).clone()
}
pub fn find(id: &str) -> Option<Artifact> {
    all().into_iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogo_fixado_e_coerente() {
        let todos = all();
        assert!(!todos.is_empty());
        let mut ids = HashSet::new();
        for a in &todos {
            assert!(ids.insert(a.id.as_str()), "id repetido: {}", a.id);
            assert!(a.sha256.len() == 64 && a.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}: sha256", a.id);
            assert!(a.bytes > 0, "{}: tamanho", a.id);
            assert!(a.url().starts_with("https://"), "{}: só HTTPS", a.id);
            assert!(!a.filename.contains("..") && !a.filename.contains('\\'), "{}: nome de arquivo", a.id);
            if a.url.is_none() {
                assert!(!a.revision.is_empty() && a.revision != "main", "{}: revisão fixada", a.id);
            }
            if a.extract.is_some() {
                let (sha, bytes) = a.final_digest();
                assert!(sha.len() == 64 && bytes > 0, "{}: hash do extraído", a.id);
            }
        }
        for id in GESTURE_RUNTIME.iter().chain(VISION_RUNTIME.iter()).chain(VAD_RUNTIME.iter()) {
            assert!(find(id).is_some(), "{id} fora do catálogo");
        }
        assert!(find("nao-existe").is_none());
        let silero = find("silero-vad").unwrap();
        assert_eq!((silero.kind.as_str(), silero.filename.as_str()), ("vad", "silero_vad.onnx"));
        assert!(silero.url().starts_with("https://files.pythonhosted.org/"), "Silero do pacote oficial no PyPI");
    }
}
