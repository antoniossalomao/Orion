//! F25.06 — Comprimir PDF sem programa externo.
//!
//! Lê o PDF com `lopdf`, regrava as imagens grandes como JPEG (e reduz as que passam de
//! [`LADO_MAX`] pixels), comprime os fluxos que estavam sem compressão, tira os objetos que nada
//! usa e grava com fluxos de objetos. O original nunca é tocado: o resultado vai para outro arquivo
//! e só é gravado se ficou menor de verdade. PDF com senha não é aberto.

use lopdf::{Document, Object, ObjectId, SaveOptions, Stream};
use std::path::Path;

/// Maior lado de uma imagem depois de comprimir (≈ 240 dpi numa folha A4).
pub const LADO_MAX: u32 = 2000;
/// Qualidade do JPEG regravado.
pub const QUALIDADE: u8 = 70;
/// Imagem menor que isso fica como está (não vale a perda).
const MIN_BYTES_IMAGEM: usize = 30 * 1024;
/// Imagem com mais pixels que isso não é aberta (memória).
const MAX_PIXELS: u64 = 60_000_000;
/// O resultado só é gravado se ficar abaixo de 98% do original.
const GANHO_MINIMO: f64 = 0.98;

#[derive(Debug, Clone)]
pub struct Compactado {
    pub antes: u64,
    pub depois: u64,
    pub imagens: usize,
}

impl Compactado {
    pub fn resumo(&self) -> String {
        let pct = 100.0 - (self.depois as f64 * 100.0 / self.antes.max(1) as f64);
        let img = match self.imagens {
            0 => String::new(),
            1 => ", 1 imagem regravada".to_string(),
            n => format!(", {n} imagens regravadas"),
        };
        format!("de {} para {} ({pct:.0}% menor{img})", tamanho(self.antes), tamanho(self.depois))
    }
}

pub fn tamanho(b: u64) -> String {
    let b = b as f64;
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0).replace('.', ",")
    } else {
        format!("{:.0} KB", (b / 1024.0).max(1.0))
    }
}

/// Comprime `origem` e grava em `alvo`. Erro com a frase para a pessoa quando não dá ou não vale.
pub fn comprimir(origem: &Path, alvo: &Path) -> Result<Compactado, String> {
    let bytes = std::fs::read(origem).map_err(|_| "não consegui ler o PDF".to_string())?;
    let antes = bytes.len() as u64;
    let mut doc = Document::load_mem(&bytes).map_err(|_| "não consegui abrir esse PDF (arquivo danificado ou fora do padrão)".to_string())?;
    drop(bytes);
    // o lopdf abre sozinho PDF com senha de dono e senha de usuário vazia e tira o `/Encrypt` do trailer:
    // só `was_encrypted` ainda sabe que ele era protegido (restrições de impressão e cópia)
    if doc.was_encrypted() || doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err("o PDF tem senha; não mexo em PDF protegido".into());
    }
    let ids: Vec<ObjectId> = doc.objects.iter().filter(|(_, o)| e_imagem(o)).map(|(id, _)| *id).collect();
    let mut imagens = 0;
    for id in ids {
        let componentes = match doc.get_object(id) {
            Ok(Object::Stream(s)) => componentes(&doc, s),
            _ => None,
        };
        let Some(n) = componentes else { continue };
        if let Ok(Object::Stream(s)) = doc.get_object_mut(id) {
            if regravar_imagem(s, n) {
                imagens += 1;
            }
        }
    }
    doc.prune_objects();
    doc.compress();
    if doc.version.as_str() < "1.5" {
        doc.version = "1.5".into(); // fluxos de objetos pedem PDF 1.5
    }
    let mut saida = Vec::new();
    let opcoes = SaveOptions::builder().use_object_streams(true).use_xref_streams(true).compression_level(9).build();
    doc.save_with_options(&mut saida, opcoes).map_err(|_| "não consegui montar o PDF comprimido".to_string())?;
    let depois = saida.len() as u64;
    if depois as f64 >= antes as f64 * GANHO_MINIMO {
        return Err(format!("esse PDF já está compacto ({}); nada foi gravado", tamanho(antes)));
    }
    // confere que o resultado abre antes de entregar
    Document::load_mem(&saida).map_err(|_| "o PDF comprimido não abriu; nada foi gravado".to_string())?;
    std::fs::write(alvo, &saida).map_err(|e| format!("não consegui gravar: {e}"))?;
    Ok(Compactado { antes, depois, imagens })
}

