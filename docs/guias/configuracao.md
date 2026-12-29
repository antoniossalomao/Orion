# Configuração

> O que vale das Configurações, do `.env` e das variáveis de ambiente: provedores, voz, modelo local, orçamento e 2FA.

## Onde fica cada escolha

As escolhas feitas em **Configurações** prevalecem e a maioria vale na hora; chaves vão para o cofre do Windows. O `.env` (exemplos em `.env.example` e `Orion_Rust/.env.example`) serve para o que não tem tela. 

## Variáveis principais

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
| `ORION_OFFLINE` | Modo offline (F27.02): nenhum byte sai do computador. Fica só o modelo local (ou um gateway em loopback, como o Ollama); provedores de nuvem, Telegram, web, voz na nuvem, embeddings remotos, MCP, catálogo de plugins, sincronização do vault, tempo no briefing e a checagem de atualização ficam desligados, mesmo que as Configurações os liguem. Comandos de shell que você aprova continuam podendo usar a rede. Padrão: desligado |
| `ORION_MCP_CONFIG`, `ORION_MCP_ENABLED` | `mcp.json` com os servidores MCP (exemplo em `mcp.example.json`) |
| `ORION_VAULT_DIR` | Vault do Obsidian, reindexado de hora em hora (vazio: não indexa) |
| `ORION_BROWSER_BRIDGE`, `ORION_BROWSER_BRIDGE_PORT` | Ponte da extensão do navegador (F19.07): só em `127.0.0.1`, porta `47823` por padrão (1024 a 65535); grava capturas no vault. Também em Configurações › Memória e fontes. Padrão: desligada |
| `ORION_HOME_BRIDGE`, `ORION_HOME_BRIDGE_PORT` | Ponte da casa (F22.01, F22.04): só no IP do Tailscale deste PC, porta `47824` por padrão; seus outros PCs leem os fatos da memória pessoal e os atalhos do celular falam com o Orion, cada um com o seu código. Também em Configurações › Casa e celular. Padrão: desligada |
| `ORION_ALEXA_GATEWAY`, `ORION_ALEXA_PORT`, `ORION_ALEXA_SKILL_ID`, `ORION_ALEXA_QUESTIONS` | Skill privada da Alexa (F22.03): gateway só em `127.0.0.1`, porta `47825`, atrás do Tailscale Funnel; id da sua skill; perguntas só de leitura. Padrão: tudo desligado |
| `ORION_HOME_ASSISTANT_URL` | Endereço do Home Assistant (F22.02); o token fica no cofre do sistema (Configurações › Casa e celular › Conectar). Padrão: vazio |
| `ORION_PHONE_LINK` | Ler as notificações do celular que chegam pelo Phone Link (F22.05), só quando você pede. Padrão: desligado |
| `ORION_JOBS_ENABLED`, `ORION_CONSOLIDATE` | Jobs em segundo plano (lembretes, backup, consolidação) |
| `ORION_GOOGLE_CLIENT_ID`, `ORION_GOOGLE_CLIENT_SECRET` | Google Calendar da página Vida (F23.03): o seu cliente OAuth do tipo "App para computador" (Google Cloud, Google Calendar API ligada). Melhor colar em Mais › Vida › Agenda, que guarda no cofre do sistema. Sem ele, a agenda fica desligada |
| `ORION_DIARY_AT` | Horário (HH:MM) da nota do dia no vault e da pergunta do diário noturno (F23.05). Vazio: sem nota e sem pergunta |

## Voz

O ditado usa um modelo Whisper local (`ORION_LOCAL_STT_MODEL`, instalado pelo instalador ou pela tela de modelos) e a GPU (`ORION_LOCAL_STT_GPU`, ligada por padrão; sem espaço na placa ou sem driver, roda na CPU). A palavra "Orion" e as duas palmas são sempre locais. O instalador as liga; num build sem instalador começam desligadas (`ORION_WAKE_ENABLED` / `ORION_CLAP_ENABLED`). Configurações › Voz e câmera liga e desliga cada uma. O motor padrão usa o Whisper base quantizado (~60 MB) atrás de um detector de fala e aceita variações como "Órion". O detector é o Silero (VAD neural, local, F15.05), que separa fala de música e ruído e marca o fim do pedido; o instalador baixa ele, e em Configurações › Voz e câmera dá para baixar depois. Sem ele, ou com `ORION_WAKE_VAD=energia`, vale o VAD por energia. O outro motor, `ORION_WAKE_ENGINE=openwakeword` (F15.06), usa o modelo treinado para "Orion" (`ORION_WAKE_MODEL` apontando para o `orion.onnx` do bundle, com o `orion.json` ao lado) numa cascata local: o modelo acústico ouve tudo, o Silero confere que houve fala no último 1,5 s e o Whisper base da palavra confirma "Orion" nos ~2 s apontados; etapa sem modelo instalado fica de fora. Esse motor só liga com o bundle `validated`: rode `orion wake-homologar`, que pede "diga Orion" 60 vezes e escuta 2 h do seu dia (TV, música, conversa, sem dizer "Orion"), sem gravar nada, e grava no `orion.json` só a contagem; passa com >= 95% de acerto e <= 0,5 falso alarme por hora. Palmas só abrem a janela e respeitam pausa, pânico, não perturbe e teto por hora; nos primeiros dois segundos o microfone calibra o ruído. A voz do Orion é o Gemini TTS (Charon, tom calmo), com chave própria em Configurações › Voz e câmera e teto mensal `ORION_VOICE_TTS_BUDGET_USD` (padrão 10); sem chave ou sem crédito, o Orion avisa que a voz está indisponível. `ORION_VOICE_TTS_ENGINE=edge` volta ao Edge TTS. Com `ORION_VOICE_BARGE_IN=true`, falar interrompe o TTS (o AEC3 cancela o eco).

