//! Baralho local (F24.01/F24.03): cartões, fila do dia e revisões com o FSRS. Tudo no banco do Orion;
//! nada daqui sai do computador.
use super::cards::{Draft, MAX_BACK, MAX_FRONT};
use super::fsrs::{self, CardState, Memory, Phase, Rating};
use chrono::{Local, TimeZone};
use orion_store::rusqlite::params;
use orion_store::Store;
use serde_json::{json, Map, Value};
use std::sync::Arc;

/// Cartões novos que entram por dia na fila (o resto espera o dia seguinte).
pub const NEW_PER_DAY: i64 = 20;
const DAY: f64 = 86_400.0;

#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct StudyError(pub String);

impl From<orion_store::StoreError> for StudyError {
    fn from(e: orion_store::StoreError) -> Self {
        StudyError(e.to_string())
    }
}

type R<T> = Result<T, StudyError>;

fn f(r: &Map<String, Value>, k: &str) -> Option<f64> {
    r.get(k).and_then(Value::as_f64)
}

fn i(r: &Map<String, Value>, k: &str) -> i64 {
    r.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn s<'a>(r: &'a Map<String, Value>, k: &str) -> &'a str {
    r.get(k).and_then(Value::as_str).unwrap_or("")
}

fn state_of(r: &Map<String, Value>) -> CardState {
    let memory = match (f(r, "stability"), f(r, "difficulty")) {
        (Some(stability), Some(difficulty)) => Some(Memory { stability, difficulty }),
        _ => None,
    };
    CardState { memory, last_review: f(r, "last_review") }
}

/// Começo do dia de hoje (hora local), em segundos desde 1970.
fn start_of_day(now: f64) -> f64 {
    let dia = chrono::DateTime::from_timestamp(now as i64, 0).unwrap_or_default().with_timezone(&Local).date_naive();
    dia.and_hms_opt(0, 0, 0).and_then(|d| Local.from_local_datetime(&d).earliest()).map(|d| d.timestamp() as f64).unwrap_or(now - now.rem_euclid(DAY))
}

fn clip(t: &str, max: usize) -> String {
    t.trim().chars().take(max).collect()
}

/// Cartões, fila e revisões.
pub struct Study {
    memory: Arc<Store>,
}

impl Study {
    pub fn new(memory: Arc<Store>) -> Self {
        Study { memory }
    }

    pub fn now(&self) -> f64 {
        self.memory.now()
    }

    /// Guarda os rascunhos escolhidos. Pergunta repetida na mesma fonte não entra de novo.
    pub fn add(&self, drafts: &[Draft], source: &str, source_title: &str) -> R<usize> {
        let agora = self.memory.now();
        let (source, title) = (clip(source, 400), clip(source_title, 200));
        let n = self.memory.tx(|c| {
            let mut n = 0;
            for d in drafts.iter().take(200) {
                let (front, back) = (clip(&d.front, MAX_FRONT + 1), clip(&d.back, MAX_BACK + 1));
                if front.is_empty() || back.is_empty() || orion_vault::SecretScanner::scan(&front).is_err() || orion_vault::SecretScanner::scan(&back).is_err() {
                    continue;
                }
                let existe: i64 = c.query_row("SELECT COUNT(*) FROM flashcards WHERE source=? AND front=?", params![source, front], |r| r.get(0))?;
                if existe > 0 {
                    continue;
                }
                let origin = if matches!(d.origin.as_str(), "rule" | "model") { d.origin.as_str() } else { "manual" };
                c.execute(
                    "INSERT INTO flashcards(front, back, source, source_title, origin, created_at, due) VALUES (?,?,?,?,?,?,?)",
                    params![front, back, source, title, origin, agora, agora],
                )?;
                n += 1;
            }
            Ok(n)
        })?;
        Ok(n)
    }

    fn card(&self, id: i64) -> R<Map<String, Value>> {
        self.memory.query("SELECT * FROM flashcards WHERE id=?", &[&id])?.into_iter().next().ok_or_else(|| StudyError("Esse cartão não existe mais.".into()))
    }

