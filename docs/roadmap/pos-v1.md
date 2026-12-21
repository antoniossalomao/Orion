# Orion — Melhorias e Roadmap Pós-v1 (v1.1 a v2.0+)

> **Documento Canônico de Melhorias Pós-v1.** Reúne, consolida e detalha o planejamento arquitetural, as especificações técnicas, os checklists e os passos detalhados de implementação para todas as funcionalidades pós-lançamento da v1 do Orion (Marcos M2 a M9 / Fases F11 a F27).
>
> **Origens consolidadas:** `ORION_PLANO_IMPLEMENTACAO.md` (F11–F27), `ORION_PLANEJAMENTO_ARQUITETURA.md` (seções de efeitos visuais, grafo 3D e integrações avançadas) e `ORION_REFERENCIAS_PESQUISA.md` (catálogo de referências técnicas, crates e modelos do Hugging Face).
> **Documentos estruturais complementares:** [ORION.md](../ORION.md) (estado canônico), [ARQUITETURA.md](../ARQUITETURA.md) (arquitetura e contratos), [REGRAS.md](../REGRAS.md) (políticas imutáveis de segurança), [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md) (histórico de referência) e [ORION_MELHORIAS_PRE_V1.md](../roadmap/v1.md) (fundações e lançamento v1).
>
> **Convenção de Status:**
> - `[x]` **Concluído / Prototipado com Sucesso:** funcionalidade ou backend adiantado implementado no código.
> - `[~]` **Parcial / Backend Entregue:** componentes estruturais ou de banco presentes, mas dependentes da interface nativa, de hardware especializado ou de serviços externos reais.
> - `[ ]` **Pendente no Roadmap:** especificado, com arquitetura mapeada, aguardando início após a conclusão e estabilização da v1.

> **Situação em 20/12/2026.** M2 está inteiro no código (F11, F12 e F13; a F12.05 entrou em 20/12/2026 e a extensão do VS Code saiu do plano por decisão do Antônio), assim como M5 (F16 e F17), a memória da tela (F20.02 a F20.04) e as utilidades de documentos (F25.02, F25.03, F25.06), pelos PRs #253 a #269. A F20 fechou no código em 21/12/2026 (F20.01, Click to Do e atas de reunião). Em 19/12/2026 a F25 ficou inteira no código (F25.04, F25.05 e as ferramentas F25.08 a F25.10, PRs #317, #318 e #321 a #323). Quase tudo isso espera o aceite no Windows, e por isso a maioria dos itens está em `[~]`. Duas escolhas mudaram o plano do M5: o grafo usa o WebGPU da WebView2, não o crate `wgpu`, porque a janela é Dioxus; e a física usa uma grade com hash, não Barnes-Hut, porque a repulsão do grafo tem corte curto. Resumo por marco em [ORION.md](../ORION.md#marcos).

---

## 1. Visão Geral dos Marcos Pós-v1 (M2 a M9)

A evolução pós-v1 transforma o Orion de um assistente de desktop focado em produtividade local para um centro de operações pessoal e proativo, unindo computador, ambiente físico, canais remotos e automelhoria contínua.

```
M1 (v1 Base) ──► M2 (Trabalho & Código: F11-F13)
             ──► M3 (Canais Remotos: F14 Telegram & WoL)
             ──► M4 (Voz Nativa & Áudio: F15)
             ──► M5 (Visualização Espacial: F16 Grafo 3D & F17 Efeitos wgpu)
             ──► M6 (Percepção Física: F18 Câmera & Visão Contínua)
             ──► M7 (Ecossistema: F19 MCP Avançado, WASM & Extensões)
             ──► M8 (Integrações de Vida: F20-F25 Memória de Tela, Web, Casa, Finanças, Estudo)
             ──► M9 (Fechamento: F26 Automelhoria & F27 Release 2.0 / Portabilidade macOS)
```

| Marco | Fases | Foco Principal | Saída Esperada |
|---|---|---|---|
| **M2** | F11 a F13 | Trabalho, Ferramentas de Código e Controle | Terminal ConPTY nativo, visualizador de diff em bloco, agendador em linguagem natural e orçamento integrado de CLIs oficiais. *No código desde 16 e 17/12/2026 (F12.05 em 20/12/2026); falta o aceite no Windows.* |
| **M3** | F14 | Canal Remoto Telegram e Acesso Externo | Controle remoto seguro do PC pelo Telegram, aprovações fora de banda no celular e acionamento por Wake-on-LAN. |
| **M4** | F15 | Voz Completa e Sentidos Acústicos | Detecção contínua da palavra de ativação "Orion", Silero VAD, cancelamento de eco acústico (AEC3), barge-in suave e podcast matinal. |
| **M5** | F16 e F17 | Grafo 3D da Memória e Shaders | Visualização tridimensional da memória via `wgpu` e compute shaders (Barnes-Hut), efeitos de bloom e blur de vidro em WGSL. *Feito em 17/12/2026 com WebGPU da WebView2 e física por grade com hash; falta o aceite no Windows.* |
| **M6** | F18 | Câmera, Presença e Visão Espacial | Detecção em tempo real via YOLO ONNX local, biometria facial clássica Haar/LBPH, rastreamento "Onde deixei meus objetos?". |
| **M7** | F19 | Extensões, WASM e Plataforma MCP | Sandboxing de plugins via Wasmtime Component Model, suporte completo ao protocolo MCP, interface gráfica para MCP Apps e conector Claude Code. |
| **M8** | F20 a F25 | Sentidos de Sistema, Web, Casa e Vida | Memória visual de tela com OCR Windows Media, pesquisa web autônoma profunda, integração residencial Alexa/Home Assistant, finanças OFX/CSV e motor de estudo FSRS. |
| **M9** | F26 e F27 | Automelhoria, Auditoria e Multiplataforma | Fila de automelhoria autônoma do Orion, auditoria final de segurança estrita e portabilidade para macOS. |

---

## 2. Checklist Detalhado das Fases Pós-v1 (F11 a F27)

### F11: Ferramentas Avançadas de Código e Terminal (Marco M2)
- [~] **F11.01** Ferramentas de shell, Git e processos já portadas em `orion-core/src/tools/`.
- [~] **F11.02** Terminal ao vivo no painel do chat (aba Terminal › Abrir PowerShell ao vivo): PowerShell num pseudo-console ConPTY (`orion-term`, `portable-pty`), tela ANSI com cores, cursor, rolagem e tamanho que acompanha o painel (`vt100`, `orion-main/src/term.rs`), teclas e colar (Ctrl+V) indo direto ao shell. Abrir pede confirmação na janela (dispensada sob a autorização persistente); recusado com pasta bloqueada; pânico e Ferramentas do computador desligadas fecham na hora; fechar a janela fecha o shell. Regra nova no REGRAS.md em PR separado. Testes de pty no Linux; **falta o aceite no Windows** (`dir`, `cargo --version`, `npm init` respondendo no meio, cores, redimensionar).
- [~] **F11.03** Visualizador de diferenças de código (*diff viewer*) com navegação por blocos modificados e botões de aceite parcial. Feito na aba Diff do painel do chat (`orion-core/src/blocos.rs`, rota `POST /approvals/:id/decide-blocks`, `orion-main/src/extras.rs`); compila e passa no Linux, falta o aceite no WebView2 do Windows.
- [~] **F11.04** Painel de navegação na árvore de arquivos do projeto com filtro dinâmico de `.gitignore`. **16/12/2026:** a aba Arquivos do painel do chat pede `arvore {conv,open,q,ignored}` e o núcleo (`orion-server/src/file_tree.rs`, crate `ignore`) relê a cada pedido o `.gitignore` do projeto, os de subpastas, o `.git/info/exclude`, a exclusão global do Git e os `.ignore`; sem `.gitignore` nem repositório, esconde só pastas geradas (`target`, `node_modules`, `.venv`, `__pycache__`, `dist`). `.git` e links simbólicos nunca aparecem e nenhum arquivo é aberto (só nomes). Pastas começam fechadas e cada uma abre sem limite de profundidade (teto de 2000 itens); o filtro busca pelo caminho em todo o projeto (até 300 resultados, com as pastas até eles); "Ignorados" mostra, esmaecido, o que o `.gitignore` esconde; ↻ lê a pasta de novo. Testes no Linux; falta o aceite na janela do Windows.
- [~] **F11.05** Integração bidirecional com GitHub: listagem de pull requests, visualização de status de CI e comentários em linhas de código. *16/12/2026:* aba GitHub no painel do chat (`orion-core/src/github.rs`, `orion-server/src/rotas/github.rs`, `orion-main/src/github.rs`): PRs abertos do `origin` do projeto com CI, checks, diff numerado e conversas por linha; comentário novo por clique na linha e resposta, só com token (D06). Testes contra servidor local; falta o aceite no Windows com o GitHub real. Não é ferramenta do modelo; dar ao agente a leitura de PRs exige registrar a classe no REGRAS.md em PR separado.
- [~] **F11.06** Revisão cruzada assistida: o Orion gera relatórios de segurança e boas práticas antes de cada commit. Feito em 16/12/2026: `orion-core/src/commit_review.rs` revisa localmente, sem rede e sem modelo, o diff que o commit leva (preparado; rastreado com `-a` ou caminhos; com arquivos novos quando o mesmo comando roda `git add`). Achados em três níveis: crítico (segredo, `.env`, chave, `orion.db`), alto (SQL interpolado, TLS desligado, shell com texto, `eval`, HTML sem escapar, `unsafe` sem `SAFETY`, `todo!`, conflito, arquivo grande) e aviso (`unwrap`, `panic!`, `dbg!`, `#[allow]`, `console.log`, TODO, `http://`). O relatório nunca repete o segredo nem mostra linha de arquivo sensível. `executar_comando` com `git commit` revisa antes: o resultado vai no cartão de aprovação (chat e página Aprovações) e, com autorização persistente, achado crítico força o cartão. `consultar_git_projeto` ganhou a operação `revisao` (mesma classe de leitura, mesma raiz segura). Falta: aceite no Windows; commit feito fora do Orion (VS Code, terminal) não passa pela revisão, um hook `pre-commit` fica para depois; revisão por modelo (enviar o diff a um provedor) não entrou.

