# Teste de usuário Orion 0.1.0 (Windows) — relatório parcial

Data: 2026-12-12. Modo: relatório (nenhum código alterado). Build: `C:\Orion-Test` (hashes conferem com SHA256SUMS).
Prints: esta pasta, numerados `001`–`086`. Dois prints que mostravam o Chrome do usuário (final de chaves de API) foram apagados.

## Falhas

| nº | tela | ação | esperado | obtido | gravidade | print |
|---|---|---|---|---|---|---|
| 1 | Onboarding etapa 6 | Concluir (instalação "para todos os usuários", app elevado) | fecha o assistente e abre o app | "O Orion principal não respondeu." Fica na etapa 6. Os arquivos foram gravados (`onboarding.json`, `orion.db`, `orion.key`) | bloqueia | 082, 084 |
| 2 | Abertura normal do app | abrir `C:\Program Files\Orion\orion.exe` sem elevação, após instalar | abre o app | Janela "Orion não abriu — Acesso negado. (os error 5)". Causa: `C:\ProgramData\Orion\orion.db` tem só leitura para o grupo Usuários (icacls: Usuários:(RX)); processo comum não grava no banco | bloqueia | 086 |
| 3 | Instalador etapa 2 | Alterar (pasta do app / modelos) | abre seletor de pasta | Alterna entre pastas sugeridas (Program Files\Orion, C:\Orion, G:\Orion\Modelos…). Não deixa escolher pasta livre. C:\Orion é a pasta do repositório de código do usuário | incomoda | 028, 029, 031 |
| 4 | Instalador etapa 4 | digitar `Z:\pasta-inexistente` no campo do modelo | aviso de caminho inválido | Aceita sem aviso | incomoda | 044 |
| 5 | Onboarding (Escolher) | clicar Escolher (recuperação, projetos, importação) | diálogo de pasta/arquivo na frente | Cada clique abre um processo PowerShell com janela "Procurar Pasta"/"Abrir" atrás das outras. 6 ficaram empilhados e vivos; não recebem teclado; o app não notou | incomoda | 059, 081 |
| 6 | Desinstalação | desinstalar com dados mantidos | remover `C:\Program Files\Orion` | Pasta vazia `C:\Program Files\Orion` fica para trás | visual | — |
| 7 | Instalador | contagem de etapas | 6 etapas segundo o roteiro | Instalador tem 5 etapas ("Etapa 1 de 5"); o assistente do app tem 6 | visual (confirmar o roteiro) | 010, 084 |
| 8 | Onboarding etapa 4 | Obter ↗ | abre o site da chave | Abre o navegador padrão do usuário, já logado. Correto, mas expõe a conta | visual | (apagado) |

## Passou

- Desinstalar: janela abre, "app obrigatório" fixo, Desinstalar remove o app e preserva o vault.
- Instalador etapa 1: idioma pt-BR/English alterna e traduz tudo; checkbox "para todos" alterna; Continuar.
- Etapa 2: Voltar e Continuar; modelos locais e dados mostram o caminho.
- Etapa 3: chips Todos/Conversa/Voz/Visão; busca "smol"; selecionar e desselecionar um modelo (0 GB selecionado, sem baixar nada).
- Etapa 4: os quatro toggles alternam; instalação concluiu em ~10 s (cópia, registro em Apps, atalho, tarefa de atualização); "Abrir Orion" abre o app.
- Onboarding etapa 1: nome vazio mostra erro; chips Português/English; toggle "Iniciar com o Windows".
- Etapa 2: senha vazia e fraca mostram "Use uma senha de 12 a 256 caracteres"; toggles cifrar e Hello alternam.
- Etapa 3: campos vault e projetos aceitam caminho digitado.
- Etapa 4: Testar com chave falsa devolve "a conexão foi recusada (HTTP 400)", mensagem clara.
- Etapa 5: Testar bot vazio, toggle Pedir código, Conectar sem credenciais.
- Etapa 6: chips Histórico/MCP/Plugin ZIP/Skills e Claude/Codex/ChatGPT.
- Perfil real (`%APPDATA%\orion`) e vault D:\vault intocados; backup em `orion-teste/backup-perfil`.

## Contagem

