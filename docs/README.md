# Documentação do Orion

> Por onde começar: o [README do projeto](../README.md) para uma visão geral, o [ORION.md](ORION.md) para saber onde o projeto está e as [REGRAS.md](REGRAS.md) antes de mexer no código.

## Essenciais

| Documento | Para quê |
|---|---|
| [ORION.md](ORION.md) | Estado atual, marcos, o que falta para a V1 e próximos passos |
| [REGRAS.md](REGRAS.md) | Princípios que o código impõe, onde cada um é imposto e o teste que o prova |
| [ARQUITETURA.md](ARQUITETURA.md) | Processos, crates, dados, saídas para fora do computador e fluxos |
| [CHANGELOG](../CHANGELOG.md) | Notas de versão |

## Guias

| Guia | Para quem |
|---|---|
| [Instalação e primeiros passos](guias/instalacao.md) | Quem vai instalar e usar |
| [Migração para a 2.0](guias/migracao.md) | Quem sai da 0.1, troca o Windows pelo Mac ou vai publicar a 2.0 |
| [Usando o Orion](guias/uso.md) | Recursos, telas, camadas, Configurações e atalhos |
| [Configuração](guias/configuracao.md) | Variáveis de ambiente, voz, modelo local, orçamento e 2FA |
| [Linha de comando](guias/linha-de-comando.md) | Os subcomandos do `orion.exe` |
| [Desenvolvimento](guias/desenvolvimento.md) | Como contribuir, checklist de função nova, ferramentas, rodar no Linux e glossário |
| [Compilar, testar e publicar](../Orion_Rust/README.md) | Requisitos, crates, prévias das telas e release |
| [Skills de auditoria](guias/skills-de-auditoria.md) | As 21 skills de auditoria do produto e do repositório |
| [Termos dos provedores](guias/termos-dos-provedores.md) | O que os termos do Claude, do Codex e do Gemini permitem |

## Roadmap

| Documento | Conteúdo |
|---|---|
| [V1](roadmap/v1.md) | F00 a F10 e a rodada R1, especificação da interface e do instalador, critérios de aceite |
| [Pós-V1](roadmap/pos-v1.md) | F11 a F27 (marcos M2 a M9), especificações e diretrizes |
| [Plano do canvas](roadmap/plano-canvas.md) | Plano do canvas de chats do Maestro |

## Decisões

- [ADRs](decisoes/README.md): decisões de arquitetura com contexto e consequências.
- [Registro de decisões](decisoes/registro.md): todas as decisões, por data.

## Pesquisa e testes

| Documento | Conteúdo |
|---|---|
| [Referências técnicas](referencias.md) | Pesquisas, crates candidatos e modelos do Hugging Face com licença |
| [Spikes](spikes/README.md) | Experimentos de risco e seus resultados medidos |
| [Teste de usuário de 12/12/2026](testes/2026-12-12/RELATORIO-FINAL.md) | Relatório, falhas pendentes e resumo da noite |
| [Roteiro de QA no Windows](../tools/qa/README.md) | Como testar o app de ponta a ponta |

## Histórico

Registros que explicam como o projeto chegou aqui. Não descrevem o estado atual.

| Documento | Conteúdo |
|---|---|
| [Diário de entregas](historico/diario.md) | O que entrou, por data, de outubro a dezembro de 2026 |
| [Auditoria de outubro](historico/auditoria-2026-10.md) | Estado de 20 a 22/10/2026 e a lista antiga de pendências |
| [Migração para Rust](historico/migracao-rust.md) | Plano, paridade de testes, backlog e limpeza do legado |
| [Arquitetura antiga](historico/arquitetura-antiga.md) | O pacote Python e o que foi preservado na migração |
| [Notas antigas de arquitetura](historico/notas-de-arquitetura.md) | Notas de outubro e novembro sobre o app em iced |
| [ORION_LEGADO.md](https://github.com/antoniossalomao/Orion/blob/165c9166b066f2bb539d985f58c7d14919913e19/Memorias%20Do%20Projeto/ORION_LEGADO.md) | Material da era Python (no histórico do Git) |
