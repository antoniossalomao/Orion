<p align="center">
  <img src="assets/readme/banner.svg" width="100%" alt="Orion: assistente pessoal nativo para Windows">
</p>

<p align="center">
  <a href="https://github.com/antoniossalomao/Orion/actions/workflows/pr-check.yml"><img src="https://img.shields.io/github/actions/workflow/status/antoniossalomao/Orion/pr-check.yml?branch=main&style=flat-square&label=build&labelColor=0d1117" alt="Build"></a>
  <img src="https://img.shields.io/badge/vers%C3%A3o-0.1.0-3FB6D0?style=flat-square&labelColor=0d1117" alt="Versão 0.1.0">
  <img src="https://img.shields.io/badge/Rust-1.97-3FB6D0?style=flat-square&logo=rust&logoColor=white&labelColor=0d1117" alt="Rust 1.97">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-3FB6D0?style=flat-square&logo=windows&logoColor=white&labelColor=0d1117" alt="Windows 10 e 11">
  <img src="https://img.shields.io/badge/interface-Dioxus-3FB6D0?style=flat-square&labelColor=0d1117" alt="Interface em Dioxus">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licen%C3%A7a-propriet%C3%A1ria-555?style=flat-square&labelColor=0d1117" alt="Licença proprietária"></a>
</p>

<p align="center">
  <b>Um assistente que lembra do que importa, age no seu computador e responde de qualquer lugar.</b><br>
  Um só executável em Rust, modelos gratuitos e locais, e nada arriscado roda sem a sua aprovação.
</p>

<p align="center">
  <a href="#recursos">Recursos</a> ·
  <a href="#telas">Telas</a> ·
  <a href="#instalação">Instalação</a> ·
  <a href="#arquitetura">Arquitetura</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="docs/README.md">Documentação</a>
</p>

<p align="center">
  <img src="assets/screenshots/inicio.png" width="100%" alt="Tela inicial do Orion">
  <br>
  <sub><a href="video/orion-lancamento-1080p.mp4">Assistir ao vídeo de lançamento (1080p)</a></sub>
</p>

---

## Sobre

O Orion é um assistente pessoal de desktop para Windows. Técnico, direto e não-servil: não é um chatbot, é uma extensão do dia a dia de quem o usa. Conversa com ferramentas de verdade (arquivos, terminal, Git, web, documentos), guarda a memória num vault de notas Markdown e trabalha da bandeja, por atalho, por voz ou pelo Telegram.

Três ideias guiam o projeto:

- **Custo zero de API.** Só cotas gratuitas, modelos locais na GPU e as CLIs das assinaturas que você já tem (Claude Code e Codex).
- **Você no controle.** O que executa ou apaga pede aprovação por botão. Voz, palmas e gestos nunca aprovam nada. O atalho de pânico corta nuvem, rede, execução, tela e microfone: só o modelo local responde.
- **Local primeiro.** Voz, rosto, objetos, memória da tela e finanças ficam no computador. Cada chamada para fora fica registrada, sem o conteúdo.

> *"Não é uma IA. É uma extensão do sistema nervoso."*

## Recursos

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>💬 Conversa com ferramentas</h3>
      Chat em streaming com Markdown e anexos, cartões de aprovação no próprio chat, comandos de barra e um painel lateral com contexto, árvore de arquivos, diff por blocos, terminal ao vivo, GitHub e artefatos.
    </td>
    <td width="50%" valign="top">
      <h3>🧠 Memória no vault</h3>
      Fatos com fonte e data, busca por palavra e por vetor, notas indexadas e um grafo da memória desenhado na placa de vídeo, com filtros e linha do tempo.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>🛡️ Aprovação por classe de risco</h3>
      Leitura roda direto, escrita fica registrada, execução e exclusão pedem o seu clique. Segredos são barrados antes de gravar, e a revisão local avisa antes de um commit com chave ou <code>.env</code>.
    </td>
    <td valign="top">
      <h3>⚡ Maestro</h3>
      Um canvas infinito com chats, notas e páginas ligados por setas. Peça uma missão e o Maestro divide o trabalho em subtarefas para as CLIs, que você aprova antes de rodar.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>🎙️ Voz e visão locais</h3>
      A palavra "Orion" e duas palmas abrem o assistente, o ditado usa o Whisper local, e o Face ID, os objetos e os gestos rodam na GPU. A memória da tela usa o OCR do próprio Windows.
    </td>
    <td valign="top">
      <h3>🔁 Rotinas e segundo plano</h3>
      Rotinas por frase, tecla, horário em linguagem natural ou mudança numa pasta. A fila de tarefas sobrevive a quedas e cede a vez enquanto você conversa.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>📊 Cotas sob controle</h3>
      O gateway troca de provedor quando um falha, e a tela Uso mostra o consumo real do Claude e do Codex, avisa em 80% e 90% e prevê quando a cota acaba.
    </td>
    <td valign="top">
      <h3>📱 Sempre à mão</h3>
      Bandeja, ilha de desktop no topo da tela, mini-janela, captura rápida, atalhos globais. O canal no Telegram está desligado por enquanto (M3 adiada).
    </td>
  </tr>
