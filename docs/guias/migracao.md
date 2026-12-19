# Migração para a 2.0

> Como passar da 0.1 (V1) para a 2.0 no Windows, e como levar o Orion do Windows para o Mac (F27.04).
> Como publicar a versão está no fim, em [Publicar a 2.0](#publicar-a-20).

## Antes de qualquer migração

1. **Backup do banco:** `orion backup`. A cópia vai para a pasta de backups com a data no nome.
2. **Senha e recuperação à mão:** a senha da conta e o código (ou o arquivo `ORION — RECUPERAÇÃO`) do primeiro uso. Sem eles, um banco cifrado não abre em outro computador.
3. **Vault enviado:** com a sincronização ligada (Configurações › Memória e fontes), confira que não há arquivo retido só no computador.
4. **Feche o Orion** (no Windows, **Sair do Orion** na bandeja; o X só esconde a janela).

## Windows: da 0.1 para a 2.0

O caminho normal é o atualizador:

1. Configurações › Sistema › Atualizações e backup, ou `orion update --check --apply`. O Orion baixa o feed assinado (minisign), confere o SHA-256 de cada arquivo e guarda a versão nova.
2. A troca acontece quando o Orion fecha. Se a 2.0 não abrir duas vezes seguidas, a versão anterior volta sozinha.
3. Quem preferir pode rodar o **Orion-Setup.exe** da página do release na mesma pasta de instalação: ele mantém a pasta de dados.

Na primeira abertura, a 2.0 migra o banco para o esquema novo, um passo por versão, cada um numa transação (se um passo falhar, o banco fica como estava). Os dados continuam em `%APPDATA%\orion`.

**Voltar para a 0.1 depois da migração:** a 0.1 recusa o banco novo ("banco no esquema vN, este Orion só entende até vM"). Para voltar, reinstale a 0.1 e restaure o backup feito antes: `orion restore <arquivo>` (confere o arquivo antes de trocar).

O que mudou e o que é novo opt-in está no [CHANGELOG](../../CHANGELOG.md). Nada novo liga sozinho; o que pede ação sua aparece em Configurações.

## Do Windows para o Mac

Requisitos: macOS 11 ou mais novo, Apple Silicon ou Intel (o `.dmg` do release é universal).

### 1. No Windows

1. Atualize para a 2.0 primeiro: o Orion do Mac recusa um banco de versão mais nova que a dele, e o export guarda o esquema de quem exportou.
2. Exporte o backup cifrado: Configurações › Sistema › Atualizações e backup › **Exportar** (pede a senha), ou `orion backup-exportar <pasta>`. Sai um arquivo `orion-….orion-backup` com o banco e o perfil, autenticado e cifrado com a sua senha. Ele não leva o login (`auth.db`), as chaves de API nem os tokens.
3. Leve o arquivo para o Mac (pendrive, nuvem). Sem a senha ou o código de recuperação ele não abre.

### 2. No Mac

1. Abra o `.dmg` e arraste o **Orion** para **Aplicativos**. **Não abra ainda**: aberto sem dados, ele começa um primeiro uso novo.
2. No Terminal, importe o backup para a pasta de dados do Mac (ela não pode existir ainda):

   ```sh
   /Applications/Orion.app/Contents/MacOS/orion backup-importar ~/Downloads/orion-AAAA-MM-DD-….orion-backup ~/Library/"Application Support"/orion
   ```

   Ele pede a senha do backup (ou, com `--recuperacao`, o código de recuperação) e uma senha nova de login, confere o banco e só então grava a pasta.
3. Os caminhos do vault e dos projetos ainda são do Windows (`C:\...`). Clone o vault do GitHub numa pasta do Mac e, antes de abrir o Orion, edite `~/Library/Application Support/orion/onboarding.json`: troque `"vault"` e `"projects"` pelos caminhos completos no Mac (ou `null`). A pasta de backups já aponta para `~/Library/Application Support/orion/backups`.
4. Abra o Orion e entre com a senha nova.
5. **O que não vem no backup, de propósito:** chaves de API e token do Telegram (ficavam no Cofre do Windows), o 2FA do Telegram, o Windows Hello, o backup no Drive e a autorização persistente das ferramentas. Cadastre as chaves de novo em Configurações › Modelos › Chaves de API (no Mac elas vão para o Keychain) e decida de novo o resto.
6. Servidores MCP, skills e plugins também não vêm: reinstale os que usa. Comandos do Windows (`.exe`, `C:\...`) não rodam no Mac.
7. Confira tudo com `/Applications/Orion.app/Contents/MacOS/orion doctor` (sem rede).

Sem o `.dmg` notarizado, o macOS bloqueia a primeira abertura: clique com o botão direito no Orion › **Abrir** › **Abrir**. Só na primeira vez.

### O que ainda é só do Windows na 2.0

No Mac o núcleo é o mesmo (memória, política, aprovações, MCP, rotinas, chat com as APIs e as assinaturas, vault, GitHub, Maestro). Ficam de fora por enquanto:

| Recurso | No Mac |
|---|---|
| Voz (palavra de ativação, palmas, ditado local com Whisper) | Indisponível |
| IA local (`orion-llama`, modelos GGUF) | Indisponível; o Orion usa só as APIs e as assinaturas |
| Bandeja e atalhos globais | Sem bandeja: fechar a janela encerra o Orion |
| Windows Hello | Indisponível; entre com a senha |
| OCR da memória da tela | Usa o `tesseract`, se instalado (`brew install tesseract`) |
| Terminal ao vivo do painel | Abre o seu shell (`$SHELL`, normalmente o zsh) em vez do PowerShell, com as mesmas regras |
| Atualização automática | Não há: baixe o `.dmg` novo do release e substitua o app em Aplicativos |

O Orion não apaga nada no Windows: a instalação antiga continua lá até você desinstalar.

## Publicar a 2.0

Passos do Antônio; nada disso roda sozinho.

1. **Versão:** `python scripts/preparar_versao.py 2.0.0 --titulo 2.0` troca a versão no `Cargo.toml` e no `Cargo.lock`, fecha a seção `[Não lançado]` do CHANGELOG em `[2.0.0]` e atualiza o selo do README. Revise, rode `cargo check --locked` e abra o PR.
2. **Segredos do Mac (opcional, uma vez):** para o `.dmg` sair assinado e notarizado, cadastre os segredos da Apple descritos no [LEIAME do release](../../Orion_Rust/crates/orion-setup/release/LEIAME.md#macos-assinatura-e-notarização). Sem eles o `.dmg` sai com assinatura ad hoc e o aviso do Gatekeeper.
3. **Ensaio:** Actions › "Release Windows e macOS" › Run workflow com `ensaio` marcado. Compila os dois sistemas e monta tudo sem publicar.
4. **Tag:** depois do merge, `git tag v2.0.0 <commit da main> && git push origin v2.0.0`. O `release.yml` confere a tag contra o `Cargo.toml`, compila Windows e Mac, assina o feed e publica o release com o `Orion-Setup.exe`, o `.dmg` e as notas tiradas do CHANGELOG. Se só o Mac falhar, o release sai com o Windows e um aviso.
