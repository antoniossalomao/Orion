//! Anexos do chat da janela Dioxus: o seletor nativo abre aqui (processo principal), o arquivo vai ao núcleo
//! como documento (6 MB), imagem (10 MB) ou áudio (20 MB) e a janela recebe só `{id,name,kind}`.
//! A classe vem da extensão, mas o núcleo confere de novo pela assinatura dos bytes (REGRAS.md: conteúdo externo é dado).
use crate::janela::s;
use orion_client::net::Api;
use serde_json::{json, Value};

/// Classe e limite de tamanho pela extensão.
pub fn classe(ext: &str) -> Option<(&'static str, usize)> {
    match ext {
        "txt" | "md" | "pdf" => Some(("documento", 6 * 1024 * 1024)),
        "png" | "jpg" | "jpeg" | "webp" => Some(("imagem", 10 * 1024 * 1024)),
        "wav" | "mp3" | "m4a" | "ogg" | "opus" | "flac" | "webm" => Some(("audio", 20 * 1024 * 1024)),
        _ => None,
    }
}

/// PNG, JPEG ou WebP pela assinatura: a extensão não prova que é imagem.
pub fn e_imagem(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) || bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

fn ler(path: &std::path::Path) -> Result<(String, Vec<u8>, &'static str), String> {
    use std::io::Read;
    let name = path.file_name().ok_or("Nome de arquivo inválido")?.to_string_lossy().to_string();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (classe, limite) = classe(&ext).ok_or("Tipo de arquivo não suportado. Use texto, Markdown, PDF, imagem (PNG, JPEG, WebP) ou áudio.")?;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Escolha um arquivo".into());
    }
    let mut bytes = vec![];
    file.take(limite as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > limite {
        return Err(format!("Arquivo vazio ou maior que {} MB", limite / (1024 * 1024)));
    }
    if classe == "imagem" && !e_imagem(&bytes) {
        return Err("O arquivo não é uma imagem PNG, JPEG ou WebP válida".into());
    }
    Ok((name, bytes, classe))
}

/// Abre o seletor, envia o arquivo e espera o núcleo terminar de extrair. Cancelado no seletor: `null`.
pub async fn anexar(api: &Api, projeto: Option<String>) -> Result<Value, String> {
    let lido = tokio::task::spawn_blocking(|| -> Result<Option<(String, Vec<u8>, &'static str)>, String> {
        let Some(path) = orion_client::onboarding::choose(orion_client::onboarding::Field::Attachment)? else { return Ok(None) };
        ler(std::path::Path::new(&path)).map(Some)
    })
    .await
    .map_err(|e| e.to_string())??;
    let Some((name, bytes, classe)) = lido else { return Ok(Value::Null) };
    if classe == "imagem" {
        let v = api.upload_image(name, bytes).await?;
        let id = s(&v, "id").to_string();
        if id.is_empty() {
            return Err("Resposta de upload inválida".into());
        }
        return Ok(json!({"id": id, "name": s(&v, "name"), "kind": "imagem"}));
    }
    // Áudio: com Whisper local nada sai do computador. Sem ele, só vai ao provedor se você confirmar aqui.
    let mut remoto = false;
    if classe == "audio" {
        let modo = api.get("/chat/audios/modo").await?;
        if !modo["local"].as_bool().unwrap_or(false) {
            if !modo["remoto"].as_bool().unwrap_or(false) {
                return Err("A transcrição de áudio não está configurada. Ligue o Whisper local ou defina a chave de transcrição.".into());
            }
            let pergunta = format!("Este áudio vai sair do seu computador e será enviado a {} para ser transcrito. Enviar?", s(&modo, "provedor"));
            let aceitou = tokio::task::spawn_blocking(move || orion_client::onboarding::confirm(&pergunta)).await.map_err(|e| e.to_string())?;
            if !aceitou {
                return Ok(Value::Null);
            }
            remoto = true;
        }
    }
    let mut v = if classe == "audio" { api.upload_audio(name, projeto.clone(), remoto, bytes).await? } else { api.upload_document(name, projeto.clone(), bytes).await? };
    let id = s(&v, "id").to_string();
    if id.is_empty() {
        return Err("Resposta de upload inválida".into());
    }
    let detalhe = match &projeto {
        Some(p) => format!("/documents/{id}?project_id={p}"),
        None => format!("/documents/{id}"),
    };
    // Transcrever leva mais que extrair texto: até 10 minutos.
    let tentativas = if classe == "audio" { 600 } else { 120 };
    for tentativa in 0..=tentativas {
        match s(&v, "status") {
            "ready" => return Ok(json!({"id": id, "name": s(&v, "name"), "kind": classe})),
            "error" if classe == "audio" => return Err(format!("Não foi possível transcrever o áudio: {}", s(&v, "error"))),
            // o núcleo marca a falha de extração como `error` (`documents::rodar`)
            "error" | "failed" => return Err("Não foi possível extrair o documento".into()),
            _ => {}
        }
        if tentativa == tentativas {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        v = api.get(&detalhe).await?;
    }
    Err("O anexo ainda está sendo processado. Tente anexá-lo novamente em instantes.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classe_pela_extensao_e_imagem_pela_assinatura() {
        assert_eq!(classe("pdf").map(|c| c.0), Some("documento"));
        assert_eq!(classe("webp").map(|c| c.0), Some("imagem"));
        assert_eq!(classe("opus").map(|c| c.0), Some("audio"));
        assert!(classe("exe").is_none());
        assert!(e_imagem(&[0xFF, 0xD8, 0xFF, 0x00]));
        assert!(!e_imagem(b"MZ\x90\x00 nao sou imagem"));
    }

    #[test]
    fn ler_recusa_imagem_falsa_e_tipo_desconhecido() {
        let dir = tempfile::tempdir().unwrap();
        let falsa = dir.path().join("foto.png");
        std::fs::write(&falsa, b"isto nao e png").unwrap();
        assert!(ler(&falsa).unwrap_err().contains("imagem"));
        let exe = dir.path().join("x.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert!(ler(&exe).is_err());
        let nota = dir.path().join("nota.md");
        std::fs::write(&nota, b"# oi").unwrap();
        assert_eq!(ler(&nota).unwrap().2, "documento");
    }
}
