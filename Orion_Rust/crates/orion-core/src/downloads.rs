//! Organizador de Downloads com regras suas (E9.4, REGRAS.md: automação sua vale pelo arquivo
//! concedido).
//!
//! `<dados>/regras_downloads.yaml`: pasta opcional e `regras` (extensões, tipo, padrão de nome,
//! destino). Com `por_tipo` (F12.05), o que nenhuma regra pegou e tem tipo conhecido vai para a
//! subpasta do tipo (`Imagens`, `Documentos`, `Instaladores`…) dentro da pasta indicada.
//! Só roda depois de `orion downloads conceder` (SHA-256 do arquivo). Move só arquivos soltos da
//! pasta (nada de subpasta, link, arquivo em download ou parado há menos de 30 s), nunca apaga nem
//! sobrescreve (o repetido ganha ` (2)`), só para destinos que a política de escrita aceitaria sem
//! perguntar e registra cada movimento para desfazer. O que não casa fica onde está.

use crate::automacao::{hash_do_arquivo, yaml_para_json, Concessoes};
use orion_policy::PathGuard;
use orion_store::Store;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const TIPO: &str = "downloads";
pub const NOME: &str = "regras";
pub const MAX_ARQUIVO: u64 = 16 * 1024;
pub const PARCIAIS: [&str; 6] = [".crdownload", ".part", ".partial", ".tmp", ".download", ".opdownload"];
pub const PARADO_S: f64 = 30.0;
pub const LOG_KEY: &str = "downloads:log";
pub const MAX_LOG: usize = 500;

