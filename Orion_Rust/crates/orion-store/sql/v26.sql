-- F12.04: fila resiliente das tarefas em segundo plano. Tentativas feitas (falha ou queda do PC) e quando a próxima pode começar.
ALTER TABLE background_tasks ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;
ALTER TABLE background_tasks ADD COLUMN retry_at REAL;
