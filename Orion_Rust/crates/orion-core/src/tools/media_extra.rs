//! Ferramentas de PDF, imagem, áudio, vídeo e gravação de tela da F25.
//!
//! Tudo grava arquivo novo e nunca sobrescreve: o original fica intacto e, se o nome já existe,
//! vem "nome (2)". PDF é do próprio Orion (lopdf); imagem, do crate `image`; áudio, vídeo e a
//! gravação de tela usam o `ffmpeg` quando ele está instalado (o Orion não instala programas).
//! Caminho absoluto é obrigatório, então um nome que começa com `-` nunca chega ao ffmpeg como
//! opção, e os tempos de corte passam por um formato fechado (REGRAS.md: o que o modelo escreve
//! nunca vira comando para o computador). Gravar a tela é execução e pede confirmação; o vídeo
//! fica só no computador (REGRAS.md: tela e imagem só saem do computador com aval).

use super::registry::{obj, Tool};
use crate::util::{env_limpo, expanduser, which};
use image::{DynamicImage, GenericImageView, ImageFormat};
use lopdf::{Document, Object, ObjectId};
use parking_lot::Mutex;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

/// Maior PDF aceito (cada um).
pub const MAX_PDF: u64 = 300 * 1024 * 1024;
/// PDFs por junção.
pub const MAX_JUNTAR: usize = 50;
/// Imagens por lote.
pub const MAX_IMAGENS: usize = 500;
/// Maior gravação de tela.
pub const MAX_GRAVACAO_S: i64 = 600;

fn erro(e: impl Into<String>) -> Value {
    json!({"ok": false, "erro": e.into()})
}

fn caminho_abs(a: &super::registry::Args, k: &str) -> Result<PathBuf, String> {
    let p = expanduser(&a.s(k).map_err(|_| format!("informe '{k}'"))?);
    if !p.is_absolute() {
        return Err(format!("'{k}' precisa ser um caminho completo"));
    }
    Ok(p)
}

fn extensao(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// O caminho, ou "nome (2).ext" se já existe: nunca sobrescreve.
pub fn livre(p: PathBuf) -> PathBuf {
    if !p.exists() {
        return p;
    }
    let pai = p.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..10_000).map(|i| pai.join(format!("{stem} ({i}){ext}"))).find(|c| !c.exists()).unwrap_or(p)
}

fn gravar_novo(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = std::fs::File::create_new(p).map_err(|e| format!("não consegui criar {}: {:?}", p.display(), e.kind()))?;
    f.write_all(bytes).map_err(|e| format!("não consegui gravar: {:?}", e.kind()))
}

// =====================================================================================
// PDF
// =====================================================================================

/// Páginas de "1-3, 5, 8-" (8 até o fim) dentro de `1..=total`, em ordem e sem repetir.
pub fn paginas(texto: &str, total: u32) -> Result<Vec<u32>, String> {
    let mut out = BTreeSet::new();
    for parte in texto.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match parte.split_once('-') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (parte, parte),
        };
        let ini: u32 = a.parse().map_err(|_| format!("página inválida: '{parte}'"))?;
        let fim: u32 = if b.is_empty() { total } else { b.parse().map_err(|_| format!("página inválida: '{parte}'"))? };
        if ini == 0 || fim < ini || fim > total {
            return Err(format!("'{parte}' fora do documento (1 a {total})"));
        }
        out.extend(ini..=fim);
    }
    if out.is_empty() {
        return Err("informe as páginas, por exemplo '1-3, 5'".into());
    }
    Ok(out.into_iter().collect())
}

fn abrir_pdf(p: &Path) -> Result<Document, String> {
    if extensao(p) != "pdf" {
        return Err(format!("{} não é PDF", p.display()));
    }
    let tamanho = std::fs::metadata(p).map_err(|_| format!("não achei {}", p.display()))?.len();
    if tamanho > MAX_PDF {
        return Err("PDF acima de 300 MB".into());
    }
    let doc = Document::load(p).map_err(|_| format!("não consegui abrir {} (danificado ou fora do padrão)", p.display()))?;
    if doc.is_encrypted() {
        return Err(format!("{} tem senha: tire a senha antes", p.display()));
    }
    Ok(doc)
}

fn salvar_pdf(mut doc: Document, destino: &Path) -> Result<PathBuf, String> {
    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    let mut bytes = vec![];
    doc.save_to(&mut bytes).map_err(|_| "não consegui montar o PDF".to_string())?;
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai).map_err(|e| format!("não consegui criar a pasta: {:?}", e.kind()))?;
    }
    let destino = livre(destino.to_path_buf());
    gravar_novo(&destino, &bytes)?;
    Ok(destino)
}

/// Atributos que uma página herda da árvore e precisa levar consigo ao mudar de documento.
const HERDADOS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

