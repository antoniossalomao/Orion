# Changelog

Mudanças do Orion por versão. Datas no formato AAAA-MM-DD. A versão vem de `Orion_Rust/Cargo.toml` e a tag do release (`v*`) precisa ser igual a ela. O estado detalhado de cada etapa e as decisões ficam em [docs/ORION.md](docs/ORION.md).

## [Não lançado]

### Adicionado

- **Detector de fala Silero (F15.05):** a escuta da palavra "Orion" passa a usar um detector de fala neural (Silero), no próprio computador, para saber quando você fala e quando parou. Música, TV e barulho em volta não são mais confundidos com fala, e o pedido não é cortado no meio nem fica esperando o barulho acabar. O instalador baixa o detector (cerca de 20 MB, com o ONNX Runtime); em quem já tem o Orion, Configurações › Voz e câmera › Detector de fala Silero › Baixar, e vale ao abrir o Orion de novo. Sem ele, ou com `ORION_WAKE_VAD=energia`, a escuta segue pelo volume, como antes.
- **Estudo com repetição espaçada (F24):** em Mais › Estudo, revise seus cartões com o FSRS: o Orion mostra a pergunta, você vira o cartão e dá a nota (Esqueci, Difícil, Bom, Fácil), e cada botão já mostra quando o cartão volta. Em Gerar, escolha uma nota do vault ou um PDF e o Orion propõe cartões (pelas perguntas, definições e seções que a nota já tem, ou pelo modelo local, se você marcar); você marca quais salvar. Em Lacunas, o que falta estudar: tópicos citados e nunca escritos, notas curtas que outras citam, cartões que você mais esquece e notas de estudo sem cartões. No chat, `/tutor <nota>` transforma o Orion num tutor que faz perguntas sobre a nota, uma por vez, e corrige com base nela; `/tutor sair` encerra. Tudo fica neste computador.
- **Barra de voz flutuante (F15.07):** enquanto o Orion ouve, transcreve, pensa ou fala (ditado, voz ao vivo ou "Orion"), uma pílula preta aparece no rodapé da tela com uma onda que segue o seu microfone, e a voz dele quando ele fala. Dá para arrastar, não rouba o foco e tem o botão de parar. Some quando a voz para. Configurações › Voz e câmera › "Barra de voz flutuante" (ligada; não liga o microfone).
- **Legendas sobre a tela (F15.08):** com as legendas ao vivo ligadas (Configurações › Voz e câmera › Legendas ao vivo, desligadas por padrão), as falas aparecem sobre qualquer janela, transparentes e sem pegar o mouse, para reuniões, aulas e vídeos. "Traduzir para o inglês" faz o Whisper escrever em inglês o que ouviu, em qualquer idioma. Tudo no computador: nada é gravado nem enviado. Sem modelo próprio, a legenda usa o Whisper do ditado.
- **Briefing em áudio (F15.09):** o briefing da manhã vira um episódio curto de podcast, narrado pela voz instalada no seu computador, sem internet, com vinheta na abertura, sinos entre as partes e encerramento. Ele lê o tempo, a agenda, o que atrasou, os lembretes e agendamentos de hoje e as tarefas em aberto, com no máximo cinco itens por parte. A tela Início mostra o briefing de hoje com Ouvir e Parar, ou Gerar agora quando ainda não saiu. O arquivo fica na pasta `briefings` dos dados do Orion por sete dias. Ligue em Configurações › Conectores e extensões › Automações › Briefing em áudio (desligado por padrão); a voz escolhida sozinha é uma voz masculina em português, e `ORION_BRIEFING_AUDIO_VOICE` troca pelo nome de outra voz do Windows.
- **Interfaces de MCP Apps no chat (F19.04):** quando uma ferramenta de servidor MCP traz uma interface própria (um painel, um formulário, um gráfico), ela aparece no chat logo abaixo da resposta. A interface roda isolada e sem internet: não enxerga o Orion, não acessa a rede e só chama ferramentas de leitura do próprio servidor. O que ela pede para mandar ao chat vira rascunho no campo de mensagem, para você revisar e enviar, e link só abre com o seu clique, com o endereço inteiro à vista.
- **Catálogo de conectores (F19.05):** a página Configurações › Conectores e extensões (antes Conectores e automações) abre com o catálogo de servidores MCP oficiais. GitHub e Linear entram com um token; PostgreSQL entra pelo Postgres MCP Pro instalado no computador, em modo só leitura. O token ou o endereço do banco vai para o cofre do sistema, e cada ferramenta já vem com a classe de risco: leitura roda direto, o resto pede confirmação. Slack e Notion aparecem no catálogo, mas só entram quando o Orion fizer login OAuth na janela.
- **O Orion como servidor de contexto do Claude Code, Cursor e Zed (F19.06):** `orion mcp-servidor conectar claude-code` (ou `cursor`, `zed`) dá à ferramenta acesso só de leitura à sua memória: busca e fatos por padrão, fontes e resultados se você pedir, a memória pessoal ou a de um projeto. Cada ferramenta tem a sua credencial, com validade de até 30 dias, guardada no cofre do sistema; a configuração da ferramenta não leva segredo. O comando mostra o que colar (ou grava no Cursor e no Zed com `--escrever`, guardando uma cópia do arquivo). A ferramenta conversa com o Orion aberto, sem pedir a senha do banco; com o Orion fechado, ela avisa para abrir. `orion mcp-servidor desconectar <ferramenta>` corta na hora e `orion mcp-servidor clientes` lista as conectadas.
- **Salvar no vault pelo navegador (F19.07):** a extensão do Orion para Chrome e Edge (`extensao-navegador/`) guarda a página aberta ou o texto selecionado na caixa de entrada do vault com um clique no ícone, pelo menu do botão direito ou com Alt+Shift+O. A nota leva o título, o endereço e o texto; a seleção vai como citação. Ligue a ponte e gere o código em Configurações › Memória e fontes › Extensão do navegador e cole o código nas opções da extensão. A extensão fala só com o Orion deste computador (127.0.0.1), página nenhuma consegue usar a ponte, e o que ela manda nunca vai ao modelo. Instalação sem loja no [guia de uso](docs/guias/uso.md#extensão-do-navegador). Começa desligada.
- **Sandbox de plugins WebAssembly (F19.03):** o Orion já sabe rodar plugins `.wasm` (componentes WebAssembly do contrato `orion:plugin`) isolados no Wasmtime: no máximo 64 MB de memória, limite de processamento por chamada e nada de rede, relógio, variáveis de ambiente ou disco por conta própria. Um plugin que tente abrir conexão de rede ou ler o disco é recusado antes de rodar, e o Orion segue normal. Arquivos só dentro das pastas que você conceder, e o log do plugin sai com segredos e dados pessoais mascarados. Ainda não aparece na tela de plugins: a instalação e o diálogo de permissões vêm depois.
- **Pesquisa profunda (F21.02):** em Mais › Web › Pesquisa profunda (ou pedindo no chat), dê um tema e escolha rápida (6 páginas), normal (12) ou profunda (20). O Orion planeja as buscas, lê as páginas, segue sozinho os links que importam, anota o que cada fonte diz e escreve um dossiê em Markdown com as fontes numeradas em `Pesquisas/` no vault. Leva até 10 minutos e dá para cancelar. Busca pelo Brave quando há chave (`ORION_BRAVE_API_KEY`, cota gratuita) e, sem chave, pelo DuckDuckGo. Só com as Ferramentas da web ligadas.
- **Navegador guiado ao vivo (F21.03):** a aba "Navegador ao vivo" da página Web mostra a página que o navegador do Orion está vendo, atualizada a cada 2 segundos, os passos da navegação e da pesquisa e as notas tomadas no caminho, com Copiar e Limpar. A imagem é só da janela do navegador do Orion, nunca da sua tela, e nada vai a disco.
- **Monitores de páginas (F21.04):** na aba Monitores da página Web (ou pedindo no chat, com confirmação), diga o endereço, de quanto em quanto tempo olhar (15 minutos a 1 semana) e, se quiser, uma palavra para vigiar só aquele trecho. Quando o texto muda, chega um aviso com as linhas que entraram e saíram (preço, edital, documentação). A primeira leitura só guarda a referência; verificar, pausar e remover ficam na lista.
- **Click to Do (F20.05):** Ctrl+Alt+I (ou Ctrl+K › Click to Do) mostra a foto do monitor em tela cheia e cada linha de texto vira clicável. Num texto: copiar, pesquisar na web, abrir link, escrever e-mail, ou resumir, explicar, traduzir e perguntar ao Orion (vai ao chat). Arrastando, escolhe uma área: copiar o texto dela, salvar o recorte em Imagens/Orion/Recortes ou perguntar sobre a imagem. A foto fica na memória e só sai do computador quando você pergunta
- **Atas de reunião (F20.06):** com "Perceber reuniões" ligado (Configurações › Voz e câmera; começa desligado), o Orion nota Google Meet, Teams ou Zoom abertos e pergunta se você quer gravar. Gravar é sempre clique seu: microfone e som do computador, com a pílula vermelha e o tempo na janela, e para sozinho quando a reunião acaba. Depois, "Gerar ata no computador" (nada sai) ou "com a nuvem" cria uma nota com resumo, decisões, tarefas e a transcrição em Documentos/Orion/Reuniões. Também pela paleta: Gravar reunião
- **Foto da tela sem PowerShell (F20.01):** no Windows, capturar a tela é uma chamada direta ao sistema, mais rápida; o PowerShell fica só de reserva
- **Downloads separados por tipo (F12.05):** em `regras_downloads.yaml`, a linha `por_tipo: ~/Downloads` manda o que nenhuma regra sua pegou para subpastas por tipo (Imagens, Documentos, Planilhas, Vídeos, Áudio, Compactados, Instaladores e outras), e uma regra pode usar `tipo: imagens` no lugar da lista de extensões. Suas regras vêm antes; executáveis e arquivos sem tipo conhecido ficam onde estão; nada é apagado e tudo pode ser desfeito. Vale depois de `orion downloads conceder`, como antes.
- **Orion no macOS (F27.05):** o Orion compila no Mac (11 ou mais novo, Apple Silicon e Intel) e sai como `Orion.app` num `.dmg` (workflow "Compila no macOS"; no release, universal e junto do instalador do Windows). As chaves de API vão para o Keychain. Ainda sem voz, IA local, bandeja e atualização automática no Mac. Assinatura Developer ID e notarização entram quando os segredos da conta Apple estiverem no GitHub; até lá, a primeira abertura pede botão direito › Abrir.
- **Preparação da 2.0 (F27.04):** guia de [migração](docs/guias/migracao.md) (0.1 para 2.0 no Windows e Windows para Mac pelo backup cifrado), `scripts/preparar_versao.py` para trocar a versão e fechar o CHANGELOG, e notas do release tiradas do CHANGELOG. `orion --version` mostra a versão.
- **Spotify pelo chat (F25.04):** "o que está tocando?", "pula essa", "pausa", "toca este link" ou "busca lofi no Spotify": o Orion controla o Spotify instalado no computador, sem conta e sem internet do Orion. "Modo foco por 50 minutos" abre a trilha de foco (a playlist "Deep Focus", ou a sua em `ORION_SPOTIFY_FOCUS`) e, no fim, pausa a música e avisa.
- **Modo jogo (F25.05):** quando um jogo abre (Steam, Epic, Xbox, Riot e outros, ou qualquer programa em tela cheia que não seja navegador ou player), o Orion sai do caminho: segura avisos, rotinas automáticas, palavra de ativação e palmas, pausa as tarefas em segundo plano e a automelhoria, adia os trabalhos pesados e devolve ao sistema a memória que não está usando. Quando o jogo fecha, tudo volta e o que esperou sai. Peça "liga o modo jogo" ou "desliga o modo jogo" a qualquer momento. Nunca mexe no jogo nem em outro programa. Começa desligado: ligue com `ORION_GAME_MODE=true` para a detecção automática.
- **Ferramentas de sistema (F25):** volume exato ("põe o volume em 30"), saídas de áudio, brilho da tela, plano de energia (economia, equilibrado, desempenho), bloquear a tela, timer ("me avisa em 25 minutos"), programas que mais usam memória ou processador, fechar um programa travado, diagnóstico da rede (Wi-Fi, sinal, se a internet e o DNS respondem) e a ficha da máquina. Desligar, reiniciar, suspender e fechar programa sempre pedem confirmação; desligar e reiniciar esperam 60 s e dá para cancelar.
- **Ferramentas de arquivos (F25):** procurar arquivo por parte do nome, tipo e data; ver o que mais ocupa espaço numa pasta; achar arquivos repetidos; renomear vários de uma vez (com prévia); compactar e extrair zip; e limpar a pasta temporária (com confirmação). As pastas que você bloqueou ficam de fora, o zip deixa de fora arquivo de senha e chave, e nada é sobrescrito.
- **PDF, imagem, áudio, vídeo e gravação de tela (F25):** juntar PDFs, separar páginas, tirar páginas e girar; redimensionar, comprimir, girar, espelhar e recortar imagens, uma ou uma pasta inteira; cortar trecho de áudio ou vídeo, tirar o áudio em mp3, deixar o vídeo menor e fazer GIF (estes com o ffmpeg instalado); e gravar a tela em vídeo (com confirmação; o vídeo fica em Vídeos/Orion). Sempre um arquivo novo; o original fica.
- **Auditoria das dependências (F26.04):** o Orion confere sozinho as bibliotecas que usa contra a base pública de falhas do Rust (RustSec), neste computador e sem internet, e avisa quando aparece uma falha que entra no executável. Mostra só o que vale de verdade para o Orion no Windows (versão exata, plataforma, onde a biblioteca entra e se a função afetada é chamada) e diz como corrigir. Configurações › Sistema › Dependências: Verificar, Atualizar a base (baixa só os avisos, por clique) e a opção de atualizar a base toda semana, desligada por padrão.
- **Automelhoria: fila com prova e pausa obrigatória (F26.01, F26.03):** em Mais › Automelhoria, ligue e aponte a pasta do clone do Orion. Ele passa a anotar o que pode melhorar nele mesmo (correção, segurança, desempenho, limpeza, dependências, ferramentas que faltaram), sempre com a prova: o arquivo, a linha, a função, o trecho do código, a evidência e a confiança. Só entra o que tem evidência (pânico, erro repetido, aviso do clippy, teste falhando, CI, RustSec, versão nova, tempo acima do limite); sem duplicata, e o que some do código fecha sozinho. A varredura (clippy, testes, RustSec, versões) só roda com o computador livre e para na hora em que você mexe no teclado ou no mouse, conversa, liga o pânico ou tira da tomada; Pausar agora e Retomar ficam na página. Nada muda no código sem você aprovar. Começa desligada.
- **O Orion abre PRs de automelhoria (F26.02):** um item da fila de automelhoria vira um pull request para você aprovar, escrito pela sua CLI de assinatura (Claude Code ou Codex) numa cópia isolada do repositório. Só abre PR o que o Orion consegue provar: teste novo que falha antes e passa depois (código, backend, segurança, inteligência, ferramentas), medição em release sem sobreposição e com 10% de ganho (performance), os mesmos testes passando com menos linhas (limpeza), o workspace inteiro checado e testado (frameworks) ou prints antes e depois (front end). Em todos: clippy limpo, o check do CI, nenhuma falha nova, tamanho pequeno e nada no núcleo imutável ou nas guardas. O resto é descartado com o motivo em `automelhoria/execucoes.jsonl`. Nunca faz merge, nunca instala dependência e para na hora quando você precisa do PC. Liga e desliga no botão "Abrir PRs" da página Automelhoria (desligado por padrão).
- **"Onde eu deixei?" com a câmera (F18.03, F18.04):** com a vigia de objetos ligada, pergunte no chat "onde deixei minhas chaves?" e o Orion responde quando a câmera viu o objeto pela última vez e em que parte do quadro ("há 22 minutos, às 15:40, à direita, embaixo"). O vídeo do módulo de câmera também conta, e com ele aberto a vigia não liga a câmera de novo. Só o nome do objeto, a hora e a zona vão para o banco, por 7 dias; a imagem nunca sai da memória e pessoas nunca são gravadas. O modelo padrão reconhece o celular; chaves, carteira e fones precisam de um modelo de objetos com essas classes, e o Orion avisa quando o modelo instalado não reconhece o que você perguntou.
- **Chave geral e luz da câmera (F18.06):** em Configurações › Voz e câmera, "Câmera liberada" corta a webcam em todo o Orion, na hora: Face ID, módulo de câmera, foto pedida, presença e objetos deixam de ligar até você liberar de novo, e a escolha continua valendo ao reabrir. Enquanto a webcam estiver ligada por qualquer recurso, uma luz discreta aparece no canto superior direito da janela, com o botão Cortar.
- **Presença na mesa pela câmera (F18.05):** com "Presença na mesa" ligada (Configurações › Voz e câmera), o Orion percebe quando você levanta e quando senta. Ao sair, a janela do Orion some, a memória da tela pausa e notificação e som do sistema esperam (no app e no Telegram os avisos chegam como antes). Ao voltar, a janela reaparece com "Olá de novo" e quantos avisos esperaram; com a janela na bandeja, a saudação vem como notificação. Enquanto você usa teclado ou mouse a câmera não liga: ela só lê um quadro de vez em quando depois de 45 s parado (para saber se você só está lendo) e a cada 10 s enquanto você está fora. Nada é gravado: o quadro vive só na memória. Com rosto cadastrado, só o seu rosto conta como chegada. Tela bloqueada e pânico não usam a câmera.
- **Automelhoria de inteligência (F26.05):** com o seu uso (respostas aprovadas, pedidos refeitos e `#pesado`/`#rapido` escritos por você), o Orion ajusta sozinho qual modelo atende cada tipo de pedido e a ordem da memória. Uma vez por dia, quando você não está usando o computador, ele mede os parâmetros numa avaliação local e só fica com o ajuste que melhora sem piorar nenhum caso. Só números com limites, sem modelo e sem rede; o código, a persona e a política não mudam. Configurações › Modelos › Automelhoria de inteligência mostra a nota, o histórico de versões, roda na hora e volta a qualquer versão ou ao padrão (`orion inteligencia` faz o mesmo na linha de comando).
- **Memória da tela a cada 5 segundos, com o OCR do Windows (F20):** com a memória da tela ligada, o Orion lê o texto da tela a cada 5 s com o OCR do próprio Windows, sem instalar o tesseract (que fica de reserva). A imagem fica só na memória, nunca em disco nem fora do computador. Sem tecla nem mouse desde a última leitura, ou com a tela igual, nada é lido. Janelas privadas do navegador (InPrivate, anônima) nunca são lidas, e uma tela quase igual à anterior não é guardada de novo. Pergunte no chat o que apareceu na tela ("qual era o valor que vi no PDF hoje cedo?").
- **Filtros e linha do tempo no grafo da Memória (F16.05, F16.06):** cada filtro de tipo mostra quantas notas tem, e tipo sem nota some. Clicar num tipo da legenda mostra só ele e enquadra; clicar de novo (ou em "Só …") volta aos filtros de antes. Acima da régua de data aparecem as notas de cada dia; o play mostra o vault crescendo dia a dia, e as notas do dia escolhido ganham um anel fino.
- **Comprimir PDF e converter arquivos pelo chat (F25.06):** peça "deixa esse PDF menor" ou "converte esse docx para PDF" e o Orion usa a ferramenta `converter_arquivo`, gravando uma cópia nova na pasta que você indicar (o original nunca é sobrescrito). Comprimir PDF agora é do próprio Orion, sem programa externo: regrava as imagens grandes, reduz as maiores que 2000 px e reorganiza o arquivo; diz quanto encolheu e não grava nada se não ficar menor. PDF com senha fica de fora. Sem o LibreOffice instalado, Word, planilha, PDF, texto e Markdown ainda convertem entre si pelo texto (txt, html, docx, pdf, pptx, csv, xlsx), com o aviso de que o layout original não vem junto. Também vale no `orion converter`.
- **Efeitos visuais discretos (F17):** os nós acesos do grafo da Memória ganham um halo suave na própria cor (WebGPU), os menus e painéis flutuantes que faltavam ganham o vidro fosco do resto do app, e fora da tomada o Orion corta sozinho o vidro, o brilho e as animações contínuas para poupar bateria. Configurações › Geral › Efeitos visuais (Automático, Sempre, Desligados) e Brilho no grafo (Desligado, Sutil, Médio).
- **Grafo da Memória na placa de vídeo (F16.02 a F16.04):** as forças e o desenho de nós e arestas rodam na GPU (WebGPU da WebView2), no mesmo visual de antes, para aguentar milhares de notas. Se a placa de vídeo não estiver disponível ou falhar, o grafo volta sozinho ao desenho de antes. Em Ajustes do grafo, "Usar a placa de vídeo" liga e desliga, e a linha embaixo mostra onde ele está desenhando e quantos quadros por segundo.
- **Rotina disparada por pasta (F12.06):** uma rotina pode ter o gatilho `{tipo: pasta, valor: "~/Downloads"}`. Quando algo entra, muda ou sai da pasta e ela fica parada por 10 s, o Orion roda a rotina concedida (no máximo uma vez por minuto) e avisa com a contagem ("2 novos"). Só olha nome, tamanho e data dos arquivos soltos, nunca abre arquivo; pasta bloqueada não é vigiada; não perturbe e pânico seguram.
- **Tempo no briefing da manhã (F12.07):** com "Tempo no briefing" ligado, o briefing traz a temperatura agora, a máxima, a mínima e a chance de chuva da sua cidade (Open-Meteo; sai só o nome da cidade). Ligar o briefing agora sugere 7h.
- **Conversa tem prioridade (F13.04):** enquanto você conversa com o Orion (chat, voz, Telegram ou canvas), as tarefas pesadas em segundo plano cedem a vez: a fila não começa tarefa nova, as que rodam ficam pausadas no fim do passo atual e a pesquisa noturna e o resumo das conversas esperam. Dois minutos depois da última resposta, tudo volta de onde parou, e o tempo pausado não conta no limite de minutos da tarefa.
- **Uso real do Claude e do Codex, com aviso e previsão (F13):** Configurações › Uso › Assinaturas mostra o percentual que as próprias CLIs informam, não mais só a estimativa em chamadas, e quando a cota acaba no ritmo atual. Em 80% e 90% da semana chega um aviso (no app e no Telegram, conforme Notificações) dizendo quando acaba e, se apertar, qual assinatura usar. O Orion lê só os números: nunca abre o login das CLIs.
- **Árvore de arquivos com `.gitignore` (F11.04):** a aba Arquivos do painel do chat segue o `.gitignore` do projeto, relido a cada abertura de pasta; abre qualquer nível, filtra pelo nome em todo o projeto e, com "Ignorados", mostra esmaecido o que o `.gitignore` esconde.
- **Diff por blocos com aceite parcial (F11.03):** a aba Diff do painel do chat divide a escrita pendente em blocos, navega entre eles (botões ‹ ›, teclas j/k) e deixa aceitar ou recusar cada um (botões ou teclas a/r). "Aplicar 2 de 3 blocos" grava só o que você aceitou; o resto do arquivo fica como estava. Se o arquivo mudou desde que o diff apareceu, o Orion recusa e pede para abrir o diff de novo.
- **Revisão antes do commit (F11.06):** quando o Orion vai rodar um `git commit`, ele lê antes o que o commit leva e mostra no cartão de aprovação o que achou: segredo (chaves de API, tokens, chave privada, `.env`, `orion.db`), código inseguro (SQL montado com texto, TLS desligado, `unsafe` sem `SAFETY`, HTML sem escapar) e deslizes de boas práticas (`unwrap`, `todo!`, `dbg!`, marcador de conflito). Roda neste computador, sem rede, e o relatório nunca repete o segredo. Com a autorização persistente ligada, um achado crítico ainda faz o Orion pedir sua aprovação antes de commitar. Também dá para pedir a revisão do que está preparado pela consulta Git do projeto (operação `revisao`).
- **Terminal ao vivo no painel do chat:** na aba Terminal, "Abrir PowerShell ao vivo" abre um PowerShell de verdade dentro do Orion, com cores, comandos que pedem resposta no meio (`npm init`) e progresso na hora (`cargo build`). Ctrl+V cola, Ctrl+Shift+C copia, a roda do mouse rola. Abrir pede sua confirmação; com pasta bloqueada fica só o terminal de um comando; pânico fecha. (F11.02)
- **Agendar por dia da semana (F12.03):** "toda terça às 14h", "segundas e quartas às 9h", "de segunda a sexta às 8h", "dias úteis às 7h30" e "todo fim de semana às 10h" viram agendamentos que repetem só nesses dias; "sexta às 18h" e "quarta que vem às 15h" marcam uma vez. "Em 45 minutos" continua valendo.
- **Fila de tarefas em segundo plano que aguenta queda de energia (F12.04):** se o PC desligar ou o Orion fechar no meio, a tarefa recomeça sozinha ao abrir. Se o provedor ou a rede falhar, ela tenta de novo em 1, 4 e 16 minutos antes de desistir, e o aviso final diz quantas tentativas foram.
- **GitHub no painel do chat (F11.05):** aba GitHub com os pull requests abertos do repositório do projeto, o status de CI de cada um, os checks, o diff com número de linha e as conversas de revisão por linha. Clique numa linha para comentar e responda às conversas sem sair do Orion (com o token do GitHub guardado em Configurações). Links só abrem no github.com.

### Segurança

- **Leitura de fora para no pânico (F19.06):** com o modo pânico ligado, nenhum cliente MCP de fora (Claude Code, Cursor, Zed ou o servidor de leitura) lê a memória.
- **Auditoria final (F27.01):** repositório baixado não roda mais programa pelo `git status` (filtro, textconv e include da config dele) nas consultas de Git e ao abrir um projeto; `git` pelo terminal do modelo, caminho de rede (`\\host`) e curinga pedem confirmação; ler arquivo baixado conta como conteúdo externo; capturar a tela, analisar uma imagem e transcrever um áudio pedem confirmação antes de mandar ao provedor; no Windows, `\\?\`, nome 8.3, `.env::$DATA` e ponto no fim não passam mais pela pasta bloqueada nem pela regra de segredo; com a autorização persistente, gravar o `mcp.json`, as permissões ou o banco, ou apagar o código pelo shell, ainda pede a confirmação de auto-modificação; as credenciais do Claude, do Codex, do gh, do gcloud e do Azure pedem confirmação para ler. Detalhes em `docs/testes/2026-12-19/AUDITORIA-F27.md`.
- **Auditoria final, segunda parte (F27.01):** no pânico, só o modelo local responde, a busca fica só por palavra e o Telegram só aceita `/panico`; o navegador guiado sai por um proxy local que conecta no IP conferido (contra DNS rebinding); a revisão do commit vale para todo comando e commit que ela não acompanha pede o cartão; o audit mascara chave privada, `Bearer`, senha em URL e `VAR_SECRETA=valor`; resultado de MCP conta como conteúdo externo (`"confiavel": true` desliga); a CLI delegada não recebe segredos de outros serviços.
- **Modo offline (F27.02):** com `ORION_OFFLINE=true`, nenhum byte sai do computador: o Orion usa só o modelo local e desliga provedores de nuvem, Telegram, web, voz na nuvem, embeddings remotos, MCP, sincronização do vault e a checagem de atualização. Uma barreira recusa qualquer conexão que não seja para o próprio computador, antes até de consultar o DNS.

### Mudado

- **Telegram desligado por enquanto (M3 adiada):** o bot não sobe mais, mesmo com token e IDs salvos, e a janela deixou de mostrar o interruptor do Telegram, a coluna dele nos avisos e os campos do bot no primeiro uso. O código continua no projeto e volta trocando `TELEGRAM_LIGADO` para `true`. Quem já tinha o código do Telegram no login continua recebendo o código na janela.
- **YAML por uma biblioteca mantida:** o `serde_yaml`, abandonado, foi trocado pelo `serde_norway`, a continuação dele com a mesma API; sai o `unsafe-libyaml` sem manutenção (RUSTSEC-2024-0449). Notas, skills e regras em YAML são lidas como antes.
- **Documentação refeita:** README novo, com recursos, telas, instalação, arquitetura e roadmap; a pasta `docs/` ganhou índice, guias (instalação, uso, configuração, linha de comando, desenvolvimento), roadmap, decisões (uma ADR por arquivo) e histórico. O `ORION.md` voltou a ser um resumo do estado atual, e a `ARQUITETURA.md` começa pelo que existe hoje.
- **Visual dos painéis novos alinhado ao resto do app:** no painel do chat, a aba ativa volta a ter o traço (agora no azul petróleo), "Aprovar tudo" e "Publicar comentário" ficam iguais ao Aprovar do chat, listas vazias aparecem num quadro discreto e o terminal ao vivo perde o anel de foco grosso. Os avisos trocam o âmbar por uma terracota apagada (o amarelo do terminal também), Configurações › Uso pinta a barra a partir de 80%, Aprovações destaca o Aprovar e a contagem de notas da Memória não some mais à direita.
- **Instalador e primeiro uso mais limpos:** as pastas da etapa "Onde instalar" deixam de aparecer dentro de uma segunda moldura; tamanhos e porcentagens usam a fonte mono; somem os brilhos coloridos dos pontos de estado, do modelo escolhido, da barra de instalação e da palavra ORION.
- **Configurações com números alinhados:** os valores das barras de Uso e Sistema usam algarismos de largura fixa, para as colunas não dançarem; CSS das Configurações e do primeiro uso sem regras repetidas.
- **Início mais calmo:** a borda do campo de mensagem deixa de ter gradiente petróleo→índigo e brilho, e só acende no acento ao focar; some a mancha índigo animada atrás da esfera (fica uma luz parada do acento) e o reflexo que corria sem parar pelo seu nome.
- **Conversa longa abre mais rápido:** o histórico de uma conversa com milhares de mensagens carrega cerca de 10 vezes mais rápido (5 mil mensagens: de 100 ms para 10 ms por página).
- **Sem âmbar no Segundo plano:** o cartão de tarefa que espera você tinha a borda amarelada que tinha sobrado; agora usa a terracota dos avisos.
- **Janela mais leve enquanto o Orion responde:** a luz que percorre a borda do campo de mensagem gira de um jeito que a placa de vídeo cuida sozinha, sem redesenhar a janela a cada quadro, e a resposta em fluxo é atualizada no máximo 20 vezes por segundo, juntando os pedaços que chegam juntos. O visual é o mesmo.
- **Linha do tempo abre na hora:** com a memória da tela ligada, a linha do tempo da semana carrega em uma fração de segundo (100 mil leituras da tela: de 1,3 s para 0,05 s) e o Orion não sobe mais de memória ao abri-la.
- **Busca de conversas rápida com palavras comuns:** procurar uma palavra que aparece em muitas mensagens deixou de levar segundos (termo em 60 mil mensagens: de 4,5 s para 0,14 s).
- **Aviso rápido discreto:** o aviso que aparece embaixo da janela ("Copiado", "Salvo") deixa de ser um bloco azul petróleo e vira uma superfície grafite com fio fino, igual ao das Configurações.
- **Voz ao vivo sem brilho pulsando:** o orbe da pílula de voz deixa de piscar um halo verde ao falar e petróleo ao gravar; o estado continua nos anéis e na borda.
- **Orion abre sem esperar os servidores MCP:** a janela aparece antes de os servidores do `mcp.json` terminarem de subir (um `npx` baixando o pacote segurava a abertura por segundos, e um servidor travado, por até 50 s). As ferramentas deles entram na conversa assim que ficam prontas.
- **Executável menor:** o `orion.exe` encolhe cerca de 5% com a otimização completa na hora de ligar o programa.
- **Rótulos em caixa normal:** os rótulos de seção ("Seu PC", "Projetos", "Configurações", etapas do instalador e do primeiro uso, seções das Configurações e do Maestro) deixam a caixa alta espaçada e passam a caixa normal, um pouco maiores. A palavra ORION e a assinatura "por OBELYX" continuam como marca.
- **Teclado em menus e diálogos:** ao abrir um menu ou diálogo (seletor de modelo, menu da conversa e da conta, Maestro, editor, conflito do vault, diálogos das Configurações), o foco entra nele; Tab circula só dentro dele, as setas, Home e End andam pelos itens do menu e, ao fechar com Esc, o foco volta ao botão que o abriu. Esc também fecha o menu do Maestro. Campos de texto em foco ganham um halo suave além da borda.
- **Reranker local muito mais rápido, e só com os recursos de visão:** o reranker local da memória (opt-in) passa a rodar no ONNX Runtime que vem com os recursos de visão: as mesmas notas, cerca de 40 vezes mais rápido. Sem os recursos de visão instalados, ele fica desligado e a busca segue sem reordenar. A detecção de objetos da câmera também passa a exigir os recursos de visão (antes havia uma reserva lenta na CPU).

### Corrigido

- **Pânico e automelhoria:** o modo pânico agora interrompe e impede a automelhoria também pela pausa obrigatória (F26.03); a leitura do estado do pânico ali esperava outro formato e não via o pânico ligado.

### Removido

- **Extensão do VS Code (F11.07)** saiu do plano: não será feita.

## [0.1.0] — 2026-12-12 · V1

Primeira versão usável no Windows: um executável em Rust (`orion.exe`) com o núcleo e as janelas em Dioxus, sem porta de API e sem Python no produto.

> **Antes de publicar:** falta o aceite na janela real do Windows (WebView2, DPI de 125 a 200%, câmera, microfone e Face ID) e o primeiro release assinado (`release.yml` com a tag `v0.1.0`). Os itens abaixo compilam e têm testes no Linux; os que dependem do Windows estão marcados em [ORION.md](docs/ORION.md).

### Destaques

- **Janela principal em Dioxus** (`orion-main`, WebView2), no mesmo visual do instalador e do primeiro uso. A interface em iced foi apagada (cerca de 23 mil linhas). Sem o WebView2 Runtime, o Orion avisa e encerra. (#158, #159, #161, #163–#170, #172, #177)
- **Configurações ligadas ao núcleo:** nove páginas com dados reais (RAM, atalhos, uso das APIs, servidores MCP, skills, backup, voz) e opções que têm efeito na hora. (#157, #162, #178–#180)
- **Ilha de desktop com Face ID:** a leitura do rosto aparece na Dynamic Island no topo da tela, e a ilha some com o Orion em foco. (#133, #149, #166, #170, #176)
- **Instalador e primeiro uso em Dioxus**, com a constelação nítida e downloads verificados por SHA-256. (#151, #153, #183)
- **Visual v2:** fundo grafite com o azul petróleo, vidro leve, céu estrelado no chat, aurora e composer de vidro no início, e componentes da Stackyard (holofote, dica própria, indicador deslizante, borda de luz). (#227, #230, #232, #234, #236, #240, #243)
- **Movimento em todas as janelas:** camada comum de tempos, curvas, foco por teclado e rolagem; paleta, menus, painel de contexto, modais, Configurações, instalador e ilha animados, respeitando o movimento reduzido do sistema. (#191, #192, #195, #196, #197, #199, #202)

### Adicionado

**Conversa**
- Chat em streaming com Markdown (blocos de código com Copiar), ferramentas em chip, cartões de aprovação (Aprovar e Negar) e aviso antes de enviar dado privado. (#215, #232)
- Anexos (até 8 por mensagem) e colar imagem com Ctrl+V.
- Seletor de modelo e de esforço: Auto, Orion (APIs gratuitas) e Claude e Codex pela assinatura, via CLI oficial. (#106, #146, #187)
- Modelo que respondeu, Copiar e Gerar outra resposta em cada resposta; Editar no seu pedido; ditado e voz também no chat e no Início. (#184, #218)
- Comandos de barra respondidos sem passar pelo modelo: `/mcp`, `/skill`, `/nuvem`, `/maestro`, `/voz` e `/ajuda`. (#238)
- Painel de contexto com projeto, branch e árvore da pasta com os arquivos alterados; aba Diff com a escrita que espera aprovação e Terminal ligados ao núcleo. (#212, #229)
- Menu da conversa (fixar, renomear, abrir nota no vault, arquivar, apagar com segundo clique) e painel de contexto com as abas Contexto, Arquivos, Diff, Terminal e Artefatos. (#165)
- Editor de notas do vault com prévia, diff e tela de conflito entre a sua versão e a do Orion. (#165)

**Páginas**
- Início com o orbe e Memória com o grafo do vault indexado, com filtros, busca, forças, zoom e linha do tempo. (#159, #161, #184)
- Barra lateral sempre aberta com Nova conversa, Memória e Maestro; as outras páginas ficam em "Mais", que abre deslizando. (#184, #202, #225)
- Aprovações com histórico e Desfazer, que devolve o arquivo ao estado de antes de uma escrita do Orion (últimas 50), (#212) Projetos com criação a partir de pasta ou repositório, e Rotinas com rodar, ligar e criar. (#163)
- Rotina com gatilho de horário (`gatilhos: [{tipo: horario, valor: "08:45"}]`), só depois da concessão, e aviso do resultado no app e no Telegram. (#239, #242)
- Maestro: canvas infinito com espaços, chats, notas, páginas e molduras, setas que passam a saída de um chat como dado e missões divididas em subtarefas. (#105, #106, #107, #167)
- Segundo plano (missões do Maestro e tarefas na nuvem), Conhecimento (fatos com fonte; editar ou esquecer muda a nota no vault) e Arquivadas. (#167, #169)

**Camadas e atalhos**
- Paleta (Ctrl K) com conversas, notas do vault, páginas e comandos; captura rápida (Ctrl+Alt+O) de tarefa, lembrete, gasto ou nota; mini-janela (Ctrl+Alt+Espaço). (#164)
- Bandeja e atalhos globais na janela Dioxus: fechar esconde na bandeja e `--background` começa escondido. (#172)
- Comando "Ocultar a ilha" / "Mostrar a ilha" na paleta. (#176)
- Ctrl+Alt+I ("Isso?") fotografa a tela e abre uma camada para perguntar sobre ela; a imagem só sai do computador quando você envia a pergunta. (#217)

**Ferramentas e canais**
- `calcular`: conta exata por analisador próprio, sem shell nem eval. (#241)
- `gerar_documento` gera apresentação PowerPoint (`pptx`). (#223)
- Organizador de Downloads também na Área de Trabalho (e outras pastas, até 5), com desfazer dos últimos 7 dias. (#245)
- Telegram: `/status`, `/nuvem` e `/briefing voz`. (#231, #235)
- Pedido da camada rápida que falha sobe para os provedores da camada pesada antes do modelo local. (#233)

**Voz e visão**
- Palavra de ativação "Orion" pelo Whisper local, ligada por padrão e sempre local; palmas calibradas. (#141, #152)
- Ditado com menos latência (pré-carga, cache e corte de silêncio). (#144)
- Voz do Orion pelo Gemini TTS (Charon, tom calmo), com chave e teto mensal próprios. (#145)
- Voz ao vivo e microfone na janela e na ilha; HUD da câmera com rosto, objetos e gestos. (#147, #166, #174)

**Configurações**
- Chaves do Gemini, Groq e Cohere guardadas no cofre pelo diálogo, com a ordem dos provedores atualizada na hora. (#179)
- Fontes da memória, briefing, pesquisa noturna, Telegram, presença e "Onde eu deixei" passam a ligar o núcleo. (#179)
- Adicionar servidor MCP, importar do Claude e do Codex, baixar modelo local, exportar backup, foto de perfil e Face ID (cadastrar e apagar). (#179)
- Aparência (fonte, tamanho, largura da conversa e movimento reduzido) e tom das respostas (conciso, normal, detalhado, mais instruções extras). (#180)
- Como o Orion te chama, avisos por Windows, som e Telegram, modelo padrão das conversas novas e o agente do Maestro passam a ter efeito. (#187)
- Privacidade › Pastas: lista as pastas confiáveis e as bloqueadas, com seletor para adicionar e remover; a pasta dos projetos já entra como confiável. (#186)
- Manter o modelo local carregado por 5, 15 ou 30 minutos depois da resposta (Configurações › Modelos). O padrão continua descarregando ao fim de cada resposta; o teto de 30% da RAM vale sempre. (#92, #190)

**Segurança**
- Ler, gravar ou rodar comando que cita pasta do sistema pede aprovação a cada vez, mesmo com a autorização persistente. (#186)
- Segredos são barrados antes de gravar no vault (captura rápida, "ler depois", escrever arquivo e gerar documento). (#188)
- Ligar o modo autônomo, liberar ferramentas, guardar chave de API e exportar backup pedem a senha, com a trava de tentativas do login. (#188)
- Dependências com alerta de segurança atualizadas. (#185)
- Ferramenta MCP que muda de descrição ou de esquema depois de vista fica bloqueada até você aceitar. (#226)
- `consultar_git` passa a contar como conteúdo externo, e limite de taxa 0 nega sem pânico. (#205)

**Marca e distribuição**
- Ícone novo (três estrelas) e marca Obelyx em Configurações › Sistema › Sobre. (#139, #150)
- `release.yml` publica instalador e app no GitHub Releases com feed assinado por minisign. (#88)
- `pr-check.yml`: `cargo check` no Windows em cada PR que mexe em `Orion_Rust/` e a cada push na `main`, sem cancelar o check da `main`. (#177, #214, #220)
- `release.yml` com modo `ensaio` (compila e monta o feed sem chave nem tag) e testes do feed assinado, do banco cifrado antigo, do grafo e do canal das janelas. (#214)

### Mudado

- O Orion existe só em GPU (Vulkan); a variante CPU saiu. (#143)
- Provedores de API ajustados às chaves em uso. (#154)
- Visual mais suave na entrada, na ilha, na barra lateral, nos diálogos e no chat. (#155, #156)
- Barra lateral e Configurações enxutas; ferramentas no chat simplificadas. (#140, #148)
- SQLite atualizado para 3.54. (#177)
- Palavra "Orion" e palmas começam desligadas quando não há configuração; o instalador continua ligando as duas. (#198)
- O seletor do chat oferece Auto, Orion (APIs gratuitas) e Claude e Codex pela assinatura; Gemini saiu do chat, que não aceita Gemini por assinatura. (#187)
- A escala da interface vale já ao abrir a janela. (#198)
- O build do Windows usa cache do SDK Vulkan e sccache, e publica só o artefato `Orion-Windows-Completo`. (#175, #182)

### Corrigido

- Os botões "Escolher" do primeiro uso abrem o seletor de pasta na frente da janela. (#183)
- Janela Dioxus depois da migração: maximizar e restaurar, barra recolhida com botão de volta, seletores do Início, conversa nova no projeto escolhido, Sair do menu da conta, listas de Aprovações, Projetos e Rotinas ao abrir, nota aberta pela paleta e Configurações sem abrir um terminal. (#184)
- Instalador: libera escrita ao grupo Usuários em `C:\ProgramData\Orion` (o app sem elevação não abria), avisa quando a pasta do modelo não existe, "Alterar" abre o seletor de pasta do sistema e as linhas do "Seu PC" não escondem mais o status. (#194, #195, #198)
- Primeiro uso aberto pelo instalador não herda mais a elevação (terminava em "O Orion principal não respondeu"). (#200)
- Desinstalador apaga a pasta do app que ficou vazia. (#193)
- A paleta devolve o foco à janela ao fechar. (#201)
- Instalador sobrescreve as preferências de atualização em vez de mantê-las velhas. (#142)
- Fixture do teste MCP restaurada e `serde_json` atualizado no CI do Windows. (#160, #171)

### Removido

- Interface em iced (`orion-app`) e a dependência `iced` do workspace: a desinstalação e "O que mudou" do instalador passaram a Dioxus, no visual do instalador, e a GPU é detectada pelo DXGI, que também mostra a VRAM de placas AMD e Intel. (#177, #181) A janela principal em Dioxus volta a abrir "O que mudou" na primeira abertura visível depois de uma atualização.
- Página "Em migração" da janela principal. (#181)
- Das Configurações: "Fundo Mica", "Legenda" da câmera e "Importar" do backup, que não tinham efeito. (#179)
- Workflow de testes `rust-windows.yml`; os testes rodam à mão (`cargo test --workspace`). (#173)

### Conhecido

- Sem aceite na janela real do Windows: WebView2, DPI, foco da ilha, câmera e microfone foram testados só no Linux (Xvfb e WebKitGTK).
- Release assinado ainda não publicado; até lá, o pacote sai do workflow manual `windows-app-completo.yml`.
- O candidato sintético da palavra de ativação por openWakeWord ainda tem falsos disparos; o motor padrão é o Whisper.

## Antes da 0.1.0

O Orion começou em Python (outubro de 2026) e foi reescrito em Rust a partir do PR #30 (outubro a novembro de 2026): núcleo, memória em SQLite, política de ferramentas, MCP, voz, visão, instalador e atualizador. O histórico completo está nos PRs #1 a #137 e no registro de decisões de [ORION.md](docs/decisoes/registro.md).

[Não lançado]: https://github.com/antoniossalomao/Orion/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/antoniossalomao/Orion/releases/tag/v0.1.0
