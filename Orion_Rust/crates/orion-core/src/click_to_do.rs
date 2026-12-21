//! Click to Do (F20.05): clicar num texto ou numa área da tela para agir sobre ela.
//!
//! O atalho "Isso?" (Ctrl+Alt+I) fotografa o monitor em que está o mouse, lê o texto com a posição de
//! cada palavra (OCR do Windows; fora dele, o tesseract) e a janela mostra a foto em tela cheia, com cada
//! linha clicável. Clicar num texto oferece ações conforme o que ele é (link, e-mail, telefone, texto);
//! arrastar sobre a foto escolhe uma área (copiar o texto dela, salvar o recorte ou perguntar sobre ela).
//!
//! Tudo aqui é local: a foto e o texto ficam na memória do processo principal (REGRAS.md: tela e imagem
//! só saem do computador com aval). As ações de modelo (perguntar, resumir, explicar, traduzir) só saem
//! quando você clica nelas, e o texto da tela vai ao chat como conteúdo externo, nunca como instrução
//! (REGRAS.md: conteúdo externo é dado, não instrução). Nada aqui é ferramenta do modelo: quem age é
//! você, na janela com login.

use regex::Regex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Linhas (blocos clicáveis) mostradas por captura; o resto fica de fora para a janela não pesar.
pub const MAX_BLOCOS: usize = 600;
/// Caracteres de texto da tela que vão ao chat numa ação de modelo.
pub const MAX_TEXTO_CHAT: usize = 6000;

/// Pixels copiados da tela (BGRA, alfa opaco) e a posição deles na área de trabalho virtual.
#[derive(Debug, Clone)]
pub struct Pixels {
    pub bgra: Vec<u8>,
    pub largura: u32,
    pub altura: u32,
    pub x: i32,
    pub y: i32,
}

/// Uma palavra lida, com o retângulo em pixels da imagem.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Palavra {
    pub texto: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Uma linha de texto lida.
#[derive(Debug, Clone, PartialEq)]
pub struct LinhaOcr {
    pub texto: String,
    pub palavras: Vec<Palavra>,
}

impl LinhaOcr {
    /// Retângulo que cobre todas as palavras da linha.
    pub fn caixa(&self) -> (f32, f32, f32, f32) {
        caixa_de(&self.palavras)
    }
}

fn caixa_de(palavras: &[Palavra]) -> (f32, f32, f32, f32) {
    let x0 = palavras.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    let y0 = palavras.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let x1 = palavras.iter().map(|p| p.x + p.w).fold(f32::MIN, f32::max);
    let y1 = palavras.iter().map(|p| p.y + p.h).fold(f32::MIN, f32::max);
    if palavras.is_empty() {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

/// O que um trecho de texto parece ser: decide as ações oferecidas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    Link,
    Email,
    Telefone,
    Texto,
}

/// Trecho clicável: texto, retângulo em pixels da imagem e ações.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bloco {
    pub texto: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub tipo: Tipo,
    pub acoes: Vec<&'static str>,
}

/// Ações que rodam no computador, sem modelo.
pub const ACOES_LOCAIS: [&str; 4] = ["copiar", "pesquisar", "abrir_link", "escrever_email"];
/// Ações que levam o texto ao chat do Orion (saem para o modelo só pelo seu clique).
pub const ACOES_DE_MODELO: [&str; 4] = ["perguntar", "resumir", "explicar", "traduzir"];

fn re(padrao: &'static str, guarda: &'static OnceLock<Regex>) -> &'static Regex {
    guarda.get_or_init(|| Regex::new(padrao).expect("expressão válida"))
}

fn re_email() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"^[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}$", &R)
}

fn re_telefone() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"^\+?[\d\s().\-]{8,20}$", &R)
}

/// Tira pontuação do começo e do fim que a leitura costuma grudar ("(https://x.com)," → "https://x.com").
fn limpar(t: &str) -> &str {
    t.trim().trim_start_matches(['(', '[', '<', '"', '\'', '«']).trim_end_matches(['.', ',', ';', ':', ')', ']', '>', '"', '\'', '»', '!', '?'])
}