A barra de voz flutuante (F15.07) aparece no rodapé da tela enquanto o Orion ouve, transcreve, pensa ou fala e some quando a voz para; desliga em Configurações › Voz e câmera › "Barra de voz flutuante" (`ORION_VOICE_HUD`). As legendas ao vivo (F15.08) ficam em Configurações › Voz e câmera › Legendas ao vivo: desligadas por padrão (`ORION_SUBTITLES`), usam o Whisper do ditado ou `ORION_SUBTITLE_MODEL`, ouvem o microfone ou `ORION_SUBTITLE_DEVICE`, aparecem sobre a tela sem pegar o mouse (`ORION_SUBTITLE_OVERLAY`) e podem sair traduzidas para o inglês (`ORION_SUBTITLE_TRANSLATE`). Pausam durante a voz, o pânico, o não perturbe e com a tela bloqueada. `ORION_SOBREPOSICOES=0` desliga as duas janelas.

## Modo ao vivo

Configurações › Este computador › Modo ao vivo. `ORION_LIVE_MODE_ENABLED` (desligado por padrão) libera o atalho Ctrl+Alt+L, a ilha e a bandeja de abrir a sessão; `ORION_LIVE_MODE_MINUTES` é o prazo de cada sessão (20, de 1 a 60); O acesso é total por padrão: `ORION_LIVE_MODE_CONFIRM` (desligado) liga os cartões, e aí vale `ORION_LIVE_MODE_PROGRAMS`, a lista de programas pelo nome do executável sem `.exe`, separada por vírgula; `ORION_LIVE_MODE_EXCLUSIONS` (desligado) deixa senhas, cartões, janela privada e gerenciadores de senha de fora; `ORION_LIVE_MODE_AGENT_FULL` (ligado) dá ao agente arquivos e terminal na pasta do usuário. `ORION_LIVE_MODE_AGENT` escolhe o agente dos pedidos que não são comando simples: `auto` (padrão, o mais rápido configurado), `orion` (os modelos do Orion, pela camada rápida), `claude`, `codex` ou vazio para nenhum; o modo offline troca para `orion`, que então só usa os modelos locais e `ORION_LIVE_MODE_MODEL` fixa o modelo dele (vazio: o mais rápido que ele oferece). `ORION_LIVE_MODE_VOICE` liga o microfone da sessão, `ORION_LIVE_MODE_SPEAK` as respostas faladas e `ORION_LIVE_MODE_PARTIAL` a transcrição parcial que deixa "pausa" valer antes do fim da frase. O atalho Ctrl+Alt+L muda junto dos outros atalhos globais nas Configurações (`g_aovivo`). Voz (28/12/2026): `ORION_LIVE_MODE_STT` escolhe o reconhecedor (`whisper`, padrão, ou `parakeet`, com a pasta em `ORION_LIVE_MODE_PARAKEET_DIR`); `ORION_LIVE_MODE_TTS` escolhe a voz da sessão (`piper`, padrão quando `ORION_VOICE_PIPER_MODEL` aponta uma voz `.onnx`, ou `orion`); `ORION_VOICE_TTS_ENGINE=piper` usa o Piper também fora do modo ao vivo. Tela: `ORION_LIVE_MODE_FRAME_CACHE` (ligado) relê só quando a tela muda; `ORION_LIVE_MODE_WATCH` (desligado) vigia a janela em uso; `ORION_LIVE_MODE_AUTO_RESUME` (desligado) volta sozinho depois da pausa pela mão. Olhos e ponteiro, desligados e só em loopback: `ORION_LIVE_MODE_EYES`, `ORION_LIVE_MODE_EYES_URL` (padrão `http://127.0.0.1:11434`), `ORION_LIVE_MODE_EYES_API` (`ollama` ou `openai`), `ORION_LIVE_MODE_EYES_MODEL`; `ORION_LIVE_MODE_POINTER` e `ORION_LIVE_MODE_POINTER_URL` (padrão `ws://127.0.0.1:8765/ws`). `ORION_LIVE_MODE_BENCH_LOG` (desligado) grava os tempos em `ao-vivo/tempos.jsonl`.

