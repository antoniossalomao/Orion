//! Leitura mínima do cabeçalho GGUF: só o formato do modelo (camadas, largura e cabeças de atenção),
//! para o gerente de VRAM calcular quantas camadas cabem na placa. Não lê pesos nem texto do modelo
//! além das chaves e pula o resto pelo tamanho declarado (REGRAS.md: conteúdo externo é dado).
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Formato do modelo que pesa na conta de VRAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub layers: u32,
    pub embd: u32,
    pub heads: u32,
    pub heads_kv: u32,
}

const MAGIC: &[u8; 4] = b"GGUF";
/// Tetos para um arquivo estranho não prender a leitura.
const MAX_KV: u64 = 16_384;
const MAX_KEY: u64 = 1024;
const MAX_STRING: u64 = 16 * 1024 * 1024;
const MAX_ARRAY: u64 = 64 * 1024 * 1024;

/// Valor de uma chave que interessa: número inteiro, texto ou lista de inteiros (a lista vira o maior).
enum Value {
    Int(u64),
    Text(String),
    Other,
}

pub fn shape(path: &Path) -> Option<Shape> {
    let file = std::fs::File::open(path).ok()?;
    read_shape(&mut BufReader::new(file))
}

pub fn read_shape<R: Read + Seek>(r: &mut R) -> Option<Shape> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic).ok()?;
    if &magic != MAGIC {
        return None;
    }
    let version = u32_le(r)?;
    if !(2..=3).contains(&version) {
        return None;
    }
    let _tensors = u64_le(r)?;
    let kv = u64_le(r)?;
    if kv > MAX_KV {
        return None;
    }
    let mut arch = String::new();
    let (mut layers, mut embd, mut heads, mut heads_kv) = (None, None, None, None);
    for _ in 0..kv {
        let key = string(r, MAX_KEY)?;
        let kind = u32_le(r)?;
        let wanted = key == "general.architecture" || key.ends_with(".block_count") || key.ends_with(".embedding_length") || key.ends_with(".attention.head_count") || key.ends_with(".attention.head_count_kv");
        let value = value(r, kind, wanted)?;
        let n = |v: &Value| match v {
            Value::Int(n) => u32::try_from(*n).ok(),
            _ => None,
        };
        match (key.as_str(), &value) {
            ("general.architecture", Value::Text(t)) => arch = t.clone(),
            _ if !arch.is_empty() && key.strip_prefix(arch.as_str()).is_some_and(|k| k.starts_with('.')) => {
                let k = &key[arch.len()..];
                match k {
                    ".block_count" => layers = n(&value),
                    ".embedding_length" => embd = n(&value),
                    ".attention.head_count" => heads = n(&value),
                    ".attention.head_count_kv" => heads_kv = n(&value),
                    _ => {}
                }
            }
            _ => {}
        }
        if let (Some(layers), Some(embd), Some(heads), Some(kv)) = (layers, embd, heads, heads_kv) {
            return valid(Shape { layers, embd, heads, heads_kv: kv });
        }
    }
    let (layers, embd, heads) = (layers?, embd?, heads?);
    valid(Shape { layers, embd, heads, heads_kv: heads_kv.unwrap_or(heads) })
}

fn valid(s: Shape) -> Option<Shape> {
    (s.layers > 0 && s.layers <= 1024 && s.embd > 0 && s.heads > 0 && s.heads_kv > 0 && s.heads_kv <= s.heads).then_some(s)
}

fn u32_le<R: Read>(r: &mut R) -> Option<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).ok()?;
    Some(u32::from_le_bytes(b))
}

fn u64_le<R: Read>(r: &mut R) -> Option<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).ok()?;
    Some(u64::from_le_bytes(b))
}

