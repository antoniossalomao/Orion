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

Outros comandos: `orion backup` / `restore <arquivo>`, `orion db-cifrar` (SQLCipher, com chave de recuperação), `db-senha`, `db-recuperar`, `orion panico [--sair]`, `orion nao-perturbe`, `orion fatos`, `orion esquecer`, `orion skills`, `orion plugin`, `orion mcp-check`, `orion mcp-servidor` (o Orion como servidor MCP só de leitura), `orion transcrever <arquivo ou link>`, `orion converter <arquivo> <formato>` (inclui `comprimir` para PDF; sem LibreOffice converte só o texto dos documentos), `orion autostart [--install]`, `orion logs`, `orion local-test --model <gguf> [--gpu]` e `orion serve` (só desenvolvimento, com `--features http`). `orion --help` lista todos.
