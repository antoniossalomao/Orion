//! Detecção de objetos no computador e "Onde eu deixei?" (E11.3, F18.03, F18.04; REGRAS.md: a
//! câmera só liga por pedido seu, e cada uso fica registrado).
//!
//! Em `object_sightings` entram só o rótulo, a hora, a confiança e a zona do quadro (uma casa de
//! uma grade 3×3, como "à direita, embaixo"). Nunca a foto, o recorte, as coordenadas exatas nem a
//! classe "pessoa". O quadro vive só na memória e morre ao fim da análise.

use crate::camera::foto_jpeg;
use orion_store::Store;
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

pub const LIMIAR: f64 = 0.45;
pub const IOU_MAX: f64 = 0.5;
pub const ENTRADA: u32 = 640;
pub const MIN_INTERVALO_S: f64 = 180.0;
/// Mudança de zona regrava antes de `MIN_INTERVALO_S`, mas não mais que uma vez a cada isto (um
/// objeto na divisa entre duas casas não enche o banco).
pub const MIN_INTERVALO_ZONA_S: f64 = 15.0;
pub const RETENCAO_DIAS: i64 = 7;
pub const OBJECT_MODEL: &str = "object_detection_yolox_2022nov.onnx";

/// Quadro do módulo de câmera aberto vale para a vigia se tiver no máximo isto; mais velho, a vigia
/// tira a própria foto.
pub const SHARED_FRAME_MAX_AGE: Duration = Duration::from_secs(2);

/// Ponto de checagem da chave geral de privacidade da câmera (F18.06). Toda captura da vigia e todo
/// registro de avistamento passam por aqui; enquanto a chave não existir na `main`, libera.
/// F18.06: trocar o corpo pela leitura da chave quando ela entrar.
pub fn capture_allowed() -> bool {
    true
}

pub fn default_model() -> Option<PathBuf> {
    crate::vision_runtime::runtime_dir().map(|d| d.join(OBJECT_MODEL)).filter(|p| p.is_file())
}

pub const COCO_NOMES: [&str; 80] = [
    "person", "bicycle", "car", "motorcycle", "airplane", "bus", "train", "truck", "boat", "traffic light",
    "fire hydrant", "stop sign", "parking meter", "bench", "bird", "cat", "dog", "horse", "sheep", "cow",
    "elephant", "bear", "zebra", "giraffe", "backpack", "umbrella", "handbag", "tie", "suitcase", "frisbee",
    "skis", "snowboard", "sports ball", "kite", "baseball bat", "baseball glove", "skateboard", "surfboard",
    "tennis racket", "bottle", "wine glass", "cup", "fork", "knife", "spoon", "bowl", "banana", "apple",
    "sandwich", "orange", "broccoli", "carrot", "hot dog", "pizza", "donut", "cake", "chair", "couch",
    "potted plant", "bed", "dining table", "toilet", "tv", "laptop", "mouse", "remote", "keyboard",
    "cell phone", "microwave", "oven", "toaster", "sink", "refrigerator", "book", "clock", "vase",
    "scissors", "teddy bear", "hair drier", "toothbrush",
];

/// Rótulos que cada objeto do "Onde eu deixei?" pode ter, do mais exato ao aproximado. O COCO (modelo
/// padrão) só tem "cell phone" e "handbag"; chaves, carteira e fones pedem um modelo ONNX próprio
/// com essas classes no metadado `names`.
pub static CANDIDATOS: LazyLock<HashMap<&'static str, &'static [&'static str]>> = LazyLock::new(|| {
    HashMap::from([
        ("chaves", &["keys", "key"][..]),
        ("chave", &["keys", "key"][..]),
        ("carteira", &["wallet", "purse"][..]),
        ("fones", &["headphones", "earphones", "earbuds", "headset"][..]),
        ("fone", &["headphones", "earphones", "earbuds", "headset"][..]),
        ("fones de ouvido", &["headphones", "earphones", "earbuds", "headset"][..]),
        ("fone de ouvido", &["headphones", "earphones", "earbuds", "headset"][..]),
        ("headphone", &["headphones", "headset"][..]),
        ("celular", &["cell phone", "mobile phone", "phone"][..]),
        ("telefone", &["cell phone", "mobile phone", "phone"][..]),
        ("smartphone", &["cell phone", "mobile phone", "phone"][..]),
    ])
});

