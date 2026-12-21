-- F24.01/F24.03: cartões de estudo com repetição espaçada (FSRS-5). `source` é o caminho da nota no vault
-- (`03 Recursos/Conceitos/X.md`) ou `upload:<id>/<nome>` de um PDF; `origin` diz quem fez o cartão
-- (`rule`, `model` ou `manual`). Memória do FSRS: `stability` (dias) e `difficulty` (1 a 10); `phase`
-- 0 novo, 1 aprendendo, 2 revisão, 3 reaprendendo. Tudo local: nada daqui sai do computador.
CREATE TABLE IF NOT EXISTS flashcards (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    front TEXT NOT NULL,
    back TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT '',
    source_title TEXT NOT NULL DEFAULT '',
    origin TEXT NOT NULL DEFAULT 'manual',
    created_at REAL NOT NULL,
    due REAL NOT NULL,
    stability REAL,
    difficulty REAL,
    phase INTEGER NOT NULL DEFAULT 0,
    reps INTEGER NOT NULL DEFAULT 0,
    lapses INTEGER NOT NULL DEFAULT 0,
    last_review REAL,
    suspended INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_flashcards_due ON flashcards(suspended, due);
CREATE INDEX IF NOT EXISTS idx_flashcards_source ON flashcards(source);
-- Uma linha por revisão: base para conferir a retenção e, no futuro, otimizar os parâmetros do FSRS.
CREATE TABLE IF NOT EXISTS card_reviews (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    card_id INTEGER NOT NULL REFERENCES flashcards(id) ON DELETE CASCADE,
    ts REAL NOT NULL,
    rating INTEGER NOT NULL,
    elapsed_days REAL NOT NULL,
    scheduled_days REAL NOT NULL,
    stability REAL NOT NULL,
    difficulty REAL NOT NULL,
    phase INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_card_reviews_card ON card_reviews(card_id, ts);
CREATE INDEX IF NOT EXISTS idx_card_reviews_ts ON card_reviews(ts);
