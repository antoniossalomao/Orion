//! Pacote CUDA do modelo local (opcional, só placas NVIDIA): o `orion-llama-cuda.exe` e as três DLLs do
//! CUDA que ele carrega (runtime e cuBLAS), num `.zip` publicado no mesmo release do Orion.
//!
//! Mesmas regras do atualizador: fail-closed. O feed `cuda.json` só vale com assinatura minisign da
//! chave do release; o `.zip` só entra com o tamanho e o SHA-256 que o feed assinado declara; dentro
//! dele, só os quatro nomes conhecidos, soltos (sem pasta), cada um uma vez. O pacote tem de ser da
//! mesma versão do Orion instalado, porque o protocolo do worker muda entre versões. Nada baixado é
//! executado aqui. Fica em `<runtime>\cuda`, com `versao.txt` dizendo de qual versão é.
use crate::{io, public_key, Fetch, FeedFile, Result, UpdateError};
use minisign_verify::Signature;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const FEED: &str = "cuda.json";
pub const PACK: &str = "orion-cuda.zip";
/// O cuBLAS sozinho passa de 400 MB; comprimido, o pacote fica abaixo disso.
pub const MAX_PACK_BYTES: u64 = 800 * 1024 * 1024;
/// Teto de cada arquivo depois de extraído.
pub const MAX_ENTRY_BYTES: u64 = 1024 * 1024 * 1024;
pub const EXE: &str = "orion-llama-cuda.exe";
/// Únicos arquivos aceitos de dentro do pacote.
pub const FILES: [&str; 4] = [EXE, "cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll"];
pub const VERSION_FILE: &str = "versao.txt";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CudaFeed {
    pub version: String,
    pub file: FeedFile,
}

/// Endereço do `cuda.json` ao lado do `latest.json` do release (mesma pasta).
pub fn feed_url(latest_url: &str) -> Option<String> {
    let (base, _) = latest_url.rsplit_once('/')?;
    base.starts_with("https://").then(|| format!("{base}/{FEED}"))
}

/// Confere a assinatura do `cuda.json` e o lê. Só depois disso qualquer campo dele é confiável.
pub fn verify_feed(bytes: &[u8], signature: &str, public_key_text: &str) -> Result<CudaFeed> {
    let pk = public_key(public_key_text)?;
    let sig = Signature::decode(signature).map_err(|e| UpdateError::BadSignature(e.to_string()))?;
    pk.verify(bytes, &sig, false).map_err(|e| UpdateError::BadSignature(e.to_string()))?;
    let feed: CudaFeed = serde_json::from_slice(bytes).map_err(|e| UpdateError::BadFeed(e.to_string()))?;
    let f = &feed.file;
    if crate::parse_version(&feed.version).is_none() {
        return Err(UpdateError::BadFeed(format!("versão {:?}", feed.version)));
    }
    if f.name != PACK || !f.url.starts_with("https://") || f.bytes == 0 || f.bytes > MAX_PACK_BYTES || f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(UpdateError::BadFeed(format!("pacote CUDA inválido: {}", f.name)));
    }
    Ok(feed)
}

/// O pacote está completo e é desta versão do Orion.
pub fn ready(dir: &Path, app_version: &str) -> bool {
    FILES.iter().all(|f| dir.join(f).is_file()) && std::fs::read_to_string(dir.join(VERSION_FILE)).is_ok_and(|v| v.trim() == app_version)
}