---

### F12: Rotinas em Segundo Plano, Automações e Nuvem (Marco M2)
- [~] **F12.01** Motores de agendamento e automação já portados em `orion-core/src/jobs.rs` e `rotinas.rs`.
- [~] **F12.02** Integração com CLIs em nuvem (Claude Code, OpenAI Codex) via subprocessos em `orion-core/src/nuvem.rs`.
- [x] **F12.03** Parser de agendamento em linguagem natural ("toda terça às 14h", "em 45 minutos"). *17/12/2026:* `agenda_frase::interpretar` passou a entender dias da semana: "toda terça às 14h", "terças e quintas às 18h30", "de segunda a sexta às 8h", "dias úteis às 7h30", "todo fim de semana às 10h" (repetem) e "sexta às 18h", "quarta que vem às 15h", "terça da semana que vem às 10h" (uma vez). Os dias moram no próprio horário do agendamento diário (`14:00 ter,qui`, `orion_store::ops::dividir_horario`), sem mudar o tipo nem a tabela; `next_run` pula os outros dias e a prévia das 3 próximas mostra as datas. Mês ("todo dia 5", "todo mês") e "semana que vem" sem dia continuam erro claro. Falta o aceite no Windows pelo chat.
- [x] **F12.04** Fila resiliente de tarefas em segundo plano (`/tarefas-bg`) com retentativas exponenciais e persistência contra quedas de energia. *17/12/2026:* esquema v26 (`background_tasks.attempts`, `retry_at`) e `PRAGMA synchronous=FULL` fixado no banco. Tarefa que falha por provedor ou rede volta à fila com espera de 1, 4 e 16 min (`MAX_TENTATIVAS` = 4 execuções); estouro de passos ou de tempo não repete. Tarefa que estava rodando quando o Orion fechou ou caiu recomeça do início ao abrir (antes ficava `interrompida`); é seguro porque ela só lê (REGRAS.md: tarefa em segundo plano só lê e propõe). Sem tentativa sobrando, fica `interrompida`. O aviso final diz quantas tentativas foram. Verificado no Linux com gateway fora do ar e banco reaberto; falta o aceite no Windows (desligar o PC no meio de uma tarefa).
- [~] **F12.05** Rotina de organização inteligente da pasta Downloads: categorização por tipo e regras declarativas em `regras_downloads.yaml`. *20/12/2026:* as regras declarativas já existiam (organizador da E9.4, `orion-core/src/downloads.rs`, a cada 60 s depois de `orion downloads conceder`). Entrou a categorização por tipo: `tipo: imagens` numa regra casa com todas as extensões do tipo (somadas às de `extensoes`), e `por_tipo: ~/Downloads` manda o que nenhuma regra pegou para a subpasta do tipo (Documentos, Planilhas, Apresentações, Imagens, Vídeos, Áudio, Compactados, Instaladores, Imagens de disco, Código, Texto, Fontes). A regra sua vem antes; sem tipo conhecido, o arquivo fica. Executável e script (`.exe`, `.msi`, `.ps1`, `.bat`…) não têm tipo, porque a política de escrita os recusa. Nada é apagado nem sobrescrito, o movimento vai ao histórico de desfazer e o relatório diz o motivo (`regra 1`, `tipo imagens`). Arquivo só com `por_tipo` vale. A validação da janela e a do arquivo passaram a ser a mesma (`Regras::validar`). Testes em `orion-core/tests/organizador.rs`; **falta o aceite no Windows**.
- [~] **F12.06** Monitor de eventos do sistema: observador de pastas locais com gatilhos automáticos para rotinas concedidas. *17/12/2026:* gatilho `{tipo: pasta, valor: "~/Downloads"}` nas rotinas (`orion-core/src/rotinas.rs`, `VigiaPastas`; laço em `orion-server/src/estado.rs::vigia_de_pastas`). A cada 15 s lê só nome, tamanho e data dos arquivos soltos da pasta (sem subpasta, sem link, sem abrir arquivo; ignora ocultos, `~$` e downloads em andamento). A primeira leitura só tira a foto; depois, quando a pasta muda e fica 10 s parada, roda a rotina concedida com origem `pasta`, no máximo uma vez por minuto (o que mudar no meio entra no disparo seguinte). Nada da pasta vira argumento: os passos são os do arquivo. Executor confere concessão, pânico e não perturbe (que segura este gatilho, como horário e palmas). Pasta bloqueada nas Configurações, sumida, link ou com mais de 5000 arquivos não é vigiada e avisa uma vez. O aviso diz só contagens ("2 novos, 1 removido"). Conferido no Linux com teste descartável (pausa da ADR 0007); **falta o aceite no Windows**. Não feito: subpastas e eventos do sistema além de pastas.
- [~] **F12.07** Briefing matinal proativo às 07:00 com resumo de compromissos da agenda, pendências e previsão climática local. *17/12/2026:* o briefing (agenda Google, atrasados, lembretes, agendamentos e tarefas) já existia; ligar o interruptor agora sugere 07:00 (antes 07:30). Entrou a previsão do tempo, opt-in: `ORION_BRIEFING_WEATHER` (Configurações › Conectores e extensões › Tempo no briefing) consulta o Open-Meteo para `ORION_WEATHER_CITY` (padrão Marília) e escreve "Agora 24 °C, parcialmente nublado · Máxima 31 °C, mínima 18 °C · Chance de chuva: 40%" a partir dos números e do código do tempo, sem modelo. Vale no briefing dos trabalhos, no `/briefing` do Telegram e no passo `briefing` das rotinas; pânico deixa de fora. Sem resposta em 10 s, a seção some e o resto sai. **Falta o aceite no Windows** (rede real; o ambiente da nuvem não alcança o Open-Meteo).

---

### F13: Orçamento e Telemetria de Uso das Assinaturas Oficiais (Marco M2)
- [x] **F13.01** Tabela SQLite e lógica de cálculo de orçamentos em `orion-ai/src/budget.rs`.
- [~] **F13.02** Leitura e reconciliação oficial do consumo de tokens através das CLIs instaladas (`claude /usage`, `codex /status`). *17/12/2026:* `orion-ai/src/cli_usage.rs`. Claude: a delegação roda `claude -p` com `--output-format stream-json --verbose` e guarda os `rate_limit_event` (fração da janela de 5 h ou da semana e quando renova); a resposta sai do evento `result`. Codex: lê o fim do `rollout-*.jsonl` mais recente em `~/.codex/sessions` (o mesmo retrato do `/status`), a cada minuto no máximo e depois de cada delegação; `ORION_CLI_USAGE_LOGS=0` desliga. Só números são guardados (`budget:oficial`); `auth.json` nunca é aberto. Sem leitura, a tela volta à estimativa em chamadas. Falta o aceite no Windows com as duas assinaturas reais.
- [~] **F13.03** Notificação preventiva ao atingir 80% e 90% da cota semanal estipulada para qualquer provedor. *17/12/2026:* `Budget::alerts`, chamado pelos avisos de cota a cada 5 min (`Custos::alertas`, tipo `cota`): um aviso por nível por janela, com a leitura oficial ou, sem ela, a estimativa local. Só avisa; o uso oficial não bloqueia nada.
- [x] **F13.04** Preempção inteligente de tarefas pesadas: tarefas de segundo plano cedem recursos automaticamente caso o usuário inicie uma conversa interativa. Feito em 17/12/2026 (`orion-core/src/preempcao.rs`): todo turno interativo (chat, voz, palavra de ativação, Telegram, canvas) passa por `Agent::run_interativo` e mantém a conversa "em andamento" até 2 min depois do último turno. Nesse período a fila de tarefas em segundo plano não começa nada novo, as que rodam ficam `pausada` no fim do passo atual (nunca no meio da resposta do modelo nem de uma ferramenta) e voltam a `rodando` sozinhas; o tempo parado não conta no teto de minutos. A pesquisa noturna espera antes de cada assunto e de cada passo (o "rodar agora" não espera) e o resumo das conversas pelo modelo local pula a rodada. Compilado no Linux; **sem testes novos** (pausa de 21/10/2026); falta o aceite no Windows.
- [~] **F13.05** Projeção preditiva de esgotamento de cotas com recomendação de troca dinâmica de modelo. *17/12/2026:* ritmo médio desde o começo da janela (`cli_usage::forecast`, a partir de 1 h de janela): "acaba qui 19/12 14:00" ou "dura até renovar" na tela Uso e no aviso; com 90% ou fim antes de renovar, o aviso sugere a outra assinatura com mais folga (ou o modelo local). Só sugere: a troca continua sendo de quem escolhe a CLI.

