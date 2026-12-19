//! F26.04 — Auditoria contínua das dependências do próprio Orion, ligada ao núcleo.
//!
//! O trabalho de cruzar o `Cargo.lock` com a base RustSec é do crate `orion-deps`; aqui ficam o
//! onde (pasta de dados, código-fonte do Orion neste computador), o quando (ao mudar o `Cargo.lock`, ao
//! mudar a base e uma vez por dia) e o que sai disso: o último relatório guardado, um aviso por falha
//! nova e as sugestões para a fila de automelhoria (F26.01).
//!
//! Verificar não usa rede. Atualizar a base sai para um destino fixo (o arquivo da RustSec no GitHub) e
//! vai ao registro de saídas sem conteúdo (REGRAS.md: toda saída de dado fica registrada, sem conteúdo);
//! no pânico, não sai (REGRAS.md: pânico é corte). O texto da base é conteúdo externo: título de aviso
//! nunca vira instrução para o modelo (REGRAS.md: conteúdo externo é dado, não instrução).

use orion_deps::{DbInfo, Kind, Reach, Report, Suggestion};
use orion_store::ops::Operations;
use orion_store::Store;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Último relatório, em JSON.
pub const META_RELATORIO: &str = "deps:relatorio";
/// Ponto de encaixe com a fila de automelhoria (F26.01): a lista atual de sugestões, em JSON
/// (`[orion_deps::Suggestion]`), trocada inteira a cada verificação. A chave de cada sugestão
/// (`deps:<pacote>@<versão>`) não muda enquanto o pacote e a versão forem os mesmos; sugestão que sumiu da
/// lista foi resolvida.
pub const META_SUGESTOES: &str = "automelhoria:sugestoes:dependencias";
/// Impressão digital do que a última verificação leu (Cargo.lock + base), para não refazer à toa.
const META_DIGITAL: &str = "deps:digital";
/// Quando a última verificação terminou (segundos desde 1970): sobrevive à recarga do núcleo.
const META_ULTIMA: &str = "deps:ultima";
/// Verificação completa ao menos uma vez por dia, mesmo sem mudança (a classificação depende do código
/// dos crates, que pode mudar sem o `Cargo.lock` mudar).
pub const INTERVALO_VERIFICACAO: Duration = Duration::from_secs(24 * 3600);
/// Com a opção semanal ligada, a base é baixada de novo quando passa disso.
pub const IDADE_BASE: Duration = Duration::from_secs(7 * 24 * 3600);

pub struct Auditoria {
    memory: Arc<Store>,
    ops: Arc<Operations>,
    data_dir: PathBuf,
    /// Pastas onde procurar o código-fonte do Orion (`ORION_REPOS`); as pastas dos projetos entram na hora.
    repos: Vec<PathBuf>,
    rodando: AtomicBool,
}

