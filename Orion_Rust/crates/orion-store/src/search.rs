//! Busca híbrida: FTS5 + vetores, fundidos por RRF, com reranker opcional.

use crate::facts::PESO_FATO_ANTIGO;
use crate::scope::{clause, current};
use crate::text::fts_query;
use crate::{Result, Store};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const RRF_K: f64 = 60.0;

/// Esquecimento suave das conversas (opt-in, desligado por padrão): a cada 90 dias o peso de uma
/// mensagem na busca cai pela metade do que falta até o piso de 0,5. Só reordena; nada é apagado,
/// arquivado nem escondido, e fato, documento e nota do vault nunca entram nisso (REGRAS.md: o
/// Orion não decide sozinho qual fato vale).
pub const MESSAGE_HALF_LIFE_DAYS: f64 = 90.0;
pub const MESSAGE_WEIGHT_FLOOR: f64 = 0.5;
const SOFT_FORGETTING_KEY: &str = "memory:soft_forgetting";

/// Peso de uma mensagem com `idade_s` segundos: 1,0 se nova, tendendo ao piso, nunca abaixo dele.
pub fn age_weight(age_s: f64) -> f64 {
    let days = (age_s / 86_400.0).max(0.0);
    MESSAGE_WEIGHT_FLOOR + (1.0 - MESSAGE_WEIGHT_FLOOR) * 0.5_f64.powf(days / MESSAGE_HALF_LIFE_DAYS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Fact,
    Chunk,
    Message,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Fact => "fact",
            Kind::Chunk => "chunk",
            Kind::Message => "message",
        }
    }

    fn weight(self, t: &SearchTuning) -> f64 {
        match self {
            Kind::Fact => t.peso_fato,
            Kind::Chunk => t.peso_documento,
            Kind::Message => t.peso_conversa,
        }
    }

    pub const ALL: [Kind; 3] = [Kind::Fact, Kind::Chunk, Kind::Message];
}

/// Pesos da fusão RRF por tipo e a constante do RRF. O padrão é o de sempre; a automelhoria de
/// inteligência (F26.05, ADR 0010) só troca estes números, dentro de `FAIXAS_BUSCA`, quando a
/// avaliação local melhora sem piorar nenhum caso. Fato antigo e esquecimento suave continuam por
/// cima (REGRAS.md: o Orion não decide sozinho qual fato vale): o ajuste só reordena.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchTuning {
    pub peso_fato: f64,
    pub peso_documento: f64,
    pub peso_conversa: f64,
    pub rrf_k: f64,
}

impl Default for SearchTuning {
    fn default() -> Self {
        SearchTuning { peso_fato: 1.25, peso_documento: 1.0, peso_conversa: 0.8, rrf_k: RRF_K }
    }
}

/// Faixa de cada peso, na ordem de `SearchTuning::campos`.
pub const FAIXAS_BUSCA: [(&str, f64, f64); 4] =
    [("peso_fato", 0.5, 2.0), ("peso_documento", 0.5, 2.0), ("peso_conversa", 0.4, 1.6), ("rrf_k", 10.0, 120.0)];

impl SearchTuning {
    pub fn campos(&self) -> [f64; 4] {
        [self.peso_fato, self.peso_documento, self.peso_conversa, self.rrf_k]
    }

    /// Monta a partir dos valores na ordem de `FAIXAS_BUSCA`, cortados para a faixa; valor que não
    /// é número volta ao padrão.
    pub fn de_campos(v: [f64; 4]) -> Self {
        let padrao = SearchTuning::default().campos();
        let c = |i: usize| if v[i].is_finite() { v[i].clamp(FAIXAS_BUSCA[i].1, FAIXAS_BUSCA[i].2) } else { padrao[i] };
        SearchTuning { peso_fato: c(0), peso_documento: c(1), peso_conversa: c(2), rrf_k: c(3) }
    }

    pub fn limitado(&self) -> Self {
        Self::de_campos(self.campos())
    }
}

/// Qual reranker a busca usa.
#[derive(Clone)]
pub enum RerankerChoice {
    /// O que a busca em uso tem (ou nenhum).
    DaBusca,
    /// Outro, por exemplo o mesmo com cache durante a avaliação.
    Este(std::sync::Arc<dyn crate::Reranker>),
    Nenhum,
}

