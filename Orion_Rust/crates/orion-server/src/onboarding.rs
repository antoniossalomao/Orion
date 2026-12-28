//! Primeiro uso exclusivamente pela ligação nativa, antes de ligar agentes/jobs/canais.
//! REGRAS.md: aprovação só por canal autenticado; segredos nunca em log, audit ou processo filho.
use orion_core::{
    auth::{AuthService, SENHA_MAX, SENHA_MIN},
    config::Settings,
    dbkey,
    onboarding::{Profile, FILE},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
};

pub static BACKUP_KEY: parking_lot::Mutex<Option<dbkey::MasterKey>> = parking_lot::Mutex::new(None);

const PENDING: &str = "onboarding.pending.json";

/// Ausência de marcador nunca permite sobrescrever uma instalação existente.
pub fn needed(s: &Settings) -> anyhow::Result<bool> {
    if Profile::load(&s.data_dir)?.is_some() {
        return Ok(false);
    }
    if s.data_dir.join(PENDING).exists() {
        return Ok(true);
    }
    Ok(!s.db_path().exists() && !s.auth_db_path().exists() && !orion_core::dbopen::key_path(&s.db_path()).exists())
}

pub fn defaults(s: &Settings) -> Value {
    let vault = s.vault_dir.clone().or_else(orion_vault::detector::detect_vault_path);
    json!({"user":s.auth_user,"vault":vault,"encrypted_available":cfg!(feature="sqlcipher"),"hello_available":crate::onboarding_hello::available(),"backup":s.data_dir.join("backups"),"recovery":"","autostart":autostart_on(),"detected":crate::onboarding_imports::detected(),"google_client_id":std::env::var("ORION_GOOGLE_CLIENT_ID").unwrap_or_default()})
}

/// O instalador já pode ter ligado o início automático; o onboarding só mostra o estado atual.
fn autostart_on() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        orion_client::onboarding::system_command("reg.exe")
            .creation_flags(0x08000000)
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "Orion"])
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    false
}

#[derive(Deserialize)]
pub struct Setup {
    #[serde(default)]
    pub authorize_tools: bool,
    pub user: String,
    pub name: String,
    pub language: String,
    pub password: String,
    pub confirmation: String,
    pub encrypted: bool,
    #[serde(default)]
    pub recovery: String,
    pub vault: String,
    pub projects: String,
    pub backup: String,
    #[serde(default)]
    pub telegram_users: String,
    #[serde(default)]
    pub telegram_2fa: bool,
    #[serde(default)]
    pub drive_backup: bool,
    #[serde(default)]
    pub hello: bool,
    #[serde(default)]
    pub imports: Vec<Value>,
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    /// F10.23: pastas confiáveis e bloqueadas escolhidas na etapa de notas.
    #[serde(default)]
    pub trusted: Vec<String>,
    #[serde(default)]
    pub blocked: Vec<String>,
}
impl Drop for Setup {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.password.zeroize();
        self.confirmation.zeroize();
        for value in self.secrets.values_mut() {
            value.zeroize();
        }
    }
}

pub(crate) const SECRET_NAMES: &[&str] = &[
    "ORION_KEY_GEMINI",
    "ORION_KEY_GROQ",
    "ORION_KEY_OPENROUTER",
    "ORION_KEY_NVIDIA",
    "ORION_KEY_ZAI",
    "ORION_KEY_BEDROCK",
    "ORION_KEY_COHERE",
    "ORION_KEY_CLOUDFLARE",
    "ORION_KEY_HUGGINGFACE",
    "ORION_KEY_OLLAMA_CLOUD",
    "ORION_KEY_VERCEL",
    "ORION_KEY_POLLINATIONS",
    "ORION_KEY_SILICONFLOW",
    "ORION_KEY_LLM7",
    "ORION_KEY_OVH",
    "ORION_KEY_KILO",
    "ORION_KEY_AIONLABS",
    "ORION_KEY_GONKA",
    "ORION_KEY_OPENCODE",
    "ORION_KEY_ELEVENLABS",
    "ORION_KEY_ASSEMBLYAI",
    "ORION_KEY_DEEPGRAM",
    "ORION_KEY_GLADIA",
    "ORION_KEY_JINA",
    "ORION_KEY_VOYAGE",
    "ORION_KEY_STABILITY",
    // endereços que dependem de conta, região ou broker (não são segredos de verdade, mas ficam no cofre)
    "ORION_CLOUDFLARE_ACCOUNT_ID",
    "ORION_BEDROCK_REGION",
    "ORION_GONKA_URL",
    "ORION_BRAVE_API_KEY",
    "ORION_TELEGRAM_TOKEN",
    "ORION_GITHUB_TOKEN",
    // chave só da voz (Gemini TTS); nunca usada pelo chat
    "ORION_VOZ_GEMINI_KEY",
];

