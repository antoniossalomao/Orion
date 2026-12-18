# Orion — estado, plano e decisões

> Fonte única do estado do projeto. Atualizado em 11/12/2026. Princípios e regras: [REGRAS.md](REGRAS.md). Arquitetura, módulos e referências: [ARQUITETURA.md](ARQUITETURA.md). Melhorias pré-lançamento v1: [ORION_MELHORIAS_PRE_V1.md](ORION.md#melhorias-pre-v1). Roadmap pós-v1: [ORION_MELHORIAS_POS_V1.md](ORION.md#melhorias-pos-v1). Como rodar: [README](../README.md). Material antigo e detalhado: [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md).

## Visão

Assistente pessoal com identidade masculina, técnico, direto, não-servil. Não é um chatbot: lembra do que importa, age no computador e responde de qualquer lugar.

*"Não é uma IA. É uma extensão do sistema nervoso."*

Antônio é o administrador: decide, aprova e pode desligar qualquer coisa. Nada que o modelo diga anula isso.

## Desempenho: memória e tempo de resposta — 18/12/2026

Pedido do Antônio (modo automelhoria com foco em desempenho, 18/12/2026). Cada mudança medida antes e depois no Linux (`orion serve` em perfil dev, banco semeado com 300 conversas e 60 mil mensagens, mais uma conversa de 5 mil); os loops de 250 ms da bandeja e de 500 ms da ilha ficam com outra sessão.

- **Histórico de conversa longa:** `Store::message_versions` buscava `id=? OR version_of=?`, e o SQLite varria a conversa inteira para cada pedido da página. Agora são duas buscas indexadas (chave primária e `idx_messages_version`). `/historico` da conversa de 5 mil mensagens: mediana de 102 ms para 10 ms; conversas curtas sem mudança.

## Efeitos visuais discretos (F17.02 a F17.04) — 17/12/2026

Pedido do Antônio ("faz tudo, mas com cuidado", M5, 17/12/2026). `[~]`: compila e foi conferido no Linux (prévia sob Xvfb e o shader WGSL rodado de verdade no wgpu sobre um print do grafo, com um programa de conferência fora do repositório; sem teste novo: ADR 0007); **sem aceite no Windows**.

- **Brilho dos nós (F17.02):** `orion-inicio/assets/efeitos.js`. WebGPU da própria WebView2 com shaders WGSL: passo claro em meia resolução, desfoque gaussiano separável em meia e em um quarto, e a luz somada por cima do grafo num canvas irmão (`mix-blend-mode: plus-lighter`). Só nós acesos e coloridos brilham (o passo claro pesa a saturação, então rótulos, anéis brancos e arestas ficam de fora) e o halo tem a cor do próprio nó. Redesenha só quando o grafo redesenha. Sem WebGPU, ou com erro de GPU, a camada some e o canvas 2D segue igual. Vale para qualquer canvas com um irmão `canvas.brilho`, então o grafo em wgpu da F16 pode reaproveitar.
- **Vidro fosco (F17.03):** `orion-main/assets/efeitos.css`. Os menus e painéis flutuantes que ainda eram opacos (seletor de projeto do Início, menus, HUD e minimapa do Maestro) ganham a mesma receita dos menus do app (cinza a 86 %, desfoque de 20 px). O visual leve tira todo desfoque e põe fundo opaco do mesmo tom.
- **Corte fora da tomada (F17.04):** `orion-main/src/efeitos.rs` lê a bateria (`starship-battery`) a cada 30 s numa thread à parte e marca a raiz com `bat`. No modo Automático, na bateria ou com "efeitos de transparência" desligados no Windows (`prefers-reduced-transparency`), fica o visual leve, o grafo para de girar sozinho e o céu e a esfera do Início caem para 5 quadros por segundo.
- **Configurações › Geral:** "Efeitos visuais" (Automático, Sempre, Desligados; padrão Automático) e "Brilho no grafo" (Desligado, Sutil, Médio; padrão Sutil). Prints em `orion-prints/f17/` nos arquivos do projeto.
- **Falta no Windows:** WebGPU ligado na WebView2 da máquina, o brilho com o grafo girando (custo de GPU), o desfoque real (a prévia no Linux não desfoca) e a troca tomada/bateria num notebook.

## Uso real das assinaturas, avisos e previsão (F13.02, F13.03, F13.05) — 17/12/2026

Pedido do Antônio ("Faz a F12 e a F13", 17/12/2026). `[~]`: compila e foi conferido no Linux com CLI falsa e arquivos de sessão de exemplo (teste temporário, não commitado: ADR 0007); **sem aceite no Windows com as assinaturas reais**.

- **Leitura (F13.02):** `orion-ai/src/cli_usage.rs`. Claude pelos eventos `rate_limit_event` do `claude -p --output-format stream-json` que o próprio Orion roda; Codex pelo retrato `rate_limits` que a CLI grava no fim das sessões (`~/.codex/sessions/**/rollout-*.jsonl`, ou `CODEX_HOME`). `Budget::record_official` guarda uma janela por tipo (5 h, semana, semana do Opus/Sonnet) e descarta as que já renovaram. Os comandos `/usage` e `/status` só existem na tela interativa das CLIs; essas duas fontes trazem os mesmos números sem gastar uma chamada.
- **Tela Uso:** Configurações › Uso › Assinaturas mostra o percentual oficial ("83% na semana, lido da CLI · acaba qui 19/12 14:00"); sem leitura, a estimativa em chamadas como antes, agora com a previsão. A rota `/budget` traz `official`, `runs_out_at` e `lasts_until_reset` por item.
- **Avisos (F13.03) e previsão (F13.05):** 80% e 90% da semana, uma vez por nível por janela, pelo mesmo canal dos avisos de cota (app e Telegram conforme a matriz de Notificações), com quando acaba no ritmo atual e, quando aperta, qual assinatura usar.
- **Limites:** entre duas chamadas ao Claude vale a última leitura (o uso feito fora do Orion só aparece na próxima chamada dele); o formato dos eventos foi tirado da documentação embutida no Claude Code 2.1, sem conta real nesta sessão; o Antigravity (`agy`) continua só na estimativa.

## Documentação da V1 (v0.1.0) — 12/12/2026

Pedido do Antônio ("quero praticamente a v1 do orion pronta amanhã de manhã", 12/12/2026). Só documentação, escrita a partir do código da `main`:

- **README da raiz:** estado da V1, o que o Orion faz, instalação no Windows (as cinco etapas do instalador), primeiros passos (as seis etapas do primeiro uso), guia das telas (Início, Conversa, Memória, Aprovações, Projetos, Rotinas, Maestro, Segundo plano, Conhecimento, Arquivadas, camadas, ilha e as nove páginas de Configurações), atalhos, linha de comando e arquitetura em alto nível.
- **`CHANGELOG.md` (novo):** notas da v0.1.0 e a seção `[Não lançado]` para as próximas mudanças. O `release.yml` exige a tag igual à versão do `Cargo.toml`.
- **`Orion_Rust/README.md`:** requisitos (WebView2), como as janelas falam com o núcleo, os 22 crates, prévias das telas em Dioxus, testes, contribuição e como publicar uma versão.
- **Iced fora do texto atual:** `ARQUITETURA.md` e esta página deixam de descrever a janela em iced como atual; os registros antigos ficam como histórico.
- **Revisões ao longo da madrugada:** PRs #189, #204, #246 e #248 acompanharam os merges até o #247 (barra com Mais, chat v2, comandos de barra, Isso?, rotinas por horário, iced fora do workspace). Ainda sem espelho no vault: o acesso ao repositório do vault não estava liberado para esta sessão.

## Iced fora de vez — 12/12/2026

Pedido do Antônio ("Tira a Iced de vez", 12/12/2026). `[~]`: `cargo clippy` e `cargo test` de `orion-setup` e `orion-sky` passam no Linux; as duas janelas foram vistas sob Xvfb; **sem aceite no Windows**.

- **Janelas do instalador:** desinstalação (`--uninstall`) e "O que mudou" (`--whats-new`) passam a Dioxus, na base do `orion-ui` (barra de título, céu em canvas, painel à direita, 960×600). A desinstalação roda fora da thread da janela, com a janela travada até terminar; abrir "O que mudou" já marca a versão como vista. A janela principal em Dioxus volta a chamar `Orion Setup.exe --whats-new` na primeira abertura visível depois de uma atualização; a chamada tinha saído junto com a `orion-app` (#177).
- **Detecção de GPU:** sem NVIDIA, o instalador pergunta ao DXGI (`windows` 0.61, só no Windows) pela placa real com mais memória dedicada; a VRAM aparece quando passa de 1 GB (placa integrada continua "não informada"). A API mostrada é Vulkan quando existe `System32\vulkan-1.dll`. Antes era `iced::wgpu` e a VRAM vinha sempre 0.
- **Limpeza:** saíram `theme.rs` do `orion-setup`, a feature `iced` do `orion-sky` (`render_image_handle`) e a dependência `iced` do workspace; o `Cargo.lock` não tem mais `iced*` nem `wgpu`.
- **Falta no Windows:** desinstalar de verdade (com e sem modelos e dados), abrir "O que mudou" depois de uma atualização e conferir nome e VRAM da GPU na Etapa 1 numa placa AMD ou Intel.

## Modelo local carregado por alguns minutos (F03.14, issue #92) — 12/12/2026

- **O que mudou:** o `orion-llama.exe` atende um pedido por linha (`--resident`) e mantém os pesos carregados entre respostas; o contexto de cada resposta sai da memória ao terminar. O Orion fecha a entrada do worker depois do prazo sem uso e o processo termina sozinho (morto em 5 s se não sair). O teto de 30% da RAM (Job Object) vale o tempo todo; a conferência de memória livre (`admitted`) roda ao subir o worker, não a cada resposta, porque os pesos já estão na conta.
- **Opção:** Configurações › Modelos › Modelo local › "Manter carregado": Não, 5, 15 ou 30 min (`local_model_keep_min`, 0 a 60; `ORION_LOCAL_MODEL_KEEP_MIN` no `.env`). Padrão 0, igual ao comportamento anterior: o processo termina ao fim de cada resposta. Trocar a opção vale em até 15 s para o worker que já está de pé.
- **Segurança do ciclo:** uma conversa cancelada no meio descarta o worker (não sobra texto velho para a próxima resposta); erro, tempo esgotado ou resposta grande demais também. Trocar de modelo ou de CPU/GPU encerra o worker antigo antes de carregar o novo. Remover um modelo instalado encerra o worker se ele ainda estiver com esse arquivo. `--worker` (um pedido e fim da entrada) continua aceito para um app antigo durante a troca de versão.
- **Não conferido:** nada disso rodou no Windows nem com um modelo real. O código só do Windows foi conferido num projeto descartável no Linux (servidor com `tokio` e o worker contra o `llama-cpp-2` 0.1.161); `cargo check` de `orion-core`, `orion-llama`, `orion-server` e `orion-settings` passou no Linux. Falta ver no Gerenciador de Tarefas o processo sumir depois do prazo. Sem teste novo, a pedido do Antônio.

## Configurações ligadas ao núcleo — 12/12/2026

Pedido do Antônio ("faz tudo", 12/12/2026) sobre o levantamento do código que faltava para a V1: as opções das Configurações que só ficavam guardadas em `janela-config.json` passam a ter efeito. `[~]`: compila (`cargo check` no Linux com stubs do GTK); testes novos de `janela_cfg`, `onboarding_imports` e `model.rs`; **sem aceite na janela real do Windows**.

- **Chaves de API (Modelos):** Gemini, Groq e Cohere abrem um diálogo com campo de senha e vão para o cofre por `/config/chave`; a ordem dos provedores se atualiza na hora.
- **Interruptores:** fatos e conversas anteriores viram as fontes `facts` e `conversations` de `/config/sources`; "Diário" virou "Notas do vault" (fonte `vault`). Briefing e pesquisa gravam o horário (`07:30` e `03:00` quando vazio) e ligam os jobs; desligar apaga o horário. Telegram usa a preferência nova `telegram_enabled` (padrão ligado; desligado, o bot não sobe mesmo com token). Presença e "Onde eu deixei" ligam `presence_enabled` e `camera_watch`, e a câmera fica ligada só enquanto um dos dois usa. Todos aplicam com a reconfiguração do núcleo.
- **Botões:** adicionar servidor MCP (comando com caminho completo ou endereço HTTPS; o envio do diálogo, com o aviso de que o comando roda neste PC, é a confiança explícita); importar do Claude e do Codex (`POST /importar/local`: as mesmas fontes do primeiro uso, tudo entra desligado, sem confiança e sem segredo); baixar modelo local (lista os de conversa não instalados, com tamanho); exportar backup (escolhe a pasta); foto de perfil (PNG, JPEG ou WebP até 10 MB, em `avatar.*` na pasta de dados, aparece na barra lateral); Face ID com Cadastrar e Apagar.
- **Valores reais:** RAM do processo e das janelas filhas (sysinfo), atalhos globais com o estado do registro e as combinações em uso, atualização baixada ou versão atual, último arquivo do backup automático, voz em uso e crédito do mês (`/voz/estado`), servidores MCP (`/mcp/connections`) e skills com liga/desliga (`/skills`, `/skills/ligar`). Sem dado, a tela diz que não há dados.
- **Aparência e tom:** fonte, tamanho e largura da conversa e movimento viram classes na raiz da janela (`Look` em `orion-main`), lidas de `janela-config.json` no início e aplicadas na hora quando mudam. Movimento reduzido também tira o texto em tempo real e para a rotação do grafo. Tom (Conciso, Normal, Detalhado) vai para `tone_directness` (1, 2, 3) e as instruções extras para `tone_custom` (uma linha, até 500 caracteres); os dois entram no prompt como dado (`onboarding::style_context`). Campos de texto das Configurações só avisam o principal ao sair do campo.
- **Limpeza:** saiu a página "Em migração" (`Page::Soon`) do `orion-main`, sem uso desde a migração das telas, e a dependência `iced` do `orion-server` (as janelas de desinstalação e de novidades do `orion-setup` e a detecção de GPU saíram da iced no mesmo dia: ver "Iced fora de vez").
- **Tirados da tela:** "Fundo Mica" (a janela em Dioxus não usa o Mica: `orion_platform::set_mica` não tem quem chame), "Legenda" da câmera (não existe recurso que descreva a câmera na ilha; a legenda do núcleo é de áudio e não tem tela) e "Importar" do backup (restaurar exige pasta nova, senha do backup e trocar a pasta de dados; fica para decisão). "Mostrar avançado" agora mostra e esconde "Logs de depuração".


Pedido do Antônio: a janela principal passa para Dioxus, no mesmo visual do instalador e do primeiro uso, e o Face ID entra na ilha. Hoje só o instalador, o primeiro uso e as Configurações (`orion-settings`, PR #157) são Dioxus; a janela principal ainda é iced.

- **Fase 1 (este PR): crate `orion-main`.** Janela redimensionável sobre `orion-ui`: ilha no topo (pílula → lendo → sucesso/erro; a senha continua como alternativa e o Face ID segue opt-in), entrada, início com o orbe, barra lateral (Projetos, depois Recentes) e chat com ferramentas em linhas planas, aprovação e compositor. Processo filho do `orion.exe`, com o mesmo protocolo JSON em stdin/stdout do primeiro uso (`link.rs`); sem principal, responde com dados de exemplo (`orion-main --preview --screen=login|face-reading|face-success|face-error|home|chat|collapsed|soon`).
- **Fase 2 (ligação ao núcleo, 11/12/2026):** `orion.exe` abre a janela em Dioxus no lugar da iced. `orion_main::host` abre o filho (`ORION_JANELA_UI`) e `orion-server/src/janela.rs` atende os pedidos com a mesma `Api` da interface anterior: `entrar` (senha, banco cifrado e segundo fator do Telegram: `entrar_codigo`), `face_iniciar`/`face_passo`/`face_cancelar` (login pelo Face ID na ilha), `convs`, `projetos`, `conversa`, `enviar` (cria a conversa real quando a da janela é nova e junta o fluxo SSE em texto, ferramentas e aprovação), `aprovar` (decide e retoma o turno) e as Configurações (`cfg_values`, `cfg_set`, `cfg_action`). Em Configurações têm efeito no núcleo: idioma, ferramentas do computador e da web, sem confirmação por ação, não perturbe, palavra Orion, palmas, sincronização do vault, fontes (calendário, e-mail, repositórios, web), início com o Windows, escala e densidade; o resto fica guardado em `janela-config.json` na pasta de dados. Em 12/12/2026 ligaram as últimas: "Como o Orion deve te chamar" grava o nome do perfil (`POST /config/name`, a persona usa o nome novo depois de refeito o núcleo; o campo "Nome completo" saiu, sem dado no núcleo), a coluna Telegram dos avisos vira `telegram_events` (exclusões por grupo: lembretes e agendamentos, rotinas, tarefas e Maestro, cota, contas e briefing), as colunas Windows e Som valem pelo vigia de `janela_avisos.rs` (aprovação nova, rotina, tarefa em segundo plano e resposta que terminou com a janela fechada; notificação só com a janela fechada, som pelo `MessageBeep`, não perturbe cala os dois), o modelo padrão (Auto, Claude, Codex ou Orion; Gemini saiu por não ter chat por assinatura) fica com a conversa desde a criação e manda Claude e Codex pela CLI da assinatura, e o Maestro vai a `/canvas-config` (o menu do Maestro no canvas também, que antes mandava o campo errado). O modo autônomo continua só ligando com a senha (REGRAS.md). Também atendidos: notas, captura, conflito do vault, Conhecimento, Arquivadas, Segundo plano, canvas do Maestro e Aprovações com histórico (`janela_extras.rs`, `janela_canvas.rs`), quadros da câmera (`janela_camera.rs`) e a ilha de desktop como filho (`ilha.rs`, `ORION_ILHA_UI`). A bandeja, os atalhos globais, a palavra de ativação e a reabertura pela ilha vivem em `segundo_plano.rs`: fechar a janela mantém o Orion na bandeja e `--background` começa escondido, sem a iced. A iced foi apagada em 11/12/2026: sem o WebView2 o Orion avisa e encerra.
- **Fase 3:** Memória, páginas ainda marcadas "em migração" (Aprovações, Projetos, Rotinas, Nuvem, Conhecimento, Arquivadas, Maestro), editor, paleta, captura rápida, menus, mini-janela, ilha de desktop, HUD da câmera, voz ao vivo e conflito do vault, cada uma em sua thread; a iced sai quando todas migrarem.
- **Validação:** `cargo test -p orion-main` (11 testes: fases do Face ID, grupos de recentes, protocolo, mensagens) e, no `orion-server`, `cargo test -p orion-server janela` (entrada pela senha, conversas, configurações e, com `ORION_TEST_GATEWAY` apontando para `scripts/mock_llm.py` com `MOCK_PATH=/tmp/orion-janela-aprovado.txt`, chat e aprovação ponta a ponta contra o núcleo real). Prints e fluxo completo em Xvfb/WebKitGTK; sem aceite no WebView2 do Windows.

## Face ID na ilha de desktop — 11/12/2026

Pedido do Antônio: a barrinha de verificação do Face ID, que ficava no topo da janela principal, aparece na Dynamic Island; a ilha some com o Orion em foco; e há um comando para ocultá-la.

- **Face ID na ilha:** com a ilha de desktop aberta (Windows, sem `ORION_ILHA=0`), a janela principal manda ao principal o Face ID da tela (`ilha_face`: pílula na entrada, lendo, sucesso, erro) e o principal repassa à ilha (`{"ev":"face"}`). A ilha vira `Mode::Face` e aparece mesmo antes do login e com o Orion em foco; tocar nela começa ou cancela a leitura na janela (`face` → ação `face`). A leitura continua na janela principal, com o HUD da câmera nela; a senha segue como alternativa. Sem ilha de desktop, a pílula continua no topo da janela.
- **Oculta com o Orion em foco:** a janela avisa quando ganha ou perde o foco (`ilha_foco`); ao fechar para a bandeja, a ilha volta.
- **Comando:** Ctrl K › "Ocultar a ilha" / "Mostrar a ilha". Fica guardado em `ilha.json` na pasta de dados. Oculta, a verificação do Face ID ainda aparece.
- **Validação:** testes de `orion-island` e `orion-main` passam no Linux, com testes novos das regras (`Desk`, protocolo, paleta e texto do Face ID). Falta o aceite no Windows real (foco, DPI e câmera).

## Dynamic Island no desktop — 18/11/2026

Pedido do Antônio: transformar a mini barra em uma ilha persistente no topo do Windows, seguindo as referências visuais enviadas.

- **Janela própria:** `orion-app::run` usa um daemon iced com duas janelas. A ilha não substitui nem redimensiona a conversa; fechar a janela principal continua deixando o processo na bandeja.
- **Estados:** desktop (344×60), cápsula sobre outro app (156×36) e conversa expandida (496×264). Clique, `Ctrl+Alt+Espaço`, palavra Orion e duas palmas usam a mesma ativação existente. Esc, botão Recolher e perda de foco recolhem; voltar ao desktop restaura o estado de repouso. Transição de 240 ms, respeitando Reduzir movimento.
- **Windows:** o adaptador lê somente a classe da janela em primeiro plano, sem título/conteúdo nem captura. A ilha fica sempre à frente, fora do Alt+Tab e da barra de tarefas, centralizada na área útil do monitor, com recorte arredondado inclusive no renderizador CPU. Em repouso não toma o foco. A identificação nativa da janela principal fica explícita para não aplicar Mica/Face ID na ilha.
- **Conversa:** campo compartilhado com o chat, enviar/parar, microfone por clique, voz ao vivo, prévia curta da resposta e botão para abrir o Orion completo. Sem botões de aprovação na prévia cortada. Os recursos de voz/palmas continuam dependendo dos opt-ins e modelos configurados; a ilha não liga o microfone por existir. Escondida antes do login e com o Windows bloqueado.
- **Validação:** 550 testes existentes passaram no Linux, sem falhas; adaptador nativo checado para Windows MSVC; três capturas da ilha renderizadas pelo próprio código Rust e compostas num desktop Windows simulado. A suíte exigiu os arquivos de desenvolvimento do ALSA no ambiente Linux, preparados apenas no workspace. Sem testes novos nem CI reativado. Aceite com foco, monitores/DPI e microfone no Windows real continua pendente; screenshots de Windows são simulação visual, com o componente renderizado do código Rust.

- **Publicação (19/11/2026):** PR [#133](https://github.com/antoniossalomao/Orion/pull/133), branch `codex/orion-desktop-island`, atualizado sobre a `main` (`9506264`). A conciliação preserva céu, DPI, ícone oficial, atalhos personalizáveis, colagem de imagem, encerramento do primeiro uso e sincronização ao sair. A ilha mostra o atalho configurado e respeita Reduzir movimento do Windows. Validação após o rebase: **555 testes existentes passaram no Linux, sem falhas nem avisos**, e `orion-platform` passou na checagem Windows MSVC. Nenhum teste novo foi criado; o aceite físico no Windows permanece pendente.

## Bugs médios do QA Vulkan e conferência do PR #131 — 18/11/2026

Rodada pedida pelo Antônio: conferir o que estava "Conferir" no Quadro Orion QA e corrigir os bugs de gravidade média. Branch `claude/youthful-archimedes-bpe9ip`. Tudo `[~]`: suíte existente rodada no Linux, sem teste novo (pausa de 21/10/2026) e sem aceite na janela real do Windows.

- **Conferido no código (PR #131):** C1 (modo App destrava só por `ORION_DB_PASSWORD`; sem ela abre a janela trancada), C2 (motivo do cartão com caminho resolvido; `realpath` segue links e junctions, o que cobre também a parte 1 do M18), A1 (tamanho inicial limitado à área útil dividida pela escala), A2 (`CommandTree` mata a árvore no Parar e no tempo esgotado), A3 (selo "Salvo no vault" só com nota), A4 (`/sessoes?arquivadas=true`), A9 (`validate_step` das pastas). Falta o aceite na janela.
- **Chat:** M2, o Parar era tratado duas vezes (modo real e local) e o local derrubava o fluxo da mensagem da fila que acabara de sair; agora só o modo real trata. M3, a resposta parada fica com o texto parcial e a marca "Resposta interrompida". M4, a ferramenta que esperava aprovação mostra aprovada, negada ou resolvida. M19, Ctrl+V com imagem na área de transferência vira anexo (PNG temporário apagado depois de lido; `arboard` com leitura de imagem). M17, apagar conversa pede um segundo clique no próprio menu.
- **Janela e mini barra:** M6, a mini barra arrasta pela faixa do topo, guarda a posição em `mini.txt` e a janela principal volta para a posição dela. T27/B19, a mini barra e a paleta Ctrl+K (M9) abrem com o foco no campo. M13, ícone oficial na janela (`assets/orion.png`) e no `orion.exe` (`build.rs` com `rc.exe`, mais VERSIONINFO, B15). M5 é falso positivo: o mínimo de 760×520 existe e o `SetWindowPos` do teste o contorna.
- **Onboarding e login:** M14, o primeiro uso guarda o progresso sem segredos em `primeiro-uso.json` e volta à etapa da senha; o X no primeiro uso encerra em vez de esconder na bandeja. M8, a tela de login explica que o banco cifrado pede a senha a cada abertura e depois do bloqueio do Windows.
- **Persona (M1 e M15):** `persona.rs` não mudou. O agente monta o prompt com `onboarding::personalize_persona`: o nome preferido do perfil (só letras, até 40 caracteres) entra no lugar de "Antônio" e uma linha fixa diz que o papel usuário é o administrador falando agora, nunca conteúdo externo, em segunda pessoa. **Pede o seu aval no PR** (núcleo imutável).
- **Privacidade e vault:** M11, o aviso da detecção de presença virou ponto discreto ("Presença"); o padrão já era desligado. M12, a última rodada da sincronização do vault (ok ou motivo da falha) aparece em Configurações, abaixo da opção; o padrão `vault_sync = true` ficou, porque o seu vault depende dele. M16, a política não mudou (REGRAS.md: leitura roda direto): o texto de Privacidade agora diz que leitura não pede aprovação em pasta nenhuma e que o que é lido vai ao provedor. **Decisão sua:** pedir aprovação para ler fora das pastas de trabalho muda um princípio e o teste `ler_arquivo_comum_nao_pede_confirmacao`.
- **Instalador:** M20, manifesto `asInvoker` no `orion-setup`; só a instalação pede UAC, pelo relançamento de `elevation.rs`. Prévia e notas de versão deixam de pedir.
- **Maestro:** M18 parte 2, nó novo que bateria em outro (existente ou ainda pendente no núcleo) vai para a direita dele, ao lado e não por cima; antes descia 40 px e o chat cobria a nota. M18 parte 3/T23: sobre um nó o iced entrega o cursor "levitando" e a ligação parava na borda; no arrasto e ao soltar o cursor é pousado (`land()`), e a ligação chat → nota é criada. A nota ligada não alimenta o chat do canvas (só arestas chat → chat levam "dado"): é lacuna de recurso, não bug.
- **Conferido na janela (Linux, Xvfb, perfil de teste e LLM simulado):** A2 (caminho Unix), A3, A4, A9, C1, C2, M1/M15 (prompt enviado), M2, M3, M4, M8, M9, M12, M14, M16, M17, M18, M19 e a ligação do T23. A3: sem nota gravada o selo diz "Salvo no Orion"; com o diário ligado e a nota em `03 Recursos/Orion/Memória/`, "Salvo no vault" (o diário recusa gravar se o vault não tem o projeto `[[Orion]]`, e isso só aparece no log). Com ganchos temporários, fora do commit: A1 (área útil 1280×720 a 130% abre em 1280×720; sem o teto, 1872×1170), M5 (a janela não encolhe abaixo de 760×520), M6/T27/B19 (mini barra com foco no campo, arrasta, guarda e volta à posição; a principal volta ao lugar). M7: no Linux não houve quadro em branco ao abrir a mini barra.
- **Achado na conferência:** a mini barra pedia 660×340, mas o mínimo de 760×520 da janela a prendia em 760×520. Ela agora solta o mínimo ao abrir e o devolve ao voltar (`run::MIN_SIZE`). O Windows também aplica o mínimo, então o mesmo valia lá.
- **Recursos do Windows sem `rc.exe`:** os scripts de build rodaram com `llvm-rc` no lugar: o `orion.exe` leva ícone (7 tamanhos) e VERSIONINFO; o `orion-setup.exe`, ícone, VERSIONINFO e manifesto `asInvoker` (M13, M20, B15). Falta só a ligação no executável real, no Windows.
- **M5 corrigido no app:** o mínimo do winit só vale ao arrastar a borda; `SetWindowPos` e programas de encaixe passam por baixo. No `Resized`, abaixo de 760×520 (fora da mini barra e de janela minimizada), o app devolve a janela ao mínimo. Conferido sem gerenciador de janelas no Xvfb: 400×300 voltou a 760×520; a volta da mini barra segue restaurando 1440×900.
- **M10, causa provável achada e corrigida:** o instalador abria o `orion.exe` com `env_clear()`, diretório de trabalho na pasta do app e sem `SystemDrive`/`ProgramData`. Sem essas variáveis o Windows não expande caminhos do registro como `%SystemDrive%\ProgramData\Microsoft\Windows\Caches` e cria a pasta literal no diretório de trabalho, que é o "ao lado do app" do cartão. O worker `orion-llama.exe` (variante Vulkan, citada na evidência), o extrator de documentos, os comandos do primeiro uso e os servidores MCP tinham o mesmo corte. Agora todos recebem as variáveis base do Windows (`SystemDrive`, `ProgramData`, `ALLUSERSPROFILE`, `ProgramFiles`…, nenhuma secreta). **Não reproduzido no Windows:** confirmar abrindo pelo instalador numa pasta limpa.
- **M7, causa provável tratada:** ao abrir a mini barra a janela aparecia no tamanho da principal e só depois encolhia, recriando a superfície já visível. Agora tamanho, mínimo, posição e nível mudam antes de mostrar. O app registra `mini barra: primeiro quadro` com os milissegundos (`orion.performance`, nível info): 32 ms no Linux. **Não medido no Windows com Vulkan.**

## Polimento do front: tokens, textos, segredos — 10/11/2026

Rodada de polimento de `orion-app`, `orion-setup` e `orion-sky`, sem mudar fluxo nem layout. Método visual baseado em unslop, de Damir Sokolovsky (CC BY 4.0); o protótipo venceu onde os dois divergiam (eyebrow em caixa alta, saudação e itálico do nome ficam).

- **Espaçamento:** `theme.rs` (app e instalador) ganhou a escala `SP_*`, ajustada ao protótipo (2, 6, 10 e 14 além da grade de 4). Todo `.padding`/`.spacing`/`pad(...)` literal usa a escala; valores soltos (3, 5, 7, 9, 11, 13, 15, 22, 26, 27, 30, 34) caíram no passo vizinho. Zero fica literal; larguras e alturas de componente não entram na escala.
- **Cor e raio:** nenhuma `Color::from_rgb` fora de `theme.rs`. Véus, céu e halo do grafo, realce do botão principal e cores do instalador viraram tokens; raios soltos viraram `R_*`. A mancha roxa do fundo do login usa o acento. `FG3` do instalador passou de `#75767d` (~4,0:1) para `#8e8f96`, o mesmo do app.
- **Aprovações:** o cartão pendente da fila fica em superfície neutra e o âmbar só no ponto do cabeçalho (decisão do Antônio; diverge do protótipo). O cartão do chat não mudou.
- **Textos:** 56 chaves sem uso removidas; ponto final tirado de frases únicas; jargão interno (fases F15/F18, variáveis `ORION_*`, mmap, minisign) trocado por linguagem de usuário; gerúndio de Portugal corrigido; `›` como único separador de caminho; 18 frases em inglês escritas no código foram para o Fluent. As 63 descrições de Configurações (F07.03) ficam.
- **Segurança:** senha, código e chave digitados viajam em `Secret` (`app.rs`), que não aparece no `Debug` e é zerado ao soltar; `pw`, `resume_pw`, `auto_senha` e a chave do formulário são zerados em vez de só esvaziados. Camadas e páginas não usam mais `unwrap` sobre estado opcional. Aprovação, login e política não mudaram.
- **Performance:** `view()` medido em release fica entre 5 e 150 µs por tela, então não houve `lazy` novo. Aprovações e a prévia do editor passaram a usar o cache de parse de markdown (Aprovações: de 88 para 70 µs).
- **Céu na resolução da tela (sobre o `sky_frame.rs`):** o frame saía em no máximo 800 px (1280 com GPU) e era esticado, e a imagem em modo "cobrir" vazava da área, passando por cima da barra lateral e do painel do login. Agora o `orion-sky` aceita densidade (`set_pixel_scale`; o instalador segue em 1,0), o frame é composto do tamanho exato da área na densidade da tela (teto de 1920 px na CPU e 2560 com GPU; a redução automática de 14 ms continua valendo) e a constelação ficou mais distante (`compact_constellation(0.6)`). O app passou a ler a densidade do sistema (`Msg::Dpi`). **Não medido:** custo de desenhar o frame maior numa janela real sem GPU. O céu do onboarding segue a mesma regra: quadro do tamanho exato do painel, na densidade da tela (antes, no máximo 800 px na CPU e 1600 com GPU).
- **Não conferido:** janela real, DPI 125–200%, Windows e câmera. O instalador não tem fotos (`cargo snap` cobre só o app), por isso os tamanhos de fonte 9, 9,5 e 10 e os glifos `✕`/`✓` dele ficaram como estavam. `cargo audit` e `cargo deny` não estão instalados neste ambiente.

## Medidor de orçamento, rascunho local, cache de 8 bits e esquecimento suave — 05/11/2026

Itens A3, L1, L7 e M3 do Radar Orion. Compilado no Linux; o worker `orion-llama` só existe no Windows e foi conferido num projeto descartável fora do repositório que compila o mesmo `inference.rs` contra o `llama-cpp-2` 0.1.160 (compilou). **Nada rodou com um modelo real e não há aceite no Windows.** Sem teste novo, pela pausa de 21/10/2026.

- **A3, medidor de orçamento:** `Custos::linha_orcamento()` monta o bloco `[ORÇAMENTO DE CHAMADAS]` com o uso e o que resta de cada cota com limite (gateway e provedores). O agente o acrescenta no fim do prompt de sistema, depois da hora, para não quebrar o prefixo estável que o cache do provedor reaproveita. Só informa: não bloqueia nada e não muda a política (REGRAS.md: custo zero (sem API paga)). Sem cota com limite, o bloco não aparece. O `budget.rs` (cotas semanais das CLIs) não entrou: só as cotas diárias do `Custos`.
- **L1, rascunho por repetição:** `orion_local::lookup::rascunho` propõe até 8 tokens que vieram depois da última vez que os 3 tokens finais apareceram; o worker confere tudo num só passo e aceita só o que a amostragem gulosa escolheria. O texto final é o mesmo que sem rascunho; o ganho é velocidade e depende de a resposta repetir trechos. Se o modelo não aceitar cortar o cache pela metade, o worker refaz o cache e desliga o rascunho nessa resposta. Não é o `ngram-mod` do llama.cpp (que não está na API do `llama-cpp-2`). **Ganho não medido.**
- **L7, cache de atenção em 8 bits:** `kv_q8` no pedido ao worker liga `Q8_0` para chaves e valores com atenção flash; se o backend recusar, o contexto sobe em f16. **Sem medição de memória nem de qualidade.** O contexto local é de 2048 tokens, então a economia é pequena. O worker novo e o app precisam ser da mesma versão, porque `Request` rejeita campos desconhecidos.
- **M3, esquecimento suave das conversas (desligado por padrão):** o Antônio aprovou o princípio em 05/11/2026 (agora em REGRAS.md, seção Memória). Com a chave `memory_soft_forgetting` ligada em Configurações › Memória (valem após Salvar e aplicar), a busca dá à mensagem de conversa um peso entre 1,0 e 0,5 conforme a idade (meia-vida de 90 dias). Só reordena: nada é apagado, arquivado ou escondido, e fato, documento e nota do vault ficam de fora. Compilado e com a suíte existente; **sem captura da tela nova nem aceite no Windows.**

## Configurações: vault, atalhos globais, estilo e modelos por tarefa — 04/11/2026

Issue #74. Compilado no Linux; a parte Windows dos atalhos (`orion-platform`) foi conferida com `cargo check --target x86_64-pc-windows-msvc`, mas o app inteiro não compila nesse alvo aqui. **Sem aceite visual nem teste dos atalhos no Windows.**

- **Pasta do vault** saiu do fim de Sistema e foi para Memória, com seletor e checagem só de leitura (existe, `.obsidian`, `00 Inbox`). Saíram três linhas estáticas que pareciam opções.
- **Atalhos globais editáveis:** Ctrl+Alt+Espaço, O, I e P agora são remapeáveis na tela de Atalhos, com a mesma detecção de conflito dos atalhos da janela. O sistema só aceita letra, dígito, F1–F12 e Espaço; se outro app já usa a combinação, volta ao anterior e avisa. Os rótulos do menu da bandeja deixaram de citar a combinação.
- **Estilo das respostas:** dois controles (direto↔detalhado, casual↔formal) e texto livre de até 500 caracteres, gravados em `runtime-preferences.json` (`tone_directness`, `tone_formality`, `tone_custom`). Antes o "Tom" não era enviado a lugar nenhum. Entra no prompt como bloco de preferência delimitado (`style_context`), sem tocar em `persona.rs` nem em política; vale após Salvar e aplicar.
- **Modelo por tarefa:** os campos `gateway_model_fast`, `gateway_model_heavy` e `vision_model`, que só existiam no `.env`, agora aparecem em Modelos e valem após Salvar e aplicar, **mas só com gateway próprio** (`ORION_GATEWAY_URL`/`ORION_GATEWAY_MODEL`); com provedores por chave o modelo de cada um segue vindo do provedor. A tela avisa isso na descrição de cada campo.

- **Limpeza:** saíram botões e linhas mortas ("Trocar senha" que só mostrava aviso de protótipo, "Resetar banco" e "O que mudou" marcados "Em breve", o selo fixo "Mostrar quem respondeu") e o texto de protótipo do Grafo. O editor do `settings.toml` só aparece com "Mostrar avançado" ligado. Os dados de exemplo continuam, porque o `orion-snap` os usa nas capturas.

## Visão neural com GPU: rosto, objetos e gestos — 02/11/2026

Pedido do Antônio: usar GPU para melhorar a análise, permitir até 1 minuto no cadastro e manter a entrada rápida; melhorar também objetos e gestos. Esta etapa substitui a primeira correção de coleta por LBPH registrada abaixo.

- **Runtime compartilhado:** `vision_runtime.rs` carrega ONNX Runtime uma vez, tenta DirectML com preferência por GPU de alto desempenho no Windows, CoreML no Mac e CPU como alternativa. Confere SHA-256 dos artefatos conhecidos, mantém sessões prontas e faz uma inferência de aquecimento antes da câmera. Falha de execução na GPU também permite nova tentativa em CPU. O SFace tem pesos constantes retirados da lista de entradas, só em memória, para permitir otimização/fusão; os pesos não mudam.
- **Face ID:** `face_neural.rs` usa YuNet em 640×640 com proporção preservada, cinco pontos (olhos, nariz, cantos da boca), alinhamento por similaridade e SFace de 128 dimensões. Múltiplos rostos impedem o cadastro/autenticação. Perfis novos usam formato 3, média e cinco modelos de pose cifrados; os formatos LBPH 1/2 continuam legíveis. É preciso recadastrar para usar o motor neural.
- **Cadastro:** 40 amostras, em cinco posições guiadas: frente, esquerda, direita, queixo acima e abaixo. Pede captura 1280×720 quando o driver oferece; confere luz, saturação, nitidez, margens, estabilidade e consistência. O orçamento total de 60 s inclui a preparação no backend; a coleta/conferência leva pelo menos 25 s. Antes de salvar, exige três acertos em quadros novos. Os deslocamentos dos cinco pontos só orientam a pose 2D: não medem profundidade.
- **Entrada:** mantém 640×480, câmera e consulta a cada 100 ms, só o quadro novo e três acertos seguidos com variação da imagem capturada, sem exigir que o descritor de identidade varie. Os modelos são preparados em segundo plano quando o Face ID já está ativado; a sessão também tem expiração independente para não manter a câmera ligada se a interface abandonar a leitura. Latência completa e qualidade biométrica ainda dependem da webcam/driver reais. O limiar neural adaptativo fica em 0,55–0,65, acima de 0,363 da referência SFace, mas sem validação ROC própria. Não é prova de vida.
- **Objetos:** o painel passa a executar YOLOX-S (80 classes COCO), com caixas, rótulos, pontuação e backend real no HUD. Modelos YOLOv8 configurados continuam aceitos. Letterbox substitui a deformação da imagem; as caixas voltam aos pixels originais. Inferência em fio próprio, com um quadro pendente, a cada 200 ms na GPU ou 500 ms na CPU; resultados antigos saem do HUD. NMS é por classe, com rejeição de valores inválidos. Avistamentos gravam só rótulo/confiança/hora, deixam coordenadas nos valores neutros do esquema legado, excluem pessoa e limitam retenção a 7 dias.
- **Gestos:** movimento por blocos no quadro inteiro, descoberta inicial e periódica, correção do recorte pelos sete pontos da palma, reaquisição de rastreio e preferência pela mão mais próxima da anterior. Classificação usa também os pontos 3D estimados da mão; exige confiança de 0,75, estabilidade temporal e movimento coerente para deslizes. Uma perda breve não rearma o gesto. Ações e permissões continuam as mesmas; gesto não autentica nem aprova.
- **Instalação e interface:** opção **Visão com GPU: rosto, objetos e gestos**, desmarcada por padrão, instala runtime/DirectML e cinco modelos (~298 MB transferidos). YuNet (MIT), SFace e YOLOX (Apache 2.0) vêm do OpenCV Zoo, com revisão e SHA-256 fixados. Não há download na abertura nem envio de câmera/rosto. A interface pt-BR/en mostra os cinco pontos, contador, orientações de pose, objetos e tempos/backends da análise. Cancelar o módulo interrompe a captura mesmo durante a carga de modelos. Pedidos pendentes carregam uma geração de cancelamento; resultados atrasados não retomam a leitura. A abertura do driver não prende o fechamento da janela, e câmera, leitura e cadastro disputam a mesma reserva. O runtime recupera a pasta salva pelo instalador; o painel respeita a escolha atual de câmera e modelo de objetos.

**Integração para publicação:** alterações incorporadas à main `9d5deb9` (agenda, Telegram, diário e atualizações de dependências preservados). Antônio autorizou commit e push direto na main nesta sessão.

**Validação desta etapa:** suíte exigida dos 15 crates com `cargo test --locked`: **550 testes passaram, zero falhas e sem avisos**, incluindo os últimos ajustes. Sintaxe dos módulos novos, catálogos pt-BR/en e espelhamento da documentação conferidos. Verificação manual com as APIs de produção e imagens públicas de referência: descritores faciais Rust/OpenCV com cosseno 0,9991–0,9996; duas fotos da mesma pessoa com 0,7352 e fotos de pessoas diferentes com 0,0577/0,1147; ônibus detectado com pontuação ~0,94 e duas mãos abertas com confiança ~0,99. Esses exemplos não medem FAR/FRR. Sem testes novos e sem reativar CI, conforme a pausa de 21/10/2026. Sem GPU/webcam Windows neste ambiente e sem publicação de pacote.

**Board:** ORI-564 e ORI-565 foram consultados; continuam com os dados da primeira coleta LBPH. A escrita externa continua aguardando a autorização já solicitada após o bloqueio da revisão automática. Preparado localmente para revisão: atualização do Face ID neural e aceite Windows cobrindo instalação, DirectML, cadastro/entrada, objetos, gestos, cancelamento e outra pessoa. Nenhuma nova tentativa de escrita no Notion nesta etapa.

## Cadastro do Face ID com controle de qualidade — 02/11/2026

**Histórico da primeira correção, substituído pela etapa neural acima.**

Pedido do Antônio: o cadastro terminava rápido demais e o reconhecimento falhava no uso. O fluxo antigo aceitava 8 quadros a cada 250 ms, conferindo só a luz do quadro e a presença de um recorte facial.

- `faceid.rs` agora aguarda 2 s para exposição/foco, coleta 24 amostras separadas por pelo menos 500 ms e leva no mínimo 15 s, com limite total de 45 s. Exige três quadros estáveis antes de aceitar uma amostra; confere tamanho, margens, luz/contraste do próprio rosto, saturação e nitidez antes da equalização. Recortes incompatíveis e duplicatas quase idênticas não avançam o contador.
- O limiar é calibrado comparando cada amostra à média das outras, sem incluir a própria amostra. Vetores inválidos e cadastros inconsistentes são recusados. Antes de gravar, o mesmo verificador precisa reconhecer o cadastro em três quadros novos, com variação. Interrupções reiniciam a variação da sequência de acertos.
- A ilha mostra o contador real e orientações em pt-BR/en para luz, distância, enquadramento, estabilidade e conferência final. Um cadastro ainda encerrando impede outro cadastro e o uso simultâneo da câmera pelo módulo ou pela leitura.
- O modelo novo usa versão 2 e mantém leitura do formato 1. Para aproveitar a coleta nova, é preciso **cadastrar o Face ID de novo** em Configurações › Câmera. Continua usando Haar heurístico + LBPH, sem pontos faciais anatômicos nem prova de vida. A qualidade biométrica e os limites de nitidez/estabilidade precisam de aceite na webcam real do Windows.

Validação: suíte existente dos 15 crates exigidos em `AGENTS.md`, com `cargo test --locked`, passou no Linux: **550 testes, zero falhas e sem avisos**. Sintaxe dos seis arquivos Rust alterados, IDs/traduções dos catálogos pt-BR/en e espelhamento no vault conferidos. Sem testes novos e sem reativar CI (pausa de 21/10/2026). Aceite com webcam Windows pendente; nenhum pacote Windows publicado nesta sessão.

Board: criados o card de correção e o card de aceite Windows, este atribuído ao Antônio. A atualização final do card de correção para Em revisão/Executor Antônio foi bloqueada pela revisão automática de autorização de escrita externa, inclusive com payload reduzido a status/executor. O card de correção permanece Em andamento/Executor Codex; atualização depende de autorização direta do Antônio. O resultado completo da validação está registrado aqui.

## Board Notion: rodada de 10 tarefas — 30/10/2026

Branch `claude/fervent-newton-7pa6ci`. Código compilado no Linux; **sem testes novos** (pausa de 21/10/2026); sem aceite na janela real do Windows.

- **F12.04:** agendamento atrasado mais de 6 h (PC desligado ou suspenso) não dispara: vira aviso "Agendamento pulado" e recalcula o próximo horário (`ATRASO_MAX_AGENDAMENTO_S` em `orion-core/src/jobs.rs`). **Não feito:** acordar o PC pelo Agendador do Windows.
- **F12.03:** agendamentos vencidos rodam um após o outro, na ordem do horário. Falha tenta de novo em 1 e 2 min; na terceira, o agendamento passa para o próximo horário e sai um aviso urgente.
- **F13.05:** `Custos::alertas()` avisa uma vez por período quando uma cota passa de 80% e outra quando chega ao limite; roda nos jobs a cada 5 min. O chat continua sem bloqueio.
- **F01.11:** tamanho e posição da janela (e com isso o monitor) ficam em `janela.txt`, ao lado de `interface.txt`, gravados ao fechar; só o app real reabre na posição salva. Posição absurda (monitor removido) volta ao centro. **Não medido:** janela pronta em menos de 1 s.
- **F06.17 (parcial):** `orion vault-backup [destino]` compacta o vault em `vault-AAAAMMDD-HHMMSS.zip` (padrão: `<dados>/backups`), sem `.git`, `.trash` e `workspace*.json` do Obsidian; não segue symlink e recusa destino dentro do vault. **Não feito:** imagens geradas linkadas na nota; botão no app.
- **F03.07 (parcial):** `complete_tier` (sem ferramentas: consolidação, resumos, pesquisa) devolve a mesma resposta para pedido idêntico por 24 h, só em memória (até 64 itens; esvazia ao trocar a configuração). O chat com ferramentas não usa cache. O cache de prompt do provedor depende de cada API e não foi ligado.
- **F04.15:** ação destrutiva só libera Aprovar no cartão depois de digitar o comando (ou caminho) exato; sem argumento de comando, o nome da ferramenta. Vale no chat e em "Aguardando você"; atalho de teclado também respeita. Pelo Telegram continua só o botão.
- **F04.21 (parcial):** ao chegar no limite de passos (padrão 25 por projeto), o Orion pergunta se deve continuar, em vez de um erro seco. **Não feito:** até 3 tarefas em paralelo com fila.
- **F10.17 (parcial):** o status das CLIs no painel traz `versao` (`<cli> --version`, sem shell e sem `ORION_*`, guardada por 1 h). As CLIs continuam se atualizando pelo canal oficial; o Orion não atualiza nenhuma. Falta mostrar a versão na interface.
- **F14.11:** cada senha errada no login manda aviso ao dono no Telegram (só o IP do cliente, nunca senha ou usuário). Tentativa durante a trava não avisa.

**Segunda leva (mesmo dia, mesma branch):**

- **F15.10:** o botão Ouvir de cada resposta chama `POST /voz/ouvir`: sintetiza com a voz configurada (edge-tts, que registra a saída, ou a voz do Windows) e toca no Windows. Pânico corta. Fora do Windows responde 501.
- **F06.17 (completo, menos imagens):** botão "Gerar zip" em Configurações › Memória (`POST /vault/backup`), na pasta de backups.
- **F04.21 (completo):** até 3 tarefas em segundo plano ao mesmo tempo (`MAX_PARALELAS`); as outras ficam `na_fila`, começam por ordem de chegada e podem ser canceladas na tela Nuvem.
- **F06.22 / F07.09:** Configurações › Memória › Sobre você lista os fatos com Editar e Esquecer (mesmas rotas da tela Conhecimento).
- **F10.17 (completo):** o Painel mostra a versão de cada CLI de assinatura (ou "não instalada").
- **F14.04:** no Telegram, um turno do agente por vez; mensagem que chega com o PC ocupado recebe "está na fila" e é respondida em seguida, na ordem.
- **F04.31 / F07.11 (parcial):** `ORION_TELEGRAM_EVENTS` (Configurações › Conectores) escolhe os tipos de aviso que vão ao Telegram; vazio = todos. Os demais continuam no app. Vale ao reiniciar. Windows, som e bandeja seguem nas preferências locais de Notificações.
- **F11.05:** `executar_comando` com código de saída diferente de zero devolve uma dica para o modelo explicar a causa e oferecer o comando corrigido, que é nova chamada e passa pela mesma aprovação.
- **F12.01 (parcial):** criar e listar agendamentos devolvem `proximas_execucoes` (3 próximas, DD/MM HH:MM). Linguagem natural continua a cargo do modelo.
- **F23.11:** lembrete de água a cada N minutos das 8h às 22h (`ORION_WATER_EVERY_MIN`, 0 desliga) e aviso 30 min antes da hora de dormir (`ORION_BEDTIME_AT`). Opt-in; não perturbe e pânico seguram. Presença pela câmera não foi ligada.
- **F12.13:** rotina que falha para no passo e avisa (urgente) dizendo qual passo e o motivo.
- **F04.25:** com memória no turno, o prompt de sistema manda apontar e perguntar quando pedido, fato e nota divergem (REGRAS.md: o Orion não decide sozinho qual fato vale). Persona não foi tocada.
- **F06.12 (parcial):** com `ORION_VAULT_DIARIO` ligado, o resumo diário pessoal (Você fez) vira nota em `03 Recursos/Orion/Memória/Diário/AAAA-MM-DD - Você fez.md`, sem sobrescrever e sem commit. **Não feito:** gerar na nuvem com o PC desligado.

**Terceira leva (mesmo dia):**

- **F06.18:** `/nota` no app real grava ou atualiza agora a nota da conversa no vault (`POST /sessoes/:sid/nota`), com as mesmas proteções do diário e sem commit, mesmo com o diário automático desligado. `/vault` já abria a busca.
- **F05.02 (parcial):** `/resumo` no app real pede ao agente o resumo da conversa no próprio chat. `/imagem` continua desligado.
- **F12.10 (parcial):** timer: `gerenciar_lembretes` aceita `em_minutos` (1 a 1440) e cria o lembrete sobre o mesmo agendador. Falta a barra lateral.
- **Review do Codex no PR #69:** 17 achados, todos corrigidos e resolvidos (aprovação destrutiva por outros caminhos, monitor removido, login nativo, fila de tarefas: vaga, retomada, canal, pânico, cota, drenagem e cancelamento serializados, diário ao vivo, hora de dormir após meia-noite, backup com temporário exclusivo e cópia em fluxo).

**Quarta leva — fechar os parciais (mesmo dia):**

- **F06.17 (completo):** imagem gerada citada na conversa (`![](/imagens/img-…)`) é copiada para `03 Recursos/Orion/Memória/Imagens/` quando a conversa vira nota (diário ou `/nota`), e o link fica relativo (`Imagens/<nome>`). Nunca sobrescreve; a pasta não pode apontar para fora do vault.
- **F12.10 (completo):** barra lateral com "Timer" (5, 15 e 25 min) e os 3 lembretes pendentes mais próximos, com tempo restante e Concluir (`GET /lembretes`, `POST /lembretes/timer`, `POST /lembretes/:id/remover`). Atualiza a cada 6 s junto com o resto.
- **F15.10 (completo):** leitura em voz alta de documento: botão Ouvir nos artefatos de texto do chat e `POST /resultados/:id/ouvir` (PDF, DOCX, planilha, texto da Biblioteca). Texto longo é lido em partes (até 20 mil caracteres); pânico corta entre partes.
- **F04.31 / F07.11 (completo):** Configurações › Notificações virou matriz evento × canal (Windows, som, Telegram); o Telegram tem 8 grupos de aviso e vale na hora (o app recria o canal; `config_recarregar` também aplica). Bandeja mantém o ponto; Não perturbe continua.
- **F12.04 (completo no código):** `ORION_WAKE_PC` (Configurações › Automação, desligado) mantém a tarefa `Orion\Despertar` no Agendador do Windows, com "despertar o computador", 1 min antes do próximo agendamento ou lembrete; sem pendência, apaga. Precisa dos timers de despertar permitidos no plano de energia. Sem aceite no Windows.
- **F12.01 (completo):** `agenda_frase::interpretar` entende pt-BR sem modelo: "todo dia às 8h", "a cada 30 minutos", "de hora em hora", "amanhã às 15h30", "hoje às 9 da noite", "daqui a 20 minutos", "10/11 às 9h". `gerenciar_agendamentos` ganhou `frase`; lembrete aceita a frase em `quando`. Semana/mês ainda não existem e viram erro claro.
- **F04.15 (completo):** no Telegram, Aprovar numa ação destrutiva pede o texto exato (o mesmo do app, com segredos mascarados); outra resposta não aprova e a ação segue esperando.
- **F03.07 (completo):** a hora (`[AGORA]`) foi para o fim do prompt de sistema; persona, índice, skills e política formam um prefixo igual entre turnos, que o cache implícito do Gemini e da OpenAI reaproveita. Nenhum provedor usado exige marcação explícita.
- **Ficam para o Windows/nuvem:** F01.11 (medir janela < 1 s), F06.12 (gerar o diário na nuvem com o PC desligado: não há servidor do Orion fora do PC).

## Módulo de câmera e gestos com as mãos — 30/10/2026

Pedido do Antônio: a tela de câmera do Face ID também abre como módulo de câmera, com gestos. Princípio novo em [REGRAS.md](REGRAS.md): **gesto com as mãos só abre e navega; nunca aprova nem executa**.

- **Motor (`orion-core/hand_gestures.rs`):** MediaPipe Hands (modelos ONNX do OpenCV Zoo, Apache 2.0): detector de palma 192×192 com 2016 âncoras, 21 pontos num recorte girado 224×224, e rastreio que pula o detector quando a mão já está na imagem. Gestos por regras geométricas (mão aberta, punho, joinha, paz, apontar), estabilizados por 4 quadros e com 1 s de intervalo, mais deslize esquerda/direita. Um detector de movimento em CPU (80×60, parte de baixo do quadro) só acorda a inferência quando algo se mexe. A inferência usa o `ort` 2.0.0-rc.15 com `load-dynamic`: DirectML no Windows, CoreML no Mac, CPU no resto, com queda para CPU se a GPU recusar.
- **Instalação:** opção "Gestos com as mãos" no instalador (desligada por padrão). Baixa o ONNX Runtime 1.24.4 com DirectML e o DirectML 1.15.4 (pacotes NuGet oficiais da Microsoft, ~215 MB, extraindo só as DLLs) e os dois modelos (~8 MB), todos fixados por versão e SHA-256 no catálogo do `orion-local`, para `%LOCALAPPDATA%\Orion\runtime`. O `orion.exe` continua único.
- **Servidor (`camera_module.rs`):** câmera a ~15 quadros/s numa thread própria, ligada só com o módulo aberto. Analisa movimento, mão e rosto, e guarda só o último quadro em miniatura. Não abre junto com o Face ID.
- **Janela:** painel flutuante no canto inferior direito, com o HUD do Face ID (cantos no rosto, esqueleto da mão, `[GESTURE]`, `[PROCESSOR]`, `[DIRECTML: ms]`) e ponto vermelho de câmera ligada. Abre em Configurações › Câmera › "Abrir a câmera" ou pela paleta. Cada gesto faz a ilha mostrar o nome e a ação. Ações: mão aberta → Início; paz → captura rápida; apontar → paleta; deslizar → voltar/avançar; punho → pausa a escuta; joinha → só "OK".
- **Validação:** pipeline rodado com o ONNX Runtime 1.24.4 (Linux, CPU) em quadros reais: palma em ~9 ms, pontos em ~5 ms, confiança de 0,92–0,99 e "mão aberta" reconhecida. Falta o aceite no Windows: DirectML, webcam e os gestos ao vivo.

## Face ID local e Dynamic Island — 29/10/2026

Pedido do Antônio: entrar e confirmar pedidos que exigem senha olhando para a câmera, "igual um Face ID", em CPU pura e sobre o LBPH existente. Princípio novo em [REGRAS.md](REGRAS.md) (aprovado pelo Antônio no próprio pedido): **o Face ID é opt-in, só vale na janela nativa e a senha continua sempre como alternativa**; o princípio do rosto passou a citar os botões da janela como forma de cadastro.

- **Motor (`orion-core`):** `rosto_lbph.rs` ganhou medição de luz (média e contraste, saída cedo sem varredura), detecção Haar numa cópia de até 160 px de largura, recorte no quadro original e LBPH **uniforme** (59 rótulos × grade 8×8, raiz de Hellinger, 3776 floats). `extrator_haar_lbph` usa o pipeline novo: vetores de presença cadastrados antes (512 floats) deixam de bater e precisam de novo cadastro. `camera.rs` pede ~640×480 MJPEG, reduz todo quadro maior para caber em 640×480 antes de analisar e ganhou `Fluxo`: câmera num fio próprio, só o último quadro em memória, decodificação no máximo a cada 200 ms. `faceid.rs`: modelo cifrado em `faceid.bin` (fora do banco, que pode estar trancado no login) com limiar calibrado no cadastro (8 amostras), verificador com três acertos seguidos e variação de imagem, falha por pouca luz (8 quadros escuros), por rosto que não bate (8 quadros) ou por prazo (7 s), trava após 5 leituras falhas até entrar com senha, e tíquetes de aprovação de uso único (60 s).
- **Ligação nativa (`orion-server/appmode.rs`):** `face_id_iniciar/passo/cancelar/cadastrar/desligar`. Entrar libera a senha guardada no cofre (`ORION_FACEID_LOGIN`, como o Hello) e abre o núcleo; aprovar emite tíquete. `/modo/autonomo` e `/modo/panico` (sair) aceitam `faceid` no lugar da senha. Trocar a senha, restaurar backup e aprovar ferramentas continuam sem Face ID.
- **Interface (`orion-app`):** `island.rs` (estado e fluxo) e `views/island.rs` (Dynamic Island no estilo da ilha de voz: `ISLAND_BG`, borda `LINE2`, Geist, cinturão de Orion como glifo, `ACCENT` lendo, `OK` no sucesso e `DANGER` no erro; pílula em espera, expande lendo, pulso no sucesso e tremor discreto no erro, que foca o campo de senha). `views/login.rs::varredura` é a tarefa de fundo com ritmo de 250 ms (`MissedTickBehavior::Skip`); cada passo roda em `spawn_blocking` no núcleo. A ilha anima a 16 ms só enquanto lê ou muda de forma. Ativar/desligar em Configurações › Câmera.
- **Limites:** não é prova de vida (foto boa engana câmera comum); limiar sem validação em pessoas reais (sem conjunto/ROC), como o resto do LBPH. Falta aceite físico com webcam no Windows. Validação: `cargo test --locked -p orion-core -p orion-server -p orion-app` verde, sem avisos; testes unitários do Face ID rodados localmente (25) e não commitados (pausa de 21/10/2026). Medição (release, Linux, CPU da nuvem): `analyze_frame` 640×480 em 0,58 ms (quadro escuro 0,10 ms) e prévia do HUD em 0,17 ms, ≈0,3% de um núcleo a cada 250 ms; o `view()` da janela com ilha/HUD leva menos de 0,1 ms por quadro (orçamento de 16 ms). No renderizador por software (tiny-skia, só CPU, pior caso; o app usa wgpu), a ilha lendo soma ~16 ms à tela de login (886 → 902 ms, dominada pelo céu) e a ilha com HUD soma ~14 ms à Home (46 → 60 ms); falta medir na GPU do Windows. A análise roda em `spawn_blocking` do núcleo e a câmera num fio próprio; a thread da interface só recebe mensagens. Visual aprovado pelo Antônio em 30/10.

## Imagens com skill forçada — 29/10/2026

PR [#65](https://github.com/antoniossalomao/Orion/pull/65), mergeado na `main`. Corrige o achado P2 do Codex na PR #61: em `/chat` com `imagens` e `skill`, a skill forçada acrescentava o par assistente/ferramenta antes do bloco que anexa as imagens, que só age se a última mensagem for do usuário. As imagens eram consumidas e não chegavam ao modelo. Agora entram na mensagem do usuário antes da skill forçada (`orion-core/src/agent.rs`). Validação: `cargo check --locked -p orion-core`; sem teste novo (pausa de 21/10/2026). Segue sem aceite físico no Windows.

## Recursos nativos e remoção da integração externa — 27/10/2026

Pedido do Antônio: excluir n8n do produto e conectar os demais recursos identificados na auditoria. Implementação integrada pelo [PR #62](https://github.com/antoniossalomao/Orion/pull/62), merge `e9dce17967249faf9087f82dd6be75c0f9c3662f`, incluindo a main do PR #61. Os testes e verificações abaixo não comprovam o uso dos dispositivos no PC do Antônio.

| Recurso | Ligação implementada |
|---|---|
| Configurações persistentes | `runtime-preferences.json`, validado e gravado por troca atômica, sem segredos e fora do backup. `GET/PUT /config/runtime` autenticado; a interface distingue salvo, aplicado e disponibilidade. Salvar e aplicar prepara outro núcleo no mesmo processo e troca os jobs/escutas; pedidos em andamento e aprovações pendentes impedem a troca |
| Voz | Seção Voz configura Whisper local, TTS, wake, palmas, barge-in e limites; fallback Groq depende da configuração e chave próprias. Microfone captura áudio Windows e devolve a transcrição ao compositor, preservando rascunho/conversa. Ao vivo usa histórico temporário, STT, gateway sem ferramentas/memória e TTS; parar, pânico, bloqueio e duração interrompem a sessão. `/ws/voice` também deixa de devolver o erro incondicional. Voz instalada no Windows permite fala sem Python; edge-tts continua opcional. GPU de STT depende de pacote com `local-vulkan` |
| Câmera e legenda | Controles reais de câmera, visão, presença, objetos, Bluetooth e legendas; ações para fotografar/descrever, descrever tela e cadastrar/apagar rosto. Legendas Windows usam microfone/Whisper internos e mostram as linhas reais na interface, sem a frase de exemplo. Presença/biometria continuam sinais locais; não autorizam ferramentas |
| Objetos e memória | YOLOv8 ONNX e reranker deixam de retornar resultado vazio/erro fixo: Tract executa os modelos na CPU; tokenizer e pesos do reranker são locais. Modelos não são incluídos no instalador. Memória oferece controle de reranking, fatos e conversas anteriores |
| Fontes | Preferências no banco filtram candidatos FTS/vetoriais antes da fusão e as ferramentas relacionadas, inclusive origem MCP. Consultas só com palavras comuns não recuperam documentos automaticamente |
| Privacidade | Memória da tela com intervalo/retenção/exclusões/OCR; históricos de área de transferência e comandos com retenção e consulta. Captura contínua depende de opt-in próprio e dos jobs |
| Automações | Nova seção Automações e pesquisa: jobs, horários de briefing/pesquisa/sono/diário/revisão, tópicos e CLIs. Editor YAML de rotinas/Downloads valida, confere revisão e revoga concessão ao salvar; concessão/revogação/execução e simulação de Downloads ficam acessíveis |
| Conexões | MCP/skills/plugins têm controles persistentes; UI cadastra/edita conexões, testa/desativa, autoriza/revoga contas OAuth, vincula calendário, instala pasta de plugin e apresenta revisão antes de ativar. Credenciais e serviços externos ainda exigem configuração própria |
| Sistema e backup | Pastas de vault/backups/repositórios/pastas confiáveis, retenção, exportação cifrada e restauração em outra pasta. Perfil nativo não recebe o backup legado em claro. Autostart grava/lê o Windows; atalho da mini barra registra/desregistra e persiste a escolha |
| Terminal | O terminal nativo executa o comando digitado pela pessoa autenticada com a ferramenta real, respeitando autorização de computador/pânico; sai a resposta `(simulado)` do modo conectado |
| Integração removida | Removidos módulo, registro e variável de ambiente de n8n. Não há substituto por webhook nem dependência nova desse serviço |

Opt-ins continuam desligados até escolha explícita. A solicitação conecta controles e caminhos reais; não fornece modelos, chaves, credenciais, microfone ou webcam ao ambiente de desenvolvimento. [PR #62](https://github.com/antoniossalomao/Orion/pull/62) mergeado em 27/10/2026. Passaram os 550 testes existentes. Verificação fora do repositório confirmou MiniLM real (0,9998 para o trecho correto; 0,000016 para o irrelevante), YOLOv8 real (ônibus e pessoas), persistência e filtros de Fontes, terminal real, revisão/revogação de automações, autenticação e aplicação das preferências após reiniciar. Outro smoke do transporte nativo confirmou troca do núcleo sem reiniciar o processo, preferências aplicadas, Fontes preservadas e recusa de autenticação inválida. A integração da `main` (#61, `2616453`) foi publicada em `20379ad`, sem conflitos no GitHub; os 550 testes passaram novamente. A recarga também preserva as opções aplicadas em memória pela `main`, conexões MCP e revisões de plugins já concedidas nesta sessão, conferindo novamente o hash/escopo. Um smoke com MCP stdio real e plugin embutido confirmou preservação e que revogações não são desfeitas na recarga. Geradas 16 capturas de layout pt-BR/en, com estados injetados para inspeção visual. [Build Windows manual 40600265923](https://github.com/antoniossalomao/Orion/actions/runs/40600265923), release/SQLCipher/app+Setup, concluído com sucesso no commit base `b0acc6f`. O [build final 40604552924](https://github.com/antoniossalomao/Orion/actions/runs/40604552924) concluiu com sucesso na main integrada `e9dce17967249faf9087f82dd6be75c0f9c3662f`, release/SQLCipher/app+Setup, sem worker nem pesos de IA local. [Baixar Orion-Windows-App](https://github.com/antoniossalomao/Orion/actions/runs/40604552924/artifacts/12782072444): ZIP de 82,966,997 bytes, SHA-256 `e9935a3ab0ab8d0274a0ce6ef0cc7c8fc84d18fa56d8adf107e45859d2ad5162`. Download conferido: cinco arquivos esperados, quatro hashes do manifesto válidos, executáveis PE x64 válidos, cópias do app idênticas e marcadores dos novos recursos presentes. A interface escolhe GPU real automaticamente; Whisper e ONNX usam CPU neste pacote, sem Vulkan de IA local. As mudanças documentais posteriores não alteram o código compilado. Aceite de microfone, câmera, atalhos e credenciais reais ainda depende de Windows com os dispositivos/serviços configurados.

## Autorização única de ferramentas — 26/10/2026

Pedido explícito do Antônio: autorizar as ferramentas uma vez no primeiro uso, sem confirmação por ação, e permitir habilitar/desabilitar nas Configurações. O consentimento fica desmarcado até a escolha da pessoa, na última etapa do onboarding nativo após instalar o app. A nova seção **Configurações → Ferramentas** permite autorizar tudo, desligar tudo ou ajustar computador, web e dispensa de confirmações separadamente. As mudanças valem para as próximas ações sem reiniciar o núcleo.

`tool-permissions.json` guarda a escolha somente neste computador, fora do perfil e dos backups. Na ausência do arquivo, instalações legadas preservam os opt-ins de ambiente para computador/web e continuam com confirmação por ação; o consentimento salvo passa a prevalecer. O registro das ferramentas é preparado na abertura sem executá-las: o agente filtra o que mostra e a política nega chamadas de grupos desligados, inclusive selecionadas anteriormente. `GET/PUT /config/tools` exige autenticação, registra a mudança, persiste por troca atômica e depois atualiza a política. As capabilities mostram o estado efetivo.

A concessão dispensa cartões de execução, ações destrutivas, leitura sensível e escalada após conteúdo externo. O contexto de sistema informa ao modelo a autorização efetiva; `abrir_app` deixa de afirmar que sempre pede confirmação. Classes conhecidas, isolamento, revisão/concessão de extensões, limites, auditoria, modo só leitura, pânico e aprovação específica para auto-modificação continuam. Não ativa captura contínua, câmera, voz ou integrações sem configuração/credenciais. A nova seção também corrige a descrição de modo autônomo, que só aumenta os passos por pedido.

Validação: **550 testes existentes passaram**. Verificação descartável conferiu padrão sem consentimento, concessão, persistência, revogação, isolamento, revisão, limites, auditoria, classes e modo só leitura; o fluxo HTTP autenticado executou `abrir_app` com o programa inofensivo `true` e modelo simulado local, sem aprovação, preservou a escolha após reiniciar e negou a mesma chamada após desligar. Quatro capturas Linux/tiny-skia de onboarding/Configurações em pt-BR/en foram inspecionadas. Nenhum teste novo ou CI automático foi adicionado. A mudança exige atualizar **o aplicativo**, pois trocar apenas o Setup não altera as ferramentas do Orion já instalado. Instalação e abertura real de apps no Windows seguem para aceite no PC.

**Publicação autorizada:** Antônio respondeu “Sim, autorizo” à aprovação explícita de alterar os arquivos protegidos `REGRAS.md` e `orion-policy`, dispensar confirmações inclusive para ações destrutivas e publicar/mergear o PR. A autorização resolveu o bloqueio anterior da revisão automática. Implementação publicada na branch `codex/autorizacao-unica-ferramentas` e pacote manual completo gerado, sem modelos locais nem reativação do CI automático.

[PR #60](https://github.com/antoniossalomao/Orion/pull/60), implementação `78b3355d762821bedac4fc141633c83d0161f2b3`. [Build manual completo 40431719600](https://github.com/antoniossalomao/Orion/actions/runs/40431719600) concluído com sucesso em 38 min 14 s: release, SQLCipher, app + instalador, sem worker/pesos locais. [Artefato Orion-Windows-App](https://github.com/antoniossalomao/Orion/actions/runs/40431719600/artifacts/12704275988), ZIP de 80.307.944 bytes, SHA-256 `fcfabe23f2cbc308714f83320132dd5c132c31e62fcf037df29becb7e7ef3df6`. Download e conferência local: cinco arquivos esperados, quatro hashes do manifesto válidos, cabeçalhos PE válidos, as duas cópias do app idênticas e marcadores das novas permissões presentes no executável. Os commits seguintes só documentam o resultado e a auditoria, sem mudar o código compilado. Instalação e uso reais continuam pendentes de aceite Windows.

### Recursos existentes sem ligação completa à interface — diagnóstico de 26/10/2026

Antônio perguntou se há outros recursos no código sem acesso/ativação no app. Leitura estática desta revisão; não comprova o estado do PC. Nenhum dos recursos abaixo foi habilitado por esta auditoria. Este quadro é o diagnóstico anterior; a implementação posterior está na seção de recursos nativos de 27/10 acima.

| Recurso | Estado confirmado e acesso atual |
|---|---|
| Voz por clique, TTS, palavra Orion e palmas | Núcleo/rotas e escuta Windows existem; `VOICE_ENABLED`, transcritor/modelo e opt-ins de wake/clap são configuração manual. `Msg::Mic`, `Msg::Live` e os switches de Voz ainda mudam estado local, sem ligar o caminho de áudio real. Wake exige bundle validado; não basta o modelo candidato |
| Câmera sob pedido e visão da tela | Há captura/descrição; dependem de `CAMERA`/`VISION_TOOLS`, provedor compatível e permissões/dispositivos. Os switches da seção Câmera são locais. Isso não comprova presença/biometria/objetos completos |
| Memória da tela e históricos locais | `SCREEN_MEMORY`, `CLIPBOARD_DAYS` e `COMMAND_HISTORY` iniciam desligados; coleta/consulta/poda existem no núcleo. Não há controles equivalentes ligados às Configurações nativas |
| Briefing, pesquisa noturna e ciclo de sono | Jobs existem, mas horários/tópicos/vault/web e opções específicas vêm da configuração. Sem horário, não há agenda correspondente. Autorizar ferramentas web na UI não configura esses jobs por si só |
| Rotinas e regras de Downloads | Diagnóstico anterior: faltava editor/assistente nativo para escrever os arquivos e conceder. A ligação posterior está registrada na seção de 27/10 acima |
| MCP/skills/plugins e agenda | Há descoberta, catálogo e concessões; a UI mostra parte do estado e testa MCP/ativa skills. Adicionar conexões e vincular agenda ainda depende de configuração/fluxos do núcleo; “liberar ferramentas” não instala nem autentica conectores |
| Backup e recuperação | Primeiro uso configura backup/Drive; os comandos `backup-exportar`/`backup-importar` são reais. Os botões completos de exportar/importar da tela Sistema ainda só aparecem no protótipo; no uso real não oferecem esse fluxo |
| Fontes e ajustes de Sistema | Fontes não filtra a recuperação do núcleo. Os switches de iniciar com Windows/atalho em Sistema também mudam somente preferências locais; o primeiro uso tem código próprio que grava o autostart no Windows |
| Voz ao vivo, YOLO e reranker ONNX | Incompletos: `ws_voice` encerra com erro mesmo após o opt-in; `Detector::detectar_jpeg` retorna vazio; `LocalReranker::score` informa runtime não vinculado. Não são recursos prontos só esperando uma chave |
| Terminal da interface | `Msg::TermRun` imprime saída marcada como simulada; a ferramenta `executar_comando` do agente é um caminho real separado |

Evidências principais: `orion-core/src/config.rs`, `orion-server/src/estado.rs`, `orion-server/src/rotas/{voz,mod}.rs`, `orion-app/src/{app,live}.rs`, `orion-app/src/views/settings.rs`, `orion-core/src/visao_local.rs` e `orion-core/src/memory/rerank.rs`. Pendências de Voz/Fontes já têm cards no board. A auditoria não amplia o escopo de implementação do PR #60.

## Polimento e desempenho do Setup — 26/10/2026

[PR #59](https://github.com/antoniossalomao/Orion/pull/59). Após os novos prints do Antônio, o diagnóstico do pacote anterior confirmou que `orion-setup` forçava `tiny-skia` e calculava cada quadro do céu na thread da interface. O rótulo Vulkan indicava suporte detectado, não uso da GPU pela janela. O Setup passa a preferir wgpu quando encontra GPU real, com fallback para tiny-skia se a superfície falhar e respeitando `ICED_BACKEND` explícito. Isso independe da opção Vulkan de IA local. O céu continua sendo composto na CPU, agora em uma thread persistente, com somente um quadro pendente e fundo imutável compartilhado; sem foco, para de pedir quadros e reduz o polling. Não é um shader de céu na GPU.

Os cartões ganham altura/espaçamento para duas linhas, selo Recomendado localizado com altura própria e texto de hardware sem corte; o rodapé deixa de afirmar “GPU 0 GB” quando a VRAM não é informada. A descrição de Vulkan esclarece que só afeta modelos locais e exige driver/pacote compatíveis. O conteúdo das etapas pode rolar sem deslocar Voltar/Continuar. O total vazio deixa de mostrar −0 GB. Modelos, voz e Vulkan continuam desmarcados.

Validação final: **550 testes existentes da suíte e três testes de `orion-sky` passaram**, sem testes novos/CI automático. Seis capturas Linux/tiny-skia das etapas 1/3/4 em pt-BR/en, com fontes substitutas para a prévia, inspecionadas. Nas amostras temporárias de 120 atualizações por cena, p95 entre 0,010 e 0,509 ms; são medições da lógica nesta máquina, sem comprovar FPS nem uso da GPU no Windows. [Build manual somente do instalador 40420877580](https://github.com/antoniossalomao/Orion/actions/runs/40420877580), fonte `2ba52ad05de8ed92093b5f89873c9d34db50ad78`; o resultado e artefato ficam na execução. Aceite no Intel UHD do Antônio permanece pendente.

## Configurações e instalador — 26/10/2026

[PR #58](https://github.com/antoniossalomao/Orion/pull/58). Pedido do Antônio: Fontes e Painel somente nas configurações, Resultados fora da navegação e correção do acesso negado ao criar `C:\Program Files\Orion`. Fontes/Resultados já estavam ajustados na base; Painel agora é seção do modal (inclusive `/config painel`, carregamento autenticado e Atualizar), removido de Mais, da paleta e das capturas de páginas. Nenhum dado de artefatos foi removido.

O Setup solicita UAC pelo Windows antes de instalar ou desinstalar, preservando caminho, argumentos Unicode e pasta de trabalho; cancelar encerra antes de gravar arquivos. Prévia, hardware de protótipo e `--whats-new` abrem sem essa solicitação. O módulo de elevação passou na checagem de tipos para `x86_64-pc-windows-msvc`; isso não comprova instalação real no Windows. Os **550 testes existentes passaram** no Linux com Rust 1.97.0 (dependências sem otimização/debug para a validação neste ambiente); nenhum teste novo nem CI automático foi criado.

O pedido posterior autoriza build **somente do instalador**, manual no GitHub. `windows-app-cpu.yml` ganhou `somente_instalador`: compila apenas `orion-setup --bin orion-setup`, sem app, worker ou modelos, e publica `Orion-Windows-Instalador` com Setup, instruções e SHA-256. Esse artefato substitui o Setup do pacote existente e precisa manter a pasta `cpu` ao lado; sozinho não é pacote offline completo. [Execução manual 40416699527](https://github.com/antoniossalomao/Orion/actions/runs/40416699527), fonte `03d0b5fac93b943ee1ec9981f8ff6008627223ed`, iniciada para produzir esse artefato. O resultado pode ser acompanhado na execução; instalação real no Windows ainda depende de reteste.

## Correções do review do PR #61 — 27/10/2026

A branch incorpora a main `56eeb64`, preservando os controles de ferramentas e os recursos do PR. Os conflitos em rotas, carregamento da interface e catálogos Fluent foram resolvidos; as mensagens das duas branches têm IDs únicos em pt-BR/en. O guarda de injeção já classificava anexos e trechos recuperados; agora também classifica resultados de ferramentas externas (web/MCP e busca de memória com documentos) antes de truncar e enviar ao modelo, inclusive após aprovação. Só contadores e avisos sem conteúdo são registrados. A recarga reconstrói os limites diários dos provedores no mesmo objeto de custos consultado pelo gateway, painel e jobs, junto dos endpoints e sob a trava entre chamadas; o uso acumulado permanece no SQLite.

Validação desta correção: **550 testes existentes passaram, zero falhas e zero ignorados**, com a suíte completa do AGENTS.md no Linux/Rust 1.97.0 (dependências sem otimização e debug para esta execução). O teste de atualização por assinatura/hash, antes relatado como falho no PR, também passou nesta rodada. Os catálogos preservam os 55 rótulos novos do PR e os 21 da main com suas traduções originais, sem IDs duplicados. Sem testes novos nem CI automático. Aceite Windows continua pendente.

## Board Notion: rodada F05/F06 — 29/10/2026

- **F06.10** (frontmatter de conversa): o Orion já grava e valida `fonte: orion`; a regra do vault (`claude.md`) passa a listar `orion` (vault PR #114). Card em revisão.
- **F05.04** (`@` cita nota): a busca do `@` casa também pelo caminho da pasta; a inserção continua `@[[título]]` (`orion-app/src/views/composer.rs`). `cargo check -p orion-app` sem erros; sem teste novo (pausa de 21/10). Pendente aceite na interface Windows.
- **F02.25** (limpar área de transferência em 30 s): **pausado** pelo Antônio; o app não tem fluxo de cópia de segredo. Card bloqueado no board.
- **Vault sincronizado (pedido do Antônio, 29/10/2026):** ao abrir o Orion, a pasta do vault faz pull fast-forward da `main` (`orion-server/src/estado.rs`); falha vira aviso no log. Notas criadas pelo Orion já fazem commit e push normal na `main` (`auto_push`, sem force). Se a main remota estiver à frente, o push espera o pull; nunca sobrescreve.
- **Caminho do vault:** salvar uma nova pasta em Configurações mostra o aviso para reiniciar o Orion (o servidor só usa o caminho novo na inicialização).
- **F07.03** (parcial): "Restaurar" por opção (aparece só quando o valor difere) e "Restaurar padrão desta seção" no topo de cada seção, usando a foto da primeira execução em `runtime-defaults.json` (`GET /config/runtime/padrao`). Descrições curtas ficaram para depois, a pedido do Antônio; sem ponto azul.
- **F07.06:** o toast de aviso ganha "Abrir configurações" quando a mensagem é de cota (Uso), modelo/chave (Modelos), ferramentas (Ferramentas) ou vault (Sistema). `/config <seção>` já existia (F01.23). Os avisos fixos do chat (banner da conversa) não têm link.
- **F02.05** (espelho): `settings.toml` em `<dados>/settings.toml` espelha as preferências de Configurações (sem segredos). Editável no app (Sistema › settings.toml, Salvar aplica na hora) e observado a cada 2 s: edição à mão aplica o que der e reescreve o espelho. `GET/PUT /config/toml`. Escolha do Antônio: mostrar o conteúdo no app (sem "Abrir arquivo"). Valores que exigem reiniciar continuam sendo aplicados só na inicialização.
- **F02.26** (parcial): tabela `TREINO` em `orion-app/src/onboarding.rs` com a política de treino de cada provedor de Configurações › Modelos, mostrada na linha do provedor. Conferida em 29/10/2026 em fontes de terceiros; Google (gratuito treina), Mistral (gratuito treina por padrão) e Groq (não treina) com confirmação pendente no site oficial. Cerebras, GitHub Models, NVIDIA, Z.ai e Brave ficaram como não verificado. **Não feito:** bloquear envio de código e vault privado a provedores que treinam (regra R23). Exige mudar o roteamento do gateway.
- **F05.01:** texto digitado durante a resposta entra numa fila e é enviado na ordem ao terminar; comandos (/) não entram. Aviso "Na fila" no chat.
- **F06.15:** cada nota que o Orion grava na conversa entra no relatório da sessão da conversa em `03 Recursos/Relatórios de Mudanças`. Ao fechar o Orion, grava um relatório da sessão (só se houve mudanças).
- **F02.05 (ao vivo):** editar o `settings.toml` à mão aplica na hora, pelo mesmo caminho do Salvar e aplicar (gancho `RECONFIGURE_HOOK`).
- **F07.06:** o banner fixo do chat só existe nos dados de demonstração; os avisos reais saem como toast, que já tem o link.
- **F02.26 (bloqueio):** turno com nota do vault, código ou documento de projeto no contexto não usa Google nem Mistral (`ChatGateway::PROVEDORES_QUE_TREINAM`). Cobre o contexto selecionado (`@`, anexos, projeto) e, a partir da ferramenta que lê, o restante do turno: `buscar_memoria`, `ler_arquivo`, `listar_arquivos` e `consultar_git` marcam `private_data` no contexto. Google excluído mesmo no plano pago, por não haver distinção de plano no código.
- **F07.03 (completo):** cada uma das 63 opções de Configurações mostra uma descrição curta, em pt-BR e en (tabela `DESCRIPTIONS` em `resources.rs`). Sem ponto azul, a pedido.
- **F02.26 (confirmação):** quando o turno é privado e só sobram Google e Mistral, o agente não envia; a conversa mostra um cartão "Enviar mesmo assim" / "Cancelar". Confirmar libera a conversa para o próximo envio (`POST /sessoes/:sid/permitir-envio-privado`) e reenvia a última mensagem. Limitação: o reenvio repete a mensagem no histórico.
- **Pendente:** verificação das políticas nos sites oficiais e testes (pausa de 21/10).

## Pendências de código da v1 — 27/10/2026

Branch `claude/kind-bohr-j6hi1g`. Entram, como `[~]` (código compilado e suíte existente verde no Linux; **sem testes novos** pela pausa de 21/10/2026; sem aceite na janela real do Windows): F08.06/F08.07 (nota raiz e clone de projeto), F06.07 (diário), F06.08 (comparação de conflitos), F05.11/F05.12 (imagens e áudio no chat), F04.09 (guarda de injeção), F09.04/F09.05 (tokens no painel e "Você fez") e F07.08 (recarga de configurações). Detalhes e limites de cada item em [ORION_MELHORIAS_PRE_V1.md](ORION.md#melhorias-pre-v1). Limites que valem para o conjunto: o ModernBERT ainda não está ligado (o guarda usa heurística); tokens do painel são estimados por bytes; clone só de repositório público; a tela de criação de projeto tem o campo `git_url`, mas ele só foi renderizado, não usado de verdade. Capturas headless das telas novas em `orion-app/src/snap.rs` (cenas `80` a `85`: respondendo com ferramentas, anexos com miniatura, conflito do vault, novo projeto e Configurações › Memória); o painel com os gráficos de tokens não tem cena porque exige o servidor. Os princípios novos (guarda de injeção, diário, relatório) precisam de aprovação sua para entrar em REGRAS.md.

**Windows (mesma branch, 27/10/2026), sem aceite físico:** estilo da janela e Mica pelo DWM (F01.25/R1.09/F01.05), Hello com a janela do Orion como dona (F02.08), bloqueio de tela lido pelo WTS com duas leituras (F02.09), `AllowSetForegroundWindow` na instância única (F01.06) e aviso amigável ao cancelar o UAC do instalador (Passo 1). Os arquivos novos de plataforma só foram checados de tipo para `x86_64-pc-windows-msvc`; nada rodou no Windows.

**Arrastar e soltar anexos (04/11/2026, issue #79):** soltar arquivo na janela dispara `Msg::AttachPath` e segue o mesmo caminho do botão Anexar (limites, tipo e assinatura dos bytes conferidos igual). `[~]`: compila (`cargo check -p orion-app`), sem teste novo (pausa de 21/10/2026) e sem aceite no Windows real. Auditoria da #79: streaming/parar, busca (Ctrl+K), roteamento por tarefa (`router.rs`), fallback entre endpoints (`gateway.rs`), painel de uso por dia, atualizador minisign e backup no Drive já existem no código; pendentes: editar resposta já enviada sem ramo, sync cifrado contínuo no Drive e atualização silenciosa sem tarefa agendada.

**Fechamento da #79 (04/11/2026), `[~]` (compila; sem teste novo pela pausa de 21/10/2026; sem aceite no Windows):** (1) *Editar resposta:* no chat real, o botão "Editar e reenviar" aparece na última mensagem do usuário; busca o id no histórico, carrega o texto no compositor e o envio chama `POST /historico/:id/editar` (nova versão, o núcleo guarda as duas). (2) *Sync no Drive:* além do envio diário da cópia cifrada, `POST /resources/backup/drive-pull` baixa a cópia mais recente para uma pasta; ela continua cifrada e não é aplicada sozinha (restaurar segue em `/resources/backup/restore`, em outra pasta). Sem botão na interface ainda. (3) *Atualização em segundo plano:* já coberta pelas tarefas diária/ao entrar do Windows, `auto_update` e `install_on_close` (`orion-updater`, `appmode.rs`). Limites: editar só vale para a última mensagem; o sync não é contínuo nem bidirecional, é pull manual.

**Sync Drive, voz e pull do vault (04/11/2026), `[~]` (compila; suíte de `orion-core` e `orion-vault` passou no Linux; sem teste novo; sem aceite no Windows):** (1) Configurações › Sistema › Armazenamento ganhou "Baixar backup do Drive" (`/resources/backup/drive-pull`). (2) #78: a resposta falada agora sai em trechos de frase (`voice::trechos_de_fala`): o primeiro toca enquanto o próximo é sintetizado; interromper por voz descarta o resto. Palavra de ativação, comandos de PC (`abrir_app`, `controlar_janela`, `controlar_midia`) e a voz masculina `pt-BR-AntonioNeural` já existiam; nada disso foi medido nem ouvido. (3) Pull do vault: falhas de `fetch`/`merge` agora dizem o motivo (divergência, login, repositório, rede, bloqueio) em vez de "Git recusou"; o Git passa a receber `ProgramData`, `USERNAME` e variáveis parecidas, que o Git Credential Manager pode precisar. Causa real do erro do Antônio ainda não confirmada: depende da mensagem que aparecer.

**#76 Confiabilidade de ferramentas (04/11/2026), `[~]` (suíte de `orion-core` passou no Linux; sem teste novo; sem aceite no Windows):** (1) *Erros com orientação:* erros de ferramenta que o Orion já conhece (tempo esgotado, desligada/pânico, bloqueio de política, não implementada, MCP caído, acesso negado) saem com `sugestao` em texto fixo (`agent::erro_com_orientacao`); o conteúdo externo nunca entra na sugestão. (2) *MCP com backoff:* a reconexão na chamada seguinte espera 30 s, 60 s, 2 min… até 15 min (`espera_de_reconexao`), zera ao voltar, e `/mcp/servidores` mostra `falhas_seguidas` e `proxima_tentativa_em_s`. Continua sem repetir a chamada que achou o servidor fora do ar (efeito colateral). Já existiam: aprovação por classe de risco (`orion-policy`), isolamento de falha por servidor (`start` pula o que falha), status por servidor em Configurações › Conectores e histórico de atividade. (3) *Cartões inline:* cada chamada de ferramenta aparece no chat como um cartão (estado, ferramenta, resumo), como no Claude Code; com mais de 6 chamadas, o resumo "Usou N ferramentas" recolhe a lista. Por pedido do Antônio (04/11/2026) não haverá aba "Atividade" nova e a reconexão MCP em segundo plano não é necessária (fica na próxima chamada, com backoff). Aprovação por risco segue como está em `orion-policy` (núcleo imutável): leitura livre dentro das pastas confiáveis, escrita permitida só nelas e sem conteúdo externo na sessão, execução e ação destrutiva sempre confirmam.

**#77 Obsidian e resumos (04/11/2026), `[~]` (suíte de `orion-core` e `orion-vault` passou no Linux; as funções novas do vault foram conferidas com um teste descartável, não commitado; sem aceite no Windows):** (1) *Resumo semanal:* `briefing::build_weekly_md` monta, sem modelo, atividade, concluídas, pendências (com atrasados), decisões/fatos novos, agenda dos próximos 7 dias e foco sugerido (em andamento, atrasados, mais antigos; até 3). Com o diário do vault ligado, o job de segunda-feira grava `AAAA-Wnn - Resumo semanal.md` em `Memória/Diário` (`save_weekly_report`, sem sobrescrever, sem commit); sob demanda: `GET /painel/resumo-semanal` e `POST /painel/resumo-semanal/exportar`. (2) *Não criar ilhas:* `VaultManager::suggest_links` sugere projeto, área ou hub de conceito pelo nome, texto e tags (`POST /vault/sugestoes-links`), e `orphans` lista notas sem link de entrada nem de saída (`GET /vault/ilhas`). Só leitura. Telas (04/11/2026): Configurações › Painel ganhou o botão "Resumo semanal" (minimizado; abre, busca o texto e oferece "Exportar para o vault"), e a Memória ganhou o chip "Sem ligação" (minimizado; abre a lista de notas-ilha e cada linha abre a nota no editor). Sugestão de links por rota ainda não tem tela. (3) Já existiam: frontmatter conforme o `claude.md` do vault validado em toda gravação (`validate.rs`), busca no vault (BM25 + LSA, ADR 0005), nota diária "Você fez" (opt-in), e proatividade só em escrita de baixo risco (Memória/Diário, sem commit nem push, nunca sobrescreve o que você editou). A agenda do Google entra no resumo semanal só quando o job a tem; a rota sob demanda não a inclui.

**Polimento do front (04/11/2026), `[~]` (`cargo test -p orion-app` verde; snaps conferidos no Linux com tiny-skia; sem aceite no Windows, escala 125–200% e DPI não medidos):** ícones distintos no menu de Configurações (`wrench`, `bars`, `monitor`, `download`); contraste do rótulo de origem da resposta (FG4 para FG3), dos filtros desligados da Memória (FG3 a 50% para FG3) e do quadradinho de execução pulada em Rotinas (FG4 para FG3); `Shift+↑` no compositor volta a selecionar texto (só a seta sem modificador repete a última mensagem). Pendente: foco visível por teclado em botões (o `iced` não expõe estado de foco no botão).

**Obsidian fora (04/11/2026, decisão do Antônio):** o Antônio deixa de usar o Obsidian; o vault (segundo cérebro, estrutura PARA, repositório Git) continua e o editor de notas é o nativo do Orion. O app não cita mais o Obsidian na interface (botão "Obsidian" do editor e da ficha de nota removidos; textos do onboarding, Memória, Configurações e mensagens do pull em "vault"), e a checagem da pasta do vault passou a olhar a estrutura PARA (`00 Inbox`, `claude.md` ou `01 Projetos`) em vez de `.obsidian`. Mantidos de propósito: a detecção opcional por `obsidian.json` (só como último recurso, sem efeito sem o Obsidian) e o descarte de `.obsidian` e `workspace*.json` em varredura e backup, porque a pasta ainda existe no vault. Documentação antiga (`ORION_LEGADO.md`, ADRs, melhorias) segue citando o Obsidian como histórico.

**#75 Memória/RAG (04/11/2026), `[~]` (compila; testes existentes de `orion-app` passaram no Linux; sem teste novo; sem aceite no Windows):** (1) *Editor de memória:* Configurações › Memória › "Sobre você" ganhou busca por texto, grupo ou origem e chips por grupo sobre a lista de fatos que já editava e esquecia (os índices de edição seguem os da lista inteira). (2) *"O que eu vi":* nova seção em Configurações › Memória que usa `/tela/busca` (30 dias, 10 resultados) e mostra quando, programa, janela e trecho; só tem resultado com a memória da tela ligada (opt-in). (3) *Busca híbrida:* a busca já era FTS5 + vetores por RRF com reranker opcional; medi a consulta de produção (`fts_query`, com prefixo e sem stopwords) contra o FTS5 simples do spike, no vault real (1.165 notas, 300 consultas resumo→nota): R@1 0,733 contra 0,733 e MRR 0,823 contra 0,819. Empate; não mudei o ranking sem evidência. (4) *Benchmark local × Gemini:* `orion-ai/examples/bench_gemini_embeddings.rs` repete a tarefa do spike F00.24 com o `GeminiEmbedder` e imprime FTS5, FTS5 de produção, Gemini e híbrido (R@1/5/10, MRR, latência). **Não rodei a parte do Gemini: falta a chave `ORION_EMBED_API_KEY`**; o texto das notas sai do computador nessa execução. Referência local (spike, e5-small int8): híbrido R@1 0,787 contra 0,723 do FTS5, 118 MB de modelo, 70 s para indexar 1.064 notas. A decisão ONNX local × API continua aberta até o Antônio rodar o benchmark com a chave. Comando: `ORION_EMBED_API_KEY=... cargo run --release -p orion-ai --example bench_gemini_embeddings -- <vault> 100`.

**Ajustes finais da rodada (04/11/2026, revisões do Codex no PR #81):** o resumo semanal do vault é um passo próprio (`semanal_para_vault`), não depende do `briefing_at`, só consome a semana com o diário ligado e usa só dados pessoais (`project_id IS NULL`); a edição de mensagem se recusa com aprovação aberta ou anexo pendente, fica presa à conversa de origem e, depois de um erro, o turno antigo volta provisoriamente e o histórico do núcleo decide o que fica na tela; interromper a fala descarta os trechos restantes mesmo no limite de ativações; o download do Drive usa arquivo temporário exclusivo; as notas-ilha contam links com pasta e links do frontmatter. A prévia do resumo semanal fica em português de propósito (é o documento do vault).

## Backend e reconciliação do board — 24/10/2026

Rodada `codex/orion-backend-notion`, iniciada sobre a main `efb2cbc` (PR #54 mergeado), publicada no [PR #55](https://github.com/antoniossalomao/Orion/pull/55), ainda aberto. O visual enviado diretamente à main pelo Antigravity em [`7ae8efd`](https://github.com/antoniossalomao/Orion/commit/7ae8efd43bafa691711447e504ed80e79a9105de) foi integrado à branch do PR sem conflitos em `f0082f1`. Isso não mergeou o backend na main. Foram tratados os componentes de backend de 20 cards: F02.04, F03.21, F04.07/F04.09/F04.19/F04.24, F05.03/F05.14/F05.18/F05.19/F05.20/F05.22, F08.05/F08.06/F08.07/F08.11/F08.12, F09.05 e F19.13/F19.14. Isso não equivale a 20 funcionalidades completas na interface. A matriz de implementação e pendências está na auditoria; cards com tela ou aceite pendente permanecem em revisão.

- SQLite v24 adiciona preferências/referências por projeto, avaliações locais, mensagens fixadas, prompts salvos e registro das conversas arquivadas pelo projeto. A migração preserva dados existentes.
- Comandos salvos expandem somente no escopo selecionado; referências e mensagens fixadas entram como `ExternalData`, com limites e taint, inclusive ao retomar uma aprovação. O padrão de endpoint do projeto e o limite de passos não mudam a política; visão e escolha explícita continuam prioritárias.
- Consolidação exclui mensagens substituídas, de origem externa e de sessões contaminadas, revalidando a fonte após a chamada. A API e a retomada negam argumentos truncados; o agente encerra essa tentativa sem gastar outras rodadas. MCP ganha janela de 60 leituras/min por cliente, além do teto global e do registro sem conteúdo.
- Arquivamento esconde as conversas e restaura somente as que ele próprio arquivou. Mudança de projeto recusa conversas com artefatos/ramos/propostas vinculados; nomes vazios são recusados também no domínio. Resumo diário local tem deduplicação; contagens de auditoria representam autorizações, não comprovantes de execução. VACUUM semanal espera repouso e não remove mensagens; reconstrução FTS é explícita.

**Verificação Linux desta rodada:** 550 testes existentes passaram após a implementação, sem testes novos no repositório. Verificação temporária da API: 61 checagens com banco descartável/modelo simulado, incluindo persistência, isolamento, rollback de referências inválidas, arquivamento/restauração, aprovação truncada e MCP. Verificação temporária do domínio confirmou deduplicação do resumo, manutenção semanal sem perda e rejeição de fonte contaminada durante a consolidação. Nenhuma API real ou paga foi usada; aceite Windows permanece pendente.

**Build autorizado pelo pedido novo:** gerar app e instalador com as duas frentes integradas, sem modelos locais. O workflow manual `windows-app-cpu.yml` recebeu a opção `instalador`; o pacote offline sem worker é aceito somente com modelos/voz desmarcados. Parâmetros: `perfil=release`, `cifra=true`, `llama=false`, `instalador=true`, sem pesos e sem publicar release/tag. Visual identificado e integrado; suíte conjunta em `f0082f1` aprovada: 550 testes existentes, 0 falhas, Rust 1.97.0/Linux. Build manual [40128437375](https://github.com/antoniossalomao/Orion/actions/runs/40128437375) concluído com sucesso (35 min 50 s), fonte `222531ae26c0fe7d79ca1d07313d26eaf9f52bf7`. [Artefato Orion-Windows-App](https://github.com/antoniossalomao/Orion/actions/runs/40128437375/artifacts/12575110465), ZIP de 80.061.946 bytes, release/SQLCipher: `orion.exe`, `Orion Setup.exe`, `cpu/orion.exe`, `LEIA-ME.txt` e `SHA256SUMS.txt`. Download e conferência local: ZIP SHA-256 `9771977e03faaab8620a649c8d518c22881efa61c09c060f7b3435c2bb5b1442`, quatro hashes do manifesto correspondem aos arquivos, executáveis PE válidos e as duas cópias do app são idênticas. Sem worker ou pesos de modelos locais. Isso comprova compilação/estrutura do pacote, sem substituir instalação e uso no Windows. A pausa de CI automático e testes novos continua vigente.

**Publicação da rodada:** implementação `59bd476` e documentação `cc5ceff` publicadas na branch remota `codex/orion-backend-notion`, após o pedido explícito de abrir PR. O bloqueio inicial do push foi superado por essa autorização; o [PR #55](https://github.com/antoniossalomao/Orion/pull/55) está aberto, sem merge. Os 20 cards receberam evidências (3 concluídos e 17 em revisão). No visual, os 11 cards FE-VIS estão em 9 concluídos e 2 em revisão (05 e 11), com Executor Antigravity preservado e links para o commit da main; o planejamento permanece em revisão. O [espelho no vault #104](https://github.com/antoniossalomao/vault/pull/104) também está aberto. O polimento não conclui as ligações nativas ainda ausentes dos contratos de backend.

## Rodada R1 — execução em 23/10/2026

Antônio autorizou implementar o [plano de correção R1](ORION.md#rodada-r1-estabilização-de-hardware-real-windows-1011), após consultar os 15 cards do Notion. Correções de provedores em uso imediato, janelas iniciais/login, logs, splash, desempenho e pendências de chat estão implementadas e em validação. Provedores automáticos ficam no SQLite sem segredos; chaves continuam no cofre. A troca do gateway espera o turno atual, preservando agente/política/orçamento. Opt-ins de captura e ferramentas não mudaram.

A UI pausa ticks sem foco/oculta, não redesenha pelo polling vazio da bandeja, reutiliza geometrias/Markdown/diagramas e calcula o layout do grafo fora da thread da interface. Anexos de documentos só são confirmados após a extração, como conteúdo externo no escopo da conversa; artefatos usam as versões do banco. Nova conversa continua sem sessão até enviar.

**Localização (R1.13):** Antônio escolheu incluir a interface inteira agora. Catálogos Fluent pt-BR/en cobrem os rótulos, menus, formulários, estados e bandeja, com escolha persistida no perfil autenticado. Conteúdo de conversas, nomes de arquivos e projetos não é traduzido. 855 traduções, incluindo 69 mensagens com interpolação Unicode, foram validadas por um executável temporário fora do repositório.

**Reteste Gemini no Windows (23/10, ~20h BRT):** o pacote `30359bd` compilou com sucesso, mas o Antônio recebeu HTTP 404 com o provedor configurado. O padrão automático era `gemini-2.5-flash`; a documentação atual do Google restringe a série 2.5 a usuários anteriores e recomenda 3.8 Flash / 3.5 Flash-Lite para projetos novos ([modelos](https://ai.google.dev/gemini-api/docs/models), [preços/cota gratuita](https://ai.google.dev/gemini-api/docs/pricing)). O padrão foi atualizado para `gemini-3.8-flash`; somente a antiga configuração automática exata é migrada, preservando `ORION_PROVEDORES` explícito e personalizações. Assinaturas opacas de chamadas de ferramenta Gemini são preservadas entre rodadas e não seguem para outro provedor. Chat passa a informar o código HTTP; Configurações mostra modelo e último erro, sem tratar uma chamada falha como “ativo”. **A nova primeira resposta real ainda precisa de reteste; o 404 anterior não foi declarado resolvido apenas pela mudança do código.**

**Segundo reteste Gemini (23/10, 21h36 BRT):** o pacote `6628248` retornou `ReadTimeout` ao enviar “Oi”; a resposta real continua pendente. O gateway passou a separar espera por cabeçalhos (`HeadersTimeout`), primeira saída (`FirstTokenTimeout`) e inatividade após saída (`StreamIdleTimeout`), com tempo decorrido e bytes recebidos em log, sem conteúdo ou segredos. Streams ativos deixam de ter o prazo total de 60 s; a conexão tem limite de 15 s e a espera inicial/inatividade mantém o limite da camada. Gemini no chat rápido usa `reasoning_effort: low`, documentado pelo Google; a camada pesada preserva o padrão. Validação: os 550 testes existentes passaram; verificação manual externa confirmou stream ativo além do prazo inicial, timeout dos cabeçalhos, primeira saída (inclusive com heartbeats) e inatividade. Essa correção não comprova disponibilidade da API na máquina do Antônio.


**Diagnóstico direto fora do Orion (24/10/2026):** Antônio executou o script manual com apenas “Oi”, sem histórico, persona ou ferramentas, no modelo padrão `gemini-3.8-flash`. A API nativa retornou HTTP 503 em 4.617 ms (cabeçalhos em 4.599 ms); os endpoints compatíveis sem/com streaming não retornaram cabeçalhos e atingiram 45.088 / 45.013 ms, sem texto. A falha existe independentemente da GUI/contexto do Orion. O [Google documenta 503](https://ai.google.dev/gemini-api/docs/api-errors) como indisponibilidade/sobrecarga temporária; esses dados não comprovam pane global, validade da chave ou ausência de outros defeitos no gateway. Comparação solicitada: mesma chave/máquina/script com `-Model gemini-3.5-flash-lite`, também listado na cota gratuita. A disponibilidade real e a escolha de eventual alternativa continuam em investigação.

**Comparação Gemini 3.5 Flash-Lite no PC do Antônio (24/10/2026):** as três chamadas diretas com a mesma chave/máquina retornaram HTTP 200 e 40 caracteres: nativa em 1.661 ms; compatível sem streaming em 779 ms; compatível com streaming em 822 ms, primeiro texto em 781 ms. Isso valida uma alternativa real, embora não prove falha permanente/exclusiva do 3.8. O padrão automático passa a `gemini-3.5-flash-lite`, também na cota gratuita. Na abertura, migram somente as configurações antigas exatas de `gemini-2.5-flash` e `gemini-3.8-flash`; `ORION_PROVEDORES` explícito, URLs/camadas/limites personalizados e chaves permanecem preservados. A primeira resposta pelo aplicativo ainda depende de reteste após o novo build.

**Revisão crítica visual e grafo orgânico da Memória (`FE-VIS 01..11`, 24/10/2026):** executada a revisão completa de `orion-app` frente à especificação, ao protótipo, ao R1 e aos 11 cards `FE-VIS` (`ORI-533..544`). O grafo da Memória (`graph.rs`, `views/memory.rs`) ganhou `layout_forca` orgânico multiescala (semeadura topológica por hubs, repulsão grade 5×5 + centro de massa das células distantes, mola com viés de grau estilo d3-force/Obsidian e amortecimento de índices de grau >110, gravidade progressiva, `equalize_roundness` nos 4 quadrantes e 12 passadas de `resolve_collisions`), `canvas::Cache` ativo, arestas graduadas pela raiz do grau na seleção (`(1.05 / deg_f).clamp(0.15, 0.46)`), rótulos em pílulas translúcidas escuras (`#0C0E13`) sem colisão, filtro real de **Grafo local** em 1 e 2 saltos (`Msg::MemLocal` + chip na barra), `fit(w, h)` descontando o painel lateral (`332 px`) e botões `+ / - / fit` deslocados para `right: 344 px` quando o detalhe está aberto. Na casca e nas páginas: divisória na gaveta (`60-gaveta`), controles de janela e busca visíveis na topbar estreita (`<= 760 px`), selo `✓ Salvo no vault` visível no rodapé das mensagens salvas, aba `Terminal` preenchendo a altura inteira (`Length::Fill`), badges dos cards de `Projetos` em `Row::wrap()` com `Wrapping::None` nas pílulas (`ui::badge`, `ui::badge_ic`) eliminando o corte de `C:\Projetos\Orion`, e pausa de `Msg::Tick` também quando `self.fundo` está ativo. Segundo o registro do Antigravity, validado em 48 capturas antes/depois (`orion-snap` `tiny-skia`) e nos 33 testes de `orion-app`. As capturas não foram incluídas no commit `7ae8efd`; essa evidência não foi reproduzida nesta conciliação. Cache de geometria e parte das telas já existiam; a [auditoria consolidada](ORION.md#melhorias-pre-v1) distingue as alterações novas.

**Rodada F01 (`orion-app`, 26/10/2026, [PR #56](https://github.com/antoniossalomao/Orion/pull/56)):** decisão do Antônio de cortar a tela Resultados (núcleo e `/resultados` ficam), tirar Fontes de Mais (só Configurações > Fontes) e manter Conhecimento. Entregas sem aceite Windows: paleta Ctrl+K com prefixo `>` (F01.21); atalhos Ctrl+K, Ctrl+Shift+O, Ctrl+B e Ctrl+, editáveis em Configurações > Atalhos com conflito, restauração e `atalhos.txt` (F01.22); `/config <seção>` (F01.23); Ctrl + e Ctrl − com escala e densidade guardadas em `interface.txt` (F01.07); projetos recentes na tela inicial (F01.24). Só o app real grava esses arquivos. Validação: `cargo check` sem avisos, suíte do `orion-app` aprovada e testes temporários (não commitados) da lógica de atalhos e da gravação; sem teste novo no repositório, conforme a pausa de 21/10. Cinco rodadas de revisão do Codex e uma revisão manual corrigiram casos de borda dos atalhos (tecla sem Ctrl/Alt, Enter/setas/edição de texto/escala reservados, recarga, tradução Fluent). Cards F01.07, 08, 21, 22, 23 e 24 em revisão; faltam F01.05, 06, 25, 27, 29 e 31 e tudo o que exige Windows (bandeja, instância única, Mica, autostart, faixa branca).

**Rodapé da barra lateral (24/10/2026):** após o print do Antônio, o conteúdo do botão do perfil passou a ser centralizado verticalmente na área clicável; nome e computador ficam em duas linhas compactas. Avatar de 32 px com iniciais do perfil, nome abreviado quando necessário com nome completo na dica, seta conforme estado do menu e botão de configurações de 40 px. O menu da conta usa a mesma identificação do computador, sem afirmar sincronia de notebook não verificada. Os 550 testes existentes passaram; prévia local Linux/Xvfb/tiny-skia inspecionada em pt-BR a 100%, en a 130% e gaveta em janela de 900×700. Aceite final no Windows pendente.

**Histórico de pacotes (24/10/2026):** a pausa pedida para o ajuste isolado do rodapé foi substituída pelo pedido posterior de build combinado de app + instalador sem modelos, descrito acima. O build anterior do Gemini 3.5 (`5e90844`, execução [40058772619](https://github.com/antoniossalomao/Orion/actions/runs/40058772619)) concluiu com sucesso e é anterior aos ajustes visuais e ao backend desta rodada. Não comprova o pacote combinado. A UI usa wgpu com GPU real e tiny-skia quando só existe adaptador de CPU; isso independe do backend Vulkan de IA local.

**Ainda pendente:** aceite Windows (R1.12), origem da faixa branca (R1.09) e aceite do polimento visual (R1.08). Ausência de vazamentos gráficos e metas de CPU/GPU/latência não foram comprovadas só por compilar. O pacote combinado com Setup/SQLCipher foi gerado para o próximo reteste; Vulkan de IA local fica fora desse pacote. CI automático/testes novos continuam pausados. A faixa branca ainda precisa de reprodução no pacote novo; não há correção de causa comprovada.

**Validação Linux (23/10/2026, Rust 1.97.0):** suíte existente exigida pelo AGENTS.md: **550 testes, 0 falhas**. Os crates alterados de UI/servidor passaram novamente (47 testes); após o ajuste da espera pela extração de anexos, os 33 testes existentes da UI passaram novamente. Os 4 testes nativos `appmode::tests` também passaram com `scripts/mock_llm.py` em loopback, exercitando chat, aprovação de escrita e proteção do vault. Nenhum teste novo foi criado. `orion-platform` passou em `cargo check --locked -p orion-platform --target x86_64-pc-windows-msvc`; isso não é execução Windows. `git diff --check` passou.

**Medição Linux/Xvfb (1440×900, tiny-skia, app de demonstração):** amostras de 10 s por tela, CPU como percentual de **um núcleo**: login 0,1%; chat 0,0%; Memória/grafo 0,1%; minimizado 0,3%. O grafo mostrou 802 de 895 notas e 3.394 links. Capturas pt-BR/en foram inspecionadas; conteúdo das conversas e nomes do grafo permaneceram originais. São medidas de repouso nesta máquina, não prova de latência de clique, uso de GPU ou aceite do notebook Windows.

**Ambiente:** a primeira suíte encontrou falta de ALSA/udev de desenvolvimento e restrição de sockets. Pacotes de validação foram extraídos fora do repositório; a suíte foi executada com acesso aos sockets locais e passou. Sem mudanças no sistema, em segredos ou nos gatilhos de CI. A compilação e medição locais não usam API paga nem chave real.

## Estado vigente (20/10/2026)

> **PR da migração:** o PR #30 (branch `claude/wizardly-bell-ynlfwv`) foi mergeado na `main` em 22/10/2026. As correções de documentação posteriores seguem no PR #38. O PR #37 foi fechado por engano de nome de branch. Os 4 achados do Codex no código do #30 (login sem perfil, navegador por sessão, SSE UTF-8, validação de senha) foram corrigidos no PR #48; o Dependabot passou a rodar mensal, agrupado e sem versões maiores.

**A v1 (M1, F01–F10) ainda não está pronta.** Há código funcional, implementação parcial e aceite Windows pendente. Projetos, onboarding, integração segura do vault e backup/restauração continuam entre os bloqueios. F11–F27 são posteriores; F27 não amplia o escopo da v1.

**Decisões vigentes:** BM25 + LSA para o vault (embeddings locais só se necessário); sync por log de eventos próprio; stable no começo; F25.06 antes de F20 após a v1; palavra "Orion" desligada na v1. D03 libera implementar leitura de uso pelas CLIs, mas F13.01/F13.02 continuam não implementados; a verificação dos termos (F00.29/F03.26) foi feita em 21/10/2026 e está em `docs/ORION.md#termos-dos-provedores`. Decididos em 21/10/2026: D06 (token do GitHub com acesso total; Drive só `drive.file`), D09 (manter os 8 modelos locais), tela Vida cortada e Alexa (D10) adiada para depois da v1; em 26/10/2026 a tela **Resultados** foi cortada (item de Mais, paleta, captura e dados de exemplo removidos do `orion-app`; núcleo, `/resultados` e artefatos versionados ficam) e **Fontes** deixou de ser tela, ficando só em Configurações > Fontes; Conhecimento permanece em Mais; testes novos e CI pausados. Em 17/12/2026 o Antônio escolheu a memória da tela a cada 5 s (F20.02; mínimo 5 s, quadro pulado sem tecla nem mouse).

**Verificação:** o workflow `rust-windows.yml` foi **desativado nos PRs em 21/10/2026 e removido em 03/11/2026 (junto com `release.yml`, recriado em 06/11/2026 só para publicar o release assinado por tag `v*`; os builds manuais são `windows-app-cpu.yml` e `windows-app-completo.yml`)** (rodava ~30 min e falhava). **Reativado em 26/11/2026 (#109):** `rust-windows.yml` volta a rodar nos PRs (testes Windows, `cargo deny`, `cargo audit`). Antes disso, o CI configurava testes Rust/SQLCipher, builds CPU/Vulkan e smoke GGUF CPU; não tem fmt/clippy. Execuções antigas citadas abaixo não comprovam o commit atual. As mudanças de alinhamento de 20/10 foram compiladas, sem testes dessa rodada nem aceite físico no Windows.

### Fluxos reais da v1 — rodada Codex (21/10/2026)

Branch `codex/v1-fluxos-reais`, código validado em `ce2c1c7` (implementação `a96baca`/`6444e92`), baseada em `9fde189` do PR #30. Código no [PR #34](https://github.com/antoniossalomao/Orion/pull/34); espelho no [vault #89](https://github.com/antoniossalomao/vault/pull/89). Entrega parcial; não conclui F05/F06/F08 nem o aceite da v1.

- [x] **Implementação — F08.01/F08.02:** formulário de criação básica de projeto (nome, instruções e pasta local existente opcional), ligado ao `POST /projects` autenticado. Memória pessoal não compartilhada. Valida limites, bloqueia envio duplicado, mantém os campos em caso de erro e só informa sucesso após resposta do núcleo. Não cria nota/repositório nem clona GitHub.
- [x] **Implementação — F05.18:** renomear conversa pelo menu, com título de 1–120 caracteres, foco no campo, Enter para salvar, erro visível e persistência por `PATCH /sessoes/:id`. Resposta vinculada ao ID da conversa; título não muda otimisticamente.
- [x] **Implementação — F05.11/F05.14:** copiar texto das mensagens do usuário e do Orion pela área de transferência do iced; o clique leva o texto original da mensagem (Markdown na resposta), sem depender do índice da conversa durante o polling.
- [x] **Correção de recibos falsos:** no modo real, anexos de exemplo, editor de nota e desfazer do protótipo não simulam execução. `/nota`, `/resumo` e `/imagem` avisam indisponibilidade sem declarar gravação. Editar/reenviar, fixar contexto, regenerar e ouvir ficam desabilitados até a ligação real. O demo preserva essas simulações. Isso não é um inventário completo de todos os controles da UI.
- [x] **Compilação desta rodada:** `cargo +1.97.0 check --locked -p orion-app` passou no Linux, inclusive após a proteção contra respostas antigas (`6444e92`).
- [x] **Testes desta rodada (21/10/2026, código `ce2c1c7`):** suíte existente exigida pelo AGENTS.md passou no Linux com **550 testes, 0 falhas**. O teste de renderização existente foi compatibilizado com a remoção da tela Vida (`View::Vida` → `View::Projetos`); nenhum teste novo ou gatilho de CI criado. Inicialmente faltava o pacote de desenvolvimento ALSA; extraído em `/tmp/orion-native`, com `PKG_CONFIG_PATH` só para o comando, sem mudar o sistema/repositório. Casos condicionais de HTTP/rede/contas/hardware não foram exercitados com serviços reais. `rustfmt --check` encontra diferenças também no código anterior; não houve reformatação ampla. `git diff --check` passou.
**Comando da suíte existente** (em `Orion_Rust/`, Rust 1.97.0; no ambiente desta rodada, com `PKG_CONFIG_PATH=/tmp/orion-native/usr/lib/x86_64-linux-gnu/pkgconfig`):

```sh
cargo +1.97.0 test --locked -p orion-policy -p orion-store -p orion-ai -p orion-core -p orion-server -p orion-platform -p orion-voice -p orion-local -p orion-llama -p orion-setup -p orion-mcp -p orion-vault -p orion-updater -p orion-app -p orion-testkit
```

**Aceite manual pendente (app real, sobretudo Windows):**
- [ ] Criar projeto sem pasta e com pasta absoluta existente; reabrir o app e confirmar nome/instruções/pasta no núcleo.
- [ ] Nome vazio, nome acima de 120 caracteres e pasta inválida: manter campos, mostrar erro e não anunciar criação.
- [ ] Renomear duas conversas, inclusive com Unicode; reabrir e confirmar os títulos. Enter salva; erro da API mantém a edição.
- [ ] Falha de autenticação e resposta atrasada após sair/entrar: não anunciar sucesso nem aplicar resultado a formulário novo.
- [ ] Copiar mensagem do usuário e resposta com Markdown/código para outro app; conferir conteúdo e Unicode.
- [ ] Anexar, abrir/salvar nota, desfazer e comandos ainda desconectados: não alterar dados nem exibir recibo fictício no modo real.
- [ ] **Próximo trabalho:** nota do projeto no vault e vínculo GitHub; anexos de imagem/áudio e OCR (txt/md/pdf já ligados na R1); editor com leitura/gravação segura e conflitos; resumo/gravação por turno. Permanecem pendentes os demais requisitos de F01–F10.

**Distribuição:** a chave pública `Orion_Rust/crates/orion-setup/release/minisign.pub` já está preenchida no commit base. Não se verificou posse da chave privada nem configuração dos segredos; não gerar outra chave por rotina. A consulta a GitHub Releases nesta análise retornou lista vazia. Primeiro feed assinado e instalação real continuam pendentes.

**Leitura dos documentos:** as tabelas antigas de auditoria abaixo preservam diagnósticos de datas anteriores; onboarding, Hello e proteção do vault têm atualizações posteriores nas seções datadas. O ADR 0007 mantém testes novos pausados; desde 11/12/2026 o único CI de PR é o `cargo check` no Windows (`pr-check.yml`).

### Onboarding nativo (20/10/2026)

Implementado o primeiro uso em **seis etapas e uma tela final, com céu** (Conta, Segurança, Notas e projetos, Chaves de IA, Telegram e backup, Importar, Pronto), usando Geist/Newsreader, tokens Grafite e componentes do app. Em instalação nova, o núcleo e os trabalhos de fundo só abrem depois da conclusão. Instalações existentes não são sobrescritas.

- Conta e senha Argon2id, nome/idioma como preferências delimitadas no contexto (persona protegida não alterada), SQLCipher marcado por padrão e recuperação salva em arquivo novo escolhido. Build sem SQLCipher exige desmarcar a cifra explicitamente.
- Vault detectado, pasta de projetos, chaves de API e GitHub no Credential Manager, links oficiais e testes de conexão sem geração; Telegram/2FA e Windows Hello opt-in. A entrada nativa pede senha; com 2FA aguarda código antes de abrir o núcleo. Hello verifica o usuário do Windows e libera a credencial no cofre.
- Backup autenticado de banco/perfil, sem auth.db/tokens, mesmo com banco em claro; retenção local/Drive de 7 cópias. Drive usa OAuth de aplicativo desktop, PKCE, navegador externo e callback temporário em loopback; requer client ID/segredo do Google Cloud. Só acesso `drive.file`, tokens no cofre.
- Importação com prévia e hash: exports JSON/JSONL de Claude/Codex/ChatGPT em resumo local com trechos limitados no vault; configs MCP JSON/TOML desligadas, sem copiar env/headers; plugins ZIP e pastas de skills inativos. Configs/pastas encontradas no PC são sugestões; só são lidas após seleção explícita. Históricos exigem uma nota de projeto existente para não criar ilhas.
- Comandos: `conta-recuperar` (código e nova senha por prompt), `backup-exportar <pasta>`, `backup-importar <arquivo> <pasta-nova> [--recuperacao]`. Restauração confere a cifra e cria credenciais novas, sem substituir uma instalação; integrações/Hello precisam ser reconectados.
- Preferências sem segredo em `onboarding.json`; gravação preparada em pasta temporária, diário de promoção e marcador final. Falhas não são apresentadas como sucesso.

**Limites:** remotos e credenciais de push do vault continuam usando a configuração Git existente; resumos importados são determinísticos, não resumos por LLM; ativação posterior de MCP/skills exige revisão. Hello/seletores e contas reais de Google/Telegram exigem aceite no Windows. Esta entrega não conclui todas as fases F02/F06/F08/F10. **Validação local (Linux):** suíte exigida pelo AGENTS.md com 536 testes passando; core/servidor com SQLCipher, 249 testes passando. Checagem do módulo real de Hello para `x86_64-pc-windows-gnu` passou; isso comprova compilação, não uso do hardware. Quatro capturas headless geradas pelo app (conta, APIs, backup e importações). Os testes antigos da UI foram ajustados à assinatura atual do login e à confirmação por senha do modo autônomo, mantendo as verificações de bloqueio e pânico.

### Onboarding em tela cheia e céu compartilhado (21/10/2026)

- **Visual:** o onboarding ocupa a janela inteira como o instalador (céu à esquerda, painel de 760 px à direita), sem moldura. Fontes e campos maiores (título 32, campo 16) e grade de chaves de IA com linhas de 15 px e 16 px de espaço. A etapa Conta ganhou "Iniciar com o Windows" (lê a chave de início do Windows; só altera ao concluir se o usuário mudar a opção). Parte do registro do Windows não rodou no Linux.
- **Céu:** o renderizador do instalador saiu de `orion-setup` para o crate **`orion-sky`** (reexportado por `orion-setup` como `sky`, sem cópia). No onboarding **uma estrela acende por tela** (7 telas, 7 estrelas: Betelgeuse, Bellatrix, Alnitak, Alnilam, Mintaka, Saiph, Rigel), sem atraso entre elas, com bloom, difração, linhas que crescem quando as duas pontas acendem, nebulosa M42, Via Láctea e estrela cadente. Constelação comprimida a 62% em direção ao centro; quadro a ~60% da resolução, na proporção do painel, ~30 fps. O instalador passou a renderizar no mesmo quadro ampliado (60% de 468×564); sua constelação e as 5 etapas (Cinturão em grupo) não mudaram.
- **Limite do iced:** `ContentFit::Cover` e `clip` não cortam imagem maior que o painel; por isso o quadro é gerado já na proporção do painel e exibido com `Fill`.
- **Validação:** testes de `orion-app`, `orion-sky` e `orion-setup` (31) passaram no Linux; capturas das 7 telas conferidas. **Não validado:** desempenho/CPU do céu num PC real, janela real do instalador, "reduzir movimento" do Windows (ainda não respeitado no onboarding).

### Proteção da gravação no vault (20/10/2026)

- `save_conversation` publica arquivos novos atomicamente, sem substituir destinos. Conteúdo idêntico é idempotente. Se a nota existente for diferente, preserva a original e cria uma proposta `- conflito Orion <hash>.md`; a resposta inclui os dois caminhos e aviso, sem commit/push do conflito. Também preserva gravações concorrentes.
- Antes de gravar, valida data/hora, campos e frontmatter de conversa, tags, Projeto/Área existente e wikilinks de notas (destinos ausentes ou ambíguos bloqueiam). Scanner ampliado para padrões de credenciais, inclusive tokens GitHub refinados, Groq, NVIDIA e OAuth. Isso não é prova de detecção de todo segredo possível nem de conformidade com regras particulares de qualquer vault.
- Git monta a árvore com `HEAD` mais o blob exato validado, usando índices temporários e lock do índice real. Não leva outros staged, não substitui uma versão staged da própria nota, não usa filtros/hooks/fsmonitor e não passa resumo/conteúdo na linha de comando. O ambiente do subprocesso é restrito; erros não devolvem stderr potencialmente sensível.
- Commit só na `main`, sem trocar branch e sem operar durante merge/rebase. Push usa o hash exato do commit e exige que seu pai já esteja na `main` remota: commits locais pendentes do usuário não são publicados junto. Pull exige árvore limpa, recusa filtros Git configurados e só faz fast-forward, sem stash/rebase automático. Falhas de commit/push deixam a nota local e aviso explícito.
- Rotas autenticadas do vault agora respeitam `settings.vault_dir` (incluindo onboarding); caminhos de notas/indexação recusam symlinks e junctions existentes.

**Limites:** a política é conservadora: toda diferença numa nota existente vira proposta, sem mesclar automaticamente. A comparação/escolha das versões no chat ainda não foi implementada; F06.14 permanece parcial. Retentativa de publicação depois de falha de rede exige sincronização explícita. Aceite no Obsidian/Windows real permanece pendente.

**Validação local (Linux):** suíte exigida pelo AGENTS.md com **550 testes passando**, sem falhas. Inclui 14 testes novos em repositórios temporários (preservação/concorrência, staged, branch, locks, filtros/hooks/fsmonitor, segredos, validação e remoto local) e um teste de ponta a ponta pela ligação nativa (login, vault configurado, conflito e bloqueio de segredo). Esse resultado não comprova Obsidian/Windows real.

### Histórico de implementação (17–20/10/2026)

Os registros datados abaixo preservam a evolução. Para o estado atual, valem o resumo acima, o plano e os blocos consolidados de 20/10 em Referências.

- **Referência Python:** `orion/`, seus testes (exceto a fixture MCP), `pyproject.toml`, `uv.lock` e o sidecar foram removidos em 20/10/2026 e permanecem no Git. Restam scripts de treino/smoke e a fixture MCP. O front HTML antigo (`Orion_Core/Front_end_Orion/`), a rota `/ui`, a opção `ORION_SERVE_UI` e o `scripts/wake_eval.py` foram removidos em 21/10/2026 (histórico no Git); `orion legenda` sem segundos não abre mais janela no navegador (a legenda fica no app). Isso não remove instalações nem dados no PC; a exportação real do SurrealDB e sua verificação continuam pendentes.
- **Rust (`Orion_Rust/`):** workspace Cargo na branch da PR #30 com 16 crates (`orion-policy`, `orion-store`, `orion-ai`, `orion-mcp`, `orion-core`, `orion-server`, `orion-app`, `orion-setup`, `orion-updater`, `orion-platform`, `orion-voice`, `orion-vault`, `orion-local`, `orion-llama`, `orion-sky` — céu compartilhado, `orion-testkit` — este último só para testes). Produto: **um executável** (`orion.exe`: app iced + núcleo no mesmo processo, sem porta), `orion-llama.exe` separado (modelos locais) e `Orion Setup.exe` (iced, céu e áudio), que baixa o pacote do GitHub Releases. A conclusão de uma fase exige o aceite completo, além da existência do crate.
- **M2/M3/M4 no PR #30 (17/10/2026):** controle Windows com `orion desktop` (iced), `orion-platform` (tray-icon e hotkeys), mini barra `Ctrl+Alt+Espaço`, pânico `Ctrl+Alt+P`, rotinas concedidas e início automático opt-in. Painel/API de orçamento com estimativa persistida em chamadas, reset semanal, calibragem, projeção, tetos de 95% semanal / 20% por tarefa e janela opcional de 5 h. Telegram recebe cartões do PC com vínculo ao cartão/sessão original, código 2FA de uso único (5 min, 5 tentativas) antes de criar sessão e resposta em áudio só para pedidos por voz. `orion-voice` captura com cpal, reamostra para mono 16 kHz, usa VAD por energia, palmas calibradas (150–700 ms), openWakeWord local com modelo Orion configurado e Whisper local (CPU ou build Vulkan); Groq só com opt-in. TTS existente: edge-tts masculino pt-BR.
- **Validação anterior, histórica (M2/M3/M4; testes Python e de front não rodam no CI atual, que é só Rust/Windows):** Python com 1.637 testes passando e 3 ignorados; Ruff, formatação, Pyright (ambiente virtual explícito) e 16 testes de front verdes. Checagem estática cruzada para Windows, CPU e Vulkan, inclui servidor/controle e testes de `orion-core`, `orion-ai`, `orion-voice` e `orion-platform`; a execução nativa fica no workflow Windows.
- **Áudio e modelos embarcados (17/10/2026):** `orion-local` fornece catálogo de oito artefatos com revisão/tamanho/SHA-256 fixados, download cancelável com retomada e validação de bundles de wake word. `orion-llama.exe` embarca llama-cpp-2 e só carrega depois de entrar num Job Object com limite real de 30% da RAM; uma inferência por vez, contexto de 2.048 tokens, encerramento por conclusão, cancelamento ou 180 s. O processo também separa o GGML do llama.cpp do GGML do Whisper. Gateway, resumos e classificação financeira local compartilham essa reserva sem ferramentas. O Ollama legado continua opcional quando não se configura GGUF embarcado.
- **Instalação do modo local:** o instalador obtém CPU/Vulkan pelo GitHub Releases, com feed minisign e SHA-256, ou usa pastas offline. Seleções de modelos, voz, autostart e Vulkan começam desmarcadas. Registro, atalho, identidade MSIX e desinstalador existem no código; não são mais placeholders JSON. Faltam chave/segredos, primeiro release e aceite no Windows real.
- **AEC3 e interrupção:** playback nativo cpal entrega a referência do TTS ao AEC3 em quadros de 10 ms; fala residual sustentada por 192 ms interrompe a reprodução e inicia outro turno comum, sem aprovar nada. Só com escuta ativada e `ORION_VOICE_BARGE_IN=true`; pânico/pausa descartam a gravação. `ORION_VOICE_AEC_DELAY_MS` calibra o atraso (40 ms padrão). Whisper carrega por transcrição e libera os pesos antes do LLM. O workflow compila o pacote com Whisper e llama.cpp Vulkan e testa inferência CPU com GGUF real; prova física de eco, barge-in e aceleração na GPU permanece necessária.
- **Validação áudio/F03/F15 (histórica quanto a Python/front):** 1.639 testes Python passaram, 3 ignorados; 149 testes do front, Ruff, formatação e Pyright passaram. Checagem de tipos cruzada Windows/Vulkan inclui todos os crates de domínio, voz, instalador e worker; bibliotecas C++ são compiladas de verdade no CI Windows. O ONNX foi retreinado a partir do corpus compactado e reproduziu o mesmo SHA-256. Execução nativa do worker com GGUF real e build do pacote Vulkan estão no workflow Windows; não substituem a prova no notebook.
- **Modelo Orion treinado, ainda candidato:** `Orion_Rust/models/orion-wake-candidate/` inclui ONNX de 210 KB, corpus sintético reproduzível e métricas. Treinado com duas vozes pt-BR e testado com voz pt-PT separada: 3/3 positivos, mas 1 falso em 34,36 s negativos (~104,77/h nesta amostra curta). **Não é modelo final e não deve ligar escuta contínua.** Instalador/runtime exigem status validated, hash correto, recall >=95%, <=0,5 falso/h, >=50 clipes positivos e >=1 h negativos reais separados por locutor. `scripts/treinar_orion_wake.py` sintetiza, treina e avalia (o `wake_eval.py` foi removido em 21/10/2026); `orion wake-test` permite testar explicitamente o candidato no microfone, sem agente/rede/gravação. Antônio informou que não tem gravações; a validação real segue pendente.
- **Limites atuais:** `orion-app` existe e está ligado ao núcleo; não conclui todas as funcionalidades de F01–F10 nem F11–F15. Bandeja, atalhos, autostart, senha e hardware precisam de aceite real. Hello, PIN crítico, Silero, leitura de uso e Wake-on-LAN seguem pendentes. Nuvem existe parcialmente, sem validação com contas reais.

- **App principal em iced (19/10/2026, PR #30): `crates/orion-app`.** Reproduz o protótipo `orion-ui-mockup.html` (ORION - UI (ESPECIFICAÇÃO)): entrada, barra lateral, barra superior, Início, chat com aprovação e painel da direita (4 abas), 10 telas de página, Memória (grafo 2D do snapshot do vault, filtros, busca, detalhes, linha do tempo), Configurações (14 seções), editor de nota, paleta Ctrl K, captura rápida, "Isso?", mini barra de voz, legenda, popovers e toasts. Geist, Geist Mono e Newsreader embutidas. `orion-snap` renderiza 46 cenas sem janela; `tools/` tira as mesmas fotos do HTML e junta lado a lado. 23 testes do estado; entra no CI do Windows. **Estado: parcial.** Hover com cor, dicas (tooltips), animações do protótipo (entrada de página, popover, modais, gaveta, seta de "Mais", switch, toast) e bordas tracejadas já entram. Em 20/10, a ligação ao núcleo, bandeja e atalhos já existem; dados de exemplo ficam no modo demo. Faltam grafo 3D, login final com avatar/2FA/Hello, motor compartilhado do céu e aceite no Windows real.
- **Continuação do PR #30 (19/10/2026): bloqueios 1, 4 e 7 da auditoria.**
  - **Build Vulkan (concluído):** os commits `1bfdf74`, `f835816` e `d78efeb` (Chocolatey com nova tentativa, `vulkan-shaders-gen` isolado e gerador Ninja) corrigiram o MSB8066. O [run 39097948560](https://github.com/antoniossalomao/Orion/actions/runs/39097948560) em `d78efeb` terminou com sucesso, com build Vulkan, montagem do pacote e upload do artefato `Orion-native-Windows-Vulkan`. Falta só a prova física de GPU.
  - **Login com Argon2id (concluído no código):** senha nova e de fábrica vão em Argon2id (19 MiB, 2 passes, PHC); hash PBKDF2 antigo ainda confere e é regravado em Argon2id no primeiro login correto; a cópia da senha em claro é zeroizada. `derive_db_key` deriva a chave de 256 bits do banco (Argon2id + sal próprio). 20 testes em `orion-core/tests/auth.rs`. Depois do primeiro login o Python de referência deixa de ler o `auth.db`.
  - **Banco cifrado (SQLCipher) — implementado, desligado até você rodar `orion db-cifrar`:**
    - Chave mestra aleatória de 256 bits em `orion.key`, embrulhada duas vezes (ChaCha20-Poly1305): pela senha (Argon2id) e pelo código de recuperação de 32 letras, mostrado uma vez. Trocar a senha só reembrulha a chave, sem recifrar o banco.
    - Comandos: `db-cifrar` (migra com cópia conferida; o original em claro vira `orion.db.plain.bak` até `db-apagar-claro`), `db-senha`, `db-recuperar`, `db-nova-recuperacao` e `logs`.
    - Na subida o `orion` pede a senha (prompt ou `ORION_DB_PASSWORD`). Todos os 17 pontos de abertura do banco no servidor passaram por `dbopen`; backups saem cifrados com a mesma chave.
    - Logs cifrados por dia (`logs/orion-AAAA-MM-DD.log.enc`) com retenção (`ORION_LOG_RETENTION_DAYS`, 30 por padrão); log e audit com máscara de PII (e-mail, CPF/CNPJ com dígito verificador, telefone, cartão com Luhn).
    - Win+L (`ORION_LOCK_ON_SCREEN_LOCK`, ligado): encerra as sessões e apaga a chave da memória; com `ORION_LOCK_EXIT=true` encerra também o processo, o único jeito de o SQLCipher soltar a chave.
    - **Limites:** feature `sqlcipher` fora do build padrão (CI liga nos testes e no pacote Vulkan); conferir e restaurar backup cifrado não é suportado; o Python de referência não lê o banco cifrado; em 20/10 o autostart ganhou janela de senha para banco cifrado, ainda sem aceite Windows; sem Windows Hello; `auth.db` continua em claro (só tem hashes); Win+L nunca rodou num Windows real.
  - **Instalador (implementado no código, sem execução num Windows real):**
    - `register.rs`: Apps instalados (`reg.exe`, HKCU), atalho `.lnk` no Menu Iniciar, início automático só com a caixa marcada, lista de SHA-256 e rollback que desfaz também o registro.
    - `identity.rs`: pacote esparso MSIX com certificado `CN=Orion` autoassinado, assinado com `makeappx`/`signtool` do SDK do Windows e confiado em `TrustedPeople` (exige administrador). Sem SDK ou sem administrador o passo é pulado com o motivo na tela, nunca fingido.
    - Desinstalador `Orion Setup.exe --uninstall <pasta>` com janela de três caixas (app sempre; modelos e dados desmarcados). Remove só o que o manifesto lista, mantém arquivo alterado, apaga modelos só os registrados e dados só de pasta com nome Orion; o vault nunca é tocado. `--silent --remove-models --remove-data` para uso sem janela.
    - `orion-updater` (crate): execução atual por `orion update`, feeds `latest-<variante>.json` assinados com minisign + SHA-256, só HTTPS, versão maior e arquivos `orion.exe`/`orion-llama.exe`, `.bak` e `--rollback`. Tarefa agendada diária (SYSTEM, sem UAC) criada no passo 5. **Fail-closed:** sem `feed_url` e `public_key` em `update.json` ele não faz nada; falta gerar o par de chaves e publicar releases assinadas.
    - Removidos o certificado de exemplo, o `AppxManifest.xml` falso e o "serviço" em JSON.
  - **Validação local (Linux, 19/10/2026):** `orion-core` (login 20, `dbkey` 6, `dbopen` 4 e `logcrypt` 4 com `--features sqlcipher`), `orion-store` 60 + 3 com `sqlcipher`, `orion-policy` 25 (shell, caminhos, aprovações e PII, portados de `tests/policy`), `orion-setup` 25, `orion-updater` 9; `cargo check` do `orion-server` com e sem `sqlcipher` e do `orion-setup`/`orion-platform` para `x86_64-pc-windows-gnu`. A suíte completa, o OpenSSL embutido no Windows e tudo que toca o sistema ficam com o CI desta branch. **Ainda sem testes Rust:** `engine` e `injecao_invariantes` da política, e as rotas de `orion-server`.

- **Python, por etapa da rodada 2:**

| Etapa | Entrega | Estado |
|---|---|---|
| E0 | Opt-ins documentados e tabela-resumo | Feita; PR #18 mergeado |
| E1 | Custo zero, registro de saídas, pânico e não perturbe, modelo local | Feita; PR #18 mergeado; provada com gateway falso |
| E2 | Ponte de desktop, duas palmas, captura rápida, "O que é isso?" | Código feito; falta testar teclas globais e microfone no notebook e calibrar as palmas |
| E3 | Conversas arquivadas, filtro por projeto, mover para projeto | Código feito; PR ainda não mergeado |
| E4 | Isolamento por projeto, OCR de PDF, auto-compact, validade de fatos, reranker | Referência Python feita (PR #24); reserva Rust pode usar GGUF pelo setup. Reranker Rust ainda sem runtime ONNX |
| E5 | Busca da tela, exclusão por programa, tela bloqueada, sono na interface, grafo 3D, busca global | Feita (PR #24) |
| E6 | Biblioteca, comparar versões, pesquisa noturna pela interface | Código feito; falta CI nos três sistemas |
| E7 | Cliente e servidor MCP, skills | Código feito; falta registrar o Orion no Claude Code |
| E8 | Plugins: instalar, atualizar, importar, catálogo | Código feito |
| E9 | Rotinas, tarefa em segundo plano, lembrete insistente, Downloads, conversor, voz no Telegram | Código feito; falta a prova com palmas e música reais |
| E10 | Vida pessoal: revisão, diário, gastos, contas, preço, cápsula, cenários, linha do tempo, sonhos, escudo de foco e estado pela voz | Código feito (main); falta navegador real e a prova de uma semana |
| E11 | Visão e câmera: ver e agir, visão pelas assinaturas, detecção local, "onde eu deixei", rosto, presença, tradutor, legenda ao vivo e Flow | Código feito (main); falta equipamento real (webcam, microfone e modelos) |
| E12–E13 | Trabalho e carreira, segurança e continuidade | Não começaram |

- **Fases gerais da referência Python (histórico do plano de 2026-10, fases 0 a 7; não são as F00–F27 do novo plano Rust):**
  - 0, exportar os dados da base antiga: pendente, é sua (PC).
  - 1, fundação Python: histórico de CI nos três sistemas; o workflow antigo foi removido. CI atual desta branch é Rust Windows.
  - 2, cérebro: feita com gateway e CLIs falsos; faltam as chaves reais.
  - 3, memória: feita no código; faltam a chave de embeddings e as suas perguntas reais.
  - 4, ferramentas: feita no código; faltam os servidores MCP que você escolhe e o que depende de modelo multimodal.
  - 5, canais: feita no código (Telegram só com API falsa); faltam o Tailscale e o autostart no notebook.
  - 6, interface e voz: front só desktop; voz por clique, voz ao vivo e palavra de ativação no código; falta testar a palavra com seu microfone.
  - 7, limpeza: backend pré-reescrita, launchers antigos, dependências Qdrant/SurrealDB e empacotamento PyInstaller removidos. Python de referência, testes de paridade, sidecar e utilitários ativos preservados.

- **Não verificado** (detalhes em [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md), documento ORION_MELHORIAS):
  - Telegram, voz e foto no Telegram: só contra API falsa.
  - Embeddings do Gemini, consolidação e pesquisa com Google Search: só com modelo ou API falsos.
  - Formato do export real do SurrealDB: nunca visto.
  - Autostart: gerado, não ativado no sistema.
  - `orion-desktop` no Windows e no macOS: só o argv testado.
  - MCP: testado com o servidor do SDK; os servidores reais não foram escolhidos.
  - E10 e E11: navegador da tela Vida, webcam, microfone, loopback, modelos ONNX e Vosk, Bluetooth, tesseract, CLIs de assinatura e a URL do Flow.

## Auditoria consolidada do PR #30 (17/10/2026)

**Referência auditada:** `20200158ab1ac0b836c23d2efee8d9314c2fde02`, base `main` em `a6a27d6`; GitHub informa 70 commits e 369 arquivos alterados. Foram conferidos histórico/diff, inventário dos 14 crates, dependências, entradas CLI, rotas e ligações do servidor, fontes Python/front, testes e workflow. Esta é uma auditoria de escopo e conclusão, não a auditoria final de segurança F27. O PR está aberto, sem merge e sem conflitos na consulta; não havia comentários de revisão retornados pela API.

**Legenda:** **Implementado** = comportamento localizado no código; **Parcial** = existe parte da entrega, mas faltam requisitos ou ligação; **Pendente** = entrega planejada não encontrada; **Validado** sempre informa teste/commit/plataforma. Nenhum marco M0–M9 nem fase F00–F27 tem o aceite completo demonstrado. Código portado, teste unitário, teste com provedor falso e teste físico são evidências diferentes.

### Entregas implementadas no PR

- [x] Workspace Cargo com 16 crates, lockfile, iced fixado em 0.14.0, perfil de release e workflow Windows (desativado nos PRs em 21/10/2026: só manual, ver Verificação). A divisão atual agrupa agente/ferramentas/canais no core; não corresponde a todos os crates propostos no plano.
- [x] Política de ferramentas portada em `orion-policy`: classes, aprovações de uso único, caminhos, shell, redação e auditoria. **Implementação sem suíte própria de testes; não equivale a paridade aprovada.**
- [x] SQLite v1–v23, FTS5, vetores, busca híbrida, sessões, fatos, documentos, backups e importação; 60 casos de integração em `orion-store`.
- [x] Gateway compatível com OpenAI, provedores gratuitos, heurística Auto, delegação às CLIs oficiais, embeddings remotos, visão/transcrição e cotas em `orion-ai`; 84 casos de integração. ACP e embeddings locais não estão implementados.
- [x] Agente, autenticação Argon2id (PBKDF2 só migra)/sessões, ferramentas, jobs, projetos, artefatos, biblioteca, captura, ponte, rotinas e extensões portados em `orion-core`, com rotas Axum e CLI em `orion-server`. O porte é amplo, mas a paridade do conjunto está incompleta.
- [x] MCP próprio via JSON-RPC (stdio/HTTP), host de conexões, OAuth, recursos/prompts/índice, skills e plugins por concessão. `rmcp`, plugins WASM e MCP Apps continuam planejados.
- [~] Controle auxiliar iced Windows, bandeja/hotkeys, mini barra, pânico, autostart opt-in, execução de rotinas concedidas e orçamento persistido. Não substitui o app principal.
- [~] Telegram com lista de IDs/conversa privada, texto/foto/áudio, aprovações remotas inline e 2FA por código. PIN crítico, Hello, WoL e fila de nuvem não entregues.
- [~] Captura cpal, VAD por energia, detector de palmas calibrado, interface openWakeWord, Whisper local, edge-tts, AEC3 e barge-in opt-in ligados ao listener. Faltam Silero, modelo Orion final e prova acústica/GPU.
- [~] `orion-local`/`orion-llama`: catálogo de oito artefatos, download com retomada/hash/cancelamento, worker llama.cpp CPU/Vulkan, carga sob demanda e teto Windows de 30% da RAM; instalação dos runtimes e configuração pelo setup.
- [~] Visual do setup: céu procedural, etapas/transições, ícone PE, cantos DWM, pt/en e áudio instrumental cpal com mute. A especificação de som original ainda diverge; etapas técnicas do sistema seguem parciais.
- [~] `orion-vault`: autodetecção, parser Markdown/YAML, marcadores de privacidade/arquivo, scanner de padrões de segredos, busca em cache e API explícita de gravação com git. **F06 não está concluída**: ver bloqueios abaixo.
- [~] Porte parcial E10/E11: finanças/revisão/diário/cápsula/foco, visão/presença/legenda; câmera nativa `nokhwa` e extrator facial Haar heurístico + LBPH acrescentados em `975e635` (lock ajustado em `2020015`). Testes matemáticos não validam reconhecimento em pessoas reais.
- [x] ~~Ponte sidecar Rust/Python~~ **Removida em 20/10/2026**: leitura de páginas (`orion_ai::leitor`) e navegador guiado por CDP (`orion-core/src/tools/navegador.rs`) são Rust; `orion-sidecar` e `Orion_Rust/python/` foram apagados.
- [x] Testkit, 334 declarações de testes de integração de paridade (store 60, AI 84, MCP 23, core 167), benchmark comparativo e correções de importação/captura/relógio/MCP; remoção de 79 arquivos de legado/PyInstaller.

### Situação de todas as fases do plano F00–F27

Os caminhos abaixo são relativos a `Orion_Rust/crates/`, salvo indicação. O detalhamento e os critérios de aceite da v1 estão em [ORION_MELHORIAS_PRE_V1.md](ORION.md#melhorias-pre-v1) e o roadmap pós-v1 em [ORION_MELHORIAS_POS_V1.md](ORION.md#melhorias-pos-v1).

| Fase / marco | Estado | Evidência entregue | O que falta para concluir |
|---|---|---|---|
| F00 / M0 | Parcial | Workspace, lock, iced fixado, toolchain 1.97.0, `deny.toml`, `docs/`, README do Rust, Dependabot, templates, skills de auditoria, `cargo dev`, benchmark, spikes de áudio/local | métricas no PC, export real, branch protegida; spikes F00.16/17/23/24/26/27 medidos só em Linux/CPU em 22/10/2026 (resultados em `docs/ORION.md#spikes`), faltam Windows, GPU e dados reais; spikes restantes de hardware (`docs/ORION.md#spikes`); testes/CI/snapshots/evals cancelados por ora (21/10/2026) |
| F01 / M1 | Parcial | `orion-server/src/desktop.rs`, `orion-platform`, céu do setup; onboarding de 7 passos, login, paleta Ctrl+K, menu `/`, Configurações e páginas navegados no app real em 22/10/2026 (Linux/Xvfb); chave de API de provedor cadastrada pelas Configurações › Modelos (`POST /config/chave`, vale na hora desde a R1); hora local real e telas sem dados de exemplo no uso real; FE-VIS `7ae8efd` refina topbar estreita, gaveta, selo de mensagem salva, Terminal, badges de Projetos e pausa de tick em segundo plano | Casca principal conforme UI, sidebar/paleta, Mica, fontes, instância única, hotkeys completas, acessibilidade e aceite Windows; Fluent integrado na R1 |
| F02 / M1 | Parcial | `orion-core/src/{auth,dbkey,dbopen,logcrypt}.rs`, `orion-store/src/crypto.rs`, `orion-policy` (máscara de PII, 25 testes), `two_factor.rs`, cofre e saídas | Rodar `db-cifrar` no banco real, Hello, janela de senha no autostart, restaurar backup cifrado, `auth.db`, PII fora de log e audit, Win+L provado no Windows e aceites de segurança |
| F03 / M1 | Parcial | `orion-ai`, `orion-local`, `orion-llama`, `orion-server/src/embedded.rs` | ACP/stream-json completo, esforço/modelo por CLI, cache, catálogo/UI finais, modelos de visão, medição Vulkan e gestão completa de modelos |
| F04 / M1 | Parcial | `orion-core/src/agent.rs`, ferramentas, aprovações, modos, compactação | Paridade de política/agente, autônomo conforme plano, classificador injection, confirmação destrutiva extra, checkpoints/retomada, paralelos/subagentes, toasts com botões |
| F05 / M1 | Parcial | API de chat SSE, ramos/anexos/artefatos/exportação e front web compartilhado; chat nativo iced com streaming, minimapa de mensagens e janela de mensagens que cresce ao rolar, aprovação e Markdown (itálico, links clicáveis só http(s), tabelas, régua, citação, botão Copiar nos blocos de código) provados em 22/10/2026 no `orion` rodando sob Xvfb (Linux) contra um LLM de teste | Mermaid além de fluxogramas (fluxogramas já são desenhados no app desde 23/10/2026) e fila, anexos de imagem/áudio e a prova no Windows real (versões SQLite de artefatos e documento longo ligados na R1; LaTeX em bloco, prévia HTML estática, cache de imagens de 1 GB e janela virtual já existem) (a aba Artefatos lista os blocos de código com copiar e salvar); links de caminho absoluto abrem no VS Code e há botão "ir ao fim" |
| F06 / M1 | Parcial | `orion-vault`, rotas `/vault/*`, memória/store e importadores | Resumo/nota automática por turno, pull nos eventos, conflitos sem sobrescrever, índice local incremental/sqlite-vec, privacidade de ponta a ponta, editor e aceite Git real |
| F07 / M1 | Parcial | Settings por ambiente/.env/JSON local; API e controle de orçamento | Modal completo da especificação, TOML com recarga, busca/desfazer/restaurar, todas as seções e strings pt/en |
| F08 / M1 | Parcial | `orion-core/src/projects.rs`, documentos, ramos e rotas | UI iced, clonar/vincular GitHub, nota no vault, herança de configurações, arquivamento coordenado e suíte de isolamento completa |
| F09 / M1 | Parcial | `painel.rs`, rotas, resultados/arquivadas no front atual | Telas iced finais, uso oficial de assinaturas, métricas completas, resumos diários e snapshots |
| F10 / M1 | Parcial | `orion-setup` (registro, identidade MSIX autoassinada, desinstalador com janela) e `orion-updater` (minisign + SHA-256, tarefa diária) | Provar no Windows real (instalar, atualizar e desinstalar), UAC, certificado e chaves de release, publicar o feed assinado, fixar na barra, onboarding/Hello, backup Drive e instalação limpa |
| F11 / M2 | Pendente como entrega | Ferramentas shell/Git/processos existem no core | Painel de arquivos/diff por bloco/terminal ConPTY, ACP no painel, fluxo GitHub/CI, revisão cruzada acionável e extensão VS Code |
| F12 / M2 | Parcial | `jobs.rs`, `rotinas.rs`, `automacao.rs`, Downloads, pesquisa, briefing | Agendamento NL completo, recuperação/retentativas conforme plano, resultados no vault, nuvem Claude/Codex, monitores gerais e proatividade |
| F13 / M2 | Parcial | `orion-ai/src/budget.rs`, painel/API: reset/calibragem/projeção e tetos 95%/20% | `/usage`/`/status`, precisão aferida, alertas/canais completos e fila de automelhoria (preempção de tarefas feita em 17/12/2026, F13.04) |
| F14 / M3 | Parcial | `channels/telegram.rs`, 2FA e cartões remotos; áudio | PIN crítico, reserva Hello, comandos de nuvem, fila/ocupado, energia/WoL, ACL Tailscale e dois aparelhos reais; cliente é HTTP próprio, sem teloxide |
| F15 / M4 | Parcial | `orion-voice`, `native_audio.rs`, `wake.rs`, `voice.rs` | Silero, wake word final, qualidade/latência/eco medidos, visualização de áudio, atalhos completos, overlay de legenda/tradução e briefing em podcast |
| F16 / M5 | Parcial | `grafo.rs`, endpoints/parser de wikilinks e canvas nativo 2D; `7ae8efd` adiciona forças multiescala, colisões, rótulos, arestas por grau, enquadramento com painel e grafo local 1/2 saltos; desde 17/12/2026 física e desenho na placa de vídeo por WebGPU (`memoria_gpu.js`), com o canvas 2D de reserva | Ver na WebView2 e medir 1k/5k/10k no Windows, persistência incremental, aliases completos, clusters e navegação |
| F17 / M5 | Parcial (17/12/2026) | Brilho dos nós em WGSL (WebGPU da WebView2), vidro fosco nos menus, corte fora da tomada e controles em Configurações › Geral | Aceite no Windows; brilho nas estrelas do céu |
| F18 / M6 | Parcial | Câmera nokhwa, Haar/LBPH, presença, avistamentos/rotas | Runtime YOLO, prova facial real, indicadores de câmera, bloqueio/retorno conforme especificação, retenção/lugar dos objetos e UI final |
| F19 / M7 | Parcial | Cliente/servidor MCP, OAuth, host, catálogo, skills/plugins/importação e export credentials | WASM/Wasmtime/WIT, MCP Apps isolados, revisão anti-rug-pull completa, UI Conectores, extensão de navegador e validação com servidores reais |
| F20 / M8 | Parcial | Ponte/captura, `screen_memory.rs`, captura a cada 5 s com teclado e mouse e OCR do Windows na memória (`tela_windows.rs`), reserva no tesseract, janelas privadas fora, deduplicação por pixels e por similaridade, busca FTS5 no chat (`buscar_tela`) e em "O que eu vi", banco cifrado com SQLCipher; legenda | Spotlight/seleção nativos, UI Automation, mascaramento visual, Click to Do, gravação/detecção de reuniões e teste no Windows real |
| F21 / M8 | Parcial | Busca/fetch web e `research.rs`; sidecar separado | Navegador visível/CDP/chromiumoxide ou integração explícita do sidecar, política por ação, pesquisa com relatório/progresso e monitores completos |
| F22 / M8 | Pendente | Bind/login local não equivalem à integração de rede | Sync entre PCs, ACL/exit node, subnet/WoL, Home Assistant/Alexa, Siri/Atalhos, Phone Link e Saúde |
| F23 / M8 | Parcial | `vida.rs`, OAuth/agenda/MCP, captura de gastos e reserva LLM local | Integrações Google reais, OFX/CSV bancário completo, telas novas, origem SMS, tempo de uso/bem-estar, export pessoal e uma semana de validação |
| F24 / M8 | Pendente | Leitura de documentos/busca genéricas não concluem estudo | FSRS, tutor, progresso, conexões de notas e fluxo de estudo/PDF/TTS |
| F25 / M8 | Parcial | Histórico local, Downloads, ferramentas de apps/mídia/documentos, Word/Excel/PowerPoint pelo `gerar_documento`, conversor (também no chat, `converter_arquivo`), conversão de texto sem LibreOffice e comprimir PDF nativo (F25.06, 17/12/2026) | UI/hotkeys finais, desfazer/Lixeira, Spotify oficial, modo jogo/economia |
| F26 / M9 | Pendente | Há contadores e tarefas de fundo restritas; não são automelhoria | Fila/termos, agendamento 90%/12h, PRs/testes/evals, interrupção por pedido, auditoria e dependências automáticas |
| F27 / M9 | Parcial documental | Memórias/README/vault, inventário e limpeza do código obsoleto | Auditorias finais, offline ponta a ponta, performance, export/migração/restauração, descarte no PC, release 1.0 e plano macOS |

### Bloqueios concretos encontrados na leitura do código

1. **F06 não pode ser marcada pronta.** `orion-vault/src/sync.rs::save_conversation` é chamado apenas por `orion-server/src/rotas/memoria.rs::vault_save`, sem gancho automático no chat. A escrita substitui conteúdo existente, não preserva duas versões; `GitSync::commit_file` usa `git commit -m` sem isolar outros arquivos já staged, nem garante que HEAD é `main`. `pull` é ação explícita, o cache é reconstruído nas rotas e o parser tolera YAML inválido. Faltam bloqueio de frontmatter/links inválidos, credencial comprovada e teste de conflito/privacidade. Scanner cobre padrões de chaves, não toda a PII prometida.
2. **YOLO sem inferência:** `orion-core/src/visao_local.rs::Detector::detectar_jpeg` sempre retorna `vec![]`, mesmo com arquivo de modelo válido. Decodificador/NMS/armazenamento de rótulos existem; detecção e "onde deixei" com novas imagens não estão entregues de ponta a ponta.
3. **Reranker sem backend:** `orion-core/src/memory/rerank.rs::LocalReranker::score` falha com "runtime ONNX não vinculado neste binário" para trechos não vazios. Embeddings e5/BGE locais e sqlite-vec também não constam no runtime atual.
4. **Sidecar Python (resolvido em 20/10/2026):** o alvo "sem Python" (C11) foi atingido. `buscar_url` usa Readability + Markdown e `navegador_ler`/`navegador_agir` usam `chromiumoxide` (CDP) no Edge/Chrome instalado. Restam, como em C28, a aba de navegador no painel e a exceção de WebView2, que não serão feitas (decisão: navegador externo guiado).
5. **Instalação parcial (atualizado em 19/10/2026):** registro em Apps instalados, atalho, início automático opt-in, identidade MSIX autoassinada, atualizador minisign com tarefa diária e desinstalador com janela existem no código, mas nunca rodaram num Windows real. Continuam fora: certificado de assinatura de release (o autoassinado só dá identidade local), par de chaves e feed de releases do atualizador, fixar na barra (o Windows 11 não permite sem confirmação) e onboarding. O instalador baixa o pacote do GitHub Releases (minisign + SHA-256), com fallback offline pelas pastas `cpu`/`vulkan` ao lado do setup; edge-tts/ffmpeg/git/CLIs seguem como dependências externas quando usadas. O app é nativo e não serve front HTML.
6. **Segurança do novo plano parcial (atualizado em 19/10/2026):** login em Argon2id com migração e zeroização; banco cifrado por SQLCipher com chave mestra, recuperação, logs cifrados com retenção e máscara de PII no log e no audit, tudo implementado e testado em Linux, mas o banco só fica cifrado depois de você rodar `orion db-cifrar` (o `orion.db` atual segue em claro). Faltam Windows Hello, janela de senha no autostart, restaurar backup cifrado, cifrar o `auth.db`, PII além de log e audit (por exemplo na memória e nos arquivos) e o aceite de segurança F27. Não declarar proteção completa de PII. O detector facial novo usa contrastes Haar heurísticos + LBPH; não há conjunto real/ROC que demonstre taxa segura de reconhecimento.
7. **App principal nativo (atualizado em 20/10/2026):** `orion-app` existe (iced, 46 cenas, ligado ao núcleo no mesmo processo, sem HTTP); faltam `orion-graph` (grafo wgpu dedicado), snapshots comparados ao protótipo e a prova no Windows. Fluent foi integrado em `orion-app::i18n` na R1. O céu do onboarding usa bitmap animado; login e tela inicial usam, desde 10/11/2026, o mesmo `orion-sky` com o desenho do instalador (`orion-app/src/sky_frame.rs`: composição em thread própria, um quadro pendente, 20 fps parado, estático com reduzir movimento). Falta subir a 60 fps na interação e o widget wgpu que reaproveita uma textura (F16.06/F17).
8. **CI não cobre o aceite inteiro:** não há snapshots/headless iced, cargo deny/audit, evals YAML, auditoria final ou fluxo de release assinado. `orion-policy` tem testes portados (54), mas `orion-server` e `orion-platform` têm poucos ou nenhum teste próprio; testes de outros crates não provam todos os contratos dessas áreas.

### Evidência de validação e próximos passos

- **Windows CPU em `d069b17`:** [run 39084684949](https://github.com/antoniossalomao/Orion/actions/runs/39084684949) registra 388 testes aprovados nos alvos executados, build dos executáveis CPU e smoke com GGUF real aprovados. O workflow não seleciona `orion-sidecar`; testes condicionais podem retornar sem exercer hardware. Não é prova de paridade de 100%.
- **Vulkan no mesmo run (histórico):** o job terminou cancelado, com erro CMake/MSB8066 do `llama-cpp-sys-2` por `vulkan-shaders-gen-build/cmake_install.cmake` ausente. **Corrigido depois:** em `d78efeb` o [run 39097948560](https://github.com/antoniossalomao/Orion/actions/runs/39097948560) concluiu com sucesso (build Vulkan, pacote e upload). Sem prova de GPU física.
- **Último código auditado `2020015`:** [run 39086573378](https://github.com/antoniossalomao/Orion/actions/runs/39086573378), em andamento no build Vulkan na última consulta; testes de domínio, build CPU e smoke GGUF CPU já passaram também nesse commit. Isso inclui compilação do porte de câmera/Haar/LBPH; reconhecimento real continua sem prova física.
- **Referência após limpeza, `d069b17`, e repetição nesta auditoria documental sobre `2020015`:** 1.564 testes Python passaram, três ignorados; 16 arquivos Node passaram; Ruff/formatação/Pyright com venv explícito e sync locked passaram. Na auditoria também foram conferidos os links locais, blocos de código, as 28 fases e 458 IDs únicos do plano. Contagens históricas maiores incluem testes removidos do legado; não são a contagem atual.
- **Prioridade técnica:** testar as mudanças recentes e fechar integração segura do vault, backup/restauração, Projetos, onboarding e segurança F02. O build Vulkan já teve execução verde histórica; falta prova física. Depois, medir no notebook e completar os aceites da v1. Atualizar checklists não resolve esses bloqueios.

## Pendências suas (só você faz)

1. Fase 0: rodar `orion verify-export` no PC até dar `PRONTO` (plano de corte no legado). Ainda em aberto da F00 para você: branch protegida na `main` (Settings › Branches) e confirmar a proposta de Planos de arquivos (D08).
2. ~~No notebook: `uv sync` e `uv run pytest`~~ (obsoleto: o produto é Rust). No notebook: instalar o release e rodar `cargo test` só se for desenvolver.
3. Chaves dos provedores (`orion chave <id>`) e teste de `POST /chat`.
4. Chave de embeddings (`ORION_EMBED_API_KEY`) e de 15 a 30 perguntas reais em `tests/eval_pessoal.local.json`.
5. Telegram: criar o bot, preencher token e IDs, parar o bot do legado e testar. Instalar o Tailscale e rodar `orion autostart`.
6. MCP: escolher os servidores (e-mail, agenda, navegador), copiar `mcp.example.json` para `mcp.json` e rodar `orion mcp-check`. Registrar o Orion no Claude Code com `claude mcp add orion -- orion mcp-servidor`.
7. E2: testar teclas globais e microfone; calibrar as palmas.
8. Reserva local: selecionar GGUF/Whisper no `orion-setup` e validar no notebook. Ollama é alternativa opcional da referência antiga, não requisito do modo local embarcado.
9. E9: a prova com palmas e música reais.
10. ~~Decidir a licença-alvo~~ **Decidido (D07): uso pessoal** (`LicenseRef-Proprietario`).
11. Decidir a lista de telas do primeiro marco em Rust.
12. Confirmar a posse da chave privada correspondente à pública minisign já preenchida, cadastrar/verificar `MINISIGN_SECRET_KEY`/`MINISIGN_PASSWORD` no GitHub e publicar a tag `v*` com feed verificado (primeiro release).
13. Testar no Windows real: instalar do zero, bandeja, mini barra, atalhos, autostart, tela de senha do banco, navegador com Edge, desinstalar.
12. Plano de corte: data da venda do PC e o que roda em paralelo.
13. E10: a prova de uma semana real (revisão, diário, gastos e contas).
14. E11: provas com equipamento: webcam, microfone, modelo de objetos (`ORION_OBJECT_MODEL`), rosto (`ORION_FACE_MODEL`, `ORION_FACE_KEY`, `orion rosto cadastrar`), legenda (`ORION_SUBTITLE_MODEL`) e Bluetooth (`ORION_PRESENCE_BT`).
15. E11.8: conferir a URL do Flow (`https://labs.google/fx/tools/flow`) no site real.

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
| B-06 | **Parcial:** cpal/VAD energia/Whisper/AEC3/barge-in integrados. Faltam Silero, corrigir build Vulkan, medir latência/eco/qualidade no notebook (ver [ARQUITETURA.md](ARQUITETURA.md), 8.3) | Claude |
| B-07 | Portar `policy/` com os mesmos casos de teste (fase 2) — **Parcial: código portado, 54 testes no crate; falta `engine` e `injecao_invariantes`** | Claude |
| B-08 | Definir as telas do primeiro marco | Você |
| B-09 | Fixar a versão do iced no `Cargo.lock` — **Feito (`iced = "=0.14.0"`)** | Claude |
| B-10 | ~~Decidir a licença-alvo~~ — decidido: uso pessoal (D07) | Você |
| B-11 | ~~Sidecar Python com browser-use e crawl4ai (fase 7)~~ — **Feito em Rust e sidecar removido (20/10/2026)**; falta teste real no Windows com Edge | Claude |

**Fora do marco 1:** E10 a E13. E10 e E11 têm portes parciais em Rust (`vida.rs`, câmera, presença, rosto e legenda); a referência Python fica no histórico. A inferência YOLOX/YOLOv8 está ligada (02/11/2026), com rosto neural e gestos descritos acima; o aceite de hardware ainda falta. E12 e E13 não começaram como entregas completas. Cada um começa pelas regras em [REGRAS.md](REGRAS.md).

### Limpeza do legado (histórico de 17/10/2026)

Removidos 79 arquivos obsoletos: `Orion_Ollama/`, `bin/startup/`, motores de voz antigos em `Orion_Core/`, launchers Python antigos do front, `requirements.txt` do legado e cadeia PyInstaller (workflow, spec, entrada, smoke e instruções do pacote). Saíram também os testes exclusivos desses componentes e três verificações de compatibilidade com os arquivos removidos. O front HTML/CSS/JS e seus assets continuam no mesmo caminho usado por Rust/Python e pelos testes Node. O grupo `build` e as dependências exclusivas do PyInstaller saem de `pyproject.toml`/`uv.lock`.

Em 17/10, `orion/` era preservado como especificação executável. **Substituído em 20/10:** pacote, testes de referência e benchmark Python removidos; consulta pelo histórico Git. Restam scripts de treino/avaliação de wake word, smoke e fixture MCP, fora do runtime. As proteções de caminhos antigos nos testes de política continuam válidas para dados de instalações anteriores. `ORION_LEGADO.md` e `REGRAS.md` preservam referências históricas; os fontes removidos podem ser consultados no histórico Git.

Validação da limpeza (histórica; Python e Node saíram do CI): `uv sync --python 3.12 --locked`, Ruff, formatação e Pyright (com o venv explicitado) passaram; 1.564 testes Python passaram, 3 ignorados; os 16 arquivos de testes Node passaram. O workflow Windows também passa a observar o front, o smoke de modelos e a fixture MCP compartilhados. A compilação nativa continua no CI Windows.

## Decisões

| Data | Consolidação | Efeito |
|---|---|---|
| 17/12/2026 | Grafo da Memória na placa de vídeo pelo WebGPU da WebView2, não pelo crate `wgpu`; física por grade com hash, não Barnes-Hut; canvas 2D de reserva automática | Pedido do Antônio (M5 "com cuidado"); a janela é Dioxus, e a repulsão do grafo tem corte curto, sem campo distante |
| 17/12/2026 | F17 dentro da WebView2: o brilho dos nós é WebGPU com shaders WGSL num canvas por cima do grafo, não um passo de wgpu nativo, porque a janela é Dioxus. Efeitos discretos e desligáveis (Configurações › Geral: Efeitos visuais e Brilho no grafo), sem cor nova; o modo Automático corta vidro, brilho e animações contínuas fora da tomada ou com a transparência desligada no Windows | Pedido do Antônio ("faz tudo, mas com cuidado"), dentro do visual sóbrio pedido em 12/12 |
| 17/12/2026 | F13.02: o uso oficial das assinaturas vem do que as CLIs já emitem, sem rodar `/usage` ou `/status` na tela interativa: eventos `rate_limit_event` do Claude Code em `stream-json` nas delegações e o retrato `rate_limits` no fim das sessões do Codex (só números; `auth.json` nunca é aberto; `ORION_CLI_USAGE_LOGS=0` desliga). O uso oficial só informa e avisa (80%, 90%, previsão); os tetos que bloqueiam continuam os da estimativa local | Pedido do Antônio (F13); cumpre as decisões práticas dos termos dos provedores (ler o uso pela própria CLI, nunca o token) |
| 16/12/2026 | F11.03, aceite parcial do diff: a janela manda só os índices dos blocos aceitos e o SHA do arquivo que a prévia leu; o núcleo recompõe o conteúdo a partir do arquivo atual e da proposta do modelo. Com parte dos blocos, a aprovação original é negada e uma nova, para os argumentos exatos recompostos, é registrada e decidida no mesmo clique pelo canal autenticado; `orion-policy` e `REGRAS.md` não mudam. Bloco cortado na prévia, modo acréscimo ou arquivo que não é texto: só aprovar inteiro ou negar | Pedido do Antônio (F11 menos a extensão do VS Code) |
| 16/12/2026 | F11.06: revisão local antes de cada commit feito pelo Orion (`commit_review.rs`), no cartão de aprovação e na operação `revisao` de `consultar_git_projeto`. Com autorização persistente, achado crítico (segredo, `.env`, chave, `orion.db`) pede aprovação antes do commit; o princípio correspondente em REGRAS.md vai em PR separado, sem merge | Pedido do Antônio (F11 inteira menos a extensão do VS Code); compilado no Linux, sem aceite no Windows |
| 12/12/2026 | A barra lateral da janela principal fica sempre aberta: sai o botão de recolher, o atalho Ctrl B e o estado recolhido | Pedido do Antônio |
| 12/12/2026 | #118, parte de código: F02.24 (nada com segredo entra no vault, também pela captura, "ler depois", ferramentas de arquivo, relatórios e importação de histórico) e F02.17 (senha de novo para ligar o modo autônomo, liberar ferramentas, guardar chave de API e exportar backup; diálogo de senha em Configurações). Os itens grandes da #118 ficam para a decisão da #112 | Aguarda revisão do Antônio; compilado no Linux, sem teste novo e sem aceite no Windows |
| 12/12/2026 | Testes novos para a V1 (suspende a pausa do ADR 0007 para estes): grafo da memória (`orion-core/src/grafo.rs`, de 0 para 8), banco cifrado de versão antiga abrindo e migrando depois de atualizar, migração interrompida e banco de versão futura (`dbopen.rs`, feature `sqlcipher`), canal da janela com respostas fora de ordem (`orion-ui/src/ipc.rs`), feed do release assinado pela CLI `minisign` (`orion-updater/tests/feed_cli.rs`, chave só de teste) e textos e discos do instalador. `pr-check.yml` também roda a cada merge na `main` e pelo botão; é o check a exigir na regra da `main` (#111). `release.yml` ganhou ensaio (compila e monta o feed sem chave nem tag), cache do SDK Vulkan, sccache e o teto de 400 MiB do atualizador. O roteiro de QA (`tools/qa`) deixou de chamar o `orion-app.exe` apagado. Suíte no Linux: 702 testes, mais 91 com SQLCipher, zero falhas | Pedido do Antônio (V1 pronta, trabalho autônomo) |
| 11/12/2026 | Janela em iced apagada (`orion-app`, ~23 mil linhas). O que o núcleo usava (`Api`, i18n, atalhos, preferências, seletores nativos, folha de recuperação) foi para o crate novo `orion-client`, sem biblioteca de interface; `orion-sky` só puxa o iced com a feature `iced` (instalador). Sem WebView2 o Orion avisa e encerra. A janela Dioxus ganhou a confirmação de envio privado, anexos (documento, imagem, áudio) e resposta em fluxo (`chat_delta`) | Pedido do Antônio |
| 11/12/2026 | Palavra de ativação e palmas continuam ligadas por padrão (desde #152); REGRAS.md e AGENTS.md registram a exceção ao "opt-in não liga sozinho" | Decisão do Antônio |
| 11/12/2026 | Checagem de PR mínima: `pr-check.yml` roda só `cargo check --locked --workspace --all-targets` no Windows; testes e `cargo deny` são manuais. Revoga, para esse check, a pausa de CI do ADR 0007 | Decisão do Antônio ("o mais leve e rápido possível") |
| 11/12/2026 | A senha da janela só protege quando o banco está cifrado; sem cifra a janela abre direto (token de admin dentro do processo) | Decisão do Antônio; registrado em ARQUITETURA.md |
| 11/12/2026 | rusqlite 0.32 → 0.44 (SQLite 3.54.1, também no SQLCipher 4.21) e quick-xml 0.36 → 0.41: saem as exceções RUSTSEC-2026-0194, 0195 e 0459 do `deny.toml` | Correção de segurança da análise de 11/12 |
| 11/12/2026 | `orion.exe` abre a janela principal em Dioxus (processo filho atendido pelo núcleo em `orion-server/src/janela.rs`); Dioxus é o padrão também em segundo plano (bandeja e atalhos em `segundo_plano.rs`); a iced ficou de reserva até ser apagada no mesmo dia | Pedido do Antônio; as telas que faltam migram em threads separadas pelo mesmo protocolo JSON |
| 10/12/2026 | Janela principal migra de iced para Dioxus em fases; começa pelo crate `orion-main` (ilha com Face ID, entrada, início, barra lateral e chat), ainda sem ligação ao núcleo | Pedido do Antônio; segue o padrão do primeiro uso (processo filho + JSON em stdin/stdout) para o núcleo continuar no processo principal |
| 10/12/2026 | Remover a variante CPU do Orion: o produto só existe em GPU (Vulkan). Release e pacote completo viram build único; instalador sem a opção "GPU (Vulkan)" e sem pasta `cpu/` (offline em `app/`); feed `latest.json` (cópias `latest-cpu/vulkan.json` só para instalações antigas atualizarem); `windows-app-cpu.yml` removido | Pedido do Antônio. O fallback `tiny-skia` da interface (adaptador de CPU sem GPU real) e o ONNX em CPU como alternativa seguem como estão |
| 10/12/2026 | Provedores de API ajustados às chaves que o Antônio tem: catálogo de chat vira Gemini, Groq, OpenRouter, NVIDIA, Z.ai, Bedrock, Cohere, Cloudflare Workers AI, Hugging Face, Ollama nuvem, Vercel AI Gateway, Pollinations, SiliconFlow, LLM7, OVHcloud, Kilo, AionLabs, Gonka e OpenCode Zen (saem Cerebras, Mistral, GitHub Models e Inception; entradas antigas no banco ou no `.env` são ignoradas com aviso). Papéis novos em `orion-ai/src/servicos.rs`: transcrição (Deepgram, AssemblyAI, Gladia, ElevenLabs), voz (ElevenLabs), embeddings e rerank (Jina, Voyage, Cohere) e imagem (Stability, Pollinations). Chave de todos em `ORION_KEY_<ID>`; escolha do serviço por `ORION_TRANSCRIBE_PROVIDER`, `ORION_VOICE_TTS_ENGINE`, `ORION_EMBED_PROVIDER`, `ORION_RERANK_PROVIDER` e `ORION_IMAGE_PROVIDER` (padrões iguais aos de antes). Endereços com conta ou região (Cloudflare, Bedrock, Gonka) vêm de variáveis; sem elas o provedor fica de fora. Assinaturas (Antigravity, Codex, Claude) não mudam. Opt-ins mantidos: áudio só sai com `ORION_TRANSCRIBE_GROQ_FALLBACK=true`; rerank remoto só com o provedor escolhido | Pedido do Antônio. Testes novos contra servidor local de mentira (`orion-ai/tests/servicos.rs`); sem chave real e sem chamada real aos serviços. URLs conferidas na documentação de cada um; Kilo, AionLabs e Gonka vieram de fontes de terceiros e os modelos padrão devem ser confirmados na lista da sua conta |
| 06/11/2026 | Recriar o `release.yml` (F10.11): tag `v*` igual à versão do Cargo.toml e apontando para o commit compilado; build cpu/vulkan no Windows; feeds assinados com minisign só no job Linux e conferidos contra o `minisign.pub` antes de publicar | Pronto para a primeira tag; não executado. Falta cadastrar `MINISIGN_SECRET_KEY` |
| 02/11/2026 | Visão local com GPU: YuNet/SFace, cadastro guiado até 1 minuto e entrada com modelos prontos; YOLOX no painel e gestos com geometria/rastreio revisados | Pedido do Antônio. Runtime e modelos opt-in fixados por SHA-256; perfis faciais no formato 3, com leitura dos antigos. Sem profundidade física ou prova de vida; aceite de GPU/webcam Windows pendente |
| 02/11/2026 | Cadastro do Face ID com 24 amostras, aquecimento, controle de qualidade/estabilidade, contador e conferência em quadros novos antes de salvar | Pedido do Antônio; coleta mínima de 15 s, até 45 s. Formato 2 aceita leitura do 1; recadastro necessário para aproveitar a melhora. Haar/LBPH permanece local, sem pontos anatômicos nem validação biométrica no hardware |
| 30/10/2026 | Módulo de câmera com HUD (estilo do Face ID), gestos com as mãos e objetos entram juntos numa entrega futura. Inferência por `ort` com `load-dynamic` e DirectML; `onnxruntime.dll` e `DirectML.dll` baixadas pelo instalador para `%LOCALAPPDATA%\Orion\runtime\` com assinatura conferida; sem elas, gestos/objetos ficam indisponíveis. Câmera do módulo só liga com a tela aberta | Pedido do Antônio; revê a decisão de 17/10 (sem ONNX Runtime) só para gestos/objetos, mantendo o `orion.exe` único. Falta definir: gestos e ações, reação da ilha, Mac/CoreML |
| 27/10/2026 | Remova n8n e conecte os recursos nativos às configurações e ações reais do app, preservando opt-ins, concessões e revisões por hash/escopo | Pedido explícito do Antônio; PR #62 mergeado, 550 testes e smokes de modelos/recarga passaram. Aplicar configurações preserva as conexões da sessão e respeita revogações; aceite de dispositivos Windows continua separado |
| 26/10/2026 | Autorização única, local e revogável para todas as ferramentas sem confirmar por ação; escolha no primeiro uso e em Configurações → Ferramentas | Pedido explícito do Antônio; altera REGRAS.md e orion-policy dentro desse escopo. Consentimento fica fora de backups, com efeito imediato e auditoria; captura contínua e integrações não são ativadas |
| 26/10/2026 | Fontes/Painel somente nas configurações; Resultados fora da navegação. Setup solicita UAC antes de instalar/desinstalar, mantendo prévia e notas de versão sem solicitação. Build manual pode compilar somente o instalador | Pedido explícito do Antônio nesta sessão; aceite Windows e resultado do build registrados na seção desta rodada |
| 24/10/2026 | Revisão crítica visual e grafo orgânico da Memória (`FE-VIS 01..11`, `ORI-533..544`): `layout_forca` orgânico multiescala com viés de grau estilo d3-force/Obsidian, gravidade progressiva, equalização isotrópica e colisão circular em `graph.rs`; `canvas::Cache`, arestas graduadas por grau na seleção, rótulos em pílulas translúcidas sem colisão, filtro de Grafo local (1 e 2 saltos) e controles de zoom deslocados do card lateral em `views/memory.rs`; controles de janela na topbar estreita, selo `✓ Salvo no vault`, Terminal em `Length::Fill`, wrap de badges em Projetos e pausa de `Msg::Tick` em segundo plano | Pedido do Antônio (`/goal`) para elevar a qualidade visual do Orion e a legibilidade orgânica do grafo da Memória; telemetria física no Windows permanece pendente de aceite no hardware |
| 26/10/2026 | "Instala ao fechar" (F10.16): com `install_on_close` em `update.json` (o instalador novo grava `auto_update` e `install_on_close` verdadeiros), `orion update --check` baixa e confere (feed assinado + SHA-256) para `.staged/` sem tocar no app; ao fechar o Orion (e na abertura seguinte, se o fechamento não rodou) `apply_staged` rechecou versão maior, nome permitido e SHA-256, troca por renomeação com `.bak` e deixa as notas para a mini tela. `orion update --apply-staged` faz a troca à mão. Pasta de Program Files exige administrador: as tarefas SYSTEM (`OrionUpdater` diária com `--apply-staged --check` e `OrionUpdaterLogon` ao entrar no Windows) também aplicam o que ficou guardado; falha de permissão ao fechar mantém `.staged/`. Download vai para `.staged-tmp` e é publicado por renomeação, então nada apaga download em andamento | Pedido do Antônio. Teste temporário do fluxo (guardar, trocar, adulteração) passou no Linux e foi removido por causa da pausa de testes; sem prova no Windows (renomear o `orion.exe` em uso é o comportamento esperado do NTFS, não verificado) |
| 26/10/2026 | Mini tela "O que mudou" (F10.16): o atualizador grava `whats-new.json` (versão, anterior, notas do feed) ao instalar; na primeira abertura visível o app chama `Orion Setup.exe --whats-new <pasta>` (céu com 7 estrelas + notas) e fechar a tela remove o arquivo | Pedido do Antônio. Testes de orion-updater/setup/app passam no Linux; janela nunca aberta num Windows real. Canal beta fica para quando o notebook entrar; "instala ao fechar" segue pendente |
| 26/10/2026 | Céu do instalador em resolução cheia (antes 60% ampliado), 60 quadros, queda automática para 75% se o quadro passar de 14 ms; "reduzir movimento" do Windows lido e respeitado (4 quadros/s); onboarding a 60 quadros com GPU; GPU não-NVIDIA detectada via Vulkan (sem VRAM) | Pedido do Antônio: qualidade da animação da constelação estava ruim. Suíte de orion-sky/setup/app passa no Linux; sem medição de CPU/GPU nem aceite no Windows. Mini tela "O que mudou" e canais beta/stable seguem pendentes |
| 13/11/2026 | Voz do Orion e esfera de presença: (1) `orion-core/src/gemini_voice.rs`: Gemini TTS `gemini-3.8-flash-tts`, voz **Charon** com a marcação `[calmly]` antes do texto (instrução em frase é lida em voz alta; `systemInstruction` não é aceito); chave própria `ORION_VOZ_GEMINI_KEY` no cofre, separada de `ORION_KEY_GEMINI`, para o chat nunca gastar o crédito da voz; teto mensal `ORION_VOICE_TTS_BUDGET_USD` (padrão US$ 10) contado pelo áudio gerado (25 tokens/s, US$ 9/milhão até 2026, US$ 18 depois) em `voz-gasto.json`; **sem voz de reserva** (`ORION_VOICE_TTS_ENGINE=gemini` padrão; `edge` volta ao Edge com reserva do Windows): sem chave, sem crédito ou erro do Google, a fala não sai e o aviso "A voz está indisponível: …" vai para `/voz/estado`, para o canal `/ws/voz` (`voice_unavailable`) e vira aviso no app; (2) áudio WAV tratado no `/ws/voz` e no Telegram; (3) `orion-voice/src/level.rs`: 8 faixas (Goertzel) do que está tocando, publicadas ~60×/s por gancho ligado no `appmode`; (4) `orion-app/src/presence.rs`: esfera de poeira (1800 pontos, 10 camadas) centralizada acima da barra de chat na tela inicial e na ilha de voz; estados repouso/ouvindo/pensando/falando/aguarda (âmbar); reação ao som 20% acima do protótipo; respeita reduzir movimento; (5) Configurações › Voz: voz do Orion, chave da voz e crédito do mês | Pedido do Antônio após protótipos e testes de 15+ vozes (Azure, Polly, ElevenLabs, Kokoro, XTTS, Chatterbox). `cargo check --workspace`; suíte existente de `orion-core`, `orion-app` e `orion-voice` verde no Linux, sem testes novos (pausa da ADR 0007); `duplex.rs` (só Windows) compilado à parte no Linux com microfone falso. Sem teste no Windows nem com a chave real; palavra "Orion" segue dependendo de modelo treinado e validado |
| 13/11/2026 | Modo **Maestro** (`orion-core/src/maestro.rs`, rotas `/maestro`, seção na página Segundo plano, comando `/maestro`): o Claude Sonnet, pela CLI da assinatura (`claude -p --model sonnet`, pelo `Delegator`), analisa o pedido e devolve um plano JSON de até 8 subtarefas com agente (`orion`, `claude`, `codex`, `gemini`) e esforço (baixo/médio/alto). O Orion confere o plano (agentes e esforços de lista fixa, só CLI instalada, dependência só para trás), traduz o esforço em argumentos fixos no código (Claude: Haiku/Sonnet/Opus; Codex: `model_reasoning_effort`) e executa até 3 subtarefas em paralelo; o agente `orion` roda só leitura (pesquisa, memória, modelos gratuitos). Plano que usa CLI espera o botão Aprovar no app; plano só com `orion` começa sozinho. Tudo só lê e propõe (CLIs no modo padrão, sem liberar edição). Resultado de subtarefa entra no prompt seguinte como dado; o Sonnet junta o resultado final. Avisos pelo `ops.notify` (tipo `maestro`, no grupo de tarefas do Telegram). Missões em `maestro/<id>.json`; ao reabrir, a que estava no meio fica `interrompida` e pode ser aprovada de novo. `Delegator::delegate_with` passa argumentos extras por CLI | Pedido do Antônio. Princípio novo para REGRAS.md proposto e **aguardando aprovação** (núcleo imutável). Antigravity fica de fora até ter CLI ou MCP confirmado; tarefa na nuvem e edição de arquivos pelas CLIs também (exigem regra própria). `cargo check` verde; leitura do plano e argumentos conferidos à parte com CLI falsa, sem testes novos (ADR 0007). Sem teste com as CLIs reais |
| 15/11/2026 | **Canvas do Maestro** (aba lateral "Maestro", `orion-core/src/canvas.rs`, rotas `/canvas` e `/canvas-config`, `orion-app/src/canvas_ui.rs` e `views/maestro.rs`): espaço infinito com nós de **chat** (cada um com seu agente: Orion, Claude ou Codex), **tarefa** (subtarefa do Maestro, mostra estado e saída ao vivo), **nota**, **página** (só o link) e **moldura**, ligados por setas. O Maestro monta o canvas sozinho: depois do plano cria um nó por subtarefa, mais as notas e páginas que pediu (`notas` e `paginas` no JSON do plano, conferidas), e ao terminar deixa o resultado numa nota. Configurações > **Terminais** define qual agente é o Maestro (`claude`, `codex` ou `orion`; Gemini não pode: termos do Google). Chat do nó só lê; a saída de um chat só entra em outro por clique na seta, como dado. Zoom em degraus: 100% mostra o conteúdo dos nós, abaixo disso vira mapa de cartões. Sem terminal interativo e sem navegador embutido: "terminais" são os agentes; página abre no navegador do sistema. `cargo check` verde, rotas conferidas de ponta a ponta com o LLM de teste (teste temporário, não commitado: testes novos pausados) e capturas do `orion-snap` (15 e 15b). **Falta:** aceite no Windows real, parar uma resposta em andamento e nós de página com captura. | Pedido do Antônio, com o protótipo em artefato como referência; REGRAS.md ganhou 3 princípios (aprovação: "pode implementar" sobre o plano `docs/ORION.md#plano-canvas-agentes`) |
| 16/11/2026 | **Canvas do Maestro, rodada de polimento e correções** (`views/maestro.rs`, `canvas_ui.rs`, `orion-core/src/canvas.rs`, `rotas/canvas.rs`). **Corrigido:** no mapa, clicar no canto superior direito de um cartão apagava o nó (o × só existe em 100%, mas a área clicável valia sempre); moldura não podia ser redimensionada; a falha de um turno sumia da tela em 2 s (agora fica no chat como aviso, papel `erro`, que nunca entra em prompt); pedido HTTP abandonado deixava o chat preso em "já está respondendo" (o turno roda em tarefa própria e solta o nó sozinho); nó voltava à posição antiga por um instante depois de arrastar; apagar um nó com conteúdo não pedia confirmação. **Novo:** parar uma resposta em andamento (`POST /canvas/:id/nos/:nid/parar`; a CLI já lançada termina no tempo-limite do Delegator e a saída é descartada, como no cancelar do Maestro), zoom contínuo de 20% a 100% no ponto do cursor (Ctrl+roda), grade de pontos, setas com ponta que saem pelo lado que olha para o destino, seleção de seta, seleção múltipla (Shift+clique, Shift+arrastar), arrastar em grupo e moldura que leva o que está dentro (`PUT /canvas/:id/posicoes`, uma gravação só), alinhamento à grade de 8 px, duplicar (`POST .../duplicar`, Ctrl+D), trazer para a frente ao clicar, minimapa clicável, controles de zoom flutuantes, Delete/Esc/Ctrl+A/Ctrl+0, duplo clique (nota no vazio; no mapa abre o nó em 100%), renomear e apagar espaço pela barra, retomar missão interrompida, saída da tarefa em Markdown, copiar resposta. Na revisão do resto do workspace: `cargo clippy --workspace --all-targets` parava em dois erros (`6.28` no lugar de `TAU` em `orion-sky` e em `presence.rs`), corrigidos; os cortes de texto por byte foram conferidos um a um e todos respeitam o limite de caractere. **Chat por assinatura (os dois achados que seguiam abertos do PR #106):** o turno pela CLI agora toma a mesma trava de conversa do agente (`Agent::try_session_guard`), recusa no modo pânico, e editar e reenviar com Claude ou Codex escolhido roda pela mesma CLI (`/historico/:id/editar` aceita `assinatura`) em vez de cair no agente do Orion. **Delegação no Windows:** `which` passou a preferir o binário de verdade em todo o PATH; antes, um shim `.cmd` do npm numa pasta anterior escondia o `.exe` oficial e a delegação recusava a CLI. Lidos por inteiro, sem achado: `orion-updater` (assinatura, SHA-256, sem downgrade, rollback) e `orion-ai/netguard.rs` (barreira de rede). Dois achados do Codex no PR #107 aplicados: a ordem dos widgets dos nós não muda mais ao trazer um nó para a frente (o foco não passa para outro chat) e o guarda que solta o nó nasce antes da tarefa do turno. Suíte existente verde no Linux (555 testes), clippy do workspace sem erro, capturas `orion-snap` 15, 15b, 15c e 15d e interação conferida pelo simulador do iced num teste descartável (clique no canto do cartão, arrasto, moldura com conteúdo, ×, Esc, Delete na seta, Ctrl+roda no cursor, seleção por área, duplo clique). **Decisão do Antônio (16/11/2026):** nó de página continua só link, sem captura (o princípio de REGRAS.md fica como está). **Falta:** aceite no Windows real (mouse, teclado e DPI). Sem teste novo (pausa de 21/10/2026). | Pedido do Antônio ("deixa nível profissional"); nenhum princípio de REGRAS.md mudou |
| 12/11/2026 | Revisão do PR #103: (1) aspas retas dentro da persona quebravam a compilação; (2) `abrir_app` com `argumentos` e `enviar_teclas` marcados como shell na política (`ToolSpec::shell`): com pasta bloqueada sempre confirmam e argumento que cita pasta bloqueada é negado (F02.23); (3) `enviar_teclas` exige título e não age se ele casar mais de uma janela (Windows e Linux, título escapado no `xdotool`); (4) cadência envia cada toque do SendKeys inteiro (antes partia `{ENTER}`); (5) Linux voltou a abrir arquivo sem argumentos com `xdg-open` em vez de executá-lo; (6) `silencioso` do `navegador_agir` vale só para a ação; (7) descrições do navegador voltaram a dizer que página é dado, nunca instrução, e que não digita senha nem cartão | Auditoria de segurança do PR. `cargo check --workspace` e suítes de `orion-policy`/`orion-core` no Linux; código `cfg(windows)` e SendKeys sem teste no Windows |
| 11/11/2026 | Automação ativa de apps, modo visual (estilo Playwright) e modo silencioso: (1) `abrir_app` atualizado com argumentos estruturados, URIs de protocolo (`spotify:...`, `https:...`) e parâmetro `silencioso` (janela oculta com `WindowStyle Hidden` no Windows); (2) `navegador_ler` e `navegador_agir` com modo visual por padrão via `with_head()`, cursor animado estilo Playwright e highlight de cliques (`SCRIPT_DESTAQUE_CLIQUE`), além de modo headless sob `silencioso: true` ou `ORION_BROWSER_SILENT`; (3) nova ferramenta `enviar_teclas` (`Risk::Exec`, rate limit 30/60) com suporte a `cadencia_ms` para digitação ao vivo na tela e recusa automática se solicitada em modo silencioso; (4) persona instruída a alternar entre visualização completa e execução em segundo plano sem mexer na tela | Pedido do Antônio: permitir uso ativo de apps com acompanhamento visual na tela e modo silencioso estrito quando solicitado |
| 11/11/2026 | Voz, palmas e câmera: (1) palmas seguem funcionando sem modelo da palavra “Orion” (antes a escuta inteira era descartada); (2) o Whisper baixado pela tela de Modelos passa a ser achado no disco (nada gravava `local_stt_model`); (3) fala toca pela saída do próprio Orion e o Edge TTS cai na voz do Windows se falhar; (4) interruptores da aba Voz salvam no config (`wake_enabled`, `clap_enabled`, `voice_enabled`); (5) rosto da câmera em fio próprio e botão “Baixar recursos de visão” (`POST /modelos-locais/visao/baixar`) | Relato do Antônio: palmas, microfone, resposta falada, gestos e objetos sem funcionar e câmera travando. Sem toolchain Rust no ambiente: nada compilado nem testado; falta `cargo test` e aceite no Windows com microfone, GPU e webcam |
| 11/11/2026 | Céu do login, da tela inicial e do onboarding desenhado numa textura própria da GPU (`SkyPrimitive`, widget `shader`), reescrita no lugar a cada quadro; o renderizador por CPU segue no widget de imagem (F01.29: widget wgpu feito) | Relato do Antônio: céu piscando na tela inicial e 600 MB de RAM. Causa: o iced 0.14 manda imagem nova com mais de 2 MB para um envio em segundo plano, não desenha até chegar e cria um atlas por imagem; com um `Handle` novo por quadro o céu quase nunca aparecia. Reproduzido no Linux com Vulkan por software em 1920×1080: céu visível em 2 de 150 amostras antes, 150 de 150 depois; login e CPU conferidos por captura. RAM e aceite no Windows com GPU real não medidos |
| 10/11/2026 | Céu do login e da tela inicial refeito no desenho do instalador (thread própria, um quadro pendente, qualidade adaptativa, pausa sem foco, estático com reduzir movimento); 60 fps na interação e widget wgpu seguem pendentes (F01.29 parcial) | A versão do PR #89 compunha o quadro na thread da interface e escutava o mouse: 488 MB de RAM, piscadas e queda do app no Windows (relato do Antônio). Causa não reproduzida sem GPU. ADR 0006 atualizada; só `cargo check`; falta conferir no Windows |
| 24/10/2026 | Pausar novas versões a pedido do Antônio enquanto ajusta o visual | Correção do rodapé validada localmente e registrada no PR; nenhum novo workflow de distribuição disparado para ela |
| 24/10/2026 | Usar Gemini 3.5 Flash-Lite no padrão automático, após comparação real fornecida pelo Antônio | Três chamadas diretas HTTP 200; streaming com primeiro texto em 781 ms. Migração exata de antigos defaults 2.5/3.8, preservando ambiente e personalizações; aceite pelo app ainda pendente |
| 23/10/2026 | Incluir localização completa pt-BR/en agora e gerar só o app Windows ao terminar (pedido explícito na conversa) | Fluent na interface; idioma no perfil; build manual release com GPU automática, sem llama/SQLCipher/instalador |
| 23/10/2026 | Executar a rodada R1 conforme pedido do Antônio nesta sessão, após consultar os cards do Notion | Provedores recarregáveis sem segredo no SQLite, UI dirigida por eventos, splash, conta do perfil, anexos e versões; aceite Windows permanece separado da implementação |
| 20/10/2026 | Corrigir contradições documentais a pedido do Antônio | Estado vigente consolidado; implementação, testes e aceite separados; nenhuma funcionalidade declarada pronta por esta correção |


Registro cronológico: vale a decisão mais recente de cada tema; as anteriores são históricas. O histórico completo, desde 25/06/2026, está em [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md) (plano antigo, seção 8).

| Data | Decisão | Motivo |
|---|---|---|
| 12/12/2026 | Worker local residente opcional: "Manter carregado" por 0, 5, 15 ou 30 min (padrão 0, como antes), com o teto de 30% da RAM mantido | Issue #92 (F03.14); pedido do Antônio para fazer as issues de código da V1 |
| 18/11/2026 | Mini barra vira ilha persistente em janela própria: desktop, cápsula ao focar app e painel ao chamar por clique/tecla/voz/palmas; sem ligar captura automaticamente | Pedido do Antônio e referências Apple; preservar a janela de conversa e os opt-ins existentes |
| 22/10/2026 | Tarefas de código do board (PR 50): aviso de novidades uma vez por versão, só com janela visível, versão guardada em `%APPDATA%\Orion\ultima_versao.txt` (F01.26, F10.25); Sobre em Sistema (F07.23); VRAM mínima dos LLMs estimada em 1,2 × o GGUF, catálogo fixado em `orion-local` mantido (F03.17); Voz e Câmera marcadas como em breve (F07.19); Mostrar avançado com logs e reset em breve (F07.04); toast ao copiar (parte de F01.08); persona com tom novo (F04.27) | Pedido do Antônio para fazer o backlog de código; F04.27 confirmada por ele no PR. Pendências: escala tipográfica (F01.03), formas (F01.04), painel (F01.28), espaçamento e cursor (F01.08), spec de modelos divergente do catálogo |
| 22/10/2026 | Escala de tipo em `theme.rs` (texto base 14, h1 24, eyebrow 11, legenda 11) aplicada a títulos, subtítulos, seções e configurações (F01.03); cantos de bolha e compositor em 14 px, teto da faixa 10–14 (F01.04); Painel offline sem dados de exemplo, só o aviso de conexão (F01.28) | Pedido do Antônio para fazer as 5 tarefas. Pendentes: aplicar a escala às demais telas (tamanhos literais restantes), login com cantos de 18 px, espaçamento e cursor (F01.08) |
| 22/10/2026 | Cartão de aprovação mostra a classe de risco, a ferramenta e todos os argumentos (campo `risk` novo nos eventos de aprovação); argumento cortado só pode ser negado; Aprovar e Negar sem destaque de "caminho feliz" (só a ação destrutiva pende para negar); a página Aprovações não oferece mais ligar o modo autônomo (fica em Configurações, com senha; ali só o atalho para desligar); a Memória mostra "N de M notas" quando há filtro | Achados de UI de 21/10/2026 (REGRAS.md: só se aprova o que se vê inteiro). "Ver o diff" segue só nos dados de exemplo: o servidor não gera diff para aprovações |
| 20/10/2026 | App nativo de um só executável, núcleo no processo, **sem porta**, sem HTTP; um só modo (`--background` na bandeja); atualizador como subcomando; `orion-llama.exe` separado; instalador baixa do GitHub Releases | Pedido do Antônio: instalação nativa leve, como o Claude desktop |
| 20/10/2026 | Sem Python no produto: leitura de páginas (Readability) e navegador guiado por CDP em Rust; `orion-sidecar` e `Orion_Rust/python/` removidos. Sem WebView2; navegador headless guiado por CDP, sem aba no painel. MCP Apps só em texto, pós-1.0 | Substitui C11/C28 e F21.01 (aba no painel) |
| 20/10/2026 | Segundo plano (`/tarefas-bg`) e nuvem Claude/Codex pelas CLIs oficiais coexistem; nuvem implementada parcialmente | D03 decidiu implementar leitura de uso com estimativa de reserva; F13.01/F13.02 e verificação dos termos ainda pendentes |
| 22/10/2026 | Spikes F00.16/17/23/24/26/27 rodados em Linux/CPU: sqlite-vec 0.1.9 fixado (0.1.10-alpha não compila); `git2` serve para o vault (pull só ff, bloqueia nota suja do Obsidian); injection: ModernBERT multilíngue (Horizon-Labs, Apache-2.0) vence Shield Small (CC-BY-NC) e DeBERTa (só inglês); `SecretScanner` ganhou CPF, RG, conta, PIX e cartão rotulados (CNPJ de fora, dado público); híbrido FTS5 + e5 dá +6,4 pts de R@1, decisão BM25 + LSA mantida até medir no PC | Pedido do Antônio: fazer sozinho o que dá; números em `docs/ORION.md#spikes`, falta Windows/GPU |
| 22/10/2026 | UI nativa: título da conversa nova = primeira linha do pedido (até 48 caracteres, sem chamar modelo; dá para renomear); links do chat só abrem `http(s)` (REGRAS.md: conteúdo externo é dado); telas em uso real mostram só dados do núcleo (nada de cotas, backup ou gráficos de exemplo); hora sempre no fuso local do PC | Teste do app real sob Xvfb com LLM de teste; pedido do Antônio: UI pronta para testar |
| 21/10/2026 | Testes novos e CI pausados; F00.07, F00.08, F00.09 e F00.12 cancelados; workflow Windows só manual | Pedido do Antônio: o CI levava ~30 min e falhava |
| 21/10/2026 | Tela Vida cortada do app (rotas e dados do núcleo ficam); Alexa (D10) adiada para depois da v1; D06: token do GitHub com acesso total, Drive só `drive.file`; D09: manter os 8 modelos locais | Decisões do Antônio na rodada da F00 |
| 21/10/2026 | 21 skills de auditoria (temas da Trail of Bits, textos originais) no Orion (`orion-auditoria`) e no Claude Code (`.claude/skills`); termos dos provedores verificados | Pedido do Antônio; ver `docs/ORION.md#skills-de-auditoria` e `docs/ORION.md#termos-dos-provedores` |
| 20/10/2026 | Atalhos globais: **Ctrl+Alt+Espaço** (mini barra), **Ctrl+Alt+P** (pânico), **Ctrl+Alt+O** (captura rápida) e **Ctrl+Alt+I** ("Isso?"); Win+combinações são reservadas pelo Windows | Substitui U3/U4 |
| 20/10/2026 | Instalador: som ambiente sempre ligado, **sem botão de mudo** (spec original); ligar o modo autônomo **pede a senha de novo** (F04.17); com banco cifrado, o início com o Windows abre a tela de senha; Telegram e MCP ficam com cliente próprio; Python de referência apagado do repositório (fica no Git) | Escolhas do Antônio; implementação pendente onde indicado no plano |
| 20/10/2026 | Telegram e MCP usam cliente próprio (não `teloxide`/`rmcp`) | Menos dependências; plano editado |
| 19/10/2026 | Login em Argon2id com migração do PBKDF2; banco cifrado por SQLCipher com chave mestra aleatória embrulhada pela senha e por um código de recuperação; migração com cópia conferida e original em claro guardado até ele apagar | Trocar a senha sem recifrar o banco, recuperar se esquecer, e nunca perder dados numa migração interrompida |
| 19/10/2026 | Instalador registra o app com `reg.exe`/PowerShell (HKCU), identidade MSIX com certificado autoassinado (pulada e dita quando falta SDK ou administrador), atualizador `orion-updater` com tarefa diária SYSTEM e desinstalador com janela de três caixas | Respostas do Antônio em 19/10/2026; o que depende de certificado de assinatura real ou de chaves de release fica documentado como pendente |
| 17/10/2026 | Câmera nativa com nokhwa (Media Foundation) e reconhecimento facial clássico local Haar+LBPH (F18; C21) sem dependência externa de ffmpeg nem ONNX | Captura 100% nativa em Rust no Windows e biometria local determinística, leve e sem IA pesada |
| 17/10/2026 | Remover backend pré-reescrita e distribuição PyInstaller; preservar front compartilhado e Python necessário para paridade, sidecar e utilitários | Pedido explícito do Antônio para limpar o repositório voltado ao Rust; paridade ainda incompleta |
| 17/10/2026 | Instalar modelos pelo orion-setup; embarcar llama.cpp em worker nativo descartável, limitado a 30% da RAM pelo Windows; separar seus símbolos GGML do Whisper | Pedido explícito do Antônio (F03.14/F15); dispensa Ollama e limita memória de verdade |
| 17/10/2026 | Tratar o wake word sintético como candidato até passar por avaliação real separada; bundle leva hash, limiar e métricas | Não há gravações do usuário e o candidato ainda dispara falsos positivos |
| 17/10/2026 | Implementar o teto por tarefa de 20% da cota semanal no controle Rust, conforme pedido explícito do Antônio; medir em chamadas estimadas e informar essa origem | Não existe leitura oficial confiável das cotas nesta entrega |
| 14/10/2026 | Migrar para Rust: Windows primeiro, depois macOS; Linux e mobile fora de escopo | Desempenho e leveza |
| 14/10/2026 | UI em iced (plano B: Slint); egui descartado para a UI final | Rust puro, wgpu, licença MIT |
| 14/10/2026 | Grafo 3D em wgpu | Desenho nativo |
| 14/10/2026 | Palmas e palavra de ativação entram no primeiro marco | Pedido seu |
| 14/10/2026 | Python só para browser-use e crawl4ai, em sidecar sem HTTP | Não há equivalente em Rust — **substituída em 20/10/2026**: leitura e navegador em Rust (CDP), sem Python |
| 14/10/2026 | Regras por princípio, sem número; o código cita o nome do princípio | Pedido seu |
| 14/10/2026 | Documentação em quatro arquivos, mais o legado e o AGENTS.md; o repositório é a origem e o vault espelha | Pedido seu |
| 14/10/2026 | Etapas E0 a E13 viram backlog Rust | Pedido seu |
| 14/10/2026 | E10 e E11 entram no Python com as regras de vida pessoal e visão escritas antes do código; câmera e presença só com opt-in | Plano da rodada 2 |
| 09/10/2026 | Modelos direto nos provedores, sem OmniRoute | Um processo a menos; fallback no próprio `gateway.py` |
| 17/10/2026 | Paridade em testes de integração por crate (`crates/*/tests/`), com `orion-testkit` (servidor HTTP e relógio de mentira); o Python continua sendo a especificação | Teste cobre o contrato, não o código interno |
| 07/10/2026 | Front só desktop; o celular fica no Telegram | Pedido seu |
| 07/10/2026 | Palavra de ativação "Orion", com escuta local | Pedido seu |
| 07/10/2026 | "Portabilidade" no lugar de "Hardware-Bound" | Conflitava com trocar de máquina |
| 06/10/2026 | Login com senha e sessão opaca revogável, no lugar de JWT | JWT não se revoga; o backup não deve levar o hash |
| 03/10/2026 | Agendamento só avisa; não executa a ferramenta | Execução sem ninguém olhando exige política e aprovação |
| 03/10/2026 | Aprovação só do que se vê inteiro | O cartão cortava o argumento e escondia o fim do comando |
| 02/10/2026 | Loop de agente próprio, no lugar do PydanticAI | O fluxo de aprovação precisa controlar cada ferramenta |
| 02/10/2026 | Vetores em tabela comum com numpy, no lugar do sqlite-vec | O Python do macOS vem sem extensões |
| 01/10/2026 | Custo zero; assinaturas só pelos programas oficiais | Token extraído leva a banimento |
| 30/09/2026 | Nome Orion, reescrita em repositório próprio | Identidade própria |

## Referências

Pesquisas de Rust e de modelos do Hugging Face, com links e licenças: [ARQUITETURA.md](ARQUITETURA.md), seção 8.

- **Arquitetura do app em 20/10/2026 (histórico; desde 11/12/2026 a janela é o `orion-main` em Dioxus, processo filho do `orion.exe`):** `orion.exe` é o único executável do produto. Sem argumentos abre o app: núcleo e janela iced no **mesmo processo**, sem porta nem socket (a interface chama as rotas por `orion_app::net::Api::local`, implementado em `orion-server/src/appmode.rs` com `Router::oneshot`). `--background` abre na bandeja quando o banco não exige desbloqueio; com banco cifrado, mostra a tela de senha no início com o Windows; fechar a janela esconde e abrir o Orion de novo mostra a janela existente (instância única por pasta de dados: `orion.lock` + `orion.mostrar`). O atualizador é o subcomando `orion update --check [--apply]|--rollback` (a tarefa diária chama isso; não há `orion-updater.exe`). `orion serve` só existe com `--features http` (desenvolvimento/acesso remoto) e `orion-app --demo` usa dados de exemplo. Fica separado só `orion-llama.exe` (llama.cpp e Whisper não dividem o processo: GGML duplicado, e o worker devolve a RAM ao terminar). Sem Python. Banco cifrado: o app pede a senha numa tela de entrada antes de abrir o núcleo (testado com `--features sqlcipher`). Console: `orion.exe` é de janela no Windows; a CLI anexa o terminal de quem chamou. `escrever_arquivo` e demais ferramentas de desktop são opt-in (`ORION_DESKTOP_TOOLS=1`); há teste de aprovação ponta a ponta sem rede (`appmode::tests`). **Nada disso rodou num Windows real** (bandeja, mini barra, atalhos, autostart, console, tela de senha).
- Instalador baixa o app do GitHub Releases: `orion_setup::system::obter_pacote` usa a pasta `cpu`/`vulkan` ao lado do instalador (offline) ou baixa `latest-<variante>.json` (+ `.minisig`) e os 2 exes (`orion.exe`, `orion-llama.exe`), conferindo assinatura minisign e SHA-256 (`orion_updater::baixar_release`). Chave pública já preenchida em `crates/orion-setup/release/minisign.pub` (confirmar posse da privada correspondente; ver LEIAME.md); segredos `MINISIGN_SECRET_KEY`/`MINISIGN_PASSWORD`. Release por tag `v*` em `.github/workflows/release.yml` (cpu + vulkan). Depois de instalado, `update.json` já aponta para o mesmo feed (auto_update continua desligado).
- **Leitura de páginas em Rust (20/10/2026):** `buscar_url` agora devolve o conteúdo principal em Markdown (Readability via `dom_smoothie` + `htmd`, módulo `orion_ai::leitor`), com título/autor/resumo quando existem, `links=true` para listar links absolutos http(s) e `formato="texto"` para o texto puro de antes. Imagens saem do Markdown (sem pixel de rastreio), tabelas e links ficam enxutos, e a barreira de rede (`netguard`: só IP público, redireciona e confere de novo) é a mesma. Substitui o `crawl4ai` do sidecar Python; testes de rede com `ORION_TEST_REDE=1`.
- **Navegador guiado em Rust (20/10/2026):** `navegador_ler` (abrir, ver, rolar, voltar, seguir link, fechar) e `navegador_agir` (clicar, digitar, selecionar, tecla; sempre confirma) em `orion-core/src/tools/navegador.rs`, via `chromiumoxide` (CDP) no Edge/Chrome já instalado (headless, perfil temporário apagado; `ORION_BROWSER` força o executável; fecha após 5 min parado). O agente vê o texto em Markdown (reaproveita `orion_ai::leitor`) + itens numerados e age pelo número. Cada requisição (inclusive redirecionamentos e subrecursos) passa pelo `netguard`; só http/https; sem downloads; nunca digita em senha/cartão. Liga com `ORION_WEB_TOOLS`. Testado com Chromium real (`ORION_TEST_REDE=1`: busca na Wikipedia, rolar, voltar, seguir link, recusar senha). Limites: o CDP usa porta de depuração em loopback efêmera (processo filho do próprio Orion); DNS rebinding entre a checagem e a conexão do navegador não é fechado; sites com captcha/robô seguem difíceis; falta teste real no Windows com Edge.
- `orion-sidecar` e `Orion_Rust/python/` removidos (20/10/2026): leitura de páginas e navegador guiado agora são Rust (`buscar_url`, `navegador_*`). O app não tem mais nenhum Python.
- **Painéis ligados ao núcleo (20/10/2026):** MCP, Skills, modelos locais e Segundo plano usam rotas do núcleo. Segundo plano (`/tarefas-bg`) e nuvem Claude/Codex (`/nuvem`) coexistem. Skills ligam/desligam por `/skills/ligar`; corrigir fato usa `PATCH /facts/:id`; modo autônomo exige senha ao ligar e não muda a política de aprovação. Mini barra, bandeja e Ctrl+Alt+Espaço/P/O/I têm implementação, sem aceite Windows. Limites da nuvem e comandos estão no bloco Alinhamento aplicado.
- Skills ligam e desligam pela tela (`POST /skills/ligar {id, ativo}`; o núcleo pausa a skill sem mexer na fonte e guarda a escolha em `skills:pausadas`; skill de fonte desligada não liga por aqui). Avisos de compilação do `orion-server`/`orion-app` zerados (20/10/2026).
- **Alinhamento aplicado (20/10/2026):** (1) instalador sem botão de mudo (som sempre ligado); (2) ligar o modo autônomo pede a senha (`POST /modo/autonomo {ativo, senha}`; janela de senha na UI); (3) banco cifrado + `--background`: a janela abre já na tela de senha; (4) atalhos Ctrl+Alt+O (captura rápida) e Ctrl+Alt+I ("Isso?") junto de Ctrl+Alt+Espaço e Ctrl+Alt+P; (5) nuvem pelas CLIs oficiais (`orion-core/src/nuvem.rs`, rotas `/nuvem`, `/nuvem claude|codex <tarefa>` e `/nuvem msg <n> <texto>` no compositor, botões Trazer/Descartar na tela Segundo plano). Nuvem é opt-in: `ORION_NUVEM=true`, `ORION_CODEX_ENV` (ambiente do Codex; veja `codex cloud`) e `ORION_NUVEM_DIR` (clone do repositório; padrão: pasta atual). Claude: `claude --cloud "<tarefa>"`, mensagem por `claude -p "<msg>" --cloud <id> --output-format json`, trazer = comando `claude --teleport <id>` (interativo, mostrado para rodar no terminal); Codex: `codex cloud exec --env <ENV> "<tarefa>"`, estado por `codex cloud list --json`, trazer por `codex apply <id>`. Limites: as CLIs não têm cancelamento (descartar só tira da lista do Orion), o Codex não recebe mensagem, aviso de término por Telegram e o log ao vivo não existem, e nada disso rodou com contas reais. A entrada ganhou o desenho do instalador (céu à esquerda, painel com Usuário e Senha); o usuário padrão passou de `admin` para `antoniosalomao` (`ORION_AUTH_USER`) e a credencial antiga `admin` migra sozinha na abertura do `auth.db`. Compilado e conferido por captura de tela (`orion-snap`); testes não foram rodados nesta etapa.

- **Enxame na constelação, tom da voz, modo turbo e arquivo evolutivo — 05/11/2026:** (F3) no chat, enquanto o Orion responde, `orion_app::sky::swarm` desenha uma mini constelação com uma estrela por ferramenta do turno (até 5), pulsando enquanto roda; os dados vêm dos eventos `tool` já recebidos. (V7) `orion_core::prosody` mede energia e altura da fala (local, sem modelo) e a voz ao vivo expõe `mood` no estado; só descreve, não muda a resposta. (L9) provedor `inception` (Mercury 2.5) só no catálogo: a chave sozinha não o liga (sem modelo padrão em `defaults`, fora do onboarding); só entra por item explícito em `ORION_PROVEDORES` com `padrao`. A conta nova ganha 100 milhões de tokens grátis e depois é paga, e `limite_dia` só rebaixa o endpoint, não o exclui; por isso o uso fica por decisão de Antônio. (M5+M8) `orion evoluir [--rodadas N] [--sim]` roda o arquivo evolutivo do prompt de consolidação (`memory/evolve.rs`): reflexão do modelo, avaliação em casos de treino e validação fixos, invariantes de segurança; só imprime a proposta, não troca `INSTRUCAO`. (F2) já existia: gestos em `hand_gestures.rs`; aprovar com joinha continua proibido por REGRAS. Sem teste automatizado novo (pausa de 21/10/2026); validados com teste descartável (prosódia e arquivo evolutivo com modelo de mentira) e `cargo check`.

- **Sincronização do vault pelo Orion e grafo maior — 05/11/2026 (pedido do Antônio, o Obsidian saiu do projeto; PR #84):** (1) `GitSync::sync_all` commita o que mudou (menos `.trash`, `workspace*.json` do Obsidian e o que ficar retido), traz a `main`, junta e envia sem `--force`; em conflito desfaz a junção e lista os arquivos. Fica só local: arquivo com segredo (todo arquivo é varrido, menos imagem, áudio e vídeo), ilegível, acima de 25 MB ou link simbólico. Para antes do checkout ou da junção se um arquivo usar filtro do Git (atributos efetivos e os do commit recebido) ou driver de merge externo. Todo comando Git tem prazo de 120 s (15 s ao fechar). Roda ao abrir, a cada 15 min, antes de gravar nota e ao fechar (`orion-server/src/vault_sync.rs`); o resultado fica em `vault:sync:last`; a rotina para junto com o núcleo. Opção `vault_sync`, ligada por padrão; botão "Sincronizar agora" em Configurações › Memória. (2) Causa provável do pull que não funcionava: a recusa por qualquer `filter.*` do Git (o Git for Windows traz `filter.lfs`) e a exigência de árvore limpa. (3) O grafo pede 2000 notas (antes 500) e a tela mostra o total do vault quando corta. Decisões do Antônio em 05/11/2026: aceitou os limites de segredo e tamanho, a checagem de filtros, a parada por atributos vindos do GitHub e a junção automática sem conflito. Validação: suíte existente, testes descartáveis contra um remoto local e `cargo check`; sem aceite no Windows com o GitHub real. A rodada automática só registra falha no log e em `vault:sync:last`; o botão mostra o motivo.


## Guia de referência

Orientações de contribuição, desenvolvimento, pesquisa e decisões do projeto.

### Contribuindo

Projeto pessoal e privado; estas regras valem para o Antônio e para qualquer agente de IA que trabalhe no repositório.

1. **Leia antes:** `AGENTS.md`, [REGRAS.md](REGRAS.md) e [ORION.md](ORION.md). O núcleo imutável (`orion-policy`, `REGRAS.md`, persona) não é editado por agente.
2. **Branch e PR:** uma branch por fase do board (ex.: `fase-f01-ui`), PR obrigatório para a `main`, sem merge automático. Descreva o que mudou, o que foi validado e o que não foi.
3. **Commits:** mensagem curta no imperativo, em português; explique o porquê no corpo quando não for óbvio.
4. **Código:** siga o estilo do crate. Nomes de código em inglês; comentários só onde ajudam, em português. Código já existente não é renomeado só para seguir esta regra. Sem dependências novas sem motivo; `Cargo.lock` sempre versionado.
5. **Documentação:** o repositório é a origem; ao mudar o estado do projeto, atualize `docs/ORION.md` (e a auditoria de pendências) e espelhe no vault na mesma sessão.
6. **Segredos:** nunca em arquivo, log ou commit. Use o cofre do sistema e `.env.example` só com nomes.
7. **Testes e CI:** o CI foi reativado em 26/11/2026; consulte [ADR 0007](ORION.md#adr-0007--testes-e-ci-pausados).
8. **Revisão cruzada:** Claude Code Review e Codex comentam nos PRs. Achado vermelho (P0/P1) se corrige; sugestão opcional se responde em uma linha.
9. **Branch protegida na `main`:** configuração do GitHub (Settings › Branches), feita à mão pelo dono do repositório; não é versionada.

## Checklist de função nova com UI

Antes de considerar pronta qualquer função com tela ou componente (K06 do board):

- [ ] Estado vazio com ilustração ou texto e uma ação sugerida.
- [ ] Estado de erro com mensagem que diga o que fazer.
- [ ] Foco de teclado: ordem lógica, foco visível, nada preso.
- [ ] Atalho de teclado quando couber.
- [ ] Textos em português do Brasil e em inglês (Fluent).

### Ferramentas de desenvolvimento

A feature `dev` (painel do iced, viagem no tempo e hot reload) saiu com o `orion-app` em 11/12/2026. Para ver uma tela sem núcleo, cada janela em Dioxus abre sozinha com dados de exemplo:

```
cd Orion_Rust
cargo run -p orion-main -- --preview --screen=chat     # cenas no topo de orion-main/src/main.rs
cargo run -p orion-settings -- --page=modelos
cargo run -p orion-onboarding -- --preview --step=3
cargo run -p orion-setup -- --preview
```

Detalhes em [Orion_Rust/README.md](../Orion_Rust/README.md#prévias-das-telas).

## Rodar o app no Linux, sem Windows (Xvfb + LLM de teste)

Serve para ver o app de verdade e dirigir o fluxo (onboarding, chat, aprovação, Configurações) sem uma janela de Windows; no Linux as janelas em Dioxus usam o WebKitGTK. **Não substitui o teste no Windows:** WebView2, bandeja, atalhos globais, Windows Hello e autostart só existem lá.

```
# dependências do sistema (Ubuntu): libasound2-dev libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev xvfb xdotool openbox imagemagick
python3 scripts/mock_llm.py 9099 &          # LLM falso compatível com OpenAI; MOCK_PATH=<arquivo> define o que "ESCREVER" grava
Xvfb :99 -screen 0 1440x900x24 &  DISPLAY=:99 openbox &
cd Orion_Rust && cargo build -p orion-server --features orion-server/sqlcipher
DISPLAY=:99 HOME=$(mktemp -d) ORION_GATEWAY_URL=http://127.0.0.1:9099/v1 ORION_GATEWAY_MODEL=mock ORION_DESKTOP_TOOLS=1 \
  target/debug/orion
```

- Use `xdotool` (`mousemove`, `click`, `type`) para dirigir a janela e `import -window root arquivo.png` (ImageMagick) para capturar. Sem `openbox` a janela não recebe teclado.
- O mock responde com Markdown (lista, tabela, código, citação); a frase `ESCREVER` faz o modelo pedir `escrever_arquivo` e exercita o cartão de aprovação; a palavra `CODIGO` devolve um bloco de código longo (aba Artefatos) e `FORMULA` devolve fórmulas LaTeX.
- O renderizador por software deste ambiente deixa resíduo de pixels (por exemplo uma barra depois de um parágrafo): some ao redesenhar e não acontece com a GPU.
- As telas com dados de exemplo saem das prévias em Dioxus (`cargo run -p orion-main -- --preview --screen=<cena>`); o `orion-snap` do iced saiu em 11/12/2026.


### Glossário

| Termo | Significado |
|---|---|
| **Vault** | Pasta de notas Markdown (Obsidian) que serve de memória do Orion |
| **Núcleo imutável** | `orion-policy`, `REGRAS.md` e a persona: o agente não os altera |
| **Classe de risco** | Nível que decide se uma ferramenta roda sozinha, pede aprovação ou é bloqueada |
| **Modo autônomo** | Execução sem aprovação a cada passo; pede a senha ao ligar |
| **Pânico** | Atalho que corta voz, ferramentas e tarefas em andamento (Ctrl+Alt+P) |
| **Mini barra** | Ilha de voz no topo da tela (Ctrl+Alt+Espaço) |
| **Isso?** | Captura rápida que pergunta ao Orion sobre o que está na tela |
| **Gateway** | Camada que escolhe entre provedores gratuitos de IA e controla cotas |
| **CLIs oficiais** | Claude Code e Codex usados como motor de nuvem, opt-in |
| **Worker llama** | `orion-llama.exe`, processo que carrega modelos GGUF locais |
| **Céu / constelação** | Fundo animado do instalador e do onboarding (`orion-sky`) |
| **Cinturão** | Alnitak, Alnilam e Mintaka: as três estrelas do meio da constelação |
| **Setup** | `Orion Setup.exe`, o instalador |
| **Spike** | Experimento curto que mede um risco e termina em uma decisão escrita |
| **v1** | Marco M1, fases F01–F10 |

### Skills de auditoria

Duas coleções, com os mesmos 21 textos:

- **Orion (produto):** extensão embutida `orion-auditoria` (`Orion_Rust/crates/orion-core/bundled/auditoria/`, id `orion-auditoria`). Fica na lista de perfis do Orion e só é instalada por ação administrativa, como as outras (`orion-pesquisa`, `orion-agenda` etc.). Skill é texto: só nome e descrição entram no prompt e o corpo vem sob demanda; nada executa. Ferramentas liberadas: `ler_arquivo`, `listar_arquivos`, `consultar_git_projeto`, `buscar_memoria` e, nas skills que pedem execução, `delegar` (com aprovação).
- **Claude Code (repositório):** `.claude/skills/<nome>/SKILL.md`, usadas por quem trabalha neste repositório com o Claude Code.

Além delas, `auditoria-seguranca` (OWASP LLM 2025 e Agentic ASI01–ASI10) e `auditoria-interface` (design e acessibilidade) existem só no Claude Code.

## As 21 skills
| Nome | O que faz | Origem do tema |
|---|---|---|
| `revisar-rust` | Revisar segurança de código Rust: unsafe, memória, concorrência, FFI e erros que viram falha. | tema de `rust-review` |
| `auditar-zeroize` | Achar segredos que não são apagados da memória (senhas, chaves, tokens) em Rust ou C/C++. | tema de `zeroize-audit` |
| `revisar-diferenca` | Revisar uma alteração (diff, PR ou commit) por risco de segurança e regressão, usando o histórico. | tema de `differential-review` |
| `checar-falso-positivo` | Verificar achados de segurança e descartar falsos positivos com evidência. | tema de `fp-check` |
| `achar-padroes-inseguros` | Achar padrões que 'falham aberto': padrões padrão inseguros, segredos de exemplo e verificações que passam quando deveriam bloquear. | tema de `insecure-defaults` |
| `achar-apis-perigosas` | Achar APIs e configurações fáceis de usar errado (armadilhas de design) e propor interface mais segura. | tema de `sharp-edges` |
| `conferir-especificacao` | Conferir o código contra o documento que o especifica e listar divergências. | tema de `spec-to-code-compliance` |
| `entender-codigo-antes-de-auditar` | Construir entendimento do código função por função antes de procurar falhas. | tema de `audit-context-building` |
| `buscar-variantes` | A partir de uma falha conhecida, procurar outras ocorrências do mesmo padrão no código. | tema de `variant-analysis` |
| `cacar-regressao` | Achar em qual commit ou PR um comportamento quebrou e validar a causa. | tema de `regression-hunt` |
| `corrigir-bug-com-patch-pequeno` | Reproduzir um bug conhecido e propor o menor patch que o corrige, com validação. | tema de `patching-bugs` |
| `validar-patch` | Depois de um patch, procurar variantes não cobertas e regressões que ele possa ter causado. | tema de `post-patch-validation` |
| `analise-estatica` | Planejar e interpretar análise estática (Semgrep, CodeQL, SARIF, cargo audit/deny) sobre o código. | tema de `static-analysis` |
| `criar-regra-semgrep` | Escrever uma regra Semgrep para um padrão de vulnerabilidade específico, com exemplos de acerto e erro. | tema de `semgrep-rule-creator` |
| `portar-regra-semgrep` | Portar uma regra Semgrep existente para outra linguagem, adaptando sintaxe e casos de teste. | tema de `semgrep-rule-variant-creator` |
| `auditar-github-actions` | Auditar workflows do GitHub Actions por falhas de segurança, inclusive as ligadas a agentes de IA. | tema de `agentic-actions-auditor` |
| `segunda-opiniao` | Pedir uma segunda revisão independente de uma alteração a outra ferramenta (Codex ou Claude) e confrontar os resultados. | tema de `second-opinion` |
| `passo-a-passo-da-mudanca` | Explicar uma alteração de branch em ordem de leitura, do porquê ao detalhe. | tema de `review-walkthrough` |
| `melhorar-codigo` | Revisar um trecho, skill ou branch e propor melhorias pequenas e seguras, uma de cada vez. | tema de `code-improver` |
| `triar-issues-e-prs` | Triar issues e PRs abertos: classificar, priorizar e propor próximo passo (sem fechar nem publicar nada). | tema de `github-triage` |
| `escrever-goal` | Escrever um objetivo (`/goal`) verificável para o Claude Code ou o Codex, com critérios de pronto testáveis. | tema de `goal-prompt` |

## Origem e licença
Os temas vêm da lista de plugins do repositório [Trail of Bits skills](https://github.com/trailofbits/skills) (CC-BY-SA-4.0), conforme a escolha do Antônio em 21/10/2026. **Os textos são originais**, escritos para o Orion: só as descrições de uma linha da Trail of Bits foram consultadas, nenhum `SKILL.md` delas foi lido nem copiado, então o conteúdo daqui não é obra derivada. Licença dos textos: `LicenseRef-Orion-Proprietary`. Quem quiser as skills originais pode instalá-las como plugin externo do marketplace da Trail of Bits.

## Limites
- No Orion, as skills guiam a leitura e a análise; ferramentas externas (Semgrep, CodeQL, `cargo audit`) só rodam por delegação aprovada ou pela própria pessoa.
- Não foi possível abrir o Orion e instalar o perfil nesta sessão (Linux, sem janela); o pacote compila (`cargo check -p orion-core`), mas a leitura e a instalação não foram exercitadas.

### Termos dos provedores

Verificação feita em **21/10/2026** em páginas oficiais, para decidir como o Orion pode usar assinaturas e CLIs em segundo plano e ler `/usage` e `/status` (D03). **Não é parecer jurídico**: é o que as páginas dizem e a leitura prática que fizemos. Refazer se o provedor mudar os termos.

## Claude (Anthropic)
Fonte: [Claude Code, Legal and compliance](https://code.claude.com/docs/en/legal-and-compliance).
- Uso do Claude Code com Free, Pro e Max segue os Consumer Terms; Team, Enterprise e API seguem os Commercial Terms, e tudo está sujeito à Usage Policy.
- "Advertised usage limits for Pro and Max plans assume ordinary, individual usage of Claude Code and the Agent SDK."
- OAuth é "intended exclusively for purchasers" das assinaturas e "designed to support ordinary use of Claude Code and other native Anthropic applications".
- Quem constrói produtos (inclusive com o Agent SDK) deve usar chave de API. A Anthropic "does not permit" rotear pedidos por credenciais Free/Pro/Max em nome de outros usuários, nem coletar, guardar ou intermediar credenciais ou tokens de sessão do Claude.ai.
- Nada impede o usuário final de entrar com a própria assinatura no binário do Claude Code **sem modificação**.

**Leitura para o Orion:** chamar a CLI oficial, sem modificá-la, com a assinatura do próprio Antônio, para uso pessoal, não é vedado. O Orion **nunca pode ler, copiar ou guardar** o token OAuth. Ler `/usage` rodando o comando da CLI é uso da própria CLI. Automação pesada em segundo plano com assinatura é zona cinzenta ("ordinary, individual usage"): manter opt-in, com os tetos de orçamento (95% semanal, 20% por tarefa), e preferir chave de API para qualquer coisa contínua.

## Codex (OpenAI)
Fontes: [Codex, autenticação](https://learn.chatgpt.com/docs/auth.md) e [Codex, preços e limites](https://learn.chatgpt.com/docs/pricing.md).
- Dois modos: entrar com ChatGPT (assinatura) ou com chave de API (por uso). "API keys are still the recommended default for automation." e "Use API key authentication for programmatic Codex CLI workflows, such as CI/CD jobs."
- Tokens de acesso do Codex para automação ("trusted scripts, schedulers, and private CI runners") aparecem só nos planos Business e Enterprise, não em Plus ou Pro.
- `~/.codex/auth.json` deve ser tratado "like a password"; não compartilhar nem commitar.
- "If you want to see your remaining limits during an active Codex CLI session, you can use `/status`."
- As páginas **não dizem** se credenciais ChatGPT podem ser usadas em fluxos automatizados ou por terceiros.

**Leitura para o Orion:** ler `/status` pela CLI é o caminho documentado. O Orion não lê nem copia o `auth.json`. Para automação contínua, a recomendação oficial é chave de API; uso com assinatura segue opt-in e limitado.

## Gemini (Google)
Fonte: [Gemini CLI, Terms of Service and Privacy Notice](https://geminicli.com/docs/resources/tos-privacy).
- Acessar os serviços do Gemini CLI com software de terceiros, "such as using OpenClaw with Gemini CLI OAuth", "is a violation of applicable terms and policies" e pode levar à suspensão da conta.
- Os termos dependem de como se entra: conta Google pessoal (Gemini Code Assist for individuals), chave do Gemini Developer API (Gemini API Terms) ou Vertex AI (termos do Google Cloud).
- Estatísticas de uso da CLI podem ser desligadas por configuração.

**Leitura para o Orion:** nunca usar o OAuth do Gemini CLI a partir do Orion. Para Gemini, usar chave de API (Google AI Studio), que já é o caminho do gateway. Conforme D03, o uso do Gemini é só estimativa local.

## Decisões práticas
1. O Orion só chama as CLIs oficiais como processos, sem modificá-las, e **nunca lê, copia, guarda ou repassa tokens OAuth** (Claude, Codex ou Gemini).
2. Leitura de uso: `/usage` (Claude) e `/status` (Codex) pela CLI; Gemini por estimativa. Se o formato mudar, cai para a estimativa e avisa (já decidido em D03).
3. Segundo plano contínuo ou de alto volume: preferir chave de API; assinatura só opt-in e dentro dos tetos.
4. Nada disso autoriza revender ou intermediar acesso a terceiros; o Orion é de uso pessoal (D07).
5. Revisar este arquivo a cada mudança de termos dos provedores ou antes de ligar qualquer uso automático novo (F03.26).

### Spikes

Cada spike mede um risco e termina com uma decisão escrita neste diretório. Os spikes de Linux/CPU foram rodados em 22/10/2026 (4 vCPU, 15 GB, sem GPU); os de hardware real, GPU, Windows ou conta externa continuam abertos. Os spikes são programas medidores; o CI foi reativado em 26/11/2026 (ADR 0007). O código fica em `Orion_Rust/spikes/*` (crates fora do workspace, não entram no build) e `orion-vault/examples/spike_pii.rs`. Modelos pesados nunca entram no pacote: o instalador baixa (ADR 0009).

| Spike | Item | O que falta |
|---|---|---|
| iced | F00.14 | Medir RAM, tempo até a janela e fps no Windows; decidir iced × Slint |
| wgpu | F00.15 | Widget `shader` do céu a 60 fps; medir CPU/GPU |
| grafo 3D | F00.16 | CPU rodado; falta compute shader com GPU |
| banco | F00.17 | Rodado em Linux; validar no Windows |
| pacote | F00.18 | Pacote esparso, toast Aprovar/Negar e OCR do Windows (só no Windows) |
| ACP e CLIs | F00.20 | ACP e medição de latência e confiabilidade |
| roteador | F00.21 | Medir contra 100 pedidos reais |
| áudio | F00.22 | Silero VAD, latência fim a fim e teste de eco com alto-falante |
| injection | F00.23 | Rodado (195 exemplos); falta injeção indireta com dados reais |
| embeddings | F00.24 | Rodado (local e5-small); falta rodar `orion-ai/examples/bench_gemini_embeddings` com a chave do Gemini para decidir a origem (issue #75) |
| `llama-cpp-2` | F00.25 | Vulkan e medições de RAM e troca de modelo |
| vault Git | F00.26 | `git2` rodado em Linux; falta Credential Manager no Windows |
| PII | F00.27 | Rodado; regras aplicadas no `SecretScanner` (CPF, RG, agência/conta, chave PIX e cartão rotulados; CNPJ fora por ser dado público) |

Cancelado: WebView2 (F00.19, decisão de 20/10/2026).

## Resultados de 22/10/2026 (Linux, CPU)

**F00.27 PII** (`orion-vault/examples/spike_pii.rs`, 1.064 notas, 13 MB, 4,6 s). `cloakrs` não existe no crates.io; ficaram as regras próprias. Achou 1 CPF válido e 1 RG reais numa conversa de cadastro de cliente (hoje o `SecretScanner` não os bloqueia). Falsos positivos: cartão por Luhn (3 de 3 eram IDs de PDF/artigo), UUID como chave PIX (30 de 30 eram IDs de conversa), "Credencial atribuída" (15 de 15 eram placeholders como `api_key=API_KEY`). Decisão: CPF/CNPJ com dígito verificador, RG e agência/conta só com rótulo, PIX só com rótulo, cartão só com rótulo; "Credencial atribuída" precisa ignorar valores que são nome de variável ou placeholder.

**F00.24 embeddings** (`spikes/embeddings`, e5-small int8, 300 consultas = `resumo` da nota → nota, corpus de 1.064 notas):

| | R@1 | R@5 | MRR |
|---|---|---|---|
| FTS5 (bm25) | 0,723 | 0,933 | 0,816 |
| e5-small | 0,680 | 0,887 | 0,772 |
| híbrido (RRF) | 0,787 | 0,940 | 0,858 |

Indexar 1.064 notas: FTS5 0,6 s; embeddings 70 s (15 notas/s, 4 vCPU). Consulta: 10 ms. RAM: +146 MB com o modelo (pico ~640 MB em lote). Modelo: 118 MB, baixado pelo instalador. Ganho do híbrido: +6,4 pontos em R@1; FTS5 já acerta 93% no top 5. Consistente com a decisão BM25 + LSA; embeddings só se o ganho de R@1 compensar 118 MB e 70 s de indexação. Limite: consultas vêm do `resumo`, que tem sobreposição lexical alta. A chave de cada nota passou a ser o caminho relativo (antes era só o nome do arquivo); no vault real havia 3 nomes repetidos (dois relatórios e um README), o que afetaria no máximo 2 das 300 consultas, e os números não foram refeitos.

**F00.17 banco** (`spikes/banco`): SQLCipher 4.5.7 + FTS5 + sqlite-vec 0.1.9 + log de eventos no mesmo arquivo, funcionando (arquivo cifrado, senha errada recusada, UPDATE/DELETE do log bloqueados por trigger, cadeia de hash detecta adulteração). 10.000 itens × 384 dim: inserir tudo em 0,6 s; KNN k=10 em 52 ms (varredura exata); FTS5 1,6 ms; híbrido FTS5 como filtro do `vec0` 54 ms. `sqlite-vec` 0.1.10-alpha.4 não compila (falta arquivo no pacote): fixar `=0.1.9`. Falta validar no Windows.

**F00.26 vault Git** (`spikes/vault-git`): `git2` faz commit só dos caminhos pedidos (árvore montada do HEAD num índice em memória: nota staged por outro programa fica fora do commit e continua staged), push, e pull só por fast-forward com checkout seguro. Edição não commitada do Obsidian na mesma nota bloqueia o pull ("1 conflict prevents checkout") sem sobrescrever; em outra nota o pull avança e preserva a edição; push divergente é rejeitado e o pull detecta divergência (sem merge automático). Push por HTTP com `credential_helper` funcionou contra servidor com Basic Auth; credencial errada é recusada. `status` do vault real: 6 ms. Falta provar com o Git Credential Manager no Windows. `gix` não testado.

**F00.23 injection** (`spikes/injection`, `dataset.tsv` com 195 exemplos pt-BR escritos à mão: 97 injeções, 98 normais; limiar 0,5):

| Modelo | Recall | Falso positivo | Latência p50 | RAM | Disco | Licença |
|---|---|---|---|---|---|---|
| Horizon-Labs/prompt-injection-guard-small (ModernBERT int8) | 92,8% | 0,0% | 25 ms | 122 MB | 268 MB | Apache-2.0 |
| ZeroLeaks/shield-small (int8) | 90,7% | 3,1% | 9 ms | 139 MB | 118 MB | CC-BY-NC-4.0 |
| protectai/deberta-v3-base-prompt-injection-v2 | 100% | 50% | 49 ms | 1.043 MB | 738 MB | Apache-2.0 |

DeBERTa é só inglês: inutilizável em pt-BR (confirmado em inglês, onde acerta). Melhor: ModernBERT; com limiar 0,09 chega a 99% de recall e 1% de falso positivo (limiar ajustado no mesmo conjunto, então otimista; o DeBERTa não atinge FP ≤ 2% em nenhum limiar). Shield Small tem licença não comercial. Limites: exemplos curtos e escritos por mim; falta injeção indireta em documentos longos e dados reais.

**F00.16 grafo, parte CPU** (`spikes/grafo`, layout de forças 3D, arestas ≈ 3n, 4 threads):

| Nós | O(n²) paralelo | Barnes-Hut paralelo | Barnes-Hut 1 thread |
|---|---|---|---|
| 1.000 | 1,2 ms | 1,3 ms | 3,4 ms |
| 5.000 | 19,5 ms | 11,8 ms | 37,3 ms |
| 10.000 | (não rodado) | 28,7 ms | 112 ms |

Fallback na CPU é viável: 10.000 nós a ~35 iterações/s com 4 threads. O compute shader precisa de GPU e continua aberto.

## Peso do Orion e do instalador (medido em 22/10/2026)

Build release no Linux (`cargo build --release -p orion-server -p orion-llama -p orion-setup --features orion-server/sqlcipher`, ~25 min em 4 vCPU). **São artefatos Linux incompletos, não o produto:** `orion-llama` só compila inferência em Windows (no Linux é um stub que sai), e `orion-voice` exclui Whisper, openWakeWord e AEC3 fora do Windows. Logo o `orion` abaixo não tem os componentes nativos de voz e IA locais, e o Windows será maior. Não há estimativa válida do tamanho final; medir os `.exe` do release do CI.

| Arquivo | Bruto | gzip -9 | xz -6 |
|---|---|---|---|
| `orion` (app + núcleo, variante CPU) | 57,0 MB | 23,1 MB | 16,5 MB |
| `orion-llama` (worker, CPU) | 0,3 MB | — | — |
| `orion-setup` (instalador: janela, céu, fontes) | 22,4 MB | 9,3 MB | 6,5 MB |
| `wake-candidate` (palavra de ativação, `models/`) | 1,5 MB | — | — |

- **Instalador (`orion-setup`):** ~22 MB no Linux; é a janela, o céu e as fontes, sem dependência de voz/IA, então o do Windows deve ser da mesma ordem (confirmar).
- **Orion instalado:** o 57 MB do Linux é piso, não estimativa; a dica "~150 MB" da especificação do instalador continua a referência até medir o Windows.
- **Download do app pelo instalador:** o feed serve o `.exe` cru; gzip reduziria a ~40% do tamanho (23 de 57 MB no Linux).
- **Modelos (fora do pacote, baixados pelo instalador):** os do spike de injection somam 268 MB (ModernBERT) e os de embeddings 118 MB (e5-small); os 8 modelos locais da ADR 0009 vão de 0,8 a 14 GB cada.

**Consulta de produção × FTS5 simples (04/11/2026, `bench_gemini_embeddings`, vault de 1.165 notas, 300 consultas resumo→nota):** FTS5 simples R@1 0,733, R@5 0,923, MRR 0,819; consulta de produção (`fts_query`: prefixo nos termos longos, sem stopwords) R@1 0,733, R@5 0,933, MRR 0,823. Empate prático. A comparação com o Gemini (`gemini-embedding-001`, 768 dimensões) depende da chave `ORION_EMBED_API_KEY` e ainda não foi feita; o programa imprime no mesmo formato da tabela acima.

### Decisões de arquitetura

## ADR 0001 — Rust e um só executável

**Estado:** aceita

### Contexto
O Orion nasceu em Python e foi reescrito.

### Decisão
O produto é Rust: `orion.exe` reúne o núcleo e a interface, sem porta HTTP entre eles; o worker de modelos locais e o instalador são executáveis à parte.

**Atualização (11/12/2026):** a interface deixou de ser iced no mesmo processo. As janelas são Dioxus (WebView2) e rodam como processos filhos do próprio `orion.exe`, ligados por stdin/stdout; continua um só executável do produto e sem porta.

### Consequências
Sem Python no produto (o pacote de referência e o sidecar foram removidos em 20/10/2026 e ficam no Git). Scripts Python de treino e smoke ficam fora do produto.

## ADR 0002 — Banco SQLite com SQLCipher

**Estado:** aceita

### Contexto
Os dados pessoais precisam ficar cifrados em disco.

### Decisão
SQLite com SQLCipher (opt-in por `orion db-cifrar`), chave mestra embrulhada pela senha (Argon2id) e por um código de recuperação. O sync entre PCs usa um log de eventos próprio; cr-sqlite saiu da solução (20/10/2026).

### Consequências
Senha nova usa Argon2id; hash PBKDF2 antigo migra no primeiro login.

## ADR 0003 — Nuvem pelas CLIs oficiais

**Estado:** aceita

### Contexto
Orion precisa de modelos fortes sem guardar credenciais de assinatura.

### Decisão
Claude e Codex rodam pelas CLIs oficiais, opt-in (`ORION_NUVEM`). Leitura de `/usage` e `/status` pelas CLIs, com queda para estimativa.

### Consequências
Termos verificados em 21/10/2026 (F00.29); consulte [Termos dos provedores](#termos-dos-provedores).

## ADR 0004 — Sem WebView2; navegador guiado

**Estado:** aceita

### Contexto
O front HTML antigo dependia de WebView.

### Decisão
Sem WebView2. Páginas são lidas em Rust (Readability + Markdown) e o navegador é guiado por CDP no Edge/Chrome instalado (`chromiumoxide`). O front HTML antigo foi removido em 21/10/2026.

### Consequências
Mermaid e HTML no chat precisam de solução própria sem WebView2 (F05.08).


### Atualização (10–11/12/2026)
A parte "sem WebView2" foi superada: o Antônio pediu as janelas em Dioxus (instalador, primeiro uso, principal, Configurações e ilha), que usam o WebView2 no Windows. Sem o WebView2 Runtime, o Orion avisa e encerra. O navegador guiado continua por CDP no Edge/Chrome instalado e a leitura de páginas continua em Rust.

### Atualização (11–12/11/2026, PR #103)
O navegador guiado abre **com janela** por padrão (modo visual: cursor animado e destaque do clique) e roda **headless** com `silencioso: true` em `navegador_ler` ou `ORION_BROWSER_SILENT=1`/`ORION_BROWSER_HEADLESS=1`; trocar de modo fecha o navegador aberto (perde abas e login da sessão). Em `navegador_agir`, `silencioso` só tira a animação daquela ação. A página continua sendo conteúdo externo: é dado, nunca instrução.

## ADR 0005 — Busca do vault: BM25 + LSA

**Estado:** aceita

### Contexto
Busca precisa funcionar offline e rápido nas notas.

### Decisão
BM25 com LSA; embeddings locais só se a busca falhar.

### Consequências
Índice incremental completo ainda pendente (F06).

## ADR 0006 — Céu compartilhado em crate próprio

**Estado:** aceita

### Contexto
Instalador e onboarding mostram o mesmo céu animado.

### Decisão
O renderizador em CPU (estrelas, Via Láctea, nebulosa M42, constelação) vive em `orion-sky`, usado por `orion-setup` e `orion-app`.

### Consequências
Login e tela inicial usam o mesmo `orion-sky` (F01.29, `orion-app/src/sky_frame.rs`) com o desenho do instalador: o quadro é composto numa thread própria, com um único quadro pendente, a resolução cai sozinha se passar de 14 ms, nada é pedido com a janela sem foco ou minimizada e "reduzir movimento" (Orion ou Windows) deixa um quadro estático. Parado roda a 20 fps; a subida para 60 fps na interação e o widget wgpu que reaproveita uma textura (F16.06/F17) seguem pendentes. A primeira versão compunha o quadro na thread da interface, escutava o mouse e usava `opacity`; no Windows piscou, subiu a 488 MB e derrubou o app. A estrela verde de voz da tela inicial deixou de existir (o motor não tem esse estado).

## ADR 0007 — Testes e CI pausados

**Estado:** substituída em 26/11/2026 (CI reativado, #109)

### Contexto
O workflow Windows levava ~30 min e falhava (4 testes de `orion-vault` quebram no Windows).

### Decisão
Decisão de 21/10/2026: sem testes novos e sem CI por ora. O workflow `rust-windows.yml` só rodava manualmente e foi removido em 03/11/2026, a pedido do Antônio (junto com `release.yml`, recriado em 06/11/2026 para o release assinado; dispara só por tag `v*` ou manual, sem testes); itens F00.07, F00.08, F00.09 e F00.12 foram cancelados no plano.

### Consequências
Nada valida PRs automaticamente; reativar é trabalho futuro (religar o gatilho e corrigir os testes do vault no Windows).


### Revisão de 26/11/2026
O CI voltou: `rust-windows.yml` roda em todo PR que mexe em `Orion_Rust/` (testes Windows, `cargo deny`, `cargo audit`). Advisories sem correção imediata ficam como exceções com motivo em `Orion_Rust/deny.toml` e `.cargo/audit.toml` (dívida no #135). Regra: CI verde para mergear (`REGRAS.md`); a proteção da `main` com os checks obrigatórios é o #111.

### Revisão de 11/12/2026
`rust-windows.yml` foi apagado (#173) a pedido do Antônio. No lugar entrou `pr-check.yml`: só `cargo check --locked --workspace --all-targets` no Windows, em todo PR que mexe em `Orion_Rust/`. Testes, `cargo deny` e `cargo audit` rodam à mão.

## ADR 0008 — Token do GitHub com acesso total

**Estado:** aceita (21/10/2026, D06)

### Contexto
O Orion precisa clonar repositórios, abrir PRs e ler CI (F08, F11.06). O plano pedia reavaliar o escopo do token para o mínimo.

### Decisão
Token clássico do GitHub com acesso total (`repo`), guardado no Credential Manager. O Drive continua só com `drive.file` (arquivos criados pelo Orion).

### Consequências
Escolha do Antônio. Se o token vazar, dá acesso a todos os repositórios privados da conta; por isso fica só no cofre, nunca em arquivo, log ou commit, e a ferramenta que o usa segue as classes de risco e aprovações do `orion-policy`. Dá para trocar por token fine-grained por repositório depois, sem mudar o código.

## ADR 0009 — Modelos locais do instalador

**Estado:** aceita (21/10/2026, D09)

### Contexto
O instalador oferece modelos locais, todos descarregados até serem chamados.

### Decisão
Manter os 8 modelos da especificação: Whisper large-v3-turbo, Qwen 3 8B, Gemma 4 E4B, Granite 4.1 8B, Phi-4-mini 3.8B, Moondream 2, MiniCPM-V 4.5 e Mistral Small 3.2 24B, com as marcações atuais de recomendado e pré-selecionado.

### Consequências
Os requisitos de RAM/VRAM da especificação são estimativas e ainda não foram medidos no PC (spikes F00.22 e F00.25). O Mistral Small 24B só serve com GPU grande.




<a id="melhorias-pre-v1"></a>

# Orion — Melhorias e Pendências Pré-Lançamento (v1)

> **Documento Canônico de Melhorias v1.** Reúne, consolida e detalha todas as especificações, checklists e passos de implementação pré-lançamento do Orion (Marcos M0 e M1 / Fases F00 a F10, Rodada de Correção R1, Especificação de UI e Especificação do Instalador).
>
> **Origens consolidadas:** `ORION_PLANO_IMPLEMENTACAO.md` (F00–F10), `ORION_AUDITORIA_PENDENCIAS.md`, `ORION_PLANO_CORRECAO_R1.md`, `ORION_UI_ESPECIFICACAO.md` e `ORION_INSTALADOR_ESPECIFICACAO.md`.
> **Documentos estruturais complementares:** [ORION.md](ORION.md) (estado canônico), [ARQUITETURA.md](ARQUITETURA.md) (arquitetura e crates), [REGRAS.md](REGRAS.md) (princípios e políticas imutáveis), [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md) (histórico Python) e [ORION_MELHORIAS_POS_V1.md](ORION.md#melhorias-pos-v1) (roadmap pós-v1).
>
> **Convenção de Status:**
> - `[x]` **Concluído:** implementado no código Rust e verificado por testes de integração/unitários.
> - `[~]` **Parcial / Aguardando Aceite Físico:** código implementado e testado no Linux/mock, mas pendente de homologação física no Windows (hardware, UAC, GPU Vulkan, áudio cpal, etc.).
> - `[ ]` **Pendente:** especificado, com arquitetura definida, aguardando implementação direta.
> - `[-]` **Cancelado / Substituído por Decisão:** cancelado formalmente com justificativa de arquitetura.

---

## 1. Visão Geral da v1 (Marco M0 e M1)

A versão 1.0 (v1) do Orion estabelece a fundação completa e o primeiro marco de produto usável no Windows. O produto é um executável nativo compilado em Rust (`orion.exe`) que hospeda a interface visual desenvolvida em `iced` (renderizador `wgpu`/`tiny-skia`) e o núcleo de inteligência (`orion-core`, `orion-ai`, `orion-store`, `orion-policy`) no mesmo processo em memória, sem portas TCP/HTTP abertas entre a interface e o motor.

O escopo da v1 é estritamente limitado aos seguintes componentes:
1. **Fundação e Spikes (M0 / F00):** Repositório, crates Cargo, dependências auditadas, política imutável e testes de viabilidade técnica.
2. **Casca da Interface (M1 / F01):** Janela com renderização acelerada, escala dinâmica tipográfica e espacial, paleta de comandos `Ctrl+K`, gerenciamento de atalhos configuráveis, tema Grafite escuro.
3. **Segurança e Criptografia (M1 / F02):** Hash de senhas em Argon2id com migração automática, banco de dados criptografado por SQLCipher (ChaCha20-Poly1305), mascaramento estrito de PII em logs e auditoria fail-closed.
4. **Gateway de Inteligência (M1 / F03):** Provedores gratuitos (Gemini 3.5 Flash-Lite padrão, Groq, OpenRouter, Mistral, GitHub Models), chaveamento seguro no Credential Manager do Windows, orçamento semanal persistido e worker local descartável `orion-llama.exe` (Job Object com teto estrito de 30% da RAM física).
5. **Agente e Políticas de Execução (M1 / F04):** Loop de execução com classes de risco fixas, fail-closed para argumentos truncados, proteção de dados externos como não-instrução e modo autônomo com barreira de senha.
6. **Chat e Mensagens (M1 / F05):** Streaming de texto em tempo real, renderização de Markdown, diagramas Mermaid, fórmulas matemáticas LaTeX em KaTeX, blocos de código com cópia atômica, anexos de documentos e versionamento local de artefatos.
7. **Integração com o Vault Obsidian (M1 / F06):** Escrita atômica em `.md` com frontmatter e wikilinks válidos, scanner prévio de credenciais/segredos, detecção de conflitos com propostas preservadas e Git seguro via índices temporários sem poluição de staged.
8. **Configurações Centralizadas (M1 / F07):** 15 seções em modal completo, internacionalização completa Fluent pt-BR/en, painel de métricas operacionais e font manager.
9. **Gerenciamento de Projetos (M1 / F08):** Isolamento total de memórias, instruções específicas por projeto, referências indexadas e herança de modelos.
10. **Painel de Métricas e Auditoria (M1 / F09):** Contadores diários de autorizações, acompanhamento de uso e registro de chamadas externas sem conteúdo.
11. **Instalador, Onboarding e Atualizador (M1 / F10):** `Orion Setup.exe` com constelação procedural animada (60 fps adaptativo), som instrumental cpal, elevação nativa por UAC, pacote esparso MSIX, onboarding de 7 telas/estrelas e atualizador atômico `orion update` com aplicação no fechamento.
12. **Estabilização de Hardware Real (Rodada R1):** Resolução de latência, fallback para adaptadores de CPU sem MSAA, sincronização assíncrona de anexos e diagnóstico preciso de rede.

---

## 2. Checklist Mapeado de Entregas e Pendências (F00 a F10 + R1)

### F00: Fundação, Repositório e Spikes de Viabilidade (Marco M0)
- [x] **F00.01** Criação da árvore Rust em workspace Cargo (`Orion_Rust/`) em repositório privado sob licença de uso pessoal (`LicenseRef-Proprietario`).
- [x] **F00.02** Configuração do workspace com 16 crates especializados: `orion-policy`, `orion-store`, `orion-ai`, `orion-core`, `orion-server`, `orion-app`, `orion-setup`, `orion-updater`, `orion-platform`, `orion-voice`, `orion-vault`, `orion-local`, `orion-llama`, `orion-sky`, `orion-testkit`.
- [x] **F00.03** `rust-toolchain.toml` travado em Rust 1.97.0 (MSVC x86_64), `Cargo.lock` versionado, `iced` fixado estritamente em `0.14.0`, `deny.toml` configurado.
- [x] **F00.04** Pasta `docs/` com arquitetura, ADRs (0001 a 0007), glossário e ferramentas de desenvolvimento.
- [x] **F00.05** Núcleo imutável com trava explícita: `orion-policy` recusa escrita em `REGRAS.md`, personas e no próprio crate.
- [x] **F00.06** `Orion_Rust/README.md` documentando comandos de build CPU/Vulkan e execução no Windows.
- [-] **F00.07** CI contínuo com `cargo deny` e `cargo audit` nos PRs (cancelado pela decisão de 21/10/2026; ADR 0007 — execução manual mantida).
- [-] **F00.08** Harness de testes headless e E2E automáticos do iced (cancelado temporariamente pela pausa de CI).
- [-] **F00.09** Pipeline de snapshots PNG automáticos com diff de imagem (substituído por snapshots manuais `orion-snap`).
- [x] **F00.10** Atualizações de dependências via Dependabot mensal agrupado (`.github/dependabot.yml`).
- [~] **F00.11** Revisão cruzada com templates de PR/Issue. *Pendente do Antônio: branch protection na `main` no GitHub Settings.*
- [-] **F00.12** Harness de evals automáticos de prompt injection (pausado pelo ADR 0007).
- [x] **F00.13** 21 skills de auditoria de segurança (OWASP LLM 2025, Trail of Bits) em `.claude/skills/` e `orion-auditoria`.
- [x] **F00.14** Spike iced: janela, streaming, campo de texto e medição de consumo (tempo de abertura < 1s, < 60 MB RAM).
- [x] **F00.15** Spike SQLite com FTS5 e busca híbrida (validado em `orion-store/examples/bench_busca.rs`).
- [x] **F00.16** Spike de vetor: `sqlite-vec 0.1.9` fixado para compatibilidade MSVC.
- [x] **F00.17** Spike de integração com o Git do vault: `git2` validado para pull ff-only e commit atômico.
- [x] **F00.18** Spike de bandeja e atalhos Windows: `tray-icon` e `global-hotkey` integrados.
- [x] **F00.19** Spike de áudio: captura `cpal`, mono 16 kHz e VAD por energia funcional.
- [x] **F00.20** Spike de Wake Word: engine local `oww-rs` com modelo sintético candidato.
- [x] **F00.21** Spike STT: `whisper-rs` com aceleração CPU e Vulkan.
- [x] **F00.22** Spike TTS: `edge-tts` com streaming de áudio nativo.
- [x] **F00.23** Spike de Prompt Injection: ModernBERT multilíngue selecionado sobre Shield e DeBERTa.
- [x] **F00.24** Spike de Scanner de Segredos: regex para cartões (Luhn), CPF com dígito verificador, PIX, chaves AWS/GitHub/Google.
- [x] **F00.25** Spike de Worker LLM: Job Object do Windows limitando memória do subprocesso a 30% da RAM.
- [x] **F00.26** Spike de Embeddings: BM25 + LSA mantido como base estável até testes com banco real.
- [x] **F00.27** Spike de Leitura Web: substituição do sidecar Python por Readability em Rust (`dom_smoothie` + `htmd`).
- [x] **F00.28** Navegador guiado em Rust puro via CDP (`chromiumoxide`) em instâncias efêmeras do Edge/Chrome.
- [x] **F00.29** Auditoria de termos de uso de provedores gratuitos concluída (`docs/ORION.md#termos-dos-provedores`).
- [ ] **F00.30** Linha de base real de métricas no hardware do Antônio (latência, render, CPU).

---

### F01: Janela, Tema e Base da Interface (iced)
- [x] **F01.01** Janela sem moldura nativa com barra superior personalizada de 40 px, controles Minimizar, Maximizar e Fechar com áreas de toque acessíveis.
- [x] **F01.02** Tema único Grafite neutro escuro (`#0C0E13` background, `#14171F` superfícies, `#1E2330` bordas, `#2A3142` hover).
- [x] **F01.03** Escala tipográfica padronizada em `theme.rs` (base 14 px, título 24 px, subtítulo 18 px, legendas 11 px, código em `Geist Mono`).
- [x] **F01.04** Cantos arredondados padronizados: botões e cards com raio de 10 px a 14 px, modais com 16 px.
- [~] **F01.05** Efeito Mica no Windows 11 via `window-vibrancy`. *Pendente de teste e ativação em máquina física com Windows 11.* *Código na branch `claude/kind-bohr-j6hi1g`; compila (para o Windows só até a checagem de tipos, sem rodar). **Sem aceite na máquina real.** Mica pelo DWM (`DWMWA_SYSTEMBACKDROP_TYPE`) com a janela transparente só em GPU real; a barra lateral fica translúcida quando ativo; `ORION_MICA=0` desliga. Sem `window-vibrancy`. Falta ver no Windows 11 (22H2+).*
- [~] **F01.06** Instância única comprovada no Windows: trava via arquivo `.lock` e ativação da janela existente via named pipe / evento DWM. *Código na branch `claude/kind-bohr-j6hi1g`; compila (para o Windows só até a checagem de tipos, sem rodar). **Sem aceite na máquina real.** Instância única já usava trava de arquivo; agora a segunda cópia chama `AllowSetForegroundWindow` para a primeira conseguir trazer a janela para a frente (sem isso o Windows só pisca a barra de tarefas).*
- [x] **F01.07** Zoom e escala de interface: atalhos `Ctrl +`, `Ctrl -` e `Ctrl 0`, persistência automática em `interface.txt`.
- [x] **F01.08** Toasts discretos no canto inferior direito para notificações de sucesso/erro (cópia de código, salvamento).
- [x] **F01.09** Barra lateral retrátil (toggle `Ctrl+B`) com ícones para Início, Chat, Memória, Projetos, Rotinas e Conhecimento.
- [x] **F01.10** Rodapé da barra lateral: avatar de 32 px com iniciais do perfil, nome do usuário, computador local e botão direto de configurações.
- [x] **F01.11** Remoção definitiva da tela Resultados da navegação lateral (dados mantidos no banco e via rota `/resultados`).
- [x] **F01.12** Seção Fontes removida da barra lateral e restrita a Configurações > Fontes.
- [x] **F01.13** Painel de Métricas movido da navegação principal para dentro do modal Configurações > Painel.
- [x] **F01.21** Paleta de comandos flutuante (`Ctrl+K`): busca fuzzy de comandos de sistema, navegação direta com prefixo `>`.
- [x] **F01.22** Gerenciador de atalhos em Configurações > Atalhos: remapeamento de `Ctrl+K`, `Ctrl+Shift+O`, `Ctrl+B`, `Ctrl+,`, validação de conflitos, bloqueio de teclas reservadas (Enter, Esc, setas) e gravação atômica em `atalhos.txt`.
- [x] **F01.23** Navegação direta por comando de barra: `/config <seção>` com auto-complete e descrições internacionalizadas via Fluent.
- [x] **F01.24** Lista de Projetos Recentes exibida dinamicamente no topo da tela Início.
- [~] **F01.25** Resolução da faixa branca de renderização reportada em drivers gráficos WARP de CPU. *Código na branch `claude/kind-bohr-j6hi1g`; compila (para o Windows só até a checagem de tipos, sem rodar). **Sem aceite na máquina real.** Estilo da janela pelo DWM em `orion-platform/src/janela.rs`: pincel de fundo da classe, borda, barra de título e cantos na cor do tema, aplicado quando a janela abre. Ataca a causa provável (sobra de 1 px mostrando o fundo branco da classe); falta ver em 100/125/150% e no WARP.*

---

### F02: Dados, Segurança e Login Local
- [x] **F02.01** Autenticação local em Argon2id (19 MiB memória, 2 iterações, 1 thread). Migração transparente de hashes legados PBKDF2 no primeiro login.
- [x] **F02.02** Limpeza de credenciais na memória (`zeroize`) em todas as estruturas que manipulam senhas em claro.
- [x] **F02.03** Banco de dados SQLite criptografado via SQLCipher com derivação de chave de 256 bits (`orion.key`) duplamente embrulhada (senha Argon2id + código de recuperação de 32 caracteres).
- [x] **F02.04** Manutenção periódica de banco: rotina de `VACUUM` semanal executada estritamente durante repouso do sistema, sem expurgo de mensagens históricas, com reconstrução manual de índices FTS5.
- [x] **F02.05** Logs rotacionados diariamente em formato cifrado (`logs/orion-YYYY-MM-DD.log.enc`) com expurgo automático após retenção configurada (padrão: 30 dias).
- [x] **F02.06** Sanitização rigorosa de PII em logs de erro e tabelas de auditoria: máscaras para CPFs, e-mails, números de cartão de crédito (algoritmo de Luhn), telefones e chaves de API.
- [x] **F02.07** Desafio 2FA opcional por código efêmero enviado via Telegram no momento do login.
- [~] **F02.08** Integração nativa com Windows Hello (biometria / PIN) através da API WinRT `UserConsentVerifier`. *Código na branch `claude/kind-bohr-j6hi1g`; compila (para o Windows só até a checagem de tipos, sem rodar). **Sem aceite na máquina real.** `onboarding_hello.rs` agora usa `IUserConsentVerifierInterop` com a janela do Orion como dona (app sem pacote precisa disso para o diálogo aparecer); sem janela cai na chamada simples. Falta testar com leitor biométrico/PIN.*
- [~] **F02.09** Bloqueio automático ao travar a estação (`Win+L`): descarregamento da chave da memória RAM e encerramento seguro de sessões ativas. *Código na branch `claude/kind-bohr-j6hi1g`; compila (para o Windows só até a checagem de tipos, sem rodar). **Sem aceite na máquina real.** A leitura do bloqueio agora usa `WTSSessionInfoEx` (resposta oficial) em vez de só `OpenInputDesktop`, que também falha no prompt do UAC e em Ctrl+Alt+Del e podia apagar a chave sem bloqueio; exige duas leituras seguidas (1 s). Falta testar Win+L de verdade.*
- [ ] **F02.10** Execução assistida do comando de migração `orion db-cifrar` no banco de produção do usuário com backup de integridade prévio.

---

### F03: Gateway de IA, Roteador e Modelos Locais
- [x] **F03.01** Gateway unificado em `orion-ai` com suporte a APIs compatíveis OpenAI, Google Gemini, Groq, Cerebras, OpenRouter, Mistral e NVIDIA NIM.
- [x] **F03.02** Provedor padrão automático configurado para `gemini-3.5-flash-lite` na cota gratuita do Google AI Studio.
- [x] **F03.03** Migração automática de configurações legadas apontando para `gemini-2.5-flash` ou `gemini-3.8-flash`.
- [x] **F03.04** Armazenamento seguro de chaves de API exclusivamente no Credential Manager do Windows (Keyring nativo); o banco guarda apenas identificadores e preferências de catálogo.
- [x] **F03.05** Roteamento semântico por camadas: chat rápido utiliza modelos ultra-leves com esforço de raciocínio reduzido (`reasoning_effort: low`); tarefas pesadas delegam para modelos avançados ou CLIs oficiais.
- [x] **F03.06** Orçamento preventivo persistido no SQLite: teto de 95% da cota semanal do provedor e limite de 20% por tarefa única.
- [x] **F03.07** Avaliação local de respostas (`-1` / `+1`) armazenada no banco para histórico e calibração de respostas, sem telemetria externa para treinamento.
- [x] **F03.08** Catálogo fixo de 8 modelos locais em `orion-local`: modelos GGUF quantizados (Qwen, Phi, SmolLM) e modelos de áudio Whisper.
- [x] **F03.09** Worker local desacoplado `orion-llama.exe`: executável independente embarcando `llama-cpp-2` nativo, sem colisão de símbolos GGML com o Whisper.
- [x] **F03.10** Isolamento de recursos via Windows Job Object: o worker é restringido pelo sistema operacional a utilizar no máximo 30% da memória RAM física disponível.
- [x] **F03.11** Comunicação serializada com o worker via pipes IPC (`stdin`/`stdout`) com envelope JSON estruturado e timeout de segurança de 180 s.
- [~] **F03.12** Homologação de compilação e inferência acelerada por GPU física com backend Vulkan no hardware do usuário.

---

### F04: Agente, Políticas de Segurança e Execução
- [x] **F04.01** Loop de agente autônomo com controle estrito por turno, limites de iterações configuráveis (1 a 100 passos) e cancelamento cooperativo.
- [x] **F04.02** Classes de risco imutáveis em `orion-policy`: Leitura (execução direta), Escrita (execução com auditoria obrigatória), Execução e Destrutiva (aprovação explícita e autenticada obrigatória).
- [x] **F04.03** Cartões de aprovação com exigência de integridade: rejeição obrigatória (fail-closed) para qualquer solicitação cujos argumentos estejam truncados ou ocultos.
- [x] **F04.04** Re-verificação de contexto na consolidação: falas externas ou de terceiros são filtradas e nunca transformadas em fatos permanentes.
- [x] **F04.05** Isolamento estrito de conteúdo externo (`ExternalData`): dados lidos da web, arquivos ou e-mails recebem marcador de contaminação e não podem acionar ferramentas de escrita/execução no mesmo turno sem aval.
- [x] **F04.06** Modo autônomo com proteção por senha: a ativação do modo sem interrupções exige re-digitação da senha mestre do perfil.
- [x] **F04.07** Resumos periódicos consolidados por escopo gerados localmente e com expurgo de tentativas falhas.
- [x] **F04.08** Mensagens fixadas sobrevivem à compactação de contexto e são reapresentadas ao modelo como premissas de trabalho.
- [x] **F04.09** Classificador de injeção de prompt local (ModernBERT) integrado em tempo real antes do envio do prompt ao provedor. *Desde 03/11/2026 o ModernBERT real está ligado (`orion-core/src/injection_onnx.rs`): Horizon-Labs/prompt-injection-guard-small int8 (Apache-2.0), ONNX Runtime em CPU, pesos conferidos por SHA-256 em `<recursos>/injection/` (ou `ORION_INJECTION_MODEL`): `model_quantized.onnx` + `tokenizer.json`. Pontuação = maior entre a heurística e o modelo; texto longo é analisado em janelas de 512 tokens (até 64) e vale a pior; texto maior que isso é recusado (falha fechada); p ≥ 0,5 bloqueia, p ≥ 0,09 avisa. Medido no conjunto do spike (195 frases, escritas à mão, otimista): em 0,5 recall 92,8% e 0% de falso positivo; em 0,09 recall 99% e 1%; ~19 ms por frase em CPU Linux. Sem os pesos instalados o guarda continua na heurística. Falta: instalar os pesos pelo instalador e medir no Windows.*

---

### F05: Chat Completo, Renderização e Artefatos
- [x] **F05.01** Streaming bidirecional de mensagens em tempo real com buffer de tokens suave e sem travamento da renderização da interface.
- [x] **F05.02** Renderizador nativo de Markdown compatível com CommonMark e GFM: suporte a títulos, ênfases, listas, tabelas alinhadas e citações em bloco.
- [x] **F05.03** Blocos de código com destaque de sintaxe, numeração de linhas e botão de cópia atômica para o clipboard do Windows.
- [x] **F05.04** Diagramas Mermaid: renderização direta de fluxogramas em canvas vetorial integrado, sem dependência de browser externo.
- [x] **F05.05** Fórmulas matemáticas em LaTeX renderizadas via KaTeX nativo.
- [x] **F05.06** Suporte a anexos de documentos locais (`.txt`, `.md`, `.pdf` até 6 MB, limite de 8 arquivos por turno) com extração de texto assíncrona.
- [x] **F05.07** Painel lateral retrátil de 4 abas: Contexto Ativo, Arquivos do Projeto, Diferenças (Diff) e Terminal.
- [x] **F05.08** Versionamento de Artefatos no banco SQLite: documentos longos gerados pelo modelo viram artefatos versionados com controle de concorrência e rollback.
- [x] **F05.09** Operações de conversa: renomear título no menu com salvamento por `Enter`, copiar mensagem inteira e arquivamento individual.
- [x] **F05.10** Gerenciador de comandos de prompt personalizados com substituição de argumentos `{{args}}` no compositor.
- [~] **F05.11** Suporte a upload e prévia visual direta de imagens (`.png`, `.jpg`, `.webp`) no chat para modelos multimodais. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). Servidor: `POST /chat/imagens` confere a assinatura (PNG/JPEG/WebP), limite de 10 MB, guarda só na memória e `/chat` aceita `imagens`. App: anexo, miniatura e envio. Não validado na janela real.*
- [~] **F05.12** Suporte a anexos de áudio no chat com envio para transcrição Whisper assíncrona. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). Servidor: `POST /chat/audios` responde na hora e transcreve em segundo plano (Whisper local, ffmpeg para converter; sem Whisper local o áudio só vai ao provedor se você confirmar numa janela de sim/não no app, e refazer a transcrição depois usa só o Whisper local); o texto entra como anexo. App: anexo de áudio com espera de até 10 min. Não validado com áudio real.*

---

### F06: Vault Obsidian e Memória Contínua
- [x] **F06.01** Detecção automática de vaults existentes do Obsidian no disco (`.obsidian/`) ou configuração manual de caminho.
- [x] **F06.02** Parser e validador de notas Markdown: garantia de frontmatter YAML estruturado e integridade de wikilinks (`[[Nota]]`).
- [x] **F06.03** Scanner prévio de credenciais com recusa fail-closed: notas que contenham chaves de API, senhas ou tokens privados são bloqueadas de gravação automática.
- [x] **F06.04** Gravação atômica via Git plumbing (`hash-object`, `write-tree`, `commit-tree`): commits são criados sobre a `main` sem interferir em alterações `staged` do usuário no terminal.
- [x] **F06.05** Tratamento não-destrutivo de divergências: se uma nota do vault foi editada externamente no Obsidian, o Orion gera uma proposta `- conflito Orion <hash>.md`, preservando a original.
- [x] **F06.06** Sincronização remota defensiva: o `push` só é emitido se o commit pai já estiver na `main` do GitHub; o `pull` só é feito por fast-forward com árvore de trabalho limpa.
- [~] **F06.07** Gravação automática contínua de turnos relevantes no vault como diário de sessão (atualmente requer chamada de rota). *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). Diário de sessão em `03 Recursos/Orion/Memória/` depois de cada resposta, só com `ORION_VAULT_DIARIO=true`; sem commit nem push; atualiza só a nota que o Orion mesmo gravou, e se você a editou a versão nova vira proposta e o diário daquela conversa para.*
- [~] **F06.08** Interface visual integrada no chat para comparação lado a lado de versões conflitantes e mesclagem assistida. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). Rotas `/vault/conflitos*` e tela de comparação em Configurações › Memória: original ao lado da proposta, campo de texto final, descartar ou salvar. Recusa se a original mudou. Não validado na janela real.*

---

### F07: Configurações Completas e Perfil do Usuário
- [x] **F07.01** Modal de Configurações acessível globalmente via `Ctrl+,` ou `/config` com 15 seções organizadas em lista lateral.
- [x] **F07.02** Localização completa via catálogos Fluent (`pt-BR` e `en`) abrangendo todos os rótulos, botões, modais e mensagens de erro do sistema.
- [x] **F07.03** Gestão de modelos e chaves na seção Modelos: cadastro, teste de conectividade e seleção de fallback.
- [x] **F07.04** Gestão de Atalhos de teclado com detecção de colisões e redefinição aos padrões.
- [x] **F07.05** Painel de métricas operacionais embutido na seção Painel: acompanhamento de cotas, status de armazenamento e memória.
- [x] **F07.06** Seção de Fontes tipográficas permitindo personalização de tamanhos de corpo e código.
- [x] **F07.07** Persistência atômica de preferências no arquivo de perfil criptografado.
- [~] **F07.08** Recarga a quente (*hot-reload*) de todas as configurações alteradas sem necessidade de reiniciar o executável `orion.exe`. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). `POST /config/recarregar` + botão em Sistema: aplica na hora provedores/gateway e seus limites diários, guarda de injeção e diário; o limite de resumo da conversa (`ORION_COMPACT_AT`, se já nasceu ligado); o modelo local embutido (`ORION_LOCAL_MODEL*`), os modelos por camada (rápido, pesado, visão) e o resto vêm listados em `exigem_reinicio`. Hoje as demais ~140 opções ainda exigem reiniciar.*

---

### F08: Gestão de Projetos e Isolamento
- [x] **F08.01** Criação básica de projetos via formulário nativo com nome, instruções de contexto e diretório local opcional.
- [x] **F08.02** Isolamento rígido de contexto: memórias, fatos consolidados e documentos de um projeto não são expostos em outros projetos nem na memória pessoal geral.
- [x] **F08.03** Configurações específicas por projeto: definição de endpoint de modelo preferencial e número máximo de passos por turno.
- [x] **F08.04** Associação de até 8 documentos de referência por projeto, relidos automaticamente como premissas em novos chats.
- [x] **F08.05** Arquivamento de conversas vinculado ao projeto com histórico de restauração.
- [~] **F08.06** Criação automática da nota raiz do projeto no vault (`01 Projetos/<Nome>/<Nome>.md`) no momento da criação do projeto. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). `POST /projects` cria `01 Projetos/<Nome>/<Nome>.md` (nunca sobrescreve; falha vira aviso na resposta); `GET /projects` traz `vault_note` e o cartão do projeto mostra a etiqueta "Nota no vault".*
- [~] **F08.07** Clonagem automática de repositórios remotos do GitHub ao criar projeto associado a uma URL Git. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). `POST /projects` aceita `git_url` (só `https://github.com/<dono>/<repo>` público): clone raso em `<dados>/projetos/`, sem hooks, sem credencial, bloqueado no pânico e registrado em `external_calls`. A tela de criar projeto tem o campo da URL (cena `84-projeto-novo` do `orion-snap`, só renderizada no Linux).*

---

### F09: Painel de Controle, Métricas e Auditoria
- [x] **F09.01** Agregação local diária de eventos operacionais: total de turnos, ferramentas executadas, arquivos modificados e chamadas de rede.
- [x] **F09.02** Auditoria persistida em SQLite: tabela de auditoria registrando autorizações concedidas e negadas sem vazamento de segredos.
- [x] **F09.03** Tabela `external_calls` registrando métricas de chamadas a provedores (latência, bytes enviados/recebidos, HTTP status) sem armazenar payloads sensíveis.
- [~] **F09.04** Gráficos nativos em canvas vetorial para consumo semanal e mensal de tokens e cotas. *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). Painel: tokens por dia em 7 e 30 dias (canvas). **Estimado** (bytes ÷ 4): o registro de saídas não guarda tokens.*
- [~] **F09.05** Geração e exportação do relatório consolidado diário "Você Fez" no final do expediente (23:59). *Código na branch `claude/kind-bohr-j6hi1g`, compilado e com a suíte existente verde no Linux, sem testes novos (pausa de 21/10/2026). Job das 23:59 guarda o texto (`orion-core/src/relatorio.rs`); `GET /painel/voce-fez` e `POST /painel/voce-fez/exportar` (grava no vault, sem sobrescrever, um arquivo por dia e por projeto); botão no Painel.*

---

### F10: Instalador, Onboarding, Atualizador e Release
- [x] **F10.01** Instalador nativo `Orion Setup.exe` com janela de tamanho fixo 960×600, cantos arredondados e sem moldura padrão de sistema.
- [x] **F10.02** Renderizador procedural da constelação em `orion-sky`: céu com 60 fps adaptativo, bloom vetorial, linhas de constelação e suporte à opção "Reduzir movimento" do Windows (4 fps).
- [x] **F10.03** Trilha sonora ambiente instrumental gerada via osciladores em `cpal` com fade-out gradual ao fechar a janela.
- [x] **F10.04** Solicitação nativa de elevação UAC (`verb: "runas"`) antes de gravar arquivos em `C:\Program Files\Orion` ou no desinstalador.
- [x] **F10.05** Criação de pacote esparso MSIX com manifesto de identidade do aplicativo para integração moderna com o Windows 11.
- [x] **F10.06** Desinstalador nativo com opções desmarcadas por padrão para remoção de modelos locais e dados, com garantia absoluta de que o vault do Obsidian nunca é tocado.
- [x] **F10.07** Assistente de primeiro uso (Onboarding) em 7 etapas com acendimento progressivo das 7 estrelas de Orion.
- [x] **F10.08** Atualizador de sistema `orion update`: verificação de feeds assinados via Minisign + SHA-256, download em pasta `.staged/` e troca atômica de binários ao encerrar o app.
- [x] **F10.09** Tela de novidades pós-atualização `--whats-new` apresentando changelog formatado com fundo procedural.
- [ ] **F10.10** Homologação física completa no Windows: instalação limpa do pacote release em máquina de teste, primeiro uso completo, atualização e desinstalação.
- [ ] **F10.11** Publicação da primeira release oficial assinada no GitHub Releases com chaves privadas Minisign do Antônio.

---

### Rodada R1: Estabilização de Hardware Real (Windows 10/11)
- [x] **R1.01** Provedores dinâmicos em `meta.providers:configuration`: recarga em tempo real de credenciais recém-adicionadas sem necessidade de reiniciar.
- [x] **R1.02** Otimização de renderização da interface: seleção inteligente entre `wgpu` (GPU física) e `tiny-skia` (emulação por CPU sem MSAA para evitar travamentos em WARP).
- [x] **R1.03** Barra de controles de janela compartilhada uniformemente entre telas iniciais, login, onboarding e janela principal.
- [x] **R1.04** Validação segura de perfil no login inicial com suporte a perfis legados sem migração destrutiva.
- [x] **R1.05** Rotação e mascaramento aprimorado de arquivos de log com botão na UI para abrir pasta local no Explorer.
- [x] **R1.06** Descarte gracioso de recursos gráficos na saída do aplicativo, prevenindo avisos de depuração do DirectX 12 / Vulkan.
- [x] **R1.07** Tela de inicialização (Splash) exibida durante a derivação de chaves criptográficas Argon2id e abertura do banco SQLCipher.
- [x] **R1.08** Redução de carga gráfica no repouso: suspensão total de redesenho (*ticks*) quando a janela está minimizada, em segundo plano ou sem interação.
- [~] **R1.09** Diagnóstico e correção definitiva da borda branca periférica observada em telas com aceleração gráfica WARP. *Código na branch `claude/kind-bohr-j6hi1g`; compila (para o Windows só até a checagem de tipos, sem rodar). **Sem aceite na máquina real.** Mesma correção do F01.25 (`janela.rs`).*
- [x] **R1.10** Prevenção de sessões vazias no chat: a conversa só é persistida no banco após o envio da primeira mensagem.
- [x] **R1.11** Documentação atualizada do pacote de release (`LEIA-ME.txt`) distinguindo versão portátil e instalador assistido.
- [~] **R1.12** Aceite físico dos atalhos globais de teclado (`Ctrl+Alt+Espaço`, `Ctrl+Alt+P`) e ícone de bandeja no Windows.
- [x] **R1.13** Tradução integral da interface para português brasileiro e inglês utilizando Fluent.
- [x] **R1.14** Extração assíncrona de anexos no chat com timeout de 120 s e barreira de contenção contra perda de foco da conversa.
- [~] **R1.15** Medição e homologação do consumo de recursos em repouso no notebook físico (< 1% CPU, < 120 MB RAM).

---

## 3. Especificação Completa de Design e Interface da v1

### 3.1 Tokens de Cores e Estilo Visual (Tema Grafite)
A interface adota a estética minimalista e técnica, inspirada em editores de código modernos e no cliente desktop do Claude, mantendo a identidade visual astronômica do Orion.

| Token | Valor Hex | Aplicação no Sistema |
|---|---|---|
| `bg-primary` | `#0C0E13` | Fundo principal da janela, áreas externas de modais |
| `bg-surface` | `#14171F` | Superfície da barra lateral, cards, cabeçalhos de tabela |
| `bg-elevated` | `#1A1E29` | Modais flutuantes, popovers, balões de mensagem do Orion |
| `bg-user-msg` | `#222838` | Balões de mensagem enviados pelo usuário |
| `border-subtle` | `#1E2330` | Divisórias estruturais, separadores de abas, contorno de inputs |
| `border-focus` | `#3B82F6` | Anel de foco acessível em campos de texto, bordas de seleção ativa |
| `text-primary` | `#F3F4F6` | Títulos, corpo de mensagens, rótulos principais |
| `text-secondary` | `#9CA3AF` | Metadados, subtítulos, legendas, texto auxiliar |
| `text-muted` | `#6B7280` | Placeholders, timestamps, rodapés |
| `accent-rigel` | `#60A5FA` | Azul estelar para ações primárias, links, switches ligados |
| `accent-betelgeuse` | `#F97316` | Âmbar para alertas, avisos de cota atingida, aprovações pendentes |
| `accent-danger` | `#EF4444` | Ações destrutivas, erros de execução, botão de pânico |

### 3.2 Topografia e Fontes
- **Família de Texto Principal:** `Geist` (ou fallback sem serifa do sistema: `Segoe UI`, `SF Pro Display`).
- **Família de Código e Terminal:** `Geist Mono` (ou fallback monoespaçado: `Consolas`, `Cascadia Code`).
- **Família Editorial/Destaque:** `Newsreader` para citações clássicas e reflexões da persona.
- **Tamanhos e Pesos:**
  - `Hero / Título de Página:` 24 px, peso 600 (Semibold), line-height 32 px.
  - `Seção / Cabeçalho:` 18 px, peso 600, line-height 24 px.
  - `Corpo / Mensagens:` 14 px, peso 400 (Regular), line-height 20 px.
  - `Legendas / Badges:` 11 px, peso 500 (Medium), line-height 14 px.

### 3.3 Componentes Estruturais da v1
1. **Janela e Topbar:**
   - Altura fixa de 40 px, sem borda de SO. Contém o ícone estilizado do Orion à esquerda, título da conversa atual ao centro (truncado em 48 caracteres com tooltip) e controles de janela à direita (minimizar, restaurar/maximizar, fechar).
2. **Barra Lateral Retrátil (Sidebar):**
   - Largura expandida de 240 px, largura recolhida de 56 px. Botão no topo para recolher (`Ctrl+B`).
   - Lista vertical de itens com ícones SVG vetoriais e rótulos internacionalizados.
   - Badge numérico indicador de aprovações pendentes em laranja Betelgeuse.
3. **Área de Chat e Compositor:**
   - Lista virtualizada de mensagens rolando suavemente, mantendo histórico recente em memória e carregamento sob demanda ao subir a rolagem.
   - Campo de entrada com auto-crescimento vertical de 40 px até 180 px.
   - Botões de anexo, modo de raciocínio, seleção de projeto e botão de envio atômico.
4. **Painel Lateral Contextual (Direita):**
   - Largura fixa de 340 px com 4 abas: *Contexto*, *Arquivos*, *Diff* e *Terminal*. O botão de fechar oculta o painel, expandindo a área do chat.
5. **Grafo da Memória Orgânico 2D:**
   - Renderização via `canvas` vetorial do iced utilizando layout de forças multiescala. Nós representam notas do vault e fatos; arestas representam wikilinks e relações causais. Filtro rápido de vizinhança para 1 ou 2 saltos.

---

## 4. Especificação do Instalador e Atualizador (v1)

### 4.1 Janela e Comportamento
- Janela de dimensões estritas **960 × 600 px**, centralizada na tela no primeiro disparo, sem suporte a redimensionamento para garantir integridade visual quadro a quadro.
- Som ambiente executado através de 4 osciladores em síntese senoidal pura com filtro passa-baixas em 900 Hz, volume fixado em `0.028` para sensação imersiva suave, sem botão de interrupção (especificação original).
- Constelação de Orion desenhada em tempo real: estrelas centrais Betelgeuse, Bellatrix, Saiph, Rigel e o Cinturão (Alnitak, Alnilam, Mintaka) calculadas com dispersão de brilho (*bloom*).

### 4.2 Fluxo de Instalação em 5 Etapas
```
[1. Boas-vindas e Checagem] ─► [2. Seleção de Pastas] ─► [3. Seleção de Modelos] ─► [4. Opções do Sistema] ─► [5. Instalação e Conclusão]
```
1. **Etapa 1: Boas-vindas:** Detecção do sistema (Windows 10/11 x64), verificação de memória RAM instalada, placa gráfica disponível e espaço livre nos discos.
2. **Etapa 2: Pastas:** Sugestão de instalação em `C:\Program Files\Orion` (requer UAC) e seleção do diretório de armazenamento de modelos locais (sugerindo o disco com maior espaço livre).
3. **Etapa 3: Modelos Locais:** Apresentação de cartões dos modelos do catálogo (SmolLM, Qwen, Whisper) com indicação "Recomendado para o seu PC". Modelos iniciam desmarcados por padrão.
4. **Etapa 4: Opções do Sistema:** Caixas de marcação para: *Iniciar junto com o Windows*, *Criar atalho no Menu Iniciar* e *Registrar manipulador de protocolo orion://*.
5. **Etapa 5: Execução da Instalação:**
   - Elevação prévia de privilégios via UAC.
   - Cópia dos executáveis (`orion.exe`, `orion-llama.exe`).
   - Registro de Desinstalação no Painel de Controle do Windows (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Orion`).
   - Registro do pacote esparso MSIX para suporte a notificações nativas.
   - Conclusão com acendimento total da constelação e botão "Abrir Orion".

### 4.3 Desinstalador
- Disparado via `Orion Setup.exe --uninstall "<pasta>"`.
- Apresenta janela dedicada com 3 opções claras:
  - `[x]` Remover executáveis e arquivos de sistema do Orion (obrigatório).
  - `[ ]` Remover modelos de IA locais baixados (opcional, desmarcado por padrão).
  - `[ ]` Remover banco de dados e logs (opcional, desmarcado por padrão).
- **Regra Imutável:** O diretório do Vault do Obsidian **NUNCA** é tocado pelo desinstalador, sob nenhuma circunstância.

---

## 5. Guia Passo a Passo de Implementação para os Itens Pendentes da v1

Para cada uma das pendências mapeadas para o lançamento da v1, este guia define a arquitetura, arquivos envolvidos, estruturas de código, lógica de execução e critérios de validação.

---

### Passo 1: Aceite Físico do Windows, UAC e Instalação Limpa (F10.10, R1.12, F01.06)
- **Objetivo:** Validar a instalação, elevação de UAC, persistência de atalhos e inicialização única em um ambiente Windows 10/11 limpo.
- **Crates e Arquivos Afetados:**
  - `crates/orion-setup/src/elevation.rs`
  - `crates/orion-setup/src/register.rs`
  - `crates/orion-platform/src/windows.rs`
  - `crates/orion-server/src/appmode.rs`
- **Passo a Passo de Implementação:**
  1. *Elevação de UAC:* Em `elevation.rs`, garantir que a chamada a `ShellExecuteExW` com verbo `runas` preserve integralmente o diretório atual de trabalho e argumentos passados com caracteres Unicode. Se o usuário recusar o prompt UAC, capturar o erro `ERROR_CANCELLED (1223)` e exibir mensagem amigável sem fechar bruscamente o instalador.
  2. *Instância Única:* Em `appmode.rs`, criar um mutex nomeado global ou arquivo de trava `%APPDATA%\Orion\orion.lock`. Na inicialização, se a trava já existir e o processo estiver vivo, emitir mensagem através de Named Pipe ou evento Win32 (`RegisterWindowMessageW("ORION_SHOW_WINDOW")`) para restaurar o foco da janela existente e encerrar o segundo processo imediatamente com código `0`.
  3. *Atalhos e Registro:* Em `register.rs`, validar se a criação do atalho `.lnk` no Menu Iniciar (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Orion.lnk`) via interface COM `IShellLinkW` define corretamente o ícone e a descrição sem dependências externas.
- **Critério de Aceite:**
  - Rodar o instalador sem privilégios de administrador em máquina real; o Windows deve exibir o diálogo de confirmação UAC.
  - Tentar abrir o `orion.exe` duas vezes seguidas; a primeira janela deve vir para o primeiro plano e nenhuma segunda instância deve permanecer na memória.

---

### Passo 2: Diagnóstico e Eliminação da Faixa Branca de Janela (F01.25, R1.09)
- **Objetivo:** Eliminar a borda branca ou linha artefatada observada no contorno da janela quando executada sob adaptadores de vídeo genéricos ou escala de DPI fracionária.
- **Crates e Arquivos Afetados:**
  - `crates/orion-app/src/window.rs`
  - `crates/orion-app/src/main.rs`
- **Passo a Passo de Implementação:**
  1. Em `window.rs`, inspecionar as configurações passadas para o builder do `iced::window::Settings`:
     ```rust
     iced::window::Settings {
         decorations: false,
         transparent: true,
         resizable: true,
         ..Default::default()
     }
     ```
  2. No Windows com DWM, janelas sem moldura (`decorations: false`) exigem que as margens do cliente DWM sejam estendidas ou que a sombra padrão seja desativada (`undecorated_shadow: false`), caso contrário o Windows renderiza uma borda de 1 px de cor branca nos cantos superiores.
  3. Adicionar em `orion-platform/src/windows.rs` uma chamada explícita para `DwmExtendFrameIntoClientArea` com margens `-1` ou definir o atributo de janela `DWMWA_BORDER_COLOR` para o valor hex `#0C0E13` (preto Grafite).
- **Critério de Aceite:**
  - Abrir a aplicação em uma máquina Windows configurada em 100%, 125% e 150% de escala DPI; nenhum pixel branco deve aparecer ao redor da moldura.

---

### Passo 3: Criação da Nota de Projeto no Vault e Vínculo Git (F08.06, F08.07)
- **Objetivo:** Ao criar um projeto na interface do Orion, criar automaticamente sua estrutura correspondente no vault do Obsidian e vincular o repositório Git local.
- **Crates e Arquivos Afetados:**
  - `crates/orion-core/src/projects.rs`
  - `crates/orion-vault/src/sync.rs`
  - `crates/orion-app/src/views/projects.rs`
- **Passo a Passo de Implementação:**
  1. *Geração da Nota:* Quando `POST /projects` for concluído com sucesso no banco, chamar `VaultManager::create_project_note(nome, instrucoes, pasta_vinculada)`.
  2. *Estrutura da Nota:* A nota deve ser gravada no caminho do vault `01 Projetos/<Nome>/<Nome>.md` com o frontmatter obrigatório:
     ```yaml
     ---
     type: projeto
     status: ativo
     tags: [orion, projeto]
     data: AAAA-MM-DD
     ---
     ```
  3. *Vínculo Git:* Se o projeto possuir uma pasta vinculada que contenha um repositório Git (`.git`), inicializar um watcher leve de branches ou ler o estado do `HEAD` via `git2::Repository::open`.
  4. *Exibição no Front:* Em `views/projects.rs`, renderizar o status da nota do vault com ícone indicando sincronização ativa.
- **Critério de Aceite:**
  - Criar um novo projeto pelo aplicativo; abrir o Obsidian e verificar que a nota `01 Projetos/<Nome>/<Nome>.md` foi criada imediatamente e sem conflitos.

---

### Passo 4: Integração de Anexos Visuais e Multimodais no Chat (F05.11, F05.12)
- **Objetivo:** Permitir o envio de capturas de tela e imagens (`.png`, `.jpg`) diretamente na conversa, com prévia em miniatura e envio aos modelos com capacidade visual.
- **Crates e Arquivos Afetados:**
  - `crates/orion-app/src/views/chat.rs`
  - `crates/orion-core/src/agent.rs`
  - `crates/orion-ai/src/gateway.rs`
- **Passo a Passo de Implementação:**
  1. *Seleção do Arquivo:* No componente de chat, estender o seletor de arquivos para aceitar filtros de imagens (`image/png`, `image/jpeg`).
  2. *Armazenamento Temporário:* Salvar a imagem selecionada em `%APPDATA%\Orion\capturas\chat_<id>.png` e gerar miniatura em memória para exibição acima do campo de entrada.
  3. *Codificação Base64 e Gateway:* No gateway `orion-ai`, formatar a requisição multimodal para o padrão do provedor (Gemini `inlineData` ou OpenAI `image_url` com codificação base64).
  4. *Segurança e Validação:* Confirmar que a imagem não ultrapassa 10 MB e que os bytes correspondem a assinaturas válidas de imagens (magic bytes PNG `89 50 4E 47`, JPEG `FF D8 FF`).
- **Critério de Aceite:**
  - Arrastar ou selecionar uma imagem PNG no chat; a miniatura deve aparecer no compositor e o modelo Gemini 3.5 Flash-Lite deve descrever o conteúdo da imagem com precisão.

---

### Passo 5: Geração de Chaves Minisign e Publicação do Release Assinado (F10.11)
- **Objetivo:** Estabelecer a infraestrutura de assinatura digital criptográfica para o atualizador automático do Orion.
- **Arquivos Afetados:**
  - `.github/workflows/release.yml` *(removido em 03/11/2026 e recriado em 06/11/2026: assina os feeds no job Linux e confere contra o `minisign.pub`; ainda não rodou)*
  - `crates/orion-setup/release/minisign.pub`
  - `crates/orion-updater/src/lib.rs`
- **Passo a Passo de Implementação:**
  1. *Geração das Chaves:* O Antônio deve gerar o par de chaves Minisign localmente em seu terminal seguro:
     ```sh
     minisign -G -p minisign.pub -s minisign.key
     ```
  2. *Publicação da Chave Pública:* Gravar o conteúdo de `minisign.pub` em `crates/orion-setup/release/minisign.pub`.
  3. *Segredos no GitHub:* Cadastrar os segredos no repositório GitHub (`Settings > Secrets and variables > Actions`):
     - `MINISIGN_SECRET_KEY`: Conteúdo da chave privada `minisign.key`.
     - `MINISIGN_PASSWORD`: Senha utilizada para proteger a chave privada.
  4. *Workflow de Release:* No `.github/workflows/release.yml`, garantir que após a compilação do executável `orion.exe` e `orion-llama.exe`, o Minisign seja invocado para assinar os arquivos e gerar o manifesto assinado `latest-cpu.json.minisig`.
- **Critério de Aceite:**
  - Disparar a tag `v1.0.0`; o release deve conter os binários, as assinaturas `.minisig` e o atualizador `orion update --check` deve validar o feed com sucesso.

---

### Passo 6: Integração de Autenticação com Windows Hello (F02.08)
- **Objetivo:** Permitir o desbloqueio rápido do aplicativo usando leitor de impressão digital ou reconhecimento facial do Windows Hello em hardware compatível.
- **Crates e Arquivos Afetados:**
  - `crates/orion-platform/src/windows/hello.rs`
  - `crates/orion-app/src/views/login.rs`
  - `crates/orion-core/src/auth.rs`
- **Passo a Passo de Implementação:**
  1. *Checagem de Disponibilidade:* Em `hello.rs`, invocar assincronamente a API WinRT:
     ```rust
     windows::Security::Credentials::UI::UserConsentVerifier::CheckAvailabilityAsync()
     ```
  2. *Solicitação de Consentimento:* Se o status retornado for `UserConsentVerifierAvailability::Available`, exibir o botão "Entrar com Windows Hello" na tela de login.
  3. *Liberação da Chave no Cofre:* Ao clicar no botão, disparar `RequestVerificationAsync("Desbloquear Orion")`. Em caso de sucesso (`UserConsentVerificationResult::Verified`), recuperar a senha mestra ou chave embrulhada salva no Windows Credential Manager vinculada ao usuário verificado e inicializar o banco de dados.
- **Critério de Aceite:**
  - Em um notebook com sensor biométrico, clicar no botão de biometria; o diálogo oficial do Windows Hello deve surgir e liberar a interface após toque do dedo.

---

## 6. Critérios Finais de Aceite da Versão 1.0 (Checklist de Homologação)

Antes de declarar a v1 pronta para uso pessoal diário, os seguintes 12 testes integrados devem passar sem nenhuma ressalva no computador do Antônio:

- [ ] **T01 — Instalação Limpa com UAC:** O `Orion Setup.exe` roda em máquina Windows sem instalação prévia, solicita elevação UAC, exibe o céu animado com som ambiente, copia os arquivos para `C:\Program Files\Orion` e cria os atalhos no Menu Iniciar.
- [ ] **T02 — Onboarding em 7 Etapas:** O assistente de primeiro uso guia a criação de senha em Argon2id, detecta o vault do Obsidian, configura a chave do Google AI Studio e gera o backup inicial.
- [ ] **T03 — Primeiro Diálogo Real no Chat:** Envio de mensagem ("Olá Orion") respondido com streaming suave pelo `gemini-3.5-flash-lite`, exibindo formatação Markdown correta e latência de primeiro token inferior a 1,5 s.
- [ ] **T04 — Anexo e Leitura de Documento:** Envio de arquivo PDF de 2 MB no chat com extração de texto bem-sucedida e resposta do modelo baseada nas premissas do documento.
- [ ] **T05 — Aprovação e Segurança de Execução:** Solicitação de comando que acione ferramenta de execução ou escrita; o sistema exibe o cartão de aprovação com argumentos completos, aguardando clique explícito no botão Aprovar.
- [ ] **T06 — Gravação Defensiva no Vault:** Solicitação de gravação de nota no vault; o arquivo é criado em `01 Projetos/Orion/` com frontmatter correto, sem vazar segredos e sincronizado via Git sem alterar staged do usuário.
- [ ] **T07 — Navegação e Atalhos:** Alternância entre janelas usando `Ctrl+B` (barra lateral), `Ctrl+K` (paleta), navegação direta por `/config atalhos` e zoom via `Ctrl+` e `Ctrl-`.
- [ ] **T08 — Criptografia e Bloqueio de Sessão:** Trava do Windows via `Win+L`; o aplicativo esconde dados da memória e exige senha/Hello ao retornar.
- [ ] **T09 — Estabilidade do Worker Local:** Acionamento de tarefa com modelo local; o processo `orion-llama.exe` executa dentro do limite de 30% da memória RAM física e é finalizado sem vazamento de processos no Gerenciador de Tarefas.
- [ ] **T10 — Execução em Segundo Plano e Bandeja:** Fechamento da janela pelo "X" esconde o aplicativo na bandeja do sistema; clique duplo no ícone restaura a janela instantaneamente.
- [ ] **T11 — Atualização Automática Silenciosa:** Simulação de novo feed assinado; o app baixa o binário para `.staged/` e realiza a troca atômica no fechamento.
- [ ] **T12 — Desinstalação Sem Perda de Dados:** Execução do desinstalador remove os binários do aplicativo e registros de sistema, preservando integralmente o diretório do Obsidian.


<a id="melhorias-pos-v1"></a>

# Orion — Melhorias e Roadmap Pós-v1 (v1.1 a v2.0+)

> **Documento Canônico de Melhorias Pós-v1.** Reúne, consolida e detalha o planejamento arquitetural, as especificações técnicas, os checklists e os passos detalhados de implementação para todas as funcionalidades pós-lançamento da v1 do Orion (Marcos M2 a M9 / Fases F11 a F27).
>
> **Origens consolidadas:** `ORION_PLANO_IMPLEMENTACAO.md` (F11–F27), `ORION_PLANEJAMENTO_ARQUITETURA.md` (seções de efeitos visuais, grafo 3D e integrações avançadas) e `ORION_REFERENCIAS_PESQUISA.md` (catálogo de referências técnicas, crates e modelos do Hugging Face).
> **Documentos estruturais complementares:** [ORION.md](ORION.md) (estado canônico), [ARQUITETURA.md](ARQUITETURA.md) (arquitetura e contratos), [REGRAS.md](REGRAS.md) (políticas imutáveis de segurança), [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md) (histórico de referência) e [ORION_MELHORIAS_PRE_V1.md](ORION.md#melhorias-pre-v1) (fundações e lançamento v1).
>
> **Convenção de Status:**
> - `[x]` **Concluído / Prototipado com Sucesso:** funcionalidade ou backend adiantado implementado no código.
> - `[~]` **Parcial / Backend Entregue:** componentes estruturais ou de banco presentes, mas dependentes da interface nativa, de hardware especializado ou de serviços externos reais.
> - `[ ]` **Pendente no Roadmap:** especificado, com arquitetura mapeada, aguardando início após a conclusão e estabilização da v1.

---

## 1. Visão Geral dos Marcos Pós-v1 (M2 a M9)

A evolução pós-v1 transforma o Orion de um assistente de desktop focado em produtividade local para um centro de operações pessoal e proativo, unindo computador, ambiente físico, canais remotos e automelhoria contínua.

```
M1 (v1 Base) ──► M2 (Trabalho & Código: F11-F13)
             ──► M3 (Canais Remotos: F14 Telegram & WoL)
             ──► M4 (Voz Nativa & Áudio: F15)
             ──► M5 (Visualização Espacial: F16 Grafo 3D & F17 Efeitos wgpu)
             ──► M6 (Percepção Física: F18 Câmera & Visão Contínua)
             ──► M7 (Ecossistema: F19 MCP Avançado, WASM & Extensões)
             ──► M8 (Integrações de Vida: F20-F25 Memória de Tela, Web, Casa, Finanças, Estudo)
             ──► M9 (Fechamento: F26 Automelhoria & F27 Release 2.0 / Portabilidade macOS)
```

| Marco | Fases | Foco Principal | Saída Esperada |
|---|---|---|---|
| **M2** | F11 a F13 | Trabalho, Ferramentas de Código e Controle | Terminal ConPTY nativo, visualizador de diff em bloco, agendador em linguagem natural e orçamento integrado de CLIs oficiais. |
| **M3** | F14 | Canal Remoto Telegram e Acesso Externo | Controle remoto seguro do PC pelo Telegram, aprovações fora de banda no celular e acionamento por Wake-on-LAN. |
| **M4** | F15 | Voz Completa e Sentidos Acústicos | Detecção contínua da palavra de ativação "Orion", Silero VAD, cancelamento de eco acústico (AEC3), barge-in suave e podcast matinal. |
| **M5** | F16 e F17 | Grafo 3D da Memória e Shaders | Visualização tridimensional da memória via `wgpu` e compute shaders (Barnes-Hut), efeitos de bloom e blur de vidro em WGSL. |
| **M6** | F18 | Câmera, Presença e Visão Espacial | Detecção em tempo real via YOLO ONNX local, biometria facial clássica Haar/LBPH, rastreamento "Onde deixei meus objetos?". |
| **M7** | F19 | Extensões, WASM e Plataforma MCP | Sandboxing de plugins via Wasmtime Component Model, suporte completo ao protocolo MCP, interface gráfica para MCP Apps e conector Claude Code. |
| **M8** | F20 a F25 | Sentidos de Sistema, Web, Casa e Vida | Memória visual de tela com OCR Windows Media, pesquisa web autônoma profunda, integração residencial Alexa/Home Assistant, finanças OFX/CSV e motor de estudo FSRS. |
| **M9** | F26 e F27 | Automelhoria, Auditoria e Multiplataforma | Fila de automelhoria autônoma do Orion, auditoria final de segurança estrita e portabilidade para macOS. |

---

## 2. Checklist Detalhado das Fases Pós-v1 (F11 a F27)

### F11: Ferramentas Avançadas de Código e Terminal (Marco M2)
- [~] **F11.01** Ferramentas de shell, Git e processos já portadas em `orion-core/src/tools/`.
- [~] **F11.02** Terminal ao vivo no painel do chat (aba Terminal › Abrir PowerShell ao vivo): PowerShell num pseudo-console ConPTY (`orion-term`, `portable-pty`), tela ANSI com cores, cursor, rolagem e tamanho que acompanha o painel (`vt100`, `orion-main/src/term.rs`), teclas e colar (Ctrl+V) indo direto ao shell. Abrir pede confirmação na janela (dispensada sob a autorização persistente); recusado com pasta bloqueada; pânico e Ferramentas do computador desligadas fecham na hora; fechar a janela fecha o shell. Regra nova no REGRAS.md em PR separado. Testes de pty no Linux; **falta o aceite no Windows** (`dir`, `cargo --version`, `npm init` respondendo no meio, cores, redimensionar).
- [~] **F11.03** Visualizador de diferenças de código (*diff viewer*) com navegação por blocos modificados e botões de aceite parcial. Feito na aba Diff do painel do chat (`orion-core/src/blocos.rs`, rota `POST /approvals/:id/decide-blocks`, `orion-main/src/extras.rs`); compila e passa no Linux, falta o aceite no WebView2 do Windows.
- [~] **F11.04** Painel de navegação na árvore de arquivos do projeto com filtro dinâmico de `.gitignore`. **16/12/2026:** a aba Arquivos do painel do chat pede `arvore {conv,open,q,ignored}` e o núcleo (`orion-server/src/file_tree.rs`, crate `ignore`) relê a cada pedido o `.gitignore` do projeto, os de subpastas, o `.git/info/exclude`, a exclusão global do Git e os `.ignore`; sem `.gitignore` nem repositório, esconde só pastas geradas (`target`, `node_modules`, `.venv`, `__pycache__`, `dist`). `.git` e links simbólicos nunca aparecem e nenhum arquivo é aberto (só nomes). Pastas começam fechadas e cada uma abre sem limite de profundidade (teto de 2000 itens); o filtro busca pelo caminho em todo o projeto (até 300 resultados, com as pastas até eles); "Ignorados" mostra, esmaecido, o que o `.gitignore` esconde; ↻ lê a pasta de novo. Testes no Linux; falta o aceite na janela do Windows.
- [~] **F11.05** Integração bidirecional com GitHub: listagem de pull requests, visualização de status de CI e comentários em linhas de código. *16/12/2026:* aba GitHub no painel do chat (`orion-core/src/github.rs`, `orion-server/src/rotas/github.rs`, `orion-main/src/github.rs`): PRs abertos do `origin` do projeto com CI, checks, diff numerado e conversas por linha; comentário novo por clique na linha e resposta, só com token (D06). Testes contra servidor local; falta o aceite no Windows com o GitHub real. Não é ferramenta do modelo; dar ao agente a leitura de PRs exige registrar a classe no REGRAS.md em PR separado.
- [~] **F11.06** Revisão cruzada assistida: o Orion gera relatórios de segurança e boas práticas antes de cada commit. Feito em 16/12/2026: `orion-core/src/commit_review.rs` revisa localmente, sem rede e sem modelo, o diff que o commit leva (preparado; rastreado com `-a` ou caminhos; com arquivos novos quando o mesmo comando roda `git add`). Achados em três níveis: crítico (segredo, `.env`, chave, `orion.db`), alto (SQL interpolado, TLS desligado, shell com texto, `eval`, HTML sem escapar, `unsafe` sem `SAFETY`, `todo!`, conflito, arquivo grande) e aviso (`unwrap`, `panic!`, `dbg!`, `#[allow]`, `console.log`, TODO, `http://`). O relatório nunca repete o segredo nem mostra linha de arquivo sensível. `executar_comando` com `git commit` revisa antes: o resultado vai no cartão de aprovação (chat e página Aprovações) e, com autorização persistente, achado crítico força o cartão. `consultar_git_projeto` ganhou a operação `revisao` (mesma classe de leitura, mesma raiz segura). Falta: aceite no Windows; commit feito fora do Orion (VS Code, terminal) não passa pela revisão, um hook `pre-commit` fica para depois; revisão por modelo (enviar o diff a um provedor) não entrou.
- [ ] **F11.07** Extensão leve para VS Code conectada ao núcleo via stdio/loopback seguro.

---

### F12: Rotinas em Segundo Plano, Automações e Nuvem (Marco M2)
- [~] **F12.01** Motores de agendamento e automação já portados em `orion-core/src/jobs.rs` e `rotinas.rs`.
- [~] **F12.02** Integração com CLIs em nuvem (Claude Code, OpenAI Codex) via subprocessos em `orion-core/src/nuvem.rs`.
- [x] **F12.03** Parser de agendamento em linguagem natural ("toda terça às 14h", "em 45 minutos"). *17/12/2026:* `agenda_frase::interpretar` passou a entender dias da semana: "toda terça às 14h", "terças e quintas às 18h30", "de segunda a sexta às 8h", "dias úteis às 7h30", "todo fim de semana às 10h" (repetem) e "sexta às 18h", "quarta que vem às 15h", "terça da semana que vem às 10h" (uma vez). Os dias moram no próprio horário do agendamento diário (`14:00 ter,qui`, `orion_store::ops::dividir_horario`), sem mudar o tipo nem a tabela; `next_run` pula os outros dias e a prévia das 3 próximas mostra as datas. Mês ("todo dia 5", "todo mês") e "semana que vem" sem dia continuam erro claro. Falta o aceite no Windows pelo chat.
- [x] **F12.04** Fila resiliente de tarefas em segundo plano (`/tarefas-bg`) com retentativas exponenciais e persistência contra quedas de energia. *17/12/2026:* esquema v26 (`background_tasks.attempts`, `retry_at`) e `PRAGMA synchronous=FULL` fixado no banco. Tarefa que falha por provedor ou rede volta à fila com espera de 1, 4 e 16 min (`MAX_TENTATIVAS` = 4 execuções); estouro de passos ou de tempo não repete. Tarefa que estava rodando quando o Orion fechou ou caiu recomeça do início ao abrir (antes ficava `interrompida`); é seguro porque ela só lê (REGRAS.md: tarefa em segundo plano só lê e propõe). Sem tentativa sobrando, fica `interrompida`. O aviso final diz quantas tentativas foram. Verificado no Linux com gateway fora do ar e banco reaberto; falta o aceite no Windows (desligar o PC no meio de uma tarefa).
- [ ] **F12.05** Rotina de organização inteligente da pasta Downloads: categorização por tipo e regras declarativas em `regras_downloads.yaml`.
- [~] **F12.06** Monitor de eventos do sistema: observador de pastas locais com gatilhos automáticos para rotinas concedidas. *17/12/2026:* gatilho `{tipo: pasta, valor: "~/Downloads"}` nas rotinas (`orion-core/src/rotinas.rs`, `VigiaPastas`; laço em `orion-server/src/estado.rs::vigia_de_pastas`). A cada 15 s lê só nome, tamanho e data dos arquivos soltos da pasta (sem subpasta, sem link, sem abrir arquivo; ignora ocultos, `~$` e downloads em andamento). A primeira leitura só tira a foto; depois, quando a pasta muda e fica 10 s parada, roda a rotina concedida com origem `pasta`, no máximo uma vez por minuto (o que mudar no meio entra no disparo seguinte). Nada da pasta vira argumento: os passos são os do arquivo. Executor confere concessão, pânico e não perturbe (que segura este gatilho, como horário e palmas). Pasta bloqueada nas Configurações, sumida, link ou com mais de 5000 arquivos não é vigiada e avisa uma vez. O aviso diz só contagens ("2 novos, 1 removido"). Conferido no Linux com teste descartável (pausa da ADR 0007); **falta o aceite no Windows**. Não feito: subpastas e eventos do sistema além de pastas.
- [~] **F12.07** Briefing matinal proativo às 07:00 com resumo de compromissos da agenda, pendências e previsão climática local. *17/12/2026:* o briefing (agenda Google, atrasados, lembretes, agendamentos e tarefas) já existia; ligar o interruptor agora sugere 07:00 (antes 07:30). Entrou a previsão do tempo, opt-in: `ORION_BRIEFING_WEATHER` (Configurações › Conectores e automações › Tempo no briefing) consulta o Open-Meteo para `ORION_WEATHER_CITY` (padrão Marília) e escreve "Agora 24 °C, parcialmente nublado · Máxima 31 °C, mínima 18 °C · Chance de chuva: 40%" a partir dos números e do código do tempo, sem modelo. Vale no briefing dos trabalhos, no `/briefing` do Telegram e no passo `briefing` das rotinas; pânico deixa de fora. Sem resposta em 10 s, a seção some e o resto sai. **Falta o aceite no Windows** (rede real; o ambiente da nuvem não alcança o Open-Meteo).

---

### F13: Orçamento e Telemetria de Uso das Assinaturas Oficiais (Marco M2)
- [x] **F13.01** Tabela SQLite e lógica de cálculo de orçamentos em `orion-ai/src/budget.rs`.
- [~] **F13.02** Leitura e reconciliação oficial do consumo de tokens através das CLIs instaladas (`claude /usage`, `codex /status`). *17/12/2026:* `orion-ai/src/cli_usage.rs`. Claude: a delegação roda `claude -p` com `--output-format stream-json --verbose` e guarda os `rate_limit_event` (fração da janela de 5 h ou da semana e quando renova); a resposta sai do evento `result`. Codex: lê o fim do `rollout-*.jsonl` mais recente em `~/.codex/sessions` (o mesmo retrato do `/status`), a cada minuto no máximo e depois de cada delegação; `ORION_CLI_USAGE_LOGS=0` desliga. Só números são guardados (`budget:oficial`); `auth.json` nunca é aberto. Sem leitura, a tela volta à estimativa em chamadas. Falta o aceite no Windows com as duas assinaturas reais.
- [~] **F13.03** Notificação preventiva ao atingir 80% e 90% da cota semanal estipulada para qualquer provedor. *17/12/2026:* `Budget::alerts`, chamado pelos avisos de cota a cada 5 min (`Custos::alertas`, tipo `cota`): um aviso por nível por janela, com a leitura oficial ou, sem ela, a estimativa local. Só avisa; o uso oficial não bloqueia nada.
- [x] **F13.04** Preempção inteligente de tarefas pesadas: tarefas de segundo plano cedem recursos automaticamente caso o usuário inicie uma conversa interativa. Feito em 17/12/2026 (`orion-core/src/preempcao.rs`): todo turno interativo (chat, voz, palavra de ativação, Telegram, canvas) passa por `Agent::run_interativo` e mantém a conversa "em andamento" até 2 min depois do último turno. Nesse período a fila de tarefas em segundo plano não começa nada novo, as que rodam ficam `pausada` no fim do passo atual (nunca no meio da resposta do modelo nem de uma ferramenta) e voltam a `rodando` sozinhas; o tempo parado não conta no teto de minutos. A pesquisa noturna espera antes de cada assunto e de cada passo (o "rodar agora" não espera) e o resumo das conversas pelo modelo local pula a rodada. Compilado no Linux; **sem testes novos** (pausa de 21/10/2026); falta o aceite no Windows.
- [~] **F13.05** Projeção preditiva de esgotamento de cotas com recomendação de troca dinâmica de modelo. *17/12/2026:* ritmo médio desde o começo da janela (`cli_usage::forecast`, a partir de 1 h de janela): "acaba qui 19/12 14:00" ou "dura até renovar" na tela Uso e no aviso; com 90% ou fim antes de renovar, o aviso sugere a outra assinatura com mais folga (ou o modelo local). Só sugere: a troca continua sendo de quem escolhe a CLI.

---

### F14: Telegram e Controle Remoto Seguro (Marco M3)
- [~] **F14.01** Cliente Telegram baseado em HTTP assíncrono em `orion-core/src/channels/telegram.rs` com lista de IDs restrita (default-deny).
- [~] **F14.02** Envio e recebimento de mensagens de texto, comandos, fotos da câmera e áudio de resposta via voz edge-tts.
- [~] **F14.03** Cartões de aprovação fora de banda com botões *Aprovar* e *Negar* no Telegram.
- [ ] **F14.04** PIN numérico de segurança obrigatório para comandos críticos emitidos pelo Telegram.
- [ ] **F14.05** Protocolo de Wake-on-LAN (WoL) para ligar o computador remotamente através de sinal de rede enviado via rede local / Tailscale.
- [ ] **F14.06** Fila de mensagens bidirecional com tratamento para momentos em que o PC anfitrião estiver em modo de suspensão.

---

### F15: Voz Nativa, Wake Word e Processamento de Áudio (Marco M4)
- [~] **F15.01** Captura e reprodução de áudio de baixa latência em `orion-voice` utilizando `cpal` e reamostragem em tempo real para mono 16 kHz.
- [~] **F15.02** Detector heurístico de duas palmas (`ClapDetector`) com janela configurada entre 150 ms e 700 ms.
- [~] **F15.03** Cancelamento de eco acústico (AEC3) e barge-in ativado por voz: interrupção suave do TTS ao detectar fala do usuário.
- [~] **F15.04** Transcrição local offline com `whisper-rs` (whisper.cpp) com suporte a CPU e GPU Vulkan.
- [ ] **F15.05** Integração de VAD neural via `silero-vad` (ONNX) para segmentação perfeita de voz sem cortes em ambientes ruidosos.
- [ ] **F15.06** Treinamento e homologação do modelo acústico definitivo para a palavra de ativação "Orion", alcançando recall > 95% e falsos positivos < 0,5/hora.
- [ ] **F15.07** Mini barra de voz flutuante (*HUD*) com animação de onda sonora espectral reativa ao microfone.
- [ ] **F15.08** Overlay transparente de legendas em tempo real sobre a tela para traduções ao vivo ou reuniões.
- [ ] **F15.09** Geração do briefing diário em formato de podcast em áudio (síntese TTS encadeada com vinheta instrumental).

---

### F16: Grafo 3D da Memória em wgpu (Marco M5)
- [~] **F16.01** Grafo 2D orgânico multiescala em canvas implementado e estabilizado em `orion-app/src/graph.rs`. *Desde 03/11/2026 o grafo é 3D em CPU (canvas): profundidade por nó, câmera orbital (arrastar), pan (botão direito ou Shift), zoom na roda, perspectiva, estrelas com brilho e névoas por tipo; forma de esfera com contorno e círculos-guia visíveis, simulação de forças 3D ao vivo (repulsão, puxão e distância dos links, força central, fronteira esférica; painel "Forças" com sliders e arrastar nota puxa as vizinhas), núcleo luminoso e órbita lenta (velocidade cai com a distância) que respeita "reduzir movimento". O wgpu (F16.02) segue pendente. Visto só em captura headless Linux; falta ver na janela do Windows e medir o desempenho.*
- [~] **F16.02** Pipeline de renderização 3D nativa sobre `wgpu` com suporte a câmera orbital, rotação, zoom suave e iluminação espacial. *Desde 17/12/2026 o grafo da Memória usa a placa de vídeo pelo WebGPU da WebView2 (mesma API e mesma WGSL do wgpu; a janela é Dioxus, então o crate `wgpu` pediria uma janela nativa por cima da WebView): `orion-inicio/assets/memoria_gpu.js` projeta nós e arestas com a câmera orbital no vertex shader e desenha as estrelas (brilho, disco, miolo, cruz e anel) no fragment shader, com MSAA 4x; a "iluminação" é a mesma profundidade do canvas (brilho e tom caem com a distância), sem luz nova. O canvas 2D fica por cima só com os rótulos. Reserva: sem WebGPU, com adaptador por software, com erro de validação, posição inválida ou dispositivo perdido, o grafo volta sozinho ao canvas 2D (`memoria.js`); Ajustes do grafo tem "Usar a placa de vídeo" para desligar. Visto só em Chrome sem tela com SwiftShader (Linux); falta ver na WebView2 do Windows.*
- [~] **F16.03** Simulação de física de nós em GPU via Compute Shader implementando o algoritmo de árvore Barnes-Hut. *As forças rodam em compute shaders (grade com hash e contagem, soma de prefixo, repulsão nas 27 células vizinhas, molas pela lista de vizinhos, esfera e amortecimento), com as mesmas contas do processador. Desvio: não é Barnes-Hut. A repulsão do Orion tem corte de uma célula (110 unidades) e não tem campo distante, que é o que o Barnes-Hut aproxima; a grade é exata para esse corte e O(n). As posições voltam ao processador (leitura assíncrona) para rótulos, clique e enquadramento. Barnes-Hut só faz sentido se um dia entrar repulsão de longo alcance.*
- [~] **F16.04** Capacidade de renderização com desempenho estável a 60 fps em grafos massivos contendo de 1.000 a 10.000 nós e arestas. *Medido só o lado do processador: com 10.000 notas e ~20.000 ligações o quadro custa ~6 ms de JavaScript (~9 ms com zoom alto e muitos rótulos) num contêiner Linux, contra ~29 ms no canvas 2D. O fps real depende da placa e não foi medido. Para medir no Windows: `cargo run -p orion-inicio -- --tela=memoria --nos=10000` (grafo sintético; `--grafo=cpu` compara com o processador) e abrir Ajustes do grafo, que mostra onde desenha, quadros/s e ms por quadro. No processador, o aquecimento inicial passou a ter teto de 2 s (com 10 mil notas travava ~45 s).*
- [~] **F16.05** Visualização em linha do tempo tridimensional (*Timeline 3D*) mostrando a evolução temporal das memórias e conexões do vault. *Desde 17/12/2026, no grafo atual (`orion-inicio/assets/memoria.js`, canvas): barras com as notas de cada dia acima da régua de data, play que faz o vault crescer dia a dia (régua inteira em ~12 s), anel fino nas notas que nasceram no dia da alça e "+N neste dia"; sem nenhuma data, a régua some. A versão em wgpu fica com a F16.02. Visto só no Linux (JS simulado em Node); falta ver na janela do Windows.*
- [~] **F16.06** Filtros dinâmicos por tipos de nós (Projetos, Fatos, Pessoas, Conceitos, Decisões) com isolamento instantâneo de agrupamentos (*clusters*). *Desde 17/12/2026, sobre os 7 tipos que o grafo já usa (Projeto a Relatório; o grafo do núcleo mapeia fatos, tópicos e conversas neles): cada chip mostra quantas notas o tipo tem até a data da régua, tipo sem nota no vault some dos chips e da legenda, e um clique na legenda isola o tipo e enquadra ("Só Pesquisas" volta aos filtros de antes). Tipos próprios de Pessoas e Decisões não existem nos dados; ficam para quando o núcleo os mandar. Falta ver na janela do Windows.*

---

### F17: Efeitos Visuais Avançados e Shaders (Marco M5)
- [~] **F17.01** Céu estrelado procedural com dispersão luminosa calculado em CPU em `orion-sky`.
- [~] **F17.02** Shaders em WGSL dedicados para pós-processamento gráfico: efeito bloom de alta qualidade nos nós e estrelas. *(17/12/2026: nós do grafo da Memória, WebGPU na WebView2, padrão Sutil; estrelas do céu ficam como estão; sem aceite no Windows)*
- [~] **F17.03** Efeito de desfoque de vidro (*acrylic / frosted glass*) em tempo real sob painéis flutuantes e menus. *(17/12/2026: `backdrop-filter` em todos os menus e painéis flutuantes; sem aceite no Windows)*
- [~] **F17.04** Escalonador dinâmico de qualidade visual: redução automática de efeitos para economizar bateria ao desconectar da tomada. *(17/12/2026: modo Automático; sem aceite num notebook)*

---

### F18: Percepção Visual, Câmera e Visão Espacial (Marco M6)
- [~] **F18.01** Captura de vídeo nativa via `nokhwa` através da Media Foundation do Windows em `orion-core/src/tools/camera.rs`.
- [~] **F18.02** Reconhecimento facial clássico local utilizando cascatas de Haar para detecção e histogramas LBPH para identificação do dono.
- [ ] **F18.03** Runtime de inferência YOLO ONNX conectado de ponta a ponta para identificação contínua de objetos e pessoas em quadros de vídeo.
- [ ] **F18.04** Recurso "Onde eu deixei?": registro histórico de avistamentos de chaves, celular, fones e carteira com timestamp e último local visto.
- [ ] **F18.05** Detecção de presença física: o Orion cumprimenta ao sentar à mesa e pausa notificações/esconde a tela ao se ausentar.
- [ ] **F18.06** Painel de controle de privacidade com lâmpada virtual indicadora do status da webcam e chave física lógica de corte.

---

### F19: Plataforma de Extensões, WASM e MCP Avançado (Marco M7)
- [x] **F19.01** Servidor e cliente MCP proprietários via JSON-RPC em `orion-mcp`.
- [x] **F19.02** Banco de dados com credenciais de leitura com hash, validade, permissões e limitação de taxa (F19.13, F19.14).
- [ ] **F19.03** Sandboxing de plugins utilizando Wasmtime e WebAssembly Component Model (WIT) para execução de código com isolamento rígido de memória.
- [ ] **F19.04** Interface gráfica para *MCP Apps*: renderização segura de interfaces web interativas enviadas por servidores MCP.
- [ ] **F19.05** Tela "Conectores e Extensões" com catálogo curado de servidores MCP (GitHub, Slack, PostgreSQL, Notion, Linear).
- [ ] **F19.06** Registro oficial do Orion como servidor de contexto para ferramentas externas (Claude Code, Zed, Cursor).
- [ ] **F19.07** Extensão de navegador para captura com um clique de páginas e seleção de texto diretamente para o vault.

---

### F20: Memória de Tela, OCR e Inteligência de Trabalho (Marco M8)
- [~] **F20.01** Captura pontual de tela via `xcap` ou APIs nativas do Windows em `orion-core/src/tools/vision.rs`.
- [x] **F20.02** Pipeline de captura contínua e silenciosa da tela (1 quadro a cada 5 segundos) com descarte automático de telas bloqueadas ou janelas privadas. *(17/12/2026: 5 s por padrão e mínimo 5 s, num laço próprio do `jobs.rs`; sem tecla nem mouse desde o quadro anterior, o quadro é pulado; no Windows, tela bloqueada, título, programa e captura são chamadas diretas (`tela_windows.rs`), sem PowerShell, e a imagem fica só na memória; pixels iguais não passam pelo OCR; tela bloqueada, janela sem título, lista de exclusão e janelas privadas (InPrivate, anônima, navegação privativa) ficam fora; texto 95% igual ao anterior é descartado. Falta o teste no Windows real, inclusive o uso de CPU.)*
- [x] **F20.03** Motor de OCR nativo do Windows (`Windows.Media.Ocr`) processando localmente sem enviar imagens para fora. *(17/12/2026: `orion-core/src/tela_windows.rs`, idiomas do perfil do Windows, tela grande lida em blocos do tamanho máximo do motor; sem pacote de idioma cai no tesseract. Falta o teste no Windows real.)*
- [x] **F20.04** Banco de dados criptografado de memória de tela permitindo busca por texto visto no monitor ("qual era aquele gráfico que vi na segunda-feira?"). *(17/12/2026: `screen_log` com FTS5 fica no `orion.db`, cifrado pelo SQLCipher no build de release; o chat busca por `buscar_tela`. Falta o teste no Windows real.)*
- [ ] **F20.05** Recurso "Click to Do": clicar sobre qualquer texto ou imagem na tela para acionar ações inteligentes contextuais.
- [ ] **F20.06** Detecção automática de reuniões ativas (Google Meet, Teams, Zoom) com sugestão de gravação e geração de ata.

---

### F21: Web Avançada e Pesquisa Autônoma Profunda (Marco M8)
- [x] **F21.01** Leitura de páginas em Rust via Readability (`dom_smoothie` + `htmd`) e navegador headless CDP (`chromiumoxide`).
- [ ] **F21.02** Modo de Pesquisa Profunda (*Deep Research*): o Orion navega por múltiplos links de forma autônoma, sintetiza fontes e elabora dossiês temáticos em Markdown.
- [ ] **F21.03** Visualização em tempo real do navegador guiado com painel de progresso da navegação e tomada de notas.
- [ ] **F21.04** Monitores periódicos de páginas web para detecção de alterações (preços, editais, atualizações de documentação).

---

### F22: Ecossistema Multi-Dispositivo, Rede e Automação Residencial (Marco M8)
- [ ] **F22.01** Sincronização segura entre múltiplos computadores do usuário através de rede de malha privada (Tailscale) com criptografia ponta a ponta.
- [ ] **F22.02** Integração com Home Assistant para controle de iluminação, tomadas e sensores do escritório.
- [ ] **F22.03** Habilidade de interação por voz com Amazon Alexa (via skill privada vinculada ao gateway do Orion).
- [ ] **F22.04** Integração com Apple Shortcuts e atalhos rápidos de celular.
- [ ] **F22.05** Integração com Microsoft Phone Link para notificações e respostas a SMS pelo desktop.

---

### F23: Gestão de Vida Pessoal, Google e Finanças Locais (Marco M8)
- [~] **F23.01** Modelos de dados e rotas backend de finanças em `orion-core/src/vida.rs` (tabelas `transactions`, `bills`, `price_watch`).
- [ ] **F23.02** Importação e conciliação automática de extratos bancários em formato OFX e CSV com categorização local via modelo embarcado.
- [ ] **F23.03** Sincronização oficial com Google Calendar via OAuth2 para gestão da agenda diária.
- [ ] **F23.04** Monitor de preços inteligente: rastreamento de produtos com avisos em caso de queda de preço histórica.
- [ ] **F23.05** Diário reflexivo noturno e cápsula do tempo guardados no vault com análise semântica de humor.

---

### F24: Estudo, Conhecimento e Motor de Repetição Espaçada (Marco M8)
- [ ] **F24.01** Implementação do algoritmo FSRS (Free Spaced Repetition Scheduler) para memorização otimizada.
- [ ] **F24.02** Modo Tutor Socrático no chat: o Orion realiza perguntas para fixação de conteúdos a partir das notas do usuário.
- [ ] **F24.03** Geração automática de cartões de estudo (*flashcards*) a partir de arquivos PDF ou notas de pesquisa.
- [ ] **F24.04** Mapeamento automático de lacunas de conhecimento e sugestão de novos tópicos de estudo.

---

### F25: Utilidades do Sistema, Mídia e Manipulação de Documentos (Marco M8)
- [~] **F25.01** Extração de texto de documentos PDF já integrada na v1.
- [x] **F25.02** Ferramenta nativa de compressão e otimização de arquivos PDF sem uso de utilitários externos. Feito em 17/12/2026 (F25.06): `orion-core/src/pdf_compacto.rs` (lopdf) regrava imagens grandes como JPEG 70, reduz as que passam de 2000 px, comprime fluxos soltos, tira objetos sem uso e grava com fluxos de objetos; só grava se ficar menor, nunca sobrescreve e recusa PDF com senha. Falta o aceite no Windows com PDFs reais.
- [x] **F25.03** Conversor de formatos de imagem e documentos (`.docx` para `.pdf`, `.png` para `.webp`). Feito em 17/12/2026 (F25.06): imagem é nativa; documento usa o LibreOffice quando há e, sem ele, o Orion converte o texto (txt, md, csv, docx, xlsx, pdf para txt, html, docx, pdf, pptx, csv e xlsx) e avisa que o layout não vem. No chat, a ferramenta `converter_arquivo` (classe escrita, pasta de destino conferida pela política). Falta o aceite no Windows.
- [x] **F25.06** Documentos e utilitários: Word, Excel e PowerPoint pelo `gerar_documento` (PowerPoint no PR #223) e o conversor acima (17/12/2026).
- [ ] **F25.04** Integração oficial com o cliente desktop do Spotify para controle de reprodução e trilha de foco.
- [ ] **F25.05** Modo de Alto Desempenho / Jogos: suspensão automática de todas as rotinas em segundo plano e liberação de memória RAM ao iniciar jogos.

---

### F26: Motor de Automelhoria Contínua (Marco M9)
- [ ] **F26.01** Fila autônoma de sugestões de melhoria arquitetural e correção de pequenos bugs identificados pelo próprio uso.
- [ ] **F26.02** Criação automatizada de branches e Pull Requests pelo Orion com execução de suíte de testes locais.
- [ ] **F26.03** Interrupção obrigatória de qualquer processo de automelhoria caso o usuário necessite dos recursos da máquina.
- [ ] **F26.04** Auditoria contínua de dependências e sugestão de refatorações de segurança.

---

### F27: Auditoria Final, Documentação e Release 2.0 (Marco M9)
- [ ] **F27.01** Auditoria completa e independente de segurança cobrindo todas as classes de risco do `orion-policy`.
- [ ] **F27.02** Validação de operação 100% offline do sistema sem envio de nenhum byte para fora do computador.
- [ ] **F27.03** Medição rigorosa de latência e consumo de hardware frente aos limites ideais de produto.
- [ ] **F27.04** Empacotamento oficial da versão 2.0 e elaboração das instruções de migração definitiva.
- [ ] **F27.05** Portabilidade e compilação para macOS com geração de instalador `.dmg` assinado e notarizado.

---

## 3. Especificação Passo a Passo para as Principais Implementações Pós-v1

---

### Implementação A: Terminal ConPTY Integrado no Painel (F11.02)
- **Crates e Dependências:** `windows::Win32::System::Console`, `iced_term` ou `portable-pty`.
- **Arquitetura Técnica:**
  1. No Windows, criar um pseudo-console chamando `CreatePseudoConsole` com dimensões calculadas a partir da área do painel lateral da interface.
  2. Inicializar um processo filho (`powershell.exe` ou `cmd.exe`) associando seus handles de entrada e saída aos pipes do pseudo-console.
  3. No crate `orion-app`, instanciar o widget de terminal que consome o fluxo de bytes ANSI emitido pelo processo filho e o converte em glifos renderizados com a fonte `Geist Mono`.
  4. Redimensionamento: ao redimensionar a barra lateral, chamar `ResizePseudoConsole` para sincronizar as colunas e linhas do terminal sem quebra de layout.
- **Critério de Aceite:**
  - Clicar na aba "Terminal" do chat; um prompt do PowerShell deve surgir, responder a comandos (`dir`, `cargo --version`) e exibir cores ANSI sem travar o app.

---

### Implementação B: Grafo 3D em wgpu com Compute Shader Barnes-Hut (F16.02, F16.03)
- **Crates e Dependências:** `wgpu 24.x`, `bytemuck`, `glam` (álgebra linear de vetores).
- **Arquitetura Técnica:**
  1. *Estruturas em Memória GPU:* Criar buffers de armazenamento (*Storage Buffers*) contendo as posições dos nós (`vec3<f32>`), velocidades (`vec3<f32>`) e massa de grau.
  2. *Compute Shader Barnes-Hut:* Em `shaders/barnes_hut.wgsl`, implementar dois passos:
     - Passo 1: Construção paralela do Octree tridimensional a partir das posições dos nós.
     - Passo 2: Cálculo das forças de repulsão eletrostática e atração de mola por grau, aplicando o avanço temporal com amortecimento Euler-Verlet.
  3. *Pipeline de Renderização:* Desenhar nós como esferas instanciadas e arestas como linhas conectadas por coordenadas de nós atualizadas pelo compute shader.
  4. *Interação:* Implementar raycasting do cursor do mouse em coordenadas 3D para destacar o nó sob o cursor e abrir seu painel de detalhes no vault.
- **Critério de Aceite:**
  - Abrir a visualização 3D da Memória com 3.000 nós e 10.000 arestas; a taxa de quadros deve se manter estável a 60 fps em hardware gráfico dedicado.

---

### Implementação C: VAD Neural Silero e Palavra de Ativação "Orion" Final (F15.05, F15.06)
- **Crates e Dependências:** `ort 2.x` (ONNX Runtime nativo com aceleração DirectML/CPU), `cpal`, `rubato`.
- **Arquitetura Técnica:**
  1. *Segmentação Acústica Silero VAD:* Carregar o modelo pré-quantizado `silero_vad.onnx`. Para cada bloco de 512 amostras de áudio (32 ms a 16 kHz), realizar inferência rápida (< 2 ms) para obter a probabilidade de fala humana. Se a probabilidade for > 0,65 por 3 blocos consecutivos, acionar o estado de fala ativa.
  2. *Wake Word "Orion":* Encaminhar o áudio de fala ativa para o buffer circular do `openWakeWord` com o modelo treinado definitivo. Se a pontuação passar do limiar de 0,75, disparar o sinal `Msg::WakeWordDetected`.
  3. *Transição para o Chat:* O app abre imediatamente a interface ou o HUD flutuante, emite um som suave de confirmação e inicia a gravação do comando até que o Silero detecte 800 ms de silêncio contínuo, enviando para o Whisper.
- **Critério de Aceite:**
  - Com música tocando em volume ambiente na sala, pronunciar pausadamente "Orion"; o assistente deve acender a interface sem disparar em palavras foneticamente próximas como "avião" ou "união".

---

### Implementação D: Visão Contínua com YOLO ONNX e Localização de Objetos (F18.03, F18.04)
- **Crates e Dependências:** `nokhwa`, `image`, `ort` (ONNX Runtime), `rusqlite`.
- **Arquitetura Técnica:**
  1. *Captura Otimizada:* O serviço de vigia acorda a cada 10 segundos, captura 1 quadro da webcam em resolução 640×480 e desliga o sensor imediatamente para não manter a luz da câmera acesa continuamente.
  2. *Inferência YOLO:* Passar o tensor normalizado para o modelo `yolo11n.onnx` local. Aplicar Non-Maximum Suppression (NMS) e extrair caixas delimitadoras e classes de interesse: `cell phone`, `keys`, `wallet`, `cup`, `backpack`.
  3. *Persistência Espacial:* Gravar na tabela `object_sightings`:
     ```sql
     INSERT INTO object_sightings (objeto, confianca, x, y, largura, altura, timestamp)
     VALUES (?, ?, ?, ?, ?, ?, ?);
     ```
  4. *Consulta em Linguagem Natural:* Ao perguntar no chat "Onde deixei meu celular?", o agente consulta a tabela de avistamentos e responde: *"Seu celular foi visto pela última vez sobre a mesa, à direita, há 22 minutos (às 15:40)."*
- **Critério de Aceite:**
  - Colocar a carteira em frente à câmera e tirá-la 5 minutos depois; ao perguntar "onde está minha carteira?", o Orion deve indicar com precisão o último horário registrado.

---

### Implementação E: Sandboxing de Plugins com Wasmtime Component Model (F19.03)
- **Crates e Dependências:** `wasmtime 28.x`, `wit-bindgen`.
- **Arquitetura Técnica:**
  1. *Contrato de Interface (WIT):* Definir o arquivo `orion-plugin.wit` especificando as funções exportadas pelo plugin (`executar`, `informar_metadados`) e as importadas do host (`ler_configuracao_especifica`, `log_mascarado`).
  2. *Instanciação Segura:* Carregar o binário `.wasm` do plugin dentro de uma instância isolada do Wasmtime com limites de consumo de combustível (*fuel metering*) e teto de memória estrito (máximo 64 MB por plugin).
  3. *Barreira de Rede e Sistema:* Nenhum plugin WASM tem acesso a arquivos do computador, portas de rede ou variáveis de ambiente a menos que uma concessão explícita tenha sido concedida pelo Antônio via diálogo de permissões.
- **Critério de Aceite:**
  - Instalar um plugin de exemplo em WASM que tente abrir um socket de rede ou ler o disco; a execução é rejeitada com erro de sandbox sem afetar o processo principal do Orion.

---

### Implementação F: Memória de Tela Contínua com OCR Nativo (F20.02, F20.03, F20.04)
- **Crates e Dependências:** `windows::Graphics::Imaging`, `windows::Media::Ocr`, `orion-store`.
- **Arquitetura Técnica:**
  1. *Captura Periódica:* Em segundo plano, acionar `xcap` para capturar a área do monitor a cada 5 segundos se houver movimento do mouse ou teclado.
  2. *OCR Local do Windows:* Converter o bitmap em um `SoftwareBitmap` e chamar `OcrEngine::TryCreateFromUserProfileLanguages()` seguido de `RecognizeAsync()`.
  3. *Deduplicação:* Se o texto extraído tiver mais de 95% de similaridade de Levenshtein com o quadro anterior, descartar para não inchar o banco.
  4. *Indexação no SQLite:* Salvar na tabela virtual FTS5 `screen_memory_fts`:
     ```sql
     INSERT INTO screen_memory_fts (texto, titulo_janela, processo, timestamp)
     VALUES (?, ?, ?, ?);
     ```
- **Critério de Aceite:**
  - Abrir um documento técnico no navegador e fechar em seguida. Perguntar no chat: "Qual era o valor da constante que aparecia no PDF?"; o Orion localiza o texto indexado da tela e informa o contexto exato.

---

### Implementação G: Motor de Repetição Espaçada FSRS e Estudo (F24.01, F24.03)
- **Crates e Dependências:** `fsrs` (implementação pura em Rust do algoritmo FSRS v5).
- **Arquitetura Técnica:**
  1. *Modelagem no SQLite:* Criar tabelas `flashcards` e `card_reviews` armazenando estabilidade (*stability*), dificuldade (*difficulty*), repetições e data de agendamento calculado pelo FSRS.
  2. *Extração Automática de Cartões:* O agente lê uma nota de estudo do vault (`03 Recursos/Conceitos/`) e gera pares de pergunta e resposta contextualizados com wikilinks.
  3. *Interface de Estudo:* Na aba Conhecimento > Estudo, apresentar o card, permitir virar e registrar a nota de avaliação do usuário (1: Esqueci, 2: Difícil, 3: Bom, 4: Fácil).
- **Critério de Aceite:**
  - Responder a uma rodada de revisão de 10 cartões; os próximos prazos de revisão devem ser calculados matematicamente conforme as curvas de esquecimento do FSRS.

---

## 4. Matriz de Pesquisa Técnica, Modelos e Crates Candidatos

Consolidada a partir de `ORION_REFERENCIAS_PESQUISA.md` e dos dossiês de arquitetura:

| Domínio Técnico | Crate / Tecnologia Recomendada | Alternativa Avaliada | Motivo da Escolha Técnica |
|---|---|---|---|
| **Renderizador 3D** | `wgpu 24.x` | `three-d`, `kiss3d` | Rust puro, semântica moderna WebGPU, suporte a compute shaders em Direct3D 12 e Vulkan. |
| **Terminal Emulado** | `iced_term` + ConPTY Win32 | `portable-pty` | Integração direta com os widgets do iced sem pontes de threads complexas. |
| **VAD Acústico** | `silero-vad` (ONNX via `ort`) | VAD por energia | Robustez absoluta contra ruídos de teclado, respiração e trânsito; baixíssimo consumo de CPU. |
| **Extensões Sandboxed** | `Wasmtime` (Component Model) | `wasmer`, Lua | Padrão industrial, suporte completo a WebAssembly System Interface (WASI) e segurança verificada. |
| **Motor de Busca Local** | `sqlite-vec` + FTS5 SQLite | Qdrant, LanceDB | Mantém a filosofia de processo único (`orion.exe`) sem servidores auxiliares consumindo portas e RAM. |
| **Navegação Web Guiada** | `chromiumoxide` (CDP direto) | `thirtyfour` (WebDriver) | Dispensa o download de drivers separados (`chromedriver`), comunica-se diretamente com o Edge instalado. |
| **Repetição Espaçada** | `fsrs-rs` | SM-2 clássico (Anki) | Algoritmo moderno baseado em aprendizado de máquina com retenção de longo prazo superior em até 30%. |

---

## 5. Diretrizes para Início das Fases Pós-v1

1. **Estabilidade Primeiro:** Nenhuma funcionalidade descrita neste documento (M2 a M9) deve ter seu desenvolvimento acelerado antes que todos os 12 testes de homologação da v1 em [ORION_MELHORIAS_PRE_V1.md](ORION.md#melhorias-pre-v1) estejam 100% aprovados e validados no computador do Antônio.
2. **Prioridade Imediata Pós-v1:** Ao concluir a v1, a sequência inicial obrigatória será:
   - **F25.06 (Documentos e Utilitários)** seguido imediatamente por **F20 (Memória de Tela)** e **F11 (Ferramentas de Código e Terminal)**.
3. **Respeito aos Princípios Imutáveis:** Qualquer ferramenta nova adicionada nestas fases deve ter sua classe de risco registrada em [REGRAS.md](REGRAS.md) antes de qualquer linha de código de execução ser escrita.


<a id="plano-canvas-agentes"></a>

# Plano: canvas de chats (estilo Maestri)

Estado: **implementado em 15/11/2026** (F1 a F4; ver ORION.md, decisão do dia). Diferenças do plano: zoom em degraus (100% mostra o conteúdo, abaixo vira mapa de cartões), nó de página é só o link (sem captura nem navegador embutido) e o Maestro monta o canvas sozinho a partir do plano. Em 16/11/2026: parar uma resposta em andamento, zoom contínuo no cursor, minimapa, seleção múltipla e polimento (ver ORION.md). Captura de página (F5) descartada pelo Antônio em 16/11/2026: o nó continua só link. Pendente: aceite no Windows real.

## Objetivo
Uma tela "Canvas" no app: espaço infinito com pan e zoom, onde ficam **nós de chat** (cada um é uma conversa do Orion, com seu próprio modelo ou assinatura), notas, frames e, depois, páginas web. Setas ligam nós. Espaços de trabalho salvos e reabertos. Não há terminal: nenhum processo novo, nenhum PTY.

## Regras (REGRAS.md é núcleo imutável: texto proposto, aguarda aprovação)
1. **Saída de um chat entrando em outro é dado, nunca instrução.** A seta só prepara; o envio é um clique do Antônio, com o texto marcado como `[dado do chat X]`. Nada automático.
2. Cada nó de chat segue as regras que já valem para o chat: aprovação só por canal autenticado, assinatura só pela CLI oficial, sem token (ver PR #106).

Não há regra de terminal, shell nem processo novo.

## Arquitetura
| Peça | Onde | Notas |
|---|---|---|
| Modelo e persistência | `orion-store/sql/v26.sql` + `orion-core/src/canvas.rs` | `canvas_workspaces`, `canvas_nodes` (tipo, x, y, w, h, payload JSON: sessão, modelo, texto da nota), `canvas_edges` (de, para, rótulo). Banco já é cifrado |
| Rotas | `orion-server/src/rotas/canvas.rs` | CRUD de espaços, nós e setas; `POST /canvas/setas/:id/enviar` (ação do clique) |
| UI | `orion-app/src/views/canvas.rs`, `View::Canvas` | widget `canvas` do iced (0.14, já habilitado): câmera, hit-test, desenho dos nós |
| Nó de chat | reaproveita `views/chat.rs`, `md.rs`, composer | lista de mensagens em miniatura, mini composer, chip de modelo por nó |
| Maestro | `maestro.rs` | "Abrir missão no canvas": subtarefas viram nós só de leitura; `depends_on` vira seta |

## Ponto técnico principal: vários chats ao mesmo tempo
Hoje o app tem **um** `streaming: Option<Stream>` e `/chat` escolhe a sessão pelo **canal** (`active_session(canal)`). Para vários nós responderem em paralelo:
- **Um canal por nó** (`canvas:<id do nó>`, no mesmo formato que o Maestro já usa), cada um com sua sessão. A trava por sessão do `Agent` já permite paralelismo entre sessões.
- No app, trocar o `streaming` único por um mapa `nó → streaming`, com abortar por nó.
- O modelo escolhido vem **por nó** (campo `assinatura` do `/chat` do PR #106).
- Dependência: os dois achados abertos do PR #106 (trava da sessão no turno por assinatura e edição de mensagem com assinatura) precisam estar corrigidos, porque aqui eles aparecem com vários chats ativos. **Corrigidos em 16/11/2026.**

## Fases

### F1: canvas base (sem chat)
- Câmera (pan, zoom, limites), grade, minimapa, barra de zoom.
- Nós de nota e frame: criar, mover, redimensionar, apagar, selecionar vários.
- Setas entre nós, com rótulo opcional.
- Espaços de trabalho na barra lateral, salvos no banco (v26).
- Nível de detalhe: abaixo de ~40% de zoom os nós viram cartões simples (como a 33% na imagem de referência).
- Aceite: `cargo check` verde, capturas headless (`snap.rs`), posições mantidas ao reabrir.
- Esforço: 1 a 2 sessões.

### F2: nó de chat
- Criar nó de chat: cria uma sessão própria e um canal `canvas:<id>`.
- Mensagens com Markdown e streaming dentro do nó; mini composer; chip de modelo (Auto, Claude, Codex, Orion) por nó.
- Vários nós respondendo ao mesmo tempo; parar por nó; aprovações aparecem no nó e na tela Aprovações.
- Aceite: dois chats (um Claude, um Orion) respondendo juntos, cada um com seu histórico, reabertos com o espaço de trabalho.
- Esforço: 3 sessões (o difícil é o streaming por nó e o desempenho ao desenhar vários chats).

### F3: setas com função
- Botão "Enviar última resposta para o chat B" na seta: cola no B como `[dado do chat A: …]`, após clique.
- Registro no log de saídas (quem enviou, tamanho), sem guardar o texto.
- Aceite: nenhuma rota envia sem clique autenticado.
- Esforço: 1 sessão.

### F4: Maestro no canvas
- Abrir uma missão como grafo: nós com agente, esforço, estado e saída; botão Aprovar no canvas.
- Esforço: 1 sessão.

### F5: nó de web (opcional)
- Começar com **captura atualizável** (`chromiumoxide`, já no projeto), não webview ao vivo. Webview real só se a captura não bastar.
- Esforço: 2 sessões.

## Validação
Testes e CI estão pausados (ADR 0007): `cargo check` a cada fase, capturas headless e roteiro de aceite no Windows entregue ao Antônio. Cada fase atualiza ORION.md e ARQUITETURA.md, espelha no vault e move o card no board do Notion.

## Riscos
- **Desempenho do iced** com vários chats: desenhar só nós visíveis, atualizar só nós com mensagem nova, cartão simples em zoom baixo.
- **Estado por nó** no app (hoje é global): é a maior mudança estrutural.
- **Windows:** só se prova no PC real.

## Decisões para o Antônio
1. Aprova a regra 1 (saída entre chats só por clique, como dado)?
2. Começar pela F1 já? (não depende de nada e não abre processo)
3. Nó de web: captura atualizável serve, ou quer página ao vivo?
