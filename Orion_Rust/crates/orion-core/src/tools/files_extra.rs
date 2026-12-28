//! Ferramentas de arquivos da F25: buscar, achar grandes e duplicados, renomear em lote, compactar,
//! extrair e limpar temporários.
//!
//! A política confere a pasta que o modelo pediu (REGRAS.md: classe de risco fixa por ferramenta;
//! código, persona e política imutáveis para as ferramentas). Aqui ficam os limites que a ferramenta
//! impõe a si mesma: as varreduras pulam as pastas que você bloqueou e nunca seguem atalho
//! (symlink); compactar deixa de fora arquivo de segredo ou chave; extrair só aceita caminho que
//! fica dentro do destino (sem `..`), recusa bomba de compressão e nunca sobrescreve; renomear
//! mostra a prévia antes e não sobrescreve nada; limpar só mexe na pasta temporária do usuário.

use super::registry::{obj, Tool};
use crate::util::expanduser;
use orion_policy::PathGuard;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Itens visitados por varredura.
pub const MAX_VISITAS: usize = 300_000;
/// Profundidade máxima de pastas.
pub const MAX_PROFUNDIDADE: usize = 32;
/// Arquivos por lote de renomeação.
pub const MAX_RENOMEAR: usize = 2_000;
/// Compactar: arquivos e bytes.
pub const MAX_ZIP_ARQUIVOS: usize = 20_000;
pub const MAX_ZIP_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Extrair: entradas, bytes descompactados e a razão que denuncia bomba de compressão.
pub const MAX_EXTRAIR_ENTRADAS: usize = 20_000;
pub const MAX_EXTRAIR_BYTES: u64 = 8 * 1024 * 1024 * 1024;
pub const RAZAO_BOMBA: u64 = 200;

fn mb(b: u64) -> f64 {
    (b as f64 / 1_048_576.0 * 10.0).round() / 10.0
}

fn caminho_abs(a: &super::registry::Args, k: &str) -> Result<PathBuf, String> {
    let p = expanduser(&a.s(k).map_err(|_| format!("informe '{k}'"))?);
    if !p.is_absolute() {
        return Err(format!("'{k}' precisa ser um caminho completo"));
    }
    Ok(p)
}

/// Guarda das varreduras: as pastas bloqueadas ficam de fora.
#[derive(Clone)]
pub struct Varredura {
    guarda: PathGuard,
}

impl Varredura {
    pub fn new(bloqueadas: Vec<PathBuf>) -> Self {
        Varredura { guarda: PathGuard { blocked_roots: bloqueadas, ..Default::default() } }
    }

    fn bloqueada(&self, p: &Path) -> bool {
        self.guarda.check_blocked(&p.to_string_lossy()).is_some()
    }

    /// Visita os arquivos sob `raiz` (sem seguir atalho, sem entrar em pasta bloqueada). Devolve
    /// (pastas bloqueadas puladas, cortou pelo limite).
    pub fn visitar(&self, raiz: &Path, f: &mut dyn FnMut(&Path, &std::fs::Metadata)) -> (usize, bool) {
        let mut pilha = vec![(raiz.to_path_buf(), 0usize)];
        let (mut puladas, mut visitas) = (0usize, 0usize);
        while let Some((pasta, nivel)) = pilha.pop() {
            if self.bloqueada(&pasta) {
                puladas += 1;
                continue;
            }
            let Ok(itens) = std::fs::read_dir(&pasta) else { continue };
            for item in itens.flatten() {
                visitas += 1;
                if visitas > MAX_VISITAS {
                    return (puladas, true);
                }
                let Ok(meta) = std::fs::symlink_metadata(item.path()) else { continue };
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_dir() {
                    if nivel < MAX_PROFUNDIDADE {
                        pilha.push((item.path(), nivel + 1));
                    }
                } else if meta.is_file() {
                    f(&item.path(), &meta);
                }
            }
        }
        (puladas, false)
    }
}

fn idade_dias(meta: &std::fs::Metadata) -> Option<f64> {
    meta.modified().ok().and_then(|m| SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs_f64() / 86400.0)
}

fn sem_acento(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.to_lowercase().nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect()
}

