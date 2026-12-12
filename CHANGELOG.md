# Changelog

Mudanças do Orion por versão. Datas no formato AAAA-MM-DD. A versão vem de `Orion_Rust/Cargo.toml` e a tag do release (`v*`) precisa ser igual a ela. O estado detalhado de cada etapa e as decisões ficam em [docs/ORION.md](docs/ORION.md).

## [Não lançado]

### Adicionado

- **Manter o modelo local carregado:** em Configurações › Modelos › Modelo local, "Manter carregado" deixa o modelo na memória por 5, 15 ou 30 minutos depois da resposta, e a próxima começa mais rápido. O padrão continua descarregando ao fim de cada resposta; o teto de 30% da RAM vale sempre. Sem aceite no Windows. (#92, #190)

## [0.1.0] — 2026-12-12 · V1

Primeira versão usável no Windows: um executável em Rust (`orion.exe`) com o núcleo e as janelas em Dioxus, sem porta de API e sem Python no produto.

> **Antes de publicar:** falta o aceite na janela real do Windows (WebView2, DPI de 125 a 200%, câmera, microfone e Face ID) e o primeiro release assinado (`release.yml` com a tag `v0.1.0`). Os itens abaixo compilam e têm testes no Linux; os que dependem do Windows estão marcados em [ORION.md](docs/ORION.md).

### Destaques

- **Janela principal em Dioxus** (`orion-main`, WebView2), no mesmo visual do instalador e do primeiro uso. A interface em iced foi apagada (cerca de 23 mil linhas). Sem o WebView2 Runtime, o Orion avisa e encerra. (#158, #159, #161, #163–#170, #172, #177)
- **Configurações ligadas ao núcleo:** nove páginas com dados reais (RAM, atalhos, uso das APIs, servidores MCP, skills, backup, voz) e opções que têm efeito na hora. (#157, #162, #178–#180)
- **Ilha de desktop com Face ID:** a leitura do rosto aparece na Dynamic Island no topo da tela, e a ilha some com o Orion em foco. (#133, #149, #166, #170, #176)
- **Instalador e primeiro uso em Dioxus**, com a constelação nítida e downloads verificados por SHA-256. (#151, #153, #183)

### Adicionado

**Conversa**
- Chat em streaming com ferramentas em linhas planas, cartões de aprovação (Aprovar e Negar) e aviso antes de enviar dado privado.
- Anexos (até 8 por mensagem) e colar imagem com Ctrl+V.
- Seletor de modelo e de esforço com Claude, Codex, Gemini e Antigravity pelas CLIs oficiais, além das APIs gratuitas. (#106, #146)
- Menu da conversa (fixar, renomear, arquivar, apagar com segundo clique) e painel de contexto com as abas Contexto, Arquivos, Diff, Terminal e Artefatos. (#165)
- Editor de notas do vault com prévia, diff e tela de conflito entre a sua versão e a do Orion. (#165)

**Páginas**
- Início com o orbe e Memória com o grafo do vault. (#159, #161)
- Aprovações com histórico e desfazer, Projetos com criação a partir de pasta ou repositório, e Rotinas com rodar, ligar e criar. (#163)
- Maestro: canvas infinito com espaços, chats, notas, páginas e molduras, setas que passam a saída de um chat como dado e missões divididas em subtarefas. (#105, #106, #107, #167)
- Segundo plano (missões do Maestro e tarefas na nuvem), Conhecimento (fatos com fonte; editar ou esquecer muda a nota no vault) e Arquivadas. (#167, #169)

**Camadas e atalhos**
- Paleta (Ctrl K) com conversas, notas do vault, páginas e comandos; captura rápida (Ctrl+Alt+O) de tarefa, lembrete, gasto ou nota; mini-janela (Ctrl+Alt+Espaço). (#164)
- Bandeja e atalhos globais na janela Dioxus: fechar esconde na bandeja e `--background` começa escondido. (#172)
- Comando "Ocultar a ilha" / "Mostrar a ilha" na paleta. (#176)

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

**Marca e distribuição**
- Ícone novo (três estrelas) e marca Obelyx em Configurações › Sistema › Sobre. (#139, #150)
- `release.yml` publica instalador e app no GitHub Releases com feed assinado por minisign. (#88)
- `pr-check.yml`: `cargo check` no Windows em cada PR que mexe em `Orion_Rust/`. (#177)

### Mudado

- O Orion existe só em GPU (Vulkan); a variante CPU saiu. (#143)
- Provedores de API ajustados às chaves em uso. (#154)
- Visual mais suave na entrada, na ilha, na barra lateral, nos diálogos e no chat. (#155, #156)
- Barra lateral e Configurações enxutas; ferramentas no chat simplificadas. (#140, #148)
- SQLite atualizado para 3.54. (#177)
- O build do Windows usa cache do SDK Vulkan e sccache, e publica só o artefato `Orion-Windows-Completo`. (#175, #182)

### Corrigido

- Os botões "Escolher" do primeiro uso abrem o seletor de pasta na frente da janela. (#183)
- Instalador sobrescreve as preferências de atualização em vez de mantê-las velhas. (#142)
- Fixture do teste MCP restaurada e `serde_json` atualizado no CI do Windows. (#160, #171)

### Removido

- Interface em iced (`orion-app`) e a dependência `iced` do `orion-server`. Só as janelas de desinstalação e de novidades do instalador ainda usam iced. (#177, #181)
- Página "Em migração" da janela principal. (#181)
- Das Configurações: "Fundo Mica", "Legenda" da câmera e "Importar" do backup, que não tinham efeito. (#179)
- Workflow de testes `rust-windows.yml`; os testes rodam à mão (`cargo test --workspace`). (#173)

### Conhecido

- Sem aceite na janela real do Windows: WebView2, DPI, foco da ilha, câmera e microfone foram testados só no Linux (Xvfb e WebKitGTK).
- Release assinado ainda não publicado; até lá, o pacote sai do workflow manual `windows-app-completo.yml`.
- O candidato sintético da palavra de ativação por openWakeWord ainda tem falsos disparos; o motor padrão é o Whisper.

## Antes da 0.1.0

O Orion começou em Python (outubro de 2026) e foi reescrito em Rust a partir do PR #30 (outubro a novembro de 2026): núcleo, memória em SQLite, política de ferramentas, MCP, voz, visão, instalador e atualizador. O histórico completo está nos PRs #1 a #137 e no registro de decisões de [ORION.md](docs/ORION.md#decisões).

[Não lançado]: https://github.com/antoniossalomao/Orion/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/antoniossalomao/Orion/releases/tag/v0.1.0
