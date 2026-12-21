//! Ajudas do sistema compartilhadas pelo app e pelo primeiro uso (a interface do primeiro uso agora é o
//! crate `orion-onboarding`, em Dioxus): provedores de chave, comandos sem segredos, seletores nativos.

pub const PROVIDERS: &[(&str, &str, &str, &str)] = &[
    ("google", "Google AI Studio", "ORION_KEY_GEMINI", "https://aistudio.google.com/apikey"),
    ("groq", "Groq", "ORION_KEY_GROQ", "https://console.groq.com/keys"),
    ("openrouter", "OpenRouter", "ORION_KEY_OPENROUTER", "https://openrouter.ai/settings/keys"),
    ("nvidia", "NVIDIA NIM", "ORION_KEY_NVIDIA", "https://build.nvidia.com"),
    ("zai", "Z.ai", "ORION_KEY_ZAI", "https://z.ai/manage-apikey/apikey-list"),
    ("bedrock", "Amazon Bedrock", "ORION_KEY_BEDROCK", "https://console.aws.amazon.com/bedrock/home#/api-keys"),
    ("cohere", "Cohere", "ORION_KEY_COHERE", "https://dashboard.cohere.com/api-keys"),
    ("cloudflare", "Cloudflare Workers AI", "ORION_KEY_CLOUDFLARE", "https://dash.cloudflare.com/profile/api-tokens"),
    ("huggingface", "Hugging Face", "ORION_KEY_HUGGINGFACE", "https://huggingface.co/settings/tokens"),
    ("ollama_cloud", "Ollama (nuvem)", "ORION_KEY_OLLAMA_CLOUD", "https://ollama.com/settings/keys"),
    ("vercel", "Vercel AI Gateway", "ORION_KEY_VERCEL", "https://vercel.com/dashboard/ai-gateway"),
    ("pollinations", "Pollinations", "ORION_KEY_POLLINATIONS", "https://enter.pollinations.ai"),
    ("siliconflow", "SiliconFlow", "ORION_KEY_SILICONFLOW", "https://cloud.siliconflow.com/account/ak"),
    ("llm7", "LLM7", "ORION_KEY_LLM7", "https://token.llm7.io"),
    ("ovh", "OVHcloud AI Endpoints", "ORION_KEY_OVH", "https://endpoints.ai.cloud.ovh.net"),
    ("kilo", "Kilo Code", "ORION_KEY_KILO", "https://app.kilo.ai"),
    ("aionlabs", "AionLabs", "ORION_KEY_AIONLABS", "https://aionlabs.ai"),
    ("gonka", "Gonka", "ORION_KEY_GONKA", "https://gonka.ai"),
    ("opencode", "OpenCode Zen", "ORION_KEY_OPENCODE", "https://opencode.ai/zen"),
    ("elevenlabs", "ElevenLabs (voz e transcrição)", "ORION_KEY_ELEVENLABS", "https://elevenlabs.io/app/settings/api-keys"),
    ("assemblyai", "AssemblyAI (transcrição)", "ORION_KEY_ASSEMBLYAI", "https://www.assemblyai.com/dashboard/api-keys"),
    ("deepgram", "Deepgram (transcrição)", "ORION_KEY_DEEPGRAM", "https://console.deepgram.com"),
    ("gladia", "Gladia (transcrição)", "ORION_KEY_GLADIA", "https://app.gladia.io"),
    ("jina", "Jina AI (embeddings e rerank)", "ORION_KEY_JINA", "https://jina.ai/api-dashboard"),
    ("voyage", "Voyage AI (embeddings e rerank)", "ORION_KEY_VOYAGE", "https://dashboard.voyageai.com/api-keys"),
    ("stability", "Stability AI (imagem)", "ORION_KEY_STABILITY", "https://platform.stability.ai/account/keys"),
    ("brave", "Brave Search", "ORION_BRAVE_API_KEY", "https://api.search.brave.com/app/keys"),
];

/// F02.26: política de treino dos provedores. Conferida em 29/10/2026 em fontes de terceiros;
/// confirmar no site oficial do provedor antes de confiar nela. "Não verificado" = sem fonte confiável ainda.
pub const TRAINING_POLICY: &[(&str, &str)] = &[
    ("google", "Plano gratuito: o Google usa os dados para melhorar produtos (documentação oficial). Plano pago: não."),
    ("groq", "A documentação oficial não fala de treino; diz só que não retém por padrão. Não confirmado."),
    ("openrouter", "O OpenRouter só usa seus dados se você ativar. O treino depende do provedor roteado; controle de roteamento não confirmado."),
    ("nvidia", "Não confirmado: não encontrei a política de dados nas páginas oficiais consultadas."),
    ("zai", "Não confirmado: não encontrei a política nas páginas oficiais consultadas."),
    ("brave", "Consultas não são usadas para treino. Resultados dependem do plano."),
];

/// Que seletor nativo abrir (`choose`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    ResourceFile,
    Recovery,
    Vault,
    ImportPath,
    Attachment,
    /// F23.02: extrato bancário (OFX ou CSV).
    Statement,
}