fn extensao(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn ext_pedida(e: &str) -> String {
    e.trim().trim_start_matches('.').to_lowercase()
}

// ---------- buscar_arquivos ----------

pub fn buscar(v: &Varredura, pasta: &Path, nome: &str, ext: &str, dias: Option<f64>, min_kb: u64, limite: usize) -> Value {
    let (nome, ext) = (sem_acento(nome.trim()), ext_pedida(ext));
    let mut achados: Vec<(PathBuf, u64, f64)> = vec![];
    let (puladas, cortou) = v.visitar(pasta, &mut |p, m| {
        let n = p.file_name().map(|n| sem_acento(&n.to_string_lossy())).unwrap_or_default();
        if (!nome.is_empty() && !n.contains(&nome)) || (!ext.is_empty() && extensao(p) != ext) || m.len() < min_kb * 1024 {
            return;
        }
        let idade = idade_dias(m).unwrap_or(f64::MAX);
        if dias.is_some_and(|d| idade > d) {
            return;
        }
        achados.push((p.to_path_buf(), m.len(), idade));
    });
    achados.sort_by(|a, b| a.2.total_cmp(&b.2));
    let total = achados.len();
    json!({
        "total": total,
        "arquivos": achados.into_iter().take(limite).map(|(p, b, d)| json!({"path": p.display().to_string(), "mb": mb(b), "dias": (d * 10.0).round() / 10.0})).collect::<Vec<_>>(),
        "pastas_bloqueadas_puladas": puladas,
        "busca_cortada": cortou,
    })
}

// ---------- achar_arquivos_grandes ----------

pub fn grandes(v: &Varredura, pasta: &Path, min_mb: u64, limite: usize) -> Value {
    let mut achados: Vec<(PathBuf, u64)> = vec![];
    let mut total_bytes = 0u64;
    let mut arquivos = 0usize;
    let (puladas, cortou) = v.visitar(pasta, &mut |p, m| {
        arquivos += 1;
        total_bytes += m.len();
        if m.len() >= min_mb * 1_048_576 {
            achados.push((p.to_path_buf(), m.len()));
        }
    });
    achados.sort_by_key(|a| std::cmp::Reverse(a.1));
    let soma: u64 = achados.iter().map(|a| a.1).sum();
    json!({
        "arquivos_vistos": arquivos,
        "total_mb": mb(total_bytes),
        "grandes": achados.iter().take(limite).map(|(p, b)| json!({"path": p.display().to_string(), "mb": mb(*b)})).collect::<Vec<_>>(),
        "grandes_somam_mb": mb(soma),
        "pastas_bloqueadas_puladas": puladas,
        "busca_cortada": cortou,
    })
}

// ---------- achar_duplicados ----------

fn hash(p: &Path, limite: Option<u64>) -> Option<[u8; 32]> {
    let f = std::fs::File::open(p).ok()?;
    let mut r: Box<dyn Read> = match limite {
        Some(n) => Box::new(f.take(n)),
        None => Box::new(f),
    };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = r.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().into())
}