pub static ALIAS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    HashMap::from([
        ("chaves", "keys"),
        ("chave", "keys"),
        ("carteira", "wallet"),
        ("fones", "headphones"),
        ("fone", "headphones"),
        ("bolsa", "handbag"),
        ("mochila", "backpack"),
        ("mala", "suitcase"),
        ("celular", "cell phone"),
        ("telefone", "cell phone"),
        ("garrafa", "bottle"),
        ("copo", "cup"),
        ("caneca", "cup"),
        ("livro", "book"),
        ("caderno", "book"),
        ("notebook", "laptop"),
        ("computador", "laptop"),
        ("mouse", "mouse"),
        ("teclado", "keyboard"),
        ("controle", "remote"),
        ("oculos", "glasses"),
        ("óculos", "glasses"),
        ("relogio", "clock"),
        ("relógio", "clock"),
        ("guarda-chuva", "umbrella"),
        ("tesoura", "scissors"),
        ("faca", "knife"),
        ("colher", "spoon"),
        ("garfo", "fork"),
        ("gato", "cat"),
        ("cachorro", "dog"),
        ("pessoa", "person"),
    ])
});

static PAR_META: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(\d+)\s*:\s*['"]([^'"]+)['"]"#).unwrap());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deteccao {
    pub label: String,
    pub confidence: f64,
    pub bbox: (f64, f64, f64, f64),
}

pub fn nome_em_ingles(consulta: &str) -> String {
    let limpo = limpar_consulta(consulta);
    ALIAS.get(limpo.as_str()).copied().unwrap_or(&limpo).to_string()
}

/// "minhas chaves" -> "chaves"; "o meu celular" -> "celular".
fn limpar_consulta(consulta: &str) -> String {
    let baixo = consulta.trim().trim_end_matches(['?', '.', '!']).to_lowercase();
    let palavras: Vec<&str> = baixo.split_whitespace().collect();
    let inicio = palavras.iter().take_while(|p| matches!(**p, "o" | "a" | "os" | "as" | "meu" | "minha" | "meus" | "minhas" | "my" | "the")).count();
    palavras[inicio..].join(" ")
}

/// Rótulos a procurar no banco para o que a pessoa perguntou, do mais exato ao aproximado.
pub fn candidatos(consulta: &str) -> Vec<String> {
    let limpo = limpar_consulta(consulta);
    let mut out: Vec<String> = CANDIDATOS.get(limpo.as_str()).map(|v| v.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
    for extra in [nome_em_ingles(&limpo), limpo] {
        if !extra.is_empty() && !out.contains(&extra) {
            out.push(extra);
        }
    }
    out
}

/// Casa da grade 3×3 onde fica o centro da caixa, vista como na prévia espelhada da janela (o lado
/// direito é o seu lado direito sentado de frente para a câmera). Coluna e linha vão de 1 a 3; 0
/// quer dizer sem zona (registro antigo ou quadro sem tamanho).
pub fn zona(bbox: (f64, f64, f64, f64), largura: f64, altura: f64) -> (i64, i64) {
    if !(largura > 0.0 && altura > 0.0) {
        return (0, 0);
    }
    let cx = 1.0 - ((bbox.0 + bbox.2) / 2.0 / largura).clamp(0.0, 1.0);
    let cy = ((bbox.1 + bbox.3) / 2.0 / altura).clamp(0.0, 1.0);
    let casa = |v: f64| ((v * 3.0).floor() as i64).clamp(0, 2) + 1;
    (casa(cx), casa(cy))
}

/// Zona em palavras: "à direita, embaixo", "no centro", "à esquerda". Vazio sem zona.
pub fn zona_em_palavras(coluna: i64, linha: i64) -> String {
    let horizontal = match coluna {
        1 => "à esquerda",
        2 => "no centro",
        3 => "à direita",
        _ => return String::new(),
    };
    let vertical = match linha {
        1 => Some("em cima"),
        3 => Some("embaixo"),
        _ => None,
    };
    match (coluna, vertical) {
        (2, Some(v)) => format!("no centro, {v}"),
        (_, Some(v)) => format!("{horizontal}, {v}"),
        _ => horizontal.to_string(),
    }
}

/// "agora há pouco", "há 22 minutos (às 15:40)", "há 3 h (às 12:05)", "em 16/12 às 15:40".
pub fn quando_em_palavras(visto: f64, agora: f64) -> String {
    let hora = crate::util::local(visto).format("%H:%M").to_string();
    let passou = (agora - visto).max(0.0);
    if passou < 60.0 {
        "agora há pouco".into()
    } else if passou < 3600.0 {
        let m = (passou / 60.0).floor() as i64;
        format!("há {m} {} (às {hora})", if m == 1 { "minuto" } else { "minutos" })
    } else if passou < 86400.0 && crate::util::local(visto).date_naive() == crate::util::local(agora).date_naive() {
        format!("há {} h (às {hora})", (passou / 3600.0).floor() as i64)
    } else {
        format!("em {}", crate::util::local(visto).format("%d/%m às %H:%M"))
    }
}

/// Frase pronta para o chat a partir de um registro de `Avistamentos::ultimo`.
pub fn resposta_onde(consulta: &str, achado: &Map<String, Value>, agora: f64) -> String {
    let visto = achado.get("seen_at").and_then(Value::as_f64).unwrap_or(0.0);
    let (x, y) = (achado.get("x").and_then(Value::as_i64).unwrap_or(0), achado.get("y").and_then(Value::as_i64).unwrap_or(0));
    let onde = zona_em_palavras(x, y);
    let objeto = limpar_consulta(consulta);
    let lugar = if onde.is_empty() { String::new() } else { format!(", {onde} no quadro da câmera") };
    format!("A última vez que a câmera viu {objeto} foi {}{lugar}.", quando_em_palavras(visto, agora))
}

pub fn iou(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    let (x1, y1) = (a.0.max(b.0), a.1.max(b.1));
    let (x2, y2) = (a.2.min(b.2), a.3.min(b.3));
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a.2 - a.0).max(0.0) * (a.3 - a.1).max(0.0);
    let area_b = (b.2 - b.0).max(0.0) * (b.3 - b.1).max(0.0);
    let uniao = area_a + area_b - inter;
    if uniao > 0.0 { inter / uniao } else { 0.0 }
}

