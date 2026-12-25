# Guia de desenvolvimento

> Como contribuir, checklist de função nova, ferramentas, rodar no Linux e glossário. Compilar e testar: [Orion_Rust/README.md](../../Orion_Rust/README.md).

Orientações de contribuição, desenvolvimento, pesquisa e decisões do projeto.

## Contribuindo

Projeto pessoal e privado; estas regras valem para o Antônio e para qualquer agente de IA que trabalhe no repositório.

1. **Leia antes:** `AGENTS.md`, [REGRAS.md](../REGRAS.md) e [ORION.md](../ORION.md). O núcleo imutável (`orion-policy`, `REGRAS.md`, persona) não é editado por agente.
2. **Branch e PR:** uma branch por fase do board (ex.: `fase-f01-ui`), PR obrigatório para a `main`, sem merge automático. Descreva o que mudou, o que foi validado e o que não foi.
3. **Commits:** mensagem curta no imperativo, em português; explique o porquê no corpo quando não for óbvio.
4. **Código:** siga o estilo do crate. Nomes de código em inglês; comentários só onde ajudam, em português. Código já existente não é renomeado só para seguir esta regra. Sem dependências novas sem motivo; `Cargo.lock` sempre versionado.
5. **Documentação:** o repositório é a origem; ao mudar o estado do projeto, atualize `docs/ORION.md` (e a auditoria de pendências) e espelhe no vault na mesma sessão.
6. **Segredos:** nunca em arquivo, log ou commit. Use o cofre do sistema e `.env.example` só com nomes.
7. **Testes e CI:** o CI foi reativado em 26/11/2026; consulte [ADR 0007](../decisoes/0007-testes-e-ci-pausados.md).
8. **Revisão cruzada:** Claude Code Review e Codex comentam nos PRs. Achado vermelho (P0/P1) se corrige; sugestão opcional se responde em uma linha.
9. **Branch protegida na `main`:** configuração do GitHub (Settings › Branches), feita à mão pelo dono do repositório; não é versionada.

## Checklist de função nova com UI

Antes de considerar pronta qualquer função com tela ou componente (K06 do board):

- [ ] Estado vazio com ilustração ou texto e uma ação sugerida.
- [ ] Estado de erro com mensagem que diga o que fazer.
- [ ] Foco de teclado: ordem lógica, foco visível, nada preso.
- [ ] Atalho de teclado quando couber.
- [ ] Textos em português do Brasil e em inglês (Fluent).

## Ferramentas de desenvolvimento

A feature `dev` (painel do iced, viagem no tempo e hot reload) saiu com o `orion-app` em 11/12/2026. Para ver uma tela sem núcleo, cada janela em Dioxus abre sozinha com dados de exemplo:

```
cd Orion_Rust
cargo run -p orion-main -- --preview --screen=chat     # cenas no topo de orion-main/src/main.rs
cargo run -p orion-settings -- --page=modelos
cargo run -p orion-onboarding -- --preview --step=3
cargo run -p orion-setup -- --preview
```

Detalhes em [Orion_Rust/README.md](../../Orion_Rust/README.md#prévias-das-telas).

## Rodar o app no Linux, sem Windows (Xvfb + LLM de teste)

Serve para ver o app de verdade e dirigir o fluxo (onboarding, chat, aprovação, Configurações) sem uma janela de Windows; no Linux as janelas em Dioxus usam o WebKitGTK. **Não substitui o teste no Windows:** WebView2, bandeja, atalhos globais, Windows Hello e autostart só existem lá.

```
# dependências do sistema (Ubuntu): libasound2-dev libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev xvfb xdotool openbox imagemagick
python3 scripts/mock_llm.py 9099 &          # LLM falso compatível com OpenAI; MOCK_PATH=<arquivo> define o que "ESCREVER" grava
Xvfb :99 -screen 0 1440x900x24 &  DISPLAY=:99 openbox &
cd Orion_Rust && cargo build -p orion-server --features orion-server/sqlcipher
DISPLAY=:99 HOME=$(mktemp -d) ORION_GATEWAY_URL=http://127.0.0.1:9099/v1 ORION_GATEWAY_MODEL=mock ORION_DESKTOP_TOOLS=1 \
  target/debug/orion
```

- Use `xdotool` (`mousemove`, `click`, `type`) para dirigir a janela e `import -window root arquivo.png` (ImageMagick) para capturar. Sem `openbox` a janela não recebe teclado.
- O mock responde com Markdown (lista, tabela, código, citação); a frase `ESCREVER` faz o modelo pedir `escrever_arquivo` e exercita o cartão de aprovação; a palavra `CODIGO` devolve um bloco de código longo (aba Artefatos) e `FORMULA` devolve fórmulas LaTeX.
- O renderizador por software deste ambiente deixa resíduo de pixels (por exemplo uma barra depois de um parágrafo): some ao redesenhar e não acontece com a GPU.
- As telas com dados de exemplo saem das prévias em Dioxus (`cargo run -p orion-main -- --preview --screen=<cena>`); o `orion-snap` do iced saiu em 11/12/2026.


## Glossário

| Termo | Significado |
|---|---|
| **Vault** | Pasta de notas Markdown (Obsidian) que serve de memória do Orion |
| **Núcleo imutável** | `orion-policy`, `REGRAS.md` e a persona: o agente não os altera |
| **Classe de risco** | Nível que decide se uma ferramenta roda sozinha, pede aprovação ou é bloqueada |
| **Modo autônomo** | Execução sem aprovação a cada passo; pede a senha ao ligar |
| **Pânico** | Atalho que corta voz, ferramentas e tarefas em andamento (Ctrl+Alt+P) |
| **Mini barra** | Ilha de voz no topo da tela (Ctrl+Alt+Espaço) |
| **Isso?** | Captura rápida que pergunta ao Orion sobre o que está na tela |
| **Gateway** | Camada que escolhe entre provedores gratuitos de IA e controla cotas |
| **CLIs oficiais** | Claude Code e Codex usados como motor de nuvem, opt-in |
| **Worker llama** | `orion-llama.exe`, processo que carrega modelos GGUF locais |
| **Céu / constelação** | Fundo animado do instalador, do onboarding e do login (`orion-ui/assets/sky.js`) |
| **Cinturão** | Alnitak, Alnilam e Mintaka: as três estrelas do meio da constelação |
| **Setup** | `Orion Setup.exe`, o instalador |
| **Spike** | Experimento curto que mede um risco e termina em uma decisão escrita |
| **v1** | Marco M1, fases F01–F10 |