pub fn duplicados(v: &Varredura, pasta: &Path, min_kb: u64, limite: usize) -> Value {
    let mut por_tamanho: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let (puladas, cortou) = v.visitar(pasta, &mut |p, m| {
        if m.len() >= min_kb.max(1) * 1024 {
            por_tamanho.entry(m.len()).or_default().push(p.to_path_buf());
        }
    });
    let mut grupos: Vec<(u64, Vec<PathBuf>)> = vec![];
    for (tamanho, lista) in por_tamanho.into_iter().filter(|(_, l)| l.len() > 1) {
        // primeiro os 64 KB do começo; só os que empatam leem o arquivo inteiro
        let mut por_inicio: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
        for p in lista {
            if let Some(h) = hash(&p, Some(65_536)) {
                por_inicio.entry(h).or_default().push(p);
            }
        }
        for (_, candidatos) in por_inicio.into_iter().filter(|(_, l)| l.len() > 1) {
            let mut por_todo: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
            for p in candidatos {
                let h = if tamanho <= 65_536 { hash(&p, Some(65_536)) } else { hash(&p, None) };
                if let Some(h) = h {
                    por_todo.entry(h).or_default().push(p);
                }
            }
            grupos.extend(por_todo.into_values().filter(|l| l.len() > 1).map(|mut l| {
                l.sort();
                (tamanho, l)
            }));
        }
    }
    grupos.sort_by_key(|g| std::cmp::Reverse(g.0 * (g.1.len() as u64 - 1)));
    let recuperavel: u64 = grupos.iter().map(|g| g.0 * (g.1.len() as u64 - 1)).sum();
    json!({
        "grupos": grupos.len(),
        "recuperavel_mb": mb(recuperavel),
        "duplicados": grupos.iter().take(limite).map(|(t, l)| json!({"mb_cada": mb(*t), "copias": l.iter().map(|p| p.display().to_string()).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "pastas_bloqueadas_puladas": puladas,
        "busca_cortada": cortou,
    })
}

// ---------- renomear_em_lote ----------

/// Regras de um lote. Os campos vazios não mudam nada.
#[derive(Debug, Clone, Default)]
pub struct Regras {
    pub trocar_de: String,
    pub trocar_para: String,
    pub prefixo: String,
    pub sufixo: String,
    /// "minusculas", "maiusculas" ou vazio.
    pub caixa: String,
    pub numerar: bool,
    pub extensao: String,
    pub contendo: String,
}

const RESERVADOS: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Nome de arquivo válido no Windows, macOS e Linux.
pub fn nome_valido(n: &str) -> Result<(), String> {
    if n.is_empty() || n.chars().count() > 200 {
        return Err("nome vazio ou longo demais".into());
    }
    if n.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()) {
        return Err(format!("'{n}' tem caractere que não vale em nome de arquivo"));
    }
    if n == "." || n == ".." || n.ends_with(' ') || n.ends_with('.') {
        return Err(format!("'{n}' não pode terminar em ponto ou espaço"));
    }
    let base = n.split('.').next().unwrap_or("").to_lowercase();
    if RESERVADOS.contains(&base.as_str()) {
        return Err(format!("'{n}' é nome reservado do Windows"));
    }
    Ok(())
}

/// Nome novo de um arquivo pelas regras; `indice` começa em 1.
pub fn novo_nome(atual: &str, r: &Regras, indice: usize, largura: usize) -> String {
    let (base, ext) = match atual.rfind('.') {
        Some(i) if i > 0 => (&atual[..i], &atual[i..]),
        _ => (atual, ""),
    };
    let mut b = base.to_string();
    if !r.trocar_de.is_empty() {
        b = b.replace(&r.trocar_de, &r.trocar_para);
    }
    b = match r.caixa.as_str() {
        "minusculas" => b.to_lowercase(),
        "maiusculas" => b.to_uppercase(),
        _ => b,
    };
    let mut nome = format!("{}{}{}", r.prefixo, b, r.sufixo);
    if r.numerar {
        nome = format!("{:0w$} - {nome}", indice, w = largura);
    }
    let ext = match r.caixa.as_str() {
        "minusculas" => ext.to_lowercase(),
        _ => ext.to_string(),
    };
    format!("{}{}", nome.trim(), ext)
}

/// Plano de renomeação: (de, para). Arquivos soltos da pasta, em ordem de nome.
pub fn plano_renomear(pasta: &Path, r: &Regras) -> Result<Vec<(String, String)>, String> {
    let ext = ext_pedida(&r.extensao);
    let contendo = sem_acento(&r.contendo);
    let mut nomes: Vec<String> = std::fs::read_dir(pasta)
        .map_err(|e| format!("não consegui abrir a pasta: {:?}", e.kind()))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| ext.is_empty() || extensao(Path::new(n)) == ext)
        .filter(|n| contendo.is_empty() || sem_acento(n).contains(&contendo))
        .collect();
    nomes.sort_by_key(|n| sem_acento(n));
    if nomes.len() > MAX_RENOMEAR {
        return Err(format!("são {} arquivos; o limite por lote é {MAX_RENOMEAR}", nomes.len()));
    }
    let largura = nomes.len().to_string().len().max(2);
    let todos: HashSet<String> = std::fs::read_dir(pasta).map_err(|e| format!("{:?}", e.kind()))?.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect();
    let mut plano = vec![];
    for (i, n) in nomes.iter().enumerate() {
        let novo = novo_nome(n, r, i + 1, largura);
        if novo != *n {
            nome_valido(&novo)?;
            plano.push((n.clone(), novo));
        }
    }
    // não sobrescreve: nem outro do lote, nem arquivo que fica na pasta com o mesmo nome
    let saem: HashSet<String> = plano.iter().map(|(de, _)| de.to_lowercase()).collect();
    let mut destinos = HashSet::new();
    for (de, para) in &plano {
        let chave = para.to_lowercase();
        if !destinos.insert(chave.clone()) || (todos.contains(&chave) && !saem.contains(&chave)) {
            return Err(format!("'{de}' viraria '{para}', que já existe ou repete no lote"));
        }
    }
    Ok(plano)
}

/// Aplica o plano em duas etapas (nome temporário, depois o final), para trocas em cadeia não se
/// atropelarem. Se algo falha no meio, o que já mudou volta.
pub fn aplicar_renomear(pasta: &Path, plano: &[(String, String)]) -> Result<usize, String> {
    let marca = format!(".orion-ren-{}-", std::process::id());
    let mut feitos: Vec<(PathBuf, PathBuf)> = vec![];
    let desfazer = |feitos: &[(PathBuf, PathBuf)]| {
        for (de, para) in feitos.iter().rev() {
            let _ = std::fs::rename(para, de);
        }
    };
    let mut temporarios = vec![];
    for (i, (de, _)) in plano.iter().enumerate() {
        let (a, t) = (pasta.join(de), pasta.join(format!("{marca}{i}")));
        if let Err(e) = std::fs::rename(&a, &t) {
            desfazer(&feitos);
            return Err(format!("não consegui renomear '{de}': {:?}", e.kind()));
        }
        feitos.push((a, t.clone()));
        temporarios.push(t);
    }
    for (t, (de, para)) in temporarios.iter().zip(plano) {
        let destino = pasta.join(para);
        if destino.exists() {
            desfazer(&feitos);
            return Err(format!("'{para}' apareceu na pasta no meio do lote; nada foi mudado"));
        }
        if let Err(e) = std::fs::rename(t, &destino) {
            desfazer(&feitos);
            return Err(format!("não consegui renomear '{de}': {:?}", e.kind()));
        }
        feitos.push((t.clone(), destino));
    }
    Ok(plano.len())
}

// ---------- compactar e extrair ----------

fn livre(p: PathBuf) -> PathBuf {
    if !p.exists() {
        return p;
    }
    let pai = p.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..1000).map(|i| pai.join(format!("{stem} ({i}){ext}"))).find(|c| !c.exists()).unwrap_or(p)
}