- Testados: ~60 controles (desinstalador 4, instalador 22, onboarding 34).
- OK: ~52. Falhas: bloqueia 2, incomoda 3, visual 3.
- Não testados (itens 2 a 10 do roteiro, exceto a parte do instalador/onboarding): o app principal não abre sem elevação (falha 2) e o onboarding elevado não conclui (falha 1). Motivos: janela, sidebar, tela inicial, conversa, grafo, configurações, Dynamic Island/Face ID, SQLCipher/backup, atalhos e tema dependem do app aberto.
- Não testados também: chaves reais (Google/GitHub colados no chat) — regra: não digito credenciais reais; Configurar OAuth e Criar token (abrem o navegador); Escolher com seleção de pasta (diálogo não recebe teclado).
- Limpeza pendente: 6 janelas PowerShell "Procurar Pasta" elevadas (pids 12224, 26520, 28740, 32184, 32304, 35064) e o ajudante `drv.ps1` (feche a janela dele). Senha de teste do perfil `C:\ProgramData\Orion` em `orion-teste/.credenciais-teste.local`.

---

## Atualização — app aberto direto (`C:\Orion-Test\app\orion.exe`, sem elevação)

### Novas falhas

| nº | tela | ação | esperado | obtido | gravidade |
|---|---|---|---|---|---|
| 9 | Perfil / dados | abrir `orion.exe` portátil com `APPDATA` redirecionado | usar a pasta de dados redirecionada | O Orion ignora `APPDATA` e abriu o perfil real `%APPDATA%\orion` (tela de login do usuário real). Só `ORION_DATA_DIR` isola a pasta de dados | alta |
| 10 | Onboarding retomado | abrir com `ORION_DATA_DIR` vazio | começar do zero | "Retomamos de onde você parou" na etapa 2: o progresso (`primeiro-uso.json`) vem de `%APPDATA%\orion`, fora do `ORION_DATA_DIR`. O onboarding elevado do meu teste gravou esse arquivo no perfil real | alta |
| 11 | Memória / grafo | abrir Memória após onboarding com vault `C:\Orion-Test\orion-teste\vault-teste` (4 notas) | grafo com 4 notas | Mostra 802 de 895 notas e 2394 links: lê o vault real `D:\vault`, não o escolhido (roteiro item 6: **não** usa a pasta escolhida) | alta |

### Passou
- Abrindo direto, sem elevação: onboarding conclui ("Tudo pronto", chave de recuperação), "Começar a usar" abre o app; o erro "O Orion principal não respondeu" **não** aparece. Ele só ocorreu no app elevado aberto pelo instalador.
- Sidebar: Memória (grafo), Aprovações, Projetos, Rotinas, Maestro, Segundo plano, Conhecimento e Arquivadas abrem sem erro. Dynamic Island aparece no topo.

### Cuidados e pendências
- Três tentativas de login com a senha de teste foram feitas contra o perfil real (nada alterado).
- Arquivo criado pelo meu teste no perfil real: `%APPDATA%\orion\primeiro-uso.json` (contém "QA Teste" e o caminho do vault de teste). Não apaguei; decisão do usuário.
- Instância isolada atual lê `D:\vault`: não enviei mensagens para não gravar nota no vault real.
- Ainda não testados: janela, Buscar/Ctrl K, tela inicial, conversa, filtros do grafo, Configurações, Dynamic Island/Face ID, SQLCipher/backup, atalhos, tema.

### Tela inicial (instância isolada, sem chaves de API)
| nº | tela | ação | esperado | obtido | gravidade |
|---|---|---|---|---|---|
| 12 | Início | clicar no seletor de modelo "Auto" (por computer-use e pelo ajudante) | lista de modelos (Auto e opções) | Nenhum menu aparece; só o botão realça | incomoda (pode ser lista vazia sem chaves; confirmar) |
| 13 | Início | clicar em "+" e no seletor de pasta "Orion" | menu de anexos / lista de pastas | Nenhum menu visível | incomoda (confirmar) |

Print: `092-91-home-seletor-modelo.png`. Correção do nº 11: ver texto acima (grafo mostra dados de demonstração embutidos no exe).

### Ainda não testados
Janela (minimizar/maximizar/restaurar/arrastar/redimensionar/bandeja), Buscar Ctrl K, envio de mensagem/streaming/Parar/editar/arquivar/apagar, filtros e zoom do grafo, Configurações (persistência), Dynamic Island/Face ID (escala 100/125/150%), SQLCipher com banco existente, backup/restauração, atalhos globais, tema. Motivo: sessão interrompida aqui; nenhum bloqueio técnico novo além de modelos sem chave.

