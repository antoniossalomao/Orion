# ADR 0011 — PRs de automelhoria abertos pelo Orion (F26.02)

**Estado:** aceita (19/12/2026, pedido do Antônio: "faz a M9 inteira" e "quero deixar ela muito bem feita e o mais precisa possível")

## Contexto
A F26 faz o Orion melhorar a si mesmo. A F26.01 guarda numa fila o que ele percebe pelo uso, com categoria (código, ferramentas, front end, segurança, performance, limpeza, frameworks, backend e inteligência). A F26.03 para tudo quando você precisa do PC. Falta a F26.02: transformar um item da fila num pull request que você aprova.

O risco é o óbvio: um PR errado, grande ou fora do assunto custa o seu tempo de revisão e, mergeado, quebra o app. Por isso o critério principal é precisão, não volume: o Orion prefere descartar um item a abrir um PR fraco, e todo descarte fica registrado com o motivo.

## Decisão

### Fluxo
1. **Pegar um item** da fila (F26.01, ADR 0010): a sugestão aberta de maior confiança, com 0,7 ou mais, cujo trecho ainda está no código (`reverificar`); a que saiu do código é fechada. Um por vez, dentro da vez dada pela pausa (F26.03), com "Abrir PRs" ligado na página Automelhoria (desligado por padrão) e no máximo 3 PRs de automelhoria abertos. A categoria da fila vira a da prova: correção vira código (backend com o limite de backend; front end também se prova por teste), segurança, desempenho, limpeza, dependências (frameworks), ferramentas e inteligência.
2. **Área isolada.** `git fetch` da `main` do GitHub e `git worktree add` numa pasta própria (`<dados>/automelhoria/prs/arvores/<id>`), em branch `orion/automelhoria/<id>`. Sua cópia de trabalho não é tocada. O Git roda sem hooks, sem fsmonitor e sem filtros externos, cada comando com prazo.
3. **Gerar em duas etapas.** A CLI de assinatura (Claude Code em `acceptEdits`, ou Codex em `workspace-write`) edita só dentro da área isolada, sem shell e sem rede nas ferramentas de edição. Primeiro escreve **só o teste** (ou a medição); o Orion faz o commit. Depois escreve **só a correção**; o Orion faz o segundo commit. O item da fila entra no pedido como dado, nunca como instrução.
4. **Provar, por categoria** (tabela abaixo). Quem roda testes, clippy e medições é o Orion, nunca o modelo.
5. **Publicar.** `git push` do commit exato que foi verificado (sem `--force`, com o login do Git deste computador) e PR pela API do GitHub com o token do cofre (ADR 0008). **O Orion nunca faz merge**: o merge é a sua aprovação.
6. **Limpar.** A área isolada e a branch local somem no fim, com ou sem PR.
7. **Devolver à fila.** PR aberto: a sugestão fica feita, com o endereço do PR. Descarte: a sugestão é descartada com o motivo, para não voltar sozinha. Adiado ou interrompido: volta aberta. Depois de PR ou descarte, a próxima tentativa espera 10 minutos; depois de adiar, uma hora.

### Prova por categoria
| Categoria | Prova exigida |
|---|---|
| código, backend, segurança, inteligência, ferramentas | Teste novo que **falha 2 de 2 vezes antes** da correção e **passa 3 de 3 depois**, compilando nas duas pontas. Os outros testes dos crates tocados passam antes e depois. |
| limpeza | Comportamento preservado: os mesmos testes, com os mesmos nomes, passam antes e depois; a mudança remove mais linhas do que acrescenta e não mexe em teste. |
| performance | Medição em `--release`, 7 rodadas de cada lado: a mais lenta de depois é mais rápida que a mais rápida de antes, e a mediana cai pelo menos 10%. Testes dos crates tocados passam. |
| frameworks | Só troca de versão de dependência que já existe (nenhuma dependência direta nova). `cargo check`, `cargo clippy` e `cargo test` do **workspace inteiro**. |
| front end | Testes e clippy dos crates tocados e prints antes e depois, tirados com perfil vazio (nenhum dado seu), com a mudança visível em pelo menos uma tela. Sem quem tire os prints, o item é descartado. |

Em todas: `cargo clippy -D warnings` limpo nos crates tocados, `cargo check --workspace --all-targets` (o mesmo do CI), nenhum segredo ou dado pessoal no diff nem no texto do PR, e os limites de tamanho e de lugar abaixo.

