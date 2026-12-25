# ADR 0012 — Automelhoria de inteligência

**Estado:** proposta (19/12/2026, F26.05; entra com o PR, sem merge até o Antônio aprovar)

## Contexto
O Antônio pediu, na M9, que o Orion melhore sozinho a qualidade das próprias respostas com o uso, "muito bem feita e o mais precisa possível". O Orion já guarda os sinais para isso, todos locais: o 👍/👎 de cada resposta (`message_feedback`), o pedido refeito ou editado (`superseded` e `version_of`), a camada que o roteador escolheu e os trechos de memória que entraram no turno (proveniência da resposta), e o `#pesado`/`#rapido` que a pessoa escreve quando discorda do roteador. Faltava o ciclo que transforma isso em ajuste medido.

Três limites vêm de `REGRAS.md`: persona e política são imutáveis para as ferramentas; auto-modificação do código só por diff aprovado; e o Orion não decide sozinho qual fato vale. Além disso, nada pode sair do computador e não pode haver API paga.

## Decisão
1. **O que aprende sozinho são parâmetros, não código, prompt nem persona.** Um conjunto pequeno e com limites (`learning::Knobs`): os pontos e o limiar do roteador por tipo de tarefa (`orion-ai/src/router.rs`) e os pesos da busca da memória por tipo (fato, documento, conversa) e a constante do RRF (`orion-store/src/search.rs`). Cada parâmetro tem faixa fixa no código; valor fora dela é cortado.
2. **Os casos de avaliação vêm do uso, sem guardar texto novo.** A cada rodada o Orion relê o banco e monta os casos na memória do processo:
   - roteamento: `#pesado`/`#rapido` escritos pela pessoa (peso 1); resposta rejeitada (👎, refeita ou editada) numa camada e a versão seguinte aceita em outra (peso 1); resposta com 👍 (peso 0,5, para não estragar o que já funciona);
   - memória: resposta com 👍 que usou um trecho recuperado (a resposta repete termos raros do trecho) vira o caso "esta pergunta deve trazer este item no topo".
   Somam-se casos fixos escritos à mão (os da memória já existiam em `memory/eval.rs`; os do roteador são novos), que nunca saem e servem de rede de proteção.
3. **Ajuste só entra se melhorar sem piorar nada.** A avaliação é determinística e sem modelo (roteador e busca rodam em milissegundos). Os casos se dividem por hash em treino e validação. O buscador tenta vizinhos de cada parâmetro (busca por coordenadas, poucas voltas) e um candidato só vira a versão ativa se: (a) nenhum caso perde nota, fixo ou aprendido; (b) a nota de validação sobe pelo menos 0,01; (c) a de treino não cai; (d) há pelo menos 8 casos aprendidos. Senão, só mede e registra.
4. **Tudo local, versionado e reversível.** Cada versão (parâmetros, origem, notas antes e depois, quantos casos, o que mudou) fica na tabela `meta` do próprio banco, sem texto de conversa. O histórico mostra as últimas 30; voltar a qualquer versão ou ao padrão cria uma versão nova, nada é apagado. Configurações › Modelos › Automelhoria de inteligência mostra o histórico, liga e desliga, roda agora e volta.
5. **Quando roda.** Uma vez por dia nos trabalhos de segundo plano, nunca em pânico nem durante a conversa (cede como as tarefas pesadas, F13.04), e pelo botão. Ligada por padrão (pedido do Antônio: "automaticamente"); desliga em Configurações ou com `ORION_AUTOMELHORIA_INTELIGENCIA=0`. Desligada, para de aprender e mantém a versão ativa; "Voltar ao padrão" desfaz tudo.
6. **O que os parâmetros não resolvem vira proposta.** Casos que nenhum candidato acerta viram itens da fila de automelhoria (F26.01, categoria "inteligência") com contagens, sem o texto dos pedidos. Vale a régua da fila: pelo menos 30 casos medidos e mais de 2% abaixo da referência (nota 1 para rota e memória; metade de rejeições para resposta ruim). A proposta aponta o roteador, a busca ou a persona e fecha sozinha quando deixa de aparecer. **Ela não vira PR automático:** só tem contagens, e um teste escrito em cima delas seria palpite; fica na página Automelhoria para o Antônio decidir. Mudança de prompt, de persona ou de código continua passando por diff aprovado.

## Consequências
- O ganho fica limitado ao que roteamento e busca explicam; resposta ruim por causa do modelo ou do prompt só aparece como proposta. É o preço de não mexer sozinho na persona nem no código.
- O roteador só usa os parâmetros quando o roteamento está ligado; sem ele, os casos de rota são medidos mas não mudam nada no turno.
- A regra "nenhum caso piora" é dura de propósito: com pouco uso, quase nada muda. Os casos fixos impedem que um punhado de sinais leve o roteador ou a busca para um extremo.
- Os casos aprendidos não são gravados: apagar uma conversa apaga os casos que vinham dela.