fn optional(s: &str) -> Option<PathBuf> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s.trim().into())
    }
}

impl Setup {
    fn recovery_file(&self) -> Option<PathBuf> {
        optional(&self.recovery)
    }
    /// F10.23: as mesmas regras de Configurações › Permissões › Pastas (`janela_cfg::validar_pasta`):
    /// nada de raiz de disco, da pasta pessoal inteira, de pasta do sistema ou da pasta de dados como
    /// confiável, e confiável dentro de bloqueada é recusada. Bloqueadas primeiro, que é o lado seguro.
    fn folders(&self, data: &Path) -> anyhow::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
        use crate::janela_cfg::{validar_pasta, Lista};
        anyhow::ensure!(self.trusted.len() <= 50 && self.blocked.len() <= 50, "cada lista de pastas aceita até 50 pastas");
        let home = orion_core::downloads::dirs_home();
        let mut saved = json!({"extra_safe_roots": [], "blocked_roots": []});
        for (lista, campo, itens) in [(Lista::Bloqueadas, "blocked_roots", &self.blocked), (Lista::Confiaveis, "extra_safe_roots", &self.trusted)] {
            for pasta in itens {
                let ok = validar_pasta(pasta, lista, &saved, &home, data).map_err(|e| anyhow::anyhow!("{pasta}: {e}"))?;
                saved[campo].as_array_mut().expect("lista").push(json!(ok));
            }
        }
        let lista = |campo: &str| saved[campo].as_array().map(|a| a.iter().filter_map(Value::as_str).map(PathBuf::from).collect()).unwrap_or_default();
        Ok((lista("extra_safe_roots"), lista("blocked_roots")))
    }
    fn profile(&self, data: &Path) -> anyhow::Result<Profile> {
        anyhow::ensure!(self.password == self.confirmation, "as senhas não coincidem");
        anyhow::ensure!(
            (SENHA_MIN..=SENHA_MAX).contains(&self.password.chars().count()),
            "a senha precisa ter entre {SENHA_MIN} e {SENHA_MAX} caracteres"
        );
        anyhow::ensure!(
            !self.encrypted || cfg!(feature = "sqlcipher"),
            "esta versão não tem SQLCipher; instale o pacote com cifra ou desmarque a opção explicitamente"
        );
        // O arquivo é opcional: o código sempre aparece na tela ao final.
        if let Some(file) = self.recovery_file() {
            anyhow::ensure!(
                file.is_absolute() && file.file_name().is_some(),
                "escolha um arquivo de recuperação com caminho completo"
            );
            anyhow::ensure!(!file.exists(), "o arquivo de recuperação já existe; escolha outro nome para preservar o anterior");
            anyhow::ensure!(file.parent().is_some_and(Path::is_dir), "a pasta do arquivo de recuperação não existe");
        }
        for (name, value) in &self.secrets {
            anyhow::ensure!(
                SECRET_NAMES.contains(&name.as_str()) && value.len() <= 16384 && !value.contains(['\r', '\n']),
                "chave de integração inválida"
            );
        }
        let (trusted, blocked) = self.folders(data)?;
        let ids: Result<Vec<i64>, _> = self.telegram_users.split([',', ';', ' ']).filter(|s| !s.is_empty()).map(str::parse).collect();
        let p = Profile {
            version: 1,
            user: self.user.trim().into(),
            name: self.name.trim().into(),
            language: self.language.clone(),
            vault: optional(&self.vault),
            projects: optional(&self.projects),
            backup: optional(&self.backup),
            telegram_users: ids.map_err(|_| anyhow::anyhow!("IDs do Telegram inválidos"))?,
            telegram_2fa: self.telegram_2fa,
            drive_backup: self.drive_backup,
            hello: self.hello,
            trusted,
            blocked,
        };
        p.validate()?;
        // A recuperação nunca fica ao lado do que ela protege (dados, chave, backups, vault e projetos).
        if let Some(file) = self.recovery_file() {
            let parent = file.parent().ok_or_else(|| anyhow::anyhow!("pasta de recuperação inválida"))?.canonicalize()?;
            let mut protegidas = vec![data.to_path_buf()];
            protegidas.extend([p.backup.clone(), p.vault.clone(), p.projects.clone()].into_iter().flatten());
            for folder in protegidas.iter().filter_map(|f| f.canonicalize().ok()) {
                anyhow::ensure!(
                    !parent.starts_with(&folder),
                    "guarde o código de recuperação fora da pasta de dados, dos backups, do vault e dos projetos (num pen drive ou outro disco)"
                );
            }
        }
        anyhow::ensure!(
            !self.drive_backup || orion_ai::secrets::get_secret("ORION_DRIVE_OAUTH").is_some(),
            "conecte o Google Drive antes de ativar o backup remoto"
        );
        anyhow::ensure!(
            !p.telegram_2fa || self.secrets.get("ORION_TELEGRAM_TOKEN").is_some_and(|v| !v.is_empty()) || orion_ai::secrets::get_secret("ORION_TELEGRAM_TOKEN").is_some(),
            "o 2FA precisa do token do bot e de um ID autorizado"
        );
        Ok(p)
    }
}