fn string<R: Read>(r: &mut R, max: u64) -> Option<String> {
    let len = u64_le(r)?;
    if len > max {
        return None;
    }
    let mut b = vec![0u8; len as usize];
    r.read_exact(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

fn skip<R: Seek>(r: &mut R, bytes: u64) -> Option<()> {
    r.seek(SeekFrom::Current(i64::try_from(bytes).ok()?)).ok().map(|_| ())
}

/// Tamanho fixo de cada tipo escalar do GGUF; texto (8) e lista (9) não têm.
fn scalar_size(kind: u32) -> Option<u64> {
    match kind {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    }
}

fn int<R: Read>(r: &mut R, kind: u32) -> Option<Option<u64>> {
    let size = scalar_size(kind)?;
    let mut b = [0u8; 8];
    r.read_exact(&mut b[..size as usize]).ok()?;
    let v = u64::from_le_bytes(b);
    Some(match kind {
        // com sinal: negativo não é contagem
        1 | 3 | 5 | 11 => {
            let shift = 64 - size * 8;
            let signed = ((v << shift) as i64) >> shift;
            u64::try_from(signed).ok()
        }
        6 | 12 | 7 => None,
        _ => Some(v),
    })
}

fn value<R: Read + Seek>(r: &mut R, kind: u32, wanted: bool) -> Option<Value> {
    match kind {
        8 if wanted => string(r, MAX_STRING).map(Value::Text),
        8 => {
            let len = u64_le(r)?;
            (len <= MAX_STRING).then_some(())?;
            skip(r, len).map(|_| Value::Other)
        }
        9 => {
            let inner = u32_le(r)?;
            let len = u64_le(r)?;
            if len > MAX_ARRAY {
                return None;
            }
            match (inner, scalar_size(inner)) {
                (8, _) => {
                    for _ in 0..len {
                        let n = u64_le(r)?;
                        (n <= MAX_STRING).then_some(())?;
                        skip(r, n)?;
                    }
                    Some(Value::Other)
                }
                // cabeças por camada (alguns modelos): vale a maior
                (_, Some(_)) if wanted && len <= 4096 => {
                    let mut best = None;
                    for _ in 0..len {
                        if let Some(v) = int(r, inner)? {
                            best = Some(best.map_or(v, |b: u64| b.max(v)));
                        }
                    }
                    Some(best.map_or(Value::Other, Value::Int))
                }
                (_, Some(size)) => skip(r, size.checked_mul(len)?).map(|_| Value::Other),
                _ => None,
            }
        }
        _ if wanted => Some(int(r, kind)?.map_or(Value::Other, Value::Int)),
        _ => skip(r, scalar_size(kind)?).map(|_| Value::Other),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    fn s(out: &mut Vec<u8>, t: &str) {
        out.extend((t.len() as u64).to_le_bytes());
        out.extend(t.as_bytes());
    }

    /// GGUF sintético com as chaves na ordem em que o llama.cpp grava, mais uma lista grande de texto.
    pub(crate) fn sintetico(layers: u32, heads_kv_como_lista: bool) -> Vec<u8> {
        let mut out = b"GGUF".to_vec();
        out.extend(3u32.to_le_bytes());
        out.extend(0u64.to_le_bytes());
        out.extend(7u64.to_le_bytes());
        s(&mut out, "general.architecture");
        out.extend(8u32.to_le_bytes());
        s(&mut out, "qwen3");
        s(&mut out, "general.name");
        out.extend(8u32.to_le_bytes());
        s(&mut out, "Qwen3 8B");
        s(&mut out, "tokenizer.ggml.tokens");
        out.extend(9u32.to_le_bytes());
        out.extend(8u32.to_le_bytes());
        out.extend(3u64.to_le_bytes());
        for t in ["a", "bb", "ccc"] {
            s(&mut out, t);
        }
        s(&mut out, "qwen3.block_count");
        out.extend(4u32.to_le_bytes());
        out.extend(layers.to_le_bytes());
        s(&mut out, "qwen3.embedding_length");
        out.extend(4u32.to_le_bytes());
        out.extend(4096u32.to_le_bytes());
        s(&mut out, "qwen3.attention.head_count");
        out.extend(4u32.to_le_bytes());
        out.extend(32u32.to_le_bytes());
        s(&mut out, "qwen3.attention.head_count_kv");
        if heads_kv_como_lista {
            out.extend(9u32.to_le_bytes());
            out.extend(4u32.to_le_bytes());
            out.extend(3u64.to_le_bytes());
            for v in [4u32, 8, 2] {
                out.extend(v.to_le_bytes());
            }
        } else {
            out.extend(4u32.to_le_bytes());
            out.extend(8u32.to_le_bytes());
        }
        out
    }

    #[test]
    fn le_o_formato_e_pula_o_resto() {
        let shape = read_shape(&mut Cursor::new(sintetico(36, false))).unwrap();
        assert_eq!(shape, Shape { layers: 36, embd: 4096, heads: 32, heads_kv: 8 });
        let lista = read_shape(&mut Cursor::new(sintetico(36, true))).unwrap();
        assert_eq!(lista.heads_kv, 8, "cabeças por camada: vale a maior");
    }

    #[test]
    fn recusa_o_que_nao_e_gguf_ou_esta_cortado() {
        assert!(read_shape(&mut Cursor::new(b"GGML0000".to_vec())).is_none());
        let mut cortado = sintetico(36, false);
        cortado.truncate(cortado.len() - 3);
        assert!(read_shape(&mut Cursor::new(cortado)).is_none());
        assert!(read_shape(&mut Cursor::new(sintetico(0, false))).is_none(), "zero camadas");
        let mut enorme = b"GGUF".to_vec();
        enorme.extend(3u32.to_le_bytes());
        enorme.extend(0u64.to_le_bytes());
        enorme.extend(u64::MAX.to_le_bytes());
        assert!(read_shape(&mut Cursor::new(enorme)).is_none(), "chaves demais");
    }
}
