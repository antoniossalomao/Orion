//! Bundle treinado: nome do arquivo não prova a palavra nem a qualidade (REGRAS.md: detecção local).
use anyhow::{ensure, Context};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize)]
pub struct Metrics {
    pub recall: f64,
    pub false_alarms_per_hour: f64,
    pub positive_clips: usize,
    pub negative_seconds: f64,
    pub real_audio: bool,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct WakeManifest {
    pub keyword: String,
    pub status: String,
    pub sha256: String,
    pub bytes: u64,
    pub threshold: f32,
    pub input_shape: Vec<usize>,
    pub metrics: Option<Metrics>,
}

pub fn load(directory: &Path, calibration: bool) -> anyhow::Result<(PathBuf, WakeManifest)> {
    let bytes = std::fs::read(directory.join("orion.json"))?;
    ensure!(bytes.len() <= 65536, "manifesto de ativação grande demais");
    let manifest: WakeManifest = serde_json::from_slice(&bytes)?;
    ensure!(
        manifest.keyword == "Orion" && manifest.input_shape == [1, 16, 96],
        "modelo não declara o contrato Orion/openWakeWord"
    );
    ensure!(
        manifest.threshold.is_finite() && (0.05..=0.95).contains(&manifest.threshold),
        "limiar inválido"
    );
    if !calibration {
        ensure!(
            manifest.status == "validated",
            "modelo Orion candidato; valide com áudio real antes de ativar a escuta"
        );
        let metrics = manifest.metrics.as_ref().context("modelo sem relatório de avaliação")?;
        ensure!(meets_criteria(metrics), "modelo Orion não atingiu os critérios de validação");
    }
    let path = directory.join("orion.onnx");
    let artifact = crate::catalog::Artifact {
        id: "Orion".into(),
        name: "Orion".into(),
        kind: "wake".into(),
        repository: String::new(),
        revision: String::new(),
        filename: "orion.onnx".into(),
        sha256: manifest.sha256.clone(),
        bytes: manifest.bytes,
        url: None,
        extract: None,
        extracted_sha256: None,
        extracted_bytes: None,
        vram_mb: None,
    };
    crate::download::verify(&path, &artifact)?;
    Ok((path, manifest))
}

/// Critérios de publicação (os mesmos que `load` exige de um bundle `validated`).
pub fn meets_criteria(m: &Metrics) -> bool {
    m.real_audio
        && m.positive_clips >= 50
        && m.negative_seconds >= 3600.0
        && m.recall.is_finite()
        && (0.95..=1.0).contains(&m.recall)
        && m.false_alarms_per_hour.is_finite()
        && (0.0..=0.5).contains(&m.false_alarms_per_hour)
}

/// Resultado de uma fase da homologação no microfone do usuário (F15.06).
pub enum HomologationPhase {
    /// tentativas, acertos
    Positives(usize, usize),
    /// ativações, segundos escutados
    Negatives(usize, f64),
}

/// Grava uma fase da homologação no `orion.json` (o resto do manifesto fica como está). Quando as duas
/// fases existem com a mesma cascata, calcula as métricas com áudio real e promove a `validated` só se
/// os critérios forem atingidos; senão o bundle fica `candidate` (REGRAS.md: detecção local).
pub fn record_homologation(directory: &Path, phase: HomologationPhase, pipeline: &str, when: &str) -> anyhow::Result<WakeManifest> {
    load(directory, true)?; // confere contrato e SHA-256 do modelo antes de mexer no manifesto
    let path = directory.join("orion.json");
    let mut doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    let h = doc.as_object_mut().context("manifesto inválido")?.entry("homologation").or_insert_with(|| serde_json::json!({}));
    let (key, value) = match phase {
        HomologationPhase::Positives(attempts, hits) => {
            ensure!(attempts > 0 && hits <= attempts, "contagem de tentativas inválida");
            ("positives", serde_json::json!({"attempts": attempts, "hits": hits, "pipeline": pipeline, "date": when}))
        }
        HomologationPhase::Negatives(activations, seconds) => {
            ensure!(seconds.is_finite() && seconds > 0.0, "tempo de escuta inválido");
            ("negatives", serde_json::json!({"activations": activations, "seconds": seconds, "pipeline": pipeline, "date": when}))
        }
    };
    h[key] = value;
    let (p, n) = (h["positives"].clone(), h["negatives"].clone());
    let same = p["pipeline"].is_string() && p["pipeline"] == n["pipeline"];
    let mut metrics = None;
    if same {
        let attempts = p["attempts"].as_u64().unwrap_or(0) as usize;
        let seconds = n["seconds"].as_f64().unwrap_or(0.0);
        if attempts > 0 && seconds > 0.0 {
            metrics = Some(Metrics {
                recall: p["hits"].as_u64().unwrap_or(0) as f64 / attempts as f64,
                false_alarms_per_hour: n["activations"].as_u64().unwrap_or(0) as f64 * 3600.0 / seconds,
                positive_clips: attempts,
                negative_seconds: seconds,
                real_audio: true,
            });
        }
    }
    if let Some(m) = &metrics {
        doc["metrics"] = serde_json::to_value(m)?;
        doc["metrics_pipeline"] = p["pipeline"].clone();
        doc["status"] = if meets_criteria(m) { "validated" } else { "candidate" }.into();
    }
    let bytes = serde_json::to_vec_pretty(&doc)?;
    ensure!(bytes.len() <= 65536, "manifesto de ativação grande demais");
    let tmp = directory.join("orion.json.tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &path)?;
    Ok(serde_json::from_value(doc)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    #[test]
    fn candidato_nao_vira_modelo_final_por_renomear_arquivo() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("orion.onnx"), b"candidate").unwrap();
        let mut m = WakeManifest {
            keyword: "Orion".into(),
            status: "candidate".into(),
            sha256: hex::encode(Sha256::digest(b"candidate")),
            bytes: 9,
            threshold: 0.5,
            input_shape: vec![1, 16, 96],
            metrics: None,
        };
        let save = |m: &WakeManifest| std::fs::write(d.path().join("orion.json"), serde_json::to_vec(m).unwrap()).unwrap();
        save(&m);
        assert!(load(d.path(), true).is_ok());
        assert!(load(d.path(), false).is_err());
        m.status = "validated".into();
        m.metrics = Some(Metrics {
            recall: 1.0,
            false_alarms_per_hour: 0.0,
            positive_clips: 100,
            negative_seconds: 7200.0,
            real_audio: false,
        });
        save(&m);
        assert!(load(d.path(), false).is_err());
        m.metrics.as_mut().unwrap().real_audio = true;
        save(&m);
        assert!(load(d.path(), false).is_ok());
        std::fs::write(d.path().join("orion.onnx"), b"different").unwrap();
        assert!(load(d.path(), false).is_err());
    }

    #[test]
    fn homologacao_so_promove_com_as_duas_fases_e_a_mesma_cascata() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("orion.onnx"), b"model").unwrap();
        let m = serde_json::json!({
            "keyword": "Orion", "status": "candidate", "sha256": hex::encode(Sha256::digest(b"model")), "bytes": 5,
            "threshold": 0.5, "input_shape": [1, 16, 96], "metrics": null, "synthetic_report": {"recall": 0.97}
        });
        std::fs::write(d.path().join("orion.json"), serde_json::to_vec(&m).unwrap()).unwrap();
        let r = record_homologation(d.path(), HomologationPhase::Positives(50, 49), "acustico+silero+whisper", "2026-12-21").unwrap();
        assert_eq!(r.status, "candidate");
        assert!(r.metrics.is_none());
        // cascata diferente na outra fase: não combina
        let r = record_homologation(d.path(), HomologationPhase::Negatives(0, 7200.0), "acustico", "2026-12-21").unwrap();
        assert!(r.metrics.is_none());
        let r = record_homologation(d.path(), HomologationPhase::Negatives(0, 7200.0), "acustico+silero+whisper", "2026-12-21").unwrap();
        assert_eq!(r.status, "validated");
        assert!(load(d.path(), false).is_ok());
        let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(d.path().join("orion.json")).unwrap()).unwrap();
        assert_eq!(doc["synthetic_report"]["recall"], 0.97); // o resto do manifesto fica
        assert_eq!(doc["metrics_pipeline"], "acustico+silero+whisper");
        // 2 falsos em 2 h = 1/h: volta a candidato
        let r = record_homologation(d.path(), HomologationPhase::Negatives(2, 7200.0), "acustico+silero+whisper", "2026-12-22").unwrap();
        assert_eq!(r.status, "candidate");
        assert!(load(d.path(), false).is_err());
        // modelo trocado: recusa antes de escrever
        std::fs::write(d.path().join("orion.onnx"), b"other").unwrap();
        assert!(record_homologation(d.path(), HomologationPhase::Positives(50, 50), "acustico", "x").is_err());
    }
}
