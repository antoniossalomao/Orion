# Chave do release

O instalador baixa o app do GitHub Releases e só aceita arquivos cujo feed (`latest.json`) tenha assinatura minisign válida desta chave.

1. O par já foi gerado (sem senha) e `minisign.pub` desta pasta já é a chave pública. Para trocar a chave: `minisign -G -p minisign.pub -s minisign.key`.
2. (feito) A chave pública está commitada aqui.
3. No GitHub: Settings → Secrets → `MINISIGN_SECRET_KEY` (conteúdo de `minisign.key`) e, se a chave tiver
   senha, `MINISIGN_PASSWORD`. Guarde `minisign.key` fora do repositório.
4. Publique: `git tag v0.1.0 && git push origin v0.1.0` (ou rode o workflow "Release Windows" em `.github/workflows/release.yml`). A tag tem de bater com a versão do `Orion_Rust/Cargo.toml`; o workflow para se não bater ou se a chave do segredo não for o par deste `minisign.pub`.

Com `minisign.pub` vazio o instalador não baixa nada (só usa um pacote que esteja ao lado dele).

## macOS: assinatura e notarização

O `.dmg` sai do workflow "Compila no macOS" (`.github/workflows/macos.yml`), que o release chama em modo universal. Sem os segredos abaixo ele sai com assinatura ad hoc: abre, mas o Gatekeeper pede botão direito › Abrir na primeira vez. Com eles, sai assinado com Developer ID e notarizado pela Apple.

Pré-requisito: conta no Apple Developer Program (paga, anual), em seu nome. Nada aqui cria conta, certificado ou segredo.

1. No Xcode (Settings › Accounts › Manage Certificates) ou no portal da Apple, crie um certificado **Developer ID Application** e exporte-o do Acesso às Chaves como `.p12`, com senha.
2. Em appleid.apple.com › Senhas de app, gere uma senha de app para o notarytool.
3. No GitHub: Settings → Secrets and variables → Actions:

| Segredo | Conteúdo |
|---|---|
| `MACOS_CERTIFICATE_P12` | o `.p12` em base64 (`base64 -i cert.p12 \| pbcopy`) |
| `MACOS_CERTIFICATE_PASSWORD` | a senha do `.p12` |
| `MACOS_SIGNING_IDENTITY` | o nome do certificado, ex.: `Developer ID Application: Antonio Salomão (TEAMID)` |
| `APPLE_ID` | o e-mail da conta Apple |
| `APPLE_TEAM_ID` | o Team ID (10 caracteres, em developer.apple.com › Membership) |
| `APPLE_APP_PASSWORD` | a senha de app do passo 2 |

Só os três primeiros: o `.dmg` sai assinado, sem notarização. Os seis: assinado, notarizado e com o grampo (`stapler`), sem aviso nenhum. O certificado entra num chaveiro temporário do runner e some com ele. Para conferir sem publicar, rode "Compila no macOS" pelo botão "Run workflow" (já na `main`) e baixe o artefato `Orion-macOS`.