fn pagina_completa(doc: &Document, id: ObjectId) -> Option<lopdf::Dictionary> {
    let mut d = doc.get_object(id).ok()?.as_dict().ok()?.clone();
    let mut pai = d.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    let mut passos = 0;
    while let Some(pid) = pai {
        passos += 1;
        if passos > 64 {
            break;
        }
        let Some(pd) = doc.get_object(pid).ok().and_then(|o| o.as_dict().ok()) else { break };
        for k in HERDADOS {
            if !d.has(k) {
                if let Ok(v) = pd.get(k) {
                    d.set(k.to_vec(), v.clone());
                }
            }
        }
        pai = pd.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    Some(d)
}

/// Junta PDFs na ordem dada: cada documento é renumerado e as páginas (com o que herdavam da
/// árvore) passam a filhas de uma árvore nova.
pub fn juntar_pdfs(arquivos: &[PathBuf]) -> Result<Document, String> {
    let mut max_id = 1;
    let mut paginas_todas: Vec<(ObjectId, lopdf::Dictionary)> = vec![];
    let mut saida = Document::with_version("1.7");
    for p in arquivos {
        let mut doc = abrir_pdf(p)?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;
        let ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        let mut ids_paginas = HashSet::new();
        for id in ids {
            if let Some(d) = pagina_completa(&doc, id) {
                paginas_todas.push((id, d));
                ids_paginas.insert(id);
            }
        }
        for (id, o) in doc.objects {
            let tipo = o.type_name().unwrap_or(b"");
            // catálogo, árvores de páginas e sumário de cada documento ficam para trás
            if ids_paginas.contains(&id) || matches!(tipo, b"Catalog" | b"Pages" | b"Outlines" | b"Outline") {
                continue;
            }
            saida.objects.insert(id, o);
        }
    }
    if paginas_todas.is_empty() {
        return Err("nenhuma página para juntar".into());
    }
    let pages_id = (max_id, 0);
    let catalogo_id = (max_id + 1, 0);
    let mut kids = vec![];
    for (id, mut d) in paginas_todas {
        d.set("Parent", pages_id);
        saida.objects.insert(id, Object::Dictionary(d));
        kids.push(Object::Reference(id));
    }
    let n = kids.len() as i64;
    saida.objects.insert(pages_id, Object::Dictionary(lopdf::dictionary! {"Type" => "Pages", "Kids" => kids, "Count" => n}));
    saida.objects.insert(catalogo_id, Object::Dictionary(lopdf::dictionary! {"Type" => "Catalog", "Pages" => pages_id}));
    saida.trailer.set("Root", catalogo_id);
    saida.max_id = max_id + 1;
    Ok(saida)
}

fn so_paginas(mut doc: Document, manter: &[u32]) -> Document {
    let total = doc.get_pages().len() as u32;
    let manter: HashSet<u32> = manter.iter().copied().collect();
    let tirar: Vec<u32> = (1..=total).filter(|p| !manter.contains(p)).collect();
    doc.delete_pages(&tirar);
    doc
}

fn girar(doc: &mut Document, quais: &[u32], graus: i64) -> Result<(), String> {
    let mapa = doc.get_pages();
    for n in quais {
        let id = *mapa.get(n).ok_or("página fora do documento")?;
        let atual = pagina_completa(doc, id).and_then(|d| d.get(b"Rotate").ok().and_then(|r| r.as_i64().ok())).unwrap_or(0);
        let d = doc.get_object_mut(id).and_then(|o| o.as_dict_mut()).map_err(|_| "página danificada")?;
        d.set("Rotate", (atual + graus).rem_euclid(360));
    }
    Ok(())
}

pub const ACOES_PDF: [&str; 5] = ["juntar", "extrair_paginas", "remover_paginas", "dividir", "girar"];

fn pdf(a: &super::registry::Args) -> Result<Value, String> {
    let acao = a.s("acao").map_err(|_| "informe 'acao'")?;
    let origem = caminho_abs(a, "path")?;
    let doc = abrir_pdf(&origem)?;
    let total = doc.get_pages().len() as u32;
    let destino = caminho_abs(a, "destino")?;
    let stem = origem.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "documento".into());
    let arquivo_de_saida = |sufixo: &str| -> PathBuf {
        if extensao(&destino) == "pdf" {
            destino.clone()
        } else {
            destino.join(format!("{stem} {sufixo}.pdf"))
        }
    };
    let feito = |p: PathBuf, paginas: usize| json!({"ok": true, "path": p.display().to_string(), "paginas": paginas});
    match acao.as_str() {
        "juntar" => {
            // os outros PDFs vêm pelo nome, da mesma pasta do primeiro: a política conferiu essa pasta
            let pasta = origem.parent().ok_or("caminho sem pasta")?.to_path_buf();
            let mut lista = vec![origem.clone()];
            for n in a.list_s("outros") {
                if n.contains(['/', '\\']) || n == ".." || n.trim().is_empty() {
                    return Err(format!("'{n}': em 'outros' vai só o nome do arquivo, da mesma pasta do primeiro"));
                }
                lista.push(pasta.join(n.trim()));
            }
            if lista.len() < 2 || lista.len() > MAX_JUNTAR {
                return Err(format!("junte de 2 a {MAX_JUNTAR} PDFs"));
            }
            let doc = juntar_pdfs(&lista)?;
            let n = doc.get_pages().len();
            Ok(feito(salvar_pdf(doc, &arquivo_de_saida("(juntado)"))?, n))
        }
        "extrair_paginas" | "remover_paginas" => {
            let sel = paginas(&a.s_or("paginas", ""), total)?;
            let manter: Vec<u32> = if acao == "extrair_paginas" { sel } else { (1..=total).filter(|p| !sel.contains(p)).collect() };
            if manter.is_empty() {
                return Err("não sobraria nenhuma página".into());
            }
            let n = manter.len();
            Ok(feito(salvar_pdf(so_paginas(doc, &manter), &arquivo_de_saida(if acao == "extrair_paginas" { "(páginas)" } else { "(editado)" }))?, n))
        }
        "dividir" => {
            if extensao(&destino) == "pdf" {
                return Err("para dividir, o destino é uma pasta".into());
            }
            let por = a.i_or("paginas_por_arquivo", 1).map_err(|_| "paginas_por_arquivo inválido")?.clamp(1, total.max(1) as i64) as u32;
            if total / por > 500 {
                return Err("dividiria em mais de 500 arquivos".into());
            }
            std::fs::create_dir_all(&destino).map_err(|e| format!("não consegui criar a pasta: {:?}", e.kind()))?;
            let mut arquivos = vec![];
            let mut ini = 1;
            while ini <= total {
                let fim = (ini + por - 1).min(total);
                let parte = so_paginas(abrir_pdf(&origem)?, &(ini..=fim).collect::<Vec<_>>());
                let nome = if ini == fim { format!("{stem} p{ini}.pdf") } else { format!("{stem} p{ini}-{fim}.pdf") };
                arquivos.push(salvar_pdf(parte, &destino.join(nome))?.display().to_string());
                ini = fim + 1;
            }
            Ok(json!({"ok": true, "arquivos": arquivos}))
        }
        "girar" => {
            let graus = a.i_or("graus", 90).map_err(|_| "graus inválido")?;
            if ![90, 180, 270, -90].contains(&graus) {
                return Err("gire 90, 180 ou 270 graus".into());
            }
            let quais = match a.opt_s("paginas").filter(|s| !s.trim().is_empty()) {
                Some(s) => paginas(&s, total)?,
                None => (1..=total).collect(),
            };
            let mut doc = doc;
            girar(&mut doc, &quais, graus)?;
            Ok(feito(salvar_pdf(doc, &arquivo_de_saida("(girado)"))?, total as usize))
        }
        outra => Err(format!("ação desconhecida: {outra}")),
    }
}