pub fn nms(mut itens: Vec<Deteccao>, iou_max: f64) -> Vec<Deteccao> {
    itens.retain(|d| d.confidence.is_finite() && (0.0..=1.0).contains(&d.confidence)
        && [d.bbox.0, d.bbox.1, d.bbox.2, d.bbox.3].iter().all(|v| v.is_finite())
        && d.bbox.2 > d.bbox.0 && d.bbox.3 > d.bbox.1);
    itens.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
    itens.truncate(1000);
    let mut escolhidas: Vec<Deteccao> = vec![];
    for d in itens {
        if escolhidas.iter().all(|e| e.label != d.label || iou(e.bbox, d.bbox) < iou_max) {
            escolhidas.push(d);
            if escolhidas.len() == 100 { break; }
        }
    }
    escolhidas
}

/// Decodifica a saída de um modelo YOLO ONNX: `linhas` é `N x (4 + C)` (`cx, cy, w, h, score_0..score_{C-1}`).
pub fn decodificar_saida(linhas: &[Vec<f64>], nomes: &HashMap<usize, String>, limiar: f64) -> Vec<Deteccao> {
    if linhas.is_empty() || linhas[0].len() < 5 {
        return vec![];
    }
    let mut achados = vec![];
    for l in linhas {
        if l.len() < 5 || l.iter().any(|v| !v.is_finite()) { continue; }
        let (cx, cy, w, h) = (l[0], l[1], l[2], l[3]);
        let Some((classe, &conf)) = l[4..].iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal)) else {
            continue;
        };
        if conf < limiar || conf > 1.0 || w <= 0.0 || h <= 0.0 {
            continue;
        }
        let padrao = COCO_NOMES.get(classe).copied().map(String::from).unwrap_or_else(|| format!("cls_{classe}"));
        let nome = nomes.get(&classe).cloned().unwrap_or(padrao).to_lowercase();
        achados.push(Deteccao {
            label: nome,
            confidence: conf,
            bbox: (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0),
        });
    }
    nms(achados, IOU_MAX)
}

pub fn nomes_do_modelo(meta: &HashMap<String, String>) -> HashMap<usize, String> {
    if let Some(bruto) = meta.get("names") {
        let pares: HashMap<usize, String> = PAR_META
            .captures_iter(bruto)
            .filter_map(|c| Some((c[1].parse().ok()?, c[2].to_string())))
            .collect();
        if !pares.is_empty() {
            return pares;
        }
    }
    COCO_NOMES.iter().enumerate().map(|(i, n)| (i, (*n).to_string())).collect()
}

