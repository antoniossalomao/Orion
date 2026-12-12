//! Estado do primeiro uso, sem dependência de interface. Rascunhos com senhas vivem só em memória e
//! não entram em Debug (REGRAS.md: segredos nunca em log).
use serde_json::{json, Value};
use std::collections::BTreeMap;
use zeroize::Zeroize;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    ResourceFile,
    User,
    Name,
    Language,
    Password,
    Confirmation,
    Recovery,
    Vault,
    Projects,
    Backup,
    TelegramUsers,
    DriveClient,
    DriveSecret,
    ImportPath,
    Attachment,
    ImportKind,
    ImportSource,
    ImportProject,
    Secret(&'static str),
}

/// Etapas do assistente: conta, segurança, notas, chaves, Telegram e backup, importações.

/// Etapas do assistente: conta, segurança, notas, chaves, Telegram e backup, importações.
pub const STEPS: usize = 6;

pub struct Form {
    pub authorize_tools: bool,
    pub step: usize,
    /// Código de recuperação mostrado uma vez, depois do envio; vive só em memória.
    pub code: Option<String>,
    pub warnings: usize,
    pub user: String,
    pub name: String,
    pub language: String,
    pub password: String,
    pub confirmation: String,
    pub recovery: String,
    pub vault: String,
    pub projects: String,
    pub backup: String,
    pub telegram_users: String,
    pub drive_client: String,
    pub drive_secret: String,
    pub drive_connected: bool,
    pub import_path: String,
    pub import_kind: String,
    pub import_source: String,
    pub import_project: String,
    pub imports: Vec<Value>,
    pub detected: Vec<Value>,
    pub encrypted: bool,
    pub hello: bool,
    pub autostart: bool,
    pub autostart0: bool,
    pub hello_available: bool,
    pub cipher_available: bool,
    pub telegram_2fa: bool,
    pub secrets: BTreeMap<String, String>,
    pub busy: bool,
    pub error: String,
    pub testing: Option<&'static str>,
    pub tests: BTreeMap<String, String>,
}
impl std::fmt::Debug for Form {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PrimeiroUso([segredos ocultos])")
    }
}
impl Drop for Form {
    fn drop(&mut self) {
        self.drive_secret.zeroize();
        if let Some(c) = self.code.as_mut() {
            c.zeroize();
        }
        self.password.zeroize();
        self.confirmation.zeroize();
        for s in self.secrets.values_mut() {
            s.zeroize();
        }
    }
}
impl Form {
    fn draft_path() -> Option<std::path::PathBuf> {
        // Com a pasta de dados isolada o rascunho fica nela: não vaza para o perfil real.
        if let Some(dir) = std::env::var_os("ORION_DATA_DIR").filter(|d| !d.is_empty()) {
            return Some(std::path::PathBuf::from(dir).join("primeiro-uso.json"));
        }
        let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
        Some(std::path::PathBuf::from(base).join("Orion").join("primeiro-uso.json"))
    }

