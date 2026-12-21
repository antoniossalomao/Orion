-- F23.02: extratos OFX e CSV. `ext_id` é a identidade do lançamento no banco (FITID do OFX ou a impressão do
-- CSV) e evita importar duas vezes; `account` é a conta de origem; `reconciled` marca o gasto conferido com o
-- extrato (o lançado à mão que o extrato confirmou não é duplicado). `category_rules` guarda o que você corrigiu:
-- o mesmo estabelecimento cai na mesma categoria da próxima vez. Tudo local: nada daqui sai do computador.
ALTER TABLE transactions ADD COLUMN ext_id TEXT NOT NULL DEFAULT '';
ALTER TABLE transactions ADD COLUMN account TEXT NOT NULL DEFAULT '';
ALTER TABLE transactions ADD COLUMN reconciled INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_transactions_ext ON transactions(ext_id);
CREATE TABLE IF NOT EXISTS category_rules (
    pattern TEXT PRIMARY KEY,
    category TEXT NOT NULL,
    hits INTEGER NOT NULL DEFAULT 0,
    updated_at REAL NOT NULL
);
-- F23.04: monitor de preços pela página do produto (além da busca), menor preço já visto e o último erro.
ALTER TABLE price_watch ADD COLUMN url TEXT NOT NULL DEFAULT '';
ALTER TABLE price_watch ADD COLUMN min_cents INTEGER;
ALTER TABLE price_watch ADD COLUMN error TEXT NOT NULL DEFAULT '';
-- F23.05: diário reflexivo noturno. O texto é seu; o humor é calculado no computador (palavras e, se houver,
-- o modelo local), de -1 a 1.
CREATE TABLE IF NOT EXISTS diary_entries (
    day TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    mood REAL,
    mood_label TEXT NOT NULL DEFAULT '',
    mood_source TEXT NOT NULL DEFAULT '',
    words TEXT NOT NULL DEFAULT '',
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL
);
-- F23.03: cópia local dos eventos do Google Calendar (agenda principal), para o briefing e a página Vida
-- funcionarem sem rede. Some quando você desconecta a conta.
CREATE TABLE IF NOT EXISTS calendar_cache (
    id TEXT PRIMARY KEY,
    calendar TEXT NOT NULL DEFAULT 'primary',
    title TEXT NOT NULL DEFAULT '',
    start_ts REAL NOT NULL,
    end_ts REAL NOT NULL,
    all_day INTEGER NOT NULL DEFAULT 0,
    location TEXT NOT NULL DEFAULT '',
    link TEXT NOT NULL DEFAULT '',
    synced_at REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_calendar_cache_start ON calendar_cache(start_ts);