/// Tipos de arquivo da categorização (F12.05): chave usada no YAML, subpasta criada por `por_tipo`
/// e extensões. Uma extensão pertence a um tipo só; o que não está aqui não tem tipo e fica onde está.
/// Executável e script (`.exe`, `.msi`, `.ps1`, `.bat`…) ficam de fora de propósito: a política de
/// escrita os recusa (REGRAS.md: código, persona e política imutáveis para as ferramentas).
pub const CATEGORIAS: [(&str, &str, &[&str]); 12] = [
    ("documentos", "Documentos", &["pdf", "doc", "docx", "odt", "rtf", "pages"]),
    ("planilhas", "Planilhas", &["xls", "xlsx", "xlsm", "ods", "numbers"]),
    ("apresentacoes", "Apresentações", &["ppt", "pptx", "odp", "key"]),
    ("imagens", "Imagens", &["jpg", "jpeg", "png", "gif", "bmp", "webp", "svg", "heic", "heif", "tif", "tiff", "ico", "avif", "psd"]),
    ("videos", "Vídeos", &["mp4", "mkv", "avi", "mov", "wmv", "webm", "flv", "m4v"]),
    ("audio", "Áudio", &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"]),
    ("compactados", "Compactados", &["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst"]),
    ("instaladores", "Instaladores", &["msix", "msixbundle", "appx", "dmg", "pkg", "deb", "rpm", "appimage", "apk"]),
    ("imagens_de_disco", "Imagens de disco", &["iso", "img", "vhd", "vhdx"]),
    ("codigo", "Código", &["py", "js", "ts", "rs", "go", "java", "c", "cpp", "h", "cs", "html", "css", "sh", "ipynb"]),
    ("texto", "Texto", &["txt", "md", "csv", "json", "xml", "yaml", "yml", "log"]),
    ("fontes", "Fontes", &["ttf", "otf", "woff", "woff2"]),
];

/// Extensão em minúsculas, sem o ponto. `arquivo.tar.gz` dá `gz`; nome sem ponto dá vazio.
fn extensao(nome: &str) -> String {
    nome.rsplit_once('.').filter(|(base, _)| !base.is_empty()).map(|x| x.1.to_lowercase()).unwrap_or_default()
}

/// O tipo de um arquivo pelo nome: (chave, subpasta). `None` para extensão desconhecida.
pub fn tipo_do_arquivo(nome: &str) -> Option<(&'static str, &'static str)> {
    let ext = extensao(nome);
    CATEGORIAS.iter().find(|(_, _, exts)| exts.contains(&ext.as_str())).map(|(k, pasta, _)| (*k, *pasta))
}

fn extensoes_do_tipo(chave: &str) -> Option<&'static [&'static str]> {
    CATEGORIAS.iter().find(|(k, _, _)| *k == chave).map(|(_, _, e)| *e)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regra {
    #[serde(default)]
    pub extensoes: Vec<String>,
    /// Tipo da tabela `CATEGORIAS` (F12.05): casa com qualquer extensão dele, além das de `extensoes`.
    #[serde(default)]
    pub tipo: Option<String>,
    #[serde(default)]
    pub padrao: Option<String>,
    pub destino: String,
}

impl Regra {
    pub fn validar(&mut self) -> Result<(), String> {
        if self.extensoes.len() > 20 {
            return Err("extensoes: no máximo 20".into());
        }
        self.extensoes = self.extensoes.iter().filter(|e| !e.trim().is_empty()).map(|e| e.to_lowercase().trim_start_matches('.').to_string()).collect();
        if let Some(t) = &self.tipo {
            let t = t.trim().to_lowercase();
            if extensoes_do_tipo(&t).is_none() {
                return Err(format!("tipo '{t}' desconhecido; use um de: {}", CATEGORIAS.iter().map(|c| c.0).collect::<Vec<_>>().join(", ")));
            }
            self.tipo = Some(t);
        }
        if self.padrao.as_ref().is_some_and(|p| p.contains('/') || p.contains('\\')) {
            return Err("o padrão é só de nome de arquivo, sem caminho".into());
        }
        if self.padrao.as_ref().is_some_and(|p| p.chars().count() > 100) || !(1..=400).contains(&self.destino.chars().count()) {
            return Err("campo fora do limite".into());
        }
        Ok(())
    }

    pub fn casa(&self, nome: &str) -> bool {
        let do_tipo = self.tipo.as_deref().and_then(extensoes_do_tipo).unwrap_or(&[]);
        if self.extensoes.is_empty() && do_tipo.is_empty() && self.padrao.is_none() {
            return false; // regra sem condição não casa com tudo por engano
        }
        let ext = extensao(nome);
        if (!self.extensoes.is_empty() || !do_tipo.is_empty()) && !self.extensoes.contains(&ext) && !do_tipo.contains(&ext.as_str()) {
            return false;
        }
        self.padrao.as_ref().is_none_or(|p| fnmatch(&p.to_lowercase(), &nome.to_lowercase()))
    }
}

/// `*` e `?` como no `fnmatch`.
pub fn fnmatch(padrao: &str, texto: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (padrao.chars().collect(), texto.chars().collect());
    let (mut i, mut j, mut estrela, mut marca) = (0, 0, None, 0);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) && p[i] != '*' {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            estrela = Some(i);
            marca = j;
            i += 1;
        } else if let Some(e) = estrela {
            i = e + 1;
            marca += 1;
            j = marca;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regras {
    #[serde(default)]
    pub pasta: Option<String>,
    /// Mais pastas organizadas pelas mesmas regras, como `~/Desktop` (F25.02). Até 5.
    #[serde(default)]
    pub pastas: Vec<String>,
    /// Categorização por tipo (F12.05): pasta onde nascem as subpastas por tipo (`~/Downloads` deixa
    /// tudo dentro da própria Downloads). Vale para o que nenhuma regra pegou.
    #[serde(default)]
    pub por_tipo: Option<String>,
    #[serde(default)]
    pub regras: Vec<Regra>,
}

impl Regras {
    /// Os mesmos limites para o arquivo lido e para o que a janela grava.
    pub fn validar(&mut self) -> Result<(), String> {
        if self.regras.len() > 50 || (self.regras.is_empty() && self.por_tipo.is_none()) {
            return Err("regras: entre 1 e 50 (ou só por_tipo)".into());
        }
        let longo = |p: &String| p.chars().count() > 400 || p.trim().is_empty();
        if self.pasta.as_ref().is_some_and(longo) || self.por_tipo.as_ref().is_some_and(longo) || self.pastas.len() > 5 || self.pastas.iter().any(longo) {
            return Err("pasta: no máximo 400 caracteres; pastas: até 5".into());
        }
        for x in &mut self.regras {
            x.validar()?;
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct Relatorio {
    pub movidos: Vec<Value>,
    pub ficaram: usize,
    pub recusados: Vec<String>,
    /// ok | nao_concedida | sem_regras | erro
    pub status: String,
}

pub struct Downloads {
    pub arquivo: PathBuf,
    memory: Arc<Store>,
    guard: PathGuard,
    pub concessoes: Concessoes,
    padrao: PathBuf,
}

pub fn expandir(p: &str) -> PathBuf {
    // `~\` também: no Windows o arquivo de regras pode vir com barra invertida
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")).or(if p == "~" { Some("") } else { None }) {
        Some(resto) => dirs_home().join(resto),
        None => PathBuf::from(p),
    }
}

pub fn dirs_home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

fn livre(alvo: &Path) -> std::io::Result<PathBuf> {
    if !alvo.exists() {
        return Ok(alvo.into());
    }
    let (stem, ext) = (alvo.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), alvo.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    for n in 2..1000 {
        let c = alvo.with_file_name(format!("{stem} ({n}){ext}"));
        if !c.exists() {
            return Ok(c);
        }
    }
    Err(std::io::Error::other("sem nome livre no destino"))
}

fn mover(de: &Path, para: &Path) -> std::io::Result<()> {
    if let Some(d) = para.parent() {
        std::fs::create_dir_all(d)?;
    }
    if std::fs::rename(de, para).is_err() {
        std::fs::copy(de, para)?;
        std::fs::remove_file(de)?;
    }
    Ok(())
}

impl Downloads {
    pub fn new(arquivo: PathBuf, memory: Arc<Store>, guard: PathGuard) -> Self {
        Downloads { arquivo, concessoes: Concessoes::new(memory.clone()), memory, guard, padrao: dirs_home().join("Downloads") }
    }

    /// (regras, hash, erro). Sem arquivo: (None, "", "").
    pub fn carregar(&self) -> (Option<Regras>, String, String) {
        if !self.arquivo.is_file() {
            return (None, String::new(), String::new());
        }
        let r = (|| -> Result<(Regras, String), String> {
            let meta = std::fs::symlink_metadata(&self.arquivo).map_err(|e| e.to_string())?;
            if meta.file_type().is_symlink() || meta.len() > MAX_ARQUIVO {
                return Err("arquivo grande demais ou link".into());
            }
            let h = hash_do_arquivo(&self.arquivo).map_err(|e| e.to_string())?;
            let texto = std::fs::read_to_string(&self.arquivo).map_err(|e| e.to_string())?;
            let y = yaml_para_json(&texto)?;
            if !y.is_object() {
                return Err("o arquivo precisa ser um mapa YAML".into());
            }
            let mut r: Regras = serde_json::from_value(y).map_err(|e| e.to_string())?;
            r.validar()?;
            Ok((r, h))
        })();
        match r {
            Ok((r, h)) => (Some(r), h, String::new()),
            Err(e) => (None, String::new(), e.chars().take(300).collect()),
        }
    }

    fn pasta(&self, r: Option<&Regras>) -> PathBuf {
        r.and_then(|r| r.pasta.as_deref()).map(expandir).unwrap_or_else(|| self.padrao.clone())
    }

    /// A pasta principal e as extras (`pastas`), sem repetir.
    fn todas_as_pastas(&self, r: &Regras) -> Vec<PathBuf> {
        let mut v = vec![self.pasta(Some(r))];
        for p in &r.pastas {
            let p = expandir(p);
            if !v.contains(&p) {
                v.push(p);
            }
        }
        v
    }

    pub fn estado(&self) -> Value {
        let (r, h, erro) = self.carregar();
        json!({
            "arquivo": self.arquivo.display().to_string(), "existe": self.arquivo.is_file(),
            "erro": if erro.is_empty() { Value::Null } else { json!(erro) },
            "estado": if r.is_some() { self.concessoes.estado(TIPO, NOME, &h) } else { "sem_concessao" },
            "regras": r.as_ref().map(|r| r.regras.len()).unwrap_or(0),
            "por_tipo": r.as_ref().and_then(|r| r.por_tipo.as_deref()).map(|p| expandir(p).display().to_string()),
            "pasta": self.pasta(r.as_ref()).display().to_string(),
            "pastas": r.as_ref().map(|r| self.todas_as_pastas(r).iter().map(|p| p.display().to_string()).collect::<Vec<_>>()).unwrap_or_default(),
        })
    }

    pub fn conceder(&self) -> Result<Value, String> {
        let (r, h, erro) = self.carregar();
        if r.is_none() {
            return Err(if erro.is_empty() { "não há regras_downloads.yaml".into() } else { erro });
        }
        self.concessoes.conceder(TIPO, NOME, &h).map_err(|e| e.to_string())?;
        Ok(self.estado())
    }

    pub fn revogar(&self) -> bool {
        self.concessoes.revogar(TIPO, NOME).unwrap_or(false)
    }

    pub fn rodar(&self, simular: bool) -> Relatorio {
        let (r, h, _) = self.carregar();
        let mut rel = Relatorio { status: "ok".into(), ..Default::default() };
        let Some(regras) = r else {
            rel.status = "sem_regras".into();
            return rel;
        };
        if self.concessoes.estado(TIPO, NOME, &h) != "concedida" {
            rel.status = "nao_concedida".into();
            return rel;
        }
        let mut arquivos: Vec<PathBuf> = vec![];
        let mut lidas = 0;
        for pasta in self.todas_as_pastas(&regras) {
            if let Ok(rd) = std::fs::read_dir(&pasta) {
                lidas += 1;
                let mut a: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                a.sort();
                arquivos.extend(a);
            }
        }
        if lidas == 0 {
            rel.status = "erro".into();
            return rel;
        }
        let agora = crate::util::agora();
        for f in arquivos {
            let Ok(meta) = std::fs::symlink_metadata(&f) else { continue };
            let nome = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if meta.file_type().is_symlink() || !meta.is_file() || nome.starts_with('.') {
                continue;
            }
            let mtime = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            if PARCIAIS.iter().any(|p| nome.to_lowercase().ends_with(p)) || agora - mtime < PARADO_S {
                rel.ficaram += 1;
                continue;
            }
            // a regra sua vem antes; sem regra, o tipo do arquivo (F12.05); sem tipo, fica
            let (destino_dir, motivo) = if let Some((i, regra)) = regras.regras.iter().enumerate().find(|(_, r)| r.casa(&nome)) {
                (expandir(&regra.destino), format!("regra {}", i + 1))
            } else if let (Some(base), Some((chave, sub))) = (regras.por_tipo.as_deref(), tipo_do_arquivo(&nome)) {
                (expandir(base).join(sub), format!("tipo {chave}"))
            } else {
                rel.ficaram += 1;
                continue;
            };
            if let Some(recusa) = self.guard.check_write(&destino_dir.join(&nome).to_string_lossy()) {
                rel.recusados.push(format!("{nome}: {recusa}"));
                continue;
            }
            let Ok(alvo) = livre(&destino_dir.join(&nome)) else { continue };
            if !simular {
                if mover(&f, &alvo).is_err() {
                    rel.recusados.push(format!("{nome}: não consegui mover"));
                    continue;
                }
                self.registrar(&f, &alvo);
            }
            rel.movidos.push(json!({"de": f.display().to_string(), "para": alvo.display().to_string(), "por": motivo}));
        }
        rel
    }

    fn log(&self) -> Vec<Value> {
        self.memory.meta_get(LOG_KEY).and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }

    fn salvar_log(&self, l: &[Value]) {
        let _ = self.memory.meta_set(LOG_KEY, Some(&serde_json::to_string(l).unwrap_or_else(|_| "[]".into())));
    }

    fn registrar(&self, de: &Path, para: &Path) {
        let mut l = self.log();
        l.push(json!({"ts": crate::util::agora(), "de": de.display().to_string(), "para": para.display().to_string(), "desfeito": false}));
        let n = l.len();
        self.salvar_log(&l[n.saturating_sub(MAX_LOG)..]);
    }

    pub fn historico(&self, limite: usize) -> Vec<Value> {
        self.log().into_iter().rev().take(limite.clamp(1, MAX_LOG)).collect()
    }

    /// `ultimo` desfaz o último movimento; `hoje` desfaz todos de hoje e `7dias` os dos últimos 7 dias
    /// (do mais novo ao mais velho). Só volta o que ainda está onde foi posto e cujo lugar de origem está livre.
    pub fn desfazer(&self, escopo: &str) -> Result<Value, String> {
        if !["ultimo", "hoje", "7dias"].contains(&escopo) {
            return Err("escopo: ultimo, hoje ou 7dias".into());
        }
        let mut lista = self.log();
        let inicio = {
            use chrono::TimeZone;
            let d = crate::util::local(crate::util::agora()).date_naive().and_hms_opt(0, 0, 0).unwrap();
            let hoje = chrono::Local.from_local_datetime(&d).earliest().map(|x| x.timestamp() as f64).unwrap_or(0.0);
            if escopo == "7dias" { hoje - 6.0 * 86_400.0 } else { hoje }
        };
        let mut candidatos: Vec<usize> = (0..lista.len()).rev().filter(|&i| lista[i]["desfeito"] != json!(true) && (escopo == "ultimo" || lista[i]["ts"].as_f64().unwrap_or(0.0) >= inicio)).collect();
        if escopo == "ultimo" {
            candidatos.truncate(1);
        }
        let (mut desfeitos, mut pulados) = (vec![], vec![]);
        for i in candidatos {
            let (origem, atual) = (PathBuf::from(lista[i]["de"].as_str().unwrap_or("")), PathBuf::from(lista[i]["para"].as_str().unwrap_or("")));
            let nome = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !atual.is_file() {
                pulados.push(format!("{}: não está mais onde foi posto", nome(&atual)));
            } else if origem.exists() {
                pulados.push(format!("{}: o lugar de origem já está ocupado", nome(&origem)));
            } else if mover(&atual, &origem).is_ok() {
                lista[i]["desfeito"] = json!(true);
                desfeitos.push(lista[i]["de"].clone());
            }
        }
        self.salvar_log(&lista);
        Ok(json!({"desfeitos": desfeitos, "pulados": pulados}))
    }
}

pub const EXEMPLO: &str = "\
# Regras de Downloads. Para valer: orion downloads conceder
pasta: ~/Downloads
# pastas: [~/Desktop]   # mais pastas organizadas pelas mesmas regras (até 5)
# O que nenhuma regra pegou vai para a subpasta do tipo (Imagens, Documentos, Instaladores…).
# Apague a linha abaixo para deixar o resto onde está.
por_tipo: ~/Downloads
regras:
  - {extensoes: [pdf], padrao: \"fatura*\", destino: ~/Documents/Faturas}
  - {tipo: imagens, padrao: \"screenshot*\", destino: ~/Pictures/Capturas}
# Tipos: documentos, planilhas, apresentacoes, imagens, videos, audio, compactados,
# instaladores, imagens_de_disco, codigo, texto, fontes
";

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tipo_pelo_nome() {
        assert_eq!(tipo_do_arquivo("Foto.JPEG"), Some(("imagens", "Imagens")));
        assert_eq!(tipo_do_arquivo("backup.tar.gz").map(|t| t.0), Some("compactados"));
        assert_eq!(tipo_do_arquivo("App.msix").map(|t| t.0), Some("instaladores"));
        assert_eq!(tipo_do_arquivo("Setup.exe"), None);
        assert_eq!(tipo_do_arquivo("LEIAME"), None);
        assert_eq!(tipo_do_arquivo(".pdf"), None);
        assert_eq!(tipo_do_arquivo("x.desconhecida"), None);
    }

    #[test]
    fn cada_extensao_tem_um_tipo_so() {
        let mut vistas = std::collections::HashSet::new();
        for (_, _, exts) in CATEGORIAS {
            for e in exts {
                assert!(vistas.insert(*e), "extensão repetida: {e}");
            }
        }
    }

    #[test]
    fn regra_por_tipo_soma_com_extensoes() {
        let mut r = Regra { extensoes: vec![".TXT".into()], tipo: Some(" Imagens ".into()), padrao: None, destino: "~/x".into() };
        r.validar().unwrap();
        assert_eq!(r.tipo.as_deref(), Some("imagens"));
        assert!(r.casa("a.png") && r.casa("b.txt") && !r.casa("c.pdf"));
        let mut ruim = Regra { extensoes: vec![], tipo: Some("filmes".into()), padrao: None, destino: "~/x".into() };
        assert!(ruim.validar().is_err());
    }
}
