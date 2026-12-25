//! Mapa de lacunas de conhecimento (F24.04): o que falta estudar, tirado só do que o vault e as revisões
//! já mostram, sem modelo e sem rede. Só lê e sugere; nada é criado sozinho.
//!
//! Sinais: link para nota que não existe (tópico citado e nunca escrito), nota curta que outras citam,
//! cartões com muito esquecimento, nota de estudo sem cartões e tag frequente sem nota-hub.
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// O que o mapa precisa de cada nota (as privadas e as arquivadas ficam de fora antes).
#[derive(Clone, Debug, Default)]
pub struct NoteInfo {
    pub rel: String,
    pub title: String,
    pub wikilinks: Vec<String>,
    pub tags: Vec<String>,
    pub chars: usize,
}

/// Cartões de uma fonte.
#[derive(Clone, Debug, Default)]
pub struct SourceStats {
    pub source: String,
    pub title: String,
    pub cards: i64,
    pub reviewed: i64,
    pub lapses: i64,
    pub reps: i64,
    /// Soma da lembrança prevista agora dos cartões já revisados.
    pub retr_sum: f64,
}

impl SourceStats {
    pub fn retention(&self) -> Option<f64> {
        (self.reviewed > 0).then(|| self.retr_sum / self.reviewed as f64)
    }
}

/// Teto de sugestões devolvidas.
pub const MAX_SUGGESTIONS: usize = 40;
/// Nota menor que isto é rasa.
const SHALLOW_CHARS: usize = 400;
/// Nota de estudo a partir deste tamanho rende cartões.
const CARDABLE_CHARS: usize = 600;
const GENERIC_TAGS: [&str; 14] = ["estudo", "study", "privado", "private", "todo", "diario", "daily", "inbox", "rascunho", "draft", "orion", "nota", "notas", "importante"];

fn key(t: &str) -> String {
    crate::vida::sem_acento(t.trim()).replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stem(rel: &str) -> String {
    std::path::Path::new(rel).file_stem().and_then(|s| s.to_str()).unwrap_or(rel).to_string()
}

fn folder(rel: &str) -> String {
    rel.rsplit_once('/').map(|p| p.0.to_string()).unwrap_or_else(|| "(raiz)".into())
}

/// Pasta de estudo: recursos e conceitos, ou nota marcada com a tag de estudo.
fn is_study(n: &NoteInfo) -> bool {
    n.rel.starts_with("03 Recursos/") || n.tags.iter().any(|t| matches!(key(t).as_str(), "estudo" | "study" | "conceito" | "concept"))
}

/// Link que não aponta para nota: anexo, data ou cabeçalho da própria nota.
fn ignorable(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() || t.starts_with('#') {
        return true;
    }
    let ext = std::path::Path::new(t).extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    if ext.is_some_and(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "pdf" | "mp3" | "mp4" | "excalidraw" | "canvas" | "base")) {
        return true;
    }
    let b = t.as_bytes();
    b.len() >= 10 && b[4] == b'-' && b[7] == b'-' && t[..4].chars().all(|c| c.is_ascii_digit())
}

