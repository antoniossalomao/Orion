# ADR 0001 — Rust e um só executável

**Estado:** aceita

## Contexto
O Orion nasceu em Python e foi reescrito.

## Decisão
O produto é Rust: `orion.exe` reúne o núcleo e a interface, sem porta HTTP entre eles; o worker de modelos locais e o instalador são executáveis à parte.

**Atualização (11/12/2026):** a interface deixou de ser iced no mesmo processo. As janelas são Dioxus (WebView2) e rodam como processos filhos do próprio `orion.exe`, ligados por stdin/stdout; continua um só executável do produto e sem porta.

## Consequências
Sem Python no produto (o pacote de referência e o sidecar foram removidos em 20/10/2026 e ficam no Git). Scripts Python de treino e smoke ficam fora do produto.