fn pdf_tool() -> Tool {
    Tool::sync(
        "editar_pdf",
        "Edita PDFs sem programa externo, sempre gravando um arquivo novo (o original fica): 'juntar' (o 'path' e os 'outros', nomes de arquivos da mesma pasta, na ordem), 'extrair_paginas' e 'remover_paginas' ('1-3, 5, 8-'), 'dividir' (um arquivo a cada 'paginas_por_arquivo', numa pasta) e 'girar' (90, 180 ou 270 graus, em todas ou nas páginas pedidas). PDF com senha fica de fora. Para texto, use 'ler_documento'; para deixar menor, 'converter_arquivo' com 'comprimir'.",
        obj(
            json!({
                "acao": {"type": "string", "enum": ACOES_PDF},
                "path": {"type": "string", "description": "caminho completo do PDF (o primeiro, ao juntar)"},
                "destino": {"type": "string", "description": "arquivo .pdf a criar ou a pasta onde gravar"},
                "outros": {"type": "array", "items": {"type": "string"}, "description": "ao juntar: nomes dos outros PDFs, da mesma pasta, na ordem"},
                "paginas": {"type": "string", "description": "ex.: '1-3, 5, 8-'"},
                "paginas_por_arquivo": {"type": "integer"},
                "graus": {"type": "integer", "enum": [90, 180, 270]},
            }),
            &["acao", "path", "destino"],
        ),
        |a| Ok(pdf(&a).unwrap_or_else(erro)),
    )
}

// =====================================================================================
// Imagem
// =====================================================================================

pub const ACOES_IMAGEM: [&str; 5] = ["redimensionar", "comprimir", "girar", "espelhar", "recortar"];
const EXT_IMAGEM: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Medida nova cabendo em `largura` x `altura` (0 = livre), sem distorcer e sem aumentar.
pub fn caber(w: u32, h: u32, largura: u32, altura: u32) -> (u32, u32) {
    let fx = if largura == 0 { f64::INFINITY } else { largura as f64 / w as f64 };
    let fy = if altura == 0 { f64::INFINITY } else { altura as f64 / h as f64 };
    let f = fx.min(fy).min(1.0);
    if !f.is_finite() {
        return (w, h);
    }
    (((w as f64 * f).round() as u32).max(1), ((h as f64 * f).round() as u32).max(1))
}

#[derive(Debug, Clone, Default)]
pub struct OpImagem {
    pub acao: String,
    pub largura: u32,
    pub altura: u32,
    pub qualidade: u8,
    pub graus: i64,
    pub direcao: String,
    pub x: u32,
    pub y: u32,
}

