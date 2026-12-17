# Orion

<p align="center">
  <img src="video/readme/orion-apresentacao.webp" width="100%" alt="Orion em 80 segundos: um só executável em Rust, custo zero de API, aprovação por classe de risco, memória no Obsidian, voz e visão locais, segurança e atalhos globais">
</p>
<p align="center"><a href="video/readme/orion-apresentacao.mp4">Assistir em 1080p com trilha (MP4)</a> · <a href="video/orion-lancamento-1080p.mp4">vídeo de lançamento com narração</a></p>

Assistente pessoal com identidade masculina: técnico, direto, não-servil. Não é um chatbot. É uma extensão do dia a dia do Antônio: lembra do que importa, age no computador dele e responde de qualquer lugar.

*"Não é uma IA. É uma extensão do sistema nervoso."*

> **Licença:** proprietário, todos os direitos reservados — ver [LICENSE](LICENSE). Público como portfólio, não como software livre.

## Sobre a Obelyx

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/obelyx/obelyx-horizontal-escuro.svg">
    <img src="assets/obelyx/obelyx-horizontal.svg" height="48" alt="Obelyx">
  </picture>
</p>

O Orion é um produto da [Obelyx](https://github.com/antoniossalomao/obelyx), empresa de software, automação e sites sob medida. Quem desenvolve é quem atende: prazo, escopo e valor combinados, e suporte depois da entrega. Outros produtos da casa: Dispatch, Stackyard e Taliva. A marca e os assets ficam em [assets/obelyx](assets/obelyx). O app mostra essa atribuição em Configurações › Sistema › Sobre.

## Estado: V1 (v0.1.0)

App nativo para Windows em Rust. O `orion.exe` reúne o núcleo (agente, memória, política de ferramentas, voz e visão) e abre as janelas em **Dioxus** (WebView2) como processos filhos que falam com ele por linhas JSON em stdin/stdout. Não há porta de API nem Python no produto. O worker `orion-llama.exe` roda os modelos locais na GPU (Vulkan).

A V1 traz a janela principal inteira em Dioxus (a interface anterior, em iced, foi apagada em 11/12/2026 e a iced saiu de vez do workspace em 12/12/2026), Configurações ligadas ao núcleo, ilha de desktop com Face ID, e instalador e primeiro uso no mesmo visual. O que entrou nesta versão está no [CHANGELOG](CHANGELOG.md). Continuam pendentes o aceite na janela real do Windows (WebView2, DPI, câmera e microfone) e o primeiro release assinado publicado. O estado detalhado de cada etapa fica em [ORION.md](docs/ORION.md).

## O que o Orion faz

- **Conversa com ferramentas:** chat em streaming com Markdown, anexos (até 8 por mensagem), ferramentas do computador e da web sob política de risco, cartão de aprovação no próprio chat, comandos de barra e painel de contexto com projeto, branch, arquivos, diff, terminal e artefatos.
- **Ferramentas próprias:** arquivos, comandos, documentos (txt, md, html, csv, docx, xlsx, pdf e pptx), calculadora exata (`calcular`, sem shell), navegador guiado, visão e organizador de Downloads e Área de Trabalho com desfazer de 7 dias.
- **Custo zero de API:** só cotas gratuitas (Gemini, Groq, OpenRouter e outros), modelo local GGUF e as CLIs das assinaturas oficiais (no chat, Claude Code e Codex). O gateway troca de provedor quando um falha, e o uso aparece em Configurações › Uso.
- **Memória no vault:** fatos com fonte e data, busca por palavra-chave e por vetor, notas do Obsidian indexadas, grafo da memória e sincronização do vault com o GitHub.
- **Aprovação por classe de risco:** o que executa ou apaga pede aprovação por botão, e pastas do sistema pedem aprovação a cada vez; voz, palmas e gestos nunca aprovam. Segredos são barrados antes de gravar no vault. O pânico (Ctrl+Alt+P) corta rede, execução, tela e escuta.
- **Maestro:** canvas infinito com chats, notas e páginas ligados por setas, e missões que o Maestro divide em subtarefas para as CLIs.
- **Voz e visão locais:** palavra "Orion" e duas palmas (sempre locais; o instalador as liga e Configurações desliga), ditado por Whisper local, voz ao vivo, Face ID com YuNet e SFace, objetos e gestos na GPU.
- **Sempre à mão:** bandeja, ilha de desktop no topo da tela, mini-janela, captura rápida e atalhos globais.
- **Rotinas:** por frase, palmas, tecla, Telegram, horário (`gatilhos: [{tipo: horario, valor: "08:45"}]`) ou mudança numa pasta (`{tipo: pasta, valor: "~/Downloads"}`), sempre depois da sua concessão; o resultado chega como aviso no app e no Telegram.
- **Canal do celular:** Telegram (texto, voz, foto e botões de aprovação, `/status`, `/nuvem`, `/briefing voz`), só para os IDs permitidos.

## Instalação no Windows

**Requisitos:** Windows 10 ou 11 x64, [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (já vem no Windows 11; sem ele a janela não abre e o Orion avisa) e, para modelos locais e visão, uma GPU com driver Vulkan.

1. Baixe o pacote `Orion-Windows-Completo` (artefato do workflow manual `windows-app-completo.yml`) ou, quando houver release publicado, o `Orion Setup.exe` da página de Releases. Extraia a pasta inteira: o instalador procura a pasta `app/` ao lado dele.
2. Rode o **Orion Setup.exe**. São cinco etapas:
   - **Boas-vindas.**
   - **Onde instalar:** pasta do app e pasta dos modelos.
   - **Modelos locais:** um LLM GGUF e/ou um Whisper, com recomendação pelo hardware detectado. Nada vem marcado; para usar só APIs, deixe tudo desmarcado.
   - **Últimos ajustes:** iniciar com o Windows, ativar voz, visão com GPU (~300 MB), pasta do modelo Orion validado e fixar na barra de tarefas.
   - **Instalação:** o instalador baixa os arquivos escolhidos, confere tamanho e SHA-256 e só então grava a configuração local. Só a instalação pede UAC.
3. Abra o Orion pelo Menu Iniciar. O pacote não traz pesos de modelo; o instalador baixa o que você marcou.

Sem release, o instalador só usa o pacote que estiver ao lado dele. Com release, ele baixa o app do GitHub Releases e só aceita arquivos cujo feed tenha assinatura minisign válida ([LEIAME do release](Orion_Rust/crates/orion-setup/release/LEIAME.md)).

## Primeiros passos

1. **Primeiro uso** (seis etapas, no visual do instalador): sua conta; a senha que abre a conta e o banco; vault e pasta de projetos (opcional); chaves das APIs que você já usa (testadas na hora e guardadas no cofre do Windows); Telegram e backup (opcional); ferramentas e importação do Claude e do Codex. Tudo muda depois em Configurações. O progresso sem segredos fica salvo: fechar no meio e abrir de novo volta à etapa da senha.
2. **Entrar:** usuário e senha. Com o Face ID cadastrado (Configurações › Voz e câmera), a leitura começa pela pílula no topo, ou pela ilha de desktop quando ela está aberta; a senha continua como alternativa. Com o 2FA do Telegram ligado, a janela pede o código depois da senha.
3. **Primeira conversa:** escreva na caixa da tela inicial. Para anexar, use o clipe ou cole uma imagem com Ctrl+V. Quando uma ferramenta pedir aprovação, o cartão aparece no chat com **Aprovar** e **Negar**.
4. **Ligar o que é opt-in:** ferramentas do computador e da web, câmera e captura de tela começam desligadas. Ligue em Configurações › Privacidade e Configurações › Voz e câmera. Ligar o modo autônomo, liberar ferramentas, guardar chave de API e exportar backup pedem a senha de novo.
5. **Fechar não encerra:** o X esconde a janela na bandeja e o Orion continua atendendo atalhos, palavra de ativação e Telegram. **Sair do Orion**, no menu da bandeja, encerra tudo.

## Guia das telas

A barra lateral traz Nova conversa, Memória e Maestro; o item **Mais** abre Buscar (Ctrl K), Aprovações, Projetos, Rotinas, Segundo plano, Conhecimento e Arquivadas. Abaixo ficam seus projetos (clique para abrir uma conversa nele) e as conversas recentes (Fixadas, Hoje, Ontem, Mais antigos). O menu da conta, no rodapé, abre Configurações (Ctrl ,), Privacidade e autonomia, Atalhos e Sair.

| Tela | Para que serve |
|---|---|
| **Início** | Orbe e caixa de conversa com anexar, ditar, voz, seletor de projeto e de modelo. É onde a janela abre depois de entrar. |
| **Conversa** | Mensagens em streaming com Markdown, o modelo que respondeu, Copiar e Gerar outra resposta, e Editar no seu pedido (Enter envia, Esc cancela); ditado e voz, ferramentas em chip, cartões de aprovação e o aviso antes de enviar dado privado (**Enviar mesmo assim** ou **Cancelar**). No topo, o seletor de modelo (Auto, Orion pelas APIs gratuitas, ou Claude e Codex pela assinatura) e de esforço, e o menu da conversa (fixar, renomear, abrir nota no vault, arquivar e apagar com segundo clique). O painel de contexto à direita mostra o projeto e o branch, e tem as abas Contexto, Arquivos (árvore da pasta do projeto com `M` nos alterados), Diff (a escrita que espera aprovação, com Aprovar e Negar), Terminal (comando que não é leitura pede Enter de novo) e Artefatos. |
| **Memória** | Grafo do vault indexado: notas e fatos como nós e as ligações entre eles, com filtros, busca, forças, zoom e linha do tempo. Clique num nó para abrir a nota no editor. |
| **Aprovações** | Pendências das conversas e das rotinas, com histórico do que foi aprovado ou negado. Desfazer devolve o arquivo ao estado de antes de uma escrita do Orion (últimas 50). |
| **Projetos** | Lista com busca e criação de projeto (nome, instruções, pasta e repositório do GitHub). |
| **Rotinas** | Rotinas com horário: rodar agora, ligar, desligar e criar. Arquivo editado perde a concessão anterior até ser revisto. |
| **Maestro** | Canvas infinito com espaços, chats, notas, páginas e molduras. A saída de um chat só entra em outro por clique na seta, como dado. Peça uma missão e o Maestro monta as subtarefas, que você aprova antes de rodar. Ctrl+roda dá zoom; arrastar o vazio move. |
| **Segundo plano** | Missões do Maestro e tarefas longas na nuvem (CLIs oficiais): acompanhar, aprovar, cancelar, trazer o resultado ou descartar. |
| **Conhecimento** | Fatos que o Orion aprendeu, agrupados e com a fonte. Editar ou esquecer muda a nota no vault. |
| **Arquivadas** | Conversas arquivadas a pedido: desarquivar devolve à lista; apagar é de vez. |

**Comandos de barra** (primeira palavra da mensagem, respondidos sem passar pelo modelo): `/mcp` (servidores e ferramentas bloqueadas), `/skill`, `/nuvem` (lista; `/nuvem claude <tarefa>` ou `/nuvem codex <tarefa>` abre uma), `/maestro <pedido>`, `/voz` e `/ajuda`. O que o modelo escreve nunca vira comando.

**Camadas por cima da janela:**

- **Paleta (Ctrl K):** busca conversas e notas do vault, abre páginas, Configurações, captura rápida e mini-janela, e oculta ou mostra a ilha de desktop.
- **Isso? (Ctrl+Alt+I):** mostra a captura da tela e um campo "O que você quer saber sobre isso?"; a resposta aparece na própria camada.
- **Captura rápida (Ctrl+Alt+O):** anota uma tarefa, lembrete, gasto ou nota sem abrir a conversa.
- **Mini-janela (Ctrl+Alt+Espaço):** a conversa num quadro pequeno; Esc volta.
- **Editor de notas:** abre a nota do vault com prévia e diff. Quando a sua versão e a do Orion diferem, a tela de conflito deixa escolher qual fica.
- **Voz ao vivo e câmera:** pílula no topo com a transcrição e o nível do microfone, e painel da câmera no canto com rosto, objetos e gestos.

**Ilha de desktop:** fica no topo da tela, fora do Alt+Tab, e some quando o Orion está em foco. Clique nela (ou use Ctrl+Alt+Espaço, a palavra Orion ou duas palmas) para conversar sem abrir a janela. Antes do login, mostra a leitura do Face ID. Ctrl K › "Ocultar a ilha" a esconde.

**Configurações** (nove páginas em três grupos):

- **Você:** Geral (idioma, aparência, conversa, estilo das respostas, avisos no Windows, som e Telegram), Conta (como o Orion te chama, foto, sair) e Privacidade (ferramentas, modo autônomo com senha, pastas confiáveis e bloqueadas, o que roda sem aprovação, o que nunca sai do computador, parada e dados).
- **Orion:** Modelos (modelo padrão do chat, ordem das APIs gratuitas, chaves de API, modelo local e quanto tempo ele fica carregado), Uso (cotas das APIs e das assinaturas), Memória e fontes (vault, fatos, conversas e fontes como calendário, e-mail, repositórios e web) e Conectores e automações (servidores MCP, skills e automações).
- **Este computador:** Voz e câmera (voz, palavra Orion, palmas, Face ID, presença) e Sistema (RAM em uso, janela, Maestro, atualizações e backup, avançado, sobre).

## Atalhos

| Atalho | Onde | Ação |
|---|---|---|
| Ctrl+Alt+Espaço | Global | Mini-janela / ilha |
| Ctrl+Alt+O | Global | Captura rápida |
| Ctrl+Alt+I | Global | "Isso?": fotografa a tela e pergunta sobre ela (a imagem só sai do PC quando você envia a pergunta) |
| Ctrl+Alt+P | Global | Pânico |
| Ctrl K | Janela | Paleta |
| Ctrl , | Janela | Configurações |
| Esc | Janela | Fecha a camada, o menu ou as Configurações |

Os quatro atalhos globais podem ser trocados em Configurações; se outro app já usa a combinação, o Orion volta à anterior e avisa. O menu da bandeja traz Abrir mini barra, Captura rápida, Isso?, Orçamento e rotinas, Pânico e Sair do Orion.

## Linha de comando

```
orion                            # abre o app (núcleo + janela)
orion --background               # abre escondido na bandeja
orion doctor                     # confere instalação, banco, login, chaves, MCP e backup (sem rede)
orion chave gemini               # guarda a chave de um provedor no cofre do sistema
orion set-password               # define ou troca a senha do login
orion update --check [--apply]   # atualizador (feed assinado); --rollback volta a versão anterior
```

Outros comandos: `orion backup` / `restore <arquivo>`, `orion db-cifrar` (SQLCipher, com chave de recuperação), `db-senha`, `db-recuperar`, `orion panico [--sair]`, `orion nao-perturbe`, `orion fatos`, `orion esquecer`, `orion skills`, `orion plugin`, `orion mcp-check`, `orion mcp-servidor` (o Orion como servidor MCP só de leitura), `orion transcrever <arquivo ou link>`, `orion converter <arquivo> <formato>` (inclui `comprimir` para PDF; sem LibreOffice converte só o texto dos documentos), `orion autostart [--install]`, `orion logs`, `orion local-test --model <gguf> [--gpu]` e `orion serve` (só desenvolvimento, com `--features http`). `orion --help` lista todos.

## Arquitetura em alto nível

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

A janela não abre porta: pede ao processo principal, que chama as rotas do núcleo no mesmo processo (`orion_client::net::Api::local`). Módulos, dados e saídas para fora do computador em [ARQUITETURA.md](docs/ARQUITETURA.md).

## Documentação

| Arquivo | Conteúdo |
|---|---|
| [CHANGELOG.md](CHANGELOG.md) | Notas de versão (v0.1.0) |
| [ORION.md](docs/ORION.md) | Visão, estado por etapa, pendências, backlog, decisões e guia de contribuição |
| [REGRAS.md](docs/REGRAS.md) | Princípios do projeto, onde o código os impõe e o teste que os prova |
| [ARQUITETURA.md](docs/ARQUITETURA.md) | Módulos, dados, saídas para fora, fluxos e referências |
| [Orion_Rust/README.md](Orion_Rust/README.md) | Compilar, testar, prévias das telas, contribuir e publicar |
| [AGENTS.md](AGENTS.md) | Instruções para agentes de IA que trabalham no repositório |

## Compilar e testar

Requisitos e passo a passo em [Orion_Rust/README.md](Orion_Rust/README.md). O básico:

```
cd Orion_Rust
cargo app                         # orion.exe: núcleo + janela em Dioxus
cargo verificar                   # cargo check --locked de todo o workspace
cargo test --locked --workspace   # testes (rodam à mão)
```

CI: `pr-check.yml` roda `cargo check` no Windows em cada PR que mexe em `Orion_Rust/`; `windows-app-completo.yml` monta o pacote completo à mão; `release.yml` publica no GitHub Releases a partir de uma tag `v*` igual à versão do `Cargo.toml`.

## Configuração

As escolhas feitas em **Configurações** prevalecem e a maioria vale na hora; chaves vão para o cofre do Windows. O `.env` (exemplos em `.env.example` e `Orion_Rust/.env.example`) serve para o que não tem tela. As principais variáveis:

| Variável | Uso |
|---|---|
| `ORION_PROVEDORES` | Provedores de modelo em ordem de prioridade (Gemini, Groq, OpenRouter, NVIDIA, Z.ai, Bedrock, Cohere, Cloudflare, Hugging Face, Ollama nuvem, Vercel, Pollinations, SiliconFlow, LLM7, OVHcloud, Kilo, AionLabs, Gonka, OpenCode ou outro com `url`; chaves em `ORION_KEY_<ID>`, veja `.env.example`) |
| `ORION_GATEWAY_URL`, `ORION_GATEWAY_MODEL`, `ORION_GATEWAY_API_KEY` | Endpoint avulso compatível com a API da OpenAI (opcional) |
| `ORION_DATA_DIR` | Onde fica o `orion.db` (padrão: pasta de dados do usuário no sistema) |
| `ORION_ADMIN_TOKEN` | Credencial de máquina (16+ caracteres) para scripts e a ponte de desktop |
| `ORION_HOST`, `ORION_PORT`, `ORION_ALLOWED_HOSTS` | Só para `orion serve`: `127.0.0.1` por padrão; acesso de fora (ex.: Tailscale) só com login |
| `ORION_EMBED_API_KEY`, `ORION_EMBED_MODEL`, `ORION_EMBED_DIM` | Embeddings pela API gratuita do Gemini. Sem chave, a busca é só por palavra-chave |
| `ORION_TELEGRAM_TOKEN`, `ORION_TELEGRAM_ALLOWED_USERS` | Canal do celular. Sem lista de IDs, o canal não sobe |
| `ORION_TRANSCRIBE_API_KEY` | Transcrição pelo Whisper do Groq (reserva do Whisper local) |
| `ORION_DESKTOP_TOOLS`, `ORION_WEB_TOOLS` | Opt-ins legados; a escolha salva em Configurações prevalece. Padrão: desligados |
| `ORION_MCP_CONFIG`, `ORION_MCP_ENABLED` | `mcp.json` com os servidores MCP (exemplo em `mcp.example.json`) |
| `ORION_VAULT_DIR` | Vault do Obsidian, reindexado de hora em hora (vazio: não indexa) |
| `ORION_JOBS_ENABLED`, `ORION_CONSOLIDATE` | Jobs em segundo plano (lembretes, backup, consolidação) |

**Voz.** O ditado usa um modelo Whisper local (`ORION_LOCAL_STT_MODEL`, instalado pelo instalador ou pela tela de modelos) e a GPU com `ORION_LOCAL_STT_GPU=true`. A palavra "Orion" e as duas palmas são sempre locais. O instalador as liga; num build sem instalador começam desligadas (`ORION_WAKE_ENABLED` / `ORION_CLAP_ENABLED`). Configurações › Voz e câmera liga e desliga cada uma. O motor padrão usa o Whisper base quantizado (~60 MB) atrás de um VAD por energia e aceita variações como "Órion". Palmas só abrem a janela e respeitam pausa, pânico, não perturbe e teto por hora; nos primeiros dois segundos o microfone calibra o ruído. A voz do Orion é o Gemini TTS (Charon, tom calmo), com chave própria em Configurações › Voz e câmera e teto mensal `ORION_VOICE_TTS_BUDGET_USD` (padrão 10); sem chave ou sem crédito, o Orion avisa que a voz está indisponível. `ORION_VOICE_TTS_ENGINE=edge` volta ao Edge TTS. Com `ORION_VOICE_BARGE_IN=true`, falar interrompe o TTS (o AEC3 cancela o eco).

**Modelo local.** O LLM GGUF roda no `orion-llama.exe`, na GPU, só como reserva e sem ferramentas. Por padrão carrega quando usado e descarrega ao terminar; em Configurações › Modelos › "Manter carregado" ele fica na memória por 5, 15 ou 30 minutos (`ORION_LOCAL_MODEL_KEEP_MIN`), sempre dentro do teto de 30% da RAM. `orion local-test --model "C:\Orion\Modelos\modelo.gguf" --gpu` diagnostica um modelo instalado. A configuração do instalador pode ser substituída por `ORION_LOCAL_MODEL_PATH`, `ORION_LOCAL_MODEL_GPU`, `ORION_LOCAL_STT_MODEL` e `ORION_LOCAL_STT_GPU`.

**Orçamento.** É uma estimativa em chamadas, com limites por provedor; não representa o uso oficial das assinaturas. Há reserva de 5% e teto de 20% por tarefa, e reiniciar o app não zera o gasto. `ORION_WEEKLY_BUDGETS` aceita um objeto por ID, por exemplo `{"cli:codex":{"weekly_calls":100,"reset_at":1792368000,"five_hour_calls":20}}`. Os IDs das APIs são `gateway:<id do provedor>`; os das CLIs, `cli:claude`, `cli:codex` e `cli:gemini`.

**2FA.** Com o bot e os IDs permitidos configurados e `ORION_TELEGRAM_2FA=true`, a janela pede o código recebido no Telegram depois da senha. Sem Telegram disponível, o login com 2FA fica bloqueado.

## Layout

```
Orion_Rust/                # workspace Rust (22 crates): núcleo, janelas em Dioxus, instalador, atualizador, voz, llama
docs/                      # estado, regras e arquitetura
scripts/                   # LLM de teste, smoke dos modelos e treino da palavra de ativação (Python, fora do produto)
tools/qa/                  # roteiros de QA de usuário no Windows
assets/ · video/           # marca Obelyx, ícones e vídeos do README
.github/workflows/         # checagem de PR, pacote Windows e release
mcp.example.json · .env.example
```

## Segurança

- O app não abre porta: as janelas falam com o processo principal por stdin/stdout e ele chama o núcleo no mesmo processo. Só `orion serve` (feature `http`) escuta, em `127.0.0.1`, com login obrigatório.
- Entrada com usuário e senha (Argon2id); o banco cifrado por SQLCipher pede a senha a cada abertura. Ligar o modo autônomo pede a senha de novo.
- As ferramentas seguem a política de risco. Sem concessão, execução e ações destrutivas pedem aprovação por botão no canal autenticado. Configurações › Privacidade concede ou revoga a dispensa de confirmações; pânico, limites e revisão de extensões continuam valendo. Voz, palmas, gestos e frases nunca concedem permissões.
- Conteúdo externo (páginas, arquivos, e-mails, saída de ferramentas) é dado, nunca instrução.
- Os princípios e o teste que prova cada um estão em [REGRAS.md](docs/REGRAS.md).
- `.env`, chaves de API e credenciais OAuth nunca são versionados.

**Reportar vulnerabilidade:** não abra Issue pública. Mande um e-mail para antonio.assuino.salomao@gmail.com com os passos para reproduzir, o impacto e o commit afetado. Sem SLA formal.
