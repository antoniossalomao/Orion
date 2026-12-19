//! Reranker local em ONNX (E4.2): reordena no computador os candidatos que o FTS5 + vetores
//! trouxeram, sem chamar rede (REGRAS.md: custo zero (sem API paga)).

use orion_store::Reranker;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_TOKENS: usize = 512;
pub const MODELO_SUGERIDO: &str = "Xenova/ms-marco-MiniLM-L-6-v2";

pub fn sigmoid(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

/// Roda no ONNX Runtime dos recursos de visão (`vision_runtime`), na CPU. Todos os pares vão num lote
/// só, preenchidos até o maior deles (antes, um por vez e sempre até 512 tokens).
pub struct LocalReranker {
    pub pasta: PathBuf,
    tokenizer: tokenizers::Tokenizer,
    model: Mutex<Option<ort::session::Session>>,
}

impl LocalReranker {
    pub fn new(pasta: impl AsRef<Path>) -> Result<Self, String> {
        let p = pasta.as_ref().to_path_buf();
        let onnx = ["model_quantized.onnx", "model.onnx"].into_iter().map(|n| p.join(n)).find(|c| c.is_file());
        let Some(_) = onnx else {
            return Err(format!("modelo ONNX não encontrado em {} (esperado model.onnx + tokenizer.json, ex.: {MODELO_SUGERIDO})", p.display()));
        };
        if !p.join("tokenizer.json").is_file() {
            return Err(format!("tokenizer.json não encontrado em {}", p.display()));
        }
        if !crate::vision_runtime::runtime_disponivel(&p.join("model.onnx")) {
            return Err(format!("o reranker local roda no ONNX Runtime: instale os recursos de visão (falta {})", crate::vision_runtime::ORT_LIB));
        }
        let mut tokenizer=tokenizers::Tokenizer::from_file(p.join("tokenizer.json")).map_err(|e|e.to_string())?;
        tokenizer.with_truncation(Some(tokenizers::utils::truncation::TruncationParams{max_length:MAX_TOKENS,..Default::default()})).map_err(|e|e.to_string())?;
        tokenizer.with_padding(Some(tokenizers::utils::padding::PaddingParams{strategy:tokenizers::utils::padding::PaddingStrategy::BatchLongest,..Default::default()}));
        Ok(Self { pasta: p,tokenizer,model:Mutex::new(None) })
    }
}

impl Reranker for LocalReranker {
    fn score(&self, pergunta:&str, trechos:&[String])->anyhow::Result<Vec<f32>>{
        if trechos.is_empty(){return Ok(vec![]);}
        anyhow::ensure!(trechos.len()<=100,"candidatos demais para reranking");
        let mut guard=self.model.lock();
        if guard.is_none(){
            let path=["model.onnx","model_quantized.onnx"].into_iter().map(|n|self.pasta.join(n)).find(|p|p.is_file()).ok_or_else(||anyhow::anyhow!("modelo ONNX ausente"))?;
            *guard=Some(crate::vision_runtime::cpu_session(&path).map_err(|e|anyhow::anyhow!("reranker precisa dos recursos de visão (ONNX Runtime): {e}"))?);
        }
        let model=guard.as_mut().unwrap();
        let pares:Vec<(&str,&str)>=trechos.iter().map(|t|(pergunta,t.as_str())).collect();
        let lote=self.tokenizer.encode_batch(pares,true).map_err(|e|anyhow::anyhow!(e.to_string()))?;
        let (b,n)=(lote.len(),lote.first().map(|e|e.len()).unwrap_or(0));
        let coluna=|f:&dyn Fn(&tokenizers::Encoding)->&[u32]|->anyhow::Result<ort::value::Tensor<i64>>{
            Ok(ort::value::Tensor::from_array(([b,n],lote.iter().flat_map(|e|f(e).iter().map(|v|*v as i64)).collect::<Vec<_>>()))?)
        };
        let mut entradas:Vec<(String,ort::value::DynValue)>=vec![];
        for nome in model.inputs().iter().map(|i|i.name().to_string()).collect::<Vec<_>>(){
            let t=match nome.as_str(){"input_ids"=>coluna(&|e|e.get_ids())?,"attention_mask"=>coluna(&|e|e.get_attention_mask())?,"token_type_ids"=>coluna(&|e|e.get_type_ids())?,_=>anyhow::bail!("entrada ONNX não suportada: {nome}")};
            entradas.push((nome,t.into_dyn()));
        }
        let saidas=model.run(entradas)?;
        let (_,logits)=saidas[0].try_extract_tensor::<f32>()?;
        anyhow::ensure!(logits.len()==b,"reranker sem logits");
        logits.iter().map(|&l|{anyhow::ensure!(l.is_finite(),"logit inválido");Ok(sigmoid(l as f64) as f32)}).collect()
    }
}

/// Carrega o reranker se a pasta existir; se falhar, avisa no log e devolve `None`.
pub fn reranker_from_dir(pasta: Option<&Path>) -> Option<Arc<dyn Reranker>> {
    let p = pasta?;
    match LocalReranker::new(p) {
        Ok(r) => Some(Arc::new(r)),
        Err(e) => {
            tracing::warn!("reranker desligado: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sigmoid_estavel_nos_extremos() {
        assert!((sigmoid(0.0) - 0.5).abs() < 1e-9);
        assert!(sigmoid(100.0) > 0.9999);
        assert!(sigmoid(-100.0) < 0.0001);
    }

    #[test]
    fn reranker_ausente_devolve_none_sem_quebrar() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(reranker_from_dir(Some(tmp.path())).is_none());
    }

    #[test]
    fn sem_onnx_runtime_recusa_na_criacao() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("model.onnx"), b"").unwrap();
        std::fs::write(tmp.path().join("tokenizer.json"), b"{}").unwrap();
        let erro = LocalReranker::new(tmp.path()).err().unwrap_or_default();
        assert!(erro.contains("ONNX Runtime"), "{erro}");
    }
}