pub fn aplicar_imagem(img: DynamicImage, op: &OpImagem) -> Result<DynamicImage, String> {
    let (w, h) = img.dimensions();
    Ok(match op.acao.as_str() {
        "redimensionar" => {
            if op.largura == 0 && op.altura == 0 {
                return Err("informe 'largura' e/ou 'altura'".into());
            }
            let (nw, nh) = caber(w, h, op.largura, op.altura);
            img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3)
        }
        "comprimir" => img,
        "girar" => match op.graus.rem_euclid(360) {
            90 => img.rotate90(),
            180 => img.rotate180(),
            270 => img.rotate270(),
            _ => return Err("gire 90, 180 ou 270 graus".into()),
        },
        "espelhar" => {
            if op.direcao == "vertical" {
                img.flipv()
            } else {
                img.fliph()
            }
        }
        "recortar" => {
            if op.largura == 0 || op.altura == 0 || op.x.saturating_add(op.largura) > w || op.y.saturating_add(op.altura) > h {
                return Err(format!("o recorte precisa caber na imagem ({w}x{h})"));
            }
            img.crop_imm(op.x, op.y, op.largura, op.altura)
        }
        outra => return Err(format!("ação desconhecida: {outra}")),
    })
}

fn gravar_imagem(img: &DynamicImage, destino: &Path, qualidade: u8) -> Result<PathBuf, String> {
    let destino = livre(destino.to_path_buf());
    let mut bytes = std::io::Cursor::new(vec![]);
    match extensao(&destino).as_str() {
        "jpg" | "jpeg" => {
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, qualidade.clamp(30, 95));
            img.to_rgb8().write_with_encoder(enc).map_err(|e| e.to_string())?;
        }
        "png" => img.write_to(&mut bytes, ImageFormat::Png).map_err(|e| e.to_string())?,
        "webp" => img.to_rgba8().write_to(&mut bytes, ImageFormat::WebP).map_err(|e| e.to_string())?,
        _ => return Err("formato de saída: png, jpg ou webp".into()),
    }
    gravar_novo(&destino, bytes.get_ref())?;
    Ok(destino)
}

fn imagem(a: &super::registry::Args) -> Result<Value, String> {
    let origem = caminho_abs(a, "path")?;
    let destino = caminho_abs(a, "destino")?;
    let op = OpImagem {
        acao: a.s("acao").map_err(|_| "informe 'acao'")?,
        largura: a.i_or("largura", 0).map_err(|_| "largura inválida")?.clamp(0, 20_000) as u32,
        altura: a.i_or("altura", 0).map_err(|_| "altura inválida")?.clamp(0, 20_000) as u32,
        qualidade: a.i_or("qualidade", 75).map_err(|_| "qualidade inválida")?.clamp(30, 95) as u8,
        graus: a.i_or("graus", 90).map_err(|_| "graus inválido")?,
        direcao: a.s_or("direcao", "horizontal"),
        x: a.i_or("x", 0).map_err(|_| "x inválido")?.clamp(0, 20_000) as u32,
        y: a.i_or("y", 0).map_err(|_| "y inválido")?.clamp(0, 20_000) as u32,
    };
    let lista: Vec<PathBuf> = if origem.is_dir() {
        let mut l: Vec<PathBuf> = std::fs::read_dir(&origem).map_err(|e| format!("{:?}", e.kind()))?.flatten().map(|e| e.path()).filter(|p| p.is_file() && EXT_IMAGEM.contains(&extensao(p).as_str())).collect();
        l.sort();
        if l.len() > MAX_IMAGENS {
            return Err(format!("são {} imagens; o limite por lote é {MAX_IMAGENS}", l.len()));
        }
        l
    } else {
        vec![origem.clone()]
    };
    if lista.is_empty() {
        return Err("nenhuma imagem png, jpg ou webp".into());
    }
    std::fs::create_dir_all(&destino).map_err(|e| format!("não consegui criar a pasta: {:?}", e.kind()))?;
    let formato = a.opt_s("formato").map(|f| f.trim().trim_start_matches('.').to_lowercase()).filter(|f| !f.is_empty());
    let mut feitos = vec![];
    let mut falhas = vec![];
    for p in &lista {
        let r = (|| {
            let img = image::open(p).map_err(|_| format!("não consegui abrir {}", p.display()))?;
            let nova = aplicar_imagem(img, &op)?;
            let ext = formato.clone().unwrap_or_else(|| if op.acao == "comprimir" { "jpg".into() } else { extensao(p) });
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            gravar_imagem(&nova, &destino.join(format!("{stem}.{ext}")), op.qualidade)
        })();
        match r {
            Ok(p) => feitos.push(p.display().to_string()),
            Err(e) => falhas.push(e),
        }
    }
    Ok(json!({"ok": !feitos.is_empty(), "gravadas": feitos.len(), "arquivos": feitos.iter().take(50).collect::<Vec<_>>(), "falhas": falhas.iter().take(10).collect::<Vec<_>>()}))
}