    /// O cartão como a janela vê, com os quatro prazos possíveis da próxima nota.
    fn view(&self, r: &Map<String, Value>, now: f64, en: bool) -> Value {
        let st = state_of(r);
        let p = fsrs::preview(&st, now);
        let retr = st.memory.zip(st.last_review).map(|(m, t)| fsrs::retrievability(m.stability, (now - t) / DAY));
        json!({
            "id": i(r, "id"), "front": s(r, "front"), "back": s(r, "back"),
            "source": s(r, "source"), "source_title": s(r, "source_title"), "origin": s(r, "origin"),
            "due": f(r, "due"), "phase": i(r, "phase"), "reps": i(r, "reps"), "lapses": i(r, "lapses"),
            "stability": f(r, "stability"), "difficulty": f(r, "difficulty"), "retrievability": retr,
            "suspended": i(r, "suspended") != 0,
            "next": p.iter().map(|x| fsrs::short_label(x.interval_days, en)).collect::<Vec<_>>(),
        })
    }

    /// Quantos cartões novos já foram vistos hoje.
    fn new_seen_today(&self, now: f64) -> R<i64> {
        let r = self.memory.query("SELECT COUNT(*) AS n FROM (SELECT MIN(ts) AS t FROM card_reviews GROUP BY card_id) WHERE t >= ?", &[&start_of_day(now)])?;
        Ok(r.first().map(|x| i(x, "n")).unwrap_or(0))
    }

    /// Fila de agora: aprendendo e reaprendendo que venceram, depois revisões vencidas, depois novos até o limite do dia.
    pub fn queue(&self, limit: usize, en: bool) -> R<Value> {
        let agora = self.memory.now();
        let limite = limit.clamp(1, 200) as i64;
        let vencidos = self.memory.query(
            "SELECT * FROM flashcards WHERE suspended=0 AND phase<>0 AND due<=? ORDER BY CASE WHEN phase IN (1,3) THEN 0 ELSE 1 END, due LIMIT ?",
            &[&agora, &limite],
        )?;
        let novos_restantes = (NEW_PER_DAY - self.new_seen_today(agora)?).max(0);
        let cabe = (limite - vencidos.len() as i64).clamp(0, novos_restantes);
        let novos = self.memory.query("SELECT * FROM flashcards WHERE suspended=0 AND phase=0 ORDER BY id LIMIT ?", &[&cabe])?;
        let cards: Vec<Value> = vencidos.iter().chain(novos.iter()).map(|r| self.view(r, agora, en)).collect();
        // o próximo que vence depois de agora, para a tela dizer quando volta
        let prox = self.memory.query("SELECT MIN(due) AS d FROM flashcards WHERE suspended=0 AND phase<>0 AND due>?", &[&agora])?;
        Ok(json!({"cards": cards, "next_due": prox.first().and_then(|r| f(r, "d")), "new_left": novos_restantes}))
    }

    /// Registra a nota de uma revisão e agenda a próxima.
    pub fn review(&self, id: i64, rating: Rating, en: bool) -> R<Value> {
        let agora = self.memory.now();
        let r = self.card(id)?;
        let st = state_of(&r);
        let fase_antes = Phase::from_i64(i(&r, "phase"));
        let sch = fsrs::schedule(&st, rating, agora);
        let dias = st.last_review.map(|t| ((agora - t) / DAY).max(0.0)).unwrap_or(0.0);
        let lapso = i64::from(rating == Rating::Again && fase_antes == Phase::Review);
        self.memory.tx(|c| {
            c.execute(
                "UPDATE flashcards SET stability=?, difficulty=?, phase=?, due=?, reps=reps+1, lapses=lapses+?, last_review=? WHERE id=?",
                params![sch.memory.stability, sch.memory.difficulty, sch.phase as i64, sch.due, lapso, agora, id],
            )?;
            c.execute(
                "INSERT INTO card_reviews(card_id, ts, rating, elapsed_days, scheduled_days, stability, difficulty, phase) VALUES (?,?,?,?,?,?,?,?)",
                params![id, agora, rating as i64, dias, sch.interval_days, sch.memory.stability, sch.memory.difficulty, sch.phase as i64],
            )?;
            Ok(())
        })?;
        Ok(json!({"id": id, "due": sch.due, "interval": fsrs::short_label(sch.interval_days, en), "phase": sch.phase as i64,
            "stability": sch.memory.stability, "difficulty": sch.memory.difficulty}))
    }

    /// Lista para a aba Cartões: filtro por texto e por fonte.
    pub fn list(&self, query: &str, source: &str, limit: usize, en: bool) -> R<Vec<Value>> {
        let agora = self.memory.now();
        let q = format!("%{}%", query.trim().replace(['%', '_'], ""));
        let rows = self.memory.query(
            "SELECT * FROM flashcards WHERE (front LIKE ?1 OR back LIKE ?1 OR source_title LIKE ?1) AND (?2='' OR source=?2) ORDER BY id DESC LIMIT ?3",
            &[&q, &source, &(limit.clamp(1, 500) as i64)],
        )?;
        Ok(rows.iter().map(|r| self.view(r, agora, en)).collect())
    }