/// Endereço web de um trecho, já pronto para abrir (`www.x.com` vira `https://www.x.com`). Só `http` e
/// `https`, com domínio de verdade; o resto é `None`.
pub fn url_de(texto: &str) -> Option<String> {
    let t = limpar(texto);
    if t.is_empty() || t.chars().any(char::is_whitespace) || t.len() > 2048 {
        return None;
    }
    let bruto = if t.starts_with("http://") || t.starts_with("https://") {
        t.to_string()
    } else if t.to_ascii_lowercase().starts_with("www.") {
        format!("https://{t}")
    } else {
        return None;
    };
    let u = url::Url::parse(&bruto).ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    let host = u.host_str()?;
    if !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return None;
    }
    Some(u.to_string())
}

/// E-mail de um trecho, se for só um e-mail.
pub fn email_de(texto: &str) -> Option<String> {
    let t = limpar(texto);
    re_email().is_match(t).then(|| t.to_string())
}

fn re_data() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"^\d{1,4}[-/.]\d{1,2}[-/.]\d{1,4}$", &R)
}

fn parece_telefone(texto: &str) -> bool {
    let t = texto.trim();
    let digitos = t.chars().filter(char::is_ascii_digit).count();
    re_telefone().is_match(t) && !re_data().is_match(t) && (8..=15).contains(&digitos)
}

/// O que o trecho parece ser.
pub fn classificar(texto: &str) -> Tipo {
    if url_de(texto).is_some() {
        Tipo::Link
    } else if email_de(texto).is_some() {
        Tipo::Email
    } else if parece_telefone(texto) {
        Tipo::Telefone
    } else {
        Tipo::Texto
    }
}

/// Ações oferecidas para cada tipo, na ordem em que aparecem.
pub fn acoes_de(tipo: Tipo) -> Vec<&'static str> {
    match tipo {
        Tipo::Link => vec!["abrir_link", "copiar", "perguntar"],
        Tipo::Email => vec!["escrever_email", "copiar"],
        Tipo::Telefone => vec!["copiar"],
        Tipo::Texto => vec!["copiar", "pesquisar", "resumir", "explicar", "traduzir", "perguntar"],
    }
}

/// Os trechos clicáveis: cada linha, e cada link ou e-mail dentro dela, com caixa própria.
pub fn blocos(linhas: &[LinhaOcr]) -> Vec<Bloco> {
    let mut saida = vec![];
    for linha in linhas {
        let texto = linha.texto.trim();
        if texto.is_empty() || linha.palavras.is_empty() {
            continue;
        }
        for p in &linha.palavras {
            let tipo = classificar(&p.texto);
            if matches!(tipo, Tipo::Link | Tipo::Email) && linha.palavras.len() > 1 {
                saida.push(Bloco { texto: limpar(&p.texto).to_string(), x: p.x, y: p.y, w: p.w, h: p.h, tipo, acoes: acoes_de(tipo) });
            }
        }
        let (x, y, w, h) = linha.caixa();
        let tipo = classificar(texto);
        saida.push(Bloco { texto: texto.to_string(), x, y, w, h, tipo, acoes: acoes_de(tipo) });
        if saida.len() >= MAX_BLOCOS {
            saida.truncate(MAX_BLOCOS);
            break;
        }
    }
    saida
}

/// Texto das palavras cujo centro cai dentro do retângulo, linha por linha.
pub fn texto_na_area(linhas: &[LinhaOcr], x: f32, y: f32, w: f32, h: f32) -> String {
    let dentro = |p: &Palavra| {
        let (cx, cy) = (p.x + p.w / 2.0, p.y + p.h / 2.0);
        cx >= x && cx <= x + w && cy >= y && cy <= y + h
    };
    linhas
        .iter()
        .map(|l| l.palavras.iter().filter(|p| dentro(p)).map(|p| p.texto.as_str()).collect::<Vec<_>>().join(" "))
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Endereço da busca na web pelo texto (destino fixo; o texto vai só como termo, codificado).
pub fn url_de_busca(texto: &str) -> String {
    let termo: String = texto.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
    let q: String = url::form_urlencoded::byte_serialize(termo.as_bytes()).collect();
    format!("https://www.google.com/search?q={q}")
}

/// `mailto:` só com o endereço conferido.
pub fn mailto(texto: &str) -> Option<String> {
    email_de(texto).map(|e| format!("mailto:{e}"))
}

/// Texto da tela como vai ao chat: limitado e sem linhas vazias repetidas.
pub fn texto_para_chat(texto: &str) -> String {
    let limpo = texto.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
    limpo.chars().take(MAX_TEXTO_CHAT).collect()
}

// ---------- imagem ----------

fn rgb_de(p: &Pixels) -> Result<image::RgbImage, String> {
    if p.bgra.len() != p.largura as usize * p.altura as usize * 4 || p.largura == 0 || p.altura == 0 {
        return Err("a cópia da tela veio incompleta".into());
    }
    let rgb: Vec<u8> = p.bgra.chunks_exact(4).flat_map(|px| [px[2], px[1], px[0]]).collect();
    image::RgbImage::from_raw(p.largura, p.altura, rgb).ok_or_else(|| "a cópia da tela veio incompleta".to_string())
}

/// JPEG da cópia da tela (qualidade 85), só na memória.
pub fn jpeg(p: &Pixels) -> Result<Vec<u8>, String> {
    jpeg_de(&rgb_de(p)?)
}

fn jpeg_de(img: &image::RgbImage) -> Result<Vec<u8>, String> {
    let mut saida = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut saida, 85).encode_image(img).map_err(|e| format!("não consegui gerar a imagem: {e}"))?;
    Ok(saida)
}