fn imagem_tool() -> Tool {
    Tool::sync(
        "editar_imagem",
        "Edita uma imagem ou todas as imagens soltas de uma pasta (png, jpg, webp), gravando cópias novas na pasta 'destino' (nunca sobrescreve): 'redimensionar' (cabe em 'largura'/'altura' sem distorcer nem aumentar), 'comprimir' (JPEG com 'qualidade' 30 a 95), 'girar' (90, 180, 270), 'espelhar' ('horizontal' ou 'vertical') e 'recortar' (x, y, largura, altura). 'formato' troca a extensão (png, jpg, webp).",
        obj(
            json!({
                "acao": {"type": "string", "enum": ACOES_IMAGEM},
                "path": {"type": "string", "description": "imagem ou pasta, caminho completo"},
                "destino": {"type": "string", "description": "pasta onde gravar as cópias"},
                "largura": {"type": "integer"},
                "altura": {"type": "integer"},
                "qualidade": {"type": "integer"},
                "graus": {"type": "integer", "enum": [90, 180, 270]},
                "direcao": {"type": "string", "enum": ["horizontal", "vertical"]},
                "x": {"type": "integer"},
                "y": {"type": "integer"},
                "formato": {"type": "string", "enum": ["png", "jpg", "webp"]},
            }),
            &["acao", "path", "destino"],
        ),
        |a| Ok(imagem(&a).unwrap_or_else(erro)),
    )
}

// =====================================================================================
// Áudio e vídeo (ffmpeg)
// =====================================================================================

pub const ACOES_MIDIA: [&str; 4] = ["cortar", "extrair_audio", "comprimir_video", "gif"];
static TEMPO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,2}:)?(\d{1,2}:)?\d{1,5}(\.\d{1,3})?$").unwrap());

/// Tempo do corte no formato do ffmpeg: segundos ("90", "12.5") ou "MM:SS" / "HH:MM:SS".
pub fn tempo_valido(t: &str) -> Option<String> {
    let t = t.trim();
    TEMPO.is_match(t).then(|| t.to_string())
}

fn ffmpeg() -> Result<String, String> {
    which("ffmpeg").map(|p| p.to_string_lossy().into_owned()).ok_or_else(|| "falta o ffmpeg (instale e deixe no PATH; o Orion não instala programas)".into())
}

/// argv do ffmpeg para cada ação; `entrada` e `saida` são caminhos absolutos.
pub fn argv_midia(exe: &str, acao: &str, entrada: &Path, saida: &Path, inicio: Option<&str>, fim: Option<&str>) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = vec![exe.into(), "-hide_banner".into(), "-nostdin".into(), "-n".into(), "-loglevel".into(), "error".into()];
    if let Some(i) = inicio {
        v.extend(["-ss".into(), i.into()]);
    }
    if let Some(f) = fim {
        v.extend(["-to".into(), f.into()]);
    }
    v.extend(["-i".into(), entrada.to_string_lossy().into_owned()]);
    match acao {
        "cortar" => v.extend(["-c".into(), "copy".into()]),
        "extrair_audio" => v.extend(["-vn".into(), "-c:a".into(), "libmp3lame".into(), "-q:a".into(), "2".into()]),
        "comprimir_video" => v.extend(
            ["-c:v", "libx264", "-preset", "medium", "-crf", "28", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"].iter().map(|s| s.to_string()),
        ),
        "gif" => v.extend(["-vf".into(), "fps=12,scale=480:-1:flags=lanczos".into(), "-loop".into(), "0".into()]),
        outra => return Err(format!("ação desconhecida: {outra}")),
    }
    v.push(saida.to_string_lossy().into_owned());
    Ok(v)
}

fn midia(a: &super::registry::Args) -> Result<Value, String> {
    let acao = a.s("acao").map_err(|_| "informe 'acao'")?;
    let origem = caminho_abs(a, "path")?;
    if !origem.is_file() {
        return Err("arquivo não encontrado".into());
    }
    let exe = ffmpeg()?;
    let destino = caminho_abs(a, "destino")?;
    let inicio = match a.opt_s("inicio").filter(|s| !s.trim().is_empty()) {
        Some(t) => Some(tempo_valido(&t).ok_or("'inicio' no formato 90, 1:30 ou 00:01:30")?),
        None => None,
    };
    let fim = match a.opt_s("fim").filter(|s| !s.trim().is_empty()) {
        Some(t) => Some(tempo_valido(&t).ok_or("'fim' no formato 90, 1:30 ou 00:01:30")?),
        None => None,
    };
    if acao == "cortar" && inicio.is_none() && fim.is_none() {
        return Err("informe 'inicio' e/ou 'fim'".into());
    }
    if acao == "gif" && fim.is_none() {
        return Err("para o GIF, informe 'fim' (até uns 15 s depois do início)".into());
    }
    let stem = origem.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "midia".into());
    let ext = match acao.as_str() {
        "extrair_audio" => "mp3".to_string(),
        "comprimir_video" => "mp4".to_string(),
        "gif" => "gif".to_string(),
        _ => extensao(&origem),
    };
    let sufixo = match acao.as_str() {
        "cortar" => "(trecho)",
        "comprimir_video" => "(menor)",
        _ => "",
    };
    std::fs::create_dir_all(&destino).map_err(|e| format!("não consegui criar a pasta: {:?}", e.kind()))?;
    let nome = if sufixo.is_empty() { format!("{stem}.{ext}") } else { format!("{stem} {sufixo}.{ext}") };
    let saida = livre(destino.join(nome));
    let argv = argv_midia(&exe, &acao, &origem, &saida, inicio.as_deref(), fim.as_deref())?;
    let r = crate::util::rodar(&argv, None, Duration::from_secs(1800), Some(env_limpo())).map_err(|e| match e {
        crate::util::ErroProcesso::Tempo => "o ffmpeg passou de 30 minutos".to_string(),
        crate::util::ErroProcesso::Io(e) => format!("o ffmpeg falhou: {:?}", e.kind()),
    })?;
    if r.codigo != Some(0) || !saida.exists() {
        let _ = std::fs::remove_file(&saida);
        return Err(format!("o ffmpeg falhou: {}", String::from_utf8_lossy(&r.stderr).trim().chars().take(300).collect::<String>()));
    }
    let antes = std::fs::metadata(&origem).map(|m| m.len()).unwrap_or(0);
    let depois = std::fs::metadata(&saida).map(|m| m.len()).unwrap_or(0);
    Ok(json!({"ok": true, "path": saida.display().to_string(), "mb_antes": (antes as f64 / 1_048_576.0 * 10.0).round() / 10.0, "mb_depois": (depois as f64 / 1_048_576.0 * 10.0).round() / 10.0}))
}