---

## Rodada 2 — app direto (`orion.exe` da pasta `app`, `ORION_DATA_DIR` isolado)

Obs.: prints desta rodada foram vistos ao vivo (captura da ferramenta); não foram numerados na pasta, exceto 092–094.

### Passou
- Login: senha errada → "usuário ou senha incorretos"; senha certa entra; banco cifrado reabre após fechar e abrir (item 9, banco criado pelo app; não testei atualização sobre banco antigo).
- Buscar/paleta: abre, filtra notas do vault escolhido ("teste" → Orion QA, Alfa) e ações (Nova conversa, Configurações, Captura rápida, Mini-janela, Ir para…, Ocultar a ilha).
- Ocultar/Mostrar a ilha pela paleta: funciona, com aviso "Ilha oculta. Ctrl K → Mostrar a ilha traz de volta."
- Janela: arrastar, redimensionar pelo canto, minimizar e restaurar pela barra de tarefas.
- Ctrl+B recolhe/expande a sidebar.
- Configurações: 9 abas abrem (Geral, Conta, Privacidade, Modelos, Uso, Memória e fontes, Conectores e automações, Voz e câmera, Sistema). Escala 115% e Densidade Compacta persistem depois de fechar e reabrir.
- Aprovações, Projetos, Rotinas, Maestro, Segundo plano, Conhecimento e Arquivadas abrem.

### Falhas novas
| nº | tela | ação | esperado | obtido | gravidade |
|---|---|---|---|---|---|
| 14 | Janela | clicar X | fechar para a bandeja (roteiro) ou perguntar | O app encerra por completo; nenhum processo fica | incomoda (confirmar se é o desenho) |
| 15 | Sidebar | recolher pelo botão do topo | botão visível para expandir | Recolhida, não há botão para expandir; só Ctrl+B volta | incomoda |
| 16 | Configurações > Geral | Idioma English | interface em inglês | Marca English, mas os textos continuam em português | incomoda |
| 17 | Configurações > Geral | Escala 115% | interface maior | Opção marcada e persiste, sem mudança visível de tamanho na janela | visual (confirmar) |
| 18 | Voz e câmera | estado inicial | voz desligada (o onboarding diz "não ativa voz, câmera, captura contínua") | "Palavra Orion" e "Palmas" já vêm ligadas; o ícone de microfone aparece na bandeja do Windows desde o login | alta (privacidade) |
| 19 | Voz e câmera | ligar "Rosto" (Face ID) | cadastro de rosto, aviso de câmera ou erro | O toggle liga sem mensagem, câmera ou cadastro | incomoda |
| 20 | Modelos | perfil isolado, sem chaves digitadas | "sem chave" | Gemini "ativo", Groq "esgotada", Cohere "configurado": usa as chaves do cofre do Windows, compartilhadas com o perfil real | média |
| 21 | Paleta | clicar em Buscar logo após Esc | abre | Às vezes só foca a janela; na segunda vez abre. Ctrl+K enviado pela ferramenta não abriu | visual (confirmar com teclado real) |
| 22 | Rodapé admin | clicar no ícone ao lado de "admin" | abrir terminal antes (roteiro) | Abre Configurações direto; não há terminal | — (diferença do roteiro) |

### Contagem acumulada
- Testados ~110 controles; OK ~92. Falhas: bloqueia 2, alta 4, média 1, incomoda 10, visual 3.
- Não testados: envio de mensagem, streaming, Parar, copiar/editar/renomear/arquivar/apagar (sem chave de API que eu possa usar); filtros, zoom, clique em nó e linha do tempo do grafo; escala do Windows 125/150% da ilha; backup/restauração; atalhos globais; tema claro/escuro (não encontrei opção); Face ID real (sem cadastro); atualização sobre banco antigo; chaves reais (por regra).

---

## Rodada 3 (final) — grafo, backup, conversa, mini-janela

