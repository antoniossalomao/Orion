//! Fila de automelhoria (F26.01, ADR 0010): o que o Orion percebeu que pode melhorar nele mesmo.
//!
//! Só entra evidência de um tipo conhecido ([`Evidence`]) que aponta código do repositório, com o trecho
//! lido ([`super::source`]). A mesma evidência soma ocorrências na mesma sugestão (impressão digital sem a
//! linha). A confiança vem da fórmula da fonte; abaixo de [`MIN_OPEN`] a sugestão fica em observação.
//!
//! Estados: `watching` (em observação) → `open` (aberta) → `claimed` (a F26.02 pegou) → `done` (PR aberto);
//! `dismissed` (você descartou; não volta sozinha) e `resolved` (a evidência sumiu; volta se reaparecer).
//! A fila só propõe: nada aqui muda código (REGRAS.md: auto-modificação do código exige aprovação explícita).

use super::evidence::{clean_text, Aggregate, Area, Category, Evidence, Locate, Source, Verdict, MIN_OPEN};
use super::source::{Miss, Repo, Resolved};
use orion_store::Store;
use parking_lot::RwLock;
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Arc;

/// Teto de sugestões guardadas (as resolvidas e descartadas mais antigas saem primeiro).
pub const MAX_ITEMS: i64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Watching,
    Open,
    Claimed,
    Done,
    Dismissed,
    Resolved,
}

impl Status {
    pub const ALL: [Status; 6] = [Status::Watching, Status::Open, Status::Claimed, Status::Done, Status::Dismissed, Status::Resolved];

    pub fn as_str(self) -> &'static str {
        match self {
            Status::Watching => "watching",
            Status::Open => "open",
            Status::Claimed => "claimed",
            Status::Done => "done",
            Status::Dismissed => "dismissed",
            Status::Resolved => "resolved",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|x| x.as_str() == s)
    }
}

/// Por que uma evidência não entrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    /// Automelhoria desligada ou repositório não configurado.
    NoRepo,
    /// O local é de fora do repositório (biblioteca de terceiros, `std`).
    OutsideRepo,
    /// O arquivo não existe no repositório.
    FileMissing,
    /// A linha não existe no arquivo.
    LineOutOfRange,
    /// A evidência não basta (poucas amostras, teste que passou sem sugestão, aviso informativo).
    NotEnough,
}

impl Rejection {
    pub fn as_str(self) -> &'static str {
        match self {
            Rejection::NoRepo => "sem_repositorio",
            Rejection::OutsideRepo => "fora_do_repositorio",
            Rejection::FileMissing => "arquivo_inexistente",
            Rejection::LineOutOfRange => "linha_inexistente",
            Rejection::NotEnough => "evidencia_insuficiente",
        }
    }
}

impl From<Miss> for Rejection {
    fn from(m: Miss) -> Self {
        match m {
            Miss::OutsideRepo => Rejection::OutsideRepo,
            Miss::FileMissing => Rejection::FileMissing,
            Miss::LineOutOfRange => Rejection::LineOutOfRange,
        }
    }
}

/// Resultado de [`Queue::register`].
#[derive(Debug, Clone, PartialEq)]
pub enum Registered {
    New { id: i64, fingerprint: String },
    Updated { id: i64, fingerprint: String },
    Resolved { id: i64, fingerprint: String },
    Rejected(Rejection),
}

impl Registered {
    pub fn fingerprint(&self) -> Option<&str> {
        match self {
            Registered::New { fingerprint, .. } | Registered::Updated { fingerprint, .. } | Registered::Resolved { fingerprint, .. } => Some(fingerprint),
            Registered::Rejected(_) => None,
        }
    }
}

/// Uma sugestão como a tela e a F26.02 a veem.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: i64,
    pub fingerprint: String,
    pub source: String,
    pub category: String,
    pub area: String,
    pub subject: String,
    pub title: String,
    pub path: String,
    pub line: i64,
    pub symbol: String,
    pub snippet: String,
    pub commit: String,
    pub approximate: bool,
    /// Última evidência e agregados.
    pub evidence: Value,
    pub confidence: f64,
    pub occurrences: i64,
    pub status: String,
    pub claimed_by: String,
    pub result: String,
    pub first_seen: f64,
    pub last_seen: f64,
}

/// Filtro da lista.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub statuses: Vec<Status>,
    pub categories: Vec<Category>,
    pub min_confidence: Option<f64>,
    pub limit: Option<i64>,
}