/// Baixa e instala o pacote CUDA em `dir`, trocando o anterior de uma vez só (pasta nova, depois troca de
/// nome). Recusa pacote de outra versão do Orion. Devolve a versão instalada.
pub fn install(latest_url: &str, public_key_text: &str, fetch: &dyn Fetch, dir: &Path, app_version: &str) -> Result<String> {
    if public_key_text.trim().is_empty() {
        return Err(UpdateError::NotConfigured("sem chave pública do release (recusa baixar sem verificar)"));
    }
    let url = feed_url(latest_url).ok_or(UpdateError::NotConfigured("endereço do release inválido"))?;
    let bytes = fetch.get(&url, crate::MAX_FEED_BYTES)?;
    let sig = String::from_utf8(fetch.get(&format!("{url}.minisig"), 8 * 1024)?).map_err(|e| UpdateError::BadSignature(e.to_string()))?;
    let feed = verify_feed(&bytes, &sig, public_key_text)?;
    if feed.version.trim() != app_version {
        return Err(UpdateError::BadFeed(format!("o pacote CUDA publicado é da versão {}, e o Orion instalado é a {app_version}; atualize o Orion antes", feed.version)));
    }
    let pack = fetch.get(&feed.file.url, feed.file.bytes)?;
    if pack.len() as u64 != feed.file.bytes || hex::encode(Sha256::digest(&pack)) != feed.file.sha256.to_lowercase() {
        return Err(UpdateError::BadHash(PACK.into()));
    }
    let novo = dir.with_extension("novo");
    let _ = std::fs::remove_dir_all(&novo);
    io(std::fs::create_dir_all(&novo))?;
    if let Err(e) = extract(&pack, &novo) {
        let _ = std::fs::remove_dir_all(&novo);
        return Err(e);
    }
    io(std::fs::write(novo.join(VERSION_FILE), &feed.version))?;
    let antigo = dir.with_extension("antigo");
    let _ = std::fs::remove_dir_all(&antigo);
    if dir.exists() {
        io(std::fs::rename(dir, &antigo))?;
    }
    if let Err(e) = std::fs::rename(&novo, dir) {
        // volta o anterior: o modelo local continua com o que funcionava
        let _ = std::fs::rename(&antigo, dir);
        let _ = std::fs::remove_dir_all(&novo);
        return Err(UpdateError::Io(e.to_string()));
    }
    let _ = std::fs::remove_dir_all(&antigo);
    Ok(feed.version)
}

