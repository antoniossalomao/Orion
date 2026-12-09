//! Foto de perfil: PNG, JPEG ou WebP de até 10 MB, reduzida a 256 px e guardada ao lado dos dados do app.
//! A imagem só é lida do arquivo que a pessoa escolheu e nunca sai do computador.

use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 10 * 1024 * 1024;
const LADO: u32 = 256;

fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("Orion"))
}

fn atuais(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "png") && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("avatar-")))
        .collect();
    v.sort();
    v
}

/// A foto atual, se houver. O nome muda a cada troca para o cache de imagens não mostrar a antiga.
pub fn load() -> Option<PathBuf> {
    atuais(&dir()?).pop()
}

/// Valida (formato, tamanho e conteúdo), reduz e guarda. Devolve o caminho da nova foto.
pub fn save_from(origem: &Path) -> Result<PathBuf, String> {
    let ext = origem.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        return Err("Use uma imagem PNG, JPEG ou WebP".into());
    }
    let meta = std::fs::metadata(origem).map_err(|_| "Não foi possível abrir a imagem".to_string())?;
    if meta.len() > MAX_BYTES {
        return Err("A imagem passa de 10 MB".into());
    }
    let img = image::open(origem).map_err(|_| "Não foi possível ler a imagem".to_string())?;
    let img = img.resize_to_fill(LADO, LADO, image::imageops::FilterType::Lanczos3);
    let dir = dir().ok_or_else(|| "Sem pasta de dados do app".to_string())?;
    std::fs::create_dir_all(&dir).map_err(|_| "Não foi possível guardar a foto".to_string())?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let destino = dir.join(format!("avatar-{nanos}.png"));
    let tmp = destino.with_extension("tmp");
    img.save_with_format(&tmp, image::ImageFormat::Png).map_err(|_| "Não foi possível guardar a foto".to_string())?;
    std::fs::rename(&tmp, &destino).map_err(|_| "Não foi possível guardar a foto".to_string())?;
    for velho in atuais(&dir).into_iter().filter(|p| *p != destino) {
        let _ = std::fs::remove_file(velho);
    }
    Ok(destino)
}

/// Apaga a foto guardada.
pub fn remove() {
    if let Some(dir) = dir() {
        for p in atuais(&dir) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Seletor nativo de imagem (Windows). Fora dele, a pessoa digita o caminho em outro lugar: aqui só avisa.
pub fn choose() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='Escolher foto de perfil'; $d.Filter='Imagens (*.png;*.jpg;*.jpeg;*.webp)|*.png;*.jpg;*.jpeg;*.webp'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}";
        let output = crate::onboarding::system_command("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-STA", "-Command", script])
            .output()
            .map_err(|_| "Não foi possível abrir o seletor de imagens".to_string())?;
        if !output.status.success() {
            return Err("Não foi possível abrir o seletor de imagens".into());
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().trim_start_matches('\u{feff}').to_string();
        Ok(if path.is_empty() { None } else { Some(path) })
    }
    #[cfg(not(windows))]
    {
        Err("O seletor de imagens está disponível no Windows".into())
    }
}
