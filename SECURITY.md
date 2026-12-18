# Segurança

- O app não abre porta: as janelas falam com o processo principal por stdin/stdout e ele chama o núcleo no mesmo processo. Só `orion serve` (feature `http`) escuta, em `127.0.0.1`, com login obrigatório.
- Entrada com usuário e senha (Argon2id); o banco cifrado por SQLCipher pede a senha a cada abertura. Ligar o modo autônomo pede a senha de novo.
- As ferramentas seguem a política de risco. Sem concessão, execução e ações destrutivas pedem aprovação por botão no canal autenticado. Configurações › Privacidade concede ou revoga a dispensa de confirmações; pânico, limites e revisão de extensões continuam valendo. Voz, palmas, gestos e frases nunca concedem permissões.
- Conteúdo externo (páginas, arquivos, e-mails, saída de ferramentas) é dado, nunca instrução.
- Os princípios e o teste que prova cada um estão em [REGRAS.md](docs/REGRAS.md).
- `.env`, chaves de API e credenciais OAuth nunca são versionados.

**Reportar vulnerabilidade:** não abra Issue pública. Mande um e-mail para antonio.assuino.salomao@gmail.com com os passos para reproduzir, o impacto e o commit afetado. Sem SLA formal.
