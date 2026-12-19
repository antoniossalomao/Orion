# Instalação e primeiros passos

> Do download à primeira conversa no Windows 10 ou 11 e no macOS 11 ou mais novo.

## Instalação no Windows

**Requisitos:** Windows 10 ou 11 x64, [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (já vem no Windows 11; sem ele a janela não abre e o Orion avisa) e, para modelos locais e visão, uma GPU com driver Vulkan.

1. Baixe o pacote `Orion-Windows-Completo` (artefato do workflow manual `windows-app-completo.yml`) ou, quando houver release publicado, o `Orion Setup.exe` da página de Releases. Extraia a pasta inteira: o instalador procura a pasta `app/` ao lado dele.
2. Rode o **Orion Setup.exe**. São cinco etapas:
   - **Boas-vindas.**
   - **Onde instalar:** pasta do app e pasta dos modelos.
   - **Modelos locais:** um LLM GGUF e/ou um Whisper, com recomendação pelo hardware detectado. Nada vem marcado; para usar só APIs, deixe tudo desmarcado.
   - **Últimos ajustes:** iniciar com o Windows, ativar voz, visão com GPU (~300 MB), pasta do modelo Orion validado e fixar na barra de tarefas.
   - **Instalação:** o instalador baixa os arquivos escolhidos, confere tamanho e SHA-256 e só então grava a configuração local. Só a instalação pede UAC.
3. Abra o Orion pelo Menu Iniciar. O pacote não traz pesos de modelo; o instalador baixa o que você marcou.

Sem release, o instalador só usa o pacote que estiver ao lado dele. Com release, ele baixa o app do GitHub Releases e só aceita arquivos cujo feed tenha assinatura minisign válida ([LEIAME do release](../../Orion_Rust/crates/orion-setup/release/LEIAME.md)).

## Instalação no Mac

**Requisitos:** macOS 11 (Big Sur) ou mais novo, Apple Silicon ou Intel. O `.dmg` do release é universal; o do CI de um PR é só Apple Silicon.

1. Baixe o `Orion-<versão>-macOS.dmg` da página de Releases (ou o artefato `Orion-macOS` do workflow "Compila no macOS").
2. Abra o `.dmg` e arraste o **Orion** para **Aplicativos**.
3. Abra pelo Launchpad ou por Aplicativos. Se o build não for notarizado, o macOS bloqueia a primeira abertura: botão direito no Orion › **Abrir** › **Abrir**.
4. O primeiro uso é o mesmo do Windows. As chaves de API vão para o Keychain do macOS.

No Mac ainda não há voz, IA local, bandeja nem atualização automática; fechar a janela encerra o Orion. A lista completa, e como trazer seus dados do Windows, está em [Migração para a 2.0](migracao.md).

## Primeiros passos

1. **Primeiro uso** (seis etapas, no visual do instalador): sua conta; a senha que abre a conta e o banco; vault e pasta de projetos (opcional); chaves das APIs que você já usa (testadas na hora e guardadas no cofre do Windows); Telegram e backup (opcional); ferramentas e importação do Claude e do Codex. Tudo muda depois em Configurações. O progresso sem segredos fica salvo: fechar no meio e abrir de novo volta à etapa da senha.
2. **Entrar:** usuário e senha. Com o Face ID cadastrado (Configurações › Voz e câmera), a leitura começa pela pílula no topo, ou pela ilha de desktop quando ela está aberta; a senha continua como alternativa. Com o 2FA do Telegram ligado, a janela pede o código depois da senha.
3. **Primeira conversa:** escreva na caixa da tela inicial. Para anexar, use o clipe ou cole uma imagem com Ctrl+V. Quando uma ferramenta pedir aprovação, o cartão aparece no chat com **Aprovar** e **Negar**.
4. **Ligar o que é opt-in:** ferramentas do computador e da web, câmera e captura de tela começam desligadas. Ligue em Configurações › Privacidade e Configurações › Voz e câmera. Ligar o modo autônomo, liberar ferramentas, guardar chave de API e exportar backup pedem a senha de novo.
5. **Fechar não encerra:** o X esconde a janela na bandeja e o Orion continua atendendo atalhos, palavra de ativação e Telegram. **Sair do Orion**, no menu da bandeja, encerra tudo.
