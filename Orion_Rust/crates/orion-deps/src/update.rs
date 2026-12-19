//! Atualizar a base local: o arquivo `.zip` da RustSec no GitHub (destino fixo), só os avisos
//! (`crates/<pacote>/RUSTSEC-*.md`), conferidos antes de trocar a base antiga.
//!
//! A troca é atômica: a base nova é montada numa pasta ao lado, lida inteira e só então entra no lugar.
//! Download cortado, arquivo estranho ou base pequena demais não apagam a base que já funcionava.

use crate::advisory::{valid_id, valid_package, Database, DbInfo, FetchMeta, META_FILE, MAX_ADVISORY, MAX_FILES};
use crate::DepsError;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// Arquivo da branch principal da base RustSec, servido pelo GitHub.
pub const ARCHIVE_URL: &str = "https://github.com/rustsec/advisory-db/archive/refs/heads/main.zip";
pub const ARCHIVE_HOST: &str = "github.com";
/// O arquivo tem ~3 MB; o teto deixa folga sem aceitar qualquer coisa.
pub const MAX_ARCHIVE: usize = 48 * 1024 * 1024;
const MAX_UNPACKED: u64 = 128 * 1024 * 1024;

/// Baixa o arquivo. Sem cookie, sem cabeçalho além do agente, com teto de tamanho e de tempo.
pub fn download(url: &str, timeout: Duration) -> Result<Vec<u8>, DepsError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .user_agent("orion-deps")
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| DepsError::Download(e.to_string()))?;
    let resp = client.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| DepsError::Download(e.without_url().to_string()))?;
    // o GitHub redireciona para codeload.github.com; outro host não é a RustSec
    let host = resp.url().host_str().unwrap_or("").to_string();
    if host != ARCHIVE_HOST && host != "codeload.github.com" {
        return Err(DepsError::Download(format!("redirecionado para {host}")));
    }
    let mut buf = vec![];
    resp.take(MAX_ARCHIVE as u64 + 1).read_to_end(&mut buf).map_err(|e| DepsError::Download(e.to_string()))?;
    if buf.len() > MAX_ARCHIVE {
        return Err(DepsError::Download("arquivo grande demais".into()));
    }
    Ok(buf)
}

/// Commit no comentário do `.zip` do GitHub (40 caracteres hexadecimais).
fn commit_of(comment: &[u8]) -> Option<String> {
    let c = String::from_utf8_lossy(comment).trim().to_string();
    (c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit())).then_some(c)
}

/// Monta a base a partir do `.zip` e troca a de `db_dir` por ela. `now` é a data e hora RFC 3339.
pub fn install_zip(bytes: &[u8], db_dir: &Path, now: &str) -> Result<DbInfo, DepsError> {
    let bad = |m: String| DepsError::Db(m);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(format!("arquivo ilegível: {e}")))?;
    let commit = commit_of(zip.comment());
    let parent = db_dir.parent().ok_or_else(|| bad("pasta da base sem pai".into()))?;
    std::fs::create_dir_all(parent).map_err(|e| bad(e.to_string()))?;
    let stem = db_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "advisory-db".into());
    let tmp = parent.join(format!(".{stem}.novo-{:08x}", rand::random::<u32>()));
    let result = (|| {
        let mut total = 0u64;
        let mut files = 0usize;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| bad(e.to_string()))?;
            if !f.is_file() {
                continue;
            }
            // `advisory-db-main/crates/<pacote>/RUSTSEC-AAAA-NNNN.md`, e nada mais
            let Ok(name) = f.name().map(|n| n.replace('\\', "/")) else { continue };
            let parts: Vec<&str> = name.split('/').collect();
            if parts.len() != 4 || parts[1] != "crates" || !valid_package(parts[2]) {
                continue;
            }
            let Some(id) = parts[3].strip_suffix(".md") else { continue };
            if !valid_id(id) || f.size() > MAX_ADVISORY {
                continue;
            }
            files += 1;
            total += f.size();
            if files > MAX_FILES || total > MAX_UNPACKED {
                return Err(bad("arquivo com conteúdo demais".into()));
            }
            let mut text = Vec::with_capacity(f.size() as usize);
            (&mut f).take(MAX_ADVISORY + 1).read_to_end(&mut text).map_err(|e| bad(e.to_string()))?;
            if text.len() as u64 > MAX_ADVISORY {
                continue;
            }
            let dir = tmp.join("crates").join(parts[2]);
            std::fs::create_dir_all(&dir).map_err(|e| bad(e.to_string()))?;
            std::fs::write(dir.join(parts[3]), &text).map_err(|e| bad(e.to_string()))?;
        }
        let meta = FetchMeta { fetched_at: now.to_string(), commit: commit.clone(), source: ARCHIVE_URL.to_string() };
        std::fs::write(tmp.join(META_FILE), serde_json::to_vec_pretty(&meta).map_err(|e| bad(e.to_string()))?).map_err(|e| bad(e.to_string()))?;
        // lê a base nova inteira antes de trocar
        Database::load(&tmp, "orion").map(|db| db.info)
    })();
    let mut info = match result {
        Ok(info) => info,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    let old = parent.join(format!(".{stem}.antiga-{:08x}", rand::random::<u32>()));
    if db_dir.exists() {
        std::fs::rename(db_dir, &old).map_err(|e| bad(e.to_string()))?;
    }
    if let Err(e) = std::fs::rename(&tmp, db_dir) {
        let _ = std::fs::rename(&old, db_dir);
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(bad(e.to_string()));
    }
    let _ = std::fs::remove_dir_all(&old);
    info.dir = db_dir.to_path_buf();
    Ok(info)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// `.zip` no formato do GitHub com `n` avisos válidos e alguns intrusos.
    pub fn archive(n: usize) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(vec![]);
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            for i in 0..n {
                let id = format!("RUSTSEC-2020-{i:04}");
                let text = crate::advisory::tests::AES.replace("RUSTSEC-2023-0096", &id).replace("aes-gcm", &format!("pkg{i}"));
                z.start_file(format!("advisory-db-main/crates/pkg{i}/{id}.md"), o).unwrap();
                z.write_all(text.as_bytes()).unwrap();
            }
            z.start_file("advisory-db-main/README.md", o).unwrap();
            z.write_all(b"leia-me").unwrap();
            z.start_file("advisory-db-main/crates/../../fora/RUSTSEC-2020-9999.md", o).unwrap();
            z.write_all(b"x").unwrap();
            z.set_comment("0123456789abcdef0123456789abcdef01234567").unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn instala_so_os_avisos_e_troca_atomica() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("advisory-db");
        let info = install_zip(&archive(120), &db, "2026-12-19T00:00:00Z").unwrap();
        assert_eq!(info.advisories, 120);
        assert_eq!(info.commit.as_deref(), Some("0123456789abcdef0123456789abcdef01234567"));
        assert_eq!(info.fetched_at.as_deref(), Some("2026-12-19T00:00:00Z"));
        assert!(!d.path().join("fora").exists());
        assert!(!db.join("README.md").exists());
        // base pequena demais não substitui a que funciona
        assert!(install_zip(&archive(5), &db, "2026-12-20T00:00:00Z").is_err());
        let ainda = Database::load(&db, "orion").unwrap();
        assert_eq!(ainda.info.advisories, 120);
        assert!(install_zip(b"nao e zip", &db, "x").is_err());
        let sobras: Vec<_> = std::fs::read_dir(d.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(sobras.len(), 1, "{sobras:?}");
    }
}
