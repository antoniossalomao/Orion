# Orion (Rust)

Workspace Cargo do Orion: núcleo, janelas em Dioxus, instalador, atualizador, voz e worker de modelos locais. Visão geral e guia de uso: [README da raiz](../README.md). Estado e decisões: [ORION.md](../docs/ORION.md). Notas de versão: [CHANGELOG](../CHANGELOG.md).

## Requisitos (Windows 10/11 x64)

| O quê | Para quê |
|---|---|
| Rust 1.97.0 (o `rust-toolchain.toml` instala sozinho via `rustup`) | tudo |
| Visual Studio Build Tools 2022 (carga "Desenvolvimento para desktop com C++") | linkagem MSVC |
| Microsoft Edge WebView2 Runtime | rodar as janelas em Dioxus (já vem no Windows 11) |
| LLVM (`LIBCLANG_PATH=C:\Program Files\LLVM\bin`) | `bindgen` (llama.cpp, Whisper) |
| NASM e Perl | OpenSSL embutido do SQLCipher |
| Vulkan SDK (com `glslc`) e Ninja, e `CMAKE_GENERATOR=Ninja` | pacote Windows (`--features orion-llama/vulkan`; o Orion só existe em GPU) |

Dica: use um alvo curto (`set CARGO_TARGET_DIR=C:\t`) para evitar caminhos longos no MSBuild.

**Linux (só desenvolvimento e prévias):** as janelas em Dioxus usam o WebKitGTK no lugar do WebView2. No Ubuntu: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libxdo-dev` e `libasound2-dev`. Bandeja, atalhos globais, Windows Hello e autostart só existem no Windows; o aceite final é sempre lá.

## Compilar e rodar

```
cd Orion_Rust
cargo app                         # orion.exe: núcleo + janela principal em Dioxus
cargo verificar                   # cargo check --locked de todo o workspace
cargo build -p orion-server -p orion-llama                  # desenvolvimento (sem Vulkan, para iterar rápido)
cargo build --release -p orion-server -p orion-setup -p orion-llama \
  --features orion-server/local-vulkan,orion-server/sqlcipher,orion-llama/vulkan   # pacote (GPU)
```

Os atalhos `cargo app` e `cargo verificar` estão em `.cargo/config.toml`. Os executáveis ficam em `target/debug` (ou no `CARGO_TARGET_DIR`). O binário do `orion-server` se chama `orion`.

### Montar o pacote no Windows

```powershell
cd Orion_Rust
New-Item -ItemType Directory -Force pacote/app | Out-Null
cargo build --release -p orion-server -p orion-setup -p orion-llama --features orion-server/local-vulkan,orion-server/sqlcipher,orion-llama/vulkan
Copy-Item target/release/orion.exe, target/release/orion-llama.exe pacote/app/
Copy-Item target/release/orion-setup.exe 'pacote/Orion Setup.exe'
# Distribua a pasta pacote inteira. `Orion Setup.exe --preview` abre a prévia sem instalar nem baixar.
```

O workflow manual `windows-app-completo.yml` faz o mesmo no GitHub Actions e publica o artefato `Orion-Windows-Completo`.

## Como as janelas falam com o núcleo

O `orion.exe` é o processo principal. Cada janela é o mesmo executável relançado como processo filho, escolhido por uma variável de ambiente, e conversa com o principal por uma linha JSON por mensagem em stdin/stdout (`orion_ui::ipc`):

| Janela | Crate | Variável do filho | Quem atende no principal |
|---|---|---|---|
| Principal | `orion-main` | `ORION_JANELA_UI` | `orion-server/src/janela.rs` e `janela_*.rs` |
| Primeiro uso | `orion-onboarding` | `ORION_PRIMEIRO_USO_UI` | `orion_onboarding::host` e `orion-server/src/onboarding*.rs` |
| Ilha de desktop | `orion-island` | `ORION_ILHA_UI` | `orion-server/src/ilha.rs` |

As Configurações (`orion-settings`) abrem como modal dentro da janela principal (`orion_settings::ui::SettingsPane`); os pedidos `cfg_values`, `cfg_set` e `cfg_action` são atendidos em `orion-server/src/janela_cfg.rs`. O binário `orion-settings` sozinho serve para prévia.

O principal chama as rotas do núcleo no mesmo processo (`orion_client::net::Api::local`), sem porta. Bandeja, atalhos globais, palavra de ativação e a reabertura pela ilha ficam em `orion-server/src/segundo_plano.rs`. Para pôr uma operação nova numa tela: o pedido sai do filho por `link.call("op", arg)` e o principal o atende no `janela*.rs` correspondente. Sem processo principal (prévia), `Link::preview()` responde com dados de exemplo.

## Os crates

| Crate | Papel |
|---|---|
| `orion-server` | Binário `orion`: abre o app, CLI, montagem dos serviços e o lado principal das janelas; API HTTP só com `--features http` |
| `orion-core` | Agente, ferramentas, auth, jobs, projetos, canais, visão, Face ID, extensões e rotinas |
| `orion-policy` | Classes de risco, aprovações fora de banda, caminhos, shell e audit (núcleo imutável) |
| `orion-store` | Memória em SQLite (FTS5 e vetores), SQLCipher por feature |
| `orion-ai` | Provedores, gateway com fallback, roteamento, cotas e barreira de rede |
| `orion-mcp` | Cliente e servidor MCP (stdio e Streamable HTTP) |
| `orion-vault` | Vault do Obsidian: parser, busca, conflitos e sincronização Git |
| `orion-voice` | Áudio local: cpal, energia, palmas, openWakeWord e whisper.cpp |
| `orion-local` | Catálogo de modelos verificados, downloads e protocolo do worker |
| `orion-llama` | Worker `orion-llama.exe` do llama.cpp (Vulkan), isolado do GGML do Whisper |
| `orion-platform` | Bandeja, atalhos e janelas nativas do Windows |
| `orion-client` | `Api` (local ou HTTP), i18n Fluent pt-BR/en, atalhos, preferências e seletores nativos |
| `orion-ui` | Base visual e protocolo JSON (`ipc`) compartilhados pelas janelas em Dioxus |
| `orion-main` | Janela principal em Dioxus: entrada, chat, páginas, paleta, Maestro |
| `orion-inicio` | Telas Início (orbe) e Memória (grafo), usadas pela janela principal |
| `orion-settings` | Configurações em Dioxus |
| `orion-onboarding` | Primeiro uso em Dioxus |
| `orion-island` | Ilha de desktop, HUD da câmera e pílula da voz ao vivo |
| `orion-setup` | Instalador `Orion Setup.exe` em Dioxus |
| `orion-updater` | Atualizador: confere minisign e SHA-256 antes de trocar arquivos |
| `orion-sky` | Céu e constelação procedurais |
| `orion-testkit` | Servidor HTTP falso e relógio ajustável para testes (só dev-dependency) |

## Prévias das telas

Cada janela abre sozinha com dados de exemplo, sem núcleo, para ver e capturar:

```
cargo run -p orion-main -- --preview --screen=chat     # login, home, chat, memoria, aprovacoes, projetos, rotinas,
                                                       # maestro, nuvem, conhecimento, arquivadas, paleta, captura,
                                                       # mini, ctx, editor, conflito, menu-modelo… (--en: inglês)
