# ADR 0010 — Fila de automelhoria e pausa obrigatória (F26.01 e F26.03)

**Estado:** aceita em 19/12/2026 (pedido do Antônio: "a automelhoria muito bem feita e o mais precisa possível")

## Contexto
A M9 começa pela automelhoria: o Orion percebe o que pode melhorar nele mesmo e, depois (F26.02), abre PRs sozinho. O risco é uma fila cheia de palpites: "melhorar o desempenho do chat", "talvez exista um bug aqui". Uma sugestão vaga custa a revisão do Antônio e, com PR automático, custa uma mudança errada no código. Ele pediu que a fila cubra código, ferramentas que faltam, front end, segurança, desempenho, limpeza, dependências e backend, e que a automelhoria de inteligência (tarefa separada) use a mesma fila.

O outro risco é a automelhoria disputar a máquina: compilar o workspace ocupa todos os núcleos e vários GB de memória. A F13.04 já pausa as tarefas em segundo plano durante a conversa, mas só no fim do passo, e só olha a conversa.

## Decisão

### Fila (F26.01): só entra o que tem prova
1. **Toda sugestão nasce de uma evidência de um tipo conhecido**, nunca de texto livre nem de modelo: pânico registrado, erro repetido, diagnóstico do compilador ou do clippy, teste falhando, anotação do CI, aviso do RustSec, dependência desatualizada, métrica medida acima do limite, ferramenta que o modelo pediu e não existe, e avaliação medida (reservada à inteligência). O título e o texto saem de modelos fixos a partir da evidência.
2. **Toda sugestão aponta código que existe**: arquivo do repositório, linha, função em volta e o trecho lido do arquivo. A evidência do app em uso é lida no commit em que o Orion foi compilado (`git show <commit>:<arquivo>`); sem o commit, no `HEAD`, marcada como aproximada. Evidência que não aponta arquivo do repositório é descartada e só conta num contador por motivo.
3. **Sem duplicata**: a impressão digital é a fonte, o arquivo, a função e a mensagem normalizada (números, caminhos, endereços e identificadores longos viram marcadores). A linha fica fora, para que mover o código não duplique. Evidência repetida soma ocorrências na mesma sugestão.
4. **Confiança calculada, não declarada**: cada fonte tem uma fórmula fixa (ver `self_improve/evidence.rs`). Abaixo de 0,6 a sugestão fica "em observação", fora da lista principal. Erro de rede, cota, tempo esgotado e serviço fora do ar não são defeito do Orion e não entram.
5. **Some o que se resolveu**: a varredura que roda num commit limpo fecha como "resolvida" a sugestão do compilador, do teste ou do RustSec que não aparece mais nele.
6. **Nada sai do computador**: mensagens passam pelo detector de segredos do vault, a pasta pessoal vira `~`, e o texto tem teto de tamanho. A fila mora no banco cifrado.
7. **Categorias e áreas**: correção, segurança, desempenho, limpeza, dependências, ferramentas e inteligência; área front end (crates de janela), backend ou build (Cargo, CI). A ferramenta que falta vira sugestão para aprovar, nunca instalação.

### Varredura
Com a automelhoria ligada e o repositório do Orion configurado, a varredura roda quando o computador está livre (F26.03), num repositório sem mudanças pendentes: `cargo clippy` (JSON), `cargo test`, `cargo audit` e `cargo outdated` quando instalados, e as anotações do CI do último commit pelo GitHub já conectado. Cada comando é filho da pausa e morre com ela.

### Pausa obrigatória (F26.03)
1. Um só guardião (`Pausa`) dá a vez a um trabalho de automelhoria por vez. Começar exige o computador livre: 10 minutos sem teclado e mouse, nenhuma conversa nos últimos 2 minutos (a mesma da F13.04), CPU dos outros programas abaixo de 25%, pelo menos 20% de memória livre, na tomada, sem pânico e sem pausa manual.
2. Durante a vez, o guardião confere a cada segundo. Qualquer tecla ou mouse, conversa, pânico, pausa manual, bateria, memória abaixo de 10% ou CPU dos outros acima de 40% por 5 s **interrompe na hora**: cancela a vez e mata a árvore de processos filhos (no Windows, `taskkill /T /F`; fora dele, o grupo de processos). Não espera o fim do passo.
3. Depois de uma interrupção, 10 minutos de espera antes da próxima vez. Sem informação de teclado e mouse (sistema que não informa), o computador não conta como livre.
4. A página Automelhoria mostra o estado ("pronta", "em pausa: você está usando o teclado"), e Pausar agora e Retomar valem na hora.

### API para a F26.02 e para a inteligência
- `Fila::proxima(confianca_minima)`, `reservar`, `concluir(id, pr)`, `liberar`, `descartar`, `reverificar(id)` (o trecho ainda está no `HEAD`?) e `registrar(Evidencia)`.
- `Pausa::pedir_vez(quem)` devolve a `Vez`; `Vez::rodar(comando, prazo)` roda um filho que morre na interrupção; `Vez::interrompida()` e `Vez::esperar_interrupcao()` deixam o trabalho parar sozinho.
- A inteligência registra `Evidencia::Avaliacao` (métrica, valor, referência, amostras, local do prompt ou do código avaliado).

## Consequências
- A fila tende a ter poucas sugestões, todas checáveis. O que é bom e não tem prova fica de fora: sugestão de arquitetura sem evidência medida não entra.
- A automelhoria é opt-in (Configurações não a ligam sozinhas) e só roda com o PC livre; num PC sempre ocupado, ela não anda, de propósito.
- `cargo audit` e `cargo outdated` baixam dados públicos (base do RustSec e índice do crates.io); nada do Antônio sobe. Ficam registrados em `ARQUITETURA.md` como saídas novas.
- Esta tarefa traz testes novos (exceção à pausa da ADR 0007, como os da V1): a precisão é o critério e precisa de prova.