fn e_imagem(o: &Object) -> bool {
    matches!(o, Object::Stream(s) if s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image"))
}

/// 1 (cinza) ou 3 (RGB) quando a imagem pode virar JPEG sem mudar de cor; senão `None`.
fn componentes(doc: &Document, s: &Stream) -> Option<u8> {
    let d = &s.dict;
    if d.get(b"ImageMask").and_then(Object::as_bool).unwrap_or(false) || d.has(b"Decode") {
        return None;
    }
    if d.get(b"BitsPerComponent").and_then(Object::as_i64).ok()? != 8 {
        return None;
    }
    let cs = doc.dereference(d.get(b"ColorSpace").ok()?).ok()?.1;
    match cs {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.len() == 2 && a[0].as_name().is_ok_and(|n| n == b"ICCBased") => {
            let perfil = doc.dereference(&a[1]).ok()?.1.as_stream().ok()?;
            match perfil.dict.get(b"N").and_then(Object::as_i64).ok()? {
                3 => Some(3),
                1 => Some(1),
                _ => None,
            }
        }
        _ => None,
    }
}

fn regravar_imagem(s: &mut Stream, n: u8) -> bool {
    if s.content.len() < MIN_BYTES_IMAGEM {
        return false;
    }
    let (Ok(w), Ok(h)) = (s.dict.get(b"Width").and_then(Object::as_i64), s.dict.get(b"Height").and_then(Object::as_i64)) else { return false };
    if w <= 0 || h <= 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return false;
    }
    let (w, h) = (w as u32, h as u32);
    let filtros: Vec<Vec<u8>> = match s.filters() {
        Ok(f) => f.iter().map(|x| x.to_vec()).collect(),
        Err(_) => vec![],
    };
    let jpeg = filtros.len() == 1 && filtros[0] == b"DCTDecode";
    let img = if jpeg {
        match image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg) {
            Ok(i) if i.width() == w && i.height() == h => i,
            _ => return false,
        }
    } else {
        if filtros.iter().any(|f| f != b"FlateDecode") {
            return false;
        }
        let esperado = w as usize * h as usize * n as usize;
        let Ok(px) = s.get_plain_content_with_limit(esperado + 16) else { return false };
        if px.len() != esperado {
            return false;
        }
        let i = if n == 3 { image::RgbImage::from_raw(w, h, px).map(image::DynamicImage::ImageRgb8) } else { image::GrayImage::from_raw(w, h, px).map(image::DynamicImage::ImageLuma8) };
        let Some(i) = i else { return false };
        i
    };
    // com máscara de transparência, o tamanho fica igual ao da máscara
    let reduzir = w.max(h) > LADO_MAX && !s.dict.has(b"SMask") && !s.dict.has(b"Mask");
    let img = if reduzir {
        let f = LADO_MAX as f64 / w.max(h) as f64;
        img.resize_exact(((w as f64 * f).round() as u32).max(1), ((h as f64 * f).round() as u32).max(1), image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let img = if n == 3 { image::DynamicImage::ImageRgb8(img.to_rgb8()) } else { image::DynamicImage::ImageLuma8(img.to_luma8()) };
    let mut novo = Vec::new();
    if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut novo, QUALIDADE).encode_image(&img).is_err() {
        return false;
    }
    // só troca se ganhar pelo menos 10%
    if novo.len() as f64 > s.content.len() as f64 * 0.9 {
        return false;
    }
    s.dict.remove(b"DecodeParms");
    s.dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
    s.dict.set("Width", img.width() as i64);
    s.dict.set("Height", img.height() as i64);
    s.set_content(novo);
    s.allows_compression = false;
    true
}
