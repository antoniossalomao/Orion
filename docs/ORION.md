# Orion: estado e roadmap

> Fonte única do estado do projeto. Atualizado em 18/12/2026. Se algo aqui discordar do código, vale o código, e este arquivo deve ser corrigido.

## Sumário

1. [Visão](#visão)
2. [Onde estamos](#onde-estamos)
3. [Marcos](#marcos)
4. [O que falta para fechar a V1](#o-que-falta-para-fechar-a-v1)
5. [O que só o Antônio faz](#o-que-só-o-antônio-faz)
6. [Próximos passos](#próximos-passos)
7. [Mapa da documentação](#mapa-da-documentação)
8. [Como manter este arquivo](#como-manter-este-arquivo)

## Visão

Assistente pessoal com identidade masculina, técnico, direto, não-servil. Não é um chatbot: lembra do que importa, age no computador e responde de qualquer lugar.

*"Não é uma IA. É uma extensão do sistema nervoso."*

Antônio é o administrador: decide, aprova e pode desligar qualquer coisa. Nada que o modelo diga anula isso. Os princípios que o código impõe estão em [REGRAS.md](REGRAS.md).

## Onde estamos

| | |
|---|---|
| **Versão** | 0.1.0 (V1), no `Orion_Rust/Cargo.toml` |
| **Produto** | `orion.exe` em Rust com janelas em Dioxus (WebView2), worker `orion-llama.exe` e instalador `Orion Setup.exe` |
| **Código da V1** | Completo desde 12/12/2026 ([CHANGELOG](../CHANGELOG.md)) |
| **Release** | Ainda não publicado: falta a tag `v0.1.0` e o feed assinado |
| **Depois da V1** | M2 inteiro no código (F11, F12, F13; F12.05 em 20/12/2026), M5 inteiro (F16, F17), memória da tela (F20) e utilidades de documentos (F25.06), todos de 16 e 17/12/2026; a F25 inteira (Spotify, modo jogo e 19 ferramentas de sistema, arquivos, PDF, imagem e mídia) em 19/12/2026 |
| **Aceite no Windows** | Pendente para quase tudo que entrou depois de 11/12/2026: o trabalho foi conferido no Linux (Xvfb, WebKitGTK, CLIs falsas) |
| **Testes** | Testes novos pausados ([ADR 0007](decisoes/0007-testes-e-ci-pausados.md)); o CI de PR é `cargo clippy --workspace --all-targets -- -D warnings` no Windows (`pr-check.yml`) |

## Marcos

Legenda: **feito** (no código e conferido), **no código** (falta o aceite no Windows), **parcial** (parte das fases), **pendente** (não começou).

| Marco | Fases | Tema | Estado |
|---|---|---|---|
| M0 e M1 | F00 a F10, R1 | V1: fundação, janela, segurança, gateway, agente, chat, vault, Configurações, projetos, painel e instalador | **No código.** Falta o aceite no Windows e o release assinado ([roadmap da V1](roadmap/v1.md)) |
| M2 | F11 a F13 | Trabalho e código: terminal, diff por blocos, árvore de arquivos, GitHub no app, revisão antes do commit, agenda em linguagem natural, fila resiliente, gatilho de pasta, briefing com tempo, uso real das assinaturas, preempção e agentes de código pelo ACP | **No código** (a extensão do VS Code saiu do plano em 20/12/2026) |
| M3 | F14 | Telegram e controle remoto | **Adiado (20/12/2026).** O Telegram está desligado: o bot não sobe e a janela não mostra as opções dele; o código fica, e religar é trocar `TELEGRAM_LIGADO` para `true` em `orion-core/src/channels/mod.rs` e `orion-ui/src/lib.rs`. Antes, cliente, mensagens e cartões de aprovação existiam; faltavam PIN para comandos críticos, Wake-on-LAN e fila com o PC suspenso |
| M4 | F15 | Voz | **Parcial.** Captura, palmas, AEC3, Whisper local, o VAD Silero e o modelo treinado da palavra "Orion" em cascata (acústico, Silero e Whisper; F15.06) existem; barra de voz flutuante, legendas sobre a tela e briefing em áudio (F15.09) no código desde 21/12/2026 (falta o aceite no Windows, com microfone e alto-falante); falta homologar a palavra no microfone (`orion wake-homologar`) |
| M5 | F16 e F17 | Grafo da memória e efeitos | **No código.** Feito com WebGPU da WebView2, não com o crate `wgpu` (a janela é Dioxus), e física por grade com hash em vez de Barnes-Hut (a repulsão tem corte curto). Brilho dos nós, vidro e corte fora da tomada entraram; o brilho nas estrelas do céu ficou de fora |
| M6 | F18 | Câmera e visão | **No código.** Câmera, rosto, gestos, detecção de objetos com YOLO ONNX, "onde eu deixei?" (F18.04), presença na mesa (F18.05) e o painel de privacidade com a chave geral e a luz da câmera na janela, na ilha e na bandeja (F18.06, 21/12/2026); falta o aceite no Windows com webcam real. Chaves, carteira e fones pedem um modelo ONNX com essas classes (o padrão só reconhece o celular) |
| M7 | F19 | Extensões e MCP | **Parcial.** Cliente e servidor MCP feitos; plugins WASM (F19.03) no manifesto, no diálogo de permissão e como ferramenta do agente; extensão de navegador para o vault (F19.07), o Orion como servidor de contexto do Claude Code, Cursor e Zed (F19.06), MCP Apps e catálogo de conectores (F19.04, F19.05) no código; Slack e Notion entram por login OAuth na janela (27/12, sem teste); falta o aceite no Windows com contas reais |
| M8 | F20 a F25 | Tela, web, casa, finanças, estudo e utilidades | **Parcial.** A F20 inteira no código (memória da tela com OCR do Windows, Click to Do e atas de reunião, 21/12/2026), a F21 inteira (pesquisa profunda com dossiê, navegador guiado ao vivo com notas e monitores de páginas), a F23 (extratos OFX e CSV, Google Calendar, preços pela página e diário noturno, em Mais › Vida, 21/12/2026), a F24 (FSRS, cartões de notas e PDFs, tutor socrático e mapa de lacunas, em Mais › Estudo) e a F25 inteira (documentos, Spotify, modo jogo e as ferramentas de sistema, arquivos, PDF, imagem e mídia); a F22 no código, toda desligada por padrão (Tailscale e fatos entre PCs, Home Assistant, skill privada da Alexa, atalhos do celular e notificações do Phone Link, em Configurações › Casa e celular); falta o aceite no Windows |
| M9 | F26 e F27 | Automelhoria, auditoria final, 2.0 e macOS | **Começou.** Fila de automelhoria com evidência e pausa obrigatória (F26.01, F26.03) no código, opt-in; PR automático com prints de front end (F26.02), auditoria de dependências (F26.04) e automelhoria de inteligência ligada à fila (F26.05) também; F27.01 e F27.02 feitas; faltam o aceite no Windows e o que da F27 depende do Antônio (medida no Windows, tag 2.0, conta Apple) |
| Fora dos marcos | F28 | Modo ao vivo: voz em tempo real, tela e mouse | **No código, sem merge (27/12/2026).** Sessão com prazo e freio, acesso total por padrão (cartões e exclusões opcionais), voz contínua, agente pela assinatura com arquivos e terminal e marcas na tela; PR aberto em cima do #356 e do #357, com a mudança do REGRAS.md em PR separado. Nada testado; falta o aceite no Windows |

Item por item, com o que foi feito e o que falta em cada um: [roadmap da V1](roadmap/v1.md) (F00 a F10) e [roadmap pós-V1](roadmap/pos-v1.md) (F11 a F28).

<a id="melhorias-pre-v1"></a>
<a id="melhorias-pos-v1"></a>

## O que falta para fechar a V1

1. **Aceite no Windows real:** instalar do zero pelo `Orion Setup.exe`, UAC, primeiro uso, login com senha e Face ID, WebView2 e DPI, bandeja, atalhos globais, câmera, microfone, modelo local na GPU e desinstalar. Roteiro em [tools/qa](../tools/qa/README.md) e relatório do teste de 12/12/2026 em [testes/2026-12-12](testes/2026-12-12/RELATORIO-FINAL.md).
2. **Release assinado:** par de chaves minisign, segredos no GitHub e a tag `v0.1.0`, que dispara o `release.yml` ([LEIAME do release](../Orion_Rust/crates/orion-setup/release/LEIAME.md)).
3. **Itens grandes da #118:** esperam a decisão do Antônio na #112.

## O que só o Antônio faz

- Criar e publicar a tag `v0.1.0` com as chaves minisign (`MINISIGN_SECRET_KEY` e `MINISIGN_PASSWORD` no GitHub).
- Homologar a palavra "Orion" no microfone: `orion wake-homologar` (60 pedidos de "diga Orion" e 2 h de escuta do dia a dia, sem gravar áudio; as partes podem rodar em dias diferentes com `--fase`).
- Testar no Windows: instalar do zero, bandeja, mini-janela, atalhos, autostart, tela de senha do banco, navegador com o Edge e desinstalar.
- Proteger a branch `main` (Settings › Branches, com o check `pr-check.yml` exigido; #111).
- Chaves dos provedores (`orion chave <id>`) e de embeddings (`ORION_EMBED_API_KEY`), e de 15 a 30 perguntas reais para a avaliação pessoal.
- Telegram: criar o bot, preencher token e IDs, desligar o bot antigo e testar; instalar o Tailscale e rodar `orion autostart`.
- MCP: escolher os servidores (e-mail, agenda, navegador), copiar `mcp.example.json` para `mcp.json` e rodar `orion mcp-check`; conectar o Orion ao Claude Code, Cursor ou Zed com `orion mcp-servidor conectar <ferramenta>` (com o Orion aberto) e testar uma busca na ferramenta ([guia](guias/linha-de-comando.md#o-orion-no-claude-code-cursor-e-zed)).
- Microfone e palmas: testar as teclas globais e calibrar as palmas, também com música tocando.
- Modelo local: escolher o GGUF e o Whisper no instalador e validar no notebook.
- Provas com equipamento: webcam, rosto (`orion rosto cadastrar`), modelo de objetos e presença por Bluetooth.
- Uma semana real de uso de revisão, diário, gastos e contas.
- Exportar e conferir os dados do PC antigo (`orion verify-export`) antes do descarte.
- Casa e celular (F22): instalar o Tailscale nos PCs e no celular com a mesma conta; conectar o Home Assistant com um token; criar a skill privada no console da Alexa, ligar o Funnel e parear; montar o atalho no celular; testar o Phone Link ([guia](guias/uso.md#casa-e-celular)).

A lista antiga, de outubro, ficou em [historico/auditoria-2026-10.md](historico/auditoria-2026-10.md).

## Próximos passos

Ordem combinada depois da V1 ([registro de decisões](decisoes/registro.md)):

1. Aceite no Windows do que entrou de 11 a 17/12/2026 (M2, M5, F20, F25.06).
2. **F14 (M3):** adiada pelo Antônio em 20/12/2026, com o Telegram desligado até ele pedir de volta.
3. Adiados: #111 (proteção da `main`), D05 e o plano de corte do PC antigo.

## Mapa da documentação

| Documento | Para quê |
|---|---|
| [README da documentação](README.md) | Índice de tudo o que há em `docs/` |
| [REGRAS.md](REGRAS.md) | Princípios, onde o código os impõe e o teste que os prova |
| [ARQUITETURA.md](ARQUITETURA.md) | Processos, crates, dados, saídas para fora e fluxos |
| [roadmap/v1.md](roadmap/v1.md) | Checklist da V1 (F00 a F10, R1), especificação da interface e do instalador |
| [roadmap/pos-v1.md](roadmap/pos-v1.md) | Checklist pós-V1 (F11 a F28) e especificações |
| [decisoes/](decisoes/README.md) | ADRs e registro de decisões por data |
| [guias/](README.md#guias) | Instalação, uso, configuração, linha de comando e desenvolvimento |
| [historico/](README.md#histórico) | Diário de entregas, auditoria de outubro e a migração para Rust |

## Como manter este arquivo

- Ao concluir uma fase ou item, marque-o no roadmap ([v1](roadmap/v1.md) ou [pós-v1](roadmap/pos-v1.md)) com a data e o que falta, e ajuste a tabela de [Marcos](#marcos) se o estado do marco mudou.
- Mudança que o usuário percebe vai para o [CHANGELOG](../CHANGELOG.md), em `[Não lançado]`.
- Decisão vai para o [registro](decisoes/registro.md), com data; decisão de arquitetura com contexto e consequências vira uma ADR nova em [decisoes/](decisoes/README.md).
- O relato longo do que foi feito, quando for útil guardar, vai para o [diário](historico/diario.md), no topo.
