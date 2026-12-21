# Arquitetura do Orion

> Como o Orion é montado: processos, crates, dados, o que sai do computador e os fluxos principais. Estado de cada fase: [ORION.md](ORION.md). Princípios: [REGRAS.md](REGRAS.md). Compilar e testar: [Orion_Rust/README.md](../Orion_Rust/README.md). Histórico da migração: [historico/arquitetura-antiga.md](historico/arquitetura-antiga.md). Pesquisas e modelos: [referencias.md](referencias.md).

## Sumário

1. [Visão geral](#visão-geral)
2. [Interface](#interface)
3. [Crates](#crates)
4. [Detalhes por subsistema](#detalhes-por-subsistema)
5. [Dados](#dados)
6. [Saídas para fora do computador](#saídas-para-fora-do-computador)
7. [Fluxos](#fluxos)

## Visão geral

Um só executável em Rust, sem porta aberta e sem Python no produto. O `orion.exe` é o processo principal: carrega o núcleo (agente, política, memória, voz, visão, canais) e abre cada janela como um processo filho em Dioxus (WebView2), que conversa com ele por uma linha JSON por mensagem em stdin/stdout.

```mermaid
flowchart LR
    subgraph exe["orion.exe (processo principal)"]
        core["Núcleo<br/>agente · orion-policy · memória<br/>gateway de modelos · MCP · vault<br/>voz · visão · Telegram · rotinas"]
        host["Host das janelas<br/>bandeja · atalhos globais"]
    end
    main["orion-main<br/>janela principal"] <-- "JSON em stdin/stdout" --> host
    onb["orion-onboarding<br/>primeiro uso"] <-- "JSON" --> host
    isl["orion-island<br/>ilha de desktop"] <-- "JSON" --> host
    host --> core
    core -- "stdin/stdout, sem rede" --> llama["orion-llama.exe<br/>modelos GGUF (Vulkan)"]
    core -- "cotas gratuitas e CLIs oficiais" --> nuvem(("Provedores"))
    setup["Orion Setup.exe<br/>orion-setup"] -. "instala e atualiza" .-> exe
```

```
orion.exe  (processo principal)
├── núcleo: agente, ferramentas sob orion-policy, memória (orion-store, SQLite/SQLCipher), gateway de
│   modelos (orion-ai), MCP, vault, jobs, voz e visão, Telegram, bandeja e atalhos globais
├── janela principal ── orion-main (Configurações em modal: orion-settings) ┐ processos filhos em Dioxus
├── primeiro uso ───── orion-onboarding                                     │ (WebView2), uma linha JSON por
└── ilha de desktop ── orion-island                                         ┘ mensagem em stdin/stdout
orion-llama.exe   worker dos modelos GGUF (Vulkan), sem rede, limitado a 30% da RAM
Orion Setup.exe   instalador em Dioxus (orion-setup)
```

A janela não abre porta: pede ao processo principal, que chama as rotas do núcleo no mesmo processo (`orion_client::net::Api::local`). A única porta que o produto pode abrir é a da **ponte da extensão do navegador** (F19.07, `orion-server/src/ponte_navegador.rs`): opt-in, só em `127.0.0.1` (padrão 47823), com `Host` e `Origin` conferidos e o código de pareamento (token de dispositivo do escopo `navegador` no `auth.db`, que não vale na API). Ela tem duas rotas (`/v1/ping` e `/v1/captura`) e só grava a nota de captura no vault, sem passar pelo modelo; sobe e para com os trabalhos de fundo do núcleo. A extensão (Manifest V3, Chrome e Edge) fica em `extensao-navegador/`. A tabela de qual janela fala com qual parte do núcleo está em [Orion_Rust/README.md](../Orion_Rust/README.md#como-as-janelas-falam-com-o-núcleo).

## Interface

- **Agora (11/12/2026):** a interface é a janela em Dioxus (`orion-main`, processo filho do `orion.exe`), que fala por linhas JSON em stdin/stdout (`orion_ui::ipc`); o núcleo atende no mesmo processo do `orion.exe` por `orion_client::net::Api::local`, sem socket. A janela em iced (`orion-app`) foi apagada; sem o WebView2 o Orion avisa e encerra. Bandeja e atalhos globais vêm de `orion-platform`.
- **Senha da janela:** a janela chama o núcleo com o token de admin gerado a cada abertura, dentro do processo. A tela de senha só protege a janela quando o banco está cifrado (SQLCipher trancado); sem cifra, a janela abre direto. Decisão do Antônio em 11/12/2026: fica assim.
- **Decisão:** só desktop, sem versão para celular. O celular ficaria no Telegram, que está desligado desde 20/12/2026 (M3 adiada).
- **Visual (V1):** todas as janelas (instalador, primeiro uso, principal, Configurações e ilha) usam a base do `orion-ui`: fundo grafite quase preto com brilho fraco do azul petróleo, camadas com leve vidro, acento petróleo e Geist, mais o kit de movimento comum e componentes da Stackyard (holofote, dica, indicador deslizante, borda de luz, aurora no início). Configurações abrem como modal dentro da janela principal (`orion_settings::ui::SettingsPane`). O céu é canvas 2D em JavaScript dentro do WebView (`orion-inicio/assets/ceu.js`). O grafo da Memória roda na placa de vídeo pelo WebGPU da WebView2 (`memoria_gpu.js`: forças em compute shaders, nós e arestas com a câmera no vertex shader) e volta sozinho ao canvas 2D (`memoria.js`) sem WebGPU ou se a placa falhar; os rótulos ficam sempre no canvas 2D (17/12/2026). Painel e Fontes ficam em Configurações; Resultados saiu da navegação (acesso via `/resultados`). Desinstalação e "O que mudou" do `orion-setup` também são Dioxus, e a detecção de GPU do instalador usa o DXGI do Windows: a iced não está mais no workspace (12/12/2026).

A tela Vida (E10) e a legenda ao vivo (E11) existiam no front antigo, removido em 21/10/2026. A tela Vida foi cortada em 21/10/2026; os backends (`/vida/*`, `/foco`) funcionam. A legenda voltou à tela em 21/12/2026 (F15.08), sobre a tela, ver abaixo.

**Barra de voz e legendas sobre a tela (F15.07, F15.08, 21/12/2026):** dois processos filhos do `orion.exe` com a interface em `orion_island::overlay` (`ORION_SOBREPOSICAO_UI=voz` ou `legenda`, JSON por linha como a ilha), abertos por `orion-server/src/sobreposicoes.rs` só quando têm o que mostrar e fechados quando a opção desliga. O laço lê `/config/runtime` (`voice_hud`, `subtitles`, `subtitle_overlay`), `/resources/audio` e a fase do turno pela palavra (`orion_voice::level::wake_turn`) e manda à barra o estado e o nível em 8 faixas (microfone pelo `Microphone::read_frame`, medido só com a barra na tela; fala do Orion pelo `level::on_level`); à legenda manda as falas de `/legenda` dos últimos 8 s. As janelas não pegam foco nem aparecem no Alt+Tab (`orion_platform::style_overlay_window`); a da legenda deixa o mouse passar. Só texto e números; nenhuma saída de rede nova.


**Ilha do desktop (atualizada em 11/12/2026):** a ilha é o processo filho `orion-island` (`ORION_ILHA_UI`), aberto por `orion-server/src/ilha.rs` e alimentado por eventos de sessão e contexto. Estados: desktop, cápsula sobre outro app e conversa expandida, com o mesmo compositor e as mesmas ações do chat. Com a ilha aberta, o Face ID da entrada aparece nela (`{"ev":"face"}`) e ela some com o Orion em foco; Ctrl K › "Ocultar a ilha" guarda a escolha em `ilha.json`. `orion-platform::janela` consulta apenas a classe Win32 em primeiro plano e aplica recorte, posição e estilo passivo/interativo no HWND da ilha. Não há captura de conteúdo, persistência de títulos nem saída de rede nova. Voz e palmas seguem os opt-ins; a ilha some antes do login (exceto a leitura do Face ID) e na sessão bloqueada. Primeira versão (18/11/2026) em iced, dentro do `orion-app`; aceite físico no Windows pendente.

## Crates

O alvo está atingido na estrutura: núcleo, API e UI em Rust, um executável, sem servidor HTTP no uso normal e sem Python no produto. Falta prova no Windows real e as fases F08–F27 do plano.

| Crate | Papel | O que falta |
|---|---|---|
| `orion-policy` | Classes, aprovações, audit, shell, caminhos e PII | 25 testes portados; `engine` e `injecao_invariantes` ainda sem teste Rust |
| `orion-store` | SQLite, FTS5, vetores e backup; schema v24 no PR #55 (preferências/referências, feedback, fixadas, prompts e arquivamento seletivo) | SQLCipher por feature; restauração e dados reais ainda exigem aceite |
| `orion-ai` | Gateway, APIs, CLIs diretas, router, embeddings remotos, cotas | Sem ACP/e5/BGE local; 84 testes de integração |
| `orion-core` | Agente, ferramentas, auth, jobs, projetos, canais, visão, extensões, rotinas, automelhoria (`self_improve`: fila com evidência e pausa obrigatória, F26) e estudo (`study`: FSRS-5, cartões, tutor e lacunas, F24) | Portes agrupados; 167 testes de integração, muitos contratos ainda sem paridade |
| `orion-server` | CLI/API Axum, montagem dos serviços e `appmode` (núcleo no processo do app) | HTTP só com `--features http`; rotas sem testes próprios (há `appmode::tests`) |
| `orion-mcp` | JSON-RPC stdio/HTTP próprio, cliente/servidor; regras de MCP Apps (`apps.rs`, F19.04): o que a ferramenta anuncia, o HTML aceito, a política de conteúdo e os pedidos da interface | Sem rmcp; 23 declarações de testes de integração, mais 6 de MCP Apps |
| `orion-platform` | Bandeja e hotkeys Windows; estilo da janela e Mica pelo DWM (`janela.rs`); leitura do bloqueio de tela pelo WTS | Sem trait de plataforma completo, nem backend macOS; outras chamadas de SO ainda no core/setup |
| `orion-term` | Terminal ao vivo do painel do chat (F11.02): sessões do PowerShell num pseudo-console (ConPTY via `portable-pty`), com leitura, escrita, tamanho e fechamento; a tela (ANSI pelo `vt100`) é desenhada em `orion-main/src/term.rs` | Só a janela fala com ele, pelas rotas `/terminal/vivo` (REGRAS.md: terminal ao vivo é você digitando); sem rede; aceite no Windows pendente |
| `orion-voice` | cpal, energia, palmas, oww-rs, Whisper, AEC3/playback | Sem Silero; wake word final/hardware pendentes |
| `orion-local` | Catálogo, downloads, protocolo, bundle wake e Job Object | Modelos de visão e gerenciador completo ainda pendentes |
| `orion-llama` | Worker llama-cpp-2 (Vulkan) separado | Vulkan ainda sem build final validado; CPU real comprovada no CI |
| `orion-vault` | Detecção/parser/scanner/busca em cache/Git e API explícita | Sem gravação automática, comparação de conflitos no chat ou índice incremental local completo |
| `orion-client` | Cliente `Api` (HTTP ou local), i18n Fluent pt-BR/en, atalhos, preferências da janela, seletores nativos e folha de recuperação; sem biblioteca de interface | Substitui as partes do `orion-app` (iced, apagado em 11/12/2026) que o núcleo usava |
| `orion-ui` | Base visual e protocolo JSON (`ipc`) das janelas em Dioxus | — |
| `orion-main` | Janela principal em Dioxus (processo filho `ORION_JANELA_UI`): entrada com Face ID, chat, páginas, paleta, Maestro, editor | Aceite no WebView2 do Windows pendente |
| `orion-inicio` | Telas Início (orbe) e Memória (grafo na placa de vídeo por WebGPU, canvas 2D de reserva) | — |
| `orion-settings` | Configurações (modal da janela principal) | Mica, legenda da câmera e importar backup saíram da tela |
| `orion-onboarding` | Primeiro uso (processo filho `ORION_PRIMEIRO_USO_UI`) | — |
| `orion-island` | Ilha de desktop (`ORION_ILHA_UI`), HUD da câmera, pílula da voz, barra de voz flutuante e legendas sobre a tela (`ORION_SOBREPOSICAO_UI`) | Foco e DPI no Windows sem aceite |
| `orion-setup` | Instalador `Orion Setup.exe` em Dioxus, com desinstalação e "O que mudou" | GPU pelo DXGI (Windows) |
| `orion-sky` | Céu e constelação procedurais | — |
| `orion-updater` | Feed minisign + SHA-256, `baixar_release`, `.bak`, rollback (`orion update`) | Falta chave, feed publicado e rollback automático |
| `orion-deps` | Auditoria das dependências (F26.04): cruza o `Cargo.lock` com a base RustSec local (versão exata, plataforma, caminho de uso real pelo `cargo metadata --offline --filter-platform`, chamada à função afetada), calcula a correção e gera as sugestões da fila de automelhoria; `orion-core/src/dependencias.rs` decide quando roda e guarda o relatório | A etapa de RustSec da varredura da automelhoria usa este relatório (cai no `cargo audit` só sem base local); aceite no Windows pendente |
| `orion-wasm` | Sandbox de plugins WebAssembly (F19.03): Wasmtime com Component Model e o contrato `wit/orion-plugin.wit`, sem WASI, 64 MB de memória e combustível por chamada; disco e configuração só pelo que foi concedido | Ainda não ligado ao manifesto de plugin, ao diálogo de permissões nem ao agente; aceite no Windows pendente |
| `orion-testkit` | HTTP/embedder/relógio de teste | Somente dev-dependency |

**Ainda não existem como crates:** grafo wgpu (o tema compartilhado é o `orion-ui` e o i18n Fluent fica no `orion-client`), evals e sync. Telegram usa cliente HTTP próprio no core, sem teloxide, e o MCP também é próprio (sem rmcp), por decisão. O estado de cada fase fica em [ORION.md](ORION.md).

**Implementado em `Orion_Rust/` (PR #30, atualizado em 12/12/2026):** `orion.exe` monta o núcleo no processo (`orion-server/src/appmode.rs`, `Router::oneshot`) e abre a janela principal em Dioxus como filho (`orion_main::host`), atendida por `orion-server/src/janela*.rs`; `--background` fica escondido na bandeja (autostart opt-in) e a instância é única (`orion.lock` + `orion.mostrar`). `orion-platform` mantém bandeja e atalhos no laço de eventos da UI Windows. Fechar a janela esconde; Sair encerra núcleo e escuta. O atualizador é o subcomando `orion update`.

`orion-voice` fornece captura cpal, reamostragem para PCM mono 16 kHz, VAD por energia, VAD neural Silero (F15.05: `vad.rs`, sessão ONNX criada pelo `orion-core::vad_silero` pela mesma `vision_runtime`, na CPU, com o SHA-256 do catálogo conferido; decide o que é fala no detector da palavra e no fim do pedido, e qualquer falha volta para a energia), teto por hora, openWakeWord (`oww-rs`, modelo ONNX treinado para Orion) e Whisper (`whisper-rs`/whisper.cpp). O adaptador `orion-core::native_audio` liga os backends ao listener e ao mesmo transcritor usado pelo canal Telegram; áudio comprimido é convertido localmente pelo ffmpeg em arquivos temporários removidos ao concluir. Pausa/pânico fecham a captura. Durante transcrição o microfone é fechado; durante TTS, com barge-in opt-in, cpal reproduz a fala e reabre o microfone para o AEC3 cancelar o eco usando a própria saída como referência. A fala residual sustentada interrompe o TTS e volta como turno comum; nunca aprova. Os primeiros ~2 s calibram o ruído; palmas só abrem a interface. CPU é o padrão; Vulkan exige `cargo build -p orion-server --features local-vulkan` e SDK no build. Modelos são caminhos configurados ou instalados após seleção explícita no orion-setup, nunca baixados na inicialização do servidor. O runtime exige bundle Orion validado (`orion.onnx`/`orion.json`, hash, limiar e métricas reais); o candidato sintético fica só para calibração explícita por `orion wake-test`.

`orion-local` mantém catálogo fixado e downloads com retomada, SHA-256 e cancelamento. `orion-setup` executa downloads fora da thread da UI, instala os executáveis da pasta `app/` (único pacote, compilado com Vulkan) e grava `orion-local.json` no diretório de dados. O runtime descobre esse arquivo pelo manifesto ao lado do executável; ambiente e .env têm precedência. Voz e modelos não vêm selecionados. Um LLM e um STT ficam ativos por instalação. O instalador recebe opcionalmente a pasta do bundle Orion validado; sem ela, não liga escuta da palavra.

`orion-llama` embarca llama-cpp-2, com Vulkan opcional. É worker nativo separado para não ligar duas versões de GGML no mesmo executável e para impor o teto real pelo Job Object do Windows. O servidor serializa inferências, confere tamanho dos pesos + margem de contexto e RAM disponível, inicia o worker sem segredos, aplica limite de 30% da RAM e só então envia mensagens por stdin. Saída JSON por stdout, sem HTTP; 2.048 tokens de contexto, até 512 de resposta, timeout de 180 s. Um pedido por linha: o worker mantém os pesos entre respostas pelo prazo de "Manter carregado" (`local_model_keep_min`, padrão 0 = encerra ao concluir) e é encerrado ao cancelar, ao falhar ou depois do prazo sem uso. mmap fica desligado para que os pesos entrem no limite de memória comprometida. Não há outro cache residente do LLM. O gateway injeta o aviso de reserva e recusa ferramentas; jobs locais e finanças usam o mesmo backend sem nuvem. O Whisper carrega e descarrega por transcrição. No pacote Windows, compilar ambos com `--features orion-server/local-vulkan,orion-llama/vulkan`; GPU requer driver Vulkan compatível e seleção explícita no instalador.

`orion-ai::budget` persiste reservas de chamadas no SQLite antes do envio, inclusive tentativas falhas. O gateway e as CLIs oficiais consultam os limites configurados (`ORION_WEEKLY_BUDGETS` ou painel): 95% por semana, 20% por tarefa, janela de 5 h opcional. Todos os modelos de um mesmo provedor compartilham a cota. A UI identifica a origem como estimativa local em chamadas; `GET/PUT /budget` e `POST /budget/calibrate` exigem login. Cotas não configuradas aparecem como pendentes de configuração, sem inventar saldo oficial.

O código do 2FA é guardado só em hash, em memória, vinculado ao desafio e cliente, expira em 5 min e é descartado após cinco erros ou um acerto. `POST /auth/login` com `ORION_TELEGRAM_2FA=true` só envia o desafio ao primeiro ID permitido; `POST /auth/2fa` cria a sessão após validar o código. Falha de entrega não cria sessão. A janela nativa consome esse fluxo. O bot continua default-deny e só decide pelo botão do cartão que o próprio Orion enviou; o retorno usa o canal original do pedido. Áudio de resposta usa TTS e `sendAudio`, com registro de saída sem conteúdo, apenas se `ORION_TELEGRAM_VOICE_REPLY=true`.

**Vault (F06 parcial):** as rotas autenticadas `/vault/status`, `/vault/pull`, `/vault/search` e `/vault/save` criam `VaultManager` com `settings.vault_dir`. A gravação recebe o resumo do cliente; não é disparada automaticamente no turno. `validate` confere campos/frontmatter, Projeto/Área e wikilinks de notas; `safe_path` recusa caminhos inválidos e links existentes. Scanner bloqueia padrões de credenciais antes de gravar. A publicação é atômica e nunca substitui destino: diferenças geram arquivo de proposta marcado como conflito e resposta com os dois caminhos, sem escolher uma versão nem enviar o conflito ao Git. A tela de comparação no chat continua pendente.

O Git usa índices temporários e plumbing (`hash-object --no-filters`, `update-index --index-info`, `write-tree`, `commit-tree`, `update-ref` com base esperada), preservando os blobs staged alheios e o conteúdo exato validado. Lock impede concorrer com outro escritor do índice; hooks/fsmonitor ficam desligados e o ambiente não inclui chaves do Orion. Só commita na main sem operação Git pendente; push envia o hash preparado, apenas se seu pai já estiver na main remota. A preparação do índice usa também uma árvore de trabalho temporária vazia, evitando revalidação com filtros sobre arquivos reais. Pull só por fast-forward com árvore limpa e sem filtros Git configurados; nenhum stash/rebase ou troca de branch automática. Falhas são retornadas como aviso/erro, mantendo a cópia local. Ainda faltam privacidade em todo envio, integração completa com regras particulares do vault, comparação/resolução no chat e pull nos eventos previstos. O cache de `orion-vault` não é o índice incremental BM25 + LSA completo.

**Visão/E11 parcial (histórico de 20/10/2026; atualizado pela seção Visão local com GPU abaixo):** captura pontual via nokhwa e fallback ffmpeg; extrator facial local por contrastes Haar heurísticos + LBPH, sem validação biométrica real. YOLO tem pós-processamento/avistamentos, mas `Detector::detectar_jpeg` sempre retorna vazio; o reranker também não tem runtime ONNX vinculado. A legenda depende de ffmpeg/whisper-cli externos fora do Windows; no Windows usa cpal e o Whisper interno, com tela sobre a tela e tradução para o inglês desde 21/12/2026 (F15.08); loopback do áudio do sistema ainda não.

**Distribuição/validação:** o instalador (`orion-setup`) baixa `latest.json` (+ `.minisig`; `latest-cpu/vulkan.json` seguem como cópias para instalações antigas) e `orion.exe`/`orion-llama.exe` do GitHub Releases, conferindo minisign e SHA-256 (`orion_updater::baixar_release`); sem rede, usa a pasta `app` ao lado do setup. Release por tag `v*` em `.github/workflows/release.yml`. Falta o par de chaves e o primeiro release (você). CPU e GGUF passaram no CI; o build Vulkan passou no run `39097948560`, sem prova de GPU. A UI do céu produz RGBA na CPU (`sky.rs`), sem renderer shader compartilhado. Nada disso foi provado num Windows real nem contra as metas de desempenho.

Equivalências de plataforma (Windows | macOS): início automático (registro ou Task Scheduler | LaunchAgent); bandeja (`tray-icon`); teclas globais (`global-hotkey`); área de transferência (`arboard`); notificação (toast | `notify-rust`); cofre (Credential Manager | Keychain); captura de tela (`windows-capture` ou `xcap` | `xcap` ou ScreenCaptureKit); OCR (`Windows.Media.Ocr` | Vision); microfone (`cpal`). Permissões do macOS (Acessibilidade, Gravação de Tela, Microfone) exigem onboarding próprio.

## Detalhes por subsistema

Notas por área, com a data em que foram escritas. Onde citam a janela em iced, vale o mesmo comportamento na janela em Dioxus, que a substituiu em 11/12/2026.

### Click to Do e reuniões (21/12/2026)

`click_to_do` fotografa o monitor do mouse por chamada direta ao Windows (`tela_windows::capturar_monitor_sob_cursor`, GDI, pixels físicos) e lê o texto com a posição de cada palavra (`Windows.Media.Ocr`, em blocos do tamanho máximo do motor; fora do Windows, TSV do tesseract). A imagem vira JPEG só na memória; `janela_isso` guarda a última por 5 minutos e entrega à janela os blocos (linha, link, e-mail, telefone) com as ações de cada um. A janela vai em tela cheia para o monitor fotografado. As ações locais rodam no processo principal; as de modelo mandam o texto ao `/chat` no campo `tela`, que entra como `ExternalData` (`connection: screen`) e contamina a sessão.

`reunioes` olha a cada 10 s, se a detecção estiver ligada, o título e o executável das janelas (`EnumWindows`) e se algum programa está com o microfone aberto (registro `CapabilityAccessManager`). `orion-voice::gravador` grava microfone e loopback do WASAPI numa thread própria, misturados em WAV mono 16 kHz. A ata reparte o WAV em trechos de 5 min para o Whisper (local, ou o provedor se você escolheu a nuvem) e pede o texto ao modelo local ou ao gateway, com a transcrição emoldurada como conteúdo externo. A instância de `Reunioes` é uma só por processo (`estado::reunioes_do_processo`), para a gravação sobreviver à recarga das configurações.

### Servidor de contexto MCP (20/12/2026)

`orion mcp-servidor` é o processo que Claude Code, Cursor e Zed abrem por stdio (F19.06). Com credencial de ferramenta (`orion_client_…`, de `orion mcp-servidor conectar`, guardada no cofre do sistema), ele não abre o banco: repassa cada linha JSON-RPC ao app aberto pela ponte local de `orion-core/src/mcp_ponte.rs` (`\\.\pipe\orion-mcp-<hash da pasta de dados>` no Windows, com clientes remotos recusados; `<dados>/mcp.sock` com `0600` e conferência do usuário nos outros). A ponte é uma tarefa de fundo do núcleo (`iniciar_fundo`, para em `encerrar_fundo`), até 8 conexões, linha de até 1 MiB, e cada conexão começa com a credencial. Quem responde é o mesmo servidor de leitura `mcp_export::Export` do `/mcp-export/rpc`: credencial conferida a cada chamada, permissões, 60 por minuto, política com audit e pânico como corte. Com o app fechado, o proxy responde `initialize` e `ping` e devolve erro claro no resto, ou lê o banco direto quando ele não é cifrado. O token antigo (`omcp_`) segue no caminho de antes (`mcp_servidor::Consultas`).

### Visão local com GPU (02/11/2026)

`vision_runtime` compartilha um único ambiente ONNX Runtime e sessões prontas entre YuNet/SFace, MediaPipe Hands e YOLOX, com DirectML de alto desempenho no Windows, CoreML no Mac e alternativa CPU. Pesos conhecidos e DLLs Windows são conferidos pelo catálogo fixado; não há rede na inferência. O instalador oferece o conjunto de visão por escolha explícita (~298 MB transferidos), mantendo captura e Face ID desligados até uso/cadastro. A pasta do runtime é recuperada dos padrões locais escritos pelo instalador, sem alterar o ambiente do processo.

`face_neural` detecta em 640×640 sem deformar a imagem, alinha pelos cinco pontos e extrai 128 floats SFace. O Face ID formato 3 mantém média e cinco modelos de pose cifrados em `faceid.bin`, com credencial no cofre do sistema. Cadastro pede até 720p, coleta 40 amostras em cinco posições, limita o trabalho no backend a 60 s e confere o reconhecimento antes de salvar. Entrada usa 640×480, quadros novos a cada 100 ms e os mesmos três acertos seguidos. Pré-carga de modelos não abre a câmera. LBPH permanece só para perfis antigos e presença; o extrator de presença não mudou. Cinco pontos em RGB não medem profundidade nem provam vida.

`camera_module` mantém captura/gestos e um trabalhador separado de objetos, com apenas um quadro pendente e resultados limitados por idade. YOLOX tem letterbox e NMS por classe; YOLOv8 configurado segue aceito, só com o ONNX Runtime dos recursos de visão (o Tract saiu em 18/12/2026). Rótulos, caixas e pontos vivem no HUD; só rótulo/confiança/hora podem virar avistamentos, excluindo pessoa e com retenção máxima de 7 dias. Fechar o módulo cancela a captura antes de terminar a carga dos modelos, sem esperar pela abertura do driver. Uma reserva comum arbitra módulo, cadastro e leitura; gerações invalidam pedidos pendentes e mensagens atrasadas. A leitura facial verifica variação dos quadros capturados, preservando a estabilidade do descritor de identidade. O frontend recebe só miniaturas, pontos e detecções; não executa inferência nem aprova por gesto.

### Correções R1 da interface e do chat (23/10/2026)

`orion-client::i18n` resolve rótulos do produto em catálogos Fluent pt-BR/en. Mensagens dinâmicas usam argumentos; nomes e conteúdo de arquivos, projetos e conversas permanecem originais. A preferência vem do perfil antes do login; `POST /config/language` exige autenticação e grava apenas o idioma por troca atômica do arquivo de perfil. Contas legadas sem perfil usam `interface.json`, sem recriar o primeiro uso.

O app escolhe wgpu para GPU real e tiny-skia sem MSAA para adaptador de CPU. Assinaturas de animação só rodam durante transições/stream e param sem foco; a consulta da bandeja só emite eventos úteis. Geometrias e blocos de Markdown/LaTeX/Mermaid têm caches limitados, o layout do grafo roda fora da thread da UI e sensores medem as alturas das mensagens.

**Grafo e casca FE-VIS (main `7ae8efd`, 24/10/2026):** `graph.rs` calcula na CPU um layout orgânico 2D com semeadura topológica, repulsão multiescala, molas por grau, gravidade e resolução de colisões; `OnceLock` reutiliza as coordenadas do vault. `views/memory.rs` mantém o cache de geometria já existente, filtra a vizinhança em 1/2 saltos e enquadra o desenho considerando o painel lateral. O canvas não passa a ser um renderer 3D e as posições não passam a ser persistidas por hash do commit. `app.rs` também suspende ticks em segundo plano; desempenho Windows ainda depende de medição. O commit altera a topbar estreita, badges, Terminal e selo de mensagem salva sem criar novas saídas de rede.

`estado::load_providers` descobre chaves no cofre e persiste somente a lista/modelos no SQLite (`providers:configuration`). `ORION_PROVEDORES` explícito tem precedência. Salvar chave ou recarregar configurações reconstrói endpoints e limites diários compartilhados com painel/jobs, espera a chamada em andamento e publica ambos sob a mesma trava do gateway, preservando agente, auditoria e uso acumulado. Nenhuma chave entra na lista persistida. Gemini automático usa 3.8 Flash (cota gratuita documentada em 23/10); o antigo default exato 2.5 Flash migra ao abrir, sem tocar nas escolhas explícitas. O transporte retém `extra_content.google.thought_signature` de chamadas de ferramenta Gemini e a devolve somente ao provedor Google; o metadado é oculto em Debug e não altera autorização/política. Falhas no chat mostram códigos HTTP/transportes, sem corpo da resposta, URL ou chave; o painel mostra modelo e último erro e só marca ativo após sucesso.

Documentos selecionados no chat esperam a extração assíncrona (até 120 s) antes de confirmar o anexo; falha ou limite de espera deixa erro visível. Usam a API de upload existente, com IDs validados no escopo do projeto e limite de texto por turno. Trechos são `ExternalData`, nunca instruções. A seleção é descartada ao trocar de conversa; resultado atrasado do upload não é anexado a outro chat. Artefatos do chat reutilizam a API SQLite de versões com `expected_version` para detectar conflito.

### Contexto e preferências por projeto (24/10/2026)

`orion-store::workspace` concentra a persistência nova do esquema v24. Preferências só guardam o nome de um endpoint já configurado e até 100 passos; não guardam chaves nem autorizações. `PUT` substitui as preferências; `null` restaura a herança (Auto e 25 passos). A prioridade explícita do pedido e a visão prevalecem sobre o padrão do projeto; local continua reserva.

Contrato autenticado para a UI e para o modo HTTP opcional:

| Rota | Contrato |
|---|---|
| `GET/PUT /projects/:id/settings` | `{model: string ou null, max_steps: 1..100 ou null}`; `inherited` distingue herança; modelo é o `nome` do endpoint no gateway, não uma credencial nem uma CLI |
| `GET/PUT /projects/:id/references` | `{document_ids: [id]}`, até 8 documentos indexados do próprio projeto; substituição atômica |
| `GET /prompt-commands?project_id=...` | Prompts do escopo; sem parâmetro, somente pessoais |
| `PUT/DELETE /prompt-commands/:name?project_id=...` | `{prompt: string}`, até 6 mil caracteres; `{{args}}` recebe o argumento; nomes nativos reservados; não executa scripts |
| `PUT /sessoes/:sid/mensagens/:mid/feedback` | `{rating: -1, 1 ou null}`; somente resposta do próprio canal/conversa, sem texto ou treino |
| `PUT /sessoes/:sid/mensagens/:mid/pin` | `{pinned: bool}`; até 20 mensagens e 8 mil caracteres no total; bloqueado durante turno/aprovação |
| `GET /sessoes/:id/contexto` | Fixadas, anotações, resumo, referências e preferências; `compacted` informa resumo existente; não busca arquivos arbitrários |
| `GET /painel/resumo-diario?date=AAAA-MM-DD&project_id=...` | Dia no fuso local do app; contagens por projeto/pessoal. `actions` e `note_write_authorizations` contam decisões de autorização, sem afirmar execução/gravação |
| `POST /db/maintenance` | `{operation: "vacuum" ou "rebuild_search"}`; trabalho fora da UI, sem apagar mensagens; não substitui backup ou restauração do vault |

`Agent::fixed_context` relê referências/fixadas na entrada e na retomada. O texto segue delimitado como `ExternalData`; referências têm teto de 24 mil caracteres por turno, e nenhuma seleção concede ferramentas. A revisão do projeto invalida aprovações antigas. A consolidação confere novamente a origem após a espera pelo modelo. O resumo diário usa somente SQL, é deduplicado por escopo/data e recupera no máximo o dia anterior; VACUUM é semanal e espera dez minutos sem atividade registrada.

No Setup (26/10/2026), a composição da janela prefere wgpu com GPU real e permite fallback para tiny-skia, independentemente da opção Vulkan para IA local. `sky_renderer` usa uma thread persistente e canais limitados a um quadro para compor RGBA na CPU, sem bloquear cliques; `OrionSky` compartilha seu fundo imutável por `Arc`. Ao perder foco, o instalador deixa de solicitar quadros; o polling da instalação continua a 250 ms. Shader de céu na GPU e comprovação de FPS/hardware Windows seguem pendentes.

O workflow manual `windows-app-completo.yml` empacota `Orion Setup.exe` e `app/` (`orion.exe`, `orion-llama.exe`), com hashes SHA-256, sem baixar pesos. O runtime do produto continua no processo, sem porta permanente; o modo HTTP foi usado somente na verificação descartável desta rodada.

### Primeiro uso nativo

**Estudo (21/12/2026, F24):** `orion-core/src/study/` tem o FSRS-5 (`fsrs.rs`, só a conta), o baralho no banco (`deck.rs`, tabelas `flashcards` e `card_reviews` do esquema v28, e o modo tutor por conversa em `meta`), os rascunhos de cartões (`cards.rs`, por regra ou pelo modelo local) e o mapa de lacunas (`gaps.rs`, sem modelo). As rotas `/estudo*` (`orion-server/src/rotas/study.rs`) leem o vault sem as notas privadas, arquivadas e em pasta bloqueada; o PDF chega pelo upload de documento de sempre (extração em processo à parte). Com `/tutor` ligado, `Agent::mensagens` acrescenta as regras do modo ao prompt de sistema e a rota do chat junta a nota como contexto externo `vault`/`note`. A geração pelo modelo usa só `gateway_local`. Nenhuma saída nova para fora do computador.
**Web avançada (21/12/2026, F21.02 a F21.04):** `orion-core/src/pesquisa_profunda.rs` roda a pesquisa em segundo plano (plano pelo modelo, buscas pelo Brave ou DuckDuckGo, leitura pela netguard e pelo leitor da F21.01, notas e links a seguir pelo modelo, síntese e lista de fontes escrita pelo código) e grava o dossiê em `Pesquisas/` com o detector de segredos do vault; guarda só as 10 últimas em memória. `orion-core/src/painel_web.rs` é um painel único do processo: o navegador guiado conta cada passo, tira a captura JPEG da própria página quando a janela está olhando (no máximo uma a cada 1,2 s) e guarda as notas de `navegador_anotar` e da pesquisa; nada vai a disco. `orion-core/src/monitores_web.rs` guarda até 20 monitores no `meta` (`web:monitores`), compara o texto normalizado (com trecho opcional) por hash e resume a diferença com `similar`; o laço `vigia_de_paginas` (`orion-server/src/estado.rs`) roda a cada minuto e manda o aviso por `Operations::notify`. As classes das ferramentas novas são registradas em `estado.rs` (`register_tool`), sem mexer no núcleo imutável; as rotas ficam em `orion-server/src/rotas/web.rs` e a página em `orion-main/src/web.rs` (Mais › Web).

**Automelhoria de inteligência (19/12/2026, F26.05, ADR 0012):** `orion-core/src/learning/` relê o banco (👍/👎, `superseded`/`version_of`, proveniência com `roteamento` e `memoria`), monta casos em memória (`cases.rs`, mais os fixos), mede (`score.rs`: roteador e `Store::search_with` só local, reranker com cache), procura vizinhos com a porta "nenhum caso piora e a validação sobe" (`tuner.rs`) e guarda versões e rodadas em `meta` (`history.rs`). Os parâmetros vivem em `orion_ai::router::RouterParams` (lidos pelo agente a cada turno via `learning::Live`) e `orion_store::search::SearchTuning` (no `Store`). Roda uma vez por dia no `JobRunner`, fora do tick, cedendo à conversa e ao pânico; rotas `/aprendizado*` e Configurações › Modelos. Nenhuma saída nova para fora do computador.

**Permissões de ferramentas (26/10/2026):** `orion-core::tool_permissions::ToolPermissions` persiste computador/web/dispensa de confirmações em `tool-permissions.json`, separado do perfil e excluído do backup. O último passo do onboarding pode conceder as três escolhas de uma vez; os arquivos são promovidos antes do marcador final. Configurações → Ferramentas usa `GET/PUT /config/tools` autenticado. A rota serializa alterações, grava audit e arquivo atômico e publica a nova configuração na política em memória. Sem arquivo, usa os opt-ins legados de ambiente, sempre com confirmação por ação. Nenhuma autorização é importada pela restauração de banco/perfil.

O registro inicial inclui ferramentas de computador/web sem executá-las. `PolicyEngine::configure_access` controla os grupos negados e a dispensa de cartões; `Agent` filtra os esquemas, revalida a disponibilidade ao executar e informa o consentimento efetivo no contexto de sistema, sem editar a persona. Dispensa vale após verificações de classe, escopo, revisão e limite e antes da auditoria final. Jobs só de leitura não usam a concessão para dispensar confirmação de leitura sensível. Auto-modificação continua exigindo aprovação específica, e pânico permanece no agente. Não há saída nova de rede: apenas autorização das ferramentas existentes; voz/câmera/captura contínua não são ativadas.

`orion-client::onboarding` mantém o rascunho em memória, com segredos ocultos no Debug e campos secretos limpos ao concluir ou fechar o formulário. A ligação `Local` oferece bootstrap/configuração/testes exclusivamente no processo; nenhuma rota HTTP pública de criação de conta foi adicionada. `orion-server::onboarding` prepara banco/login/chaves/perfil antes de montar o núcleo e publica o marcador por último. `orion-core::onboarding::Profile` contém apenas preferências; nome e idioma entram como dados delimitados no contexto.

Segredos usam o backend `windows-native` do keyring (Credential Manager). Hello usa UserConsentVerifier e a credencial local no cofre, com consentimento explícito no onboarding. A entrada por senha pode exigir Telegram antes de montar o núcleo, sem depender de um gateway configurado.

Backup `*.orion-backup`: envelope ChaCha20-Poly1305 com chave mestra embrulhada por senha/recuperação; conteúdo é banco e perfil, sem auth.db/tokens. Serviço local mantém 7 cópias e, se autorizado, envia ao Drive; restauração autenticada cria uma pasta nova e uma nova credencial. A autorização Google é uma **exceção temporária de loopback**: callback OAuth com PKCE/state, navegador do sistema, escopo `drive.file`; o app continua sem servidor HTTP permanente. O caminho de volta é manual: "Baixar backup do Drive" (`/resources/backup/drive-pull`) busca a cópia cifrada mais recente criada pelo Orion no Drive, grava num arquivo temporário exclusivo com teto de 2 GiB e só então a publica na pasta escolhida; nada é restaurado sozinho. Testes de APIs/Telegram usam apenas os endpoints oficiais escolhidos na UI.

Importadores trabalham sobre arquivos selecionados e hashes conferidos; MCPs ficam desligados, skills/plugins inativos. Históricos geram trechos/resumos locais e nunca são enviados automaticamente a modelos.

### Configurações e recursos nativos (27/10/2026)

`orion-core/runtime_preferences.rs` valida preferências sem segredos em `runtime-preferences.json`; `orion-server/rotas/resources.rs` expõe leitura/gravação autenticada, automações com revisão, backup e ações explícitas de tela/rosto/terminal. As Configurações em Dioxus ligam esses controles pelo `orion-server/src/janela_cfg.rs` (antes, `orion-app/resources.rs`). `appmode` prepara novo núcleo e substitui jobs/escutas no processo, preservando o estado antigo se a preparação falhar; não abre porta para isso.

**Canvas do Maestro (15/11/2026):** `orion-core/canvas.rs` guarda espaços, nós (`chat`, `tarefa`, `nota`, `pagina`, `moldura`) e setas em `canvas.json` (arquivo temporário e renomeação), mais qual agente é o Maestro. `orion-server/rotas/canvas.rs` expõe `/canvas` (espaços, nós, setas, `/enviar`, `/missao`), o chat por nó (`/canvas/:id/nos/:nid/chat`, só leitura, uma resposta por vez) e `/canvas-config`. O `Maestro` planeja pelo agente configurado (`ask_maestro`) e monta os nós da missão sozinho; o estado dos nós de tarefa é lido ao vivo da missão. `orion-app/canvas_ui.rs` guarda câmera, rascunhos e a escolha de zoom, e `views/maestro.rs` desenha setas, molduras e cabeçalhos num `canvas` e fixa o conteúdo dos nós com `pin` (zoom 100%); abaixo disso vira mapa de cartões. Saídas novas: processos de `claude`/`codex` por chat de nó, na pasta temporária `orion-chat-cli`, sem ferramentas; nenhum endereço de página é aberto ou buscado sem o clique do Antônio. Em 16/11/2026 entraram `POST /canvas/:id/nos/:nid/parar` (interrompe o turno do chat), `POST .../duplicar` e `PUT /canvas/:id/posicoes` (move vários nós numa gravação); o turno do chat roda em tarefa própria e a falha fica no nó como mensagem de papel `erro`, fora de qualquer prompt.

`orion-store/sources.rs` persiste Fontes no banco e filtra recuperação; o agente filtra as ferramentas relacionadas. `orion-server/native_resources.rs` mantém captura/voz em RAM, com identidade por sessão, parada e limites. Ao vivo chama o gateway sem ferramentas e memória; a transcrição por clique volta ao compositor. A fala Windows usa System.Speech local se edge-tts não estiver instalado. Legendas Windows usam cpal e Whisper internos. Tract/tokenizers executam YOLOv8 e reranker locais na CPU, sem download automático de pesos. n8n foi removido do registro e da configuração.

Na recarga do núcleo, as conexões MCP revisadas são reconstruídas com a mesma configuração, e as revisões ativas de plugins são transportadas apenas em memória. A ativação confere de novo bundle, hash, capacidades e escopo; revogar remove a revisão dessa sessão. A abertura normal do app conserva o fluxo de concessão anterior. A recarga também preserva gateway, classificador de conteúdo externo, diário e limite do compactador aplicados pela recarga da main.

## Dados

| Onde | O que guarda |
|---|---|
| `orion.db` (SQLite, pasta de dados do usuário ou `ORION_DATA_DIR`) | Sessões e mensagens; fatos; documentos e trechos com FTS5 e vetores; arestas do grafo; lembretes, prompts e usuários; `audit` (esquema v3, poda de 90 dias); `external_calls` (esquema v11, sem conteúdo); resumos de sessão; `screen_log` |
| `auth.db` | Senha em hash, sessões e tokens de dispositivo. Fica **fora** do backup |
| `orion.db`, tabelas de vida e visão (esquema v23) | `transactions`, `bills`, `price_watch` (finanças, só local); `object_sightings` (rótulos de objetos, 7 dias, sem imagem); `faces` (vetores cifrados, chave no cofre) |
| `<dados>/backups/` | Backup diário da memória, mantém 7 (`ORION_BACKUP_DIR` aponta para iCloud ou OneDrive) |
| `<dados>/` (pastas) | `mcp.json`, `plugins/`, `catalogo/`, `rotinas/`, `regras_downloads.yaml`, `capturas/`, `imagens/` |
| Vault do Obsidian (`ORION_VAULT_DIR`) | Indexado de hora em hora. Escrita só em `00 Inbox`, na pasta de captura, em `03 Recursos/Orion/Memória/` (notas de conversa, diário `ORION_VAULT_DIARIO` e relatório "Você fez", sem sobrescrever) e na nota raiz de projeto `01 Projetos/<Nome>/<Nome>.md` (criada com o projeto, nunca sobrescrita) |
| `<dados>/projetos/` | Clones de repositórios públicos do GitHub feitos ao criar projeto com `git_url` |
| `orion.db`, tabela `self_improve_items` (esquema v27) | Fila de automelhoria (F26.01): sugestão, arquivo, linha, função, trecho, evidência sem segredo, confiança e estado. `<dados>/automelhoria/eventos.jsonl` guarda os pânicos até a fila ler |

## Saídas para fora do computador

As chamadas dos provedores, serviços, ferramentas e canais gravam uma linha em `external_calls` (sem o conteúdo). Ficam fora do registro, conferido na auditoria F27.01 (19/12/2026): o atualizador, o Git do vault, o backup no Drive, o teste de chave do primeiro uso, o 2FA pelo Telegram, o `getUpdates` do Telegram, o download de modelos, o navegador guiado e os servidores MCP stdio sem `external`. Os provedores ficam em `orion-ai/src/provedores.rs`.

**Modo offline (F27.02, `ORION_OFFLINE=true`):** nenhuma das saídas abaixo acontece. `Settings::aplicar_offline` desliga o que manda dado para fora (também o que as Configurações ou o primeiro uso ligaram), e `orion_ai::rede` recusa, antes de conectar e antes do DNS, todo destino que não seja loopback. O Git do vault não faz fetch, push, ls-remote nem clone, e o atualizador lê `offline` do `update.json`, que o Orion grava ao abrir. Ficam o modelo local (embarcado ou Ollama em loopback), Whisper, OCR, visão local e as ferramentas do computador; um comando de shell que você aprova continua podendo usar a rede. Prova em [testes/2026-12-19/AUDITORIA-F27.md](testes/2026-12-19/AUDITORIA-F27.md).

| Destino | Para quê | Condição |
|---|---|---|
| Provedores de modelo (Gemini, Groq, OpenRouter, NVIDIA, Z.ai, Amazon Bedrock, Cohere, Cloudflare Workers AI, Hugging Face, Ollama nuvem, Vercel AI Gateway, Pollinations, SiliconFlow, LLM7, OVHcloud, Kilo Code, AionLabs, Gonka, OpenCode Zen ou endpoint com `url`) | Chat | Ordem em `ORION_PROVEDORES`; cota gratuita; chave com `orion chave <id>` |
| Groq (Whisper) | Transcrição de voz e de mídia | `ORION_TRANSCRIBE_API_KEY` e `ORION_TRANSCRIBE_GROQ_FALLBACK=true`; o Whisper local tem preferência |
| Gemini | Embeddings (`gemini-embedding-001`, no job e em **toda busca na memória**), visão, fala (motor padrão da voz, `ORION_VOICE_TTS_ENGINE=gemini`), imagem (`gerar_imagem`), pesquisa com Google Search | Chave do Google AI Studio (a do chat basta para ligar os embeddings); fala só com a voz ligada |
| ElevenLabs | Voz (`ORION_VOICE_TTS_ENGINE=elevenlabs`) e transcrição | Chave `ORION_KEY_ELEVENLABS`; transcrição exige o opt-in de áudio |
| Deepgram, AssemblyAI, Gladia | Transcrição (`ORION_TRANSCRIBE_PROVIDER`) | Chave `ORION_KEY_<ID>`; exige `ORION_TRANSCRIBE_GROQ_FALLBACK=true` |
| Jina, Voyage, Cohere | Embeddings (`ORION_EMBED_PROVIDER`) e rerank da memória (`ORION_RERANK_PROVIDER`) | Chave `ORION_KEY_<ID>`; rerank é opt-in |
| Stability, Pollinations | Imagem (`ORION_IMAGE_PROVIDER`) | Chave `ORION_KEY_<ID>`; só no pedido de imagem |
| Brave Search | `pesquisar_internet`, o monitor de preço e as buscas da pesquisa profunda (F21.02) | `pesquisar_internet` e pesquisa profunda: opt-in (`ORION_WEB_TOOLS`); o monitor de preço chama a ferramenta direto, com a chave do Brave e a cota |
| DuckDuckGo (`html.duckduckgo.com`) | Buscas da pesquisa profunda (F21.02) quando não há chave do Brave: sai só o texto da busca, pela netguard | Opt-in (`ORION_WEB_TOOLS`); fora no pânico e no modo offline; cada busca vai ao registro de saídas |
| Qualquer host público | `buscar_url`, ler depois, o navegador guiado (Edge ou Chrome por CDP, cada pedido conferido pela netguard), as páginas da pesquisa profunda (F21.02) e os monitores de páginas (F21.04, `vigia_de_paginas`, no ritmo que você escolheu para cada endereço) | Opt-in (`ORION_WEB_TOOLS`); pesquisa e monitores param no pânico e no modo offline e gravam cada leitura em `external_calls` (como "web", sem a URL); o navegador não grava em `external_calls` |
| Open-Meteo (geocoding e previsão) | Tempo de hoje no briefing matinal (F12.07, `orion-core/src/briefing.rs`): sai só o nome da cidade (`ORION_WEATHER_CITY`); voltam números e o código do tempo, escritos pelo próprio Orion | Opt-in (`ORION_BRIEFING_WEATHER`, Configurações › Conectores e extensões › Tempo no briefing); fora no pânico; cada uso vai ao registro de saídas |
| github.com | Clone raso de repositório público ao criar projeto com `git_url` (sem credencial, sem hooks) | Pedido seu na criação do projeto; bloqueado no pânico |
| github.com (base RustSec, F26.04) | Baixar o arquivo `.zip` da base pública de falhas do Rust (`rustsec/advisory-db`), cerca de 3 MB, para a auditoria de dependências (`orion-deps/src/update.rs`); não sai nada do computador além do pedido do arquivo | Só por clique em Configurações › Sistema › Dependências › Atualizar a base, ou com "Atualizar a base toda semana" ligado (`ORION_DEPS_AUTO_UPDATE`, desligado por padrão); bloqueado no pânico; cada uso vai ao registro de saídas. Verificar não usa rede (lê a base local ou a cópia do cargo-audit) |
| api.github.com (F11.05) | Aba GitHub do painel do chat: PRs abertos, CI, arquivos alterados e comentários por linha do repositório `origin` do projeto; publica comentário e resposta que você escreveu (`orion-core/src/github.rs`, rotas `/github/prs…`) | Só ao abrir a aba ou clicar em Publicar; token `ORION_GITHUB_TOKEN` do cofre (D06), sem token só lê repositório público e não comenta; bloqueado no pânico; o que volta só aparece na tela, nunca entra no prompt |
| Microsoft (edge-tts) | Fala das respostas, como reserva da fala do Gemini (ou `ORION_VOICE_TTS_ENGINE=edge`) | Voz ligada e `edge-tts` no PATH; corte com `ORION_VOICE_SPEAK=false`; só o texto da resposta sai |
| Telegram | Desligado desde 20/12/2026 (M3 adiada): o bot não sobe. Quem já ligou o 2FA continua recebendo o código e o aviso de senha errada na janela, que vão direto pela API, sem o bot | Token e IDs permitidos; default-deny; o polling continua no pânico, para aceitar `/panico sair` |
| Servidores MCP (Google Workspace, navegador, outros) | Ferramentas externas | Conforme `mcp.json`; classe de risco do arquivo |
| Servidores MCP do catálogo (GitHub em `api.githubcopilot.com`, Linear em `mcp.linear.app`) | Ferramentas do conector que você adicionou (F19.05) | Só depois de você adicionar em Configurações › Conectores e extensões; token no cofre do SO; classes do catálogo; cada chamada no registro de saídas |
| CLIs delegadas (`claude -p`, `codex exec`, `agy -p`) e a nuvem (`claude --cloud`, `codex cloud exec`, opt-in `ORION_NUVEM`) | Tarefa pesada, com as assinaturas oficiais; também o Maestro (plano pelo agente escolhido em Configurações > Terminais, subtarefas por esforço) e os chats do canvas (Claude ou Codex, pasta temporária vazia, sem ferramentas) | Tempo-limite, pasta de trabalho definida, contador diário; no Maestro, plano com CLI só roda depois do botão Aprovar |
| Modelo local embarcado (`orion-llama.exe`) ou Ollama opcional | Reserva, sem ferramentas e sem saída de dados | `ORION_LOCAL_MODEL_PATH` para GGUF instalado; legado `ORION_LOCAL_MODEL`/loopback |
| Hugging Face (pesos) | Instalar GGUF, Whisper e modelos de visão | Seleção explícita no orion-setup ou na tela Modelos do app; catálogo com revisão, tamanho e SHA-256 fixados |
| PyPI (`files.pythonhosted.org`) e NuGet | Detector de fala Silero (F15.05): o wheel oficial `silero-vad` 6.3, do qual só sai o `silero_vad.onnx`, e o ONNX Runtime que roda ele; nada do Antônio sobe | No orion-setup, junto do Whisper da palavra (falha não para a instalação), ou por clique em Configurações › Voz e câmera › Detector de fala Silero; pacote e arquivo extraído com tamanho e SHA-256 fixados no catálogo |
| github.com (Releases) | Atualizador: feed assinado e arquivos novos; instalador online | Tarefa diária do Windows (12:30, como SYSTEM), ligada pelo instalador; sem opção na tela; desliga com o modo offline |
| `origin` do vault (em geral github.com) | Sincronização do vault: fetch, junção e push | Ligada por padrão (`ORION_VAULT_SYNC`): ao abrir, a cada 15 min, ao fechar e antes de gravar nota; só se o vault tem `origin` |
| Google (OAuth e Drive) | Backup diário no Google Drive | Escolhido no primeiro uso (`drive_backup`) |
| Catálogos de plugins | Índice remoto e pacote | `ORION_PLUGIN_CATALOGS` (vazio por padrão); SHA-256 fixado no índice |
| Servidores de autorização OAuth de MCP | Conectar conta de um servidor MCP remoto | Pedido seu na tela de conexões |
| Sites de vídeo (yt-dlp) | `orion transcrever <link>` | Comando seu; o link passa pela netguard |
| Provedor da chave | Botão "Testar" do primeiro uso | Pedido seu |
| NuGet da Microsoft | ONNX Runtime DirectML e DirectML do motor de visão | Só seleção explícita no instalador; versão, tamanho e SHA-256 fixados |
| Gateway de visão e CLIs de assinatura (`ORION_VISION_ORDER`) | Foto da câmera (`ver_camera`, `/camera`) e quadros da voz ao vivo, quando ligados | `ORION_CAMERA=true`; `ver_camera` sempre confirma; cada uso vai ao registro de saídas |
| Pesquisa na web (Brave ou Google, conforme o provedor) | Só o nome do produto cadastrado no monitor de preço | Opt-in (`ORION_WEB_TOOLS`) e cota gratuita; o preço que volta é guardado |
| Base do RustSec (pelo `cargo audit`) e índice do crates.io (pelo `cargo outdated`) | Varredura da automelhoria (F26.01): baixa dados públicos de vulnerabilidades e versões; nada do Antônio sobe | Automelhoria ligada, repositório configurado, ferramenta instalada e computador livre (F26.03); cada uso vai ao registro de saídas |
| api.github.com (F26.01) | Anotações do CI do commit atual do repositório do Orion, para a fila de automelhoria (só leitura) | Automelhoria ligada; o mesmo token da aba GitHub (D06) |
| Provedores de modelo e de transcrição (os mesmos de cima) | Ata de reunião "com a nuvem" (F20.06, `orion-core/src/reunioes.rs`): a transcrição vai ao modelo e, sem Whisper local, o áudio em trechos de 5 min ao provedor de transcrição | Clique seu em "Gerar ata com a nuvem", depois de uma gravação que você mesmo começou; recusado no pânico. "No computador" não sai nada |
| Navegador padrão (busca do Google, link, `mailto:`) | Click to Do (F20.05): abrir a pesquisa do texto clicado, o link lido na tela ou o e-mail | Clique seu na ação; o texto vai só como termo da busca ou endereço conferido (`http`/`https`, e-mail válido) |
| 1.1.1.1 e 8.8.8.8 (porta 443) e o DNS do sistema | `diagnosticar_rede` (F25.08): só abre e fecha uma conexão TCP para medir o tempo e resolve `www.google.com`; nenhum dado vai junto | Pedido no chat, com as ferramentas do computador ligadas; fora no pânico; cada tentativa vai ao registro de saídas |

Não saem do computador: finanças, rosto, rótulos de objetos, presença, detecção local e legenda ao vivo.

## Fluxos

- **Mensagem.** Canal (Telegram, navegador, voz) → login → contexto (persona, fatos, memória relevante, histórico, e resumo se a conversa for longa) → agente chama o modelo com as ferramentas → cada pedido passa pela política: leitura roda direto, escrita roda e fica no audit, execução e destrutiva pedem aprovação no próprio canal → resposta em streaming → gravação. Consolidação e resumos rodam depois, em job.
- **Aprovação.** Cartão no canal, com botão. Vale por 10 minutos, uso único, e só para os argumentos exatos. Voz e frase nunca aprovam.
- **Voz.** Transcrição (Groq) → texto mostrado antes da resposta → turno comum, com memória, política e audit. A palavra de ativação e as palmas só abrem o microfone ou a janela, e a detecção é local.
- **Conteúdo externo.** Marcado como dado. Depois de lido, a sessão pede confirmação para escrita, execução e rede com destino escolhido pelo modelo.
- **Câmera.** Só com pedido seu (`ver_camera`, `/camera`, a paleta ou o botão da voz ao vivo). A foto vai ao modelo de visão, é descartada logo depois e cada uso fica registrado. Vigília e presença são locais: só rótulo, sem imagem, e a tela só é bloqueada com a sua confirmação.