fn midia_tool() -> Tool {
    Tool::sync(
        "editar_midia",
        "Áudio e vídeo pelo ffmpeg (se instalado), sempre gravando arquivo novo na pasta 'destino': 'cortar' um trecho ('inicio' e/ou 'fim', como 90, 1:30 ou 00:01:30), 'extrair_audio' (mp3), 'comprimir_video' (mp4 menor), e 'gif' de um trecho. Para trocar de formato, use 'converter_arquivo'.",
        obj(
            json!({
                "acao": {"type": "string", "enum": ACOES_MIDIA},
                "path": {"type": "string", "description": "caminho completo do áudio ou vídeo"},
                "destino": {"type": "string", "description": "pasta onde gravar"},
                "inicio": {"type": "string"},
                "fim": {"type": "string"},
            }),
            &["acao", "path", "destino"],
        ),
        |a| Ok(midia(&a).unwrap_or_else(erro)),
    )
}

// =====================================================================================
// Gravação de tela
// =====================================================================================

struct Gravacao {
    arquivo: PathBuf,
    inicio: std::time::Instant,
    segundos: i64,
    filho: std::sync::Arc<Mutex<Option<std::process::Child>>>,
}

static GRAVANDO: Mutex<Option<Gravacao>> = Mutex::new(None);

/// argv do ffmpeg que grava a tela inteira por `segundos` (sem áudio).
pub fn argv_gravacao(exe: &str, segundos: i64, saida: &Path, windows: bool, display: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![exe.into(), "-hide_banner".into(), "-loglevel".into(), "error".into(), "-n".into()];
    if windows {
        v.extend(["-f", "gdigrab", "-framerate", "15", "-i", "desktop"].iter().map(|s| s.to_string()));
    } else {
        v.extend(["-f".into(), "x11grab".into(), "-framerate".into(), "15".into(), "-i".into(), display.to_string()]);
    }
    v.extend(["-t".into(), segundos.to_string()]);
    v.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "30", "-pix_fmt", "yuv420p"].iter().map(|s| s.to_string()));
    v.push(saida.to_string_lossy().into_owned());
    v
}

fn pasta_gravacoes() -> PathBuf {
    dirs::video_dir().unwrap_or_else(crate::util::home).join("Orion")
}