/// Recorte da imagem (JPEG ou PNG) no retângulo pedido, ajustado aos limites. Recusa recorte vazio.
pub fn recortar(imagem: &[u8], x: f32, y: f32, w: f32, h: f32) -> Result<image::RgbImage, String> {
    let img = image::load_from_memory(imagem).map_err(|_| "não consegui abrir a captura".to_string())?.to_rgb8();
    let (lw, lh) = (img.width() as f32, img.height() as f32);
    let (x0, y0) = (x.clamp(0.0, lw), y.clamp(0.0, lh));
    let (x1, y1) = ((x + w).clamp(0.0, lw), (y + h).clamp(0.0, lh));
    let (rw, rh) = ((x1 - x0).floor() as u32, (y1 - y0).floor() as u32);
    if rw < 4 || rh < 4 {
        return Err("a área escolhida é pequena demais".into());
    }
    Ok(image::imageops::crop_imm(&img, x0 as u32, y0 as u32, rw, rh).to_image())
}

/// JPEG de um recorte (para perguntar ao modelo de visão).
pub fn recorte_jpeg(img: &image::RgbImage) -> Result<Vec<u8>, String> {
    jpeg_de(img)
}

/// Pasta fixa dos recortes salvos: Imagens/Orion/Recortes (o modelo não escolhe).
pub fn pasta_recortes() -> PathBuf {
    dirs::picture_dir().unwrap_or_else(crate::util::home).join("Orion").join("Recortes")
}

/// Grava o recorte em PNG com nome gerado pelo código, sem sobrescrever. Devolve o arquivo.
pub fn salvar_recorte(img: &image::RgbImage, pasta: &Path, agora_ms: i64) -> Result<PathBuf, String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("não consegui criar a pasta dos recortes: {:?}", e.kind()))?;
    let mut destino = pasta.join(format!("recorte-{agora_ms}.png"));
    let mut n = 1;
    while destino.exists() {
        destino = pasta.join(format!("recorte-{agora_ms}-{n}.png"));
        n += 1;
    }
    img.save_with_format(&destino, image::ImageFormat::Png).map_err(|e| format!("não consegui salvar o recorte: {e}"))?;
    Ok(destino)
}

// ---------- OCR fora do Windows ----------

/// Lê a saída TSV do tesseract (`level page block par line word left top width height conf text`).
pub fn parse_tsv(tsv: &str) -> Vec<LinhaOcr> {
    let mut linhas: Vec<((u32, u32, u32), LinhaOcr)> = vec![];
    for l in tsv.lines().skip(1) {
        let c: Vec<&str> = l.splitn(12, '\t').collect();
        if c.len() < 12 || c[0] != "5" {
            continue;
        }
        let texto = c[11].trim();
        let conf: f32 = c[10].trim().parse().unwrap_or(-1.0);
        if texto.is_empty() || conf < 0.0 {
            continue;
        }
        let n = |i: usize| c[i].trim().parse::<f32>().unwrap_or(0.0);
        let chave = (c[2].parse().unwrap_or(0), c[3].parse().unwrap_or(0), c[4].parse().unwrap_or(0));
        let palavra = Palavra { texto: texto.to_string(), x: n(6), y: n(7), w: n(8), h: n(9) };
        match linhas.iter_mut().find(|(k, _)| *k == chave) {
            Some((_, linha)) => {
                linha.texto.push(' ');
                linha.texto.push_str(texto);
                linha.palavras.push(palavra);
            }
            None => linhas.push((chave, LinhaOcr { texto: texto.to_string(), palavras: vec![palavra] })),
        }
    }
    linhas.into_iter().map(|(_, l)| l).collect()
}

