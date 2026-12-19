-- F26.01: fila de automelhoria (ADR 0010). Cada linha é uma sugestão nascida de evidência verificável:
-- fonte conhecida, arquivo do repositório, linha, função em volta e o trecho lido. `fingerprint` evita duplicata;
-- `evidence` guarda a última evidência e os agregados (ocorrências por dia, execuções de teste, amostras).
CREATE TABLE IF NOT EXISTS self_improve_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fingerprint TEXT NOT NULL UNIQUE,
    source TEXT NOT NULL,
    category TEXT NOT NULL,
    area TEXT NOT NULL,
    subject TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL,
    path TEXT NOT NULL,
    line INTEGER NOT NULL,
    symbol TEXT NOT NULL DEFAULT '',
    snippet TEXT NOT NULL DEFAULT '',
    commit_sha TEXT NOT NULL DEFAULT '',
    approximate INTEGER NOT NULL DEFAULT 0,
    evidence TEXT NOT NULL DEFAULT '{}',
    confidence REAL NOT NULL,
    occurrences INTEGER NOT NULL DEFAULT 1,
    status TEXT NOT NULL DEFAULT 'watching',
    claimed_by TEXT NOT NULL DEFAULT '',
    result TEXT NOT NULL DEFAULT '',
    first_seen REAL NOT NULL,
    last_seen REAL NOT NULL,
    updated_at REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_self_improve_status ON self_improve_items(status, confidence DESC);
CREATE INDEX IF NOT EXISTS idx_self_improve_subject ON self_improve_items(source, subject);