## Modelo local

O LLM GGUF roda no `orion-llama.exe`, na GPU, só como reserva e sem ferramentas. O gerente de VRAM decide quantas camadas vão para a placa pela memória livre dela (o Whisper e a visão também entram nessa conta); o resto roda na CPU, mais devagar. `ORION_LOCAL_MODEL_GPU=false` põe tudo na CPU. Numa placa NVIDIA, Configurações › Modelos › Aceleração NVIDIA (CUDA) baixa do release o worker CUDA (mais rápido que o Vulkan) para `%LOCALAPPDATA%\Orion\runtime\cuda`; ele só vale para a mesma versão do Orion. Por padrão carrega quando usado e descarrega ao terminar; em Configurações › Modelos › "Manter carregado" ele fica na memória por 5, 15 ou 30 minutos (`ORION_LOCAL_MODEL_KEEP_MIN`), sempre dentro do teto de 30% da RAM. `orion local-test --model "C:\Orion\Modelos\modelo.gguf" --gpu` diagnostica um modelo instalado. A configuração do instalador pode ser substituída por `ORION_LOCAL_MODEL_PATH`, `ORION_LOCAL_MODEL_GPU`, `ORION_LOCAL_STT_MODEL` e `ORION_LOCAL_STT_GPU`.

Visão sem internet (F03.27): Configurações › Modelos › Visão sem internet escolhe a pasta com o modelo de visão em GGUF (Moondream 2 ou MiniCPM-V) e o projetor de imagem dele, o `.gguf` com `mmproj` no nome; o mesmo que `ORION_LOCAL_VISION_MODEL` e `ORION_LOCAL_VISION_MMPROJ`. Ele lê as imagens do chat e das ferramentas de visão quando a nuvem não responde, sem ferramentas e no mesmo teto de 30% da RAM. "Imagens só neste computador" (`ORION_VISION_OFFLINE`) deixa só ele na camada de visão.

## Ordem por tipo de pedido

Configurações › Modelos › Ordem por tipo de pedido põe um provedor na frente dos pedidos rápidos, pesados ou com imagem (F03.04); quem não foi posto na frente segue a ordem geral, e "Voltar à ordem geral" desfaz. Com `ORION_PROVEDORES` no `.env`, vale `ORION_ORDEM_POR_TIPO`, em JSON (`{"pesado":["gemini","groq"]}`). Quando o provedor que responde muda no meio da conversa (F03.06), o próximo recebe antes do histórico um resumo montado sem modelo: os pedidos da conversa e o começo da última resposta, marcado como dado.

## Orçamento

É uma estimativa em chamadas, com limites por provedor; não representa o uso oficial das assinaturas. Há reserva de 5% e teto de 20% por tarefa, e reiniciar o app não zera o gasto. `ORION_WEEKLY_BUDGETS` aceita um objeto por ID, por exemplo `{"cli:codex":{"weekly_calls":100,"reset_at":1792368000,"five_hour_calls":20}}`. Os IDs das APIs são `gateway:<id do provedor>`; os das CLIs, `cli:claude`, `cli:codex` e `cli:gemini`.

## Automelhoria por PR (F26.02)

Desligada por padrão. O botão "Abrir PRs" da página Automelhoria liga e desliga (`ORION_AUTOMELHORIA_PRS=true` só muda o valor inicial). Com a automelhoria ligada e o computador livre, o Orion transforma sugestões da fila em pull requests no GitHub do repositório configurado na página (pelo `origin` dele), escritos pela CLI de `ORION_AUTOMELHORIA_AGENTE` (`claude` ou `codex`), com no máximo `ORION_AUTOMELHORIA_MAX_PRS` (padrão 3, de 1 a 10) esperando revisão. O push usa o login do Git deste computador; o PR usa o token do GitHub guardado em Configurações. Precisa de `git` e `cargo` no PATH. Clone, áreas isoladas, alvo do cargo e o registro `execucoes.jsonl` ficam em `<pasta de dados>/automelhoria/prs`. Para mudança visual, o Orion abre as próprias janelas em prévia por alguns segundos cada, com dados de exemplo, e põe os prints no PR; no Linux isso precisa do `Xvfb` no PATH. Regras e provas em [ADR 0011](../decisoes/0011-automelhoria-prs.md).

## 2FA

Com o bot e os IDs permitidos configurados e `ORION_TELEGRAM_2FA=true`, a janela pede o código recebido no Telegram depois da senha. Sem Telegram disponível, o login com 2FA fica bloqueado.