/// Processos de interface não recebem chaves ORION_* ou credenciais do ambiente.
pub fn system_command(program: &str) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    c.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "HOME",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
        "XDG_RUNTIME_DIR",
        "LANG",
        // M10: sem SystemDrive/ProgramData o Windows não expande caminhos do registro como
        // "%SystemDrive%\ProgramData\Microsoft\Windows\Caches" e cria essa pasta literal no diretório de trabalho.
        "SystemDrive",
        "ProgramData",
        "ALLUSERSPROFILE",
        "PUBLIC",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "CommonProgramFiles",
        "USERNAME",
        "COMPUTERNAME",
        "OS",
        "PATHEXT",
        "PROCESSOR_ARCHITECTURE",
        "NUMBER_OF_PROCESSORS",
    ] {
        if let Some(value) = std::env::var_os(key) {
            c.env(key, value);
        }
    }
    // O Orion é app de janela: sem CREATE_NO_WINDOW, cada `reg.exe` (o início com o Windows lido ao abrir
    // as Configurações) piscava um terminal na tela antes da resposta.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Liga ou desliga o início com o Windows (mesma chave Run do instalador); só age se a pessoa mudou a opção.
pub fn autostart()->bool{
    #[cfg(windows)]{let result=system_command("reg.exe").args(["query",r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run","/v","Orion"]).output();result.is_ok_and(|r|r.status.success())}
    #[cfg(not(windows))]{false}
}
pub fn set_autostart(on:bool)->Result<(),String>{
    #[cfg(windows)]{
        let key=r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if !on && !autostart(){return Ok(());}
        let mut c=system_command("reg.exe");
        if on{let exe=std::env::current_exe().map_err(|_|"Não foi possível localizar o Orion.".to_string())?;c.args(["add",key,"/v","Orion","/t","REG_SZ","/d",&format!("\"{}\" --background",exe.display()),"/f"]);}else{c.args(["delete",key,"/v","Orion","/f"]);}
        if c.status().map_err(|_|"Não foi possível configurar o início com o Windows.".to_string())?.success(){Ok(())}else{Err("Não foi possível configurar o início com o Windows.".into())}
    }
    #[cfg(not(windows))]{let _=on;Err("Inicialização automática disponível no Windows.".into())}
}

/// Abre `arquivo[:linha]` no VS Code. O alvo já foi conferido (caminho absoluto de um arquivo que existe) e só tem
/// caracteres seguros de caminho, então não há o que injetar no `cmd`.
pub fn open_in_editor(target: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = system_command("cmd.exe").creation_flags(0x08000000).args(["/C", "code", "-g", target]).spawn();
    }
    #[cfg(not(windows))]
    let _ = system_command("code").args(["-g", target]).spawn();
}

pub fn open_link(url: &str) {
    #[cfg(windows)]
    let _ = system_command("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "linux")]
    let _ = system_command("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = system_command("open").arg(url).spawn();
}

/// Pergunta sim ou não numa janela do sistema. Fora do Windows, ou se a janela não abrir, é "não":
/// a ação que precisa da sua confirmação nunca segue por padrão.
pub fn confirm(text: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let text = text.replace('\'', "''");
        let script = format!("Add-Type -AssemblyName System.Windows.Forms; $r=[System.Windows.Forms.MessageBox]::Show('{text}','Orion','YesNo','Warning'); [Console]::Write($r)");
        system_command("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-STA", "-Command", &script])
            .output()
            .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "Yes")
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        false
    }
}

/// Aviso nativo com um botão OK (fora do Windows vai só para o terminal).
pub fn alert(text: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let text = text.replace('\'', "''");
        let script = format!("Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.MessageBox]::Show('{text}','Orion','OK','Warning') | Out-Null");
        let _ = system_command("powershell.exe").creation_flags(0x08000000).args(["-NoProfile", "-STA", "-Command", &script]).output();
    }
    #[cfg(not(windows))]
    eprintln!("{text}");
}

pub fn choose(field: Field) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = if field == Field::ResourceFile {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='Arquivos (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
        } else if field == Field::Attachment {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='Anexar documento ao chat'; $d.Filter='Documentos (*.txt;*.md;*.pdf;*.png;*.jpg;*.webp;*.mp3;*.wav;*.m4a;*.ogg;*.opus;*.flac;*.webm)|*.txt;*.md;*.pdf;*.png;*.jpg;*.jpeg;*.webp;*.wav;*.mp3;*.m4a;*.ogg;*.opus;*.flac;*.webm'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
        } else if field == Field::Statement {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='Importar extrato'; $d.Filter='Extratos (*.ofx;*.csv;*.txt)|*.ofx;*.csv;*.txt'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
        } else if field == Field::ImportPath {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='Exports e plugins (*.json;*.jsonl;*.zip;*.toml)|*.json;*.jsonl;*.zip;*.toml'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
        } else if field == Field::Recovery {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.SaveFileDialog; $d.Title='Salvar recuperação do Orion'; $d.Filter='Arquivo de texto (*.txt)|*.txt'; $d.FileName='Orion-recuperacao.txt'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
        } else {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description='Escolha uma pasta para o Orion'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.SelectedPath)}"
        };
        let script = ["Anexar documento ao chat", "Documentos", "Salvar recuperação do Orion", "Arquivo de texto", "Escolha uma pasta para o Orion", "Exports e plugins"].iter().fold(script.to_string(), |script, label| script.replace(label, crate::i18n::text(label)));
        let output = system_command("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-STA", "-Command", &script])
            .output()
            .map_err(|_| "Não foi possível abrir o seletor; digite o caminho completo.".to_string())?;
        if !output.status.success() {
            return Err("Não foi possível abrir o seletor; digite o caminho completo.".into());
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().trim_start_matches('\u{feff}').to_string();
        Ok(if path.is_empty() { None } else { Some(path) })
    }
    #[cfg(not(windows))]
    {
        let _ = field;
        Err("Digite o caminho completo. O seletor nativo está disponível no Windows.".into())
    }
}
