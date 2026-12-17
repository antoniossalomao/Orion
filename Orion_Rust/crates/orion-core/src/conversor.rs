//! E9.9 — Conversor de arquivos, tudo no computador.
//!
//! `orion converter <arquivo> <formato>` e o Telegram. Áudio e vídeo: `ffmpeg`. Imagem: crate
//! `image` (PDF por `printpdf`). Word, planilha, slides e texto ↔ PDF: LibreOffice (`soffice`) sem
//! janela; sem ele, o próprio Orion converte o texto (txt, md, csv, docx, xlsx, pdf para txt, html,
//! docx, pdf, pptx, csv e xlsx), avisando que o layout original não vem junto (F25.06). Comprimir PDF
//! é nativo (`pdf_compacto`). O que faltar é dito com o nome do programa a instalar; nada é enviado
//! para fora.

use crate::util::which;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const MAX_ENTRADA: u64 = 200 * 1024 * 1024;
pub const TIMEOUT_S: u64 = 600;
const AUDIO: [&str; 8] = ["mp3", "wav", "m4a", "ogg", "flac", "aac", "opus", "wma"];
const VIDEO: [&str; 7] = ["mp4", "mkv", "webm", "mov", "avi", "flv", "m4v"];
// só o que a crate `image` lê e grava com as features do workspace (png, jpeg, webp)
const IMAGEM: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
const ESCRITORIO: [&str; 13] = ["doc", "docx", "odt", "rtf", "txt", "md", "csv", "xls", "xlsx", "ods", "ppt", "pptx", "odp"];
const SAIDA_ESCRITORIO: [&str; 8] = ["pdf", "docx", "odt", "txt", "html", "xlsx", "csv", "pptx"];
const SAIDA_IMAGEM: [&str; 4] = ["png", "jpg", "webp", "pdf"];
const SAIDA_AUDIO: [&str; 7] = ["mp3", "wav", "m4a", "ogg", "flac", "aac", "opus"];
const SAIDA_VIDEO: [&str; 4] = ["mp4", "mkv", "webm", "mov"];

#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct ConversaoError(pub String);

type R<T> = Result<T, ConversaoError>;

fn erro<T>(m: impl Into<String>) -> R<T> {
    Err(ConversaoError(m.into()))
}

pub fn formato_normal(formato: &str) -> String {
    let f = formato.trim().to_lowercase();
    let f = f.trim_start_matches('.');
    match f {
        "jpeg" => "jpg",
        "tif" => "tiff",
        "word" => "docx",
        "excel" => "xlsx",
        "texto" => "txt",
        o => o,
    }
    .to_string()
}

/// Formatos de saída possíveis para a extensão de entrada (vazio: não sei converter).
pub fn formatos_para(entrada: &str) -> Vec<String> {
    let e = formato_normal(entrada);
    let sem = |lista: &[&str]| -> Vec<String> { lista.iter().filter(|x| **x != e).map(|x| x.to_string()).collect::<BTreeSet<_>>().into_iter().collect() };
    if e == "pdf" {
        return vec!["comprimir".into(), "docx".into(), "html".into(), "txt".into()];
    }
    if IMAGEM.contains(&e.as_str()) {
        return sem(&SAIDA_IMAGEM);
    }
    if AUDIO.contains(&e.as_str()) {
        return sem(&SAIDA_AUDIO);
    }
    if VIDEO.contains(&e.as_str()) {
        let mut v: Vec<&str> = SAIDA_VIDEO.to_vec();
        v.push("avi");
        v.push("gif");
        v.extend(SAIDA_AUDIO);
        return sem(&v);
    }
    if ESCRITORIO.contains(&e.as_str()) {
        return sem(&SAIDA_ESCRITORIO);
    }
    vec![]
}