    pub fn save_draft(&self) {
        let Some(path) = Self::draft_path() else { return };
        let body = json!({
            "step": self.step, "user": self.user, "name": self.name, "language": self.language,
            "vault": self.vault, "projects": self.projects, "backup": self.backup,
            "telegram_users": self.telegram_users, "telegram_2fa": self.telegram_2fa,
            "encrypted": self.encrypted, "hello": self.hello, "autostart": self.autostart,
            "authorize_tools": self.authorize_tools, "drive_client": self.drive_client,
            "import_path": self.import_path, "import_kind": self.import_kind, "import_source": self.import_source,
            "import_project": self.import_project, "imports": self.imports,
        });
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, body.to_string());
    }

    /// Retoma o rascunho salvo. A senha não fica salva, então quem já tinha passado dela volta à etapa
    /// da senha com o resto preenchido. Devolve `true` se havia rascunho.
    pub fn restore_draft(&mut self) -> bool {
        let Some(v) = Self::draft_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return false };
        let text = |k: &str| v[k].as_str().map(str::to_string);
        for (k, slot) in [("user", &mut self.user), ("name", &mut self.name), ("language", &mut self.language), ("vault", &mut self.vault), ("projects", &mut self.projects), ("backup", &mut self.backup), ("telegram_users", &mut self.telegram_users), ("drive_client", &mut self.drive_client), ("import_path", &mut self.import_path), ("import_kind", &mut self.import_kind), ("import_source", &mut self.import_source), ("import_project", &mut self.import_project)] {
            if let Some(t) = text(k) {
                *slot = t;
            }
        }
        for (k, slot) in [("telegram_2fa", &mut self.telegram_2fa), ("encrypted", &mut self.encrypted), ("hello", &mut self.hello), ("autostart", &mut self.autostart), ("authorize_tools", &mut self.authorize_tools)] {
            if let Some(b) = v[k].as_bool() {
                *slot = b;
            }
        }
        self.hello &= self.hello_available;
        if let Some(list) = v["imports"].as_array() {
            self.imports = list.clone();
        }
        let step = v["step"].as_u64().unwrap_or(0) as usize;
        self.step = step.min(1);
        if step > 1 {
            self.error = "Retomamos de onde você parou. Por segurança a senha não fica salva: digite de novo.".into();
        }
        true
    }

    pub fn clear_draft() {
        if let Some(p) = Self::draft_path() {
            let _ = std::fs::remove_file(p);
        }
    }

    pub fn new(v: Value) -> Self {
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Self {
            authorize_tools: false,
            step: 0,
            code: None,
            warnings: 0,
            user: text("user"),
            name: String::new(),
            language: "pt-BR".into(),
            password: String::new(),
            confirmation: String::new(),
            recovery: text("recovery"),
            vault: text("vault"),
            projects: String::new(),
            backup: text("backup"),
            telegram_users: String::new(),
            drive_client: text("google_client_id"),
            drive_secret: String::new(),
            drive_connected: false,
            import_path: String::new(),
            import_kind: "history".into(),
            import_source: "Claude".into(),
            import_project: "Orion".into(),
            imports: vec![],
            detected: v["detected"].as_array().cloned().unwrap_or_default(),
            encrypted: true,
            hello: false,
            autostart: v["autostart"] == true,
            autostart0: v["autostart"] == true,
            hello_available: v["hello_available"] == true,
            cipher_available: v["encrypted_available"] == true,
            telegram_2fa: false,
            secrets: BTreeMap::new(),
            busy: false,
            error: String::new(),
            testing: None,
            tests: BTreeMap::new(),
        }
    }
    pub fn get(&self, f: Field) -> &str {
        match f {
            Field::User => &self.user,
            Field::Name => &self.name,
            Field::Language => &self.language,
            Field::Password => &self.password,
            Field::Confirmation => &self.confirmation,
            Field::Recovery => &self.recovery,
            Field::Vault => &self.vault,
            Field::Projects => &self.projects,
            Field::Backup => &self.backup,
            Field::TelegramUsers => &self.telegram_users,
            Field::DriveClient => &self.drive_client,
            Field::DriveSecret => &self.drive_secret,
            Field::Attachment | Field::ResourceFile => "",
            Field::ImportPath => &self.import_path,
            Field::ImportKind => &self.import_kind,
            Field::ImportSource => &self.import_source,
            Field::ImportProject => &self.import_project,
            Field::Secret(k) => self.secrets.get(k).map(String::as_str).unwrap_or(""),
        }
    }
    pub fn input(&mut self, f: Field, s: String) {
        self.error.clear();
        let slot = match f {
            Field::User => &mut self.user,
            Field::Name => &mut self.name,
            Field::Language => &mut self.language,
            Field::Password => &mut self.password,
            Field::Confirmation => &mut self.confirmation,
            Field::Recovery => &mut self.recovery,
            Field::Vault => &mut self.vault,
            Field::Projects => &mut self.projects,
            Field::Backup => &mut self.backup,
            Field::TelegramUsers => &mut self.telegram_users,
            Field::DriveClient => &mut self.drive_client,
            Field::DriveSecret => &mut self.drive_secret,
            Field::Attachment | Field::ResourceFile => return,
            Field::ImportPath => &mut self.import_path,
            Field::ImportKind => &mut self.import_kind,
            Field::ImportSource => &mut self.import_source,
            Field::ImportProject => &mut self.import_project,
            Field::Secret(k) => {
                self.tests.remove(k);
                self.secrets.entry(k.into()).or_default()
            }
        };
        slot.zeroize();
        *slot = s;
    }
    /// Valida só a etapa pedida; o envio final confere todas.
    pub fn validate_step(&self, step: usize) -> Result<(), String> {
        match step {
            0 if self.user.trim().is_empty() || self.name.trim().is_empty() => {
                Err("Preencha o usuário e como o Orion deve chamar você".into())
            }
            1 if !(12..=256).contains(&self.password.chars().count()) => Err("Use uma senha de 12 a 256 caracteres".into()),
            1 if self.password != self.confirmation => Err("As senhas não coincidem".into()),
            1 if self.encrypted && !self.cipher_available => {
                Err("Esta versão não inclui cifra do banco. Instale o pacote completo ou desmarque a opção explicitamente.".into())
            }
            2 => check_folder(Folder::Vault, &self.vault).and_then(|()| check_folder(Folder::Projects, &self.projects)),
            4 if check_folder(Folder::Backup, &self.backup).is_err() => check_folder(Folder::Backup, &self.backup),
            4 if self.telegram_2fa
                && (self.telegram_users.trim().is_empty() || self.get(Field::Secret("ORION_TELEGRAM_TOKEN")).is_empty()) =>
            {
                Err("Para usar 2FA, preencha o token do bot e seu ID do Telegram".into())
            }
            _ => Ok(()),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        (0..STEPS).try_for_each(|s| self.validate_step(s))
    }
    pub fn take_request(&mut self) -> Value {
        // Preserva o rascunho em memória se a gravação falhar. Drop limpa os segredos após concluir/cancelar.
        json!({"user":self.user,"name":self.name,"language":self.language,"password":self.password,"confirmation":self.confirmation,"encrypted":self.encrypted,"hello":self.hello,"recovery":self.recovery,"vault":self.vault,"projects":self.projects,"backup":self.backup,"telegram_users":self.telegram_users,"telegram_2fa":self.telegram_2fa,"drive_backup":self.drive_connected,"secrets":self.secrets,"imports":self.imports,"authorize_tools":self.authorize_tools})
    }
}

