//! Apresentação PowerPoint (.pptx) gerada a partir de texto (F25.06), sem dependência nova.
//!
//! Cada `# ` ou `## ` abre um slide com esse título; `- `/`* ` viram tópicos e o resto vira parágrafo.
//! Sem título nenhum no texto, blocos separados por linha em branco viram slides. Com `titulo`, o
//! primeiro slide é a capa. O texto é escrito como texto (escapado), nunca como campo ou macro.
use std::io::Write;
use std::path::Path;

/// Máximo de slides numa apresentação gerada.
pub const MAX_SLIDES: usize = 60;

const W: i64 = 12_192_000;
const H: i64 = 6_858_000;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Slide {
    pub titulo: String,
    /// `(tópico?, texto)`.
    pub linhas: Vec<(bool, String)>,
}

fn esc(t: &str) -> String {
    t.chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// Divide o texto em slides.
pub fn slides(conteudo: &str, titulo: &str) -> Vec<Slide> {
    let mut l: Vec<Slide> = vec![];
    if !titulo.trim().is_empty() {
        l.push(Slide { titulo: titulo.trim().into(), linhas: vec![] });
    }
    let com_titulos = conteudo.lines().any(|x| x.starts_with("# ") || x.starts_with("## "));
    let mut atual: Option<Slide> = None;
    for linha in conteudo.lines() {
        let r = linha.trim_end();
        if com_titulos && (r.starts_with("# ") || r.starts_with("## ")) {
            l.extend(atual.take());
            atual = Some(Slide { titulo: r.split_once(' ').map(|x| x.1.trim()).unwrap_or("").into(), linhas: vec![] });
            continue;
        }
        if r.trim().is_empty() {
            if !com_titulos {
                l.extend(atual.take().filter(|s| !s.linhas.is_empty()));
            }
            continue;
        }
        let s = atual.get_or_insert_with(Slide::default);
        let item = r.trim_start().strip_prefix("- ").or_else(|| r.trim_start().strip_prefix("* "));
        match item {
            Some(t) => s.linhas.push((true, t.trim().into())),
            None if !com_titulos && s.titulo.is_empty() && s.linhas.is_empty() => s.titulo = r.trim().trim_start_matches('#').trim().into(),
            None => s.linhas.push((false, r.trim().into())),
        }
    }
    l.extend(atual);
    l.truncate(MAX_SLIDES);
    if l.is_empty() {
        l.push(Slide { titulo: "Apresentação".into(), linhas: vec![] });
    }
    l
}

fn caixa(id: u32, nome: &str, x: i64, y: i64, cx: i64, cy: i64, paragrafos: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{nome}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\" rtlCol=\"0\"><a:normAutofit/></a:bodyPr><a:lstStyle/>{paragrafos}</p:txBody></p:sp>"
    )
}

