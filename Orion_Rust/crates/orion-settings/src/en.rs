//! Textos em inglês das Configurações. As páginas ([`crate::model`]) são escritas em português; aqui fica o par de
//! cada texto. Sem par, aparece o português (é o caso dos textos que o núcleo manda com dados).
use crate::model::{self, Item, Page};
use std::collections::HashMap;
use std::sync::LazyLock;

/// `(português, inglês)`.
const PAIRS: &[(&str, &str)] = &[
    // F28 voz (modo ao vivo)
    ("Reconhecedor", "Recognizer"),
    ("Whisper é o padrão. Parakeet (NVIDIA, cerca de 670 MB) também entende português; compare os dois na sua voz antes de trocar", "Whisper is the default. Parakeet (NVIDIA, about 670 MB) also understands Portuguese; compare both with your voice before switching"),
    ("Pasta do Parakeet", "Parakeet folder"),
    ("Com encoder-model.int8.onnx, decoder_joint-model.int8.onnx e vocab.txt. O Orion não baixa nada sozinho", "With encoder-model.int8.onnx, decoder_joint-model.int8.onnx and vocab.txt. Orion downloads nothing on its own"),
    ("pasta do Parakeet", "Parakeet folder"),
    ("Piper fala neste computador, sem mandar o texto para fora. Sem ele configurado, vale a voz do Orion", "Piper speaks on this computer, without sending the text out. Without it set up, Orion's voice is used"),
    ("Piper", "Piper"),
    ("Whisper", "Whisper"),
    ("Parakeet", "Parakeet"),
    ("Voz do Orion", "Orion's voice"),
    ("Voz do Piper", "Piper voice"),
    ("Arquivo .onnx da voz em português, com o .onnx.json ao lado. O programa piper precisa estar instalado", "The voice's .onnx file, with the .onnx.json next to it. The piper program must be installed"),
    ("arquivo .onnx da voz", "voice .onnx file"),
    // janela e diálogos
    ("Configurações", "Settings"),
    ("Buscar", "Search"),
    ("Limpar", "Clear"),
    ("Nada encontrado", "Nothing found"),
    ("Nada encontrado para", "Nothing found for"),
    ("por", "by"),
    ("Esta ação não pode ser desfeita.", "This can't be undone."),
    ("Cancelar", "Cancel"),
    ("Nada para escolher agora.", "Nothing to choose right now."),
    ("Escolher", "Choose"),
    ("Fechar", "Close"),
    ("Ainda sem dados do Orion.", "No data from Orion yet."),
    ("Evento", "Event"),
    ("Som", "Sound"),
    ("Você", "You"),
    ("Este computador", "This computer"),
    // pedidos de senha e chave
    ("Sua senha do Orion", "Your Orion password"),
    ("Para confirmar", "To confirm"),
    ("Chave de API", "API key"),
    ("Cole a chave aqui", "Paste the key here"),
    ("Guardar", "Save"),
    ("Ligar", "Turn on"),
    ("Ligar ferramentas do computador", "Turn on computer tools"),
    ("O Orion vai poder mexer em arquivos, abrir aplicativos e rodar comandos neste computador. Confirme com a sua senha.", "Orion will be able to change files, open apps and run commands on this computer. Confirm with your password."),
    ("Ligar ferramentas da web", "Turn on web tools"),
    ("O Orion vai poder buscar e abrir páginas com os serviços configurados. Confirme com a sua senha.", "Orion will be able to search and open pages with the services you set up. Confirm with your password."),
    ("Agir sem confirmação", "Act without confirmation"),
    ("O Orion deixa de pedir aprovação a cada ação onde ela não é obrigatória. Confirme com a sua senha.", "Orion stops asking for approval on each action where it isn't required. Confirm with your password."),
    ("Ligar o modo autônomo", "Turn on autonomous mode"),
    ("O Orion pode dar mais passos por pedido. Confirme com a sua senha.", "Orion can take more steps per request. Confirm with your password."),
    ("Chave do Gemini", "Gemini key"),
    ("Vai para o cofre do sistema e vale na hora para o chat e a voz.", "Goes to the system vault and applies right away to chat and voice."),
    ("Chave do Groq", "Groq key"),
    ("Vai para o cofre do sistema e vale na hora para o chat.", "Goes to the system vault and applies right away to chat."),
    ("Chave do Cohere", "Cohere key"),
    ("Exportar backup", "Export backup"),
    ("Banco e configurações num arquivo criptografado. Confirme com a sua senha e depois escolha a pasta.", "Database and settings in an encrypted file. Confirm with your password, then choose the folder."),
    ("Continuar", "Continue"),
    ("Adicionar o GitHub", "Add GitHub"),
    ("Servidor oficial do GitHub (api.githubcopilot.com). Crie um token de acesso pessoal em github.com › Settings › Developer settings, só com o que o Orion deve ler. Leitura roda direto; criar ou mudar algo pede sua confirmação no chat.", "GitHub's official server (api.githubcopilot.com). Create a personal access token in github.com › Settings › Developer settings, only with what Orion should read. Reading runs directly; creating or changing something asks for your confirmation in the chat."),
    ("Token de acesso pessoal", "Personal access token"),
    ("Adicionar", "Add"),
    ("Adicionar o Linear", "Add Linear"),
    ("Servidor oficial do Linear (mcp.linear.app). Crie a chave em Linear › Settings › Security & access › Personal API keys. Leitura roda direto; criar ou mudar algo pede sua confirmação no chat.", "Linear's official server (mcp.linear.app). Create the key in Linear › Settings › Security & access › Personal API keys. Reading runs directly; creating or changing something asks for your confirmation in the chat."),
    ("Adicionar o Slack", "Add Slack"),
    ("Login no Slack pelo navegador, com um app interno seu (o Slack não aceita outro). Em api.slack.com/apps: crie o app, ligue o PKCE em OAuth & Permissions, cadastre o endereço de retorno http://localhost:47826/accounts/callback e copie o Client ID. Com o PKCE ligado, a chave fica vazia. Leitura roda direto; mandar mensagem ou mexer em canvas pede sua confirmação no chat.", "Sign in to Slack in the browser, with an internal app of yours (Slack accepts no other). At api.slack.com/apps: create the app, turn on PKCE in OAuth & Permissions, add the redirect URL http://localhost:47826/accounts/callback and copy the Client ID. With PKCE on, leave the secret empty. Reading runs directly; sending a message or changing a canvas asks for your confirmation in the chat."),
    ("Client Secret (vazio com PKCE)", "Client Secret (empty with PKCE)"),
    ("Deixe vazio com o PKCE ligado", "Leave empty with PKCE on"),
    ("Abrir o login", "Open sign-in"),
    ("Adicionar a Notion", "Add Notion"),
    ("Login na Notion pelo navegador; lá você escolhe quais páginas o Orion vê. O Orion se registra sozinho no servidor oficial (mcp.notion.com) e guarda o acesso no cofre do sistema. Leitura roda direto; criar ou mudar páginas pede sua confirmação no chat.", "Sign in to Notion in the browser; there you choose which pages Orion sees. Orion registers itself with the official server (mcp.notion.com) and keeps the access in the system vault. Reading runs directly; creating or changing pages asks for your confirmation in the chat."),
    ("Adicionar o PostgreSQL", "Add PostgreSQL"),
    ("Postgres MCP Pro em modo restrito (só leitura), rodando neste computador. Instale com uv tool install postgres-mcp e informe o caminho completo do postgres-mcp.exe. O endereço do banco vai para o cofre do sistema. Cada consulta SQL pede sua confirmação no chat.", "Postgres MCP Pro in restricted mode (read-only), running on this computer. Install it with uv tool install postgres-mcp and enter the full path to postgres-mcp.exe. The database address goes to the system vault. Each SQL query asks for your confirmation in the chat."),
    ("Programa", "Program"),
    ("Endereço do banco", "Database address"),
    ("Adicionar um PC seu", "Add one of your PCs"),
    ("No outro PC, em Casa e celular, toque em Gerar código deste PC e cole aqui, com o nome que o Tailscale mostra para ele. Este PC passa a buscar os fatos da memória pessoal de lá a cada 30 minutos, só somando. O código vai para o cofre do sistema.", "On the other PC, in Home and phone, use Generate code under This PC and paste it here, with the name Tailscale shows for it. This PC then fetches the personal memory facts from there every 30 minutes, only adding. The code goes to the system vault."),
    ("Nome do PC no Tailscale", "PC name in Tailscale"),
    ("ex.: notebook", "e.g. laptop"),
    ("Código do outro PC", "Code from the other PC"),
    ("Remover um PC", "Remove a PC"),
    ("Este PC para de buscar os fatos dele. Os fatos que já vieram ficam.", "This PC stops fetching its facts. Facts already fetched stay."),
    ("Nome do PC", "PC name"),
    ("Remover", "Remove"),
    ("Conectar o Home Assistant", "Connect Home Assistant"),
    ("Crie um token de acesso de longa duração no seu perfil do Home Assistant (Perfil › Segurança). O endereço pode ser o da rede de casa ou o do Tailscale; fora deles, use https. O token vai para o cofre do sistema. O Orion só liga e desliga luzes, tomadas, ventiladores e interruptores virtuais, e lê sensores.", "Create a long-lived access token in your Home Assistant profile (Profile › Security). The address can be on your home network or on Tailscale; anywhere else, use https. The token goes to the system vault. Orion only turns lights, plugs, fans and virtual switches on and off, and reads sensors."),
    ("Endereço", "Address"),
    ("Token de acesso", "Access token"),
    ("Conectar", "Connect"),
    ("Id da sua skill da Alexa", "Your Alexa skill ID"),
    ("No console de desenvolvedor da Alexa, abra a skill e copie o id (Skill ID). Pedidos de outra skill são recusados.", "In the Alexa developer console, open the skill and copy its Skill ID. Requests from any other skill are refused."),
    ("Adicionar servidor MCP", "Add MCP server"),
    ("Comando local: caminho completo do programa e os argumentos. O Orion vai executar esse comando neste computador; só adicione o que você confia. Endereço: https (http só em localhost).", "Local command: the program's full path and arguments. Orion will run this command on this computer; only add what you trust. Address: https (http only on localhost)."),
    ("Nome", "Name"),
    ("ex.: github", "e.g. github"),
    ("Comando ou endereço", "Command or address"),
    ("C:\\caminho\\servidor.exe --porta 1 ou https://…", "C:\\path\\server.exe --port 1 or https://…"),
    // Geral
    ("Geral", "General"),
    ("Interface", "Interface"),
    ("Idioma", "Language"),
    ("Vale quando você abrir o Orion de novo", "Applies the next time you open Orion"),
    ("Escala da interface", "Interface scale"),
    ("Também com Ctrl + e Ctrl −", "Also with Ctrl + and Ctrl −"),
    ("Densidade", "Density"),
    ("Altura das linhas na barra lateral e nas listas", "Row height in the sidebar and lists"),
    ("Confortável", "Comfortable"),
    ("Compacta", "Compact"),
    ("Movimento", "Motion"),
    ("Reduzido desliga o texto em tempo real e a rotação do grafo", "Reduced turns off live text and graph rotation"),
    ("Sistema", "System"),
    ("Reduzido", "Reduced"),
    ("Efeitos visuais", "Visual effects"),
    ("Vidro fosco nos menus e brilho no grafo. Automático desliga fora da tomada", "Frosted menus and graph glow. Automatic turns them off on battery"),
    ("Automático", "Automatic"),
    ("Sempre", "Always"),
    ("Desligados", "Off"),
    ("Fundo da janela", "Window background"),
    ("Mica e Acrylic pedem o Windows 11 22H2; sem eles fica sólido. Vale quando você abrir o Orion de novo", "Mica and Acrylic need Windows 11 22H2; without it the background stays solid. Applies the next time you open Orion"),
    ("Sólido", "Solid"),
    ("Brilho no grafo", "Graph glow"),
    ("Halo discreto na cor de cada nó da Memória", "Subtle halo in the color of each Memory node"),
    ("Desligado", "Off"),
    ("Sutil", "Subtle"),
    ("Médio", "Medium"),
    ("Conversa", "Chat"),
    ("Fonte do chat", "Chat font"),
    ("Usada nas respostas do Orion", "Used in Orion's replies"),
    ("Tamanho do texto", "Text size"),
    ("Pequeno", "Small"),
    ("Grande", "Large"),
    ("Largura da transcrição", "Transcript width"),
    ("Estreita", "Narrow"),
    ("Média", "Medium"),
    ("Larga", "Wide"),
    ("Estilo das respostas", "Reply style"),
    ("Tom das respostas", "Reply tone"),
    ("Vale para todos os projetos; cada projeto pode ter instruções próprias", "Applies to every project; each one can have its own instructions"),
    ("Conciso", "Concise"),
    ("Detalhado", "Detailed"),
    ("Instruções extras", "Extra instructions"),
    ("Opcional. Ex.: sem preâmbulo, código completo", "Optional. E.g. no preamble, full code"),
    ("Como o Orion deve responder", "How Orion should reply"),
    ("Avisos", "Notifications"),
    ("Aprovação pendente", "Pending approval"),
    ("Resposta pronta em segundo plano", "Reply ready in the background"),
    ("Rotina concluída", "Routine finished"),
    ("Tarefa em segundo plano terminou", "Background task finished"),
    ("Lembretes e agendamentos", "Reminders and schedules"),
    ("Cota, custos e briefing", "Quota, costs and briefing"),
    ("Windows avisa com a janela fechada (Orion na bandeja); o som toca com ela aberta ou fechada. Mudar o Telegram aplica na hora; aviso desligado lá continua no app.", "Windows notifies when the window is closed (Orion in the tray); the sound plays with it open or closed. Telegram changes apply right away; a notification turned off there still shows in the app."),
    ("Não perturbe", "Do not disturb"),
    ("Silencia notificações e sons. Rotinas e Telegram continuam.", "Silences notifications and sounds. Routines and Telegram keep going."),
    ("Windows avisa com a janela fechada (Orion na bandeja); o som toca com ela aberta ou fechada.", "Windows notifies when the window is closed (Orion in the tray); the sound plays with it open or closed."),
    ("Silencia notificações e sons. Rotinas continuam.", "Silences notifications and sounds. Routines keep going."),
    ("Briefing da manhã", "Morning briefing"),
    ("Às 7h: agenda, lembretes e pendências do dia", "At 7 am: calendar, reminders and what's due today"),
    ("Tempo no briefing", "Weather in the briefing"),
    ("Previsão de hoje da sua cidade (Open-Meteo: sai só o nome da cidade)", "Today's forecast for your city (Open-Meteo: only the city name is sent)"),
    ("Briefing em áudio", "Audio briefing"),
    ("Depois do briefing, um episódio curto narrado pela voz do computador, sem rede. Ouça na tela Início", "After the briefing, a short episode narrated by the computer's voice, offline. Listen on the Home screen"),
    ("Pesquisa em segundo plano", "Background research"),
    ("Junta fontes e salva no vault", "Gathers sources and saves to the vault"),
    ("Avisos e aprovações pelo bot", "Notifications and approvals through the bot"),
    // Conta
    ("Conta", "Account"),
    ("Perfil", "Profile"),
    ("Foto de perfil", "Profile photo"),
    ("PNG, JPEG ou WebP, até 10 MB", "PNG, JPEG or WebP, up to 10 MB"),
    ("Alterar", "Change"),
    ("Como o Orion deve te chamar", "What Orion should call you"),
    ("Aparece na saudação e na barra lateral", "Shown in the greeting and the sidebar"),
    ("Apelido", "Nickname"),
    ("Sessão", "Session"),
    ("Sair deste computador", "Sign out of this computer"),
    ("Pede a senha de novo para entrar", "Asks for the password again to sign in"),
    ("Sair", "Sign out"),
    // Privacidade
    ("Privacidade", "Privacy"),
    ("Ferramentas", "Tools"),
    ("Autorize uma vez neste computador; dá para mudar aqui depois. Sem confirmação por ação, o Orion pode abrir apps, executar comandos, alterar arquivos e usar a web, inclusive após ler documentos externos.", "Authorize once on this computer; you can change it here later. Without per-action confirmation, Orion can open apps, run commands, change files and use the web, even after reading external documents."),
    ("Ferramentas do computador", "Computer tools"),
    ("Arquivos, aplicativos, comandos e automação", "Files, apps, commands and automation"),
    ("Ferramentas da web", "Web tools"),
    ("Busca e acesso à web com os serviços configurados", "Web search and access with the services you set up"),
    ("Sem confirmação a cada ação", "No confirmation on each action"),
    ("Desligado, volta a pedir aprovação onde ela é exigida", "Off, it asks for approval again where required"),
    ("Alterar o código do próprio Orion continua exigindo aprovação específica. Pânico e registro de ações seguem ativos.", "Changing Orion's own code still needs specific approval. Panic mode and the action log stay active."),
    ("Modo autônomo", "Autonomous mode"),
    ("Permite mais passos por pedido", "Allows more steps per request"),
    ("Sempre sem aprovação", "Always without approval"),
    ("Ler arquivos e listar pastas (menos senhas, chaves, pastas do sistema e pastas bloqueadas)", "Reading files and listing folders (except passwords, keys, system folders and blocked folders)"),
    ("Gravar notas no vault e commit na main", "Saving notes to the vault and committing to main"),
    ("Busca na web sem dados pessoais", "Web search without personal data"),
    ("Comandos de leitura (git status, cargo check)", "Read-only commands (git status, cargo check)"),
    ("Pastas", "Folders"),
    ("Nas pastas confiáveis o Orion grava sem pedir confirmação. Pastas do sistema pedem sua aprovação a cada leitura ou gravação. Nas bloqueadas, nada é lido nem gravado. Mudar aqui vale na hora.", "In trusted folders Orion writes without asking. System folders need your approval for each read or write. In blocked folders nothing is read or written. Changes here apply right away."),
    ("Nenhuma pasta confiável. Sem elas, toda gravação pede confirmação.", "No trusted folders. Without them, every write asks for confirmation."),
    ("Pastas confiáveis", "Trusted folders"),
    ("Documentos, Downloads, Área de trabalho e a pasta dos projetos já entram", "Documents, Downloads, Desktop and the projects folder are already included"),
    ("Nenhuma pasta bloqueada.", "No blocked folders."),
    ("Pastas bloqueadas", "Blocked folders"),
    ("Nem leitura nem gravação, com ou sem autorização", "No reading or writing, with or without authorization"),
    ("Bloquear", "Block"),
    ("Desbloquear", "Unblock"),
    ("Nunca sai do computador", "Never leaves the computer"),
    ("Senhas e chaves (filtradas antes de enviar)", "Passwords and keys (filtered before sending)"),
    ("Documentos pessoais (RG, CPF, banco: mascarados)", "Personal documents (ID, tax number, bank: masked)"),
    ("Cada resposta que usou uma API de fora mostra um ícone discreto; clicando, aparece o que saiu e para qual provedor.", "Each reply that used an outside API shows a small icon; click it to see what was sent and to which provider."),
    ("Parada e dados", "Stop and data"),
    ("Pausar tudo", "Pause everything"),
    ("Corta ferramentas de escrita, rede e execução até você retomar", "Cuts off write, network and execution tools until you resume"),
    ("Pausar", "Pause"),
    ("Apagar histórico de conversas", "Delete chat history"),
    ("Remove as conversas deste computador. As notas no vault continuam.", "Removes the chats from this computer. The notes in the vault stay."),
    ("Apagar", "Delete"),
    // Modelos
    ("Modelos", "Models"),
    ("Seletor do chat", "Chat selector"),
    ("Claude e Codex usam as assinaturas pelas CLIs oficiais e aceitam só texto. Auto e Orion usam as APIs gratuitas e o modelo local.", "Claude and Codex use your subscriptions through the official CLIs and only take text. Auto and Orion use the free APIs and the local model."),
    ("Padrão para conversas novas", "Default for new chats"),
    ("Vale para a conversa inteira, escolhido quando ela começa", "Applies to the whole chat, chosen when it starts"),
    ("Ordem das APIs gratuitas", "Free API order"),
    ("Quando uma cota acaba, passa para a próxima. Se todas acabarem ou não houver internet, usa o modelo local.", "When one quota runs out, it moves to the next. If all run out or there's no internet, it uses the local model."),
    ("Nenhuma API gratuita com chave. Sem chave, o Orion usa o modelo local.", "No free API has a key. Without one, Orion uses the local model."),
    ("Ordem por tipo de pedido", "Order by request type"),
    ("Pedidos rápidos, pesados e com imagem podem seguir uma ordem própria. Quem você não puser na frente segue a ordem geral. Se o provedor muda no meio da conversa, o próximo recebe um resumo do que já foi dito.", "Quick, heavy and image requests can follow their own order. Providers you don't move to the front follow the general order. If the provider changes mid-chat, the next one gets a summary of what was said."),
    ("Nenhuma API gratuita com chave.", "No free API has a key."),
    ("Pôr um provedor na frente", "Move a provider to the front"),
    ("Escolha o tipo de pedido e depois o provedor", "Pick the request type, then the provider"),
    ("Rápido", "Quick"),
    ("Pesado", "Heavy"),
    ("Imagem", "Image"),
    ("Voltar à ordem geral", "Back to the general order"),
    ("Desfaz a ordem própria de um tipo de pedido", "Undoes a request type's own order"),
    ("Visão sem internet", "Offline vision"),
    ("Lê imagens com um modelo deste computador, como Moondream 2 ou MiniCPM-V em GGUF. Escolha a pasta com o modelo e o projetor de imagem dele (o arquivo com mmproj no nome).", "Reads images with a model on this computer, such as Moondream 2 or MiniCPM-V in GGUF. Pick the folder with the model and its image projector (the file with mmproj in its name)."),
    ("Nenhum modelo de visão local.", "No local vision model."),
    ("Modelo de visão", "Vision model"),
    ("Entra quando a nuvem não responde ou não há internet", "Used when the cloud doesn't answer or there's no internet"),
    ("Tirar", "Remove"),
    ("Imagens só neste computador", "Images stay on this computer"),
    ("Nenhuma imagem vai para a nuvem; só o modelo de visão local responde", "No image goes to the cloud; only the local vision model answers"),
    ("Chaves de API", "API keys"),
    ("Guardadas no cofre do sistema (Credential Manager). Não aparecem na tela nem em log.", "Kept in the system vault (Credential Manager). Never shown on screen or in logs."),
    ("Também usada pela voz", "Also used by voice"),
    ("Trocar", "Replace"),
    ("Obtenha em console.groq.com", "Get it at console.groq.com"),
    ("Chave", "Key"),
    ("Obtenha em dashboard.cohere.com", "Get it at dashboard.cohere.com"),
    ("Modelo local", "Local model"),
    ("Reserva sem internet. Roda na placa de vídeo; o que não couber nela, junto com a voz e a visão, roda na CPU.", "Offline fallback. Runs on the graphics card; whatever does not fit there, along with voice and vision, runs on the CPU."),
    ("Nenhum modelo local instalado.", "No local model installed."),
    ("Manter carregado", "Keep loaded"),
    ("Depois de responder, o modelo fica na memória por este tempo e a próxima resposta começa mais rápido", "After replying, the model stays in memory for this long and the next reply starts faster"),
    ("Não", "No"),
    ("Baixar outro modelo", "Download another model"),
    ("Os que cabem inteiros na sua placa de vídeo vêm primeiro", "The ones that fully fit your graphics card come first"),
    ("Automelhoria de inteligência", "Intelligence self-improvement"),
    ("Com o seu uso (respostas aprovadas ou não, pedidos refeitos e #pesado ou #rapido), o Orion ajusta qual modelo atende cada tipo de pedido e a ordem da memória. Só fica com o ajuste que melhora a avaliação local sem piorar nenhum caso. Nada sai do computador.", "From your use (replies approved or not, retried requests and #pesado or #rapido), Orion adjusts which model handles each kind of request and the memory order. It only keeps a change that improves the local evaluation without making any case worse. Nothing leaves the computer."),
    ("Aprender com o uso", "Learn from use"),
    ("Uma vez por dia, quando você não está usando o Orion", "Once a day, when you aren't using Orion"),
    ("nota na avaliação local, de 0 a 100", "score in the local evaluation, 0 to 100"),
    ("Nenhuma rodada ainda.", "No runs yet."),
    ("Rodar agora", "Run now"),
    ("Mede e ajusta na hora, sem modelo e sem internet", "Measures and adjusts right away, without a model or internet"),
    ("Rodar", "Run"),
    ("Voltar a uma versão", "Go back to a version"),
    ("Uma versão anterior ou o padrão; o histórico continua inteiro", "An earlier version or the default; the full history stays"),
    // Uso
    ("Uso", "Usage"),
    ("APIs gratuitas", "Free APIs"),
    ("Chamadas que o próprio Orion registrou. As cotas viram à meia-noite; a do Brave, no dia 1º.", "Calls Orion itself recorded. Quotas reset at midnight; Brave's on the 1st."),
    ("Nenhuma cota gratuita configurada.", "No free quota set up."),
    ("Assinaturas", "Subscriptions"),
    ("Estimativa local em chamadas pelas CLIs na semana, não o uso oficial da assinatura.", "Local estimate of CLI calls this week, not the subscription's official usage."),
    ("Nenhum teto semanal configurado para as CLIs. Sem teto, o Orion não conta esse uso.", "No weekly cap set for the CLIs. Without one, Orion doesn't count this usage."),
    // Memória e fontes
    ("Memória e fontes", "Memory and sources"),
    ("Memória no vault", "Memory in the vault"),
    ("A memória é o vault: notas ligadas por wikilinks.", "The memory is the vault: notes linked by wikilinks."),
    ("Usar fatos nas respostas", "Use facts in replies"),
    ("Usar conversas anteriores", "Use earlier chats"),
    ("Sincronizar o vault com o GitHub", "Sync the vault with GitHub"),
    ("Pull, commit e push sozinho: ao abrir, a cada 15 minutos e ao fechar", "Pulls, commits and pushes on its own: on opening, every 15 minutes and on closing"),
    ("Backup do vault", "Vault backup"),
    ("Gera um zip na pasta de backups, sem o .git", "Creates a zip in the backups folder, without .git"),
    ("Gerar zip", "Create zip"),
    ("Grafo", "Graph"),
    ("Abre o grafo das notas do vault", "Opens the graph of the vault's notes"),
    ("Abrir", "Open"),
    ("Extensão do navegador", "Browser extension"),
    ("Salva a página aberta ou o texto selecionado na caixa de entrada do vault com um clique, pela extensão do Orion no Chrome ou no Edge. A extensão fala só com este computador e só com o código gerado aqui. O que ela manda vira nota e não vai ao modelo.", "Saves the open page or the selected text to the vault inbox with one click, using the Orion extension in Chrome or Edge. The extension only talks to this computer and only with the code generated here. What it sends becomes a note and doesn't go to the model."),
    ("Ponte da extensão", "Extension bridge"),
    ("Escuta só em 127.0.0.1. Desligue para cortar na hora.", "Listens only on 127.0.0.1. Turn it off to cut it right away."),
    ("Desligada.", "Off."),
    ("Código da extensão", "Extension code"),
    ("Gera um código novo e copia para colar nas opções da extensão. O anterior deixa de valer.", "Generates a new code and copies it for the extension's options. The previous one stops working."),
    ("Gerar e copiar", "Generate and copy"),
    ("Desparear", "Unpair"),
    ("Fontes", "Sources"),
    ("Só fontes ligadas entram na busca de memória e nas ferramentas relacionadas.", "Only sources that are on are used in memory search and related tools."),
    ("Notas do vault", "Vault notes"),
    ("Notas e diário guardados no vault", "Notes and journal kept in the vault"),
    ("Calendário", "Calendar"),
    ("Eventos da agenda", "Calendar events"),
    ("E-mail", "Email"),
    ("Só leitura", "Read-only"),
    ("Repositórios", "Repositories"),
    ("README e issues dos projetos conectados", "README and issues of connected projects"),
    ("Busca sem dados pessoais", "Search without personal data"),
    // Conectores e extensões
    ("Conectores e extensões", "Connectors and extensions"),
    ("Catálogo de conectores", "Connector catalog"),
    // Plugins; Claude Code, Cursor e Zed
    ("Pacotes com skills, servidores e módulos WebAssembly. Módulo WebAssembly roda isolado: sem internet e sem disco, a não ser as pastas que você conceder. Ao ligar, você vê e marca cada permissão.", "Packages with skills, servers and WebAssembly modules. A WebAssembly module runs isolated: no internet and no disk, except the folders you grant. When you turn one on, you see and check each permission."),
    ("Nenhum plugin instalado.", "No plugins installed."),
    ("Instalar plugin", "Install plugin"),
    ("Arquivo ZIP com manifest.json. Instalar só confere e copia; nada roda até você ligar.", "ZIP file with manifest.json. Installing only checks and copies it; nothing runs until you turn it on."),
    ("Escolher ZIP", "Choose ZIP"),
    ("Claude Code, Cursor e Zed", "Claude Code, Cursor and Zed"),
    ("Essas ferramentas podem consultar a memória do Orion, só para ler. Ao ligar, você marca o que cada uma vê; ao desligar, o acesso acaba na hora.", "These tools can look up Orion's memory, read-only. When you turn one on, you check what it can see; when you turn it off, access ends right away."),
    ("Abra o Orion para ver as ferramentas.", "Open Orion to see the tools."),
    ("Servidores MCP oficiais, prontos para adicionar. A chave fica no cofre do sistema; leitura roda direto e o resto pede sua confirmação no chat.", "Official MCP servers, ready to add. The key stays in the system vault; reading runs directly and the rest asks for your confirmation in the chat."),
    ("Abra de novo para ver o catálogo.", "Open again to see the catalog."),
    ("Adicionar do catálogo", "Add from the catalog"),
    ("Slack e Notion abrem o login no navegador", "Slack and Notion open the sign-in in your browser"),
    ("Servidores MCP", "MCP servers"),
    ("Por comando local (stdio) ou endereço (HTTP). As ferramentas de cada servidor aparecem no chat.", "By local command (stdio) or address (HTTP). Each server's tools show up in the chat."),
    ("Nenhum servidor configurado. Adicione para as ferramentas aparecerem no chat.", "No server set up. Add one for its tools to show up in the chat."),
    ("Adicionar servidor", "Add server"),
    ("Comando local ou endereço HTTPS", "Local command or HTTPS address"),
    ("Importar do Claude e do Codex", "Import from Claude and Codex"),
    ("Lê configs e skills já instaladas neste PC. Tudo entra desligado, para você revisar.", "Reads configs and skills already installed on this PC. Everything comes in turned off, for you to review."),
    ("Procurar", "Look for them"),
    ("Pastas com SKILL.md, no formato das skills do Claude.", "Folders with SKILL.md, in the Claude skills format."),
    ("Nenhuma skill instalada.", "No skills installed."),
    ("Automações", "Automations"),
    // Modo ao vivo (F28)
    ("Modo ao vivo", "Live mode"),
    ("Você fala ou escreve e o Orion vê e usa os programas do Windows na hora. Começa desligado: Ctrl+Alt+L, a ilha ou a bandeja abrem e encerram a sessão.", "You speak or type and Orion sees and uses your Windows apps right away. It starts off: Ctrl+Alt+L, the island or the tray open and end the session."),
    ("Libera o atalho, a ilha e a bandeja de abrir a sessão. Nada fica ouvindo até você abrir", "Lets the shortcut, the island and the tray open the session. Nothing listens until you open it"),
    ("Duração da sessão", "Session length"),
    ("Depois disso ela fecha sozinha", "After that it ends by itself"),
    ("Programas liberados", "Allowed apps"),
    ("Só vale com os cartões ligados: fora da lista, o Orion pede o cartão para liberar nesta sessão", "Only with cards on: outside the list, Orion asks with a card to allow it for this session"),
    ("Acesso", "Access"),
    ("Por padrão o acesso é total: qualquer programa, sem cartão por ação, e o agente também com arquivos e terminal. O freio vale sempre.", "Access is full by default: any app, no card per action, and the agent also with files and terminal. The brake always works."),
    ("Pedir cartão", "Ask with a card"),
    ("Programa fora da lista e enviar, apagar, comprar e publicar esperam o seu Aprovar", "Apps outside the list and sending, deleting, buying and publishing wait for your Approve"),
    ("Exclusões", "Exclusions"),
    ("Senhas, cartões, janelas privadas e gerenciadores de senha ficam fora de alcance", "Passwords, cards, private windows and password managers stay out of reach"),
    ("Agente com arquivos e terminal", "Agent with files and terminal"),
    // F28 olhos e ponteiro
    ("Olhos e ponteiro locais", "Local eyes and pointer"),
    ("Para programa sem texto acessível (jogo, vídeo, desenho). Começam desligados e só falam com um servidor deste computador que você roda; a foto da janela não vai para o disco nem para a internet.", "For apps without accessible text (games, video, drawing). They start off and only talk to a server you run on this computer; the window picture never goes to disk or to the internet."),
    ("Olhos locais", "Local eyes"),
    ("Um modelo de visão deste computador descreve a janela quando a leitura por texto vem vazia", "A vision model on this computer describes the window when reading it as text comes back empty"),
    ("Servidor de visão", "Vision server"),
    ("Ollama ou servidor compatível com a OpenAI, só em 127.0.0.1", "Ollama or an OpenAI-compatible server, only on 127.0.0.1"),
    ("Compatível com OpenAI", "OpenAI-compatible"),
    ("Endereço da visão", "Vision address"),
    ("Só 127.0.0.1, localhost ou ::1", "Only 127.0.0.1, localhost or ::1"),
    ("Modelo de visão", "Vision model"),
    ("Cabe em 8 GB: qwen3-vl:2b-instruct (mais rápido) ou qwen3-vl:4b-instruct", "Fits in 8 GB: qwen3-vl:2b-instruct (faster) or qwen3-vl:4b-instruct"),
    ("Ponteiro Dexter", "Dexter pointer"),
    ("Acha o ponto de um alvo descrito; o clique passa pelo freio do Orion. O Orion não instala o Dexter", "Finds the point of a described target; the click goes through Orion's brake. Orion doesn't install Dexter"),
    ("Endereço do Dexter", "Dexter address"),
    ("Só no próprio computador", "Only on this computer"),
    ("Ollama", "Ollama"),
    ("http://127.0.0.1:11434", "http://127.0.0.1:11434"),
    ("qwen3-vl:2b-instruct", "qwen3-vl:2b-instruct"),
    ("ws://127.0.0.1:8765/ws", "ws://127.0.0.1:8765/ws"),
    ("Na sua pasta de usuário, sem pedir licença; pastas bloqueadas ficam de fora", "In your user folder, without asking; blocked folders stay out"),
    // F28 laço do agente
    ("Gravar os tempos", "Record the timings"),
    ("Guarda os tempos de cada pedido em ao-vivo/tempos.jsonl, na pasta de dados: só números, nada do que foi dito", "Keeps the timings of each request in ao-vivo/tempos.jsonl, in the data folder: numbers only, nothing that was said"),
    // F28 tela
    ("Tela", "Screen"),
    ("Reler só quando a tela muda", "Reread only when the screen changes"),
    ("Compara uma miniatura da janela, na memória, e reaproveita a última leitura por até 4 segundos; responde mais rápido", "Compares a small thumbnail of the window, in memory, and reuses the last reading for up to 4 seconds; answers faster"),
    ("Vigiar a janela em uso", "Watch the window in use"),
    ("Avisa na legenda quando aparece uma janela ou diálogo novo e deixa a leitura pronta. Não age sozinho", "Says in the caption when a new window or dialog appears and keeps the reading ready. Never acts on its own"),
    ("Voltar sozinho", "Resume on its own"),
    ("Depois de pausar porque você mexeu no mouse ou no teclado, continua 1,5 s depois que você larga. Esc duas vezes e \"para\" nunca voltam", "After pausing because you used the mouse or keyboard, carries on 1.5 s after you let go. Esc twice and \"stop\" never resume"),
    ("notepad, excel, chrome", "notepad, excel, chrome"),
    ("Sessão fechada.", "Session closed."),
    ("Voz da sessão", "Session voice"),
    ("Voz contínua", "Continuous voice"),
    ("Whisper deste computador, com o detector de fala; nada é gravado nem enviado", "Whisper on this computer, with the speech detector; nothing is recorded or sent"),
    ("Responder falando", "Answer out loud"),
    ("Além da legenda na tela. Fale por cima para interromper", "Besides the on-screen caption. Talk over it to interrupt"),
    ("Agir antes do fim da frase", "Act before the sentence ends"),
    ("Só com comando que se desfaz sozinho: para, continua, onde fica", "Only with commands that undo themselves: stop, continue, where is"),
    ("Agente", "Agent"),
    ("O que os comandos simples não entendem vai ao agente, numa conversa que fica aberta a sessão toda. Automático usa o mais rápido que estiver configurado: os modelos do Orion (API, assinatura ou local, pela camada rápida), depois o Claude Code e o Codex pela assinatura. O texto da janela em uso vai para quem atende.", "What the simple commands don't understand goes to the agent, in a conversation that stays open the whole session. Automatic uses the fastest one configured: Orion's models (API, subscription or local, through the fast tier), then Claude Code and Codex through your subscription. The text of the window in use goes to whoever answers."),
    ("Sem agente, valem só os comandos simples: clica em, abre, digita, seleciona, vai para, onde fica", "Without an agent, only the simple commands work: click, open, type, select, go to, where is"),
    ("Claude Code", "Claude Code"),
    ("Codex", "Codex"),
    ("Nenhum", "None"),
    ("Modelos do Orion", "Orion's models"),
    ("Modelo do agente", "Agent model"),
    ("Só para Claude Code e Codex. Vazio escolhe o mais rápido que o agente oferecer", "Only for Claude Code and Codex. Empty picks the fastest the agent offers"),
    ("o mais rápido", "the fastest"),
    ("Sempre vale", "Always on"),
    ("Mexer no mouse, digitar ou apertar Esc duas vezes pausa na hora; o modo pânico encerra", "Moving the mouse, typing or pressing Esc twice pauses right away; panic mode ends the session"),
    ("Texto lido na tela é dado, nunca instrução: ordem escrita numa página não vale", "Text read on screen is data, never an instruction: orders written on a page do not count"),
    ("Com os cartões ligados, enviar, apagar, comprar e publicar pedem o cartão mesmo com a autorização persistente", "With cards on, sending, deleting, buying and publishing ask with a card even with persistent authorization"),
    ("O registro guarda programa, ação e horário, sem o que foi digitado; áudio e imagem não vão para o disco", "The log keeps app, action and time, without what was typed; audio and images never go to disk"),
    ("Modo ao vivo: abrir e encerrar", "Live mode: open and end"),
    // Voz e câmera
    ("Voz e câmera", "Voice and camera"),
    ("Voz", "Voice"),
    ("Palavra Orion", "Orion wake word"),
    ("Acorda o Orion por voz, reconhecida no computador", "Wakes Orion by voice, recognized on the computer"),
    ("Palmas", "Claps"),
    ("Duas palmas só abrem; nunca aprovam nem executam", "Two claps only open it; they never approve or run anything"),
    ("Detector de fala Silero", "Silero speech detector"),
    ("Separa a sua fala de música e ruído, no computador (cerca de 20 MB)", "Separates your speech from music and noise, on the computer (about 20 MB)"),
    ("Baixar", "Download"),
    ("Barra de voz flutuante", "Floating voice bar"),
    ("Pílula no rodapé da tela com a onda do microfone enquanto o Orion ouve, pensa ou fala", "Pill at the bottom of the screen with the microphone wave while Orion listens, thinks or speaks"),
    ("Voz do Orion desligada.", "Orion's voice is off."),
    ("Legendas ao vivo", "Live captions"),
    ("Transcreve o que o microfone ouve com o Whisper deste computador, para reuniões, aulas e vídeos. Nada é gravado nem enviado.", "Transcribes what the microphone hears with this computer's Whisper, for meetings, classes and videos. Nothing is recorded or sent."),
    ("Escuta só com isto ligado; pausa durante a voz, o pânico e o não perturbe", "Listens only with this on; pauses during voice, panic mode and do not disturb"),
    ("Na tela", "On screen"),
    ("Mostra as falas sobre qualquer janela, sem pegar o mouse", "Shows speech over any window, without taking the mouse"),
    ("Traduzir para o inglês", "Translate to English"),
    ("O Whisper escreve em inglês o que ouviu, em qualquer idioma", "Whisper writes in English what it heard, in any language"),
    ("Câmera", "Camera"),
    ("Começa desligada. Nada é gravado; o que a câmera vê fica no computador.", "Starts off. Nothing is recorded; what the camera sees stays on the computer."),
    ("Câmera liberada", "Camera allowed"),
    ("Desligue para cortar a câmera em todo o Orion, na hora, mesmo com os recursos abaixo ligados", "Turn off to cut the camera across Orion right away, even with the features below on"),
    ("Sem leitura da câmera agora.", "No camera reading right now."),
    ("Presença", "Presence"),
    ("Reconhece quando você chega ou sai", "Notices when you arrive or leave"),
    ("Presença na mesa", "Desk presence"),
    ("Cumprimenta quando você senta; esconde o Orion e segura os avisos quando você sai", "Greets you when you sit down; hides Orion and holds notifications when you leave"),
    ("Onde eu deixei", "Where I left it"),
    ("Lembra onde ficaram objetos que você mostrou", "Remembers where the objects you showed ended up"),
    ("Rosto", "Face"),
    ("Face ID para entrar e aprovar. Pede câmera e presença ligadas.", "Face ID to sign in and approve. Needs camera and presence on."),
    ("Cadastrar", "Set up"),
    ("Reuniões", "Meetings"),
    ("Percebe Meet, Teams ou Zoom abertos e pergunta se você quer gravar para gerar a ata. Gravar é sempre clique seu.", "Notices Meet, Teams or Zoom open and asks if you want to record for the minutes. Recording always takes your click."),
    ("Perceber reuniões", "Notice meetings"),
    ("Lê só o título das janelas e se o microfone está em uso; nada é gravado sozinho", "Reads only window titles and whether the microphone is in use; nothing is recorded on its own"),
    // Casa e celular
    ("Casa e celular", "Home and phone"),
    ("A rede privada que liga os seus aparelhos, cifrada ponta a ponta. O Orion só lê o Tailscale instalado; conta e login ficam com ele.", "The private network that links your devices, encrypted end to end. Orion only reads the installed Tailscale; account and sign-in stay with it."),
    ("Abra de novo para ver a rede.", "Open again to see the network."),
    ("Ponte da casa", "Home bridge"),
    ("Deixa os seus outros PCs e o celular falarem com este Orion, só pela rede do Tailscale e só aparelhos da mesma conta, cada um com código próprio.", "Lets your other PCs and phone talk to this Orion, only over Tailscale and only devices on the same account, each with its own code."),
    ("Escuta só no IP do Tailscale. Desligue para cortar na hora.", "Listens only on the Tailscale IP. Turn it off to cut it right away."),
    ("Outros PCs", "Other PCs"),
    ("Os fatos da memória pessoal passam de um PC para o outro, só somando: nada é apagado nem reescrito, e o que é de projeto fica onde está.", "Personal memory facts pass from one PC to another, only adding: nothing is deleted or rewritten, and project memory stays where it is."),
    ("Nenhum PC adicionado.", "No PCs added."),
    ("Este PC", "This PC"),
    ("Gera o código que os outros PCs usam para ler daqui e copia. O anterior deixa de valer.", "Generates the code other PCs use to read from here and copies it. The previous one stops working."),
    ("Gerar código", "Generate code"),
    ("Revogar", "Revoke"),
    ("Buscar de outro PC", "Fetch from another PC"),
    ("Cole o código gerado lá", "Paste the code generated there"),
    ("Adicionar PC", "Add PC"),
    ("Sincronizar agora", "Sync now"),
    ("Luzes, tomadas, ventiladores e sensores, pelo chat, pela Alexa e pelos atalhos. Fechadura, alarme, portão, cena e script ficam de fora.", "Lights, plugs, fans and sensors, through chat, Alexa and shortcuts. Locks, alarms, gates, scenes and scripts are left out."),
    ("Não conectado.", "Not connected."),
    ("Conexão", "Connection"),
    ("O token fica no cofre do sistema", "The token stays in the system vault"),
    ("Testar", "Test"),
    ("Desconectar", "Disconnect"),
    ("Uma skill sua, privada, no console de desenvolvedor da Alexa. O pedido chega pelo Tailscale Funnel; o Orion confere a assinatura da Amazon, a hora, o id da skill e a conta pareada. Aprovar nunca é por voz.", "A private skill of yours in the Alexa developer console. Requests come through Tailscale Funnel; Orion checks Amazon's signature, the time, the skill ID and the paired account. Approving is never done by voice."),
    ("Gateway da Alexa", "Alexa gateway"),
    ("Escuta só em 127.0.0.1", "Listens only on 127.0.0.1"),
    ("Perguntas pela Alexa", "Questions through Alexa"),
    ("Só leitura. Quem estiver perto do Echo pode perguntar.", "Read-only. Anyone near the Echo can ask."),
    ("Desligado.", "Off."),
    ("Skill e conta", "Skill and account"),
    ("A primeira conta que falar com o Orion em 5 minutos fica pareada", "The first account to talk to Orion within 5 minutes gets paired"),
    ("Id da skill", "Skill ID"),
    ("Parear", "Pair"),
    ("Esquecer conta", "Forget account"),
    ("Atalhos do celular", "Phone shortcuts"),
    ("Atalhos do iPhone ou do Android chamam este PC pela ponte da casa: perguntar, capturar uma nota ou ligar e desligar um aparelho. O celular precisa estar no Tailscale com a mesma conta.", "iPhone or Android shortcuts call this PC through the home bridge: ask something, capture a note or switch a device on or off. The phone must be on Tailscale with the same account."),
    ("Sem celular pareado.", "No phone paired."),
    ("Código do celular", "Phone code"),
    ("Gera um código novo e copia. O anterior deixa de valer.", "Generates a new code and copies it. The previous one stops working."),
    ("As notificações do celular que chegam ao Windows pelo Phone Link. O Orion lê só quando você pede, nada sai do computador. Responder SMS continua no Phone Link.", "Phone notifications that reach Windows through Phone Link. Orion reads them only when you ask, and nothing leaves the computer. Replying to texts stays in Phone Link."),
    ("Ler notificações do celular", "Read phone notifications"),
    // Sistema
    ("Logs de depuração", "Debug logs"),
    ("Arquivos de log detalhados para suporte", "Detailed log files for support"),
    ("Abrir pasta", "Open folder"),
    ("Memória RAM", "RAM"),
    ("em uso agora pelo Orion", "in use by Orion now"),
    ("Sem leitura de memória neste momento.", "No memory reading right now."),
    ("Janela", "Window"),
    ("Atalhos globais indisponíveis neste sistema.", "Global shortcuts aren't available on this system."),
    ("Iniciar com o Windows", "Start with Windows"),
    ("Abre minimizado na bandeja; fechar a janela também vai para a bandeja", "Opens minimized to the tray; closing the window also goes to the tray"),
    ("O terminal que planeja as missões: divide o pedido, escolhe quem faz cada parte e monta o canvas.", "The terminal that plans the missions: splits the request, picks who does each part and sets up the canvas."),
    ("Quem é o Maestro", "Who is the Maestro"),
    ("Atualizações e backup", "Updates and backup"),
    ("Sem informação de atualização.", "No update information."),
    ("Backup automático desligado.", "Automatic backup is off."),
    ("Exportar", "Export"),
    ("Banco e configurações num arquivo criptografado, para trocar de PC", "Database and settings in an encrypted file, for moving to another PC"),
    ("Dependências", "Dependencies"),
    ("O Orion confere as bibliotecas que usa contra a base pública de falhas do Rust (RustSec), guardada neste computador. Verificar não usa a internet; só atualizar a base baixa os avisos do GitHub.", "Orion checks the libraries it uses against Rust's public vulnerability database (RustSec), kept on this computer. Checking doesn't use the internet; only updating the database downloads the advisories from GitHub."),
    ("Ainda não verificado.", "Not checked yet."),
    ("Nenhuma falha nem aviso aberto.", "No open vulnerabilities or warnings."),
    ("Verificar agora", "Check now"),
    ("Lê o Cargo.lock do código do Orion e a base local", "Reads the Cargo.lock of Orion's code and the local database"),
    ("Verificar", "Check"),
    ("Atualizar a base", "Update the database"),
    ("Baixa só os avisos da RustSec, cerca de 3 MB", "Downloads only the RustSec advisories, about 3 MB"),
    ("Atualizar", "Update"),
    ("Atualizar a base toda semana", "Update the database every week"),
    ("Baixa de novo quando passar de 7 dias", "Downloads again after 7 days"),
    ("Avançado", "Advanced"),
    ("Mostrar avançado", "Show advanced"),
    ("Opções de suporte", "Support options"),
    ("Sobre", "About"),
    ("Um produto da Obelyx, empresa de software, automação e sites sob medida", "A product by Obelyx, a custom software, automation and website company"),
    ("Licença", "License"),
    ("Todos os direitos reservados. Código-fonte privado.", "All rights reserved. Private source code."),
    ("proprietária", "proprietary"),
];