    pub fn edit(&self, id: i64, front: &str, back: &str) -> R<()> {
        let (fr, bk) = (clip(front, MAX_FRONT + 1), clip(back, MAX_BACK + 1));
        if fr.is_empty() || bk.is_empty() {
            return Err(StudyError("Pergunta e resposta não podem ficar vazias.".into()));
        }
        if orion_vault::SecretScanner::scan(&fr).is_err() || orion_vault::SecretScanner::scan(&bk).is_err() {
            return Err(StudyError("O cartão parece ter segredo ou dado pessoal; não foi salvo.".into()));
        }
        let n = self.memory.tx(|c| Ok(c.execute("UPDATE flashcards SET front=?, back=? WHERE id=?", params![fr, bk, id])?))?;
        if n == 0 {
            return Err(StudyError("Esse cartão não existe mais.".into()));
        }
        Ok(())
    }

    pub fn delete(&self, id: i64) -> R<()> {
        self.memory.tx(|c| Ok(c.execute("DELETE FROM flashcards WHERE id=?", [id]).map(|_| ())?))?;
        Ok(())
    }

    pub fn suspend(&self, id: i64, on: bool) -> R<()> {
        self.memory.tx(|c| Ok(c.execute("UPDATE flashcards SET suspended=? WHERE id=?", params![i64::from(on), id]).map(|_| ())?))?;
        Ok(())
    }

    /// Números do topo da página: hoje, total e a retenção medida (revisões em que lembrou).
    pub fn stats(&self) -> R<Value> {
        let agora = self.memory.now();
        let hoje = start_of_day(agora);
        let c = self.memory.query(
            "SELECT COUNT(*) AS total, SUM(phase=0) AS novos, SUM(phase<>0 AND due<=?1 AND suspended=0) AS vencidos, SUM(phase=2) AS revisao, SUM(suspended) AS suspensos FROM flashcards",
            &[&agora],
        )?;
        let rv = self.memory.query(
            "SELECT COUNT(*) AS n, SUM(rating>1) AS lembrou, SUM(ts>=?1) AS hoje FROM card_reviews WHERE ts >= ?2",
            &[&hoje, &(agora - 30.0 * DAY)],
        )?;
        let (c, rv) = (c.first().cloned().unwrap_or_default(), rv.first().cloned().unwrap_or_default());
        let n = i(&rv, "n");
        let novos_restantes = (NEW_PER_DAY - self.new_seen_today(agora)?).max(0);
        Ok(json!({
            "total": i(&c, "total"), "new": i(&c, "novos"), "due": i(&c, "vencidos") + i(&c, "novos").min(novos_restantes),
            "review": i(&c, "revisao"), "suspended": i(&c, "suspensos"), "reviewed_today": i(&rv, "hoje"),
            "retention_30d": (n > 0).then(|| i(&rv, "lembrou") as f64 / n as f64), "reviews_30d": n,
        }))
    }

    /// Por fonte: quantos cartões, lapsos médios e lembrança prevista média (para o mapa de lacunas).
    pub fn sources(&self) -> R<Vec<super::gaps::SourceStats>> {
        let agora = self.memory.now();
        let rows = self.memory.query("SELECT source, source_title, stability, last_review, lapses, reps FROM flashcards WHERE suspended=0", &[])?;
        let mut por: std::collections::BTreeMap<String, super::gaps::SourceStats> = Default::default();
        for r in &rows {
            let e = por.entry(s(r, "source").to_string()).or_insert_with(|| super::gaps::SourceStats { source: s(r, "source").to_string(), title: s(r, "source_title").to_string(), ..Default::default() });
            e.cards += 1;
            e.lapses += i(r, "lapses");
            e.reps += i(r, "reps");
            if let (Some(st), Some(t)) = (f(r, "stability"), f(r, "last_review")) {
                e.retr_sum += fsrs::retrievability(st, (agora - t) / DAY);
                e.reviewed += 1;
            }
        }
        Ok(por.into_values().collect())
    }

    // ── modo tutor (F24.02): por conversa, só por comando seu ──────────────
    fn tutor_key(session: &str) -> String {
        format!("estudo:tutor:{session}")
    }

    pub fn tutor_set(&self, session: &str, target: Option<&super::tutor::Target>) -> R<()> {
        let v = target.map(|t| serde_json::to_string(t).unwrap_or_default());
        self.memory.meta_set(&Self::tutor_key(session), v.as_deref())?;
        Ok(())
    }