pub struct Detector {
    pub modelo_path: Option<PathBuf>,
    pub limiar: f64,
    model: Mutex<Option<ObjectBackend>>,
}

enum ObjectBackend {
    Ort(ort::session::Session, crate::vision_runtime::Accel, HashMap<usize, String>),
    Tract(Arc<tract_onnx::prelude::TypedRunnableModel>, HashMap<usize, String>),
}

impl Detector {
    pub fn new(modelo_path: Option<PathBuf>, limiar: f64) -> Self {
        Self { modelo_path: modelo_path.or_else(default_model), limiar, model:Mutex::new(None) }
    }

    pub fn disponivel(&self) -> bool {
        self.modelo_path.as_ref().is_some_and(|p| p.is_file())
    }

    pub fn detectar_jpeg(&self,jpeg:&[u8])->Vec<Deteccao>{
        match self.detect(jpeg){Ok(v)=>v,Err(e)=>{tracing::warn!("detecção de objetos indisponível: {e}");vec![]}}
    }
    pub fn detect(&self,jpeg:&[u8])->anyhow::Result<Vec<Deteccao>>{
        self.detect_rgb(&image::load_from_memory(jpeg)?.to_rgb8())
    }

    pub fn accel(&self) -> crate::vision_runtime::Accel {
        match self.model.lock().as_ref() {
            Some(ObjectBackend::Ort(_, accel, _)) => *accel,
            _ => crate::vision_runtime::Accel::Cpu,
        }
    }

    /// Carga única fora da thread da interface; preserva o modelo escolhido pela pessoa.
    pub fn warm(&self) -> anyhow::Result<()> {
        use tract_onnx::prelude::*;
        let mut guard=self.model.lock();
        if guard.is_none() {
            let path=self.modelo_path.as_ref().ok_or_else(||anyhow::anyhow!("instale os recursos de visão ou configure o modelo de objetos ONNX"))?;
            match crate::vision_runtime::session(path) {
                Ok((session, accel)) => {
                    let mut meta = HashMap::new();
                    if let Some(names) = session.metadata().ok().and_then(|m| m.custom("names")) { meta.insert("names".into(), names); }
                    *guard=Some(ObjectBackend::Ort(session, accel, nomes_do_modelo(&meta)));
                }
                Err(e) => {
                    tracing::info!("objetos: ONNX Runtime indisponível ({e}); usando Tract/CPU");
                    crate::vision_runtime::verify_model(path).map_err(anyhow::Error::msg)?;
                    let model = tract_onnx::onnx().model_for_path(path)?;
                    // o metadado `names` do ONNX vira as classes (modelo próprio com chaves, carteira, fones)
                    let mut meta = HashMap::new();
                    if let Some(names) = model.properties.get("onnx.metadata_props.names").and_then(|t| t.to_plain_array_view::<String>().ok().and_then(|v| v.iter().next().cloned())) {
                        meta.insert("names".to_string(), names.clone());
                    }
                    let runnable = model.with_input_fact(0,f32::fact([1,3,ENTRADA as usize,ENTRADA as usize]).into())?.into_optimized()?.into_runnable()?;
                    *guard=Some(ObjectBackend::Tract(runnable, nomes_do_modelo(&meta)));
                }
            }
        }
        Ok(())
    }

    /// Classes que o modelo carregado conhece (carrega o modelo se preciso).
    pub fn class_names(&self) -> Option<HashSet<String>> {
        self.warm().ok()?;
        let names = match self.model.lock().as_ref()? {
            ObjectBackend::Ort(_, _, names) | ObjectBackend::Tract(_, names) => names.values().map(|n| n.to_lowercase()).collect(),
        };
        Some(names)
    }

    /// Letterbox mantém a proporção; as caixas voltam aos pixels do quadro original.
    pub fn detect_rgb(&self, image: &image::RgbImage) -> anyhow::Result<Vec<Deteccao>> {
        let result = self.detect_rgb_inner(image);
        if result.is_err() {
            let mut model = self.model.lock();
            if let Some(ObjectBackend::Ort(_, accel, names)) = model.as_ref() {
                if *accel != crate::vision_runtime::Accel::Cpu {
                    let names = names.clone();
                    let path = self.modelo_path.as_ref().ok_or_else(|| anyhow::anyhow!("modelo de objetos ausente"))?;
                    let session = crate::vision_runtime::cpu_session(path).map_err(anyhow::Error::msg)?;
                    *model = Some(ObjectBackend::Ort(session, crate::vision_runtime::Accel::Cpu, names));
                    drop(model);
                    tracing::info!("objetos: falha de execução na GPU; usando CPU");
                    return self.detect_rgb_inner(image);
                }
            }
        }
        result
    }