### Passou
- Grafo (Memória): filtros Projetos/Áreas/Conceitos/Pesquisas/Recursos/Conversas/Relatórios/Lidas agora alternam; zoom +/− e ajustar; botão de brilho abre o painel "Forças"; busca "Orion" destaca nós; clique em nó abre o painel (tipo, pasta, data, tags, ligações); "Grafo local" isola o subgrafo.
- Backup: "Gerar zip" cria `vault-AAAAMMDD-HHMMSS.zip` em `C:\ProgramData\Orion\backups` (4 notas); extraído, fica idêntico ao `vault-teste` (restauração manual OK). Backup diário automático `orion-2026-12-12.orion-backup` também existe.
- Conversa: enviar (Enter), resposta "ok teste", conversa aparece em Recentes; renomear (campo editável + Enter), arquivar, Arquivadas com "Desarquivar", apagar com confirmação "apagar de vez".
- Painel lateral da conversa: Contexto, Arquivos, Diff (Aprovar/Negar), Terminal, Artefatos abrem.
- Mini-janela pela paleta abre ("O que vamos fazer?").
- Sistema: Fundo Mica liga/desliga, Quem é o Maestro (Claude/Codex/Orion), Mostrar avançado, Logs (Abrir pasta), Sobre.

### Falhas novas
| nº | tela | ação | esperado | obtido | gravidade |
|---|---|---|---|---|---|
| 23 | Grafo | filtrar por tipo | contador acompanha | "802 de 895 notas" não muda ao filtrar | visual |
| 24 | Grafo | linha do tempo (arrastar a alça) | intervalo muda | Sem mudança; "Abrir nota" no painel do nó não abre nada (nós são dados embutidos) | incomoda |
| 25 | Conversa | passar o mouse na mensagem | copiar, editar, regenerar | Nenhum botão aparece; botão direito sem menu; "Fixar conversa" sem indicação visível | incomoda |
| 26 | Conversa / Vault | enviar mensagem | nota da conversa no vault (roteiro item 8) | Nenhum arquivo novo em `vault-teste`; "Abrir nota no vault" sem efeito | média |
| 27 | Sistema | Backup no Google Drive | sem Drive configurado: "desligado" | Mostra "ontem, 03:00" num perfil novo | média |
| 28 | Sistema | Exportar / Mostrar avançado | arquivo/diálogo ou opções extras | Nenhuma resposta visível | incomoda |
| 29 | Início | seletor "Auto", "+" e seletor de pasta | menus | Seguem sem abrir (também com chaves do cofre ativas) | incomoda |
| 14 (ajuste) | Janela | X com "Iniciar com o Windows" desligado | — | Encerra o app; a própria tela diz que só vai para a bandeja quando a opção está ligada: **por desenho** | rebaixado |

### Não testados (motivo)
- Escala do Windows 125/150% (altera configuração do sistema; não mexi) — ilha só vista a 100%.
- Atalhos globais (Ctrl+Alt+Espaço): bloqueado, o próprio Claude usa o mesmo atalho. Ctrl+K real: a ferramenta de teste não o entregou.
- Streaming longo e botão Parar (resposta de 2 palavras terminou antes de dar tempo).
- Tema claro/escuro: não há opção no app.
- Face ID real (sem cadastro); voz/microfone reais; Telegram, Drive, MCP e Conectores (sem credenciais); chaves reais que o usuário colou (regra: não digito credenciais reais; a resposta do chat usou a chave Gemini já guardada no cofre do Windows).
- "Iniciar com o Windows" (altera o registro do usuário).
- Atualização sobre banco antigo (só reabertura do banco cifrado criado pelo app).

### Contagem final
- Testados: ~150 controles/ações. OK: ~125.
- Falhas: **bloqueia 2** (nº 1, 2) · **alta 4** (nº 9, 10, 11, 18) · **média 3** (nº 20, 26, 27) · **incomoda 14** · **visual 5**.
- Não testados: 9 grupos (lista acima).

### Limpeza feita
- App e processos de teste encerrados; pastas temporárias, credenciais de teste e perfil isolado de AppData apagados. Mantidos: prints numerados (`001`–`094`), este relatório, `backup-perfil` (cópia do perfil real), `vault-teste`, `perfil-isolado/data`.
- Pendente com o usuário: 6 janelas PowerShell elevadas "Procurar Pasta" e o ajudante `drv.ps1` (feche a janela de administrador).
- Revogar: token do GitHub e chave Google colados no chat.
