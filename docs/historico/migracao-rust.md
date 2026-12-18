# Migração de Python para Rust

> Plano decidido em 14/10/2026, paridade de testes, backlog e limpeza do legado. Histórico: a migração terminou e o produto é só Rust.

## Plano de migração para Rust (decidido em 14/10/2026)

- **Alvo:** Windows primeiro, depois macOS. Linux e mobile ficam fora de escopo: não compilar, não testar, sem suporte.
- **Rust no núcleo e na UI.** Sem Python no produto (leitura de páginas e navegador guiado são Rust; resolvido em 20/10/2026).
- **UI em iced** (Rust puro, render com wgpu). Plano B: Slint. egui fica descartado para a UI final.
- **Grafo 3D em wgpu.**
- **Palmas e palavra de ativação entram no primeiro marco.**
- **Abstração de plataforma desde a fase 0.** Só a implementação de Windows entra no primeiro marco.
- **Paridade antes de melhoria.** Os testes Python são a especificação. O banco SQLite é o mesmo nos dois lados durante a transição.

| Fase | Entrega | Saída |
|---|---|---|
| 0, preparação (1 a 2 semanas) | `verify-export`, linha de base do Python, contrato do banco | Linha de base e backup verificados |
| 1, spikes de risco (2 a 3 semanas) | iced com chat, paleta e grafo; rusqlite com FTS5; BGE-M3 comparado ao Python; tray, teclas e notificação no Windows; cpal e VAD | Cinco números medidos e a decisão de toolkit registrada |
| 2, núcleo de domínio (4 a 6 semanas) | `orion-policy`, `orion-store`, `orion-ai` e o agente | `/chat` sem UI, com paridade nos testes de política, memória e router |
| 3, interface (4 a 6 semanas) | Chat, Memória, Atividade, Configurações, paleta, aprovações, grafo em wgpu | Primeiro marco usável no Windows |
| 4, plataforma e rotinas (3 a 4 semanas) | Início automático, bandeja, teclas, cofre, rotinas, backup, captura e OCR nativos | Rotinas rodando com o app na bandeja |
| 5, voz (3 a 5 semanas) | Captura, VAD, STT com whisper-rs, palavra de ativação e palmas, TTS | Comando por voz nos dois sistemas |
| 6, integrações (3 a 4 semanas) | MCP (rmcp), plugins, Telegram (teloxide), Google | Integrações com as mesmas credenciais |
| 7, residual Python (1 a 2 semanas) | ~~Sidecar com browser-use e crawl4ai~~ | **Substituída**: leitura (Readability) e navegador (CDP) em Rust; sidecar removido em 20/10/2026. Falta só provar no Windows com Edge |
| 8, corte (2 a 3 semanas) | Migração de dados verificada, instalador assinado no Windows, comparação de desempenho | Instalador parcial: cópia de runtimes/modelos real; identidade, certificado, atalhos, serviço, assinatura, desinstalador e corte ainda pendentes |
| 9, macOS (a definir) | Implementações de plataforma, permissões, `.dmg` assinado e notarizado | Começa depois do corte do Windows |

**Métricas:** tempo até a janela pronta, memória ociosa, latência da primeira resposta, tamanho do pacote e paridade dos testes (100% no primeiro marco).

**Riscos principais:** o toolkit não atende o visual; a API do iced muda entre versões; embeddings em Rust com qualidade menor; permissões do macOS; escopo que cresce; perda de dados (crítico, mitigado por backup verificado e esquema compartilhado); aceite real do navegador CDP no Edge ainda pendente.

### Paridade de testes e linha de base (histórico de 17/10/2026)

- **Testes portados do Python** (`cargo test --workspace --exclude orion-setup`): `orion-store` 60, `orion-ai` 84, `orion-mcp` 23, `orion-core` 167 (memória, importação, MCP, login, jobs, modos, biblioteca, captura, autostart). Naquela medição o sidecar tinha 4; foi removido em 20/10. **Estado posterior: `orion-policy` tem 54 testes portados**, ainda sem comprovar paridade completa de engine/injeção. Mudanças na implementação protegida continuam exigindo aprovação explícita; o porte de código não comprova a paridade dos testes.
- **Ainda sem testes de paridade portados no `orion-core`:** agente, Telegram, ponte, voz, palavra de ativação, palmas, visão/câmera, vida (E10), rotinas, downloads, briefing, plugins/extensões, projetos (isolamento), pesquisa, tela. As rotas HTTP (`orion-server`) também.
- **Divergências do Rust achadas e corrigidas pelos testes:** importador tratava registro sem `id` como `"null"` e aceitava `score` não numérico; captura criava a pasta fora do vault antes de recusar `..`; `JobRunner` ignorava o relógio do banco; cancelamentos de MCP nunca eram contados.
- **Benchmark histórico informado na integração do PR #33** (`scripts/benchmark_rust_python.py`, banco sintético pequeno, 4 CPUs Linux; **não** é o seu PC e não foi reexecutado nesta auditoria; alvo Rust atual continua Windows): busca FTS5 p50 2,5 ms (Python) × 1,9 ms (Rust); híbrida 3,1 × 2,9 ms; memória com a matriz vetorial 60 × 18 MB; servidor ocioso 128 × 34 MB, `/health` em 2,7 × 0,2 s, `/busca` HTTP p50 26 × 17 ms; resultados dos dois lados idênticos. Falta rodar no Windows com o banco real e em escala maior (o gerador sintético é lento acima de ~5 mil registros).