pub fn compactar(v: &Varredura, origem: &Path, destino: &Path) -> Result<Value, String> {
    if extensao(destino) != "zip" {
        return Err("o destino precisa terminar em .zip".into());
    }
    if !origem.exists() {
        return Err("a origem não existe".into());
    }
    let guarda = PathGuard::default();
    let mut arquivos: Vec<PathBuf> = vec![];
    let mut segredos = 0usize;
    let base = if origem.is_dir() { origem.to_path_buf() } else { origem.parent().map(Path::to_path_buf).unwrap_or_default() };
    let mut puladas = 0;
    if origem.is_dir() {
        let (p, cortou) = v.visitar(origem, &mut |p, _| arquivos.push(p.to_path_buf()));
        puladas = p;
        if cortou {
            return Err("a pasta tem itens demais para compactar de uma vez".into());
        }
    } else {
        arquivos.push(origem.to_path_buf());
    }
    // REGRAS.md: ler segredo ou chave pede confirmação; aqui eles nem entram no zip
    arquivos.retain(|p| {
        let s = guarda.check_read(&p.to_string_lossy()).is_none();
        segredos += usize::from(!s);
        s
    });
    let destino_real = crate::util::expanduser(&destino.to_string_lossy());
    arquivos.retain(|p| p != &destino_real);
    if arquivos.len() > MAX_ZIP_ARQUIVOS {
        return Err(format!("são {} arquivos; o limite é {MAX_ZIP_ARQUIVOS}", arquivos.len()));
    }
    let total: u64 = arquivos.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    if total > MAX_ZIP_BYTES {
        return Err(format!("são {} GB; o limite é 4 GB", mb(total) / 1024.0));
    }
    let destino = livre(destino.to_path_buf());
    let f = std::fs::File::create_new(&destino).map_err(|e| format!("não consegui criar o zip: {:?}", e.kind()))?;
    let mut z = zip::ZipWriter::new(f);
    let opcoes = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(total > u32::MAX as u64);
    let escrever = |z: &mut zip::ZipWriter<std::fs::File>| -> Result<(), String> {
        for p in &arquivos {
            let rel = p.strip_prefix(&base).unwrap_or(p).to_string_lossy().replace('\\', "/");
            z.start_file(rel, opcoes).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::open(p).map_err(|e| format!("não consegui ler {}: {:?}", p.display(), e.kind()))?;
            std::io::copy(&mut f, z).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    if let Err(e) = escrever(&mut z).and_then(|_| z.finish().map(|_| ()).map_err(|e| e.to_string())) {
        let _ = std::fs::remove_file(&destino);
        return Err(e);
    }
    let tamanho = std::fs::metadata(&destino).map(|m| m.len()).unwrap_or(0);
    Ok(json!({"ok": true, "zip": destino.display().to_string(), "arquivos": arquivos.len(), "original_mb": mb(total), "zip_mb": mb(tamanho), "segredos_deixados_de_fora": segredos, "pastas_bloqueadas_puladas": puladas}))
}

pub fn extrair(arquivo: &Path, destino: &Path) -> Result<Value, String> {
    if extensao(arquivo) != "zip" {
        return Err("só extraio .zip (rar e 7z pedem programa externo)".into());
    }
    let f = std::fs::File::open(arquivo).map_err(|e| format!("não consegui abrir o zip: {:?}", e.kind()))?;
    let compactado = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("zip inválido: {e}"))?;
    if z.len() > MAX_EXTRAIR_ENTRADAS {
        return Err(format!("o zip tem {} itens; o limite é {MAX_EXTRAIR_ENTRADAS}", z.len()));
    }
    let mut total = 0u64;
    for i in 0..z.len() {
        let e = z.by_index_raw(i).map_err(|e| e.to_string())?;
        total = total.saturating_add(e.size());
        if e.enclosed_name().is_none() {
            return Err(format!("o zip tem um caminho que sai da pasta ({}): recusado", String::from_utf8_lossy(e.name_raw())));
        }
    }
    if total > MAX_EXTRAIR_BYTES || (total > 1024 * 1024 * 1024 && total / compactado.max(1) > RAZAO_BOMBA) {
        return Err("o zip descompactado ficaria grande demais (possível bomba de compressão): recusado".into());
    }
    let nome = arquivo.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "extraido".into());
    let pasta = livre(destino.join(nome));
    std::fs::create_dir_all(&pasta).map_err(|e| format!("não consegui criar a pasta: {:?}", e.kind()))?;
    let (mut arquivos, mut escrito) = (0usize, 0u64);
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = e.enclosed_name() else { continue };
        let alvo = pasta.join(rel);
        if e.is_dir() {
            std::fs::create_dir_all(&alvo).map_err(|e| format!("{:?}", e.kind()))?;
            continue;
        }
        if e.is_symlink() {
            continue;
        }
        if let Some(pai) = alvo.parent() {
            std::fs::create_dir_all(pai).map_err(|e| format!("{:?}", e.kind()))?;
        }
        let mut out = std::fs::File::create_new(&alvo).map_err(|e| format!("não consegui criar {}: {:?}", alvo.display(), e.kind()))?;
        // o tamanho declarado pode mentir: conta o que sai de verdade
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = e.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            escrito += n as u64;
            if escrito > MAX_EXTRAIR_BYTES {
                return Err("o zip passou do limite ao extrair: parei".into());
            }
            out.write_all(&buf[..n]).map_err(|e| format!("{:?}", e.kind()))?;
        }
        arquivos += 1;
    }
    Ok(json!({"ok": true, "pasta": pasta.display().to_string(), "arquivos": arquivos, "mb": mb(escrito)}))
}