/// O que a tela mostra: relatório, sugestões, base e onde está o código.
pub fn estado_json(r: Option<&Report>, base: Result<DbInfo, String>, workspace: Option<&Path>, rodando: bool) -> Value {
    let sugestoes = r.map(orion_deps::suggestions).unwrap_or_default();
    // achados abertos já em texto, na ordem da fila, para a tela não refazer as regras
    let achados: Vec<Value> = r
        .map(|r| {
            r.open()
                .map(|f| {
                    json!({
                        "id": f.id, "pacote": f.package, "versao": f.version, "tipo": f.kind.label(),
                        "gravidade": f.severity.map(|s| s.label()), "nota": f.score,
                        "dentro": matches!(f.reach, Reach::Product | Reach::InLock) && matches!(f.kind, Kind::Vulnerability | Kind::Unsound),
                        "onde": orion_deps::suggest::where_line(f), "correcao": orion_deps::suggest::fix_line(f), "prioridade": f.priority,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "achados": achados,
        "relatorio": r,
        "resumo": r.map(orion_deps::headline),
        "sugestoes": sugestoes,
        "base": base.as_ref().ok(),
        "base_erro": base.as_ref().err(),
        "workspace": workspace.map(|w| w.display().to_string()),
        "rodando": rodando,
    })
}

/// Achados que merecem aviso: falha de segurança ou uso inseguro de memória que entra no executável.
fn importante(f: &orion_deps::Finding) -> bool {
    f.accepted.is_none() && matches!(f.kind, Kind::Vulnerability | Kind::Unsound) && matches!(f.reach, Reach::Product | Reach::InLock)
}

/// Texto do aviso para achados novos (que não estavam no relatório anterior). `None`: nada novo.
pub fn aviso_de_novos(anterior: Option<&Report>, novo: &Report) -> Option<String> {
    let ja: std::collections::HashSet<(&str, &str, &str)> = anterior.map(|a| a.findings.iter().map(|f| (f.id.as_str(), f.package.as_str(), f.version.as_str())).collect()).unwrap_or_default();
    let novos: Vec<&orion_deps::Finding> = novo.findings.iter().filter(|f| importante(f) && !ja.contains(&(f.id.as_str(), f.package.as_str(), f.version.as_str()))).collect();
    let primeiro = novos.first()?;
    let nota = match primeiro.severity {
        Some(s) => format!(", gravidade {}", s.label().to_lowercase()),
        None => String::new(),
    };
    let resto = if novos.len() > 1 { format!(" e mais {}", novos.len() - 1) } else { String::new() };
    Some(format!(
        "Dependências: {} {} tem {} ({}{nota}){resto}. Detalhes e correção em Configurações › Sistema › Dependências.",
        primeiro.package,
        primeiro.version,
        primeiro.kind.label().to_lowercase(),
        primeiro.id
    ))
}

impl Auditoria {
    pub fn new(memory: Arc<Store>, ops: Arc<Operations>, data_dir: PathBuf, repos: Vec<PathBuf>) -> Arc<Self> {
        Arc::new(Self { memory, ops, data_dir, repos, rodando: AtomicBool::new(false) })
    }

    pub fn rodando(&self) -> bool {
        self.rodando.load(Ordering::Relaxed)
    }

    /// Pastas candidatas: repositórios configurados, pastas dos projetos e as acima do executável.
    pub fn workspace(&self) -> Option<PathBuf> {
        let mut c = self.repos.clone();
        if let Ok(ps) = crate::projects::Projects::new(self.memory.clone()).list(false) {
            for p in ps {
                if let Some(r) = p.get("root").and_then(Value::as_str).map(str::trim).filter(|r| !r.is_empty()) {
                    c.push(PathBuf::from(r));
                }
            }
        }
        let exe = std::env::current_exe().ok();
        orion_deps::source::find_workspace(&c, exe.as_deref())
    }

    fn candidatos(&self) -> Vec<(PathBuf, &'static str)> {
        orion_deps::db_candidates(&self.data_dir, dirs::home_dir().as_deref())
    }

    pub fn base(&self) -> Result<DbInfo, String> {
        orion_deps::advisory::load_best(&self.candidatos()).map(|d| d.info).map_err(|e| e.to_string())
    }

    pub fn ultimo(&self) -> Option<Report> {
        self.memory.meta_get(META_RELATORIO).and_then(|t| serde_json::from_str(&t).ok())
    }

    /// Sugestões atuais para a fila de automelhoria (as do último relatório).
    pub fn sugestoes(&self) -> Vec<Suggestion> {
        self.memory.meta_get(META_SUGESTOES).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn estado(&self) -> Value {
        estado_json(self.ultimo().as_ref(), self.base(), self.workspace().as_deref(), self.rodando())
    }

    /// Tamanho e data do `Cargo.lock` e data do aviso mais novo da base.
    fn digital(ws: &Path, base: &DbInfo) -> String {
        let lock = std::fs::metadata(ws.join("Cargo.lock")).ok();
        let mtime = lock.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}|{}|{mtime}|{}|{}|{}", ws.display(), lock.map_or(0, |m| m.len()), base.newest, base.advisories, base.commit.clone().unwrap_or_default())
    }

    /// Precisa verificar agora: nunca verificou, o `Cargo.lock` ou a base mudaram, ou passou um dia.
    pub fn precisa_verificar(&self, agora: f64) -> bool {
        let (Some(ws), Ok(base)) = (self.workspace(), self.base()) else { return false };
        let mudou = self.memory.meta_get(META_DIGITAL).as_deref() != Some(Self::digital(&ws, &base).as_str());
        let ultima = self.memory.meta_get(META_ULTIMA).and_then(|t| t.parse::<f64>().ok());
        let velha = ultima.is_none_or(|t| agora - t >= INTERVALO_VERIFICACAO.as_secs_f64());
        mudou || velha
    }

    /// A base do Orion falta ou passou da idade (só a baixada pelo Orion conta: a do cargo-audit é de quem a mantém).
    pub fn base_velha(&self, agora: chrono::DateTime<chrono::Utc>) -> bool {
        let dir = orion_deps::db_dir(&self.data_dir);
        let Ok(b) = std::fs::read(dir.join(orion_deps::advisory::META_FILE)) else { return true };
        let Ok(m) = serde_json::from_slice::<orion_deps::advisory::FetchMeta>(&b) else { return true };
        chrono::DateTime::parse_from_rfc3339(&m.fetched_at).map_or(true, |t| agora.signed_duration_since(t).to_std().is_ok_and(|d| d >= IDADE_BASE))
    }

    /// Faz a verificação (bloqueia; chame fora do executor). Guarda o relatório e as sugestões e avisa de
    /// falha nova que entra no executável.
    pub fn verificar(&self) -> Result<Report, String> {
        if self.rodando.swap(true, Ordering::SeqCst) {
            return Err("A verificação de dependências já está rodando.".into());
        }
        let r = self.verificar_agora();
        self.rodando.store(false, Ordering::SeqCst);
        r
    }

    fn verificar_agora(&self) -> Result<Report, String> {
        let ws = self.workspace().ok_or("Não achei o código-fonte do Orion neste computador. Adicione a pasta do repositório em Repositórios (ORION_REPOS) ou como pasta de um projeto.")?;
        let db = orion_deps::advisory::load_best(&self.candidatos()).map_err(|e| format!("Sem base de avisos: {e}. Use Atualizar a base."))?;
        // achado só do Cargo de verdade: o caminho vem do PATH do sistema, nunca de texto
        let cargo = crate::util::which("cargo").or_else(|| dirs::home_dir().map(|h| h.join(".cargo").join("bin").join(if cfg!(windows) { "cargo.exe" } else { "cargo" })).filter(|p| p.is_file()));
        let env = crate::util::env_limpo();
        let agora = chrono::Local::now().to_rfc3339();
        let report = orion_deps::check(&ws, &db, cargo.as_deref(), &env, &agora).map_err(|e| e.to_string())?;
        let anterior = self.ultimo();
        let texto = serde_json::to_string(&report).map_err(|e| e.to_string())?;
        let _ = self.memory.meta_set(META_RELATORIO, Some(&texto));
        let sugestoes = orion_deps::suggestions(&report);
        let _ = self.memory.meta_set(META_SUGESTOES, Some(&serde_json::to_string(&sugestoes).map_err(|e| e.to_string())?));
        let _ = self.memory.meta_set(META_DIGITAL, Some(&Self::digital(&ws, &db.info)));
        let _ = self.memory.meta_set(META_ULTIMA, Some(&crate::util::agora().to_string()));
        if let Some(aviso) = aviso_de_novos(anterior.as_ref(), &report) {
            let marca = format!("deps:aviso:{}", chrono::Local::now().format("%Y%m%d%H%M%S"));
            let _ = self.ops.notify("dependencias", &aviso, Some(&marca), false);
        }
        tracing::info!(target: "orion.audit", "dependencias verificadas pacotes={} achados={} abertos={} preciso={}", report.packages, report.findings.len(), report.open().count(), report.precise);
        Ok(report)
    }

    /// Baixa a base da RustSec e troca a local (bloqueia). Quem chama confere o pânico antes.
    pub fn atualizar_base(&self) -> Result<DbInfo, String> {
        // F27.02: no modo offline nada sai do computador; a verificação segue com a base local
        orion_ai::rede::exigir_online("o download da base do RustSec").map_err(|e| e.to_string())?;
        let mut m = orion_ai::saidas::medir("rustsec", "dependencias", "", 0, "arquivo");
        let bytes = orion_deps::update::download(orion_deps::update::ARCHIVE_URL, Duration::from_secs(60)).map_err(|e| format!("Não baixei a base: {e}"))?;
        m.bytes_in = bytes.len();
        m.ok = true;
        drop(m);
        let info = orion_deps::update::install_zip(&bytes, &orion_deps::db_dir(&self.data_dir), &chrono::Utc::now().to_rfc3339()).map_err(|e| format!("Base baixada não serviu: {e}"))?;
        tracing::info!(target: "orion.audit", "base de dependencias atualizada avisos={} mais_novo={}", info.advisories, info.newest);
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orion_deps::cvss::Severity;
    use orion_deps::usage::Usage;
    use orion_deps::{Finding, Fix};

    fn f(id: &str, kind: Kind, reach: Reach) -> Finding {
        Finding {
            id: id.into(),
            package: "quick-xml".into(),
            version: "0.38.4".into(),
            kind,
            title: "t".into(),
            summary: String::new(),
            url: None,
            aliases: vec![],
            date: String::new(),
            score: Some(7.5),
            severity: Some(Severity::High),
            reach,
            path: vec![],
            functions: vec![],
            usage: Usage::WholePackage,
            patched: vec![],
            fix: Fix::NoFixedVersion,
            accepted: None,
            priority: 80,
        }
    }

    fn rel(findings: Vec<Finding>) -> Report {
        Report { generated_at: String::new(), workspace: None, precise: true, target: String::new(), packages: 1, db: Default::default(), findings, not_applicable: vec![], notes: vec![] }
    }

    #[test]
    fn avisa_so_do_que_e_novo_e_entra_no_orion() {
        let antes = rel(vec![f("RUSTSEC-2026-0001", Kind::Vulnerability, Reach::Product)]);
        let depois = rel(vec![
            f("RUSTSEC-2026-0001", Kind::Vulnerability, Reach::Product),
            f("RUSTSEC-2026-0002", Kind::Unmaintained, Reach::Product),
            f("RUSTSEC-2026-0003", Kind::Vulnerability, Reach::OutsideProduct),
        ]);
        assert_eq!(aviso_de_novos(Some(&antes), &depois), None);
        let mais = rel(vec![f("RUSTSEC-2026-0001", Kind::Vulnerability, Reach::Product), f("RUSTSEC-2026-0004", Kind::Vulnerability, Reach::Product)]);
        let t = aviso_de_novos(Some(&antes), &mais).unwrap();
        assert!(t.starts_with("Dependências: quick-xml 0.38.4 tem falha de segurança (RUSTSEC-2026-0004, gravidade alta)."), "{t}");
        assert!(aviso_de_novos(None, &antes).is_some());
    }
}