    fn detect_rgb_inner(&self, image: &image::RgbImage) -> anyhow::Result<Vec<Deteccao>> {
        use tract_onnx::prelude::*;
        anyhow::ensure!(image.width() > 0 && image.height() > 0, "quadro de objetos vazio");
        self.warm()?;
        let yolox = self.modelo_path.as_ref().and_then(|p| p.file_name()).is_some_and(|n| n == OBJECT_MODEL || n.to_string_lossy().to_lowercase().contains("yolox"));
        let scale = (ENTRADA as f64 / image.width() as f64).min(ENTRADA as f64 / image.height() as f64);
        let (w, h) = (((image.width() as f64 * scale).floor() as u32).max(1), ((image.height() as f64 * scale).floor() as u32).max(1));
        let resized = image::imageops::resize(image, w, h, image::imageops::FilterType::Triangle);
        // YOLOX usa padding no canto superior esquerdo; YOLOv8 usa padding centralizado.
        let (left, top) = if yolox { (0, 0) } else { ((ENTRADA - w) / 2, (ENTRADA - h) / 2) };
        let mut input = vec![if yolox { 114.0 } else { 114.0 / 255.0 }; (ENTRADA * ENTRADA * 3) as usize];
        for (x, y, p) in resized.enumerate_pixels() {
            for c in 0..3 { input[(c * INPUT_SIDE + (y + top) as usize) * INPUT_SIDE + (x + left) as usize] = p[c] as f32 / if yolox { 1.0 } else { 255.0 }; }
        }
        let mut guard = self.model.lock();
        let (shape, data, names) = match guard.as_mut().ok_or_else(|| anyhow::anyhow!("modelo de objetos indisponível"))? {
            ObjectBackend::Ort(session, _, names) => {
                let tensor = ort::value::Tensor::from_array(([1usize, 3, INPUT_SIDE, INPUT_SIDE], input))?;
                let output = session.run(ort::inputs![tensor])?;
                let (shape, values) = output[0].try_extract_tensor::<f32>()?;
                (shape.iter().map(|&v| v as usize).collect::<Vec<_>>(), values.to_vec(), names.clone())
            }
            ObjectBackend::Tract(model, names) => {
                let input = tract_ndarray::Array4::from_shape_vec((1,3,INPUT_SIDE,INPUT_SIDE),input)?;
                let output=model.run(tvec!(Tensor::from(input).into()))?;
                let out=output[0].to_plain_array_view::<f32>()?;
                (out.shape().to_vec(), out.iter().copied().collect(), names.clone())
            }
        };
        drop(guard);
        anyhow::ensure!(shape.len()==3 && shape[0]==1 && shape[1]*shape[2]==data.len(), "saída do detector de objetos inválida");
        let mut rows = vec![];
        if yolox {
            anyhow::ensure!(shape[1]==8400 && shape[2]==85,"saída YOLOX inválida");
            let mut index = 0;
            for stride in [8usize, 16, 32] {
                let side = INPUT_SIDE / stride;
                for y in 0..side { for x in 0..side {
                    let raw=&data[index*85..(index+1)*85];
                    index+=1;
                    if raw[4] < self.limiar as f32 { continue; }
                    let mut row=vec![(raw[0] as f64+x as f64)*stride as f64, (raw[1] as f64+y as f64)*stride as f64, (raw[2] as f64).exp()*stride as f64, (raw[3] as f64).exp()*stride as f64];
                    row.extend(raw[5..].iter().map(|&v| v as f64*raw[4] as f64));
                    rows.push(row);
                }}
            }
        } else {
            let features = names.len()+4;
            if shape[1]==features {
                for i in 0..shape[2] { rows.push((0..features).map(|c| data[c*shape[2]+i] as f64).collect()); }
            } else {
                anyhow::ensure!(shape[2]==features, "modelo deve ter saída YOLOv8 sem NMS");
                rows.extend(data.chunks(features).map(|r| r.iter().map(|&v| v as f64).collect()));
            }
        }
        let mut found = decodificar_saida(&rows,&names,self.limiar);
        for d in &mut found {
            d.bbox = (((d.bbox.0-left as f64)/scale).clamp(0.0,image.width() as f64), ((d.bbox.1-top as f64)/scale).clamp(0.0,image.height() as f64), ((d.bbox.2-left as f64)/scale).clamp(0.0,image.width() as f64), ((d.bbox.3-top as f64)/scale).clamp(0.0,image.height() as f64));
        }
        found.retain(|d| d.bbox.2>d.bbox.0 && d.bbox.3>d.bbox.1);
        Ok(found)
    }
}