/// A9: pasta opcional do onboarding. Vazia passa; preenchida precisa de caminho completo, sem
/// caracteres que o Windows recusa (`< > " | ? *`, `:` fora da unidade), numa unidade que existe e,
/// quando a pasta é obrigatória (vault e projetos), já criada (a mesma regra do núcleo no envio final).
/// As mensagens são fixas por pasta para a tradução (Fluent) cobrir o texto inteiro.

#[derive(Clone, Copy)]
enum Folder {
    Vault,
    Projects,
    Backup,
}

impl Folder {
    /// [caminho relativo, caracteres inválidos, unidade inexistente, pasta inexistente]
    fn messages(self) -> [&'static str; 4] {
        match self {
            Folder::Vault => ["Use o caminho completo da pasta do vault", "O caminho da pasta do vault tem caracteres inválidos (< > \" | ? * :)", "A unidade da pasta do vault não existe", "A pasta do vault não existe; crie-a antes ou escolha outra"],
            Folder::Projects => ["Use o caminho completo da pasta dos projetos", "O caminho da pasta dos projetos tem caracteres inválidos (< > \" | ? * :)", "A unidade da pasta dos projetos não existe", "A pasta dos projetos não existe; crie-a antes ou escolha outra"],
            Folder::Backup => ["Use o caminho completo da pasta das cópias", "O caminho da pasta das cópias tem caracteres inválidos (< > \" | ? * :)", "A unidade da pasta das cópias não existe", ""],
        }
    }
}

fn check_folder(folder: Folder, value: &str) -> Result<(), String> {
    let [relative, invalid, no_drive, missing] = folder.messages();
    let v = value.trim();
    if v.is_empty() {
        return Ok(());
    }
    let p = std::path::Path::new(v);
    if !p.is_absolute() {
        return Err(relative.into());
    }
    let rest = if cfg!(windows) && v.get(1..2) == Some(":") { &v[2..] } else { v };
    if rest.chars().any(|c| c.is_control() || (cfg!(windows) && matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | ':'))) {
        return Err(invalid.into());
    }
    if let Some(root) = p.ancestors().last() {
        if !root.exists() {
            return Err(no_drive.into());
        }
    }
    if !missing.is_empty() && !p.is_dir() {
        return Err(missing.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cifra_e_optins_tem_padrao_conservador() {
        let f = Form::new(json!({}));
        assert!(f.encrypted);
        assert!(!f.telegram_2fa);
        assert!(f.secrets.is_empty());
    }
    #[test]
    fn formulario_nao_envia_senhas_divergentes() {
        let mut f = Form::new(json!({"encrypted_available":true}));
        f.user = "antonio".into();
        f.name = "Antônio".into();
        f.password = "senha-forte-de-teste".into();
        f.recovery = "arquivo".into();
        assert!(f.validate().is_err());
        f.confirmation = f.password.clone();
        assert!(f.validate().is_ok());
        let v = f.take_request();
        assert_eq!(f.password, "senha-forte-de-teste");
        assert_eq!(v["name"], "Antônio");
    }
    #[test]
    fn etapas_validam_na_ordem_e_o_envio_confere_tudo() {
        let mut f = Form::new(json!({"encrypted_available":true}));
        assert!(f.validate_step(0).is_err());
        f.user = "antonio".into();
        f.name = "Antônio".into();
        assert!(f.validate_step(0).is_ok());
        f.password = "senha-forte-de-teste".into();
        f.confirmation = "outra-senha-de-teste".into();
        assert!(f.validate_step(1).is_err());
        f.confirmation = f.password.clone();
        assert!(f.validate().is_ok());
        f.telegram_2fa = true;
        assert!(f.validate_step(4).is_err());
    }
    #[test]
    fn debug_nunca_mostra_chave() {
        let mut f = Form::new(json!({}));
        f.input(Field::Password, "segredo-teste".into());
        assert!(!format!("{f:?}").contains("segredo-teste"));
    }
}