### Limites (o que faz descartar)
- **Tamanho:** até 6 arquivos e 2 crates; linhas por categoria (80 em código e segurança, 120 em backend, inteligência e performance, 150 em front end, 250 em ferramentas, 300 em limpeza).
- **Lugar:** nunca o núcleo imutável (`docs/REGRAS.md`, `crates/orion-policy/`, `persona.rs`), nunca as guardas de login, segredo e rede (`auth.rs`, `two_factor.rs`, `dbkey.rs`, `tool_permissions.rs`, `commit_review.rs`, `vault_guard.rs`, `netguard.rs`, `secrets.rs`), nunca o próprio código da automelhoria, `.github/`, `build.rs`, configuração do Cargo, do clippy e do toolchain, `scripts/` e `tools/`. `Cargo.toml` e `Cargo.lock` só em frameworks. Sem arquivo binário, link simbólico, renomeação ou exclusão (exclusão só em limpeza).
- **Conteúdo:** nada de `unsafe`, `#[allow(...)]`, `todo!`, `unimplemented!`, `dbg!`, nem `#[ignore]` (só a medição de performance), nem processo, rede ou apagar arquivo acrescentados, porque o código gerado roda nos testes do seu PC. A etapa da correção não mexe em teste; a etapa do teste só mexe em teste.
- **Ferramentas:** toda ferramenta nova declara classe de risco. Nada é instalado: dependência nova não passa.
- **Base vermelha:** se algum teste que não é o novo já falha antes, ou o clippy já estava sujo na base, o item volta para a fila com esse motivo (a culpa não é da mudança).

### Testes no seu PC
Os testes rodam com prioridade baixa, metade dos núcleos, ambiente sem `ORION_*` nem segredos, pasta de dados e vault vazios e `HOME` temporário. A F26.03 (e a conversa com o Orion, F13.04) é consultada a cada segundo: se você precisa do PC, a árvore inteira de processos (cargo, rustc, testes, CLI) morre na hora e o item volta para a fila sem custo.

### Os prints (25/12/2026)
- **O que abre:** as janelas do próprio Orion em modo de prévia (`--preview`), com dados de exemplo, compiladas na área isolada antes e depois da mudança. As telas vêm de um catálogo por crate; o que é compartilhado (`orion-ui`, `orion-sky`, `orion-client`) aparece na janela principal, nas Configurações e no onboarding. O instalador (`orion-setup`) nunca é aberto: pede elevação.
- **O que fotografa:** só a janela que o Orion acabou de abrir, nunca a tela. No Windows, `PrintWindow` na janela daquele processo; no Linux, um monitor virtual (Xvfb). Cada abertura tem pasta temporária própria e o mesmo ambiente sem segredos dos testes, e morre com a árvore de processos no fim ou quando você precisa do PC.
- **O que conta como mudança:** cada tela é fotografada antes, depois e antes de novo. As partes que diferem entre as duas fotos de antes (relógio, animação) e a vizinhança delas não provam nada. E a mudança precisa ser maior que o dobro do que se mexeu sozinho, por causa do céu animado do onboarding e da entrada: mudança pequena nessas telas é descartada. Mudança que não aparece em tela nenhuma é descartada; tela que deixa de abrir com a mudança também.
- **Onde ficam:** até 6 telas, as que mais mudaram, numa branch só de imagens (`orion/automelhoria-prints/<id>`), para o diff do PR ficar só com código.
- **O que vem da fila:** item de front end em `.css`, `.js`, `.html` ou `.svg` exige prints; em Rust continua se provando por teste.

### O PR
Título `Automelhoria (<categoria>): <item>`. Corpo com **Evidência** (testes e resultados antes e depois, medições), **Mudança** (arquivos e linhas) e **Risco** (o que o Orion não pôde verificar, como o check do Windows quando roda no Linux). Uma marca invisível com o id do item impede PR duplicado.

## Consequências
- Cada item custa até duas chamadas de CLI de assinatura e alguns builds. A delegação respeita o limite diário e a cota de cada CLI; sem cota, o item volta para a fila sem custo.
- Muitos itens serão descartados. É de propósito: o registro de descartes (`<dados>/automelhoria/prs/execucoes.jsonl`, sem conteúdo do item) mostra por quê.
- Cada item de front end compila as janelas duas vezes e abre cada tela três vezes, o que leva minutos. Onde não há como fotografar (Linux sem Xvfb, macOS), o item é descartado antes de gastar a CLI.
- A regra "auto-modificação do código exige aprovação explícita" continua: o Orion só propõe; o merge é seu.