</table>

## Telas

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/chat.png" alt="Conversa com cartão de aprovação"></td>
    <td width="50%"><img src="assets/screenshots/memoria.png" alt="Grafo da memória"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>Conversa</b>: ferramentas em chips e aprovação no próprio chat</sub></td>
    <td align="center"><sub><b>Memória</b>: o vault como grafo, com filtros e linha do tempo</sub></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/maestro.png" alt="Canvas do Maestro"></td>
    <td><img src="assets/screenshots/github.png" alt="Painel do GitHub no chat"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>Maestro</b>: missões divididas em subtarefas para as CLIs</sub></td>
    <td align="center"><sub><b>GitHub no chat</b>: PRs, CI e comentários por linha</sub></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/diff.png" alt="Diff por blocos com aceite parcial"></td>
    <td><img src="assets/screenshots/configuracoes.png" alt="Configurações"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>Diff por blocos</b>: aceite só os trechos que quiser</sub></td>
    <td align="center"><sub><b>Configurações</b>: nove páginas em três grupos</sub></td>
  </tr>
</table>

## Instalação

**Requisitos:** Windows 10 ou 11 (x64), o [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (já vem no Windows 11) e, para modelos locais e visão, uma GPU com driver Vulkan.

1. **Baixe o pacote.** Quando houver release, o `Orion Setup.exe` da página de [Releases](https://github.com/antoniossalomao/Orion/releases). Até lá, o artefato `Orion-Windows-Completo` do workflow manual `windows-app-completo.yml`. Extraia a pasta inteira.
2. **Rode o `Orion Setup.exe`.** Cinco etapas: boas-vindas, pastas, modelos locais (nada vem marcado), últimos ajustes e instalação. Cada arquivo baixado é conferido por tamanho e SHA-256, e o feed do release por assinatura minisign.
3. **Abra o Orion pelo Menu Iniciar.** O primeiro uso pede conta, senha, vault (opcional), chaves das APIs que você já usa e as ferramentas que quer ligar.

Fechar a janela não encerra o Orion: ele continua na bandeja. Guia completo em [docs/guias/instalacao.md](docs/guias/instalacao.md).

### Atalhos principais

| Atalho | Ação |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Espaço</kbd> | Mini-janela e ilha de desktop |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>O</kbd> | Captura rápida (tarefa, lembrete, gasto ou nota) |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>I</kbd> | "Isso?": pergunta sobre o que está na tela |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd> | Pânico: corta nuvem, rede, execução, tela e microfone |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Paleta de comandos |

Todas as telas e atalhos em [docs/guias/uso.md](docs/guias/uso.md).

## Arquitetura

```mermaid
flowchart LR
    subgraph exe["orion.exe"]
        core["Núcleo<br/>agente · política · memória<br/>modelos · MCP · voz · visão"]
        host["Host das janelas<br/>bandeja · atalhos"]
    end
    main["Janela principal"] <-- "JSON em stdin/stdout" --> host
    island["Ilha de desktop"] <-- "JSON" --> host
    host --> core
    core -- "sem rede" --> llama["orion-llama.exe<br/>GGUF na GPU"]
    core -- "cotas gratuitas e CLIs" --> cloud(("Provedores"))
```

Um processo principal em Rust carrega o núcleo e abre cada janela como processo filho em Dioxus (WebView2). Elas conversam por linhas JSON em stdin/stdout: o app não abre nenhuma porta. Os modelos locais rodam num worker separado, sem rede e com teto de 30% da RAM.

| Camada | Tecnologia |
|---|---|
| Linguagem | Rust 1.97, workspace com 23 crates |
| Interface | Dioxus sobre WebView2; grafo e efeitos em WebGPU |
| Dados | SQLite com FTS5 e vetores, cifrado por SQLCipher; vault de notas Markdown com Git |
| Modelos | Gateway com 19 provedores gratuitos, CLIs do Claude e do Codex, llama.cpp com Vulkan |
| Voz e visão | cpal, whisper.cpp, AEC3, openWakeWord, ONNX Runtime com DirectML, OCR do Windows |
| Segurança | Argon2id, cofre do Windows, minisign e SHA-256 no atualizador |

Detalhes em [docs/ARQUITETURA.md](docs/ARQUITETURA.md).

## Roadmap

| Marco | Tema | Estado |
|---|---|---|
| **M0 e M1** | V1: janela, segurança, chat, memória, instalador | ✅ no código · aceite no Windows e release pendentes |
| **M2** | Terminal, diff, GitHub, rotinas, cotas | ✅ no código · aceite no Windows pendente |
| **M3** | Telegram e controle remoto | ⏸️ adiado · Telegram desligado |
| **M4** | Voz completa | 🟡 parcial |
| **M5** | Grafo da memória na GPU e efeitos | ✅ no código, via WebGPU |
| **M6** | Câmera e visão espacial | 🟡 parcial |
| **M7** | Extensões, WASM e MCP | 🟡 parcial |
| **M8** | Tela, web, casa, finanças, estudo | 🟡 parcial |
| **M9** | Automelhoria e versão 2.0 | ⚪ pendente |

Estado item por item em [docs/ORION.md](docs/ORION.md). Notas de versão no [CHANGELOG](CHANGELOG.md).

## Desenvolvimento

```bash
cd Orion_Rust
cargo app                         # orion.exe: núcleo + janela principal
cargo verificar                   # cargo check --locked de todo o workspace
cargo test --locked --workspace   # testes (rodam à mão)
```

Requisitos de compilação, prévias das telas sem Windows e como montar o pacote em [Orion_Rust/README.md](Orion_Rust/README.md). O CI roda `cargo check` no Windows a cada PR; o release sai de uma tag `v*` igual à versão do `Cargo.toml`.

```
Orion_Rust/   workspace Rust: núcleo, janelas, instalador, atualizador, voz e worker de modelos
docs/         estado, regras, arquitetura, roadmap, decisões e guias
assets/       marca, ícones e prints
scripts/      ferramentas de desenvolvimento em Python (fora do produto)
tools/qa/     roteiros de teste de usuário no Windows
video/        vídeo de lançamento e o projeto que o gera
```

## Documentação

| | |
|---|---|
| [Índice da documentação](docs/README.md) | Tudo o que há em `docs/` |
| [Estado e roadmap](docs/ORION.md) | Onde o projeto está e o que vem a seguir |
| [Regras](docs/REGRAS.md) | Os princípios que o código impõe e o teste que prova cada um |
| [Arquitetura](docs/ARQUITETURA.md) | Processos, crates, dados e o que sai do computador |
| [Configuração](docs/guias/configuracao.md) | Variáveis de ambiente, voz, modelo local, orçamento e 2FA |
| [Linha de comando](docs/guias/linha-de-comando.md) | `orion doctor`, `orion backup`, `orion update` e os outros |

## Contribuindo

É um projeto pessoal, público como portfólio. Bugs e ideias entram pelos modelos de issue do repositório. Quem trabalha no código, pessoa ou agente de IA, começa pelo [AGENTS.md](AGENTS.md) e pelo [guia de desenvolvimento](docs/guias/desenvolvimento.md). Vulnerabilidades seguem o [SECURITY.md](SECURITY.md), nunca por issue pública.

## Licença

Proprietário, todos os direitos reservados. Veja [LICENSE](LICENSE). O código está público para leitura, não como software livre.

---

<p align="center">
  <a href="https://github.com/antoniossalomao/obelyx">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/obelyx/obelyx-horizontal-escuro.svg">
      <img src="assets/obelyx/obelyx-horizontal.svg" height="36" alt="Obelyx">
    </picture>
  </a>
  <br>
  <sub>O Orion é um produto da <a href="https://github.com/antoniossalomao/obelyx">Obelyx</a>: software, automação e sites sob medida. O app mostra essa atribuição em Configurações › Sistema › Sobre.</sub>
</p>