/// Extrai só os quatro arquivos conhecidos, cada um uma vez, e exige todos.
fn extract(pack: &[u8], dest: &Path) -> Result<()> {
    use std::io::Read;
    let bad = |m: String| UpdateError::BadFeed(m);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(pack)).map_err(|e| bad(format!("pacote CUDA: {e}")))?;
    let mut seen = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| bad(format!("pacote CUDA: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| bad(format!("pacote CUDA: {e}")))?.to_string();
        let Some(known) = FILES.iter().find(|f| **f == name) else {
            return Err(bad(format!("arquivo inesperado no pacote CUDA: {name}")));
        };
        if seen.contains(known) {
            return Err(bad(format!("arquivo repetido no pacote CUDA: {name}")));
        }
        if entry.size() > MAX_ENTRY_BYTES {
            return Err(bad(format!("{name} grande demais")));
        }
        let mut out = io(std::fs::File::create(dest.join(known)))?;
        let copied = io(std::io::copy(&mut (&mut entry).take(MAX_ENTRY_BYTES + 1), &mut out))?;
        if copied > MAX_ENTRY_BYTES {
            return Err(bad(format!("{name} grande demais")));
        }
        seen.push(*known);
    }
    if let Some(missing) = FILES.iter().find(|f| !seen.contains(f)) {
        return Err(bad(format!("falta {missing} no pacote CUDA")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Cursor, Write};

    struct Fake(HashMap<String, Vec<u8>>);
    impl Fetch for Fake {
        fn get(&self, url: &str, _max: u64) -> Result<Vec<u8>> {
            self.0.get(url).cloned().ok_or_else(|| UpdateError::Fetch(format!("404 {url}")))
        }
    }

    const LATEST: &str = "https://exemplo.test/download/latest.json";

    fn zip_com(arquivos: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        let mut z = zip::ZipWriter::new(&mut buf);
        for (nome, dados) in arquivos {
            z.start_file(*nome, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(dados).unwrap();
        }
        z.finish().unwrap();
        buf.into_inner()
    }

    fn completo() -> Vec<u8> {
        zip_com(&FILES.iter().map(|f| (*f, f.as_bytes())).collect::<Vec<_>>())
    }

    fn web(versao: &str, pack: &[u8], assinar_com: Option<&minisign::KeyPair>) -> (Fake, String) {
        let par = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let chave = assinar_com.unwrap_or(&par);
        let feed = serde_json::to_vec(&CudaFeed { version: versao.into(), file: FeedFile { name: PACK.into(), url: "https://exemplo.test/download/orion-cuda.zip".into(), sha256: hex::encode(Sha256::digest(pack)), bytes: pack.len() as u64 } }).unwrap();
        let sig = minisign::sign(Some(&chave.pk), &chave.sk, Cursor::new(&feed), Some("t"), Some("u")).unwrap().to_string().into_bytes();
        let mut m = HashMap::new();
        m.insert("https://exemplo.test/download/cuda.json".to_string(), feed);
        m.insert("https://exemplo.test/download/cuda.json.minisig".to_string(), sig);
        m.insert("https://exemplo.test/download/orion-cuda.zip".to_string(), pack.to_vec());
        (Fake(m), par.pk.to_box().unwrap().to_string())
    }

    #[test]
    fn endereco_do_feed_fica_ao_lado_do_latest() {
        assert_eq!(feed_url(LATEST).as_deref(), Some("https://exemplo.test/download/cuda.json"));
        assert!(feed_url("http://x/latest.json").is_none());
    }

    #[test]
    fn instala_pacote_assinado_da_mesma_versao() {
        let d = tempfile::tempdir().unwrap();
        let alvo = d.path().join("cuda");
        let (fake, pk) = web("0.1.0", &completo(), None);
        assert_eq!(install(LATEST, &pk, &fake, &alvo, "0.1.0").unwrap(), "0.1.0");
        assert!(ready(&alvo, "0.1.0"));
        assert!(!ready(&alvo, "0.2.0"), "outra versão do Orion não usa este pacote");
        assert_eq!(std::fs::read(alvo.join(EXE)).unwrap(), EXE.as_bytes());
        // reinstalar troca a pasta inteira
        assert!(install(LATEST, &pk, &fake, &alvo, "0.1.0").is_ok());
        assert!(!d.path().join("cuda.novo").exists() && !d.path().join("cuda.antigo").exists());
    }

    #[test]
    fn recusa_versao_assinatura_e_conteudo_errados() {
        let d = tempfile::tempdir().unwrap();
        let alvo = d.path().join("cuda");
        let (fake, pk) = web("0.2.0", &completo(), None);
        assert!(matches!(install(LATEST, &pk, &fake, &alvo, "0.1.0"), Err(UpdateError::BadFeed(_))), "versão diferente");
        let outra = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let (fake, pk) = web("0.1.0", &completo(), Some(&outra));
        assert!(matches!(install(LATEST, &pk, &fake, &alvo, "0.1.0"), Err(UpdateError::BadSignature(_))), "outra chave");
        let mut arquivos: Vec<(&str, &[u8])> = FILES.iter().map(|f| (*f, f.as_bytes())).collect();
        arquivos.push(("..\\fora.dll", b"x"));
        let (fake, pk) = web("0.1.0", &zip_com(&arquivos), None);
        assert!(install(LATEST, &pk, &fake, &alvo, "0.1.0").is_err(), "nome fora da lista");
        let (fake, pk) = web("0.1.0", &zip_com(&[(EXE, b"x")]), None);
        assert!(install(LATEST, &pk, &fake, &alvo, "0.1.0").is_err(), "faltam as DLLs");
        assert!(!alvo.exists(), "nada falho fica no lugar");
        assert!(install(LATEST, "", &fake, &alvo, "0.1.0").is_err(), "sem chave, nada");
    }
}