/// Como uma busca roda: pesos, só local ou não, e reranker.
#[derive(Clone)]
pub struct SearchOptions {
    pub tuning: SearchTuning,
    pub local_only: bool,
    pub reranker: RerankerChoice,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub kind: Kind,
    pub id: i64,
    pub text: String,
    pub source: String,
    pub score: f64,
    /// "fts", "vec" ou "fts+vec".
    pub via: String,
}

type Lista = (Kind, &'static str, Vec<(i64, String, String)>);

fn sql_fts(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Fact => (
            "SELECT t.id, t.text, t.source FROM facts_fts JOIN facts t ON t.id=facts_fts.rowid
             WHERE facts_fts MATCH ? AND {P} ORDER BY bm25(facts_fts) LIMIT ?",
            "t.project_id",
        ),
        Kind::Chunk => (
            "SELECT t.id, t.text, d.source FROM chunks_fts JOIN chunks t ON t.id=chunks_fts.rowid
             JOIN documents d ON d.id=t.document_id
             WHERE chunks_fts MATCH ? AND {P} ORDER BY bm25(chunks_fts) LIMIT ?",
            "d.project_id",
        ),
        Kind::Message => (
            "SELECT t.id, t.text, 'sessão ' || s.channel AS source FROM messages_fts
             JOIN messages t ON t.id=messages_fts.rowid JOIN sessions s ON s.id=t.session_id
             WHERE messages_fts MATCH ? AND t.superseded=0 AND t.role IN ('user','assistant')
             AND {P} ORDER BY bm25(messages_fts) LIMIT ?",
            "s.project_id",
        ),
    }
}

impl Store {
    /// Pesos em uso na busca.
    pub fn search_tuning(&self) -> SearchTuning {
        *self.tuning.lock()
    }

    /// Troca os pesos da busca (cortados para a faixa). Vale para a próxima busca.
    pub fn set_search_tuning(&self, t: SearchTuning) {
        *self.tuning.lock() = t.limitado();
    }

    pub fn search(&self, query: &str, k: usize, kinds: &[Kind]) -> Result<Vec<Hit>> {
        let opcoes = SearchOptions { tuning: self.search_tuning(), local_only: false, reranker: RerankerChoice::DaBusca };
        self.search_with(query, k, kinds, &opcoes)
    }

    /// A mesma busca com outros pesos, sem trocar os da busca em uso: é o que a avaliação da
    /// automelhoria usa para medir um candidato antes de aplicá-lo. Com `local_only`, a parte
    /// vetorial fica de fora (o embedder pode ser uma API: a avaliação não manda nada para fora).
    pub fn search_with(&self, query: &str, k: usize, kinds: &[Kind], opcoes: &SearchOptions) -> Result<Vec<Hit>> {
        let tuning = opcoes.tuning.limitado();
        let sources = self.source_preferences()?;
        let enabled:Vec<Kind>=kinds.iter().copied().filter(|kind|match kind{Kind::Fact=>sources.facts,Kind::Message=>sources.conversations,Kind::Chunk=>sources.vault || sources.repo || sources.calendar || sources.email || sources.web}).collect();
        if enabled.is_empty() || k==0{return Ok(vec![]);}
        let kinds=enabled.as_slice();
        let repos: Vec<String> = self.meta_get("sources:repo_roots").and_then(|v|serde_json::from_str(&v).ok()).unwrap_or_default();
        let fq = fts_query(query);
        let amplo = (k * 3).max(20);
        let mut listas: Vec<Lista> = vec![];
        {
            let c = self.conn();
            for &kind in kinds {
                let (sql, coluna) = sql_fts(kind);
                let (pred, (p, inc)) = clause(coluna);
                let itens = match &fq {
                    Some(q) => {
                        let mut st = c.prepare(&sql.replace("{P}", &pred))?;
                        let rows = st.query_map(params![q, p, inc, amplo as i64], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                        })?;
                        rows.collect::<rusqlite::Result<_>>()?
                    }
                    None => vec![],
                };
                listas.push((kind, "fts", itens));
            }
        }
        let vec_kinds: Vec<Kind> = kinds.iter().copied().filter(|k| *k != Kind::Message).collect();
        if !opcoes.local_only && self.embedder.is_some() && !vec_kinds.is_empty() {
            listas.extend(self.vec_lists(query, &vec_kinds, amplo)?);
        }
        for (kind, _, items) in &mut listas {
            items.retain(|(_, _, source)| sources.allows(*kind, source, &repos));
        }

