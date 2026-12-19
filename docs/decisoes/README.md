# Decisões

> As decisões de arquitetura (ADRs) têm contexto, decisão e consequências, cada uma num arquivo. As decisões do dia a dia ficam no [registro por data](registro.md).

## ADRs

| ADR | Decisão | Estado |
|---|---|---|
| [0001](0001-rust-e-um-so-executavel.md) | Rust e um só executável | Aceita; desde 11/12/2026 as janelas são processos filhos em Dioxus |
| [0002](0002-sqlite-com-sqlcipher.md) | Banco SQLite com SQLCipher | Aceita |
| [0003](0003-nuvem-pelas-clis-oficiais.md) | Nuvem pelas CLIs oficiais (Claude Code, Codex) | Aceita |
| [0004](0004-navegador-guiado.md) | Navegador guiado por CDP, sem WebView2 no chat | Revista em 10 e 11/12/2026: as janelas passaram a usar o WebView2 |
| [0005](0005-busca-do-vault-bm25-lsa.md) | Busca do vault por BM25 e LSA | Aceita |
| [0006](0006-ceu-em-crate-proprio.md) | Céu compartilhado em crate próprio (`orion-sky`) | Aceita |
| [0007](0007-testes-e-ci-pausados.md) | Testes e CI pausados | Revista: o CI de PR é só `cargo check` no Windows (11/12/2026); testes novos seguem pausados, salvo os da V1 (12/12/2026) |
| [0008](0008-token-do-github.md) | Token do GitHub com acesso total (D06) | Aceita |
| [0009](0009-modelos-locais-do-instalador.md) | Modelos locais baixados pelo instalador (D09) | Aceita |
| [0010](0010-fila-de-automelhoria-e-pausa.md) | Fila de automelhoria só com evidência verificável e pausa obrigatória (F26.01, F26.03) | Aceita |
| [0011](0011-automelhoria-prs.md) | PRs de automelhoria abertos pelo Orion, com prova por categoria (F26.02) | Aceita |
| [0012](0012-automelhoria-de-inteligencia.md) | Automelhoria de inteligência: só parâmetros, medidos por avaliação local | Aceita |

## Nova ADR

Crie `NNNN-titulo-curto.md` com o próximo número e as seções **Estado**, **Contexto**, **Decisão** e **Consequências**. Quando uma decisão mudar, acrescente uma seção "Revisão de DD/MM/AAAA" no mesmo arquivo em vez de apagar o texto antigo, e atualize a tabela acima.
