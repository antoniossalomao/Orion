# Usando o Orion

> O que o Orion faz, telas, camadas, ilha de desktop, Configurações e atalhos.

## O que o Orion faz

- **Conversa com ferramentas:** chat em streaming com Markdown, anexos (até 8 por mensagem), ferramentas do computador e da web sob política de risco, cartão de aprovação no próprio chat, comandos de barra e painel de contexto com projeto, branch, arquivos, diff, terminal e artefatos.
- **Ferramentas próprias:** arquivos, comandos, documentos (txt, md, html, csv, docx, xlsx, pdf e pptx), calculadora exata (`calcular`, sem shell), navegador guiado, visão e organizador de Downloads e Área de Trabalho (regras suas em `regras_downloads.yaml` e, com `por_tipo`, separação por tipo em subpastas como Imagens e Documentos) com desfazer de 7 dias.
- **Custo zero de API:** só cotas gratuitas (Gemini, Groq, OpenRouter e outros), modelo local GGUF e as CLIs das assinaturas oficiais (no chat, Claude Code e Codex). O gateway troca de provedor quando um falha, e o uso aparece em Configurações › Uso.
- **Memória no vault:** fatos com fonte e data, busca por palavra-chave e por vetor, notas do Obsidian indexadas, grafo da memória e sincronização do vault com o GitHub.
- **Aprovação por classe de risco:** o que executa ou apaga pede aprovação por botão, e pastas do sistema pedem aprovação a cada vez; voz, palmas e gestos nunca aprovam. Segredos são barrados antes de gravar no vault. O pânico (Ctrl+Alt+P) corta nuvem, rede, execução, tela e escuta: só o modelo local responde, a busca fica só por palavra e o Telegram só aceita `/panico`.
- **Maestro:** canvas infinito com chats, notas e páginas ligados por setas, e missões que o Maestro divide em subtarefas para as CLIs.
- **Voz e visão locais:** palavra "Orion" e duas palmas (sempre locais; o instalador as liga e Configurações desliga), ditado por Whisper local, voz ao vivo, Face ID com YuNet e SFace, objetos e gestos na GPU.
- **Sempre à mão:** bandeja, ilha de desktop no topo da tela, mini-janela, captura rápida e atalhos globais.
- **Salvar do navegador:** a extensão do Orion para Chrome e Edge guarda a página aberta ou o texto selecionado na caixa de entrada do vault (veja [Extensão do navegador](#extensão-do-navegador)).
- **Briefing em áudio:** o briefing da manhã narrado pela voz do computador, como um podcast curto, com vinheta; ouça na tela Início (veja [Configurações](configuracao.md)).
- **Rotinas:** por frase, palmas, tecla, horário (`gatilhos: [{tipo: horario, valor: "08:45"}]`) ou mudança numa pasta (`{tipo: pasta, valor: "~/Downloads"}`), sempre depois da sua concessão; o resultado chega como aviso no app.
- **Canal do celular:** o Telegram está desligado por enquanto (M3 adiada em 20/12/2026). Quando voltar: texto, voz, foto e botões de aprovação, `/status`, `/nuvem`, `/briefing voz`, só para os IDs permitidos.

## Guia das telas

A barra lateral traz Nova conversa, Memória e Maestro; o item **Mais** abre Buscar (Ctrl K), Aprovações, Projetos, Rotinas, Segundo plano, Vida, Web, Conhecimento e Arquivadas. Abaixo ficam seus projetos (clique para abrir uma conversa nele) e as conversas recentes (Fixadas, Hoje, Ontem, Mais antigos). O menu da conta, no rodapé, abre Configurações (Ctrl ,), Privacidade e autonomia, Atalhos e Sair.

| Tela | Para que serve |
|---|---|
| **Início** | Orbe e caixa de conversa com anexar, ditar, voz, seletor de projeto e de modelo. Com o briefing em áudio ligado (ou já gerado), um cartão com o briefing de hoje: Ouvir, Parar ou Gerar agora. É onde a janela abre depois de entrar. |
| **Conversa** | Mensagens em streaming com Markdown, o modelo que respondeu, Copiar e Gerar outra resposta, e Editar no seu pedido (Enter envia, Esc cancela); Parar enquanto a resposta vem; ditado e voz, ferramentas em chip, cartões de aprovação e o aviso antes de enviar dado privado (**Enviar mesmo assim** ou **Cancelar**). No topo, o seletor de modelo (Auto, Orion pelas APIs gratuitas, ou Claude e Codex pela assinatura, ou um [agente de código](#agentes-de-código)) e de esforço, e o menu da conversa (fixar, renomear, abrir nota no vault, arquivar e apagar com segundo clique). O painel de contexto à direita mostra o projeto e o branch, e tem as abas Contexto, Arquivos (árvore da pasta do projeto com `M` nos alterados), Diff (a escrita que espera aprovação, com Aprovar e Negar), Terminal (comando que não é leitura pede Enter de novo) e Artefatos. |
| **Memória** | Grafo do vault indexado: notas e fatos como nós e as ligações entre eles, com filtros, busca, forças, zoom e linha do tempo. Clique num nó para abrir a nota no editor. |
| **Aprovações** | Pendências das conversas e das rotinas, com histórico do que foi aprovado ou negado. Desfazer devolve o arquivo ao estado de antes de uma escrita do Orion (últimas 50). |
| **Projetos** | Lista com busca e criação de projeto (nome, instruções, pasta e repositório do GitHub). |
| **Rotinas** | Rotinas com horário: rodar agora, ligar, desligar e abrir a pasta dos arquivos (cada rotina é um YAML seu). Arquivo editado perde a concessão anterior até ser revisto. |
| **Maestro** | Canvas infinito com espaços, chats, notas, páginas e molduras. A saída de um chat só entra em outro por clique na seta, como dado. Peça uma missão e o Maestro monta as subtarefas, que você aprova antes de rodar. Ctrl+roda dá zoom; arrastar o vazio move. |
| **Segundo plano** | Missões do Maestro, tarefas deste computador (`/tarefa <objetivo>`, só leem e propõem) e tarefas longas na nuvem (CLIs oficiais): acompanhar, aprovar, cancelar, ler o relatório, usar uma proposta, trazer o resultado ou descartar. |
| **Web** | Três abas. **Pesquisa profunda:** um tema e a profundidade (6, 12 ou 20 páginas); o Orion busca, lê, segue os links que importam e escreve um dossiê com fontes em `Pesquisas/` no vault; acompanhe, cancele e leia o dossiê ali. **Navegador ao vivo:** a página que o navegador guiado está vendo, os passos e as notas (Copiar, Limpar). **Monitores:** páginas vigiadas (endereço, intervalo e trecho opcional); quando o texto muda, chega um aviso. Precisa das Ferramentas da web. |
| **Conhecimento** | Fatos que o Orion aprendeu, agrupados e com a fonte. Editar ou esquecer muda a nota no vault. |
| **Arquivadas** | Conversas arquivadas a pedido: desarquivar devolve à lista; apagar é de vez. |
| **Vida** | Finanças (gastos do mês, contas abertas e **Importar OFX ou CSV**: prévia com categoria, conferência com o que você lançou à mão e Lançar só o que marcou), Agenda (Google Calendar: cole o ID do cliente OAuth, Conectar, próximos 14 dias, Novo evento com Confirmar), Preços (produto pela página da loja ou pela busca, histórico e aviso de menor preço) e Diário (pergunta da noite, humor dos últimos 30 dias e cápsula do tempo). Nada daqui vai a provedor de nuvem, fora a agenda que você conectou. |

**Comandos de barra** (primeira palavra da mensagem, respondidos sem passar pelo modelo): `/mcp` (servidores e ferramentas bloqueadas), `/skill`, `/nuvem` (lista; `/nuvem claude <tarefa>` ou `/nuvem codex <tarefa>` abre uma), `/tarefa <objetivo>` (tarefa em segundo plano, só lê e propõe), `/maestro <pedido>`, `/voz` e `/ajuda`. O que o modelo escreve nunca vira comando.

**Camadas por cima da janela:**

- **Paleta (Ctrl K):** busca conversas e notas do vault, abre páginas, Configurações, captura rápida e mini-janela, e oculta ou mostra a ilha de desktop.
- **Isso? e Click to Do (Ctrl+Alt+I, ou Ctrl+K › Click to Do):** mostra a foto do monitor em que está o mouse, em tela cheia, com cada linha de texto clicável. Clique num texto para copiar, pesquisar na web, abrir o link, escrever o e-mail ou mandar ao Orion (resumir, explicar, traduzir, perguntar); arraste para escolher uma área e copiar o texto dela, salvar o recorte (Imagens/Orion/Recortes) ou perguntar sobre a imagem. O campo de baixo pergunta sobre a tela inteira. A imagem só sai do PC quando você pergunta; Esc fecha.
- **Reuniões (F20.06):** ligue "Perceber reuniões" em Configurações › Voz e câmera. Com Meet, Teams ou Zoom abertos e o microfone em uso, um cartão no canto pergunta se quer gravar; "Gravar" liga a gravação (pílula vermelha no alto com o tempo e Parar), "Agora não" não pergunta de novo nesta reunião. Sem a detecção, Ctrl+K › Gravar reunião começa na hora. Ao parar, o cartão oferece "Gerar ata no computador" (Whisper e modelo locais) ou "com a nuvem" (a transcrição vai ao modelo); a ata e o áudio ficam em Documentos/Orion/Reuniões.
- **Captura rápida (Ctrl+Alt+O):** anota uma tarefa, lembrete, gasto ou nota sem abrir a conversa.
- **Mini-janela (Ctrl+Alt+Espaço):** a conversa num quadro pequeno; Esc volta.
- **Editor de notas:** abre a nota do vault com prévia e diff. Quando a sua versão e a do Orion diferem, a tela de conflito deixa escolher qual fica.
- **Voz ao vivo e câmera:** pílula no topo com a transcrição e o nível do microfone, e painel da câmera no canto com rosto, objetos e gestos.

**Ilha de desktop:** fica no topo da tela, fora do Alt+Tab, e some quando o Orion está em foco. Clique nela (ou use Ctrl+Alt+Espaço, a palavra Orion ou duas palmas) para conversar sem abrir a janela. Antes do login, mostra a leitura do Face ID. Ctrl K › "Ocultar a ilha" a esconde.

**Configurações** (nove páginas em três grupos):

- **Você:** Geral (idioma, aparência, conversa, estilo das respostas, avisos no Windows e som), Conta (como o Orion te chama, foto, sair) e Privacidade (ferramentas, modo autônomo com senha, pastas confiáveis e bloqueadas, o que roda sem aprovação, o que nunca sai do computador, parada e dados).
- **Orion:** Modelos (modelo padrão do chat, ordem das APIs gratuitas, chaves de API, modelo local e quanto tempo ele fica carregado), Uso (cotas das APIs e das assinaturas), Memória e fontes (vault, fatos, conversas, extensão do navegador e fontes como calendário, e-mail, repositórios e web) e Conectores e extensões (catálogo de conectores, servidores MCP, skills e automações).
- **Este computador:** Voz e câmera (voz, palavra Orion, palmas, Face ID, presença) e Sistema (RAM em uso, janela, Maestro, atualizações e backup, avançado, sobre).

## Extensão do navegador

A extensão do Orion (pasta `extensao-navegador/` do repositório) salva no vault, com um clique, a página aberta ou o texto selecionado no Chrome ou no Edge. A nota cai na pasta de captura do vault (a caixa de entrada, `00 Inbox` por padrão) com o título, o endereço e o texto; a seleção vai como citação. O texto de uma página vai até 60 mil caracteres; o que passa disso é cortado, com aviso na nota.

**Instalar sem loja (modo de desenvolvedor):**

1. Copie a pasta `extensao-navegador` do repositório para um lugar fixo do computador (o navegador lê a extensão de lá; se apagar a pasta, a extensão some).
2. No Chrome, abra `chrome://extensions`; no Edge, `edge://extensions`.
3. Ligue **Modo do desenvolvedor** (no canto superior direito no Chrome; na coluna da esquerda no Edge).
4. Clique em **Carregar sem compactação** e escolha a pasta `extensao-navegador`.
5. Fixe o ícone do Orion na barra (ícone de quebra-cabeça › alfinete).

O Chrome pode mostrar, ao abrir, um aviso sobre extensões no modo de desenvolvedor: é o esperado para extensão fora da loja. Para atualizar, troque os arquivos da pasta e clique em **Recarregar** no cartão da extensão.

**Parear com o Orion:**

1. No Orion, Configurações › Memória e fontes › Extensão do navegador: ligue **Ponte da extensão**. A linha de estado mostra "Escutando em 127.0.0.1:47823".
2. Clique em **Gerar e copiar**. O código (começa com `orion-token-`) vai para a área de transferência; o código anterior deixa de valer.
3. Na extensão, botão direito no ícone › **Opções**: cole o código, confira a porta (47823, a menos que você tenha trocado `ORION_BROWSER_BRIDGE_PORT`), clique em **Salvar** e depois em **Testar conexão**.

**Usar:**

- **Clique no ícone** ou **Alt+Shift+O:** salva a seleção, se houver; senão, a página.
- **Botão direito** na página › "Salvar página no Orion", ou no texto selecionado › "Salvar seleção no Orion".
- O ícone mostra ✓ quando a nota foi gravada e ! quando não; passe o mouse sobre ele para ler o motivo (ponte desligada, código inválido, vault não definido, segredo ou dado pessoal no texto, pânico).
- Páginas internas do navegador (`chrome://`, `edge://`, a loja de extensões) e arquivos locais não são salvos.

**Segurança:** a ponte começa desligada e só escuta em 127.0.0.1, então nada de fora do computador a alcança. Página da web nenhuma consegue usá-la, mesmo sabendo o código: o Orion só aceita pedidos da extensão (ou de um programa sem origem de navegador, como o `curl`) e só com o código. O código vale só para gravar capturas; não abre a API do Orion nem as conversas. O que a extensão manda vira nota e nunca vai ao modelo. Texto com senha, token, CPF, cartão ou conta não vira nota. Modo pânico para a ponte. **Desparear** (ou gerar um código novo) corta o código na hora; desligar a ponte fecha a porta.

## Casa e celular

Tudo desta seção começa desligado e fica em Configurações › Casa e celular. Nada depende do Telegram.

**Tailscale.** Instale o Tailscale nos seus PCs e no celular, com a mesma conta. A página mostra este computador e os outros aparelhos da rede; no chat, "quais aparelhos estão no meu Tailscale?" usa a mesma leitura.

**Ponte da casa.** Ligue **Ponte da casa**. Ela escuta só no IP do Tailscale deste PC (porta 47824) e só atende aparelhos da mesma conta, cada um com código próprio. Página da web nenhuma consegue usá-la, e o código não abre a API do Orion.

**Fatos entre os seus PCs.** No PC A, toque em **Gerar código** (o código vai para a área de transferência). No PC B, toque em **Adicionar PC**, informe o nome do PC A como o Tailscale mostra e cole o código. A partir daí o B busca os fatos da memória pessoal do A a cada 30 minutos (ou em **Sincronizar agora**). Para os dois lados, faça o mesmo ao contrário. A sincronia só soma: fato igual só renova a data, nada é apagado nem reescrito, fato de projeto fica onde está e texto com segredo não passa. Esquecer um fato continua sendo em cada PC.

**Home Assistant.** No Home Assistant, crie um token em Perfil › Segurança › Tokens de acesso de longa duração. No Orion, **Conectar** com o endereço (o da rede de casa, como `http://homeassistant.local:8123`, ou o do Tailscale; fora disso, `https`) e o token, que vai para o cofre do sistema. Depois é pedir no chat: "liga a luz do escritório em 40%", "a cafeteira está ligada?", "qual a temperatura do escritório?". O Orion liga, desliga e ajusta o brilho de luzes, tomadas, ventiladores e interruptores virtuais e lê sensores; fechadura, alarme, portão, cena e script ficam de fora. Se um nome casar com mais de um aparelho, o Orion pede o nome inteiro.

**Alexa (skill privada).**

1. No [console de desenvolvedor da Alexa](https://developer.amazon.com/alexa/console/ask), crie uma skill personalizada em português do Brasil, com hospedagem própria ("Provision your own").
2. Em **JSON Editor**, cole `tools/alexa/modelo-de-interacao.json` do repositório e troque os exemplos do tipo `APARELHO` pelos nomes dos seus aparelhos no Home Assistant. Salve e construa o modelo.
3. No Orion, ligue **Gateway da Alexa** e, no terminal, `tailscale funnel --bg 47825`. A página mostra o endereço público (`https://<pc>.<rede>.ts.net`).
4. Na skill, em **Endpoint**, escolha HTTPS, cole o endereço e marque "My development endpoint has a certificate from a trusted certificate authority".
5. Copie o **Skill ID** e cole em **Id da skill** no Orion.
6. Toque em **Parear** e, em até 5 minutos, diga "Alexa, abrir assistente orion". Só essa conta passa a falar com o Orion.

Depois: "Alexa, peça ao assistente orion para ligar a luz do escritório". Com **Perguntas pela Alexa** ligado: "Alexa, peça ao assistente orion: pergunte qual é a minha agenda de hoje" (turno só de leitura; se passar de 6 segundos, a resposta fica nas conversas do Orion). Aprovar nunca é por voz. Quem estiver perto do Echo pode perguntar, por isso as perguntas têm chave própria.

**Atalhos do celular.** Com o celular no Tailscale e a ponte ligada, toque em **Gerar e copiar** em Atalhos do celular e passe o código para o celular. O atalho faz um `POST` em `http://<IP do Tailscale do PC>:47824/v1/atalho`, com o cabeçalho `Authorization: Bearer <código>` e um JSON:

- `{"acao": "perguntar", "texto": "o que tenho amanhã?"}`
- `{"acao": "capturar", "texto": "ideia: ..."}` (nota na caixa de entrada do vault)
- `{"acao": "ligar", "aparelho": "luz do escritório"}` e `{"acao": "desligar", ...}`
- `{"acao": "ping"}`

A resposta é `{"ok": true, "texto": "..."}`, para o atalho mostrar ou falar. No iPhone, use **Obter Conteúdo do URL** (método POST, cabeçalho e corpo JSON) e **Falar Texto** com o campo `texto`. No Android, o app HTTP Shortcuts ou o Tasker fazem o mesmo.

**Phone Link.** Com o celular pareado no Phone Link do Windows, ligue **Ler notificações do celular** e pergunte no chat "o que chegou no celular?". O Orion lê, só quando você pede e só neste computador, as notificações que o Phone Link deixou na Central de Ações. Responder SMS continua no Phone Link: ele não deixa outro programa responder.

## Atalhos

| Atalho | Onde | Ação |
|---|---|---|
| Ctrl+Alt+Espaço | Global | Mini-janela / ilha |
| Ctrl+Alt+O | Global | Captura rápida |
| Ctrl+Alt+I | Global | "Isso?" com Click to Do: fotografa o monitor do mouse; clique num texto ou arraste uma área para agir (a imagem só sai do PC quando você pergunta) |
| Alt+Shift+O | Chrome e Edge, com a extensão do Orion | Salva a seleção, ou a página, no vault |
| Ctrl+Alt+L | Global | Abre e encerra o modo ao vivo (se estiver ligado nas Configurações) |
| Ctrl+Alt+P | Global | Pânico |
| Ctrl K | Janela | Paleta |
| Ctrl , | Janela | Configurações |
| Esc | Janela | Fecha a camada, o menu ou as Configurações |

Os cinco atalhos globais podem ser trocados em Configurações; se outro app já usa a combinação, o Orion volta à anterior e avisa. O menu da bandeja traz Abrir mini barra, Captura rápida, Isso?, Orçamento e rotinas, Modo ao vivo, Pânico e Sair do Orion.

## Agentes de código

No seletor de modelo do chat, o grupo **Agentes de código** conversa com o Claude Code, o Codex ou o Gemini (Antigravity) dentro do Orion. O agente trabalha na pasta do projeto da conversa.

1. Instale o que for usar, uma vez, no terminal, e entre com a sua conta:
   - Claude Code: `npm install -g @agentclientprotocol/claude-agent-acp` e `claude`
   - Codex: `npm install -g @agentclientprotocol/codex-acp` e `codex login`
   - Gemini: o Antigravity CLI, e `agy`
2. Ligue **Ferramentas do computador** nas Configurações.
3. Comece a conversa num projeto que tenha pasta e escolha o agente no seletor.

Quando ele quer mudar um arquivo ou rodar um comando, aparece um cartão com o texto inteiro, e ele espera até 10 minutos. Negar, ou deixar vencer, fecha o agente; o próximo pedido continua a sessão dele. Edição fora da pasta do projeto é recusada sozinha. Ler arquivos do projeto não pede aprovação: o agente lê por conta própria e manda à nuvem dele. Com pasta bloqueada, ele não abre. Este modo aceita só texto, e as configurações pessoais do Claude Code (regras de permissão, ganchos) não valem aqui.

## Modo ao vivo

Você fala, e o Orion opera os programas abertos: lê a janela, clica, digita, troca de janela e aponta na tela. Ele começa desligado.

1. Em Configurações › Este computador › Modo ao vivo, ligue **Modo ao vivo** e confira a duração e a lista de programas que ele pode usar.
2. Para os pedidos que não são comando simples, o agente **Automático** usa o mais rápido que estiver configurado: os modelos do Orion (os mesmos do chat, pela camada rápida), depois o Claude Code e o Codex, se instalados como em [Agentes de código](#agentes-de-código). Sem agente, valem só os comandos simples.
3. Abra a sessão com **Ctrl+Alt+L**, pelo botão da ilha ou pela bandeja. A Dynamic Island vira a sessão: a bolinha dela cresce quando você fala e muda quando ele pensa, age ou pausa, ao lado do que está acontecendo e do tempo que falta. Passe o mouse na ilha (ou use o atalho de chamar) para ver o modelo, os últimos passos e os botões; com um cartão esperando, ela abre sozinha. Na ilha aberta há um campo para escrever o pedido em vez de falar; digitar nele não pausa a sessão. Os desenhos aparecem em qualquer monitor. Sem a ilha, uma bolinha no topo da tela faz o mesmo. O que você disse e o que ele vai fazer aparecem grandes no meio da tela, e ele desenha por cima (círculo, seta, destaque, traço) para mostrar onde fica cada coisa: "circula Salvar", "destaca o total", "aponta para Exportar".

Comandos que ele entende sem modelo, os mais rápidos: "clica em Salvar", "abre o Bloco de Notas", "digita bom dia no campo Assunto", "seleciona Arial na lista Fonte", "vai para o Excel", "onde fica Exportar?" (aponta sem clicar), "lê a tela", "salva", "desfaz", "copia", "cola", "seleciona tudo", "nova aba", "atualiza", "volta", "rola para baixo", "aperta Enter", "atalho Ctrl+Shift+S", "minimiza", "fecha o Bloco de Notas", "limpa a tela", "pausa", "continua", "cancela" e "encerra". Depois de agir, ele confere se o campo ficou com o texto ou se a janela mudou, e tenta de novo uma vez se não bateu. O resto vai ao agente, que lembra das tarefas anteriores da sessão. Falar no meio de uma tarefa corrige o pedido; falar enquanto ele fala corta a fala dele.

Para tomar o controle: mexa o mouse ou digite, e ele pausa na hora; Esc duas vezes cancela o que estava na fila. "Continua" ou **Continuar** na pílula retomam. **Encerrar**, Ctrl+Alt+L de novo, o prazo, o pânico ou bloquear a tela fecham a sessão.

Por padrão o acesso é total: qualquer programa, sem cartão por ação, e o agente também mexe em arquivos e roda comandos na sua pasta de usuário. Em Configurações › Modo ao vivo › Acesso dá para ligar **Pedir cartão** (enviar, apagar, comprar e publicar esperam o seu **Aprovar**, e programa fora da lista pede para ser liberado) e **Exclusões** (senhas, cartões, janela privada e gerenciadores de senha ficam de fora), ou desligar **Agente com arquivos e terminal**. O próprio Orion e as pastas bloqueadas ficam sempre de fora, e o que estiver escrito na tela nunca vale como ordem. O registro guarda programa, ação e hora, sem o que foi digitado; o áudio e a imagem não vão ao disco. Com agente, o texto da fala, das janelas e dos arquivos que ele lê vai para a nuvem dele (a pílula mostra qual).