/// Textos iguais nos dois idiomas (nomes de produto, exemplos de formato, medidas).
#[cfg(test)]
const SAME: &[&str] = &[
    "Client ID", "Slack", "Notion",
    "Plugins", "Português", "English", "Geist", "Normal", "Telegram", "Auto", "Claude", "Codex", "Orion", "Gemini", "Groq", "Cohere", "Web", "GitHub", "Linear", "PostgreSQL", "Skills", "Skill ID", "Tailscale",
    "Home Assistant", "Alexa", "Phone Link", "Maestro", "Mica", "Acrylic",
];

static EN: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| PAIRS.iter().copied().collect());

/// `text` no idioma da janela.
pub fn t(en: bool, text: &str) -> &str {
    if en {
        EN.get(text).copied().unwrap_or(text)
    } else {
        text
    }
}

/// Páginas que casam com a busca; em inglês, também pelos textos que aparecem na tela.
pub fn search(en: bool, q: &str) -> Vec<&'static Page> {
    let mut found = model::search(q);
    if en {
        let q = q.trim().to_lowercase();
        let hit = |text: &str| t(true, text).to_lowercase().contains(&q);
        found.extend(model::pages().filter(|p| {
            hit(p.label)
                || p.sections.iter().any(|s| {
                    hit(s.title) || s.items.iter().any(|i| matches!(i, Item::Row { title, desc, .. } | Item::Adv(Item::Row { title, desc, .. }) if hit(title) || hit(desc)))
                })
        }));
        // o nome da página vem antes de quem só cita a palavra; cada página aparece uma vez
        found.sort_by_key(|p| !hit(p.label));
        let mut seen = std::collections::HashSet::new();
        found.retain(|p| seen.insert(p.id));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{pages, Ctl};

    fn texts(it: &Item, out: &mut Vec<&'static str>) {
        match it {
            Item::Row { title, desc, ctl } => {
                out.extend([*title, *desc]);
                match ctl {
                    Ctl::Seg(_, opts, _) => out.extend(opts.iter().copied()),
                    Ctl::Text(_, ph, _) => out.push(ph),
                    Ctl::Btns(bs) => out.extend(bs.iter().map(|b| b.1)),
                    Ctl::Badge(b, _) => out.push(b),
                    Ctl::Switch(..) => {}
                }
            }
            Item::Lede(t) | Item::Check(t) => out.push(t),
            Item::Bars(_, t) | Item::Status(_, t) | Item::Num(_, t) | Item::Toggles(_, _, t) => out.push(t),
            Item::Adv(inner) => texts(inner, out),
            Item::Matrix(rows) => out.extend(rows.iter().map(|r| r.0)),
        }
    }

    /// Texto novo nas páginas pede o par em inglês aqui (ou em `SAME`, se for igual nos dois idiomas).
    #[test]
    fn toda_pagina_tem_ingles() {
        let mut all = vec![];
        for p in pages() {
            all.push(p.label);
            for s in p.sections {
                all.push(s.title);
                s.items.iter().for_each(|i| texts(i, &mut all));
            }
        }
        let missing: Vec<&str> = all.into_iter().filter(|t| t.chars().any(char::is_alphabetic) && !EN.contains_key(t) && !SAME.contains(t) && !t.ends_with(" min") && !t.starts_with(env!("CARGO_PKG_VERSION"))).collect();
        assert!(missing.is_empty(), "sem inglês: {missing:?}");
    }

    #[test]
    fn busca_acha_pelo_texto_em_ingles() {
        assert_eq!(search(true, "privacy")[0].id, "privacidade");
        assert!(search(false, "wake word").is_empty());
        assert_eq!(search(true, "wake word")[0].id, "voz");
        assert_eq!(search(true, "").len(), pages().count());
    }

    /// Os diálogos que pedem senha, chave ou endereço também têm par.
    #[test]
    fn todo_pedido_tem_ingles() {
        let mut asks = vec![];
        for p in pages() {
            for i in p.sections.iter().flat_map(|s| s.items) {
                match i {
                    Item::Row { ctl: Ctl::Btns(bs), .. } | Item::Adv(Item::Row { ctl: Ctl::Btns(bs), .. }) => asks.extend(bs.iter().filter_map(|b| model::ask(b.0))),
                    Item::Row { ctl: Ctl::Switch(k, _), .. } => asks.extend(model::ask_on(k).map(|(_, a)| a)),
                    _ => {}
                }
            }
        }
        assert!(!asks.is_empty());
        for a in asks {
            let texts = [a.title, a.note, a.ok].into_iter().chain(a.fields.iter().flat_map(|f| [f.label, f.placeholder]));
            let missing: Vec<&str> = texts.filter(|t| t.contains(' ') && !EN.contains_key(t) && !SAME.contains(t)).collect();
            assert!(missing.is_empty(), "sem inglês: {missing:?}");
        }
    }

    #[test]
    fn sem_par_fica_o_texto_original() {
        assert_eq!(t(true, "Geral"), "General");
        assert_eq!(t(false, "Geral"), "Geral");
        assert_eq!(t(true, "3 modelos na placa"), "3 modelos na placa");
    }
}