// ---------- limpar_temporarios ----------

/// Apaga da pasta temporária do usuário os arquivos sem uso há `dias`; o que está em uso fica.
pub fn limpar_temp(pasta: &Path, dias: f64) -> Value {
    let v = Varredura::new(vec![]);
    let mut alvos: Vec<(PathBuf, u64)> = vec![];
    v.visitar(pasta, &mut |p, m| {
        if idade_dias(m).is_some_and(|d| d >= dias) {
            alvos.push((p.to_path_buf(), m.len()));
        }
    });
    let (mut apagados, mut liberado, mut em_uso) = (0usize, 0u64, 0usize);
    for (p, b) in alvos {
        if std::fs::remove_file(&p).is_ok() {
            apagados += 1;
            liberado += b;
        } else {
            em_uso += 1;
        }
    }
    // pastas que ficaram vazias (de baixo para cima)
    fn podar(p: &Path, nivel: usize) {
        if nivel > MAX_PROFUNDIDADE {
            return;
        }
        if let Ok(itens) = std::fs::read_dir(p) {
            for i in itens.flatten() {
                if i.file_type().is_ok_and(|t| t.is_dir()) {
                    podar(&i.path(), nivel + 1);
                    let _ = std::fs::remove_dir(i.path());
                }
            }
        }
    }
    podar(pasta, 0);
    json!({"ok": true, "pasta": pasta.display().to_string(), "apagados": apagados, "liberado_mb": mb(liberado), "em_uso_ficaram": em_uso})
}

// ---------- ferramentas ----------

fn erro(e: String) -> Value {
    json!({"ok": false, "erro": e})
}

