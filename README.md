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

## Estado

App nativo para Windows em Rust: `orion.exe` reúne interface iced e núcleo no mesmo processo, sem porta de API e sem Python obrigatório. O worker opcional `orion-llama.exe` atende modelos locais. O código inclui diário no vault, Windows Hello, anexos e configurações reais de recursos; o aceite de dispositivos, a distribuição assinada e o release publicado continuam pendentes. O estado detalhado fica em [ORION.md](docs/ORION.md).

O [PR #62](https://github.com/antoniossalomao/Orion/pull/62) foi mergeado em 27/10, com a main do PR #61, removendo n8n e ligando os recursos às configurações e ações do app. Os 550 testes existentes e verificações com modelos ONNX reais passaram. O [pacote Windows atualizado](https://github.com/antoniossalomao/Orion/actions/runs/40604552924/artifacts/12782072444) foi gerado e conferido, com app e instalador, SQLCipher e sem pesos/worker de IA local. A interface usa GPU automaticamente quando disponível; transcrição e modelos ONNX usam CPU neste pacote. Extraia o ZIP inteiro e mantenha a pasta `cpu` junto de `Orion Setup.exe`. O pacote manual não é um release assinado.

## Telas

Renderizadas pelo `orion-snap` a partir de dados de exemplo.

| Primeira execução | Início |
|---|---|
| ![Onboarding](assets/screenshots/00-onboarding-1-conta.png) | ![Início](assets/screenshots/02-inicio.png) |
| **Conversa** | **Aprovações** |
| ![Conversa](assets/screenshots/03-chat-ram.png) | ![Aprovações](assets/screenshots/11-aprovacoes.png) |
| **Projetos** | **Memória** |
| ![Projetos](assets/screenshots/10-projetos.png) | ![Memória](assets/screenshots/20-memoria.png) |
| **Configurações** | **Privacidade** |
| ![Configurações](assets/screenshots/17-cfg-painel.png) | ![Privacidade](assets/screenshots/33-cfg-privacidade.png) |

## Documentação

| Arquivo | Conteúdo |
|---|---|
| [ORION.md](docs/ORION.md) | Visão, estado por etapa, pendências suas, plano Rust, backlog e decisões |
| [REGRAS.md](docs/REGRAS.md) | Princípios do projeto, onde o código os impõe e o teste que os prova |
| [ARQUITETURA.md](docs/ARQUITETURA.md) | Módulos, dados, saídas para fora, fluxos e referências |
| [ORION_MELHORIAS_PRE_V1.md](docs/ORION.md#melhorias-pre-v1) | Pendências e critérios para concluir a v1 |
| [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/9d5deb9f0132e5e4b6538d340d0b9eb061d6de43/Memorias%20Do%20Projeto/ORION_LEGADO.md) | Operação do Python antigo (referência histórica), o legado e a tabela de opt-ins |
| [Roadmap pós-v1](docs/ORION.md#melhorias-pos-v1) | Planejamento após a v1 |
| Protótipos | [Interface](docs/ORION_UI_MOCKUP.html) e [instalador](docs/ORION_INSTALADOR_PROTOTIPO.html) |
| [AGENTS.md](AGENTS.md) | Instruções para agentes de IA que trabalham no repositório |

## Como rodar

Requisitos: Windows 11 e Rust 1.91 ou superior para compilar. Instalado pelo `Orion Setup.exe`, basta abrir o Orion: ele pede a senha (a mesma abre o banco cifrado, quando ligado).

```
cd Orion_Rust
cargo run -p orion-server             # abre o app (janela + núcleo no mesmo processo)
cargo run -p orion-server -- --background   # abre escondido na bandeja
orion chave gemini                    # guarda a chave do provedor no cofre do SO
orion set-password                    # senha do login
orion update --check [--apply]        # atualizador (feed assinado); --rollback volta a versão
```

Comandos úteis: `orion mcp-check` (servidores do `mcp.json`), `orion backup` / `restore <arquivo>`, `orion autostart [--install]`, `orion panico`, `orion transcrever <arquivo ou link>`, `orion verify-export <pasta>`, `orion db-cifrar` (banco cifrado por SQLCipher) e `orion serve --features http` (só desenvolvimento). Atalhos globais: Ctrl+Alt+Espaço (mini barra), Ctrl+Alt+O (captura rápida), Ctrl+Alt+I ("Isso?"), Ctrl+Alt+P (pânico).

## Configuração

Abra **Configurações** no app:

- **Ferramentas:** autorize computador/web uma vez e escolha se haverá confirmação por ação; é possível revogar depois.
- **Voz:** habilite a voz por clique e escolha um modelo Whisper local. Palavra Orion exige bundle validado; conversa ao vivo tem duração limitada e não usa memória nem ferramentas. GPU de transcrição exige pacote compilado com Vulkan.
- **Câmera:** habilite os recursos desejados e configure os modelos/provedor necessários. Há ações para descrever foto/tela e cadastrar/apagar o rosto local.
- **Fontes e Memória:** escolha as fontes, fatos e conversas que entram na recuperação; o reranker opcional exige modelo ONNX e tokenizer locais.
- **Privacidade:** ajuste memória da tela, exclusões, retenção e históricos. A captura começa somente após o opt-in correspondente.
- **Automações e pesquisa:** configure jobs, horários/tópicos e edite rotinas ou regras de Downloads. Salvar um arquivo revoga a concessão anterior; revise e conceda para executar.
- **Conectores:** cadastre/edite MCP, autorize contas, vincule calendário e instale/revise plugins. Cada serviço continua precisando de endereço e credenciais próprios.
- **Sistema:** configure pastas e backups, exporte/restaure o arquivo cifrado e ajuste início com Windows/atalho global. Restaurar cria outra pasta.

Para recursos, use **Salvar e aplicar**: o núcleo é atualizado no mesmo processo, preservando conexões e revisões da sessão. Fontes e permissões de ferramentas valem imediatamente. Modelos e contas não vêm incluídos no pacote.

O arquivo de exemplo é `.env.example`; as escolhas salvas no app prevalecem para os recursos correspondentes. As principais variáveis:

| Variável | Uso |
|---|---|
| `ORION_ADMIN_TOKEN` | Credencial de máquina (16+ caracteres) para scripts e a ponte de desktop |
| `ORION_PROVEDORES` | Provedores de modelo em ordem de prioridade (Gemini, Groq, Cerebras, OpenRouter, Mistral, GitHub Models, NVIDIA, Z.ai ou outro com `url`) |
| `ORION_GATEWAY_URL`, `ORION_GATEWAY_MODEL`, `ORION_GATEWAY_API_KEY` | Endpoint avulso compatível com a API da OpenAI (opcional) |
| `ORION_DATA_DIR` | Onde fica o `orion.db` (padrão: pasta de dados do usuário no sistema) |
| `ORION_HOST`, `ORION_PORT`, `ORION_ALLOWED_HOSTS` | Só `127.0.0.1` por padrão. Acesso de fora (ex.: Tailscale) só sobe com login |
| `ORION_EMBED_API_KEY`, `ORION_EMBED_MODEL`, `ORION_EMBED_DIM` | Embeddings pela API gratuita do Gemini. Sem chave, a busca é só por palavra-chave |
| `ORION_TELEGRAM_TOKEN`, `ORION_TELEGRAM_ALLOWED_USERS` | Canal do celular. Sem lista de IDs, o canal não sobe |
| `ORION_TRANSCRIBE_API_KEY` | Voz (Whisper no Groq) |
| `ORION_DESKTOP_TOOLS`, `ORION_WEB_TOOLS` | Opt-ins legados; a escolha salva em Configurações → Ferramentas prevalece. Padrão: desligados |
| `ORION_MCP_CONFIG`, `ORION_MCP_ENABLED` | `mcp.json` com os servidores MCP (exemplo em `mcp.example.json`) |
| `ORION_VAULT_DIR` | Vault do Obsidian, reindexado de hora em hora (vazio: não indexa) |
| `ORION_JOBS_ENABLED`, `ORION_CONSOLIDATE` | Jobs em segundo plano (lembretes, backup, consolidação) |

A lista completa de opt-ins, com o que sai do computador em cada um, está na tabela-resumo do [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/9d5deb9f0132e5e4b6538d340d0b9eb061d6de43/Memorias%20Do%20Projeto/ORION_LEGADO.md) (§16).

## Testes

> O CI foi reativado em 26/11/2026 ([ADR 0007](docs/ORION.md#adr-0007--testes-e-ci-pausados)).

```
cd Orion_Rust
cargo test --locked -p orion-policy -p orion-store -p orion-ai -p orion-core -p orion-server -p orion-platform -p orion-voice -p orion-local -p orion-llama -p orion-setup -p orion-sky -p orion-mcp -p orion-vault -p orion-updater -p orion-app -p orion-testkit
cargo run -p orion-app --features snap --bin orion-snap -- snaps    # fotos das telas, sem janela
```

Os workflows `.github/workflows/windows-app-cpu.yml` (app, com opções) e `windows-app-completo.yml` (pacote completo com instalador, banco cifrado, `orion-llama` e Vulkan) compilam o app para Windows, só manualmente e sem testes. Não há CI de testes nem workflow de release (removidos em 03/11/2026); a publicação de releases assinados exige recriar o workflow.

O workflow manual `Windows App e instalador (GPU automática)` pode incluir o instalador com `instalador=true`. Para o pacote solicitado sem modelos: `perfil=release`, `cifra=true`, `llama=false`, `instalador=true`. Ele inclui o app portátil e `Orion Setup.exe` com `cpu/orion.exe`, sem pesos ou downloads de modelos no build. Extraia a pasta inteira e deixe modelos, voz e Vulkan desmarcados ao instalar. O artefato de Actions não publica release. O disparo combinado com o visual aguarda as duas frentes.

## Layout

```
Orion_Rust/                # workspace Rust (16 crates): app, núcleo, servidor, instalador, atualizador, voz, llama (README próprio)
docs/                      # documentação, planos e decisões
tests/mcp_cliente/         # servidor MCP cru usado no teste de paridade
scripts/                   # smoke dos modelos no Windows e treino da palavra de ativação (Python, fora do produto)
.github/workflows/         # CI e release do Windows
mcp.example.json · .env.example
```

## Segurança

- O app não abre porta: a interface chama o núcleo no mesmo processo. Só `orion serve --features http` escuta, em `127.0.0.1`, com login obrigatório.
- Entrada com usuário e senha (Argon2id); ligar o modo autônomo pede a senha de novo.
- As ferramentas seguem a política de risco. Sem concessão única, execução e ações destrutivas pedem aprovação por botão no canal autenticado. Configurações → Ferramentas permite conceder ou revogar a dispensa de confirmações; pânico, limites e revisão de extensões continuam valendo. Voz e frase nunca concedem permissões.
- Os princípios e o teste que prova cada um estão em [REGRAS.md](docs/REGRAS.md).
- O backend antigo, seus scripts de inicialização e dependências de Qdrant/SurrealDB foram removidos. O histórico está no Git, incluindo o [documento de legado](https://github.com/antoniossalomao/Orion/blob/9d5deb9f0132e5e4b6538d340d0b9eb061d6de43/Memorias%20Do%20Projeto/ORION_LEGADO.md).
- `.env`, chaves de API e credenciais OAuth nunca são versionados.

**Reportar vulnerabilidade:** não abra Issue pública. Mande um e-mail para antonio.assuino.salomao@gmail.com com os passos para reproduzir, o impacto e o commit afetado. Sem SLA formal.

### Controle Rust no Windows (PR #30)

As opções específicas do Rust estão em `Orion_Rust/.env.example`; configure-as no `.env` lido pelo executável. Na pasta `Orion_Rust/`, use `cargo run -p orion-server` (Rust 1.91 ou superior). O app abre o login, mantém o núcleo na bandeja e oferece mini barra (`Ctrl+Alt+Espaço`), pânico (`Ctrl+Alt+P`), orçamento e rotinas. Fechar a janela mantém a bandeja; **Sair do Orion** encerra. Início com Windows é opt-in em Configurações → Sistema ou `orion autostart --install`; a retomada do pânico é sempre explícita.

Para 2FA, configure o bot e seus IDs permitidos no cofre/ambiente e `ORION_TELEGRAM_2FA=true`. Após a senha, digite na janela o código recebido no Telegram. Sem Telegram disponível o login com 2FA fica bloqueado; a reserva por Windows Hello ainda não está implementada. `ORION_TELEGRAM_VOICE_REPLY=true` permite resposta falada aos pedidos por áudio.

Voz começa desligada. Configure `ORION_LOCAL_STT_MODEL` com um modelo Whisper ggml e `ORION_VOICE_ENABLED=true`. Para Vulkan, instale o SDK no ambiente de compilação, compile com `cargo build -p orion-server --features local-vulkan` e use `ORION_LOCAL_STT_GPU=true`; CPU é o padrão. Fallback Groq exige `ORION_TRANSCRIBE_GROQ_FALLBACK=true` além da chave. Áudio comprimido do Telegram usa ffmpeg local. TTS usa edge-tts quando disponível; no Windows, a voz instalada no sistema é a alternativa nativa sem Python. A escuta com interrupção usa playback cpal com decodificador MP3 e AEC3.

Para escuta local, habilite `ORION_WAKE_ENABLED=true`, `ORION_WAKE_ENGINE=openwakeword` e `ORION_WAKE_MODEL` apontando para `orion.onnx` de um bundle **Orion** validado, acompanhado de `orion.json` com hash, limiar e métricas. Para palmas, `ORION_CLAP_ENABLED=true`: mantenha silêncio nos primeiros dois segundos para a calibração. Palmas só abrem a janela. Respeitam pausa, pânico, não perturbe e teto por hora.

O modo local embarcado é instalado pelo **Orion Setup.exe**, distribuído com as pastas `cpu/` e `vulkan/`, cada uma contendo `orion.exe` e `orion-llama.exe`. Escolha um LLM GGUF e/ou um Whisper na etapa de modelos; voz, downloads e Vulkan começam desmarcados. O instalador baixa os arquivos, verifica tamanho e SHA-256 e só então grava a configuração local. Vulkan requer driver compatível no PC. O LLM carrega só quando usado como reserva, sem ferramentas, e é descarregado ao terminar; o Windows limita o worker a 30% da RAM. O pacote manual atual inclui somente CPU e não inclui worker nem pesos; para usar somente APIs, deixe modelos locais e Vulkan desmarcados.

Para compilar o pacote no Windows, com o Vulkan SDK instalado:

```powershell
cd Orion_Rust
cargo build --release -p orion-server -p orion-llama
New-Item -ItemType Directory -Force pacote/cpu, pacote/vulkan | Out-Null
Copy-Item target/release/orion.exe, target/release/orion-llama.exe pacote/cpu/
cargo build --release -p orion-server -p orion-setup -p orion-llama --features orion-server/local-vulkan,orion-llama/vulkan
Copy-Item target/release/orion.exe, target/release/orion-llama.exe pacote/vulkan/
Copy-Item target/release/orion-setup.exe 'pacote/Orion Setup.exe'
# Distribua a pasta pacote inteira. --preview abre a prévia sem baixar modelos.
```

Para diagnosticar um GGUF instalado, use `orion local-test --model "C:\Orion\Modelos\modelo.gguf"` (adicione `--gpu` para Vulkan). A configuração gerada pelo instalador pode ser substituída por `.env`/ambiente: `ORION_LOCAL_MODEL_PATH`, `ORION_LOCAL_MODEL_GPU`, `ORION_LOCAL_STT_MODEL` e `ORION_LOCAL_STT_GPU`. O Ollama continua opcional para a configuração legada.

Voz do Orion: Gemini TTS, voz Charon em tom calmo, com chave própria em Configurações › Voz (`ORION_VOZ_GEMINI_KEY`, separada da chave do chat) e teto mensal `ORION_VOICE_TTS_BUDGET_USD` (padrão 10). Sem voz de reserva: sem chave ou sem crédito, o Orion avisa que a voz está indisponível. `ORION_VOICE_TTS_ENGINE=edge` volta ao Edge TTS.

Com escuta já habilitada, `ORION_VOICE_BARGE_IN=true` permite interromper o TTS pela fala; `ORION_VOICE_AEC_DELAY_MS` calibra o atraso do eco (padrão 40 ms). Pausa/pânico descartam o áudio e interrompem a reprodução. A palavra de ativação só é instalada na escuta quando se fornece um bundle validado. O candidato sintético incluído em `Orion_Rust/models/orion-wake-candidate/` **ainda tem falsos disparos e não é modelo final**. Para ensaio explícito no microfone, configure `ORION_WAKE_MODEL` para esse candidato e execute `orion wake-test`; esse teste não chama agente, rede nem ferramentas. O treino e a avaliação ficam em `scripts/treinar_orion_wake.py --help` e incluem corpus sintético e critérios de validação real.

O orçamento é uma **estimativa em chamadas**, com limites configurados por provedor no painel. Não representa o uso oficial das assinaturas. Configure a cota semanal, o reset UTC e, se necessário, a janela de cinco horas. Há reserva de 5% e teto de 20% por tarefa; reiniciar o app não zera o gasto. `ORION_WEEKLY_BUDGETS` também aceita um objeto por ID, por exemplo `{"cli:codex":{"weekly_calls":100,"reset_at":1792368000,"five_hour_calls":20}}`. Os IDs das APIs são `gateway:<id do provedor>`; os das CLIs são `cli:claude`, `cli:codex` e `cli:gemini`. Cotas sem configuração não têm saldo oficial presumido.