---

### F14: Telegram e Controle Remoto Seguro (Marco M3)
- [~] **F14.01** Cliente Telegram baseado em HTTP assíncrono em `orion-core/src/channels/telegram.rs` com lista de IDs restrita (default-deny).
- [~] **F14.02** Envio e recebimento de mensagens de texto, comandos, fotos da câmera e áudio de resposta via voz edge-tts.
- [~] **F14.03** Cartões de aprovação fora de banda com botões *Aprovar* e *Negar* no Telegram.
- [ ] **F14.04** PIN numérico de segurança obrigatório para comandos críticos emitidos pelo Telegram.
- [ ] **F14.05** Protocolo de Wake-on-LAN (WoL) para ligar o computador remotamente através de sinal de rede enviado via rede local / Tailscale.
- [ ] **F14.06** Fila de mensagens bidirecional com tratamento para momentos em que o PC anfitrião estiver em modo de suspensão.

---

### F15: Voz Nativa, Wake Word e Processamento de Áudio (Marco M4)
- [~] **F15.01** Captura e reprodução de áudio de baixa latência em `orion-voice` utilizando `cpal` e reamostragem em tempo real para mono 16 kHz.
- [~] **F15.02** Detector heurístico de duas palmas (`ClapDetector`) com janela configurada entre 150 ms e 700 ms.
- [~] **F15.03** Cancelamento de eco acústico (AEC3) e barge-in ativado por voz: interrupção suave do TTS ao detectar fala do usuário.
- [~] **F15.04** Transcrição local offline com `whisper-rs` (whisper.cpp) com suporte a CPU e GPU Vulkan.
- [ ] **F15.05** Integração de VAD neural via `silero-vad` (ONNX) para segmentação perfeita de voz sem cortes em ambientes ruidosos.
- [ ] **F15.06** Treinamento e homologação do modelo acústico definitivo para a palavra de ativação "Orion", alcançando recall > 95% e falsos positivos < 0,5/hora.
- [ ] **F15.07** Mini barra de voz flutuante (*HUD*) com animação de onda sonora espectral reativa ao microfone.
- [ ] **F15.08** Overlay transparente de legendas em tempo real sobre a tela para traduções ao vivo ou reuniões.
- [ ] **F15.09** Geração do briefing diário em formato de podcast em áudio (síntese TTS encadeada com vinheta instrumental).

---

### F16: Grafo 3D da Memória em wgpu (Marco M5)
- [~] **F16.01** Grafo 2D orgânico multiescala em canvas implementado e estabilizado em `orion-app/src/graph.rs`. *Desde 03/11/2026 o grafo é 3D em CPU (canvas): profundidade por nó, câmera orbital (arrastar), pan (botão direito ou Shift), zoom na roda, perspectiva, estrelas com brilho e névoas por tipo; forma de esfera com contorno e círculos-guia visíveis, simulação de forças 3D ao vivo (repulsão, puxão e distância dos links, força central, fronteira esférica; painel "Forças" com sliders e arrastar nota puxa as vizinhas), núcleo luminoso e órbita lenta (velocidade cai com a distância) que respeita "reduzir movimento". O wgpu (F16.02) segue pendente. Visto só em captura headless Linux; falta ver na janela do Windows e medir o desempenho.*
- [~] **F16.02** Pipeline de renderização 3D nativa sobre `wgpu` com suporte a câmera orbital, rotação, zoom suave e iluminação espacial. *Desde 17/12/2026 o grafo da Memória usa a placa de vídeo pelo WebGPU da WebView2 (mesma API e mesma WGSL do wgpu; a janela é Dioxus, então o crate `wgpu` pediria uma janela nativa por cima da WebView): `orion-inicio/assets/memoria_gpu.js` projeta nós e arestas com a câmera orbital no vertex shader e desenha as estrelas (brilho, disco, miolo, cruz e anel) no fragment shader, com MSAA 4x; a "iluminação" é a mesma profundidade do canvas (brilho e tom caem com a distância), sem luz nova. O canvas 2D fica por cima só com os rótulos. Reserva: sem WebGPU, com adaptador por software, com erro de validação, posição inválida ou dispositivo perdido, o grafo volta sozinho ao canvas 2D (`memoria.js`); Ajustes do grafo tem "Usar a placa de vídeo" para desligar. Visto só em Chrome sem tela com SwiftShader (Linux); falta ver na WebView2 do Windows.*
- [~] **F16.03** Simulação de física de nós em GPU via Compute Shader implementando o algoritmo de árvore Barnes-Hut. *As forças rodam em compute shaders (grade com hash e contagem, soma de prefixo, repulsão nas 27 células vizinhas, molas pela lista de vizinhos, esfera e amortecimento), com as mesmas contas do processador. Desvio: não é Barnes-Hut. A repulsão do Orion tem corte de uma célula (110 unidades) e não tem campo distante, que é o que o Barnes-Hut aproxima; a grade é exata para esse corte e O(n). As posições voltam ao processador (leitura assíncrona) para rótulos, clique e enquadramento. Barnes-Hut só faz sentido se um dia entrar repulsão de longo alcance.*
- [~] **F16.04** Capacidade de renderização com desempenho estável a 60 fps em grafos massivos contendo de 1.000 a 10.000 nós e arestas. *Medido só o lado do processador: com 10.000 notas e ~20.000 ligações o quadro custa ~6 ms de JavaScript (~9 ms com zoom alto e muitos rótulos) num contêiner Linux, contra ~29 ms no canvas 2D. O fps real depende da placa e não foi medido. Para medir no Windows: `cargo run -p orion-inicio -- --tela=memoria --nos=10000` (grafo sintético; `--grafo=cpu` compara com o processador) e abrir Ajustes do grafo, que mostra onde desenha, quadros/s e ms por quadro. No processador, o aquecimento inicial passou a ter teto de 2 s (com 10 mil notas travava ~45 s).*
- [~] **F16.05** Visualização em linha do tempo tridimensional (*Timeline 3D*) mostrando a evolução temporal das memórias e conexões do vault. *Desde 17/12/2026, no grafo atual (`orion-inicio/assets/memoria.js`, canvas): barras com as notas de cada dia acima da régua de data, play que faz o vault crescer dia a dia (régua inteira em ~12 s), anel fino nas notas que nasceram no dia da alça e "+N neste dia"; sem nenhuma data, a régua some. A versão em wgpu fica com a F16.02. Visto só no Linux (JS simulado em Node); falta ver na janela do Windows.*
- [~] **F16.06** Filtros dinâmicos por tipos de nós (Projetos, Fatos, Pessoas, Conceitos, Decisões) com isolamento instantâneo de agrupamentos (*clusters*). *Desde 17/12/2026, sobre os 7 tipos que o grafo já usa (Projeto a Relatório; o grafo do núcleo mapeia fatos, tópicos e conversas neles): cada chip mostra quantas notas o tipo tem até a data da régua, tipo sem nota no vault some dos chips e da legenda, e um clique na legenda isola o tipo e enquadra ("Só Pesquisas" volta aos filtros de antes). Tipos próprios de Pessoas e Decisões não existem nos dados; ficam para quando o núcleo os mandar. Falta ver na janela do Windows.*

---

### F17: Efeitos Visuais Avançados e Shaders (Marco M5)
- [~] **F17.01** Céu estrelado procedural com dispersão luminosa calculado em CPU em `orion-sky`.
- [~] **F17.02** Shaders em WGSL dedicados para pós-processamento gráfico: efeito bloom de alta qualidade nos nós e estrelas. *(17/12/2026: nós do grafo da Memória, WebGPU na WebView2, padrão Sutil; estrelas do céu ficam como estão; sem aceite no Windows)*
- [~] **F17.03** Efeito de desfoque de vidro (*acrylic / frosted glass*) em tempo real sob painéis flutuantes e menus. *(17/12/2026: `backdrop-filter` em todos os menus e painéis flutuantes; sem aceite no Windows)*
- [~] **F17.04** Escalonador dinâmico de qualidade visual: redução automática de efeitos para economizar bateria ao desconectar da tomada. *(17/12/2026: modo Automático; sem aceite num notebook)*

---