pub(crate) fn create_file(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

/// Só prepara arquivos numa pasta privada; marcador de conclusão é publicado por último.
/// Falha durante promoção deixa um diário que permite concluir sem substituir dados existentes.
pub fn finish(s: &Settings, request: Value) -> anyhow::Result<Value> {
    anyhow::ensure!(needed(s)?, "o primeiro uso já foi concluído ou esta instalação já tem dados");
    if s.data_dir.join(PENDING).exists() {
        return resume(s);
    }
    let form: Setup = serde_json::from_value(request).map_err(|_| anyhow::anyhow!("formulário de primeiro uso inválido"))?;
    let profile = form.profile(&s.data_dir)?;
    anyhow::ensure!(form.imports.len() <= 32, "importe no máximo 32 arquivos nesta abertura");
    for import in &form.imports {
        let preview = crate::onboarding_imports::preview(import)?;
        anyhow::ensure!(preview["digest"] == import["digest"], "arquivo alterado; confira a prévia novamente");
    }

    if form.hello {
        crate::onboarding_hello::verify().map_err(anyhow::Error::msg)?;
    }
    if let Some(path) = &profile.backup {
        std::fs::create_dir_all(path)?;
    }
    anyhow::ensure!(
        !s.db_path().exists() && !s.auth_db_path().exists(),
        "instalação já existente; nenhuma credencial foi substituída"
    );
    std::fs::create_dir_all(&s.data_dir)?;
    let stage = tempfile::Builder::new().prefix("onboarding-").tempdir_in(&s.data_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(stage.path(), std::fs::Permissions::from_mode(0o700))?;
    }
    let keys = dbkey::create(&form.password, dbkey::Kdf::PLENO)?;
    let key_name = if form.encrypted { dbkey::KEY_FILE } else { "orion-recovery.key" };
    keys.file.save(&stage.path().join(key_name))?;
    {
        let auth = AuthService::open(&stage.path().join("auth.db"), &profile.user, s.session_ttl_h as f64 * 3600.0)?;
        auth.set_password(&form.password)?;
    }
    {
        #[cfg(feature = "sqlcipher")]
        let store = if form.encrypted {
            orion_store::Store::open_encrypted(&stage.path().join("orion.db"), &keys.master, None, orion_policy::wall_clock())?
        } else {
            orion_store::Store::open(&stage.path().join("orion.db"))?
        };
        #[cfg(not(feature = "sqlcipher"))]
        let store = orion_store::Store::open(stage.path().join("orion.db"))?;
        store.conn().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    }
    create_file(&stage.path().join(FILE), &serde_json::to_vec_pretty(&profile)?)?;
    let permissions = if form.authorize_tools { orion_core::tool_permissions::ToolPermissions::all() } else { Default::default() };
    permissions.save(stage.path())?;
    let mut extra = vec![];
    for import in &form.imports {
        extra.extend(crate::onboarding_imports::prepare(import, stage.path(), profile.vault.as_deref())?);
    }
    extra.sort();
    extra.dedup();
    let mut files = vec!["auth.db".to_string(), "orion.db".to_string(), key_name.to_string(), orion_core::tool_permissions::FILE.into()];
    files.extend(extra);
    files.push(FILE.into());
    let recovery = zeroize::Zeroizing::new(format!(
        "ORION — RECUPERAÇÃO\nUsuário: {}\nCódigo: {}\n\nGuarde este arquivo fora do computador. Nunca envie o código a outra pessoa.\n",
        profile.user, *keys.recovery_code
    ));
    if let Some(file) = form.recovery_file() {
        create_file(&file, recovery.as_bytes())?;
    }
    let journal = json!({"stage":stage.path(),"files":files});
    create_file(&s.data_dir.join(PENDING), &serde_json::to_vec(&journal)?)?;
    // A pasta passa a pertencer ao diário; uma interrupção não apaga a preparação.
    let _path = stage.keep();
    let done = resume(s)?;
    // Segredos entram no cofre só depois do commit e nunca sobrescrevem um que já exista.
    let mut avisos: Vec<String> = vec![];
    for (key, value) in &form.secrets {
        if value.is_empty() {
            continue;
        }
        if orion_ai::secrets::get_secret(key).is_some() {
            avisos.push(format!("{key}: já havia uma chave no cofre; mantida"));
        } else if orion_ai::secrets::set_secret(key, value).is_err() {
            avisos.push(format!("{key}: não foi possível salvar no cofre; cadastre depois em Configurações"));
        }
    }
    if form.hello {
        let secret = zeroize::Zeroizing::new(json!({"user":profile.user,"password":form.password}).to_string());
        if orion_ai::secrets::set_secret("ORION_HELLO_LOGIN", &secret).is_err() {
            avisos.push("Windows Hello: não foi possível guardar a credencial; entre com a senha".into());
        }
    }
    Ok(json!({"configured":done["configured"],"warnings":avisos,"recovery_code":&*keys.recovery_code}))
}

fn resume(s: &Settings) -> anyhow::Result<Value> {
    let journal: Value = serde_json::from_slice(&std::fs::read(s.data_dir.join(PENDING))?)?;
    let stage = PathBuf::from(journal["stage"].as_str().ok_or_else(|| anyhow::anyhow!("diário de primeiro uso inválido"))?);
    anyhow::ensure!(
        stage.parent() == Some(s.data_dir.as_path()) && stage.file_name().is_some_and(|n| n.to_string_lossy().starts_with("onboarding-")),
        "pasta de preparação inválida"
    );
    let files = journal["files"].as_array().ok_or_else(|| anyhow::anyhow!("diário de primeiro uso inválido"))?;
    for name in files {
        let name = name.as_str().ok_or_else(|| anyhow::anyhow!("arquivo de preparação inválido"))?;
        anyhow::ensure!(
            ["auth.db", "orion.db", "orion.key", "orion-recovery.key", "extensions", "mcp-importado.json", FILE, orion_core::tool_permissions::FILE].contains(&name),
            "arquivo de preparação inválido"
        );
        let (from, to) = (stage.join(name), s.data_dir.join(name));
        if from.exists() {
            anyhow::ensure!(!to.exists(), "arquivo de destino já existe; preserve os dados e verifique a preparação");
            std::fs::rename(from, to)?;
        } else {
            anyhow::ensure!(to.exists(), "arquivo de preparação ausente");
        }
    }
    anyhow::ensure!(Profile::load(&s.data_dir)?.is_some(), "perfil ainda incompleto");
    std::fs::remove_file(s.data_dir.join(PENDING))?;
    let _ = std::fs::remove_dir(stage);
    Ok(json!({"configured":true}))
}

/// Testes só consultam endpoints oficiais; não geram texto, não ativam ferramentas e não logam chaves.
pub async fn test_connection(body: Value) -> Result<Value, String> {
    if body["provider"] == "import" {
        return crate::onboarding_imports::preview(&body).map_err(|e| e.to_string());
    }
    if body["provider"] == "drive" {
        return crate::onboarding_drive::connect(body).await.map_err(|e| e.to_string());
    }
    let provider = body["provider"].as_str().unwrap_or("");
    let key = zeroize::Zeroizing::new(body["key"].as_str().unwrap_or("").to_string());
    if key.is_empty() || key.len() > 16384 || key.contains(['\r', '\n']) {
        return Err("informe uma chave válida".into());
    }
    orion_ai::rede::exigir_online("o teste da chave").map_err(|e| e.to_string())?; // F27.02
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "não foi possível iniciar a conexão")?;
    let req = match provider {
        "google" => client.get("https://generativelanguage.googleapis.com/v1beta/models").header("x-goog-api-key", &*key),
        "openrouter" => client.get("https://openrouter.ai/api/v1/key").bearer_auth(&*key),
        "cloudflare" => client.get("https://api.cloudflare.com/client/v4/user/tokens/verify").bearer_auth(&*key),
        // serviços de voz, embeddings e imagem: só uma consulta barata de conta ou um texto mínimo
        "elevenlabs" => client.get("https://api.elevenlabs.io/v1/user").header("xi-api-key", &*key),
        "assemblyai" => client.get("https://api.assemblyai.com/v2/transcript?limit=1").header("authorization", &*key),
        "deepgram" => client.get("https://api.deepgram.com/v1/auth/token").header("authorization", format!("Token {}", *key)),
        "gladia" => client.get("https://api.gladia.io/v2/pre-recorded?limit=1").header("x-gladia-key", &*key),
        "stability" => client.get("https://api.stability.ai/v1/user/account").bearer_auth(&*key),
        "jina" => client.post("https://api.jina.ai/v1/embeddings").bearer_auth(&*key).json(&json!({"model": "jina-embeddings-v3", "task": "retrieval.query", "dimensions": 64, "input": ["ok"]})),
        "voyage" => client.post("https://api.voyageai.com/v1/embeddings").bearer_auth(&*key).json(&json!({"model": "voyage-3.5", "input": ["ok"], "output_dimension": 256})),
        "brave" => client
            .get("https://api.search.brave.com/res/v1/web/search")
            .query(&[("q", "Orion"), ("count", "1")])
            .header("X-Subscription-Token", &*key),
        "telegram" => {
            if !key.chars().all(|c| c.is_ascii_alphanumeric() || ":_-".contains(c)) {
                return Err("token do bot inválido".into());
            }
            client.get(format!("https://api.telegram.org/bot{}/getMe", *key))
        }
        // provedores de chat do catálogo: lista de modelos no formato da OpenAI
        outro => {
            let Some(c) = orion_ai::provedores::catalogado(outro) else { return Err("integração desconhecida".into()) };
            let base = orion_ai::provedores::resolver(c.base_url);
            if base.contains('{') || !base.starts_with("https://") {
                return Err("falta o endereço deste provedor (conta, região ou broker) no .env".into());
            }
            client.get(format!("{}/models", base.trim_end_matches('/'))).bearer_auth(&*key)
        }
    };
    let resp = req.send().await.map_err(|_| "não foi possível conectar; confira a rede e tente novamente")?;
    if !resp.status().is_success() {
        return Err(format!("a conexão foi recusada (HTTP {}); confira a chave e as permissões", resp.status().as_u16()));
    }
    Ok(json!({"ok":true}))
}