/// Resultado de [`Queue::reverify`]: o código da sugestão ainda está no `HEAD`?
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verification {
    pub head: String,
    pub file_exists: bool,
    /// A linha marcada do trecho ainda existe no arquivo (comparando o texto, não o número).
    pub line_present: bool,
    /// Linha atual desse texto no `HEAD`, se achada.
    pub current_line: Option<u32>,
    pub symbol_present: bool,
}

pub struct Queue {
    store: Arc<Store>,
    repo: RwLock<Option<Repo>>,
}

/// AAAA-MM-DD local de um epoch.
fn dia(ts: f64) -> String {
    crate::util::local(ts).format("%Y-%m-%d").to_string()
}

fn impressao(source: Source, path: &str, symbol: &str, subject: &str) -> String {
    let mut h = Sha256::new();
    for parte in [source.as_str(), path, symbol, subject] {
        h.update(parte.as_bytes());
        h.update([0u8]);
    }
    hex::encode(&h.finalize()[..16])
}

fn s(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn linha_para_item(m: &Map<String, Value>) -> Item {
    Item {
        id: m.get("id").and_then(Value::as_i64).unwrap_or(0),
        fingerprint: s(m, "fingerprint"),
        source: s(m, "source"),
        category: s(m, "category"),
        area: s(m, "area"),
        subject: s(m, "subject"),
        title: s(m, "title"),
        path: s(m, "path"),
        line: m.get("line").and_then(Value::as_i64).unwrap_or(0),
        symbol: s(m, "symbol"),
        snippet: s(m, "snippet"),
        commit: s(m, "commit_sha"),
        approximate: m.get("approximate").and_then(Value::as_i64).unwrap_or(0) != 0,
        evidence: serde_json::from_str(&s(m, "evidence")).unwrap_or(Value::Null),
        confidence: m.get("confidence").and_then(Value::as_f64).unwrap_or(0.0),
        occurrences: m.get("occurrences").and_then(Value::as_i64).unwrap_or(0),
        status: s(m, "status"),
        claimed_by: s(m, "claimed_by"),
        result: s(m, "result"),
        first_seen: m.get("first_seen").and_then(Value::as_f64).unwrap_or(0.0),
        last_seen: m.get("last_seen").and_then(Value::as_f64).unwrap_or(0.0),
    }
}

/// Evidência com os textos limpos (REGRAS.md: segredos nunca em log; conteúdo externo é dado).
fn limpa(ev: Evidence) -> Evidence {
    let c = |t: String| clean_text(&t, super::evidence::MAX_MESSAGE);
    let curto = |t: String| clean_text(&t, 120);
    match ev {
        Evidence::Panic { message, location, commit } => Evidence::Panic { message: c(message), location, commit },
        Evidence::RecurringError { message, target, location, commit } => Evidence::RecurringError { message: c(message), target: curto(target), location, commit },
        Evidence::Compiler { tool, code, level, message, location, machine_applicable, commit } => {
            Evidence::Compiler { tool: curto(tool), code: code.map(curto), level: curto(level), message: c(message), location, machine_applicable, commit }
        }
        Evidence::Test { name, passed, message, location, commit } => Evidence::Test { name: curto(name), passed, message: c(message), location, commit },
        Evidence::Ci { level, title, message, location, commit } => Evidence::Ci { level: curto(level), title: curto(title), message: c(message), location, commit },
        Evidence::Advisory { id, package, version, title, kind, patched, commit } => {
            Evidence::Advisory { id: curto(id), package: curto(package), version: curto(version), title: c(title), kind: curto(kind), patched: patched.into_iter().take(10).map(curto).collect(), commit }
        }
        Evidence::Outdated { package, current, compatible, latest, manifest, commit } => {
            Evidence::Outdated { package: curto(package), current: curto(current), compatible: compatible.map(curto), latest: curto(latest), manifest, commit }
        }
        Evidence::MissingTool { name, session, location, commit } => Evidence::MissingTool { name: curto(name), session, location, commit },
        other => other,
    }
}

impl Queue {
    pub fn new(store: Arc<Store>) -> Self {
        Queue { store, repo: RwLock::new(None) }
    }

    /// Repositório do Orion onde as evidências são conferidas. `false` se a pasta não é o repositório.
    pub fn set_repo(&self, root: Option<&std::path::Path>) -> bool {
        let r = root.and_then(Repo::open);
        let ok = r.is_some();
        *self.repo.write() = r;
        ok
    }

    pub fn repo(&self) -> Option<Repo> {
        self.repo.read().clone()
    }

    fn rejeitar(&self, r: Rejection) -> Registered {
        let _ = self.store.counter_incr(&format!("automelhoria:recusada:{}", r.as_str()), 1);
        Registered::Rejected(r)
    }

    /// Registra uma evidência: nova sugestão, mais uma ocorrência de uma que existe, ou recusa.
    pub fn register(&self, ev: Evidence) -> Registered {
        let Some(repo) = self.repo() else { return self.rejeitar(Rejection::NoRepo) };
        let ev = limpa(ev);
        let source = ev.source();
        let subject = ev.subject();
        // teste que passou: só atualiza a sugestão que já existe para ele
        if let Evidence::Test { passed: true, name, .. } = &ev {
            return self.teste_passou(&ev, name);
        }
        let resolvido: Result<Resolved, Miss> = match ev.locate() {
            Locate::File(l) => repo.resolve(l, ev.commit()),
            Locate::Lockfile { package, version } => repo.resolve_lockfile(package, version, ev.commit()),
            Locate::Manifest { package, manifest } => repo.resolve_manifest(package, manifest, ev.commit()),
            Locate::None => return self.rejeitar(Rejection::NotEnough),
        };
        let r = match resolvido {
            Ok(r) => r,
            Err(m) => return self.rejeitar(m.into()),
        };
        let fp = impressao(source, &r.path, &r.symbol, &subject);
        let agora = self.store.now();
        let existente = self.store.query("SELECT * FROM self_improve_items WHERE fingerprint=?", &[&fp]).ok().and_then(|v| v.into_iter().next()).map(|m| linha_para_item(&m));
        let mut agg: Aggregate = existente.as_ref().and_then(|i| serde_json::from_value(i.evidence["aggregate"].clone()).ok()).unwrap_or_default();
        agg.add_day(&dia(agora));
        agg.add_line(r.line);
        if let Evidence::MissingTool { session, .. } = &ev {
            agg.add_session(session);
        }
        if let Evidence::Test { passed: false, .. } = &ev {
            agg.runs += 1;
            agg.failures += 1;
            agg.pass_streak = 0;
        }
        let ocorrencias = existente.as_ref().map(|i| i.occurrences as u32 + 1).unwrap_or(1);
        let veredito = ev.verdict(ocorrencias, &agg, r.approximate);
        let evidencia = json!({"latest": ev, "aggregate": agg}).to_string();
        let titulo = ev.title(&r.symbol, &agg, ocorrencias);
        let categoria = ev.category();
        let area = Area::of_path(&r.path);
        match (existente, veredito) {
            (None, Verdict::Nothing | Verdict::Resolved) => self.rejeitar(Rejection::NotEnough),
            (None, Verdict::Confidence(c)) => {
                let status = if c >= MIN_OPEN { Status::Open } else { Status::Watching };
                let ok = self.store.tx(|conn| {
                    conn.execute(
                        "INSERT INTO self_improve_items (fingerprint, source, category, area, subject, title, path, line, symbol, snippet, commit_sha, approximate, evidence, confidence, occurrences, status, first_seen, last_seen, updated_at) \
                         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,1,?15,?16,?16,?16)",
                        rusqlite::params![fp, source.as_str(), categoria.as_str(), area.as_str(), subject, titulo, r.path, r.line, r.symbol, r.snippet, r.commit, r.approximate as i64, evidencia, c, status.as_str(), agora],
                    )?;
                    Ok(conn.last_insert_rowid())
                });
                match ok {
                    Ok(id) => {
                        self.podar();
                        Registered::New { id, fingerprint: fp }
                    }
                    Err(_) => self.rejeitar(Rejection::NotEnough),
                }
            }
            (Some(item), v) => {
                let atual = Status::parse(&item.status).unwrap_or(Status::Watching);
                let (confianca, status, resolvida) = match v {
                    Verdict::Confidence(c) => {
                        let s = match atual {
                            // você descartou: não volta sozinha; a F26.02 é dona do que pegou
                            Status::Dismissed | Status::Claimed | Status::Done => atual,
                            _ if c >= MIN_OPEN => Status::Open,
                            _ => Status::Watching,
                        };
                        (c, s, false)
                    }
                    Verdict::Resolved => (item.confidence, if matches!(atual, Status::Dismissed | Status::Claimed | Status::Done) { atual } else { Status::Resolved }, true),
                    Verdict::Nothing => (item.confidence, atual, false),
                };
                let _ = self.store.tx(|conn| {
                    conn.execute(
                        "UPDATE self_improve_items SET title=?1, line=?2, snippet=?3, commit_sha=?4, approximate=?5, evidence=?6, confidence=?7, occurrences=occurrences+1, status=?8, last_seen=?9, updated_at=?9 WHERE id=?10",
                        rusqlite::params![titulo, r.line, r.snippet, r.commit, r.approximate as i64, evidencia, confianca, status.as_str(), agora, item.id],
                    )?;
                    Ok(())
                });
                if resolvida {
                    Registered::Resolved { id: item.id, fingerprint: fp }
                } else {
                    Registered::Updated { id: item.id, fingerprint: fp }
                }
            }
        }
    }

    /// Execução sem falha de um teste que tem sugestão: conta para intermitência e para resolver.
    fn teste_passou(&self, ev: &Evidence, nome: &str) -> Registered {
        let linhas = self.store.query("SELECT * FROM self_improve_items WHERE source='test' AND subject=? AND status NOT IN ('dismissed','done')", &[&nome]).unwrap_or_default();
        let Some(item) = linhas.first().map(linha_para_item) else { return self.rejeitar(Rejection::NotEnough) };
        let mut agg: Aggregate = serde_json::from_value(item.evidence["aggregate"].clone()).unwrap_or_default();
        agg.runs += 1;
        agg.pass_streak += 1;
        let mut latest = item.evidence["latest"].clone();
        latest["passed"] = json!(true);
        let agora = self.store.now();
        let (confianca, status, resolvida) = match ev.verdict(item.occurrences as u32, &agg, item.approximate) {
            Verdict::Resolved if item.status != "claimed" => (item.confidence, "resolved".to_string(), true),
            Verdict::Confidence(c) if item.status != "claimed" => (c, if c >= MIN_OPEN { "open".into() } else { "watching".into() }, false),
            _ => (item.confidence, item.status.clone(), false),
        };
        // o título muda de "falhando" para "intermitente"
        let titulo = serde_json::from_value::<Evidence>(latest.clone()).map(|e| e.title(&item.symbol, &agg, item.occurrences as u32)).unwrap_or(item.title.clone());
        let evidencia = json!({"latest": latest, "aggregate": agg}).to_string();
        let _ = self.store.tx(|conn| {
            conn.execute(
                "UPDATE self_improve_items SET title=?1, evidence=?2, confidence=?3, status=?4, updated_at=?5 WHERE id=?6",
                rusqlite::params![titulo, evidencia, confianca, status, agora, item.id],
            )?;
            Ok(())
        });
        if resolvida {
            Registered::Resolved { id: item.id, fingerprint: item.fingerprint }
        } else {
            Registered::Updated { id: item.id, fingerprint: item.fingerprint }
        }
    }

    /// Depois de uma varredura completa de `source` no `commit`, fecha como resolvida a sugestão dessa fonte
    /// que não apareceu (`vistas`). Só a varredura completa chama isto: interrompida, nada fecha.
    pub fn resolve_missing(&self, source: Source, vistas: &HashSet<String>) -> usize {
        let linhas = self.store.query("SELECT id, fingerprint FROM self_improve_items WHERE source=? AND status IN ('watching','open')", &[&source.as_str()]).unwrap_or_default();
        let agora = self.store.now();
        let mut n = 0;
        for l in linhas {
            let fp = s(&l, "fingerprint");
            if vistas.contains(&fp) {
                continue;
            }
            let id = l.get("id").and_then(Value::as_i64).unwrap_or(0);
            if self.store.tx(|c| Ok(c.execute("UPDATE self_improve_items SET status='resolved', updated_at=?1 WHERE id=?2", rusqlite::params![agora, id])?)).unwrap_or(0) > 0 {
                n += 1;
            }
        }
        n
    }

    /// Lista, das mais confiáveis às menos, e das mais recentes às mais antigas.
    pub fn list(&self, f: &Filter) -> Vec<Item> {
        let mut sql = String::from("SELECT * FROM self_improve_items WHERE 1=1");
        let mut params: Vec<String> = vec![];
        if !f.statuses.is_empty() {
            sql.push_str(&format!(" AND status IN ({})", vec!["?"; f.statuses.len()].join(",")));
            params.extend(f.statuses.iter().map(|x| x.as_str().to_string()));
        }
        if !f.categories.is_empty() {
            sql.push_str(&format!(" AND category IN ({})", vec!["?"; f.categories.len()].join(",")));
            params.extend(f.categories.iter().map(|x| x.as_str().to_string()));
        }
        if let Some(c) = f.min_confidence {
            sql.push_str(&format!(" AND confidence >= {c}"));
        }
        sql.push_str(&format!(" ORDER BY confidence DESC, last_seen DESC LIMIT {}", f.limit.unwrap_or(200).clamp(1, 1000)));
        let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p as &dyn rusqlite::ToSql).collect();
        self.store.query(&sql, &refs).unwrap_or_default().iter().map(linha_para_item).collect()
    }

    pub fn get(&self, id: i64) -> Option<Item> {
        self.store.query("SELECT * FROM self_improve_items WHERE id=?", &[&id]).ok()?.first().map(linha_para_item)
    }

    /// Próxima sugestão aberta com confiança mínima, nas categorias dadas (vazias = todas). Para a F26.02.
    pub fn next(&self, min_confidence: f64, categories: &[Category]) -> Option<Item> {
        self.list(&Filter { statuses: vec![Status::Open], categories: categories.to_vec(), min_confidence: Some(min_confidence), limit: Some(1) }).into_iter().next()
    }

    fn mudar(&self, id: i64, de: &[Status], para: Status, campo: Option<(&str, &str)>) -> Result<Item, String> {
        let de_sql = de.iter().map(|x| format!("'{}'", x.as_str())).collect::<Vec<_>>().join(",");
        let agora = self.store.now();
        let n = self
            .store
            .tx(|c| {
                Ok(match campo {
                    Some((col, v)) => c.execute(&format!("UPDATE self_improve_items SET status=?1, {col}=?2, updated_at=?3 WHERE id=?4 AND status IN ({de_sql})"), rusqlite::params![para.as_str(), v, agora, id])?,
                    None => c.execute(&format!("UPDATE self_improve_items SET status=?1, updated_at=?2 WHERE id=?3 AND status IN ({de_sql})"), rusqlite::params![para.as_str(), agora, id])?,
                })
            })
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err(match self.get(id) {
                None => "Essa sugestão não existe mais.".into(),
                Some(i) => format!("A sugestão está em '{}' e não pode ir para '{}'.", i.status, para.as_str()),
            });
        }
        self.get(id).ok_or_else(|| "Essa sugestão não existe mais.".into())
    }

    /// A F26.02 pega uma sugestão aberta (atômico: duas não pegam a mesma).
    pub fn claim(&self, id: i64, by: &str) -> Result<Item, String> {
        self.mudar(id, &[Status::Open], Status::Claimed, Some(("claimed_by", &clean_text(by, 80))))
    }

    /// Devolve à fila uma sugestão pegada (o trabalho foi interrompido ou falhou).
    pub fn release(&self, id: i64) -> Result<Item, String> {
        self.mudar(id, &[Status::Claimed], Status::Open, Some(("claimed_by", "")))
    }

    /// Trabalho feito: `result` é o endereço do PR ou um resumo curto.
    pub fn finish(&self, id: i64, result: &str) -> Result<Item, String> {
        self.mudar(id, &[Status::Claimed], Status::Done, Some(("result", &clean_text(result, 300))))
    }

    /// Você descartou. Não volta sozinha, mesmo com evidência nova.
    pub fn dismiss(&self, id: i64, reason: &str) -> Result<Item, String> {
        self.mudar(id, &[Status::Watching, Status::Open, Status::Resolved, Status::Done], Status::Dismissed, Some(("result", &clean_text(reason, 300))))
    }

    /// Volta à fila uma sugestão descartada ou resolvida.
    pub fn reopen(&self, id: i64) -> Result<Item, String> {
        let item = self.get(id).ok_or("Essa sugestão não existe mais.")?;
        let para = if item.confidence >= MIN_OPEN { Status::Open } else { Status::Watching };
        self.mudar(id, &[Status::Dismissed, Status::Resolved], para, Some(("result", "")))
    }

    /// O código da sugestão ainda está no `HEAD`? A F26.02 confere antes de mexer.
    pub fn reverify(&self, id: i64) -> Result<Verification, String> {
        let item = self.get(id).ok_or("Essa sugestão não existe mais.")?;
        let repo = self.repo().ok_or("O repositório do Orion não está configurado.")?;
        let head = repo.head().unwrap_or_default();
        let marcada = item.snippet.lines().find(|l| l.starts_with('›')).and_then(|l| l.split_once('│')).map(|(_, t)| t.strip_prefix(' ').unwrap_or(t).to_string()).unwrap_or_default();
        let Ok((texto, _, _)) = repo.read(&item.path, Some(&head)) else {
            return Ok(Verification { head, file_exists: false, line_present: false, current_line: None, symbol_present: false });
        };
        let linhas: Vec<&str> = texto.lines().collect();
        let alvo = marcada.trim();
        // a linha mais perto da antiga com o mesmo texto (a mesma linha pode repetir no arquivo)
        let atual = (!alvo.is_empty())
            .then(|| linhas.iter().enumerate().filter(|(_, l)| l.trim() == alvo).map(|(i, _)| i as u32 + 1).min_by_key(|n| (i64::from(*n) - item.line).unsigned_abs()))
            .flatten();
        let nome = item.symbol.rsplit([':', ' ']).next().unwrap_or("");
        let simbolo = item.symbol.is_empty() || linhas.iter().any(|l| l.contains(&format!("fn {nome}")) || l.contains(&format!("struct {nome}")) || l.contains(&format!("enum {nome}")) || (item.symbol.starts_with('[') && l.trim() == item.symbol));
        Ok(Verification { head, file_exists: true, line_present: atual.is_some(), current_line: atual, symbol_present: simbolo })
    }

    /// Contagem por estado e categoria, e evidências recusadas por motivo.
    pub fn summary(&self) -> Value {
        let mut por_estado = Map::new();
        let mut por_categoria = Map::new();
        for l in self.store.query("SELECT status, category, COUNT(*) AS n FROM self_improve_items GROUP BY status, category", &[]).unwrap_or_default() {
            let n = l.get("n").and_then(Value::as_i64).unwrap_or(0);
            let st = s(&l, "status");
            let cat = s(&l, "category");
            *por_estado.entry(st.clone()).or_insert(json!(0)) = json!(por_estado.get(&st).and_then(Value::as_i64).unwrap_or(0) + n);
            if st == "open" {
                *por_categoria.entry(cat.clone()).or_insert(json!(0)) = json!(por_categoria.get(&cat).and_then(Value::as_i64).unwrap_or(0) + n);
            }
        }
        let recusadas: Map<String, Value> = self.store.counters_with_prefix("automelhoria:recusada:").unwrap_or_default().into_iter().map(|(k, v)| (k.trim_start_matches("automelhoria:recusada:").to_string(), json!(v))).collect();
        json!({"status": por_estado, "open_by_category": por_categoria, "rejected": recusadas})
    }

    /// Mantém o teto: saem primeiro as resolvidas e descartadas mais antigas.
    fn podar(&self) {
        let total = self.store.query("SELECT COUNT(*) AS n FROM self_improve_items", &[]).ok().and_then(|v| v.first().and_then(|m| m.get("n").and_then(Value::as_i64))).unwrap_or(0);
        if total <= MAX_ITEMS {
            return;
        }
        let sobra = total - MAX_ITEMS;
        let _ = self.store.tx(|c| {
            c.execute(
                "DELETE FROM self_improve_items WHERE id IN (SELECT id FROM self_improve_items WHERE status IN ('resolved','dismissed','done','watching') ORDER BY CASE status WHEN 'watching' THEN 1 ELSE 0 END, updated_at LIMIT ?1)",
                rusqlite::params![sobra],
            )?;
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::evidence::Location;
    use super::*;

    fn fila() -> (tempfile::TempDir, Queue) {
        let d = tempfile::tempdir().unwrap();
        let ws = d.path().join("Orion_Rust");
        std::fs::create_dir_all(ws.join("crates/orion-core/src")).unwrap();
        std::fs::create_dir_all(ws.join("crates/orion-main/src")).unwrap();
        std::fs::write(ws.join("Cargo.toml"), "[workspace]\n\n[workspace.dependencies]\ntokio = \"1\"\n").unwrap();
        std::fs::write(ws.join("Cargo.lock"), "[[package]]\nname = \"time\"\nversion = \"0.3.1\"\n").unwrap();
        std::fs::write(ws.join("crates/orion-core/src/agent.rs"), "fn a() {\n    let x = 1;\n    x.unwrap();\n}\n\nfn b() {\n    erro();\n}\n").unwrap();
        std::fs::write(ws.join("crates/orion-main/src/ui.rs"), "fn tela() {\n    pinta();\n}\n").unwrap();
        let store = Arc::new(Store::open(":memory:").unwrap());
        let q = Queue::new(store);
        assert!(q.set_repo(Some(d.path())));
        (d, q)
    }

    fn panico(linha: u32, msg: &str) -> Evidence {
        Evidence::Panic { message: msg.into(), location: Location::new("crates/orion-core/src/agent.rs", linha), commit: None }
    }

    #[test]
    fn sem_repositorio_nada_entra() {
        let q = Queue::new(Arc::new(Store::open(":memory:").unwrap()));
        assert_eq!(q.register(panico(3, "x")), Registered::Rejected(Rejection::NoRepo));
    }

    #[test]
    fn evidencia_sem_codigo_do_repositorio_e_recusada_e_contada() {
        let (_d, q) = fila();
        let fora = Evidence::Panic { message: "x".into(), location: Location::new("/home/u/.cargo/registry/src/x/lib.rs", 3), commit: None };
        assert_eq!(q.register(fora), Registered::Rejected(Rejection::OutsideRepo));
        assert_eq!(q.register(panico(99, "x")), Registered::Rejected(Rejection::LineOutOfRange));
        assert_eq!(q.summary()["rejected"]["fora_do_repositorio"], 1);
        assert!(q.list(&Filter::default()).is_empty());
    }

    #[test]
    fn mesma_evidencia_soma_ocorrencias_sem_duplicar() {
        let (_d, q) = fila();
        let a = q.register(panico(3, "called `Option::unwrap()` on a `None` value at 0x7f12"));
        let Registered::New { id, .. } = a else { panic!("{a:?}") };
        // mesma função, linha vizinha, número diferente na mensagem: é a mesma sugestão
        let b = q.register(panico(2, "called `Option::unwrap()` on a `None` value at 0x9a"));
        assert!(matches!(b, Registered::Updated { id: i, .. } if i == id));
        let item = q.get(id).unwrap();
        assert_eq!(item.occurrences, 2);
        assert_eq!(item.confidence, 0.85); // 0,95 - 0,1 (lido no disco, sem commit)
        assert_eq!(item.symbol, "fn a");
        assert_eq!(item.status, "open");
        assert_eq!(item.category, "correction");
        assert_eq!(item.area, "backend");
        assert!(item.snippet.contains("x.unwrap()") || item.snippet.contains("let x = 1"));
        assert_eq!(q.list(&Filter::default()).len(), 1);
        // outra função é outra sugestão
        assert!(matches!(q.register(panico(7, "called `Option::unwrap()` on a `None` value")), Registered::New { .. }));
    }

    #[test]
    fn erro_isolado_fica_em_observacao_e_repetido_abre() {
        let (_d, q) = fila();
        let e = || Evidence::RecurringError { message: "estado inválido do índice".into(), target: "orion_core".into(), location: Location::new("crates/orion-core/src/agent.rs", 7), commit: None };
        let Registered::New { id, .. } = q.register(e()) else { panic!() };
        assert_eq!(q.get(id).unwrap().status, "watching");
        assert!(q.next(0.0, &[]).is_none());
        q.register(e());
        q.register(e());
        let i = q.get(id).unwrap();
        assert_eq!(i.status, "open");
        assert_eq!(i.title, "Erro repetido em fn b (3×): estado inválido do índice");
    }

    #[test]
    fn ciclo_da_f26_02_pegar_devolver_concluir() {
        let (_d, q) = fila();
        let Registered::New { id, .. } = q.register(panico(3, "x")) else { panic!() };
        assert_eq!(q.next(0.8, &[Category::Correction]).unwrap().id, id);
        assert!(q.next(0.8, &[Category::Security]).is_none());
        q.claim(id, "f26.02").unwrap();
        assert!(q.claim(id, "outra").is_err(), "duas não pegam a mesma");
        assert!(q.next(0.0, &[]).is_none());
        // evidência nova não tira das mãos de quem pegou
        q.register(panico(3, "x"));
        assert_eq!(q.get(id).unwrap().status, "claimed");
        q.release(id).unwrap();
        q.claim(id, "f26.02").unwrap();
        let feito = q.finish(id, "https://github.com/antoniossalomao/Orion/pull/1").unwrap();
        assert_eq!(feito.status, "done");
    }

    #[test]
    fn descartada_nao_volta_sozinha() {
        let (_d, q) = fila();
        let Registered::New { id, .. } = q.register(panico(3, "x")) else { panic!() };
        q.dismiss(id, "não é bug").unwrap();
        q.register(panico(3, "x"));
        assert_eq!(q.get(id).unwrap().status, "dismissed");
        q.reopen(id).unwrap();
        assert_eq!(q.get(id).unwrap().status, "open");
    }

    #[test]
    fn varredura_completa_fecha_o_que_sumiu() {
        let (_d, q) = fila();
        let c = |linha: u32, code: &str| Evidence::Compiler {
            tool: "clippy".into(),
            code: Some(code.into()),
            level: "warning".into(),
            message: format!("aviso {code}"),
            location: Location::new("crates/orion-core/src/agent.rs", linha),
            machine_applicable: true,
            commit: None,
        };
        let a = q.register(c(2, "clippy::needless_collect"));
        let b = q.register(c(7, "dead_code"));
        let vistas: HashSet<String> = [a.fingerprint().unwrap().to_string()].into();
        assert_eq!(q.resolve_missing(Source::Compiler, &vistas), 1);
        let Registered::New { id, .. } = b else { panic!() };
        assert_eq!(q.get(id).unwrap().status, "resolved");
        // reaparece: volta aberta
        q.register(c(7, "dead_code"));
        assert_eq!(q.get(id).unwrap().status, "open");
        assert_eq!(q.list(&Filter { categories: vec![Category::Performance], ..Default::default() }).len(), 1);
    }

    #[test]
    fn teste_intermitente_e_resolvido() {
        let (_d, q) = fila();
        let falhou = || Evidence::Test { name: "agent::tests::x".into(), passed: false, message: "assertion failed".into(), location: Some(Location::new("crates/orion-core/src/agent.rs", 3)), commit: None };
        let passou = || Evidence::Test { name: "agent::tests::x".into(), passed: true, message: String::new(), location: None, commit: None };
        // passar sem sugestão não cria nada
        assert_eq!(q.register(passou()), Registered::Rejected(Rejection::NotEnough));
        let Registered::New { id, .. } = q.register(falhou()) else { panic!() };
        assert_eq!(q.get(id).unwrap().confidence, 0.7);
        q.register(passou());
        let i = q.get(id).unwrap();
        assert!(i.title.starts_with("Teste intermitente"), "{}", i.title);
        assert_eq!(i.status, "watching");
        q.register(passou());
        q.register(passou());
        assert_eq!(q.get(id).unwrap().status, "resolved");
    }

    #[test]
    fn dependencias_e_seguranca_apontam_o_manifesto() {
        let (_d, q) = fila();
        let o = Evidence::Outdated { package: "tokio".into(), current: "1.40.0".into(), compatible: Some("1.41.0".into()), latest: "1.41.0".into(), manifest: None, commit: None };
        let Registered::New { id, .. } = q.register(o) else { panic!() };
        let i = q.get(id).unwrap();
        assert_eq!((i.path.as_str(), i.line, i.area.as_str(), i.category.as_str()), ("Orion_Rust/Cargo.toml", 4, "build", "dependencies"));
        let a = Evidence::Advisory { id: "RUSTSEC-2020-0071".into(), package: "time".into(), version: "0.3.1".into(), title: "Potential segfault".into(), kind: "vulnerability".into(), patched: vec![">=0.3.2".into()], commit: None };
        let Registered::New { id, .. } = q.register(a) else { panic!() };
        assert_eq!(q.get(id).unwrap().line, 2);
    }

    #[test]
    fn reverifica_o_codigo_no_disco() {
        let (d, q) = fila();
        let Registered::New { id, .. } = q.register(panico(3, "x")) else { panic!() };
        // alguém pôs uma linha antes: o texto ainda existe, uma linha abaixo
        std::fs::write(d.path().join("Orion_Rust/crates/orion-core/src/agent.rs"), "// novo\nfn a() {\n    let x = 1;\n    x.unwrap();\n}\n").unwrap();
        let v = q.reverify(id).unwrap();
        assert!(v.file_exists && v.line_present && v.symbol_present);
        assert_eq!(v.current_line, Some(4));
        std::fs::write(d.path().join("Orion_Rust/crates/orion-core/src/agent.rs"), "fn c() {}\n").unwrap();
        let v = q.reverify(id).unwrap();
        assert!(!v.line_present && !v.symbol_present);
    }

    #[test]
    fn ferramenta_que_faltou_e_front_end() {
        let (_d, q) = fila();
        let f = |s: &str| Evidence::MissingTool { name: "ler_planilha".into(), session: s.into(), location: Location::new("crates/orion-main/src/ui.rs", 2), commit: None };
        let Registered::New { id, .. } = q.register(f("a")) else { panic!() };
        q.register(f("b"));
        q.register(f("c"));
        let i = q.get(id).unwrap();
        assert_eq!((i.category.as_str(), i.area.as_str(), i.confidence), ("tools", "front_end", 0.9));
    }
}