### F18: Percepção Visual, Câmera e Visão Espacial (Marco M6)
- [~] **F18.01** Captura de vídeo nativa via `nokhwa` através da Media Foundation do Windows em `orion-core/src/tools/camera.rs`.
- [~] **F18.02** Reconhecimento facial clássico local utilizando cascatas de Haar para detecção e histogramas LBPH para identificação do dono.
- [~] **F18.03** Runtime de inferência YOLO ONNX conectado de ponta a ponta para identificação contínua de objetos e pessoas em quadros de vídeo. *Desde 18/12/2026: o mesmo `Detector` (`orion-core/src/visao_local.rs`; ONNX Runtime com DirectML e Tract/CPU de reserva, sem troca de runtime) roda nos dois caminhos: a vigia (a cada 60 s, abre a câmera para um quadro e fecha) e o vídeo do módulo de câmera (~3 detecções/s na CPU), que agora também grava avistamentos. Com o módulo aberto, a vigia usa o quadro dele em vez de abrir o dispositivo de novo (`camera::shared_frame`, o mesmo quadro compartilhado que a presença na mesa da F18.05 usa). O Tract passou a ler o metadado `names` do ONNX, então um modelo próprio com outras classes funciona nos dois runtimes; YOLOX é reconhecido pelo nome do arquivo e YOLOv8/YOLO11 pela saída. Pessoas são detectadas e desenhadas no vídeo, mas nunca gravadas. A chave geral da F18.06 ainda não existe: `visao_local::capture_allowed()` é o ponto de checagem. Custo medido no Linux (Xeon 2,1 GHz, 4 núcleos, Tract/CPU, YOLOX 640): ~470 ms por quadro e ~0,4 s de carga; na vigia isso dá menos de 1% de CPU em média (um quadro por minuto), e no módulo de câmera aberto a detecção ocupa perto de um núcleo, como já ocupava antes. Para medir no Windows com o ONNX Runtime: teste ignorado `visao_local::tests::medir_custo_da_deteccao`. Testado só no Linux, sem câmera; falta o aceite e a medida no Windows.*
- [~] **F18.04** Recurso "Onde eu deixei?": registro histórico de avistamentos de chaves, celular, fones e carteira com timestamp e último local visto. *Desde 18/12/2026: `object_sightings` guarda rótulo, hora, confiança e a zona do quadro numa grade 3×3 (colunas `x`, `y`, que já existiam), vista como na prévia espelhada. A ferramenta `onde_vi` responde "A última vez que a câmera viu carteira foi há 22 minutos (às 15:40), à direita, embaixo no quadro da câmera." e aceita "minhas chaves", "fones", "celular". Limite: o modelo padrão (COCO) só reconhece o celular; chaves, carteira e fones precisam de um modelo ONNX com essas classes no metadado `names`, apontado por `ORION_OBJECT_MODEL`, e sem ele a ferramenta diz que o modelo não reconhece o objeto em vez de "não vi". Gravar a zona muda o princípio da câmera no REGRAS.md (texto proposto no PR). Falta o aceite no Windows com a carteira na frente da câmera.*
- [~] **F18.05** Detecção de presença física: o Orion cumprimenta ao sentar à mesa e pausa notificações/esconde a tela ao se ausentar. *18/12/2026:* `orion-core/src/desk_presence.rs`, opt-in `ORION_PRESENCE_CAMERA` (Configurações › Voz e câmera › Presença na mesa; liga junto a presença e a câmera). Teclado e mouse continuam sendo o sinal principal, lidos agora por chamada direta ao Windows (`tela_windows::ocioso_segundos`, sem PowerShell). A câmera só lê um quadro quando falta esse sinal: parado há metade do limite (padrão 90 s, `ORION_PRESENCE_CAMERA_AWAY_S`), um quadro a cada ~22 s, e duas leituras sem rosto contam como saída; fora, um quadro a cada 10 s (30 s depois de meia hora). Cada leitura abre e fecha a câmera e roda luz + Haar numa cópia de 160 px, só na memória; quadro escuro não decide. Se o módulo de câmera já está aberto, a presença usa o quadro dele (`camera::shared_frame`, que a detecção de objetos também pode usar) em vez de abrir o dispositivo. Chegada pede rosto em dois quadros e, com rosto cadastrado, o do dono. Laço próprio de 5 s nos jobs; pânico, tela bloqueada e câmera desligada não leem. Ao sair: janela principal escondida, memória da tela pausada, notificação e som do sistema segurados (caixa de atividade e Telegram seguem); ao voltar: janela de volta e saudação "Olá de novo, Nome. N avisos esperaram por você." (notificação do sistema com a janela na bandeja). Bloqueio de tela segue o opt-in antigo. A chave geral de privacidade da câmera (F18.06) é o `gate` montado em `estado.rs::vigia_from_settings`, e `capture_gray` e `shared_frame` também a respeitam. Testes no Linux; **falta o aceite no Windows** (webcam real, luz da câmera, CPU, janela escondendo e voltando).
- [~] **F18.06** Painel de controle de privacidade com lâmpada virtual indicadora do status da webcam e chave física lógica de corte. *Desde 18/12/2026: chave geral em Configurações › Voz e câmera › Câmera liberada, com a linha "Câmera agora" (desligada, ligada ou cortada). Ponto único de consulta para as outras partes da M6: `orion_core::camera_privacy::camera_allowed()`; além disso, toda abertura da webcam em `orion-core/src/camera.rs` (foto, vídeo ao vivo e o ffmpeg de reserva) pede `camera_privacy::begin_use` antes de ligar o sensor, então nada liga com a chave cortada. Cortar vale na hora: o vídeo aberto para no próximo quadro, a foto em andamento é descartada, o módulo de câmera fecha e o Face ID cai para a senha. A escolha fica em `camera-privacidade.json` e vale desde a abertura (antes do login); arquivo ilegível conta como cortada. A luz é uma pílula discreta no canto superior direito da janela principal, acesa só com a webcam ligada, com o botão Cortar. Rota `/camera/privacidade` (GET e POST, com login); o modelo não tem ferramenta para mexer na chave. Visto só na prévia do Linux; **falta o aceite no Windows** (luz acendendo no Face ID e no módulo de câmera, Cortar fechando a câmera física). A luz ainda não aparece na ilha do desktop nem na bandeja.*

---