**Integração do PR #33 (17/10/2026):** base do PR #30 atualizada até `8f4c783`, com dependências de teste e voz/Vulkan preservadas no manifesto e lockfile. Os testes de autostart passam a esperar `desktop --background` no Windows. Ruff dos scripts novos corrigido; benchmark usa token efêmero e só faz HTTP em loopback. Validação da integração: 1.637 testes Python passaram, 3 ignorados; 149 testes do front, Ruff, formatação, Pyright e checagem estática Windows/Vulkan verdes. O cliente HTTP do benchmark foi conferido com servidor local autenticado e recusa de destinos externos. A execução nativa dos novos testes de paridade depende do CI desta branch.

## Backlog Rust

Os itens em aberto das etapas antigas foram reescritos aqui, com IDs novos.

| ID | Item | Dono |
|---|---|---|
| B-01 | Verificar o export real do SurrealDB (fase 0) | Você (PC) |
| B-02 | Medir a linha de base do Python: janela pronta, memória ociosa, latência e tamanho do pacote — **o script Python foi removido; resta `orion-store/examples/bench_busca.rs`; falta medir no PC com o banco real e o pacote** | Você e Claude |
| B-03 | Spike iced: chat, paleta `Ctrl K` e grafo em wgpu; medir memória e latência | Claude |
| B-04 | **Parcial:** detector/calibração e engine local implementados; candidato Orion sintético existe, mas não é final. Faltam corpus real, ruído/música e aceite no microfone (E2/E9) | Você e Claude |
| B-05 | Spike de busca: rusqlite com FTS5 lendo o banco real; BGE-M3 via `ort` ou `candle` comparado ao Python — **FTS5 + vetores medidos (`orion-store/examples/bench_busca.rs`, resultados idênticos ao Python); falta BGE-M3** | Claude |
| B-06 | **Parcial:** cpal/VAD energia/Whisper/AEC3/barge-in integrados. Faltam Silero, corrigir build Vulkan, medir latência/eco/qualidade no notebook (ver [ARQUITETURA.md](../ARQUITETURA.md), 8.3) | Claude |
| B-07 | Portar `policy/` com os mesmos casos de teste (fase 2) — **Parcial: código portado, 54 testes no crate; falta `engine` e `injecao_invariantes`** | Claude |
| B-08 | Definir as telas do primeiro marco | Você |
| B-09 | Fixar a versão do iced no `Cargo.lock` — **Feito (`iced = "=0.14.0"`)** | Claude |
| B-10 | ~~Decidir a licença-alvo~~ — decidido: uso pessoal (D07) | Você |
| B-11 | ~~Sidecar Python com browser-use e crawl4ai (fase 7)~~ — **Feito em Rust e sidecar removido (20/10/2026)**; falta teste real no Windows com Edge | Claude |

**Fora do marco 1:** E10 a E13. E10 e E11 têm portes parciais em Rust (`vida.rs`, câmera, presença, rosto e legenda); a referência Python fica no histórico. A inferência YOLOX/YOLOv8 está ligada (02/11/2026), com rosto neural e gestos descritos acima; o aceite de hardware ainda falta. E12 e E13 não começaram como entregas completas. Cada um começa pelas regras em [REGRAS.md](../REGRAS.md).

### Limpeza do legado (histórico de 17/10/2026)

Removidos 79 arquivos obsoletos: `Orion_Ollama/`, `bin/startup/`, motores de voz antigos em `Orion_Core/`, launchers Python antigos do front, `requirements.txt` do legado e cadeia PyInstaller (workflow, spec, entrada, smoke e instruções do pacote). Saíram também os testes exclusivos desses componentes e três verificações de compatibilidade com os arquivos removidos. O front HTML/CSS/JS e seus assets continuam no mesmo caminho usado por Rust/Python e pelos testes Node. O grupo `build` e as dependências exclusivas do PyInstaller saem de `pyproject.toml`/`uv.lock`.

Em 17/10, `orion/` era preservado como especificação executável. **Substituído em 20/10:** pacote, testes de referência e benchmark Python removidos; consulta pelo histórico Git. Restam scripts de treino/avaliação de wake word, smoke e fixture MCP, fora do runtime. As proteções de caminhos antigos nos testes de política continuam válidas para dados de instalações anteriores. `ORION_LEGADO.md` e `REGRAS.md` preservam referências históricas; os fontes removidos podem ser consultados no histórico Git.

Validação da limpeza (histórica; Python e Node saíram do CI): `uv sync --python 3.12 --locked`, Ruff, formatação e Pyright (com o venv explicitado) passaram; 1.564 testes Python passaram, 3 ignorados; os 16 arquivos de testes Node passaram. O workflow Windows também passa a observar o front, o smoke de modelos e a fixture MCP compartilhados. A compilação nativa continua no CI Windows.