        let mut placar: HashMap<(Kind, i64), f64> = HashMap::new();
        let mut textos: HashMap<(Kind, i64), (String, String)> = HashMap::new();
        let mut vias: HashMap<(Kind, i64), BTreeSet<&'static str>> = HashMap::new();
        let mut ordem_insercao: Vec<(Kind, i64)> = vec![];
        for (kind, via, itens) in listas {
            for (rank, (iid, texto, fonte)) in itens.into_iter().enumerate() {
                let chave = (kind, iid);
                if !placar.contains_key(&chave) {
                    ordem_insercao.push(chave);
                }
                *placar.entry(chave).or_insert(0.0) += kind.weight(&tuning) / (tuning.rrf_k + rank as f64 + 1.0);
                textos.insert(chave, (texto, fonte));
                vias.entry(chave).or_default().insert(via);
            }
        }
        let fatos: Vec<i64> = ordem_insercao.iter().filter(|(k, _)| *k == Kind::Fact).map(|(_, i)| *i).collect();
        let antigos = self.fatos_antigos(&fatos)?;
        for i in &antigos {
            // REGRAS.md: o Orion não decide sozinho qual fato vale (pesa 0,3, mas não some)
            if let Some(v) = placar.get_mut(&(Kind::Fact, *i)) {
                *v *= PESO_FATO_ANTIGO;
            }
        }
        // Esquecimento suave (opt-in): só mensagens de conversa, só reordena (ver MESSAGE_HALF_LIFE_DAYS)
        let message_weights = if self.soft_forgetting() {
            let ids: Vec<i64> = ordem_insercao.iter().filter(|(k, _)| *k == Kind::Message).map(|(_, i)| *i).collect();
            self.message_weights(&ids)?
        } else {
            HashMap::new()
        };
        for (i, weight) in &message_weights {
            if let Some(v) = placar.get_mut(&(Kind::Message, *i)) {
                *v *= *weight;
            }
        }
        let mut ordem = ordem_insercao;
        ordem.sort_by(|a, b| placar[b].total_cmp(&placar[a]));
        let reranker = match &opcoes.reranker {
            RerankerChoice::DaBusca => self.reranker.lock().clone(),
            RerankerChoice::Este(r) => Some(r.clone()),
            RerankerChoice::Nenhum => None,
        };
        if let Some(r) = reranker {
            if ordem.len() > 1 {
                ordem.truncate((k * 3).max(20));
                let trechos: Vec<String> = ordem.iter().map(|c| textos[c].0.clone()).collect();
                match r.score(query, &trechos) {
                    Ok(notas) if notas.len() == ordem.len() => {
                        for (c, n) in ordem.iter().zip(notas) {
                            let peso = if c.0 == Kind::Fact && antigos.contains(&c.1) {
                                PESO_FATO_ANTIGO
                            } else if c.0 == Kind::Message {
                                message_weights.get(&c.1).copied().unwrap_or(1.0)
                            } else {
                                1.0
                            };
                            // peso do tipo relativo ao padrão: com os pesos padrão é 1,0 e a ordem do
                            // reranker fica como sempre foi
                            let relativo = c.0.weight(&tuning) / c.0.weight(&SearchTuning::default());
                            placar.insert(*c, n as f64 * peso * relativo);
                        }
                        ordem.sort_by(|a, b| placar[b].total_cmp(&placar[a]));
                    }
                    Ok(_) => tracing::warn!("reranker devolveu notas a menos; mantendo a ordem do RRF"),
                    Err(e) => tracing::warn!("reranker falhou, mantendo a ordem do RRF: {e}"),
                }
            }
        }
        ordem.truncate(k);
        Ok(ordem
            .into_iter()
            .map(|c| {
                let (texto, fonte) = textos[&c].clone();
                let marca = if c.0 == Kind::Fact && antigos.contains(&c.1) { "(antigo) " } else { "" };
                Hit {
                    kind: c.0,
                    id: c.1,
                    text: format!("{marca}{texto}"),
                    source: fonte,
                    score: placar[&c],
                    via: vias[&c].iter().copied().collect::<Vec<_>>().join("+"),
                }
            })
            .collect())
    }

    /// Esquecimento suave das conversas ligado? Desligado por padrão (opt-in).
    pub fn soft_forgetting(&self) -> bool {
        self.meta_get(SOFT_FORGETTING_KEY).as_deref() == Some("1")
    }

    pub fn set_soft_forgetting(&self, on: bool) -> Result<()> {
        self.meta_set(SOFT_FORGETTING_KEY, if on { Some("1") } else { None })
    }

    /// Peso por idade de cada mensagem pedida (id → peso entre o piso e 1,0).
    fn message_weights(&self, ids: &[i64]) -> Result<HashMap<i64, f64>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let marcas = vec!["?"; ids.len()].join(",");
        let c = self.conn();
        let mut st = c.prepare(&format!("SELECT id, created_at FROM messages WHERE id IN ({marcas})"))?;
        let now = self.now();
        let rows = st.query_map(rusqlite::params_from_iter(ids.iter()), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))?;
        let mut out = HashMap::new();
        for r in rows {
            let (id, created) = r?;
            out.insert(id, age_weight(now - created));
        }
        Ok(out)
    }

    fn fatos_antigos(&self, ids: &[i64]) -> Result<HashSet<i64>> {
        if ids.is_empty() {
            return Ok(HashSet::new());
        }
        let marcas = vec!["?"; ids.len()].join(",");
        let c = self.conn();
        let mut st = c.prepare(&format!(
            "SELECT id FROM facts WHERE id IN ({marcas}) AND (superseded_by IS NOT NULL
             OR (valid_until IS NOT NULL AND valid_until<?))"
        ))?;
        let mut p: Vec<rusqlite::types::Value> = ids.iter().map(|i| (*i).into()).collect();
        p.push(self.now().into());
        let rows = st.query_map(rusqlite::params_from_iter(p), |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn vec_lists(&self, query: &str, kinds: &[Kind], amplo: usize) -> Result<Vec<Lista>> {
        let Some(emb) = self.embedder.clone() else { return Ok(vec![]) };
        let consulta = match emb.embed_query(query) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("busca vetorial indisponível, usando só palavra-chave: {e}");
                return Ok(vec![]);
            }
        };
        let scope = current();
        let mut saida = vec![];
        for &kind in kinds {
            let cache_key = format!(
                "{}@{}:{}",
                kind.as_str(),
                scope.project_id.as_deref().unwrap_or("None"),
                scope.include_personal as i32
            );
            let (coluna, join) = if kind == Kind::Fact {
                ("t.project_id", " JOIN facts t ON t.id=v.ref_id")
            } else {
                ("d.project_id", " JOIN chunks t ON t.id=v.ref_id JOIN documents d ON d.id=t.document_id")
            };
            let (pred, (p, inc)) = clause(coluna);
            let ids = {
                let c = self.conn();
                // erro na leitura não vira índice vazio guardado: a próxima busca tenta de novo
                let carregar = || -> Option<Vec<(i64, Vec<u8>)>> {
                    let sql = format!("SELECT v.ref_id,v.embedding FROM vectors v{join} WHERE v.kind=? AND {pred}");
                    let lido = c.prepare(&sql).and_then(|mut st| {
                        st.query_map(params![kind.as_str(), p, inc], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()
                    });
                    lido.map_err(|e| tracing::warn!("vetores de {} não carregaram: {e}", kind.as_str())).ok()
                };
                self.index.lock().topk(&cache_key, &consulta, amplo, carregar)
            };
            let c = self.conn();
            let mut itens = vec![];
            let sql = if kind == Kind::Fact {
                let (pred, _) = clause("t.project_id");
                format!("SELECT t.id, t.text, t.source FROM facts t WHERE t.id=? AND {pred}")
            } else {
                let (pred, _) = clause("d.project_id");
                format!(
                    "SELECT t.id, t.text, d.source FROM chunks t JOIN documents d ON d.id=t.document_id WHERE t.id=? AND {pred}"
                )
            };
            let mut st = c.prepare(&sql)?;
            for i in ids {
                if let Ok(r) = st.query_row(params![i, p, inc], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))) {
                    itens.push(r);
                }
            }
            saida.push((kind, "vec", itens));
        }
        Ok(saida)
    }
}