pub fn files_extra_tools(bloqueadas: Vec<PathBuf>) -> Vec<Tool> {
    let v = Varredura::new(bloqueadas);
    let (v1, v2, v3, v4) = (v.clone(), v.clone(), v.clone(), v);
    vec![
        Tool::sync(
            "buscar_arquivos",
            "Procura arquivos dentro de uma pasta e subpastas por parte do nome (sem ligar para acento e maiúscula), extensão, tamanho mínimo e data (modificados nos últimos N dias). Mostra os mais recentes primeiro. Pula pastas bloqueadas e atalhos.",
            obj(
                json!({
                    "pasta": {"type": "string", "description": "caminho completo da pasta"},
                    "nome": {"type": "string"},
                    "extensao": {"type": "string", "description": "ex.: pdf"},
                    "modificado_dias": {"type": "number"},
                    "min_kb": {"type": "integer"},
                    "limite": {"type": "integer", "description": "1 a 200; padrão 50"},
                }),
                &["pasta"],
            ),
            move |a| {
                let pasta = match caminho_abs(&a, "pasta") {
                    Ok(p) => p,
                    Err(e) => return Ok(erro(e)),
                };
                let limite = a.i_or("limite", 50)?.clamp(1, 200) as usize;
                Ok(buscar(&v1, &pasta, &a.s_or("nome", ""), &a.s_or("extensao", ""), a.opt_f("modificado_dias")?, a.i_or("min_kb", 0)?.max(0) as u64, limite))
            },
        ),
        Tool::sync(
            "achar_arquivos_grandes",
            "Mostra os maiores arquivos de uma pasta e subpastas (acima de 'min_mb', padrão 100 MB), para liberar espaço. Só lista; não apaga nada.",
            obj(json!({"pasta": {"type": "string"}, "min_mb": {"type": "integer"}, "limite": {"type": "integer"}}), &["pasta"]),
            move |a| {
                let pasta = match caminho_abs(&a, "pasta") {
                    Ok(p) => p,
                    Err(e) => return Ok(erro(e)),
                };
                Ok(grandes(&v2, &pasta, a.i_or("min_mb", 100)?.max(1) as u64, a.i_or("limite", 25)?.clamp(1, 100) as usize))
            },
        ),
        Tool::sync(
            "achar_duplicados",
            "Acha arquivos repetidos (mesmo conteúdo, conferido por SHA-256) numa pasta e subpastas e diz quanto espaço as cópias ocupam. Só lista; não apaga nada.",
            obj(json!({"pasta": {"type": "string"}, "min_kb": {"type": "integer", "description": "ignora menores que isso (padrão 100)"}, "limite": {"type": "integer"}}), &["pasta"]),
            move |a| {
                let pasta = match caminho_abs(&a, "pasta") {
                    Ok(p) => p,
                    Err(e) => return Ok(erro(e)),
                };
                Ok(duplicados(&v3, &pasta, a.i_or("min_kb", 100)?.max(1) as u64, a.i_or("limite", 30)?.clamp(1, 100) as usize))
            },
        ),
        Tool::sync(
            "renomear_em_lote",
            "Renomeia vários arquivos soltos de uma pasta de uma vez: trocar um trecho do nome, prefixo, sufixo, minúsculas ou maiúsculas e numerar (001 - nome). Filtra por extensão ou por parte do nome. Sem 'aplicar': true, só mostra a prévia; nunca sobrescreve arquivo.",
            obj(
                json!({
                    "pasta": {"type": "string"},
                    "trocar_de": {"type": "string"},
                    "trocar_para": {"type": "string"},
                    "prefixo": {"type": "string"},
                    "sufixo": {"type": "string"},
                    "caixa": {"type": "string", "enum": ["", "minusculas", "maiusculas"]},
                    "numerar": {"type": "boolean"},
                    "extensao": {"type": "string"},
                    "contendo": {"type": "string"},
                    "aplicar": {"type": "boolean"},
                }),
                &["pasta"],
            ),
            |a| {
                let pasta = match caminho_abs(&a, "pasta") {
                    Ok(p) => p,
                    Err(e) => return Ok(erro(e)),
                };
                let r = Regras {
                    trocar_de: a.s_or("trocar_de", ""),
                    trocar_para: a.s_or("trocar_para", ""),
                    prefixo: a.s_or("prefixo", ""),
                    sufixo: a.s_or("sufixo", ""),
                    caixa: a.s_or("caixa", ""),
                    numerar: a.b_or("numerar", false),
                    extensao: a.s_or("extensao", ""),
                    contendo: a.s_or("contendo", ""),
                };
                let plano = match plano_renomear(&pasta, &r) {
                    Ok(p) => p,
                    Err(e) => return Ok(erro(e)),
                };
                let lista: Vec<Value> = plano.iter().take(200).map(|(de, para)| json!({"de": de, "para": para})).collect();
                if !a.b_or("aplicar", false) || plano.is_empty() {
                    return Ok(json!({"previa": true, "total": plano.len(), "mudancas": lista}));
                }
                Ok(match aplicar_renomear(&pasta, &plano) {
                    Ok(n) => {
                        // F04.14: o lote entra no ponto de restauração da tarefa
                        let pares: Vec<(PathBuf, PathBuf)> = plano.iter().map(|(de, para)| (pasta.join(de), pasta.join(para))).collect();
                        crate::checkpoints::moveu(&pares);
                        json!({"ok": true, "renomeados": n, "mudancas": lista})
                    }
                    Err(e) => erro(e),
                })
            },
        ),
        Tool::sync(
            "compactar_zip",
            "Compacta um arquivo ou uma pasta inteira num .zip novo (o original fica). Arquivo de segredo ou chave (.env, .pem, .ssh…) fica de fora; pastas bloqueadas também. Nunca sobrescreve: se o nome existe, cria 'nome (2).zip'.",
            obj(json!({"origem": {"type": "string", "description": "arquivo ou pasta, caminho completo"}, "destino": {"type": "string", "description": "caminho completo do .zip a criar"}}), &["origem", "destino"]),
            move |a| {
                let (origem, destino) = match (caminho_abs(&a, "origem"), caminho_abs(&a, "destino")) {
                    (Ok(o), Ok(d)) => (o, d),
                    (Err(e), _) | (_, Err(e)) => return Ok(erro(e)),
                };
                Ok(compactar(&v4, &origem, &destino).unwrap_or_else(erro))
            },
        ),
        Tool::sync(
            "extrair_zip",
            "Extrai um .zip numa pasta nova dentro do destino (nunca sobrescreve). Recusa zip com caminho que sai da pasta e zip que incharia demais (bomba de compressão).",
            obj(json!({"arquivo": {"type": "string", "description": "caminho completo do .zip"}, "destino": {"type": "string", "description": "pasta onde criar a pasta extraída"}}), &["arquivo", "destino"]),
            |a| {
                let (arquivo, destino) = match (caminho_abs(&a, "arquivo"), caminho_abs(&a, "destino")) {
                    (Ok(o), Ok(d)) => (o, d),
                    (Err(e), _) | (_, Err(e)) => return Ok(erro(e)),
                };
                Ok(extrair(&arquivo, &destino).unwrap_or_else(erro))
            },
        ),
        Tool::sync(
            "limpar_temporarios",
            "Apaga da pasta temporária do usuário os arquivos sem mudança há 'dias' (padrão 2, mínimo 1); o que está em uso fica. Não mexe em nenhuma outra pasta. Sempre pede confirmação do Antônio.",
            obj(json!({"dias": {"type": "integer"}}), &[]),
            |a| {
                let dias = a.i_or("dias", 2)?.clamp(1, 365) as f64;
                Ok(limpar_temp(&std::env::temp_dir(), dias))
            },
        ),
    ]
}