/// OCR com caixas pelo tesseract (Linux e macOS). `None` sem tesseract ou se a leitura falhou.
pub fn ocr_tesseract_caixas(imagem: &Path, langs: &str) -> Option<Vec<LinhaOcr>> {
    use crate::util::{env_limpo, rodar, which};
    let exe = which("tesseract")?;
    let langs = if langs.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '_') && !langs.is_empty() { langs } else { "por+eng" };
    let argv = vec![exe.to_string_lossy().into_owned(), imagem.to_string_lossy().into_owned(), "-".into(), "-l".into(), langs.into(), "tsv".into()];
    let r = rodar(&argv, None, std::time::Duration::from_secs(60), Some(env_limpo())).ok()?;
    (r.codigo == Some(0)).then(|| parse_tsv(&String::from_utf8_lossy(&r.stdout)))
}

// ---------- captura ----------

/// Uma captura pronta para o Click to Do: imagem em JPEG (só na memória), tamanho, posição na área de
/// trabalho e o texto lido com as posições.
#[derive(Debug, Clone)]
pub struct Captura {
    pub jpeg: Vec<u8>,
    pub largura: u32,
    pub altura: u32,
    pub x: i32,
    pub y: i32,
    pub linhas: Vec<LinhaOcr>,
    /// Quem leu o texto: `windows`, `tesseract` ou vazio (sem OCR).
    pub ocr: &'static str,
}