/// A senha abre a chave de backup também quando a pessoa desmarca a cifra do banco.
pub fn unlock(s: &Settings, password: &str) -> anyhow::Result<()> {
    if Profile::load(&s.data_dir)?.is_some() {
        let path = if orion_core::dbopen::is_encrypted(&s.db_path()) {
            s.data_dir.join(dbkey::KEY_FILE)
        } else {
            s.data_dir.join("orion-recovery.key")
        };
        let key = dbkey::KeyFile::load(&path)?.unlock_password(password)?;
        *BACKUP_KEY.lock() = Some(key);
    }
    if orion_core::dbopen::is_encrypted(&s.db_path()) {
        orion_core::dbopen::unlock_with_password(&s.db_path(), password)?;
    } else if login_protegido(s) {
        // banco em claro: a senha de login é a única barreira, então precisa conferir
        let auth = AuthService::open(&s.auth_db_path(), &s.auth_user, 3600.0)?;
        anyhow::ensure!(auth.check_password(password), "senha incorreta");
    }
    Ok(())
}

/// Existe senha de login gravada? Mesmo sem `onboarding.json`, o app nunca abre o núcleo sem pedi-la.
pub fn login_protegido(s: &Settings) -> bool {
    s.auth_db_path().exists() && AuthService::open(&s.auth_db_path(), &s.auth_user, 3600.0).is_ok_and(|a| a.has_password())
}