fn xml_slide(s: &Slide, capa: bool) -> String {
    let p = |t: &str, tam: u32, negrito: bool, topico: bool| {
        let ppr = if topico { "<a:pPr marL=\"342900\" indent=\"-342900\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/></a:pPr>" } else { "<a:pPr><a:buNone/></a:pPr>" };
        format!("<a:p>{ppr}<a:r><a:rPr lang=\"pt-BR\" sz=\"{tam}\" b=\"{}\" dirty=\"0\"/><a:t>{}</a:t></a:r></a:p>", u8::from(negrito), esc(t))
    };
    let mut formas = String::new();
    if capa {
        formas += &caixa(2, "Título", 838_200, 2_300_000, W - 1_676_400, 1_400_000, &p(&s.titulo, 4400, true, false));
    } else {
        formas += &caixa(2, "Título", 838_200, 365_125, W - 1_676_400, 1_100_000, &p(&s.titulo, 3200, true, false));
        if !s.linhas.is_empty() {
            let corpo: String = s.linhas.iter().map(|(t, x)| p(x, 2000, false, *t)).collect();
            formas += &caixa(3, "Conteúdo", 838_200, 1_600_000, W - 1_676_400, H - 2_100_000, &corpo);
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{formas}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
    )
}

const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const ARVORE_VAZIA: &str = "<p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree>";

fn tema() -> String {
    let cor = |n: &str, v: &str| format!("<a:{n}><a:srgbClr val=\"{v}\"/></a:{n}>");
    let cores = [("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "1F2A33"), ("lt2", "E7ECEF"), ("accent1", "437F8C"), ("accent2", "5B9FAA"), ("accent3", "8FB8C0"), ("accent4", "C9A15B"), ("accent5", "7A6FB0"), ("accent6", "B06F6F"), ("hlink", "2E6F9E"), ("folHlink", "6B4E9E")];
    let clr: String = cores.iter().map(|(n, v)| cor(n, v)).collect();
    let solido = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let linha = "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>";
    let efeito = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Orion\"><a:themeElements><a:clrScheme name=\"Orion\">{clr}</a:clrScheme><a:fontScheme name=\"Orion\"><a:majorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Orion\"><a:fillStyleLst>{solido}{solido}{solido}</a:fillStyleLst><a:lnStyleLst>{linha}{linha}{linha}</a:lnStyleLst><a:effectStyleLst>{efeito}{efeito}{efeito}</a:effectStyleLst><a:bgFillStyleLst>{solido}{solido}{solido}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"
    )
}

/// Grava a apresentação em `caminho`.
pub fn gerar(caminho: &Path, conteudo: &str, titulo: &str) -> anyhow::Result<()> {
    let lista = slides(conteudo, titulo);
    let capa = !titulo.trim().is_empty();
    let n = lista.len();
    let tipos_slides: String = (1..=n).map(|i| format!("<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>")).collect();
    let tipos = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>{tipos_slides}</Types>"
    );
    let ids: String = (1..=n).map(|i| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + i, i + 1)).collect();
    let apresentacao = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"{W}\" cy=\"{H}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"
    );
    let rels_slides: String = (1..=n).map(|i| format!("<Relationship Id=\"rId{}\" Type=\"{REL}/slide\" Target=\"slides/slide{i}.xml\"/>", i + 1)).collect();
    let rels_apresentacao = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>{rels_slides}<Relationship Id=\"rId{}\" Type=\"{REL}/theme\" Target=\"theme/theme1.xml\"/></Relationships>",
        n + 2
    );
    let mestre = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>{ARVORE_VAZIA}</p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>"
    );
    let rels_mestre = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/theme\" Target=\"../theme/theme1.xml\"/></Relationships>");
    let layout = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sldLayout {NS} type=\"blank\" preserve=\"1\"><p:cSld name=\"Em branco\">{ARVORE_VAZIA}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>");
    let rels_layout = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>");
    let rels_slide = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/></Relationships>");
    let raiz = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>");

    let mut arquivos: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), tipos),
        ("_rels/.rels".into(), raiz),
        ("ppt/presentation.xml".into(), apresentacao),
        ("ppt/_rels/presentation.xml.rels".into(), rels_apresentacao),
        ("ppt/slideMasters/slideMaster1.xml".into(), mestre),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), rels_mestre),
        ("ppt/slideLayouts/slideLayout1.xml".into(), layout),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(), rels_layout),
        ("ppt/theme/theme1.xml".into(), tema()),
    ];
    for (i, s) in lista.iter().enumerate() {
        arquivos.push((format!("ppt/slides/slide{}.xml", i + 1), xml_slide(s, capa && i == 0)));
        arquivos.push((format!("ppt/slides/_rels/slide{}.xml.rels", i + 1), rels_slide.clone()));
    }
    let mut z = zip::ZipWriter::new(std::fs::File::create(caminho)?);
    let op = zip::write::SimpleFileOptions::default();
    for (nome, conteudo) in arquivos {
        z.start_file(nome, op)?;
        z.write_all(conteudo.as_bytes())?;
    }
    z.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn titulos_abrem_slides_e_topicos_viram_marcadores() {
        let s = slides("# Plano\n- um\n- dois\n## Riscos\ntexto livre", "Capa");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].titulo, "Capa");
        assert_eq!(s[1].titulo, "Plano");
        assert_eq!(s[1].linhas, [(true, "um".to_string()), (true, "dois".to_string())]);
        assert_eq!(s[2].linhas, [(false, "texto livre".to_string())]);
    }

    #[test]
    fn sem_titulos_blocos_viram_slides() {
        let s = slides("Primeiro\n- a\n\nSegundo\n- b", "");
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].titulo, "Segundo");
    }

    #[test]
    fn grava_pacote_com_slides_e_texto_escapado() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.pptx");
        gerar(&f, "# A <b> & \"c\"\n- x", "Capa").unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&f).unwrap()).unwrap();
        let mut x = String::new();
        z.by_name("ppt/slides/slide2.xml").unwrap().read_to_string(&mut x).unwrap();
        assert!(x.contains("A &lt;b&gt; &amp; &quot;c&quot;"));
        assert!(z.by_name("ppt/theme/theme1.xml").is_ok());
        assert!(z.by_name("ppt/slides/slide3.xml").is_err());
    }
}