fn gravar_tela(a: &super::registry::Args) -> Result<Value, String> {
    let acao = a.s_or("acao", "estado");
    let mut g = GRAVANDO.lock();
    // gravação que terminou sozinha sai do estado
    if g.as_ref().is_some_and(|x| x.filho.lock().as_mut().is_none_or(|c| c.try_wait().ok().flatten().is_some())) {
        *g = None;
    }
    match acao.as_str() {
        "estado" => Ok(match g.as_ref() {
            Some(x) => json!({"gravando": true, "arquivo": x.arquivo.display().to_string(), "faltam_s": (x.segundos - x.inicio.elapsed().as_secs() as i64).max(0)}),
            None => json!({"gravando": false}),
        }),
        "parar" => {
            let Some(x) = g.take() else { return Ok(json!({"ok": true, "gravando": false})) };
            if let Some(c) = x.filho.lock().as_mut() {
                // 'q' na entrada fecha o vídeo direito; se não sair, corta
                if let Some(entrada) = c.stdin.as_mut() {
                    let _ = entrada.write_all(b"q");
                }
                for _ in 0..30 {
                    if c.try_wait().ok().flatten().is_some() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = c.kill();
            }
            Ok(json!({"ok": true, "arquivo": x.arquivo.display().to_string()}))
        }
        "iniciar" => {
            if g.is_some() {
                return Err("já há uma gravação em andamento".into());
            }
            let segundos = a.i_or("segundos", 60).map_err(|_| "segundos inválido")?;
            if !(5..=MAX_GRAVACAO_S).contains(&segundos) {
                return Err(format!("grave de 5 a {MAX_GRAVACAO_S} segundos"));
            }
            if cfg!(target_os = "macos") {
                return Err("no macOS a gravação usa a ferramenta do próprio sistema (Cmd+Shift+5)".into());
            }
            let display = std::env::var("DISPLAY").unwrap_or_default();
            if !cfg!(windows) && display.is_empty() {
                return Err("sem tela X11 para gravar".into());
            }
            let exe = ffmpeg()?;
            let pasta = pasta_gravacoes();
            std::fs::create_dir_all(&pasta).map_err(|e| format!("não consegui criar a pasta: {:?}", e.kind()))?;
            let agora = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
            let arquivo = livre(pasta.join(format!("gravação {agora}.mp4")));
            let argv = argv_gravacao(&exe, segundos, &arquivo, cfg!(windows), &display);
            let mut cmd = std::process::Command::new(&argv[0]);
            cmd.args(&argv[1..]).env_clear().envs(env_limpo()).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // sem janela de console
            }
            let filho = cmd.spawn().map_err(|e| format!("não consegui iniciar o ffmpeg: {:?}", e.kind()))?;
            tracing::info!(target: "orion.audit", "gravacao_tela inicio segundos={segundos}");
            *g = Some(Gravacao { arquivo: arquivo.clone(), inicio: std::time::Instant::now(), segundos, filho: std::sync::Arc::new(Mutex::new(Some(filho))) });
            Ok(json!({"ok": true, "gravando": true, "arquivo": arquivo.display().to_string(), "segundos": segundos}))
        }
        outra => Err(format!("ação desconhecida: {outra}")),
    }
}

fn gravar_tool() -> Tool {
    Tool::sync(
        "gravar_tela",
        "Grava a tela inteira em vídeo (mp4, sem áudio) pelo ffmpeg, se instalado: 'iniciar' por 'segundos' (5 a 600), 'parar' antes do fim e 'estado'. O vídeo fica na pasta Vídeos/Orion e não sai do computador. Sempre pede confirmação do Antônio para começar.",
        obj(json!({"acao": {"type": "string", "enum": ["iniciar", "parar", "estado"]}, "segundos": {"type": "integer"}}), &["acao"]),
        |a| Ok(gravar_tela(&a).unwrap_or_else(erro)),
    )
}