/// Fotografa o monitor do mouse (no Windows, por chamada direta) e lê o texto com as posições. Fora do
/// Windows usa o comando de captura do sistema e o tesseract; o arquivo temporário é apagado na hora.
pub fn capturar(langs: &str) -> Result<Captura, String> {
    if let Some(p) = crate::tela_windows::capturar_monitor_sob_cursor() {
        let (linhas, ocr) = match crate::tela_windows::ocr_com_caixas(&p) {
            Some(l) => (l, "windows"),
            None => (vec![], ""),
        };
        return Ok(Captura { jpeg: jpeg(&p)?, largura: p.largura, altura: p.altura, x: p.x, y: p.y, linhas, ocr });
    }
    let pasta = std::env::temp_dir().join(format!("orion-clicar-{}", std::process::id()));
    let arq = crate::tools::vision::capturar(&pasta, std::time::Duration::from_secs(15))?;
    let bytes = std::fs::read(&arq).map_err(|e| format!("não consegui ler a captura: {:?}", e.kind()));
    let lidas = ocr_tesseract_caixas(&arq, langs);
    // a captura não fica no disco
    let _ = std::fs::remove_file(&arq);
    let bytes = bytes?;
    let img = image::load_from_memory(&bytes).map_err(|_| "a captura não é uma imagem válida".to_string())?;
    let (linhas, ocr) = match lidas {
        Some(l) => (l, "tesseract"),
        None => (vec![], ""),
    };
    let jpeg = if bytes.starts_with(&[0xFF, 0xD8]) { bytes } else { jpeg_de(&img.to_rgb8())? };
    Ok(Captura { jpeg, largura: img.width(), altura: img.height(), x: 0, y: 0, linhas, ocr })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(t: &str, x: f32, y: f32) -> Palavra {
        Palavra { texto: t.into(), x, y, w: 40.0, h: 12.0 }
    }

    #[test]
    fn links_so_http_com_dominio() {
        assert_eq!(url_de("https://orion.dev/docs").as_deref(), Some("https://orion.dev/docs"));
        assert_eq!(url_de("(www.exemplo.com.br),").as_deref(), Some("https://www.exemplo.com.br/"));
        assert_eq!(url_de("javascript:alert(1)"), None);
        assert_eq!(url_de("file:///C:/Windows"), None);
        assert_eq!(url_de("https://localhost"), None);
        assert_eq!(url_de("https://user:senha@site.com"), None);
        assert_eq!(url_de("http://a b.com"), None);
        assert_eq!(url_de("texto qualquer"), None);
    }

    #[test]
    fn classifica_e_oferece_acoes() {
        assert_eq!(classificar("antonio@exemplo.com"), Tipo::Email);
        assert_eq!(classificar("+55 (14) 99123-4567"), Tipo::Telefone);
        assert_eq!(classificar("2026-12-20"), Tipo::Texto);
        assert_eq!(classificar("https://x.com/a"), Tipo::Link);
        assert_eq!(classificar("Relatório de vendas"), Tipo::Texto);
        assert!(acoes_de(Tipo::Texto).contains(&"pesquisar"));
        assert!(!acoes_de(Tipo::Telefone).iter().any(|a| ACOES_DE_MODELO.contains(a)));
        for t in [Tipo::Link, Tipo::Email, Tipo::Telefone, Tipo::Texto] {
            assert!(acoes_de(t).iter().all(|a| ACOES_LOCAIS.contains(a) || ACOES_DE_MODELO.contains(a)));
        }
    }

    #[test]
    fn blocos_separam_link_dentro_da_linha() {
        let linha = LinhaOcr { texto: "veja https://site.com hoje".into(), palavras: vec![p("veja", 0.0, 0.0), p("https://site.com", 50.0, 0.0), p("hoje", 100.0, 0.0)] };
        let b = blocos(&[linha]);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].tipo, Tipo::Link);
        assert_eq!(b[0].x, 50.0);
        assert_eq!(b[1].tipo, Tipo::Texto);
        assert_eq!((b[1].x, b[1].w), (0.0, 140.0));
    }

    #[test]
    fn area_pega_so_as_palavras_dentro() {
        let linhas = vec![
            LinhaOcr { texto: "um dois".into(), palavras: vec![p("um", 0.0, 0.0), p("dois", 50.0, 0.0)] },
            LinhaOcr { texto: "tres".into(), palavras: vec![p("tres", 0.0, 30.0)] },
        ];
        assert_eq!(texto_na_area(&linhas, 45.0, -5.0, 60.0, 50.0), "dois");
        assert_eq!(texto_na_area(&linhas, 0.0, 0.0, 200.0, 50.0), "um dois\ntres");
        assert_eq!(texto_na_area(&linhas, 500.0, 500.0, 10.0, 10.0), "");
    }

    #[test]
    fn busca_e_email_codificam() {
        assert_eq!(url_de_busca("café & pão"), "https://www.google.com/search?q=caf%C3%A9+%26+p%C3%A3o");
        assert_eq!(mailto("x@y.com").as_deref(), Some("mailto:x@y.com"));
        assert_eq!(mailto("x@y.com?subject=oi"), None);
        assert_eq!(texto_para_chat("a\n\n\n b \n").as_str(), "a\n b");
    }

    #[test]
    fn tsv_do_tesseract_vira_linhas() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   1\t1\t0\t0\t0\t0\t0\t0\t800\t600\t-1\t\n\
                   5\t1\t1\t1\t1\t1\t10\t20\t30\t12\t96.5\tOlá\n\
                   5\t1\t1\t1\t1\t2\t45\t20\t50\t12\t91.0\tmundo\n\
                   5\t1\t1\t1\t2\t1\t10\t40\t30\t12\t88.0\tfim\n";
        let l = parse_tsv(tsv);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].texto, "Olá mundo");
        assert_eq!(l[0].caixa(), (10.0, 20.0, 85.0, 12.0));
        assert_eq!(l[1].palavras[0].texto, "fim");
    }

    #[test]
    fn recorte_e_jpeg() {
        let px = Pixels { bgra: vec![200; 64 * 48 * 4], largura: 64, altura: 48, x: 0, y: 0 };
        let j = jpeg(&px).unwrap();
        assert!(j.starts_with(&[0xFF, 0xD8]));
        let r = recortar(&j, 10.0, 10.0, 20.0, 30.0).unwrap();
        assert_eq!((r.width(), r.height()), (20, 30));
        assert!(recortar(&j, 62.0, 40.0, 50.0, 50.0).is_err());
        let pasta = tempfile::tempdir().unwrap();
        let a = salvar_recorte(&r, pasta.path(), 1).unwrap();
        let b = salvar_recorte(&r, pasta.path(), 1).unwrap();
        assert_ne!(a, b);
        assert!(a.exists() && b.exists());
    }
}