fn livre(pasta: &Path, nome: &str) -> PathBuf {
    let mut alvo = pasta.join(nome);
    let (stem, ext) = (Path::new(nome).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), Path::new(nome).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    let mut n = 2;
    while alvo.exists() {
        alvo = pasta.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    alvo
}

fn rodar(argv: &[String], programa: &str) -> R<()> {
    let mut cmd = Command::new(&argv[0]);
    // sem `ORION_*` nem segredos no filho (REGRAS.md: segredos nunca em processo filho)
    cmd.args(&argv[1..]).env_clear().envs(crate::util::env_limpo()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: ffmpeg/soffice sem janela de console
    }
    let mut filho = cmd.spawn().map_err(|_| ConversaoError(format!("{programa} não está instalado")))?;
    let limite = std::time::Instant::now() + Duration::from_secs(TIMEOUT_S);
    loop {
        match filho.try_wait() {
            Ok(Some(s)) => {
                return if s.success() { Ok(()) } else { erro(format!("{programa} não conseguiu converter este arquivo")) };
            }
            Ok(None) if std::time::Instant::now() > limite => {
                let _ = filho.kill();
                let _ = filho.wait();
                return erro(format!("{programa} demorou demais (mais de {} minutos)", TIMEOUT_S / 60));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return erro(format!("{programa} não conseguiu converter este arquivo")),
        }
    }
}

/// Resultado de uma conversão: o arquivo novo e, quando houver, um aviso para a pessoa (layout
/// perdido, tamanho antes e depois).
#[derive(Debug, Clone)]
pub struct Convertido {
    pub arquivo: PathBuf,
    pub aviso: Option<String>,
}

/// Converte `origem` para `formato` dentro de `destino_dir` e devolve o arquivo novo. Nunca
/// sobrescreve: se o nome existir, vira `nome (2).ext`.
pub fn converter(origem: &Path, formato: &str, destino_dir: &Path) -> R<PathBuf> {
    converter_detalhado(origem, formato, destino_dir).map(|c| c.arquivo)
}

/// Como [`converter`], com o aviso junto.
pub fn converter_detalhado(origem: &Path, formato: &str, destino_dir: &Path) -> R<Convertido> {
    let sem_aviso = |arquivo: PathBuf| Convertido { arquivo, aviso: None };
    let meta = std::fs::symlink_metadata(origem).ok();
    if meta.as_ref().is_none_or(|m| !m.is_file()) {
        return erro("o arquivo não existe (ou é um atalho)");
    }
    if meta.is_some_and(|m| m.len() > MAX_ENTRADA) {
        return erro("arquivo grande demais (máximo 200 MB)");
    }
    let entrada = formato_normal(&origem.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default());
    let saida = formato_normal(formato);
    if !formatos_para(&entrada).contains(&saida) {
        let possiveis = formatos_para(&entrada).join(", ");
        return erro(format!("não converto .{} para {saida}. Possíveis: {}", if entrada.is_empty() { "?" } else { &entrada }, if possiveis.is_empty() { "nenhum" } else { &possiveis }));
    }
    std::fs::create_dir_all(destino_dir).map_err(|e| ConversaoError(e.to_string()))?;
    let stem = origem.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if entrada == "pdf" && saida == "comprimir" {
        let alvo = livre(destino_dir, &format!("{stem} (comprimido).pdf"));
        let c = crate::pdf_compacto::comprimir(origem, &alvo).map_err(ConversaoError)?;
        return Ok(Convertido { arquivo: alvo, aviso: Some(c.resumo()) });
    }
    if IMAGEM.contains(&entrada.as_str()) {
        return imagem(origem, &saida, destino_dir, &stem).map(sem_aviso);
    }
    if AUDIO.contains(&entrada.as_str()) || VIDEO.contains(&entrada.as_str()) {
        return ffmpeg(origem, &saida, destino_dir, &stem).map(sem_aviso);
    }
    // texto puro, markdown e csv não têm layout a perder; PDF para texto sai melhor pela extração
    let prefere_nativo = matches!(entrada.as_str(), "txt" | "md" | "csv") || (entrada == "pdf" && saida == "txt");
    let soffice = which("soffice").or_else(|| which("libreoffice"));
    if nativo_suporta(&entrada, &saida) && (prefere_nativo || soffice.is_none()) {
        let arquivo = nativo(origem, &entrada, &saida, destino_dir, &stem)?;
        let aviso = (!prefere_nativo).then(|| "convertido sem o LibreOffice: veio o texto, sem o layout original (fontes, imagens, colunas)".to_string());
        return Ok(Convertido { arquivo, aviso });
    }
    let Some(soffice) = soffice else { return erro("falta o LibreOffice (soffice) para converter documentos") };
    escritorio(&soffice, origem, &entrada, &saida, destino_dir, &stem).map(sem_aviso)
}

/// Pares que o Orion converte sozinho, pelo texto.
pub fn nativo_suporta(entrada: &str, saida: &str) -> bool {
    let texto = ["txt", "md", "csv", "docx", "xlsx", "pdf"];
    entrada != saida
        && match saida {
            "txt" | "html" | "docx" | "pdf" => texto.contains(&entrada),
            "pptx" => matches!(entrada, "txt" | "md"),
            "csv" => matches!(entrada, "xlsx" | "txt"),
            "xlsx" => matches!(entrada, "csv" | "txt"),
            _ => false,
        }
}

/// Linhas de uma planilha (xlsx: a primeira aba; csv; texto com `;` ou tab).
fn linhas(origem: &Path, entrada: &str) -> R<Vec<Vec<String>>> {
    let falha = |_| ConversaoError("não consegui ler a planilha".into());
    match entrada {
        "xlsx" => Ok(crate::tools::ooxml::ler_xlsx(origem, 1, MAX_LINHAS).map_err(falha)?.into_iter().next().map(|(_, l, _)| l).unwrap_or_default()),
        "csv" => {
            let bruto = std::fs::read(origem).map_err(|e| ConversaoError(e.to_string()))?;
            let texto = String::from_utf8_lossy(&bruto);
            let sep = if texto.lines().next().is_some_and(|l| l.matches(';').count() > l.matches(',').count()) { b';' } else { b',' };
            let mut r = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(sep).from_reader(texto.as_bytes());
            r.records().take(MAX_LINHAS).map(|l| l.map(|l| l.iter().map(String::from).collect()).map_err(|_| ConversaoError("não consegui ler o csv".into()))).collect()
        }
        _ => Ok(crate::tools::documents::linhas_de_planilha(&String::from_utf8_lossy(&std::fs::read(origem).map_err(|e| ConversaoError(e.to_string()))?))),
    }
}

const MAX_LINHAS: usize = 200_000;

fn html_de_texto(texto: &str, titulo: &str) -> String {
    let esc = |t: &str| html_escape::encode_text(t).into_owned();
    let mut corpo = String::new();
    let mut lista = false;
    for l in texto.lines() {
        let l = l.trim_end();
        let item = l.strip_prefix("- ").or_else(|| l.strip_prefix("* "));
        if item.is_none() && lista {
            corpo += "</ul>\n";
            lista = false;
        }
        if let Some(i) = item {
            if !lista {
                corpo += "<ul>\n";
                lista = true;
            }
            corpo += &format!("<li>{}</li>\n", esc(i));
        } else if let Some(t) = l.strip_prefix("### ") {
            corpo += &format!("<h3>{}</h3>\n", esc(t));
        } else if let Some(t) = l.strip_prefix("## ") {
            corpo += &format!("<h2>{}</h2>\n", esc(t));
        } else if let Some(t) = l.strip_prefix("# ") {
            corpo += &format!("<h1>{}</h1>\n", esc(t));
        } else if !l.trim().is_empty() {
            corpo += &format!("<p>{}</p>\n", esc(l));
        }
    }
    if lista {
        corpo += "</ul>\n";
    }
    format!("<!DOCTYPE html>\n<html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><title>{}</title></head>\n<body>\n{corpo}</body></html>\n", esc(titulo))
}

fn nativo(origem: &Path, entrada: &str, saida: &str, destino_dir: &Path, stem: &str) -> R<PathBuf> {
    let alvo = livre(destino_dir, &format!("{stem}.{saida}"));
    let falha = |e: anyhow::Error| ConversaoError(format!("não consegui converter: {e}"));
    let r = (|| -> R<()> {
        match saida {
            "csv" => {
                let mut w = csv::WriterBuilder::new().flexible(true).terminator(csv::Terminator::CRLF).from_path(&alvo).map_err(|e| ConversaoError(e.to_string()))?;
                for l in linhas(origem, entrada)? {
                    w.write_record(&l).map_err(|e| ConversaoError(e.to_string()))?;
                }
                w.flush().map_err(|e| ConversaoError(e.to_string()))
            }
            "xlsx" => {
                let nome: String = stem.chars().take(31).map(|c| if "[]:*?/\\".contains(c) { '_' } else { c }).collect();
                // texto, nunca fórmula (mesmo começando com "=")
                crate::tools::ooxml::gravar_xlsx(&alvo, if nome.is_empty() { "Planilha" } else { &nome }, &linhas(origem, entrada)?).map_err(falha)
            }
            _ => {
                let texto = if entrada == "csv" {
                    linhas(origem, entrada)?.iter().map(|l| l.join("\t")).collect::<Vec<_>>().join("\n")
                } else {
                    crate::tools::documents::extrair_texto(origem).map_err(|_| ConversaoError("não consegui ler o texto do arquivo".into()))?
                };
                if texto.trim().is_empty() {
                    return erro("o arquivo não tem texto para converter (PDF escaneado precisa de OCR)");
                }
                match saida {
                    "txt" => std::fs::write(&alvo, texto).map_err(|e| ConversaoError(e.to_string())),
                    "html" => std::fs::write(&alvo, html_de_texto(&texto, stem)).map_err(|e| ConversaoError(e.to_string())),
                    "docx" => crate::tools::documents::gerar_docx(&alvo, &texto, "").map_err(falha),
                    "pptx" => crate::tools::pptx::gerar(&alvo, &texto, stem).map_err(falha),
                    _ => crate::tools::documents::gerar_pdf(&alvo, &texto, "").map_err(falha),
                }
            }
        }
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_file(&alvo);
        return Err(e);
    }
    Ok(alvo)
}

fn ffmpeg(origem: &Path, saida: &str, destino_dir: &Path, stem: &str) -> R<PathBuf> {
    let Some(exe) = which("ffmpeg") else { return erro("falta o ffmpeg (instale e deixe no PATH)") };
    let alvo = livre(destino_dir, &format!("{stem}.{saida}"));
    let mut argv: Vec<String> = vec![exe.to_string_lossy().into(), "-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into(), "-i".into(), origem.to_string_lossy().into()];
    if SAIDA_AUDIO.contains(&saida) {
        argv.push("-vn".into()); // vídeo → só o áudio
    }
    argv.push(alvo.to_string_lossy().into());
    if let Err(e) = rodar(&argv, "ffmpeg") {
        let _ = std::fs::remove_file(&alvo);
        return Err(e);
    }
    Ok(alvo)
}

fn imagem(origem: &Path, saida: &str, destino_dir: &Path, stem: &str) -> R<PathBuf> {
    let alvo = livre(destino_dir, &format!("{stem}.{saida}"));
    let falha = |_| ConversaoError("não consegui ler essa imagem".into());
    let im = image::open(origem).map_err(falha)?;
    if saida == "pdf" {
        use printpdf::{Mm, Op, PdfDocument, PdfPage, PdfSaveOptions, RawImage, RawImageData, RawImageFormat, XObjectTransform};
        let rgb = im.to_rgb8();
        let (w, h) = (rgb.width() as f32, rgb.height() as f32);
        let (mm_w, mm_h) = (w * 25.4 / 96.0, h * 25.4 / 96.0);
        let mut doc = PdfDocument::new(stem);
        let raw = RawImage { width: rgb.width() as usize, height: rgb.height() as usize, data_format: RawImageFormat::RGB8, pixels: RawImageData::U8(rgb.into_raw()), tag: Vec::new() };
        let id = doc.add_image(&raw);
        let ops = vec![Op::UseXobject { id, transform: XObjectTransform { dpi: Some(96.0), ..Default::default() } }];
        let bytes = doc.with_pages(vec![PdfPage::new(Mm(mm_w), Mm(mm_h), ops)]).save(&PdfSaveOptions::default(), &mut Vec::new());
        std::fs::write(&alvo, bytes).map_err(|e| ConversaoError(e.to_string()))?;
        return Ok(alvo);
    }
    let r = match saida {
        "jpg" => image::DynamicImage::ImageRgb8(im.to_rgb8()).save_with_format(&alvo, image::ImageFormat::Jpeg),
        "png" => im.save_with_format(&alvo, image::ImageFormat::Png),
        "webp" => im.save_with_format(&alvo, image::ImageFormat::WebP),
        _ => return erro(format!("o formato {saida} de imagem ainda não é suportado nesta versão")),
    };
    if r.is_err() {
        let _ = std::fs::remove_file(&alvo);
        return erro("não consegui gravar a imagem");
    }
    Ok(alvo)
}

fn escritorio(soffice: &Path, origem: &Path, entrada: &str, saida: &str, destino_dir: &Path, stem: &str) -> R<PathBuf> {
    let tmp = std::env::temp_dir().join(format!("orion-conv-{}", orion_store::uuid_hex()));
    let r = (|| -> R<PathBuf> {
        let perfil = tmp.join("perfil");
        let out = tmp.join("saida");
        std::fs::create_dir_all(&out).map_err(|e| ConversaoError(e.to_string()))?;
        // URL de arquivo de verdade: no Windows, barras invertidas e espaços no caminho quebravam o perfil
        let perfil_url = url::Url::from_file_path(&perfil).map(|u| u.to_string()).unwrap_or_else(|_| format!("file:///{}", perfil.to_string_lossy().trim_start_matches('/')));
        let mut argv: Vec<String> = vec![soffice.to_string_lossy().into(), format!("-env:UserInstallation={perfil_url}"), "--headless".into()];
        if entrada == "pdf" {
            argv.push("--infilter=writer_pdf_import".into());
        }
        argv.extend(["--convert-to".into(), saida.into(), "--outdir".into(), out.to_string_lossy().into(), origem.to_string_lossy().into()]);
        rodar(&argv, "LibreOffice")?;
        let mut feitos: Vec<PathBuf> = std::fs::read_dir(&out).map_err(|e| ConversaoError(e.to_string()))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.to_string_lossy() == saida)).collect();
        feitos.sort();
        let Some(f) = feitos.first() else { return erro("o LibreOffice não gerou o arquivo") };
        let alvo = livre(destino_dir, &format!("{stem}.{saida}"));
        if std::fs::rename(f, &alvo).is_err() {
            std::fs::copy(f, &alvo).map_err(|e| ConversaoError(e.to_string()))?;
        }
        Ok(alvo)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// Converte e, se der, guarda a cópia na biblioteca de resultados.
pub fn converter_e_guardar(origem: &Path, formato: &str, destino_dir: &Path, biblioteca: Option<&crate::resultados::Library>) -> R<(PathBuf, Option<serde_json::Value>)> {
    converter_guardar_detalhado(origem, formato, destino_dir, biblioteca).map(|(c, item)| (c.arquivo, item))
}

/// Como [`converter_e_guardar`], com o aviso junto.
pub fn converter_guardar_detalhado(origem: &Path, formato: &str, destino_dir: &Path, biblioteca: Option<&crate::resultados::Library>) -> R<(Convertido, Option<serde_json::Value>)> {
    let c = converter_detalhado(origem, formato, destino_dir)?;
    let arquivo = c.arquivo.clone();
    let item = biblioteca.and_then(|b| {
        let ext = arquivo.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = if IMAGEM.contains(&ext.as_str()) { "imagem" } else { "documento" };
        b.registrar_arquivo(None, "converter_arquivo", &arquivo, kind).map(serde_json::Value::Object)
    });
    Ok((c, item))
}