const INPUT_SIDE: usize = ENTRADA as usize;

pub struct Avistamentos {
    pub memory: Arc<Store>,
    pub retencao_dias: i64,
    ultimo_por_label: Mutex<HashMap<String, (f64, (i64, i64))>>,
}

impl Avistamentos {
    pub fn new(memory: Arc<Store>, retencao_dias: i64) -> Self {
        Self { memory, retencao_dias: retencao_dias.clamp(1, RETENCAO_DIAS), ultimo_por_label: Mutex::new(HashMap::new()) }
    }

    /// Grava cada rótulo no máximo uma vez a cada `MIN_INTERVALO_S`, sem zona.
    pub fn registrar(&self, deteccoes: &[Deteccao], agora: Option<f64>) -> usize {
        self.registrar_no_quadro(deteccoes, None, agora)
    }

    /// Como `registrar`, com a zona 3×3 de cada objeto quando o tamanho do quadro é conhecido. A
    /// zona é a da detecção mais confiante de cada rótulo.
    pub fn registrar_no_quadro(&self, deteccoes: &[Deteccao], quadro: Option<(u32, u32)>, agora: Option<f64>) -> usize {
        if !capture_allowed() {
            return 0;
        }
        let ts = agora.unwrap_or_else(|| (self.memory.clock())());
        let mut ordenadas: Vec<&Deteccao> = deteccoes.iter().collect();
        ordenadas.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
        let mut gravados = 0;
        let mut vistos = HashSet::new();
        for d in ordenadas {
            let nome = d.label.trim().to_lowercase();
            if nome.is_empty() || matches!(nome.as_str(), "person" | "pessoa") || !vistos.insert(nome.clone()) {
                continue;
            }
            let (x, y) = quadro.map(|(w, h)| zona(d.bbox, w as f64, h as f64)).unwrap_or((0, 0));
            {
                let u = self.ultimo_por_label.lock();
                // dentro do intervalo só grava de novo se o objeto mudou de zona
                if u.get(&nome).is_some_and(|ant| ts - ant.0 < MIN_INTERVALO_S && (x == 0 || ant.1 == (x, y) || ts - ant.0 < MIN_INTERVALO_ZONA_S)) {
                    continue;
                }
            }
            let ok = self
                .memory
                .tx(|c| {
                    c.execute(
                        "INSERT INTO object_sightings(ts, label, confidence, x, y) VALUES (?, ?, ?, ?, ?)",
                        rusqlite::params![ts, nome, d.confidence, x, y],
                    )?;
                    Ok(())
                })
                .is_ok();
            if ok {
                self.ultimo_por_label.lock().insert(nome, (ts, (x, y)));
                gravados += 1;
            }
        }
        gravados
    }

    /// Último avistamento de qualquer rótulo que sirva para `objeto` (o mais recente entre eles).
    pub fn ultimo(&self, objeto: &str) -> Option<Map<String, Value>> {
        let mut melhor: Option<Map<String, Value>> = None;
        for a in candidatos(objeto) {
            if let Ok(linhas) = self.memory.query(
                "SELECT id, label, confidence, ts AS seen_at, ts, x, y FROM object_sightings WHERE label=? ORDER BY ts DESC LIMIT 1",
                &[&a],
            ) {
                if let Some(primeira) = linhas.into_iter().next() {
                    let ts = |m: &Map<String, Value>| m.get("seen_at").and_then(Value::as_f64).unwrap_or(f64::NEG_INFINITY);
                    if melhor.as_ref().is_none_or(|b| ts(&primeira) > ts(b)) {
                        melhor = Some(primeira);
                    }
                }
            }
        }
        melhor
    }

    pub fn recentes(&self, limite: i64) -> Vec<Map<String, Value>> {
        let lim = limite.clamp(1, 50);
        self.memory
            .query(
                "SELECT label, MAX(ts) AS seen_at, MAX(ts) AS ts, COUNT(*) AS vezes FROM object_sightings GROUP BY label ORDER BY ts DESC LIMIT ?",
                &[&lim],
            )
            .unwrap_or_default()
    }