/// As ferramentas de PDF, imagem, mídia e gravação de tela da F25.
pub fn media_extra_tools() -> Vec<Tool> {
    vec![pdf_tool(), imagem_tool(), midia_tool(), gravar_tool()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdf_de(paginas: usize, caminho: &Path) {
        let texto = (1..=paginas).map(|i| format!("Página {i}")).collect::<Vec<_>>().join("\n\x0c");
        crate::tools::documents::gerar_pdf(caminho, &texto, "teste").unwrap();
    }

    #[test]
    fn intervalos_de_paginas() {
        assert_eq!(paginas("1-3, 5", 10).unwrap(), vec![1, 2, 3, 5]);
        assert_eq!(paginas("8-", 10).unwrap(), vec![8, 9, 10]);
        assert_eq!(paginas("2,2,1", 3).unwrap(), vec![1, 2]);
        for ruim in ["0", "3-1", "11", "a", "", "1-20"] {
            assert!(paginas(ruim, 10).is_err(), "{ruim}");
        }
    }

    #[test]
    fn juntar_extrair_girar_e_dividir() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.pdf"), d.path().join("b.pdf"));
        pdf_de(1, &a);
        pdf_de(1, &b);
        let na = abrir_pdf(&a).unwrap().get_pages().len();
        let nb = abrir_pdf(&b).unwrap().get_pages().len();
        let junto = juntar_pdfs(&[a.clone(), b.clone()]).unwrap();
        let saida = salvar_pdf(junto, &d.path().join("junto.pdf")).unwrap();
        let reaberto = abrir_pdf(&saida).unwrap();
        assert_eq!(reaberto.get_pages().len(), na + nb);
        // cada página tem MediaBox (herdado ou próprio): o leitor de PDF não fica sem tamanho
        for id in reaberto.get_pages().values() {
            assert!(pagina_completa(&reaberto, *id).unwrap().has(b"MediaBox"));
        }
        // não sobrescreve
        let de_novo = salvar_pdf(juntar_pdfs(&[a.clone(), b.clone()]).unwrap(), &d.path().join("junto.pdf")).unwrap();
        assert!(de_novo.ends_with("junto (2).pdf"));
        let total = reaberto.get_pages().len() as u32;
        let so_um = salvar_pdf(so_paginas(abrir_pdf(&saida).unwrap(), &[total]), &d.path().join("ultima.pdf")).unwrap();
        assert_eq!(abrir_pdf(&so_um).unwrap().get_pages().len(), 1);
        let mut g = abrir_pdf(&a).unwrap();
        girar(&mut g, &[1], 90).unwrap();
        girar(&mut g, &[1], 270).unwrap();
        let id = g.get_pages()[&1];
        assert_eq!(pagina_completa(&g, id).unwrap().get(b"Rotate").unwrap().as_i64().unwrap(), 0);
        assert!(juntar_pdfs(&[d.path().join("nao-existe.pdf")]).is_err());
    }

    fn args(v: Value) -> super::super::registry::Args {
        super::super::registry::Args(v.as_object().unwrap().clone())
    }

    #[test]
    fn pdf_pela_ferramenta_texto_continua_legivel() {
        let d = tempfile::tempdir().unwrap();
        crate::tools::documents::gerar_pdf(&d.path().join("um.pdf"), "primeiro documento", "um").unwrap();
        crate::tools::documents::gerar_pdf(&d.path().join("dois.pdf"), "segundo documento", "dois").unwrap();
        let r = pdf(&args(json!({"acao": "juntar", "path": d.path().join("um.pdf"), "outros": ["dois.pdf"], "destino": d.path().join("saida")}))).unwrap();
        let junto = PathBuf::from(r["path"].as_str().unwrap());
        let texto = crate::tools::documents::extrair_texto(&junto).unwrap();
        assert!(texto.contains("primeiro") && texto.contains("segundo"), "{texto}");
        assert!(pdf(&args(json!({"acao": "juntar", "path": d.path().join("um.pdf"), "outros": ["../dois.pdf"], "destino": d.path()}))).is_err());
        let r = pdf(&args(json!({"acao": "dividir", "path": junto, "destino": d.path().join("partes")}))).unwrap();
        assert_eq!(r["arquivos"].as_array().unwrap().len(), 2);
        assert!(pdf(&args(json!({"acao": "remover_paginas", "path": d.path().join("um.pdf"), "paginas": "1", "destino": d.path()}))).unwrap_err().contains("nenhuma"));
        assert!(pdf(&args(json!({"acao": "girar", "path": d.path().join("um.pdf"), "graus": 45, "destino": d.path()}))).is_err());
    }

    #[test]
    fn imagem_cabe_gira_recorta_e_grava_sem_sobrescrever() {
        assert_eq!(caber(4000, 3000, 1920, 0), (1920, 1440));
        assert_eq!(caber(4000, 3000, 0, 300), (400, 300));
        assert_eq!(caber(800, 600, 1920, 1080), (800, 600), "nunca aumenta");
        assert_eq!(caber(800, 600, 0, 0), (800, 600));
        let img = DynamicImage::new_rgb8(40, 20);
        let op = |acao: &str| OpImagem { acao: acao.into(), graus: 90, largura: 10, altura: 10, x: 30, y: 10, ..Default::default() };
        assert_eq!(aplicar_imagem(img.clone(), &op("girar")).unwrap().dimensions(), (20, 40));
        assert_eq!(aplicar_imagem(img.clone(), &op("recortar")).unwrap().dimensions(), (10, 10));
        assert!(aplicar_imagem(img.clone(), &OpImagem { x: 35, ..op("recortar") }).is_err());
        assert_eq!(aplicar_imagem(img.clone(), &OpImagem { altura: 0, ..op("redimensionar") }).unwrap().dimensions(), (10, 5));
        let d = tempfile::tempdir().unwrap();
        let p1 = gravar_imagem(&img, &d.path().join("x.jpg"), 60).unwrap();
        let p2 = gravar_imagem(&img, &d.path().join("x.jpg"), 60).unwrap();
        assert!(p1.exists() && p2.ends_with("x (2).jpg"));
        assert!(gravar_imagem(&img, &d.path().join("x.webp"), 60).is_ok());
        assert!(gravar_imagem(&img, &d.path().join("x.bmp"), 60).is_err());
    }

    #[test]
    fn ffmpeg_so_recebe_tempo_conferido_e_caminho_absoluto() {
        for ok in ["90", "12.5", "1:30", "00:01:30", "1:02:03.250"] {
            assert!(tempo_valido(ok).is_some(), "{ok}");
        }
        for ruim in ["-1", "1:30; rm", "abc", "", "1::2", "--help"] {
            assert!(tempo_valido(ruim).is_none(), "{ruim}");
        }
        let v = argv_midia("ffmpeg", "cortar", Path::new("/v/a.mp4"), Path::new("/v/b.mp4"), Some("1:00"), Some("2:00")).unwrap();
        assert_eq!(v.iter().filter(|x| *x == "-n").count(), 1, "nunca sobrescreve");
        assert!(v.windows(2).any(|w| w[0] == "-i" && w[1] == "/v/a.mp4"));
        assert_eq!(v.last().unwrap(), "/v/b.mp4");
        assert!(argv_midia("ffmpeg", "apagar", Path::new("/a"), Path::new("/b"), None, None).is_err());
        let g = argv_gravacao("ffmpeg", 30, Path::new("/v/g.mp4"), true, "");
        assert!(g.contains(&"gdigrab".to_string()) && g.contains(&"30".to_string()) && !g.iter().any(|x| x.contains("audio")));
        let l = argv_gravacao("ffmpeg", 30, Path::new("/v/g.mp4"), false, ":0");
        assert!(l.contains(&"x11grab".to_string()) && l.contains(&":0".to_string()));
    }
}