/// Para os testes: um arquivo com a data de modificação no passado.
#[cfg(test)]
fn envelhecer(p: &Path, dias: u64) {
    let f = std::fs::File::options().write(true).open(p).unwrap();
    f.set_modified(SystemTime::now() - std::time::Duration::from_secs(dias * 86400)).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escreve(p: &Path, conteudo: &[u8]) {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(p, conteudo).unwrap();
    }

    #[test]
    fn busca_grandes_e_duplicados_pulam_bloqueadas() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        escreve(&r.join("a/relatório Final.pdf"), &vec![1u8; 300 * 1024]);
        escreve(&r.join("b/copia.pdf"), &vec![1u8; 300 * 1024]);
        escreve(&r.join("b/outro.pdf"), &vec![2u8; 300 * 1024]);
        escreve(&r.join("privado/segredo.pdf"), &vec![1u8; 300 * 1024]);
        escreve(&r.join("nota.txt"), b"oi");
        let v = Varredura::new(vec![r.join("privado")]);
        let b = buscar(&v, r, "relatorio", "PDF", None, 0, 10);
        assert_eq!(b["total"], json!(1));
        assert_eq!(b["pastas_bloqueadas_puladas"], json!(1));
        assert_eq!(buscar(&v, r, "", "txt", Some(1.0), 0, 10)["total"], json!(1));
        let g = grandes(&v, r, 0, 2);
        assert_eq!(g["grandes"].as_array().unwrap().len(), 2);
        let dup = duplicados(&v, r, 100, 10);
        assert_eq!(dup["grupos"], json!(1), "o segredo bloqueado não entra: {dup}");
        assert_eq!(dup["duplicados"][0]["copias"].as_array().unwrap().len(), 2);
        assert_eq!(dup["recuperavel_mb"], json!(0.3));
    }

    #[cfg(unix)]
    #[test]
    fn varredura_nao_segue_atalho() {
        let d = tempfile::tempdir().unwrap();
        let fora = tempfile::tempdir().unwrap();
        escreve(&fora.path().join("x.bin"), &[0u8; 10]);
        std::os::unix::fs::symlink(fora.path(), d.path().join("atalho")).unwrap();
        assert_eq!(grandes(&Varredura::new(vec![]), d.path(), 0, 10)["arquivos_vistos"], json!(0));
    }

    #[test]
    fn nomes_novos_e_validos() {
        let r = Regras { trocar_de: "IMG_".into(), trocar_para: "Viagem ".into(), caixa: "".into(), ..Default::default() };
        assert_eq!(novo_nome("IMG_001.JPG", &r, 1, 2), "Viagem 001.JPG");
        let r = Regras { caixa: "minusculas".into(), numerar: true, prefixo: "x-".into(), ..Default::default() };
        assert_eq!(novo_nome("Foto.JPG", &r, 3, 3), "003 - x-foto.jpg");
        assert_eq!(novo_nome(".gitignore", &Regras { sufixo: "_v2".into(), ..Default::default() }, 1, 2), ".gitignore_v2");
        assert!(nome_valido("ok.txt").is_ok());
        for ruim in ["a/b.txt", "..", "c:x", "nul.txt", "COM1", "fim.", "x\u{0}y", ""] {
            assert!(nome_valido(ruim).is_err(), "{ruim:?}");
        }
    }

    #[test]
    fn renomear_mostra_previa_aplica_e_nunca_sobrescreve() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        for n in ["b.txt", "a.txt", "c.md"] {
            escreve(&p.join(n), n.as_bytes());
        }
        // a → b e b → c em cadeia: as duas etapas evitam atropelar
        let r = Regras { trocar_de: "a".into(), trocar_para: "b".into(), extensao: "txt".into(), ..Default::default() };
        assert!(plano_renomear(p, &r).unwrap_err().contains("já existe"), "a.txt viraria b.txt, que fica");
        let r = Regras { prefixo: "2026 ".into(), extensao: ".TXT".into(), ..Default::default() };
        let plano = plano_renomear(p, &r).unwrap();
        assert_eq!(plano, vec![("a.txt".into(), "2026 a.txt".into()), ("b.txt".into(), "2026 b.txt".into())]);
        assert_eq!(aplicar_renomear(p, &plano).unwrap(), 2);
        assert_eq!(std::fs::read(p.join("2026 a.txt")).unwrap(), b"a.txt");
        assert!(p.join("c.md").exists() && !p.join("a.txt").exists());
        let r = Regras { trocar_de: "2026 ".into(), trocar_para: "../".into(), ..Default::default() };
        assert!(plano_renomear(p, &r).is_err(), "separador de pasta nunca entra no nome");
    }

    #[test]
    fn renomear_troca_em_cadeia() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        escreve(&p.join("1.txt"), b"um");
        escreve(&p.join("2.txt"), b"dois");
        let plano = vec![("1.txt".to_string(), "2.txt".to_string()), ("2.txt".to_string(), "1.txt".to_string())];
        aplicar_renomear(p, &plano).unwrap();
        assert_eq!(std::fs::read(p.join("1.txt")).unwrap(), b"dois");
        assert_eq!(std::fs::read(p.join("2.txt")).unwrap(), b"um");
    }

    #[test]
    fn compactar_deixa_segredo_de_fora_e_extrair_volta() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        escreve(&p.join("proj/src/main.rs"), b"fn main() {}");
        escreve(&p.join("proj/.env"), b"KEY=123");
        escreve(&p.join("proj/chave.pem"), b"-----BEGIN");
        let z = compactar(&Varredura::new(vec![]), &p.join("proj"), &p.join("proj.zip")).unwrap();
        assert_eq!(z["arquivos"], json!(1));
        assert_eq!(z["segredos_deixados_de_fora"], json!(2));
        // não sobrescreve: o segundo vira "proj (2).zip"
        let z2 = compactar(&Varredura::new(vec![]), &p.join("proj"), &p.join("proj.zip")).unwrap();
        assert!(z2["zip"].as_str().unwrap().ends_with("proj (2).zip"));
        assert!(compactar(&Varredura::new(vec![]), &p.join("proj"), &p.join("x.tar")).is_err());
        let e = extrair(&p.join("proj.zip"), &p.join("saida")).unwrap();
        let pasta = PathBuf::from(e["pasta"].as_str().unwrap());
        assert_eq!(std::fs::read(pasta.join("src/main.rs")).unwrap(), b"fn main() {}");
        assert!(!pasta.join(".env").exists());
        let e2 = extrair(&p.join("proj.zip"), &p.join("saida")).unwrap();
        assert_ne!(e2["pasta"], e["pasta"], "extrair de novo cria outra pasta");
    }

    #[test]
    fn extrair_recusa_caminho_que_sai_da_pasta() {
        let d = tempfile::tempdir().unwrap();
        let zp = d.path().join("mau.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        z.start_file("../../fora.txt", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"x").unwrap();
        z.finish().unwrap();
        assert!(extrair(&zp, &d.path().join("dest")).unwrap_err().contains("sai da pasta"));
        assert!(!d.path().join("fora.txt").exists());
        assert!(extrair(&d.path().join("x.rar"), d.path()).is_err());
    }

    #[test]
    fn limpar_so_apaga_o_velho_da_pasta_dada() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        escreve(&p.join("velho/a.tmp"), &[0u8; 2048]);
        escreve(&p.join("novo.tmp"), b"x");
        envelhecer(&p.join("velho/a.tmp"), 10);
        let r = limpar_temp(p, 2.0);
        assert_eq!(r["apagados"], json!(1));
        assert!(p.join("novo.tmp").exists() && !p.join("velho").exists());
    }
}
