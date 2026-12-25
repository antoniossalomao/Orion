# Linha de comando

> Os subcomandos do `orion.exe`. `orion --help` lista todos.

```
orion                            # abre o app (núcleo + janela)
orion --background               # abre escondido na bandeja
orion doctor                     # confere instalação, banco, login, chaves, MCP e backup (sem rede)
orion chave gemini               # guarda a chave de um provedor no cofre do sistema
orion set-password               # define ou troca a senha do login
orion update --check [--apply]   # atualizador (feed assinado); --rollback volta a versão anterior
```

Outros comandos: `orion backup` / `restore <arquivo>`, `orion db-cifrar` (SQLCipher, com chave de recuperação), `db-senha`, `db-recuperar`, `orion panico [--sair]`, `orion nao-perturbe`, `orion fatos`, `orion esquecer`, `orion skills`, `orion plugin`, `orion mcp-check`, `orion mcp-servidor` (o Orion como servidor MCP só de leitura; veja abaixo), `orion transcrever <arquivo ou link>`, `orion converter <arquivo> <formato>` (inclui `comprimir` para PDF; sem LibreOffice converte só o texto dos documentos), `orion autostart [--install]`, `orion logs`, `orion wake-test` (conta disparos do modelo da palavra no microfone), `orion wake-homologar [--fase tudo|positivos|negativos] [--tentativas 60] [--horas 2]` (homologa a palavra "Orion" no seu microfone, sem gravar áudio; veja [configuração](configuracao.md)), `orion local-test --model <gguf> [--gpu]` e `orion serve` (só desenvolvimento, com `--features http`). `orion --help` lista todos.

## O Orion no Claude Code, Cursor e Zed

O Orion vira um servidor de contexto MCP só de leitura: a ferramenta busca na sua memória e lê os fatos, nunca grava, executa ou abre arquivo (F19.06). Dá para conectar também pela tela: Configurações › Conectores e extensões › Claude Code, Cursor e Zed.

```
orion mcp-servidor conectar claude-code          # ou cursor, zed
orion mcp-servidor conectar cursor --escrever    # grava em ~/.cursor/mcp.json (cópia .orion-bak antes)
orion mcp-servidor conectar zed --projeto Alfa   # só a memória do projeto Alfa
orion mcp-servidor conectar cursor --permissoes todas --dias 7
orion mcp-servidor clientes                      # quem está conectado, até quando
orion mcp-servidor desconectar cursor            # corta na hora e tira a entrada do arquivo
```

- **Permissões:** `search` (busca) e `facts` (fatos) por padrão; `sources` (trechos de documentos indexados) e `artifacts` (resultados) só com `--permissoes`. Pasta bloqueada nas Configurações fica de fora.
- **Validade:** até 30 dias (padrão 30). Para renovar, conecte de novo: a credencial anterior da mesma ferramenta deixa de valer.
- **Segredo:** o token fica no cofre do sistema; a configuração da ferramenta leva só `ORION_MCP_CLIENTE`. Sem cofre, o comando avisa e põe o token na configuração: não publique esse arquivo.
- **Claude Code:** o comando imprime um `claude mcp add --scope user orion …`; rode-o no terminal. Nunca use o `.mcp.json` de um repositório para o Orion.
- **Cursor:** entrada `orion` em `mcpServers` de `~/.cursor/mcp.json`. **Zed:** entrada `orion` em `context_servers` do `settings.json` (no Windows, `%APPDATA%\Zed\settings.json`). Com `--escrever` o Orion grava só essa entrada; se o arquivo tem comentários, ele não mexe e mostra o trecho para colar.
- **O Orion precisa estar aberto:** a ferramenta abre `orion mcp-servidor`, que conversa com o app por uma ponte local, sem a senha do banco. Com o app fechado, a ferramenta recebe "O Orion está fechado"; ao abrir o Orion, a próxima pergunta já passa.
- **Corte:** `desconectar`, a validade vencida ou o modo pânico cortam a leitura na hora. Cada consulta vai ao audit com a credencial, sem o texto da busca.
- **Ferramentas expostas:** `search_context`, `list_facts`, `read_source`, `list_artifacts` e `read_artifact` (conforme as permissões), mais os recursos `orion://facts`, `orion://sources` e `orion://artifacts`.

O token antigo (`orion mcp-servidor --token`, um só para todos) continua funcionando, lendo o banco direto; prefira `conectar`.