pub fn start_backup(s: &Settings, store: std::sync::Arc<orion_store::Store>, modos: std::sync::Arc<orion_core::modos::Modos>) -> Option<tokio::task::JoinHandle<()>> {
    let profile = Profile::load(&s.data_dir).ok().flatten()?;
    let folder = if s.data_dir.join(orion_core::runtime_preferences::FILE).is_file(){s.backup_dir.clone()}else{s.backup_dir.clone().or_else(||profile.backup.clone()).or_else(||profile.drive_backup.then(||s.data_dir.join("backups")))}?;
    if BACKUP_KEY.lock().is_none() {
        return None;
    }
    let data = s.data_dir.clone();
    let keep = s.backup_keep.max(1);
    Some(tokio::spawn(async move {
        loop {
            if modos.panico() {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                continue;
            }
            let Some(key) = BACKUP_KEY.lock().clone() else { break };
            let (db, data, folder) = (store.clone(), data.clone(), folder.clone());
            match tokio::task::spawn_blocking(move || orion_core::onboarding_backup::save(&db, &data, &folder, &key, keep)).await {
                Ok(Ok(path)) if profile.drive_backup && !modos.panico() => {
                    if crate::onboarding_drive::upload(&path).await.is_err() {
                        tracing::warn!("backup local preservado; conexão com Google Drive precisa ser verificada");
                    }
                }
                Ok(Ok(_)) => {}
                _ => tracing::warn!("não foi possível concluir o backup local"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(86400)).await;
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primeiro_uso_nunca_substitui_instalacao_existente() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().into();
        assert!(needed(&s).unwrap());
        std::fs::write(s.auth_db_path(), b"existente").unwrap();
        assert!(!needed(&s).unwrap());
    }
    #[test]
    fn arquivo_de_recuperacao_nunca_sobrescreve() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("recuperacao.txt");
        create_file(&p, b"primeiro").unwrap();
        assert!(create_file(&p, b"segundo").is_err());
        assert_eq!(std::fs::read(p).unwrap(), b"primeiro");
    }
    #[test]
    fn cria_conta_recuperacao_e_perfil_sem_senha_em_json() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().join("dados");
        std::fs::create_dir(&s.data_dir).unwrap();
        let recovery = dir.path().join("recuperacao.txt");
        let form = json!({"user":"novo_usuario","name":"Antônio","language":"pt-BR","password":"senha-de-teste-123","confirmation":"senha-de-teste-123","encrypted":false,"recovery":recovery.to_string_lossy(),"vault":"","projects":"","backup":"","telegram_users":"","telegram_2fa":false,"secrets":{},"imports":[]});
        finish(&s, form.clone()).unwrap();
        assert!(!needed(&s).unwrap());
        assert!(recovery.is_file());
        let profile = Profile::load(&s.data_dir).unwrap().unwrap();
        assert_eq!(profile.user, "novo_usuario");
        let auth = AuthService::open(&s.auth_db_path(), &profile.user, 3600.0).unwrap();
        assert!(auth.check_password("senha-de-teste-123"));
        assert!(!auth.uses_default_password());
        assert!(!String::from_utf8_lossy(&std::fs::read(s.data_dir.join(FILE)).unwrap()).contains("senha-de-teste-123"));
        assert!(finish(&s, form).is_err());
    }
    #[test]
    fn erro_de_validacao_nao_cria_banco_ou_recuperacao() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().join("dados");
        std::fs::create_dir(&s.data_dir).unwrap();
        let recovery = dir.path().join("recuperacao.txt");
        let form = json!({"user":"novo","name":"Antônio","language":"pt-BR","password":"senha-de-teste-123","confirmation":"diferente","encrypted":false,"recovery":recovery.to_string_lossy(),"vault":"","projects":"","backup":"","telegram_users":"","telegram_2fa":false,"secrets":{},"imports":[]});
        assert!(finish(&s, form).is_err());
        assert!(!s.db_path().exists());
        assert!(!s.auth_db_path().exists());
        assert!(!recovery.exists());
    }
    #[test]
    fn pastas_do_primeiro_uso_vao_para_o_perfil_com_as_regras_das_configuracoes() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().join("dados");
        std::fs::create_dir(&s.data_dir).unwrap();
        let (trabalho, fiscal) = (dir.path().join("trabalho"), dir.path().join("fiscal"));
        std::fs::create_dir_all(fiscal.join("dentro")).unwrap();
        std::fs::create_dir(&trabalho).unwrap();
        let base = |trusted: Vec<String>, blocked: Vec<String>| json!({"user":"novo","name":"Antônio","language":"pt-BR","password":"senha-de-teste-123","confirmation":"senha-de-teste-123","encrypted":false,"vault":"","projects":"","backup":"","secrets":{},"imports":[],"trusted":trusted,"blocked":blocked});
        let txt = |p: &Path| p.to_string_lossy().to_string();
        // confiável dentro de bloqueada e a pasta de dados nunca entram (e nada é criado)
        assert!(finish(&s, base(vec![txt(&fiscal.join("dentro"))], vec![txt(&fiscal)])).is_err());
        assert!(finish(&s, base(vec![txt(&s.data_dir)], vec![])).is_err());
        assert!(!s.auth_db_path().exists());
        finish(&s, base(vec![txt(&trabalho)], vec![txt(&fiscal)])).unwrap();
        let p = Profile::load(&s.data_dir).unwrap().unwrap();
        assert_eq!(p.trusted.len(), 1);
        assert_eq!(p.blocked.len(), 1);
        let mut t = Settings::load().unwrap();
        t.extra_safe_roots = vec![];
        t.blocked_roots = vec![];
        p.apply(&mut t);
        assert_eq!(t.extra_safe_roots, p.trusted);
        assert_eq!(t.blocked_roots, p.blocked);
    }
    #[tokio::test]
    async fn teste_recusa_provedor_arbitrario_sem_enviar_segredo() {
        assert!(test_connection(json!({"provider":"https://externo","key":"chave-de-teste"})).await.is_err());
    }
}
