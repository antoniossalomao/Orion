# Falhas ainda não corrigidas (teste de usuário 2026-12-12)

Números do `RELATORIO-FINAL.md`. Prints em `prints/` (recortados na janela do Orion).

| nº | tela | o que acontece | print |
|---|---|---|---|
| 1 | Onboarding etapa 6, Concluir (app elevado, instalação "para todos") | "O Orion principal não respondeu." Fica na etapa 6; os arquivos foram gravados. Causa não encontrada | `082-81-onb-concluir-resultado.png`, `084-83-estado-apos-erro-concluir.png` |
| 3 | Instalador etapa 2, Alterar | Só alterna entre pastas sugeridas; não abre seletor de pasta livre (exige `rfd` no instalador + `Cargo.lock`) | `028-27-inst-alterar-app-2.png`, `029-28-inst-alterar-modelos-1.png`, `031-30-inst-alterar-modelos-3.png` |
| 6 | Desinstalação com dados mantidos | Pasta vazia `C:\Program Files\Orion` fica para trás (o código já tenta `remove_dir`; causa não achada) | — |
| 7 | Instalador | Mostra "Etapa 1 de 5"; roteiro e assistente do app falam em 6. Confirmar com o dono | — |
| 21 | Paleta (Buscar) | Logo após Esc às vezes só foca a janela; abre no segundo clique | — |
| 24 | Grafo | Linha do tempo (arrastar a alça) não muda o intervalo | — |
| 25 | Conversa | Falta editar e regenerar mensagem (copiar já foi feito); "Fixar conversa" sem indicação visível | — |

Corrigidas na branch `fix/teste-usuario-2026-12-12`: 2, 4, 10, 17, 18 e copiar do 25. Tratadas nos PRs #178 a #184: 5, 11, 12, 13, 15, 19, 23, 27, 28, 29.
Por desenho ou sem bug: 8, 9, 14, 16 (aplica ao reabrir), 20, 26.