    pub fn podar(&self) -> usize {
        let corte = (self.memory.clock())() - (self.retencao_dias.max(1) as f64) * 86400.0;
        self.memory
            .tx(|c| Ok(c.execute("DELETE FROM object_sightings WHERE ts < ?", [corte])?))
            .unwrap_or(0)
    }
}

/// Olha uma vez, roda o detector local e grava rótulo e zona; o quadro morre aqui. Se o módulo de
/// câmera já está aberto, usa o quadro dele em vez de abrir o dispositivo de novo.
pub fn olhar_uma_vez(dispositivo: i32, detector: &Detector, avistamentos: &Avistamentos) -> Vec<String> {
    if !detector.disponivel() || !capture_allowed() {
        return vec![];
    }
    // quadro do módulo de câmera aberto (publicado pela F18.05); só serve se vier com a cópia colorida
    let (rgb, origem) = match crate::camera::shared_frame(SHARED_FRAME_MAX_AGE).and_then(|f| f.rgb.clone()) {
        Some(rgb) => (rgb, "modulo"),
        None => {
            let Ok(jpeg) = foto_jpeg(dispositivo, 8.0) else { return vec![] };
            let Ok(img) = image::load_from_memory(&jpeg) else { return vec![] };
            (Arc::new(img.to_rgb8()), "foto")
        }
    };
    let achados = match detector.detect_rgb(&rgb) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("detecção de objetos indisponível: {e}");
            vec![]
        }
    };
    avistamentos.registrar_no_quadro(&achados, Some((rgb.width(), rgb.height())), None);
    drop(rgb);
    tracing::info!(target: "orion.audit", "camera_vigia_local dispositivo={dispositivo} origem={origem} objetos={}", achados.len());
    let mut nomes: Vec<String> = achados.into_iter().map(|d| d.label).collect();
    nomes.sort();
    nomes.dedup();
    nomes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodificar_yolo_filtra_por_limiar_e_aplica_nms() {
        // 3 caixas e 84 valores cada (4 + 80 classes)
        let mut c0 = vec![0.0; 84];
        c0[0..4].copy_from_slice(&[100.0, 100.0, 40.0, 40.0]);
        c0[4 + 39] = 0.9; // bottle
        let mut c1 = vec![0.0; 84];
        c1[0..4].copy_from_slice(&[102.0, 101.0, 40.0, 40.0]);
        c1[4 + 39] = 0.7; // bottle sobreposta -> sai no NMS
        let mut c2 = vec![0.0; 84];
        c2[0..4].copy_from_slice(&[300.0, 300.0, 50.0, 50.0]);
        c2[4 + 67] = 0.3; // cell phone abaixo do limiar
        let nomes = nomes_do_modelo(&HashMap::new());
        let achados = decodificar_saida(&[c0, c1, c2], &nomes, 0.45);
        assert_eq!(achados.len(), 1);
        assert_eq!(achados[0].label, "bottle");
        assert!((achados[0].confidence - 0.9).abs() < 1e-6);
    }

    #[test]
    fn avistamentos_guarda_so_rotulo_e_respeita_intervalo() {
        let store = Arc::new(Store::open(":memory:").unwrap());
        let av = Avistamentos::new(store.clone(), 30);
        let det = vec![Deteccao { label: "cell phone".into(), confidence: 0.88, bbox: (0.0, 0.0, 10.0, 10.0) }];
        assert_eq!(av.registrar(&det, Some(1000.0)), 1);
        assert_eq!(av.registrar(&det, Some(1050.0)), 0);
        assert_eq!(av.registrar(&det, Some(1200.0)), 1);
        let u = av.ultimo("celular").unwrap();
        assert_eq!(u["label"].as_str(), Some("cell phone"));
        assert_eq!(u["seen_at"].as_f64(), Some(1200.0));
        let cols: Vec<String> = store.query("PRAGMA table_info(object_sightings)", &[]).unwrap().into_iter().filter_map(|r| r["name"].as_str().map(String::from)).collect();
        assert_eq!(cols, vec!["id", "ts", "label", "confidence", "x", "y"]);
    }

    #[test]
    fn zona_segue_a_previa_espelhada() {
        // caixa no canto esquerdo da imagem crua = seu lado direito na prévia espelhada
        assert_eq!(zona((10.0, 400.0, 60.0, 470.0), 640.0, 480.0), (3, 3));
        assert_eq!(zona((300.0, 220.0, 340.0, 260.0), 640.0, 480.0), (2, 2));
        assert_eq!(zona((600.0, 0.0, 640.0, 40.0), 640.0, 480.0), (1, 1));
        assert_eq!(zona((0.0, 0.0, 1.0, 1.0), 0.0, 480.0), (0, 0));
        assert_eq!(zona_em_palavras(3, 3), "à direita, embaixo");
        assert_eq!(zona_em_palavras(2, 2), "no centro");
        assert_eq!(zona_em_palavras(1, 2), "à esquerda");
        assert_eq!(zona_em_palavras(0, 0), "");
    }

    #[test]
    fn candidatos_cobrem_chaves_carteira_fones_e_celular() {
        assert_eq!(candidatos("minhas chaves?")[..2], ["keys".to_string(), "key".to_string()]);
        assert!(candidatos("a carteira").contains(&"wallet".to_string()));
        assert!(candidatos("meus fones").contains(&"headphones".to_string()));
        assert_eq!(candidatos("celular")[0], "cell phone");
        assert_eq!(candidatos("mochila"), vec!["backpack".to_string(), "mochila".to_string()]);
    }

    #[test]
    fn avistamento_grava_zona_e_regrava_quando_o_objeto_muda_de_lugar() {
        let store = Arc::new(Store::open(":memory:").unwrap());
        let av = Avistamentos::new(store, 7);
        let esquerda_crua = vec![Deteccao { label: "wallet".into(), confidence: 0.8, bbox: (10.0, 400.0, 60.0, 470.0) }];
        assert_eq!(av.registrar_no_quadro(&esquerda_crua, Some((640, 480)), Some(1000.0)), 1);
        assert_eq!(av.registrar_no_quadro(&esquerda_crua, Some((640, 480)), Some(1030.0)), 0);
        let centro = vec![Deteccao { label: "wallet".into(), confidence: 0.8, bbox: (300.0, 220.0, 340.0, 260.0) }];
        assert_eq!(av.registrar_no_quadro(&centro, Some((640, 480)), Some(1060.0)), 1);
        let u = av.ultimo("minha carteira").unwrap();
        assert_eq!((u["x"].as_i64(), u["y"].as_i64()), (Some(2), Some(2)));
        let texto = resposta_onde("minha carteira", &u, 1060.0 + 22.0 * 60.0);
        assert!(texto.starts_with("A última vez que a câmera viu carteira foi há 22 minutos (às "), "{texto}");
        assert!(texto.ends_with(", no centro no quadro da câmera."), "{texto}");
    }

    #[test]
    fn pessoa_nunca_vira_avistamento() {
        let store = Arc::new(Store::open(":memory:").unwrap());
        let av = Avistamentos::new(store, 7);
        let p = vec![Deteccao { label: "person".into(), confidence: 0.99, bbox: (0.0, 0.0, 100.0, 100.0) }];
        assert_eq!(av.registrar_no_quadro(&p, Some((640, 480)), Some(1.0)), 0);
        assert!(av.recentes(10).is_empty());
    }

    #[test]
    fn quando_em_palavras_cobre_minutos_e_agora() {
        assert_eq!(quando_em_palavras(1000.0, 1030.0), "agora há pouco");
        assert!(quando_em_palavras(1_700_000_000.0, 1_700_000_060.0).starts_with("há 1 minuto (às "));
    }


    /// Mede o custo de uma detecção (F18.03). Rode com um modelo de verdade:
    /// `ORION_OBJECT_MODEL_BENCH=C:\modelos\yolox.onnx cargo test -p orion-core --release --lib medir_custo_da_deteccao -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn medir_custo_da_deteccao() {
        let Some(path) = std::env::var_os("ORION_OBJECT_MODEL_BENCH").map(PathBuf::from) else { return };
        let det = Detector::new(Some(path), 0.35);
        let t = std::time::Instant::now();
        det.warm().unwrap();
        println!("carga: {:?} ({:?})", t.elapsed(), det.accel());
        let img = image::RgbImage::from_fn(640, 480, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]));
        let _ = det.detect_rgb(&img).unwrap();
        let n = 10u32;
        let t = std::time::Instant::now();
        for _ in 0..n {
            let _ = det.detect_rgb(&img).unwrap();
        }
        println!("detecção: {:?} por quadro", t.elapsed() / n);
    }

}