### F19: Plataforma de Extensões, WASM e MCP Avançado (Marco M7)
- [x] **F19.01** Servidor e cliente MCP proprietários via JSON-RPC em `orion-mcp`.
- [x] **F19.02** Banco de dados com credenciais de leitura com hash, validade, permissões e limitação de taxa (F19.13, F19.14).
- [x] **F19.03** Sandboxing de plugins utilizando Wasmtime e WebAssembly Component Model (WIT) para execução de código com isolamento rígido de memória. *(20/12/2026: crate novo `orion-wasm` com Wasmtime 51 e o contrato `wit/orion-plugin.wit` (exporta `describe` e `run`; importa só `get-config`, `log-masked` e `read-file`, os nomes em inglês de `informar_metadados`, `executar`, `ler_configuracao_especifica` e `log_mascarado`). Sem WASI: componente que importe qualquer outra coisa (`wasi:sockets`, `wasi:filesystem`, ...) é recusado antes de rodar com `wasm_import_denied`. Teto de 64 MB de memória por instância, combustível por chamada contra laço infinito e Store nova a cada chamada. Disco só pelo `read-file`, dentro das pastas concedidas (caminho resolvido, `..` e symlink não saem); configuração só nas chaves concedidas; log passa por `mask_tokens` e `mask_pii`. 15 testes com plugins escritos em WAT, entre eles o do critério de aceite (socket e disco recusados com o motor seguindo de pé). Falta ligar ao manifesto de plugin e ao diálogo de permissões (hoje as concessões chegam pela API do crate), expor como ferramenta do agente e o teste no Windows real.)*
- [~] **F19.04** Interface gráfica para *MCP Apps*: renderização segura de interfaces web interativas enviadas por servidores MCP. *20/12/2026: extensão `io.modelcontextprotocol/ui` (especificação 2026-01-26) nos dois caminhos de MCP (`mcp.json` e conexões revisadas). O cliente anuncia o suporte no `initialize` e lê `_meta.ui.resourceUri` e `visibility` de cada ferramenta (`orion-mcp/src/apps.rs`); ferramenta só do app fica fora do modelo, mas na política. Quando o agente chama uma ferramenta com interface, o Orion lê o recurso `ui://` do mesmo servidor, aceita só `text/html;profile=mcp-app` até 1 MiB e guarda a instância na memória (`orion-core/src/mcp_apps.rs`, as últimas 32); o modelo recebe só o id. O chat mostra a interface numa moldura `iframe sandbox="allow-scripts"` (origem opaca) com a política de conteúdo na frente de todo o HTML: sem rede, sem recurso de fora, sem moldura interna, formulário nem base; domínios pedidos em `_meta.ui.csp` aparecem e ficam negados. A ponte (`orion-main/src/mcp_app.rs`) só repassa: cada pedido vai a `POST /mcp/apps/:id/rpc` (`orion-server/src/rotas/mcp_apps.rs`), que valida pelo `orion_mcp::apps::interpretar`. `tools/call` só roda ferramenta do mesmo servidor, visível ao app, de classe leitura e liberada pela política (pânico corta); o resto volta como erro e o pedido vai pelo chat. `ui/message` vira rascunho no campo de mensagem (nunca enviado sozinho); `ui/open-link` mostra o endereço `https` inteiro com o botão Abrir; `ui/update-model-context` é recusado. A descrição com a URI da interface entra na impressão contra troca silenciosa (rug pull). Testes: `orion-mcp/tests/apps.rs`, `mcp_apps` e `tests/mcp.rs` (servidor de teste com interface) no `orion-core`, `mcp_app` no `orion-main`. Prévia: `cargo run -p orion-main -- --screen=chat` mostra um painel de exemplo. Falta: aceite no WebView2 do Windows com um servidor real; ferramenta de escrita pela interface com cartão de aprovação; tela cheia e janela separada; guardar a interface no histórico (hoje some ao fechar o Orion).*
- [~] **F19.05** Tela "Conectores e Extensões" com catálogo curado de servidores MCP (GitHub, Slack, PostgreSQL, Notion, Linear). *20/12/2026: a página de Configurações virou "Conectores e extensões" e abre com o Catálogo de conectores (`orion-core/src/extensions/conectores.rs`, rotas `GET /mcp/catalogo` e `POST /mcp/catalogo/:id`). Cada conector traz o endereço oficial, o que pede e a classe de risco das ferramentas documentadas pelo fornecedor (leitura roda direto; o resto confirma no chat, como toda conexão revisada; ferramenta fora da lista fica de fora). GitHub (`api.githubcopilot.com/mcp/`, token de acesso pessoal) e Linear (`mcp.linear.app/mcp`, chave de API) entram pelo servidor oficial com o token no cofre do SO (`secret_ref`). PostgreSQL entra pelo Postgres MCP Pro instalado por você (`postgres-mcp --access-mode=restricted`, só leitura no servidor; `execute_sql` confirma mesmo assim); o catálogo só aceita esse programa, por caminho completo, e o endereço do banco vai do cofre para `DATABASE_URI` ao subir (campo novo `secret_env` das conexões stdio). Adicionar grava o segredo, cria a conexão, sobe e atualiza as ferramentas; a tela e a resposta nunca trazem o segredo de volta. Falta: Slack e Notion aparecem com o motivo e sem botão, porque só entram por login OAuth e a janela ainda não faz OAuth de servidor MCP (o fluxo de contas só funciona no modo HTTP; o Slack ainda exige um app Slack registrado por você); remover e trocar a chave pela tela; aceite no Windows com contas reais.*
- [~] **F19.06** Registro oficial do Orion como servidor de contexto para ferramentas externas (Claude Code, Zed, Cursor). *20/12/2026:* `orion mcp-servidor conectar <claude-code|cursor|zed>` cria a credencial de leitura da ferramenta (`export_clients`: hash, validade de até 30 dias, permissões `search` e `facts` por padrão, `--permissoes` para `sources` e `artifacts`, `--projeto` para a memória de um projeto, 60 chamadas por minuto, política e audit a cada chamada) e revoga a anterior da mesma ferramenta; o token vai para o cofre do sistema e a configuração leva só `ORION_MCP_CLIENTE` (sem cofre, o token vai no ambiente, com aviso). Imprime o `claude mcp add --scope user` do Claude Code e o trecho do Cursor (`~/.cursor/mcp.json`) e do Zed (`settings.json`, `context_servers`); `--escrever` grava a entrada `orion` nesses arquivos sem tocar no resto, com cópia `.orion-bak`, e recusa arquivo com comentário. `desconectar` revoga e tira a entrada; `clientes` lista. Como o banco do release é cifrado, `orion mcp-servidor` não abre o banco: repassa o MCP ao app aberto por uma ponte local (`orion-core/src/mcp_ponte.rs`; *named pipe* só local no Windows, socket `0600` do mesmo usuário nos outros), sem a senha do banco; com o app fechado, responde que o Orion está fechado e religa sozinho quando ele abre (banco sem cifra lê direto). Pânico corta a leitura de fora. Testes em `orion-core/tests/mcp_contexto.rs` (Linux). Falta: aceite no Windows com o Claude Code, o Cursor e o Zed de verdade (pipe, cofre e os arquivos de configuração) e a tela no app (fica com a F19.05). Não publicado em registro público de servidores MCP (o Orion é local e pessoal).
- [x] **F19.07** Extensão de navegador para captura com um clique de páginas e seleção de texto diretamente para o vault. *20/12/2026:* extensão Manifest V3 para Chrome e Edge em `extensao-navegador/` (ícone, menu do botão direito e Alt+Shift+O; a seleção, se houver, senão o texto da página, até 60 mil caracteres). Fala só com a ponte local do Orion (`orion-server/src/ponte_navegador.rs`): desligada por padrão (`ORION_BROWSER_BRIDGE`, Configurações › Memória e fontes), escuta só em `127.0.0.1:47823` (`ORION_BROWSER_BRIDGE_PORT`), confere `Host` e `Origin` (página web nunca entra) e exige o código gerado em Configurações (token de dispositivo do escopo `navegador`, fora do backup; parear de novo revoga). A captura vira nota na pasta de captura do vault (`orion_core::captura_navegador`, `Capturer::save_markdown` com o `vault_guard`), sem passar pelo modelo; pânico recusa, teto de 30 por minuto, auditoria sem o conteúdo. Instalação sem loja (modo de desenvolvedor) no [guia de uso](../guias/uso.md#extensão-do-navegador). Falta o aceite no Windows com o Chrome e o Edge reais e o princípio novo em REGRAS.md (PR separado).

---

### F20: Memória de Tela, OCR e Inteligência de Trabalho (Marco M8)
- [x] **F20.01** Captura pontual de tela via `xcap` ou APIs nativas do Windows em `orion-core/src/tools/vision.rs`. *(21/12/2026: no Windows a foto é chamada direta ao sistema (GDI, `tela_windows.rs`), da tela inteira ou do monitor do mouse, sem PowerShell; o PowerShell fica só de reserva. Falta o teste no Windows real.)*
- [x] **F20.02** Pipeline de captura contínua e silenciosa da tela (1 quadro a cada 5 segundos) com descarte automático de telas bloqueadas ou janelas privadas. *(17/12/2026: 5 s por padrão e mínimo 5 s, num laço próprio do `jobs.rs`; sem tecla nem mouse desde o quadro anterior, o quadro é pulado; no Windows, tela bloqueada, título, programa e captura são chamadas diretas (`tela_windows.rs`), sem PowerShell, e a imagem fica só na memória; pixels iguais não passam pelo OCR; tela bloqueada, janela sem título, lista de exclusão e janelas privadas (InPrivate, anônima, navegação privativa) ficam fora; texto 95% igual ao anterior é descartado. Falta o teste no Windows real, inclusive o uso de CPU.)*
- [x] **F20.03** Motor de OCR nativo do Windows (`Windows.Media.Ocr`) processando localmente sem enviar imagens para fora. *(17/12/2026: `orion-core/src/tela_windows.rs`, idiomas do perfil do Windows, tela grande lida em blocos do tamanho máximo do motor; sem pacote de idioma cai no tesseract. Falta o teste no Windows real.)*
- [x] **F20.04** Banco de dados criptografado de memória de tela permitindo busca por texto visto no monitor ("qual era aquele gráfico que vi na segunda-feira?"). *(17/12/2026: `screen_log` com FTS5 fica no `orion.db`, cifrado pelo SQLCipher no build de release; o chat busca por `buscar_tela`. Falta o teste no Windows real.)*
- [x] **F20.05** Recurso "Click to Do": clicar sobre qualquer texto ou imagem na tela para acionar ações inteligentes contextuais. *(21/12/2026: dentro do "Isso?" (Ctrl+Alt+I, ou Ctrl+K › Click to Do): a foto do monitor do mouse em tela cheia, com cada linha lida pelo OCR do Windows clicável. Texto: copiar, pesquisar na web, abrir link, escrever e-mail, e resumir, explicar, traduzir ou perguntar ao Orion (o texto vai ao chat como conteúdo externo). Área arrastada: copiar o texto, salvar o recorte em Imagens/Orion/Recortes ou perguntar sobre a imagem (sai só com a pergunta e o aceite). `click_to_do.rs`, `janela_isso.rs`. Falta o teste no Windows real.)*
- [x] **F20.06** Detecção automática de reuniões ativas (Google Meet, Teams, Zoom) com sugestão de gravação e geração de ata. *(21/12/2026: detecção opt-in (Configurações › Voz e câmera › Perceber reuniões, ou `ORION_MEETINGS`), a cada 10 s, só por título e executável das janelas e microfone em uso. O cartão pergunta; gravar é sempre clique seu, com a pílula vermelha e o tempo, microfone e som do computador num WAV em Documentos/Orion/Reuniões, e para sozinho quando a reunião acaba. Ata por clique: no computador (Whisper e modelo locais) ou com a nuvem, nota Markdown com a transcrição. Também pela paleta (Gravar reunião). `reunioes.rs`, `orion-voice/src/gravador.rs`. Falta o teste no Windows real, inclusive o som do computador.)*

---

### F21: Web Avançada e Pesquisa Autônoma Profunda (Marco M8)
- [x] **F21.01** Leitura de páginas em Rust via Readability (`dom_smoothie` + `htmd`) e navegador headless CDP (`chromiumoxide`).
- [ ] **F21.02** Modo de Pesquisa Profunda (*Deep Research*): o Orion navega por múltiplos links de forma autônoma, sintetiza fontes e elabora dossiês temáticos em Markdown.
- [ ] **F21.03** Visualização em tempo real do navegador guiado com painel de progresso da navegação e tomada de notas.
- [ ] **F21.04** Monitores periódicos de páginas web para detecção de alterações (preços, editais, atualizações de documentação).

---

### F22: Ecossistema Multi-Dispositivo, Rede e Automação Residencial (Marco M8)
- [ ] **F22.01** Sincronização segura entre múltiplos computadores do usuário através de rede de malha privada (Tailscale) com criptografia ponta a ponta.
- [ ] **F22.02** Integração com Home Assistant para controle de iluminação, tomadas e sensores do escritório.
- [ ] **F22.03** Habilidade de interação por voz com Amazon Alexa (via skill privada vinculada ao gateway do Orion).
- [ ] **F22.04** Integração com Apple Shortcuts e atalhos rápidos de celular.
- [ ] **F22.05** Integração com Microsoft Phone Link para notificações e respostas a SMS pelo desktop.

---

### F23: Gestão de Vida Pessoal, Google e Finanças Locais (Marco M8)
- [~] **F23.01** Modelos de dados e rotas backend de finanças em `orion-core/src/vida.rs` (tabelas `transactions`, `bills`, `price_watch`).
- [ ] **F23.02** Importação e conciliação automática de extratos bancários em formato OFX e CSV com categorização local via modelo embarcado.
- [ ] **F23.03** Sincronização oficial com Google Calendar via OAuth2 para gestão da agenda diária.
- [ ] **F23.04** Monitor de preços inteligente: rastreamento de produtos com avisos em caso de queda de preço histórica.
- [ ] **F23.05** Diário reflexivo noturno e cápsula do tempo guardados no vault com análise semântica de humor.

---

### F24: Estudo, Conhecimento e Motor de Repetição Espaçada (Marco M8)
- [ ] **F24.01** Implementação do algoritmo FSRS (Free Spaced Repetition Scheduler) para memorização otimizada.
- [ ] **F24.02** Modo Tutor Socrático no chat: o Orion realiza perguntas para fixação de conteúdos a partir das notas do usuário.
- [ ] **F24.03** Geração automática de cartões de estudo (*flashcards*) a partir de arquivos PDF ou notas de pesquisa.
- [ ] **F24.04** Mapeamento automático de lacunas de conhecimento e sugestão de novos tópicos de estudo.

---

### F25: Utilidades do Sistema, Mídia e Manipulação de Documentos (Marco M8)
- [~] **F25.01** Extração de texto de documentos PDF já integrada na v1.
- [x] **F25.02** Ferramenta nativa de compressão e otimização de arquivos PDF sem uso de utilitários externos. Feito em 17/12/2026 (F25.06): `orion-core/src/pdf_compacto.rs` (lopdf) regrava imagens grandes como JPEG 70, reduz as que passam de 2000 px, comprime fluxos soltos, tira objetos sem uso e grava com fluxos de objetos; só grava se ficar menor, nunca sobrescreve e recusa PDF com senha. Falta o aceite no Windows com PDFs reais.
- [x] **F25.03** Conversor de formatos de imagem e documentos (`.docx` para `.pdf`, `.png` para `.webp`). Feito em 17/12/2026 (F25.06): imagem é nativa; documento usa o LibreOffice quando há e, sem ele, o Orion converte o texto (txt, md, csv, docx, xlsx, pdf para txt, html, docx, pdf, pptx, csv e xlsx) e avisa que o layout não vem. No chat, a ferramenta `converter_arquivo` (classe escrita, pasta de destino conferida pela política). Falta o aceite no Windows.
- [x] **F25.06** Documentos e utilitários: Word, Excel e PowerPoint pelo `gerar_documento` (PowerPoint no PR #223) e o conversor acima (17/12/2026).
- [~] **F25.04** Integração oficial com o cliente desktop do Spotify para controle de reprodução e trilha de foco. *19/12/2026* (PR #317, `orion-core/src/tools/spotify.rs`): ferramenta `spotify` (escrita, `external`) com o app instalado, sem conta, API nem rede: ver o que toca, tocar, pausar, pular, voltar, abrir link ou URI (lista fechada de tipos e id de 22 caracteres), buscar no app e trilha de foco (`ORION_SPOTIFY_FOCUS`, padrão a playlist "Deep Focus", com tempo opcional que pausa e avisa no fim). Windows: `WM_APPCOMMAND` só na janela do `Spotify.exe` e a música pelo título; macOS: AppleScript; Linux: `playerctl`. Começar uma playlist específica no Windows sem a API Web não é garantido (a API Web é gratuita, mas pede conta de desenvolvedor). Falta o aceite no Windows.
- [~] **F25.05** Modo de Alto Desempenho / Jogos: suspensão automática de todas as rotinas em segundo plano e liberação de memória RAM ao iniciar jogos. *19/12/2026* (PR #318, `orion-core/src/modo_jogo.rs`): detecção a cada 5 s pelo executável da janela em foco (pasta de jogos, `ORION_GAME_PROCESSES` ou tela cheia fora de navegador e player), duas leituras confirmam e o fim do processo do jogo desliga. Ligado, vale como não perturbe (avisos, rotinas automáticas, palavra de ativação, palmas, memória da tela), faz o fundo ceder (F13.04), interrompe a automelhoria (`Reason::Game`, F26.03), adia os jobs pesados e apara a RAM dos processos do Orion (`SetProcessWorkingSetSize`). Ferramenta `modo_jogo` (ver, ligar, desligar). Detecção desligada por padrão (`ORION_GAME_MODE`), por decisão do Antônio em 19/12; a ferramenta liga e desliga na hora. Falta o aceite no Windows.
- [~] **F25.08** Ferramentas de sistema. *19/12/2026* (PR #321, `orion-core/src/tools/system_extra.rs`): `controlar_audio` (volume exato e saídas pelo Core Audio), `ajustar_energia` (brilho, plano de energia, bloquear a tela), `desligar_computador` (destrutiva, com atraso e cancelamento), `listar_processos`, `encerrar_processo` (destrutiva; pid e nome precisam bater; sistema e Orion protegidos), `diagnosticar_rede` (destinos fixos, fora no pânico), `timer` e `informacoes_sistema`. Falta o aceite no Windows.
- [~] **F25.09** Ferramentas de arquivos. *19/12/2026* (PR #322, `orion-core/src/tools/files_extra.rs`): `buscar_arquivos`, `achar_arquivos_grandes`, `achar_duplicados` (SHA-256), `renomear_em_lote` (prévia, nunca sobrescreve, desfaz se falhar no meio), `compactar_zip` (sem segredo nem chave), `extrair_zip` (sem `..` e sem bomba de compressão) e `limpar_temporarios` (destrutiva, só a pasta temporária). As varreduras pulam as pastas bloqueadas e não seguem atalho. Falta o aceite no Windows.
- [~] **F25.10** PDF, imagem, mídia e gravação de tela. *19/12/2026* (PR #323, `orion-core/src/tools/media_extra.rs`): `editar_pdf` (juntar, extrair e remover páginas, dividir, girar; nativo), `editar_imagem` (redimensionar, comprimir, girar, espelhar, recortar, em lote), `editar_midia` (cortar, extrair áudio, comprimir vídeo e GIF pelo ffmpeg instalado) e `gravar_tela` (execução, vídeo local em Vídeos/Orion). Tudo grava arquivo novo e nunca sobrescreve. Falta o aceite no Windows.

---

### F26: Motor de Automelhoria Contínua (Marco M9)
- [~] **F26.01** Fila autônoma de sugestões de melhoria arquitetural e correção de pequenos bugs identificados pelo próprio uso. *19/12/2026* (ADR 0010, `orion-core/src/self_improve/`): só entra evidência de tipo conhecido que aponta código do repositório, com arquivo, linha, função e trecho lido no commit da evidência (pânico, `tracing::error!` repetido fora de falha de rede ou cota, diagnóstico do clippy, teste falhando ou intermitente, anotação do CI, RustSec, versão nova de dependência direta, tempo medido acima do limite declarado no código, ferramenta que o modelo pediu e não existe, e avaliação medida para a inteligência). Sem duplicata (impressão digital sem a linha), confiança por fórmula fixa, "em observação" abaixo de 0,6, resolvida sozinha quando a varredura completa não acha mais. Categorias: correção, segurança, desempenho, limpeza, dependências, ferramentas e inteligência; áreas front end, backend e build. Varredura (CI, clippy, `cargo audit`, `cargo outdated`, `cargo test`) dentro da pausa, num repositório sem mudança pendente. Página Automelhoria (em Mais). Opt-in, desligada por padrão. 45 testes novos no Linux; falta o aceite no Windows.
- [~] **F26.02** Criação automatizada de branches e Pull Requests pelo Orion com execução de suíte de testes locais. *19/12/2026* (`orion-core/src/automelhoria_pr/`, [ADR 0011](../decisoes/0011-automelhoria-prs.md)): pega a sugestão da fila (confiança 0,7 ou mais, trecho ainda no código), trabalha num clone e worktree próprios dentro da vez da pausa, escreve o teste antes da correção, prova por categoria (teste que falha 2/2 e passa 3/3, medição em release sem sobreposição, preservação, workspace inteiro, prints), clippy e o check do CI, e abre o PR pela API sem merge. Botão "Abrir PRs" na página Automelhoria. 11 casos de ponta a ponta e 30 unitários no Linux. Falta o aceite no Windows e o fotógrafo dos prints de front end (até lá, front end visual é descartado).
- [~] **F26.03** Interrupção obrigatória de qualquer processo de automelhoria caso o usuário necessite dos recursos da máquina. *19/12/2026* (`self_improve/pause.rs`): uma vez por vez, só com 10 min sem teclado e mouse, sem conversa (a da F13.04), CPU dos outros abaixo de 25%, 20% de memória livre, na tomada, sem pânico e sem pausa manual. Durante a vez, conferência a cada segundo: tecla, mouse, conversa, pânico, pausa manual, bateria, memória abaixo de 10% ou CPU dos outros acima de 40% por 5 s interrompem na hora e matam a árvore de processos filhos (`taskkill /T /F` no Windows, grupo de processos fora dele); 10 min de espera depois. Pausar agora e Retomar na página. Falta o aceite no Windows (GetLastInputInfo e taskkill com o cargo real).
- [~] **F26.04** Auditoria contínua de dependências e sugestão de refatorações de segurança. *19/12/2026:* crate `orion-deps` e `orion-core/src/dependencias.rs`. Cruza cada biblioteca do `Cargo.lock` com a base RustSec guardada no computador (a do Orion em `advisory-db/` ou a cópia do cargo-audit em `~/.cargo/advisory-db`, a mais nova), sem rede. Para não ter falso positivo: compara a versão exata com as faixas corrigidas e não afetadas (pré-lançamento incluído); tira o que o Cargo não compila para o Windows (`cargo metadata --offline --filter-platform x86_64-pc-windows-msvc`), o que vale só para outro sistema e o aceito com motivo no `deny.toml`; separa o que entra no executável, o que só roda na compilação (build e macros) e o que fica em testes; procura chamada às funções afetadas no código de quem depende do pacote, fora de código de teste ("possível" quando o receptor não tem o tipo declarado). Calcula a correção: `cargo update -p` quando a versão corrigida cabe na faixa que os dependentes pedem, ou quem precisa subir o requisito. Verifica sozinho 3 min depois de abrir, quando o `Cargo.lock` ou a base mudam e uma vez por dia (cede a vez durante a conversa, para no pânico) e avisa de falha nova que entra no executável. Configurações › Sistema › Dependências: resumo, base, fora do Windows, aceitos, achados, Verificar, Atualizar a base (GitHub, por clique) e "Atualizar a base toda semana" (desligado). Sugestões para a fila em `automelhoria:sugestoes:dependencias` (chave `deps:<pacote>@<versão>`). No `Cargo.lock` de 19/12: as 2 falhas do cargo-audit (quick-xml 0.38.4) não entram no Windows (plist só no NetBSD); restam 6 avisos sem correção publicada e o serde_yaml abandonado foi trocado pelo fork mantido (`serde_norway`). A varredura da fila (F26.01) usa este relatório em vez do `cargo audit` quando há base local, então o que não entra no Windows não vira item da fila. Falta: aceite no Windows.
- [x] **F26.05** Automelhoria de inteligência (19/12/2026, ADR 0012): o roteador por tipo de tarefa e os pesos da busca da memória se ajustam com o uso, medidos por avaliação local (casos fixos + casos tirados de 👍, pedidos refeitos e `#pesado`/`#rapido`), só entrando o ajuste que melhora a validação sem piorar nenhum caso; histórico versionado e reversível em Configurações › Modelos e `orion inteligencia`. Falta: aceite no Windows com o banco real; ligar as propostas (`learning::propostas`) à fila da F26.01 quando ela entrar; mudança de prompt continua por diff aprovado.

---

### F27: Auditoria Final, Documentação e Release 2.0 (Marco M9)
- [x] **F27.01** Auditoria completa e independente de segurança cobrindo todas as classes de risco do `orion-policy`. *19/12/2026:* 25 achados conferidos no código (5 altos, 9 médios, 7 baixos, 4 informativos); os 5 altos e 9 dos outros corrigidos em #305 (Git que só lê recusa repositório cuja config roda programa), #307 (netguard, bind, ambiente dos filhos) e #310 (classes, shell, caminhos do Windows, auto-modificação; núcleo imutável). Falta: 7 achados registrados sem correção (navegador e DNS rebinding, revisão do commit, segredo no audit, pânico sem corte de rede, MCP, delegar) e o teste no Windows dos caminhos. Relatório em [testes/2026-12-19/AUDITORIA-F27.md](../testes/2026-12-19/AUDITORIA-F27.md).
- [x] **F27.02** Validação de operação 100% offline do sistema sem envio de nenhum byte para fora do computador. *19/12/2026:* antes não fechava (vault e atualizador saíam sozinhos). Modo offline `ORION_OFFLINE=true` (#312): a configuração desliga toda saída e `orion_ai::rede` recusa o que não é loopback antes do DNS; vault sem fetch/push, atualizador sem feed. Provado por teste com socket e pelo Orion inteiro dentro do `strace`: 0 conexões para fora. Falta: conferir no Windows (WebView2) com `scripts/medir_f27_windows.ps1` e uma chave na tela.
- [ ] **F27.03** Medição rigorosa de latência e consumo de hardware frente aos limites ideais de produto. *19/12/2026:* Linux medido (`scripts/medir_f27.py`): núcleo abre em 0,11 s, 81 MB parado, 84 MB depois de 20 conversas, 5 ms até o primeiro texto, CPU parado ~0%; janela em 0,52 s. Falta: a medida no Windows (roteiro no relatório), o modelo local e fixar a meta de memória do app em WebView.
- [~] **F27.04** Empacotamento oficial da versão 2.0 e elaboração das instruções de migração definitiva. *19/12/2026 (PR #303):* guia [Migração para a 2.0](../guias/migracao.md) (0.1 para 2.0 no Windows pelo atualizador, com volta pelo backup; Windows para Mac pelo backup cifrado `backup-exportar`/`backup-importar`; o que ainda é só do Windows). `scripts/preparar_versao.py` troca a versão no `Cargo.toml`/`Cargo.lock`, fecha o `[Não lançado]` do CHANGELOG e o selo do README. O `release.yml` passa a publicar o `.dmg` junto do Windows (o Mac falhar não trava o release) e tira as notas do CHANGELOG. Falta do Antônio: rodar o script com 2.0.0, o ensaio do release e a tag.
- [~] **F27.05** Portabilidade e compilação para macOS com geração de instalador `.dmg` assinado e notarizado. *19/12/2026 (PR #303):* o workspace compila no macOS sem aviso (`cargo check --all-targets` no runner Apple Silicon, workflow `macos.yml`); o que é só do Windows já estava atrás de `cfg` com alternativa (voz, `orion-llama`, bandeja, Hello e OCR do Windows ficam de fora no Mac). Keyring com o Keychain (`apple-native`). `Orion_Rust/macos/montar-dmg.sh` monta `Orion.app` (Info.plist, ícone, entitlements do hardened runtime) e o `.dmg` com SQLCipher; universal no release. Assinatura Developer ID e notarização prontas no workflow, ligadas pelos segredos `MACOS_*`/`APPLE_*` ([LEIAME](../../Orion_Rust/crates/orion-setup/release/LEIAME.md#macos-assinatura-e-notarização)). Falta: a conta Apple e os segredos do Antônio, e o aceite num Mac real (janela, login, Keychain, câmera).

---

## 3. Especificação Passo a Passo para as Principais Implementações Pós-v1

---

### Implementação A: Terminal ConPTY Integrado no Painel (F11.02)
- **Crates e Dependências:** `windows::Win32::System::Console`, `iced_term` ou `portable-pty`.
- **Arquitetura Técnica:**
  1. No Windows, criar um pseudo-console chamando `CreatePseudoConsole` com dimensões calculadas a partir da área do painel lateral da interface.
  2. Inicializar um processo filho (`powershell.exe` ou `cmd.exe`) associando seus handles de entrada e saída aos pipes do pseudo-console.
  3. No crate `orion-app`, instanciar o widget de terminal que consome o fluxo de bytes ANSI emitido pelo processo filho e o converte em glifos renderizados com a fonte `Geist Mono`.
  4. Redimensionamento: ao redimensionar a barra lateral, chamar `ResizePseudoConsole` para sincronizar as colunas e linhas do terminal sem quebra de layout.
- **Critério de Aceite:**
  - Clicar na aba "Terminal" do chat; um prompt do PowerShell deve surgir, responder a comandos (`dir`, `cargo --version`) e exibir cores ANSI sem travar o app.

---

### Implementação B: Grafo 3D em wgpu com Compute Shader Barnes-Hut (F16.02, F16.03)
- **Crates e Dependências:** `wgpu 24.x`, `bytemuck`, `glam` (álgebra linear de vetores).
- **Arquitetura Técnica:**
  1. *Estruturas em Memória GPU:* Criar buffers de armazenamento (*Storage Buffers*) contendo as posições dos nós (`vec3<f32>`), velocidades (`vec3<f32>`) e massa de grau.
  2. *Compute Shader Barnes-Hut:* Em `shaders/barnes_hut.wgsl`, implementar dois passos:
     - Passo 1: Construção paralela do Octree tridimensional a partir das posições dos nós.
     - Passo 2: Cálculo das forças de repulsão eletrostática e atração de mola por grau, aplicando o avanço temporal com amortecimento Euler-Verlet.
  3. *Pipeline de Renderização:* Desenhar nós como esferas instanciadas e arestas como linhas conectadas por coordenadas de nós atualizadas pelo compute shader.
  4. *Interação:* Implementar raycasting do cursor do mouse em coordenadas 3D para destacar o nó sob o cursor e abrir seu painel de detalhes no vault.
- **Critério de Aceite:**
  - Abrir a visualização 3D da Memória com 3.000 nós e 10.000 arestas; a taxa de quadros deve se manter estável a 60 fps em hardware gráfico dedicado.

---

### Implementação C: VAD Neural Silero e Palavra de Ativação "Orion" Final (F15.05, F15.06)
- **Crates e Dependências:** `ort 2.x` (ONNX Runtime nativo com aceleração DirectML/CPU), `cpal`, `rubato`.
- **Arquitetura Técnica:**
  1. *Segmentação Acústica Silero VAD:* Carregar o modelo pré-quantizado `silero_vad.onnx`. Para cada bloco de 512 amostras de áudio (32 ms a 16 kHz), realizar inferência rápida (< 2 ms) para obter a probabilidade de fala humana. Se a probabilidade for > 0,65 por 3 blocos consecutivos, acionar o estado de fala ativa.
  2. *Wake Word "Orion":* Encaminhar o áudio de fala ativa para o buffer circular do `openWakeWord` com o modelo treinado definitivo. Se a pontuação passar do limiar de 0,75, disparar o sinal `Msg::WakeWordDetected`.
  3. *Transição para o Chat:* O app abre imediatamente a interface ou o HUD flutuante, emite um som suave de confirmação e inicia a gravação do comando até que o Silero detecte 800 ms de silêncio contínuo, enviando para o Whisper.
- **Critério de Aceite:**
  - Com música tocando em volume ambiente na sala, pronunciar pausadamente "Orion"; o assistente deve acender a interface sem disparar em palavras foneticamente próximas como "avião" ou "união".

---

### Implementação D: Visão Contínua com YOLO ONNX e Localização de Objetos (F18.03, F18.04)
- **Crates e Dependências:** `nokhwa`, `image`, `ort` (ONNX Runtime), `rusqlite`.
- **Arquitetura Técnica:**
  1. *Captura Otimizada:* O serviço de vigia acorda a cada 10 segundos, captura 1 quadro da webcam em resolução 640×480 e desliga o sensor imediatamente para não manter a luz da câmera acesa continuamente.
  2. *Inferência YOLO:* Passar o tensor normalizado para o modelo `yolo11n.onnx` local. Aplicar Non-Maximum Suppression (NMS) e extrair caixas delimitadoras e classes de interesse: `cell phone`, `keys`, `wallet`, `cup`, `backpack`.
  3. *Persistência Espacial:* Gravar na tabela `object_sightings`:
     ```sql
     INSERT INTO object_sightings (objeto, confianca, x, y, largura, altura, timestamp)
     VALUES (?, ?, ?, ?, ?, ?, ?);
     ```
  4. *Consulta em Linguagem Natural:* Ao perguntar no chat "Onde deixei meu celular?", o agente consulta a tabela de avistamentos e responde: *"Seu celular foi visto pela última vez sobre a mesa, à direita, há 22 minutos (às 15:40)."*
- **Critério de Aceite:**
  - Colocar a carteira em frente à câmera e tirá-la 5 minutos depois; ao perguntar "onde está minha carteira?", o Orion deve indicar com precisão o último horário registrado.

---

### Implementação E: Sandboxing de Plugins com Wasmtime Component Model (F19.03)
- **Crates e Dependências:** `wasmtime 28.x`, `wit-bindgen`.
- **Arquitetura Técnica:**
  1. *Contrato de Interface (WIT):* Definir o arquivo `orion-plugin.wit` especificando as funções exportadas pelo plugin (`executar`, `informar_metadados`) e as importadas do host (`ler_configuracao_especifica`, `log_mascarado`).
  2. *Instanciação Segura:* Carregar o binário `.wasm` do plugin dentro de uma instância isolada do Wasmtime com limites de consumo de combustível (*fuel metering*) e teto de memória estrito (máximo 64 MB por plugin).
  3. *Barreira de Rede e Sistema:* Nenhum plugin WASM tem acesso a arquivos do computador, portas de rede ou variáveis de ambiente a menos que uma concessão explícita tenha sido concedida pelo Antônio via diálogo de permissões.
- **Critério de Aceite:**
  - Instalar um plugin de exemplo em WASM que tente abrir um socket de rede ou ler o disco; a execução é rejeitada com erro de sandbox sem afetar o processo principal do Orion.

---

### Implementação F: Memória de Tela Contínua com OCR Nativo (F20.02, F20.03, F20.04)
- **Crates e Dependências:** `windows::Graphics::Imaging`, `windows::Media::Ocr`, `orion-store`.
- **Arquitetura Técnica:**
  1. *Captura Periódica:* Em segundo plano, acionar `xcap` para capturar a área do monitor a cada 5 segundos se houver movimento do mouse ou teclado.
  2. *OCR Local do Windows:* Converter o bitmap em um `SoftwareBitmap` e chamar `OcrEngine::TryCreateFromUserProfileLanguages()` seguido de `RecognizeAsync()`.
  3. *Deduplicação:* Se o texto extraído tiver mais de 95% de similaridade de Levenshtein com o quadro anterior, descartar para não inchar o banco.
  4. *Indexação no SQLite:* Salvar na tabela virtual FTS5 `screen_memory_fts`:
     ```sql
     INSERT INTO screen_memory_fts (texto, titulo_janela, processo, timestamp)
     VALUES (?, ?, ?, ?);
     ```
- **Critério de Aceite:**
  - Abrir um documento técnico no navegador e fechar em seguida. Perguntar no chat: "Qual era o valor da constante que aparecia no PDF?"; o Orion localiza o texto indexado da tela e informa o contexto exato.

---

### Implementação G: Motor de Repetição Espaçada FSRS e Estudo (F24.01, F24.03)
- **Crates e Dependências:** `fsrs` (implementação pura em Rust do algoritmo FSRS v5).
- **Arquitetura Técnica:**
  1. *Modelagem no SQLite:* Criar tabelas `flashcards` e `card_reviews` armazenando estabilidade (*stability*), dificuldade (*difficulty*), repetições e data de agendamento calculado pelo FSRS.
  2. *Extração Automática de Cartões:* O agente lê uma nota de estudo do vault (`03 Recursos/Conceitos/`) e gera pares de pergunta e resposta contextualizados com wikilinks.
  3. *Interface de Estudo:* Na aba Conhecimento > Estudo, apresentar o card, permitir virar e registrar a nota de avaliação do usuário (1: Esqueci, 2: Difícil, 3: Bom, 4: Fácil).
- **Critério de Aceite:**
  - Responder a uma rodada de revisão de 10 cartões; os próximos prazos de revisão devem ser calculados matematicamente conforme as curvas de esquecimento do FSRS.

---

## 4. Matriz de Pesquisa Técnica, Modelos e Crates Candidatos

Consolidada a partir de `ORION_REFERENCIAS_PESQUISA.md` e dos dossiês de arquitetura:

| Domínio Técnico | Crate / Tecnologia Recomendada | Alternativa Avaliada | Motivo da Escolha Técnica |
|---|---|---|---|
| **Renderizador 3D** | `wgpu 24.x` | `three-d`, `kiss3d` | Rust puro, semântica moderna WebGPU, suporte a compute shaders em Direct3D 12 e Vulkan. |
| **Terminal Emulado** | `iced_term` + ConPTY Win32 | `portable-pty` | Integração direta com os widgets do iced sem pontes de threads complexas. |
| **VAD Acústico** | `silero-vad` (ONNX via `ort`) | VAD por energia | Robustez absoluta contra ruídos de teclado, respiração e trânsito; baixíssimo consumo de CPU. |
| **Extensões Sandboxed** | `Wasmtime` (Component Model) | `wasmer`, Lua | Padrão industrial, suporte completo a WebAssembly System Interface (WASI) e segurança verificada. |
| **Motor de Busca Local** | `sqlite-vec` + FTS5 SQLite | Qdrant, LanceDB | Mantém a filosofia de processo único (`orion.exe`) sem servidores auxiliares consumindo portas e RAM. |
| **Navegação Web Guiada** | `chromiumoxide` (CDP direto) | `thirtyfour` (WebDriver) | Dispensa o download de drivers separados (`chromedriver`), comunica-se diretamente com o Edge instalado. |
| **Repetição Espaçada** | `fsrs-rs` | SM-2 clássico (Anki) | Algoritmo moderno baseado em aprendizado de máquina com retenção de longo prazo superior em até 30%. |

---

## 5. Diretrizes para Início das Fases Pós-v1

1. **Estabilidade Primeiro:** Nenhuma funcionalidade descrita neste documento (M2 a M9) deve ter seu desenvolvimento acelerado antes que todos os 12 testes de homologação da v1 em [ORION_MELHORIAS_PRE_V1.md](../roadmap/v1.md) estejam 100% aprovados e validados no computador do Antônio.
2. **Prioridade Imediata Pós-v1:** Ao concluir a v1, a sequência inicial obrigatória será:
   - **F25.06 (Documentos e Utilitários)** seguido imediatamente por **F20 (Memória de Tela)** e **F11 (Ferramentas de Código e Terminal)**.
3. **Respeito aos Princípios Imutáveis:** Qualquer ferramenta nova adicionada nestas fases deve ter sua classe de risco registrada em [REGRAS.md](../REGRAS.md) antes de qualquer linha de código de execução ser escrita.
