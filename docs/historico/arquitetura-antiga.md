# Arquitetura antiga (Python e migração)

> Referência histórica: o pacote Python `orion/` e o código preservado durante a migração. O produto hoje é só Rust; veja [ARQUITETURA.md](../ARQUITETURA.md).

## 1. Referência histórica: pacote `orion/` (Python, removido do repositório em 20/10/2026; consulte o Git)

**Referência histórica (o produto é Rust).** Um processo FastAPI em `127.0.0.1`, com política de ferramentas, memória em SQLite e canais (navegador, Telegram, ponte de desktop).

| Área | Módulos | O que faz |
|---|---|---|
| Entrada e API | `app.py`, `config.py`, `__main__.py`, `log.py`, `secrets.py`, `doctor.py` | Rotas, WebSocket, configuração (opt-ins e limites), CLI `orion ...`, logs sem segredo, cofre do SO, diagnóstico |
| Acesso | `auth.py`, `netguard.py` | Senha (PBKDF2), sessão opaca, tokens de dispositivo; barreira de rede para URLs que vêm do modelo |
| Modelos | `gateway.py`, `provedores.py`, `router.py`, `costs.py`, `saidas.py`, `delegate.py`, `persona.py` | Chat em streaming com fallback e quarentena; provedores diretos; roteamento por tipo de tarefa; cota gratuita; registro de saídas; CLIs delegadas (`claude`, `codex`, `gemini`); identidade versionada |
| Agente | `agent.py`, `memory/compact.py` | Loop próprio, ferramentas sob política, marcação de conteúdo externo; resumo local de conversas longas |
| Política | `policy/` (`classes.py`, `engine.py`, `paths.py`, `shell.py`, `approvals.py`, `audit.py`) | Classes de risco, aprovações fora de banda, caminhos protegidos, shell com lista positiva, audit |
| Memória | `memory/` (`store.py`, `ops.py`, `consolidate.py`, `sleep.py`, `importer.py`, `embedders.py`, `rerank.py`, `eval.py`), `grafo.py`, `fact_routes.py`, `grafo_routes.py` | SQLite com FTS5 e vetores em numpy, fusão RRF; fatos com fonte e data; consolidação, ciclo de sono, importação, reranker desligado, grafo |
| Ferramentas | `tools/` (`desktop.py`, `system_tools.py`, `documents.py`, `processes.py`, `media.py`, `vision.py`, `web.py`) | Arquivos, comandos, documentos, processos, mídia, janelas, visão, web, todos sob política |
| Extensões | `skills.py`, `plugins.py`, `extensions/` (`catalogo.py`, `importar.py`, `host.py`, `bundled/`), `mcp_client.py`, `mcp_servidor.py`, `mcp_indice.py` | Skills em texto, plugins com concessão por hash, catálogo local e remoto, cliente e servidor MCP |
| Canais | `channels/telegram.py`, `ponte/`, `painel.py` | Telegram (texto, voz, foto, botões); ponte de desktop (teclas, captura rápida, colar o aprovado); painel de leitura |
| Voz e sentidos | `voice.py`, `wake.py` (palavra de ativação e `ClapDetector`), `transcribe.py`, `vision.py`, `screen_memory.py`, `capture.py` | Voz por clique e ao vivo; palavra de ativação e palmas (detecção local); transcrição; OCR local da tela; captura rápida |
| Visão e presença (E11) | `camera.py`, `visao_cli.py`, `visao_local.py`, `rosto.py`, `presenca.py`, `vigia.py`, `legenda.py`, `tools/camera.py` | Foto sob pedido, visão pelas assinaturas ou local (YOLO ONNX, rótulos sem imagem), rosto local do dono, presença (pausa e cumprimento; bloqueio só confirmado) e legenda ao vivo (Vosk) |
| Vida pessoal (E10) | `vida.py`, `vida_routes.py` | Finanças locais (gastos, contas, preço), cápsula do tempo, linha do tempo, diário, revisão semanal, escudo de foco, estado pela voz, sonhos e cenários |
| Rotina e segundo plano | `jobs.py`, `briefing.py`, `agenda.py`, `rotinas.py`, `downloads.py`, `automacao.py`, `tarefas_bg.py`, `research/night.py`, `historicos.py`, `modos.py`, `media_transcribe.py`, `autostart.py` | Lembretes, agendamentos, consolidação, backup; briefing; agenda; rotinas e regras de Downloads concedidas; pesquisa noturna; pânico e não perturbe |

A ordem de leitura do código, para quem entra agora: `app.py` (rotas), `policy/engine.py` (decisões), `agent.py` (turno), `memory/store.py` (dados).

## 5. Código preservado durante a migração

O backend `Orion_Ollama/`, os serviços em `bin/startup/`, os motores de voz antigos e a distribuição PyInstaller foram removidos. O histórico e as instruções antigas continuam no Git e em [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md).

O front HTML/CSS/JS antigo (`Orion_Core/Front_end_Orion/`) e a rota `/ui` foram **removidos em 21/10/2026** (a interface passou a ser o `orion-app` em iced, que por sua vez foi substituído pela janela em Dioxus em 11/12/2026); o histórico fica no Git. O Python de referência (`orion/`, `tests/`, `pyproject.toml`, `uv.lock`) foi removido em 20/10/2026 e fica no histórico do Git. O sidecar (`orion-sidecar`, `Orion_Rust/python/`) foi removido em 20/10/2026: leitura de páginas e navegador guiado são Rust. Scripts de treino/avaliação de voz, benchmark, fixtures MCP e edge-tts ainda usam Python, fora do produto.
