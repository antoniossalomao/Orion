# Resumo da noite — 2026-12-12

## O que fiz
- Li o relatório do teste de usuário e cruzei cada falha com os PRs #182, #183 e #184.
- Branch `fix/teste-usuario-2026-12-12` (3 commits, rebaseada na main 31bf35a, enviada):
  - Instalador dá Modificar ao grupo Usuários em `C:\ProgramData\Orion` (falha 2, "Acesso negado").
  - Etapa 4 do instalador avisa quando a pasta do modelo não existe (falha 4).
  - Rascunho do primeiro uso vai para `ORION_DATA_DIR` quando definida (falha 10).
  - Voz por palavra e palmas começam desligadas (falha 18).
  - Escala da interface é aplicada ao abrir a janela (falha 17).
  - Botão de copiar nas respostas do chat (parte da falha 25).
- Branch `fix/frontend-animacoes` (1 commit, enviada): microinterações nos botões, foco visível, entrada animada dos menus, respeitando movimento reduzido. Só CSS.

## O que testei
- Só `cargo check` de `orion-main`, `orion-setup`, `orion-onboarding` (ok). Nenhum teste automático rodou, a pedido.
- Não rodei o teste de usuário de novo: não há build de release novo.

## O que não consegui
- **Build de release local:** `orion-core` depende de `whisper-rs-sys`, que exige `cmake` e `clang`; nenhum está instalado neste PC. Não instalei. Sem isso não compila `orion.exe` nem `orion-server`, então a mudança em `orion-server/src/janela.rs` (campo `scale`) só será conferida pelo CI.
- **PR/merge:** não abri PR (a ferramenta do GitHub pede confirmação em formulário). Segundo a instrução, a tarefa na nuvem abre e mergeia as branches `fix/`.

## O que ainda falha / pendente
- Falha 1: "O Orion principal não respondeu" no onboarding elevado; causa não encontrada (o #183 melhora a mensagem e a leitura do canal).
- Falha 3: seletor de pasta livre no instalador (exige `rfd` + `Cargo.lock`).
- Falha 6: pasta vazia em `C:\Program Files\Orion` após desinstalar.
- Falha 7: confirmar com o Antônio se o instalador tem 5 ou 6 etapas.
- Falha 21: clique em Buscar logo após Esc.
- Falha 24: linha do tempo do grafo.
- Falha 25: editar e regenerar mensagens (faltam operações no núcleo).
- Falhas 16, 19, 20, 26, 27, 28: por desenho, ou já tratadas nos PRs #178/#179 (mergeados).
- Risco: `C:\ProgramData\Orion` fica gravável por qualquer usuário local, inclusive `orion.key`.
- Limpeza com o Antônio: 6 janelas PowerShell elevadas "Procurar Pasta" e `drv.ps1`; revogar token GitHub e chave Google colados no chat.