cargo run -p orion-settings -- --page=modelos          # geral, conta, privacidade, modelos, uso, memoria,
                                                       # conectores, voz, sistema
cargo run -p orion-onboarding -- --preview --step=3    # etapas 0 a 6
cargo run -p orion-inicio -- --tela=memoria
cargo run -p orion-setup -- --preview
```

A lista completa de cenas está no comentário do topo de cada `main.rs`.

## Testar

```
cargo test --locked --workspace
cargo test --locked -p orion-main          # um crate só
cargo test --locked -p orion-server janela # entrada, conversas e configurações contra o núcleo
```

Os testes rodam à mão. No PR, o `pr-check.yml` só roda `cargo check` no Windows (decisão de 11/12/2026). Para dirigir o app de verdade no Linux, com LLM de teste e Xvfb, veja [Rodar o app no Linux](../docs/guias/desenvolvimento.md#rodar-o-app-no-linux-sem-windows-xvfb--llm-de-teste).

## Contribuir

As regras completas estão em [AGENTS.md](../AGENTS.md) e no [guia de desenvolvimento](../docs/guias/desenvolvimento.md). O essencial:

- Uma branch por tarefa e PR para a `main`; descreva o que mudou, o que foi validado e o que não foi.
- Commits em português, no imperativo. Nomes de código em inglês; comentários, documentação e textos da interface em pt-BR (e en via Fluent).
- Nada de segredo em arquivo, log, teste ou commit. O `orion.db` e o `.env` nunca entram.
- Nada de API paga; opt-in não liga sozinho; conteúdo externo é dado, nunca instrução ([REGRAS.md](../docs/REGRAS.md)).
- `orion-policy`, `REGRAS.md` e a persona são o núcleo imutável: mudança neles passa pelo Antônio.
- Ao concluir uma mudança relevante, marque-a no roadmap (`docs/roadmap/`) e no resumo do `docs/ORION.md` e, se ela entra numa versão, no [CHANGELOG](../CHANGELOG.md), em `[Não lançado]`.

## Publicar uma versão

1. Suba a versão em `Cargo.toml` (`[workspace.package] version`) e passe as entradas de `[Não lançado]` do CHANGELOG para a versão nova.
2. Crie a tag igual à versão: `git tag v0.1.0 && git push origin v0.1.0` (ou rode o workflow "Release Windows").
3. O `release.yml` confere a tag contra o `Cargo.toml`, compila no Windows e publica o instalador, o app e o feed `latest.json` assinado por minisign. Segredos e chave em [release/LEIAME.md](crates/orion-setup/release/LEIAME.md).

## Dependências

`cargo deny check` confere licenças, avisos e origens (`deny.toml`). O Dependabot abre um PR semanal de atualização.