    pub fn tutor_get(&self, session: &str) -> Option<super::tutor::Target> {
        self.memory.meta_get(&Self::tutor_key(session)).filter(|v| !v.is_empty()).and_then(|v| serde_json::from_str(&v).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn study_with_clock() -> (Study, Arc<AtomicU64>) {
        let t = Arc::new(AtomicU64::new(1_766_000_000));
        let t2 = t.clone();
        let clock: orion_policy::Clock = Arc::new(move || t2.load(Ordering::SeqCst) as f64);
        let mem = Arc::new(Store::open_with(":memory:", None, clock).unwrap());
        (Study::new(mem), t)
    }

    fn d(front: &str, back: &str) -> Draft {
        Draft { front: front.into(), back: back.into(), origin: "rule".into() }
    }

    #[test]
    fn guarda_sem_repetir_e_revisa_com_fsrs() {
        let (st, relogio) = study_with_clock();
        assert_eq!(st.add(&[d("O que é TCP?", "Transporte confiável"), d("O que é UDP?", "Datagrama"), d("O que é TCP?", "outra")], "03 Recursos/Redes.md", "Redes").unwrap(), 2);
        assert_eq!(st.add(&[d("O que é TCP?", "de novo")], "03 Recursos/Redes.md", "Redes").unwrap(), 0);
        let fila = st.queue(10, false).unwrap();
        let cards = fila["cards"].as_array().unwrap();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0]["next"], json!(["10 min", "1 d", "3 d", "16 d"]));
        let id = cards[0]["id"].as_i64().unwrap();
        let r = st.review(id, Rating::Good, false).unwrap();
        assert_eq!(r["interval"], "3 d");
        // revisado sai da fila até vencer
        assert_eq!(st.queue(10, false).unwrap()["cards"].as_array().unwrap().len(), 1);
        relogio.fetch_add(3 * 86_400 + 60, Ordering::SeqCst);
        let fila = st.queue(10, false).unwrap();
        assert!(fila["cards"].as_array().unwrap().iter().any(|c| c["id"] == json!(id)));
        let r2 = st.review(id, Rating::Again, false).unwrap();
        assert_eq!(r2["interval"], "10 min");
        let c = st.card(id).unwrap();
        assert_eq!(i(&c, "lapses"), 1);
        assert_eq!(i(&c, "reps"), 2);
        let stats = st.stats().unwrap();
        assert_eq!(stats["reviews_30d"], 2);
        assert_eq!(stats["retention_30d"], json!(0.5));
    }

    #[test]
    fn limite_de_novos_por_dia() {
        let (st, _) = study_with_clock();
        let muitos: Vec<Draft> = (0..30).map(|n| d(&format!("Pergunta {n}?"), "resposta")).collect();
        assert_eq!(st.add(&muitos, "x.md", "X").unwrap(), 30);
        let fila = st.queue(200, false).unwrap();
        assert_eq!(fila["cards"].as_array().unwrap().len(), NEW_PER_DAY as usize);
        for c in fila["cards"].as_array().unwrap().iter().take(5) {
            st.review(c["id"].as_i64().unwrap(), Rating::Easy, false).unwrap();
        }
        assert_eq!(st.queue(200, false).unwrap()["new_left"], NEW_PER_DAY - 5);
    }

    #[test]
    fn editar_apagar_suspender_e_tutor() {
        let (st, _) = study_with_clock();
        st.add(&[d("A?", "B")], "", "").unwrap();
        let id = st.list("", "", 10, false).unwrap()[0]["id"].as_i64().unwrap();
        assert!(st.edit(id, "  ", "x").is_err());
        st.edit(id, "Nova?", "Resposta").unwrap();
        assert_eq!(st.list("Nova", "", 10, false).unwrap().len(), 1);
        st.suspend(id, true).unwrap();
        assert!(st.queue(10, false).unwrap()["cards"].as_array().unwrap().is_empty());
        st.delete(id).unwrap();
        assert!(st.list("", "", 10, false).unwrap().is_empty());
        let alvo = super::super::tutor::Target::Note { rel: "03 Recursos/Redes.md".into(), title: "Redes".into() };
        st.tutor_set("s1", Some(&alvo)).unwrap();
        assert_eq!(st.tutor_get("s1"), Some(alvo));
        st.tutor_set("s1", None).unwrap();
        assert_eq!(st.tutor_get("s1"), None);
    }
}