/// O mapa: cobertura por pasta, sugestões em ordem de peso e um resumo. `hidden` são os caminhos das notas
/// que ficam de fora (privadas e arquivadas): só servem para não chamar de lacuna o que já existe.
pub fn analyze(notes: &[NoteInfo], hidden: &[String], sources: &[SourceStats]) -> Value {
    // nomes que resolvem um link: nome do arquivo, título e caminho sem `.md`
    let mut names: HashSet<String> = HashSet::new();
    for n in notes {
        names.insert(key(&stem(&n.rel)));
        names.insert(key(&n.title));
        names.insert(key(n.rel.trim_end_matches(".md")));
    }
    for rel in hidden {
        names.insert(key(&stem(rel)));
        names.insert(key(rel.trim_end_matches(".md")));
    }
    let resolve = |t: &str| -> bool {
        let base = t.split(['|', '#']).next().unwrap_or(t).trim();
        names.contains(&key(base)) || names.contains(&key(base.rsplit('/').next().unwrap_or(base)))
    };
    let mut missing: HashMap<String, (String, Vec<String>)> = HashMap::new();
    let mut backlinks: HashMap<String, usize> = HashMap::new();
    for n in notes {
        let mut vistos = HashSet::new();
        for l in &n.wikilinks {
            let alvo = l.split(['|', '#']).next().unwrap_or(l).trim().to_string();
            if ignorable(&alvo) || !vistos.insert(key(&alvo)) {
                continue;
            }
            if resolve(&alvo) {
                *backlinks.entry(key(alvo.rsplit('/').next().unwrap_or(&alvo))).or_default() += 1;
            } else {
                let e = missing.entry(key(&alvo)).or_insert_with(|| (alvo.clone(), vec![]));
                e.1.push(n.title.clone());
            }
        }
    }
    let por_fonte: HashMap<&str, &SourceStats> = sources.iter().map(|s| (s.source.as_str(), s)).collect();
    let mut sug: Vec<(f64, Value)> = vec![];
    for (nome, citadas) in missing.values() {
        let n = citadas.len();
        let exemplo: Vec<&str> = citadas.iter().take(3).map(String::as_str).collect();
        sug.push((
            2.0 + n as f64 * 2.0,
            json!({"kind": "missing_note", "title": nome, "target": nome, "count": n, "notes": exemplo}),
        ));
    }
    for n in notes {
        let bl = backlinks.get(&key(&stem(&n.rel))).copied().unwrap_or(0).max(backlinks.get(&key(&n.title)).copied().unwrap_or(0));
        if n.chars < SHALLOW_CHARS && bl >= 2 {
            sug.push((1.5 + bl as f64, json!({"kind": "shallow_note", "title": n.title, "rel": n.rel, "count": bl, "chars": n.chars})));
        }
        match por_fonte.get(n.rel.as_str()) {
            Some(s) => {
                let lapsos = s.lapses as f64 / s.cards.max(1) as f64;
                let ret = s.retention();
                if s.cards >= 3 && (lapsos >= 0.5 || ret.is_some_and(|r| r < 0.8)) {
                    let peso = 2.5 + lapsos * 2.0 + ret.map(|r| (0.9 - r).max(0.0) * 10.0).unwrap_or(0.0);
                    sug.push((peso, json!({"kind": "weak", "title": n.title, "rel": n.rel, "cards": s.cards, "lapses": s.lapses, "retention": ret})));
                }
            }
            None if is_study(n) && n.chars >= CARDABLE_CHARS => {
                sug.push((1.0 + (n.chars as f64 / 2000.0).min(3.0), json!({"kind": "no_cards", "title": n.title, "rel": n.rel, "chars": n.chars})));
            }
            None => {}
        }
    }
    // fontes que não são nota do vault (PDFs) também podem estar fracas
    for s in sources.iter().filter(|s| s.source.starts_with("upload:")) {
        let lapsos = s.lapses as f64 / s.cards.max(1) as f64;
        if s.cards >= 3 && (lapsos >= 0.5 || s.retention().is_some_and(|r| r < 0.8)) {
            sug.push((2.5 + lapsos * 2.0, json!({"kind": "weak", "title": s.title, "rel": s.source, "cards": s.cards, "lapses": s.lapses, "retention": s.retention()})));
        }
    }
    let mut tags: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for n in notes {
        for t in n.tags.iter().collect::<HashSet<_>>() {
            let k = key(t);
            if k.chars().count() >= 3 && !GENERIC_TAGS.contains(&k.as_str()) && !k.chars().all(|c| c.is_ascii_digit() || c == ' ') {
                tags.entry(k).or_insert_with(|| (t.trim_start_matches('#').to_string(), 0)).1 += 1;
            }
        }
    }
    for (k, (tag, n)) in &tags {
        if *n >= 3 && !names.contains(k) {
            sug.push((1.0 + *n as f64 * 0.5, json!({"kind": "tag_hub", "title": tag, "target": tag, "count": n})));
        }
    }
    sug.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1["title"].as_str().cmp(&b.1["title"].as_str())));
    let total_sug = sug.len();
    let sugestoes: Vec<Value> = sug.into_iter().take(MAX_SUGGESTIONS).map(|(p, mut v)| {
        v["weight"] = json!((p * 10.0).round() / 10.0);
        v
    }).collect();
    // cobertura por pasta: notas, quantas têm cartões e a lembrança prevista média
    let mut areas: BTreeMap<String, (usize, usize, f64, i64, usize)> = BTreeMap::new();
    for n in notes {
        let e = areas.entry(folder(&n.rel)).or_default();
        e.0 += 1;
        if let Some(s) = por_fonte.get(n.rel.as_str()) {
            e.1 += 1;
            e.2 += s.retr_sum;
            e.3 += s.reviewed;
        }
        if n.wikilinks.iter().any(|l| {
            let a = l.split(['|', '#']).next().unwrap_or(l).trim();
            !ignorable(a) && !resolve(a)
        }) {
            e.4 += 1;
        }
    }
    let mut lista: Vec<Value> = areas
        .into_iter()
        .map(|(area, (notas, com, retr, revisados, lacunas))| {
            json!({"area": area, "notes": notas, "with_cards": com, "retention": (revisados > 0).then(|| retr / revisados as f64), "notes_with_gaps": lacunas})
        })
        .collect();
    lista.sort_by(|a, b| b["notes"].as_u64().cmp(&a["notes"].as_u64()));
    lista.truncate(12);
    json!({
        "areas": lista,
        "suggestions": sugestoes,
        "summary": {"notes": notes.len(), "missing_notes": missing.len(), "sources_with_cards": sources.len(), "suggestions": total_sug},
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(rel: &str, links: &[&str], tags: &[&str], chars: usize) -> NoteInfo {
        NoteInfo { rel: rel.into(), title: stem(rel), wikilinks: links.iter().map(|s| s.to_string()).collect(), tags: tags.iter().map(|s| s.to_string()).collect(), chars }
    }

    #[test]
    fn acha_lacunas_e_ordena() {
        let notas = vec![
            n("03 Recursos/Conceitos/Redes.md", &["TCP", "Roteamento", "foto.png", "2026-12-01"], &["protocolos"], 2500),
            n("03 Recursos/Conceitos/TCP.md", &["Roteamento|rotas", "Redes"], &["protocolos"], 300),
            n("01 Projetos/Orion/Orion.md", &["TCP", "Roteamento", "Redes#OSI"], &["protocolos"], 900),
            n("02 Areas/Faculdade.md", &["Pasta/Redes"], &[], 100),
        ];
        let fontes = vec![SourceStats { source: "03 Recursos/Conceitos/TCP.md".into(), title: "TCP".into(), cards: 4, reviewed: 4, lapses: 3, reps: 8, retr_sum: 2.8 }];
        let m = analyze(&notas, &[], &fontes);
        let s = m["suggestions"].as_array().unwrap();
        let tipos: Vec<&str> = s.iter().map(|x| x["kind"].as_str().unwrap()).collect();
        // Roteamento: citada em 3 notas e nunca escrita, vem primeiro
        assert_eq!(s[0]["kind"], "missing_note");
        assert_eq!(s[0]["title"], "Roteamento");
        assert_eq!(s[0]["count"], 3);
        assert!(tipos.contains(&"weak"), "{tipos:?}");
        assert!(tipos.contains(&"shallow_note"), "TCP é curta e citada: {tipos:?}");
        assert!(tipos.contains(&"no_cards"), "Redes é de estudo e grande");
        assert!(tipos.contains(&"tag_hub"), "#protocolos em 3 notas sem nota-hub");
        // anexo, data e link com pasta não viram lacuna
        assert!(!s.iter().any(|x| x["title"] == "foto.png" || x["title"] == "2026-12-01" || x["title"] == "Pasta/Redes"));
        assert_eq!(m["summary"]["missing_notes"], 1);
        let areas = m["areas"].as_array().unwrap();
        let conceitos = areas.iter().find(|a| a["area"] == "03 Recursos/Conceitos").unwrap();
        assert_eq!(conceitos["notes"], 2);
        assert_eq!(conceitos["with_cards"], 1);
        assert!((conceitos["retention"].as_f64().unwrap() - 0.7).abs() < 1e-9);
    }

    /// Nota privada ou arquivada não aparece no mapa, mas existe: não é lacuna.
    #[test]
    fn nota_escondida_nao_e_lacuna() {
        let notas = vec![n("03 Recursos/Redes.md", &["Senhas", "Roteamento"], &[], 900)];
        let m = analyze(&notas, &["02 Areas/Senhas.md".to_string()], &[]);
        assert_eq!(m["summary"]["missing_notes"], 1);
        assert!(!m.to_string().contains("Senhas"));
    }

    #[test]
    fn vault_vazio() {
        let m = analyze(&[], &[], &[]);
        assert!(m["suggestions"].as_array().unwrap().is_empty());
        assert_eq!(m["summary"]["notes"], 0);
    }
}
