//! `orion app`: um só executável, um só processo e **nenhuma rede**. O núcleo roda aqui dentro e a
//! janela chama as rotas direto (sem socket, porta ou HTTP de verdade); o token é aleatório, só vive
//! na memória e serve apenas para a mesma checagem de login das rotas.
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request};
use futures::{future::BoxFuture, StreamExt};
use orion_client::net::{CameraSnapshot, Corpo, FaceEvent, FaceFailure, FaceHint, FacePreview, Local, Resposta};
use orion_core::config::Settings;
use std::time::Duration;
use tower::ServiceExt;

/// O núcleo montado (estado + rotas). Fica vazio enquanto o banco cifrado está trancado.
struct Nucleo {
    router: axum::Router,
    st: crate::estado::Estado,
    telegram: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
    backup: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

static BOOT_PROGRESS: parking_lot::Mutex<Option<String>> = parking_lot::Mutex::new(None);
pub(crate) fn progress(message: &str) { *BOOT_PROGRESS.lock() = Some(message.into()); }

static BOOT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static RECONFIGURING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static SCREEN_WATCH_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static NATIVE_THROTTLE: std::sync::LazyLock<orion_core::auth::LoginThrottle> = std::sync::LazyLock::new(Default::default);
static NATIVE_2FA: std::sync::LazyLock<orion_core::two_factor::TwoFactor> = std::sync::LazyLock::new(Default::default);
static NATIVE_PENDING: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashMap<String, zeroize::Zeroizing<String>>>> = std::sync::LazyLock::new(Default::default);

/// Leituras de Face ID abertas (cada uma segura a câmera até terminar ou ser cancelada).
static FACE_SESSIONS: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashMap<String, std::sync::Arc<parking_lot::Mutex<orion_core::faceid::Session>>>>> = std::sync::LazyLock::new(Default::default);
const FACE_PURPOSES: [&str; 3] = ["login", "autonomo", "panico"];
/// Desligar o Face ID cancela um cadastro em andamento; a trava impede que o cadastro grave
/// depois de o desligar ter apagado o modelo.
static FACE_ENROLL_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FACE_ENROLL_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FACE_PREWARM_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// Invalida pedidos ainda na fila quando a janela cancela ou fecha a câmera.
static CAMERA_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FACE_ENROLL_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
/// Último quadro do cadastro para o HUD; some quando o cadastro termina.
static FACE_ENROLL_PREVIEW: parking_lot::Mutex<Option<orion_core::faceid::Preview>> = parking_lot::Mutex::new(None);
/// O cadastro cancelado precisa soltar a câmera antes de outro reutilizar sua bandeira
/// (REGRAS.md: a câmera só liga por pedido seu).
struct FaceEnrollmentGuard;

impl Drop for FaceEnrollmentGuard {
    fn drop(&mut self) {
        FACE_ENROLL_PREVIEW.lock().take();
        FACE_ENROLL_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}
/// Medidor de CPU do próprio processo (o HUD mostra quanto o Face ID está custando).
static FACE_CPU: std::sync::LazyLock<parking_lot::Mutex<sysinfo::System>> = std::sync::LazyLock::new(|| parking_lot::Mutex::new(sysinfo::System::new()));

fn process_cpu() -> Option<f32> {
    let pid = sysinfo::Pid::from_u32(std::process::id());
    let mut sys = FACE_CPU.lock();
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::Some(&[pid]), true, sysinfo::ProcessRefreshKind::new().with_cpu());
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
    sys.process(pid).map(|p| p.cpu_usage() / cores)
}

/// Câmera efetiva: a escolhida em Configurações (`runtime-preferences.json`) vale sobre a do ambiente.
fn camera_settings(cfg: &Settings) -> Settings {
    let mut effective = cfg.clone();
    if let Ok(preferences) = orion_core::runtime_preferences::RuntimePreferences::load(&cfg.data_dir, cfg) {
        preferences.apply(&mut effective);
    }
    effective
}

fn camera_device(cfg: &Settings) -> i32 {
    camera_settings(cfg).camera_device as i32
}

type Slot = std::sync::Arc<parking_lot::Mutex<Option<std::sync::Arc<Nucleo>>>>;

/// Monta o núcleo e liga os trabalhos de fundo. Roda dentro do runtime do núcleo.
async fn preparar_nucleo(s: Settings,preserve_extensions:bool) -> anyhow::Result<std::sync::Arc<Nucleo>> {
    #[cfg(windows)]
    let vigiar = s.clone();
    let mut s = s;
    if let Some(p) = orion_core::onboarding::Profile::load(&s.data_dir)? {
        p.apply(&mut s);
    }
    let st = if preserve_extensions{crate::estado::montar_with_runtime(s,true).await?}else{crate::estado::montar(s).await?};
    // F02.05: observa o settings.toml e aplica as edições feitas à mão.
    crate::rotas::resources::register_core(&st);
    #[cfg(windows)]
    if !SCREEN_WATCH_STARTED.swap(true,std::sync::atomic::Ordering::SeqCst) {
        crate::cli_db::watch_screen_lock(&vigiar, st.auth.clone());
    }
    Ok(std::sync::Arc::new(Nucleo {
        backup: Default::default(),
        router: crate::rotas::router(st.clone()),
        st,
        telegram: Default::default(),
    }))
}

fn iniciar_nucleo(n: &Nucleo) {
    *n.telegram.lock()=crate::iniciar_fundo(&n.st);
    *n.backup.lock()=crate::onboarding::start_backup(&n.st.settings,n.st.memory.clone(),n.st.modos.clone());
}
async fn montar_nucleo(s:Settings) -> anyhow::Result<std::sync::Arc<Nucleo>> {
    iniciar_tentativa();
    let n=preparar_nucleo(s,false).await?;
    iniciar_nucleo(&n);
    agendar_confirmacao();
    Ok(n)
}

async fn abrir_slot(slot: Slot, cfg: Settings) -> Result<(), String> {
    let _boot = BOOT_LOCK.lock().await;
    if slot.lock().is_none() {
        let n = montar_nucleo(cfg).await.map_err(|e| e.to_string())?;
        *slot.lock() = Some(n);
    }
    Ok(())
}

struct Interno {
    nucleo: Slot,
    settings: Settings,
    rt: tokio::runtime::Handle,
    mostrar: std::path::PathBuf,
    requires_login: bool,
}

impl Interno {
    fn atual(&self) -> Option<std::sync::Arc<Nucleo>> {
        self.nucleo.lock().clone()
    }
}

impl Local for Interno {
    fn reconfigure(&self,bearer:Option<String>) -> BoxFuture<'static,Result<serde_json::Value,String>> {
        let (slot,cfg,rt)=(self.nucleo.clone(),self.settings.clone(),self.rt.clone());
        Box::pin(async move {
            rt.spawn(async move {
                let _boot=BOOT_LOCK.lock().await;
                let old=slot.lock().clone().ok_or("Entre no Orion antes de configurar os recursos.")?;
                use subtle::ConstantTimeEq;
                if bearer.as_deref().is_none_or(|token| !bool::from(token.as_bytes().ct_eq(old.st.settings.admin_token.as_bytes()))) {
                    return Err("Entre no Orion antes de configurar os recursos.".into());
                }
                struct Reset;
                impl Drop for Reset { fn drop(&mut self) { RECONFIGURING.store(false,std::sync::atomic::Ordering::SeqCst); } }
                RECONFIGURING.store(true,std::sync::atomic::Ordering::SeqCst);
                let _reset=Reset;
                if old.st.audio.active() || old.st.agent.as_ref().is_some_and(|a|a.any_busy()) || !old.st.policy.approvals.pending(None,false).is_empty() {
                    return Err("Aguarde a resposta e resolva as aprovações antes de aplicar os recursos.".into());
                }
                let connections=old.st.mcp_host.as_ref().map(|host|host.list().into_iter().filter(|c|!old.st.extensions.as_ref().is_some_and(|manager|manager.dona_da_conexao(c.config.id()))).map(|c|c.config.clone()).collect::<Vec<_>>()).unwrap_or_default();
                let reviews=old.st.extensions.as_ref().map(|manager|manager.runtime_reviews()).unwrap_or_default();
                // Preserva o que a recarga da main já aplicou em memória antes de refazer o núcleo.
                let mut cfg=old.st.live.current.lock().clone().unwrap_or(cfg);
                cfg.injection_guard=old.st.live.injection.load(std::sync::atomic::Ordering::Relaxed);
                cfg.vault_diario=old.st.live.diary.load(std::sync::atomic::Ordering::Relaxed);
                cfg.vault_sync=old.st.live.vault_sync.load(std::sync::atomic::Ordering::Relaxed);
                if let Some(compactor)=old.st.agent.as_ref().and_then(|a|a.compactor.as_ref()){cfg.compact_at=compactor.at();}
                // Prepara o novo estado antes de desligar o antigo; falha não apaga o estado em uso.
                let next=match preparar_nucleo(cfg,true).await {
                    Ok(n)=>n,
                    Err(_)=>{
                        orion_ai::saidas::definir_destino(Some(orion_ai::saidas::destino_store(old.st.memory.clone())));
                        return Err("Configuração salva, mas não foi possível aplicá-la. Confira os recursos e tente novamente.".into());
                    }
                };
                if let Some(task)=old.backup.lock().take() { task.abort(); }
                let telegram=old.telegram.lock().take();
                crate::encerrar_fundo(&old.st,telegram).await;
                let mut warnings=Vec::new();
                if let Some(host)=&next.st.mcp_host{
                    for config in connections{
                        let id=config.id().to_string();
                        if let Some(connection)=host.remove(&id){connection.close().await;}
                        let connection=host.connection(config);host.insert(connection.clone());connection.start().await;
                        if next.st.settings.mcp_enabled && connection.config.enabled() && connection.state()!="connected"{warnings.push(format!("MCP {id}: use Testar para reconectar."));}
                    }
                }
                if let Some(manager)=&next.st.extensions{
                    // Só repete a revisão já concedida, para o mesmo hash e escopo; ativar valida o bundle novamente.
                    let mut pending=reviews;
                    loop{
                        let count=pending.len();if count==0{break;}
                        let mut deferred=Vec::new();
                        for review in pending{
                            let active=next.st.settings.plugins_enabled && (next.st.settings.mcp_enabled || !review.capabilities.iter().any(|c|c.starts_with("mcp:")||c.starts_with("resource:")||c.starts_with("prompt:")));
                            if !active{manager.retain_runtime_review(review);continue;}
                            match manager.activate(&review).await{
                                Ok(value) if value["state"].as_str()==Some("active")=>{},
                                Err(e) if e.0=="plugin_dependency_unavailable"=>deferred.push(review),
                                _=>{warnings.push(format!("Plugin {}: revise a conexão nas Configurações.",review.id));manager.retain_runtime_review(review);},
                            }
                        }
                        if deferred.len()==count{for review in deferred{warnings.push(format!("Plugin {}: revise as dependências nas Configurações.",review.id));manager.retain_runtime_review(review);}break;}
                        pending=deferred;
                    }
                }
                if let Some(catalog)=&next.st.catalog{let _=catalog.refresh().await;}
                *slot.lock()=Some(next.clone());
                orion_ai::saidas::definir_destino(Some(orion_ai::saidas::destino_store(next.st.memory.clone())));
                iniciar_nucleo(&next);
                Ok(serde_json::json!({"applied":true,"warnings":warnings}))
            }).await.map_err(|_|"Não foi possível aplicar os recursos.".to_string())?
        })
    }
    fn chamar(&self, metodo: &str, caminho: &str, corpo: Option<Vec<u8>>, bearer: Option<String>) -> BoxFuture<'static, Result<Resposta, String>> {
        let n = self.atual();
        let (metodo, caminho) = (metodo.to_string(), caminho.to_string());
        Box::pin(async move {
            if RECONFIGURING.load(std::sync::atomic::Ordering::SeqCst) { return Err("Aplicando recursos. Aguarde um instante.".into()); }
            let router = n.ok_or("O banco cifrado ainda está trancado.")?.router.clone();
            let mut req = Request::builder()
                .method(Method::from_bytes(metodo.as_bytes()).map_err(|e| e.to_string())?)
                .uri(&caminho)
                .header(header::HOST, "127.0.0.1")
                .header(header::ORIGIN, "http://127.0.0.1");
            if let Some(b) = bearer {
                req = req.header(header::AUTHORIZATION, format!("Bearer {b}"));
            }
            let tem_corpo = corpo.is_some();
            if tem_corpo {
                req = req.header(header::CONTENT_TYPE, "application/json");
            }
            let mut req = req.body(corpo.map(Body::from).unwrap_or_else(Body::empty)).map_err(|e| e.to_string())?;
            req.extensions_mut().insert(ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 0))));
            let resp = router.oneshot(req).await.map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let set_cookie = resp
                .headers()
                .get_all(header::SET_COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find(|c| c.starts_with(orion_client::net::COOKIE))
                .map(String::from);
            let corpo: Corpo = resp.into_body().into_data_stream().map(|c| c.map(|b| b.to_vec()).map_err(|e| e.to_string())).boxed();
            Ok(Resposta { status, set_cookie, corpo })
        })
    }

    fn acordar(&self) -> Option<orion_client::net::Acordar> {
        use orion_client::net::Acordar;
        // outra instância pediu para mostrar a janela: deixa um arquivo, sem socket nem porta
        if self.mostrar.exists() && std::fs::remove_file(&self.mostrar).is_ok() {
            return Some(Acordar::Janela);
        }
        self.atual()
            .is_some_and(|n| n.st.desktop_wake.swap(false, std::sync::atomic::Ordering::SeqCst))
            .then_some(Acordar::Voz)
    }

    fn panico(&self) -> Result<String, String> {
        let n = self.atual().ok_or("O banco cifrado ainda está trancado.")?;
        // REGRAS.md: pânico é corte; o modo ao vivo fecha na hora, sem esperar a vigia
        orion_core::ao_vivo::global().encerrar("modo pânico");
        match n.st.modos.entrar_panico("atalho_desktop") {
            Ok(_) => Ok("Pânico ligado. Entre na conta e retome nas configurações.".into()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn entrar(&self, senha: String) -> BoxFuture<'static, Result<orion_client::net::LoginResult, String>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            rt.spawn(async move {
                let profile = orion_core::onboarding::Profile::load(&cfg.data_dir).map_err(|e| e.to_string())?;
                let needs_2fa = profile.as_ref().is_some_and(|p| p.telegram_2fa);
                let senha = zeroize::Zeroizing::new(senha);
                let mut verify = cfg.clone();
                if let Some(p) = &profile {
                    verify.auth_user = p.user.clone();
                }
                let pw = senha.clone();
                tokio::task::spawn_blocking(move || {
                    if NATIVE_THROTTLE.espera("native") > 0 {
                        return Err("Muitas tentativas. Espere um pouco antes de tentar novamente.".into());
                    }
                    let auth = orion_core::auth::AuthService::open(&verify.auth_db_path(), &verify.auth_user, 3600.0).map_err(|_| "não foi possível abrir o login")?;
                    if auth.verify_credentials(&pw, "native", Some(&verify.auth_user)).is_err() {
                        NATIVE_THROTTLE.falhou("native");
                        return Err("usuário ou senha incorretos".into());
                    }
                    NATIVE_THROTTLE.acertou("native");
                    orion_core::faceid::reset_failures();
                    Ok::<(), String>(())
                })
                .await
                .map_err(|_| "não foi possível verificar a senha".to_string())?
                .inspect_err(|e| {
                    // F14.11: senha errada na janela nativa também avisa o dono no Telegram
                    if e == "usuário ou senha incorretos" {
                        if let Some(user) = profile.as_ref().and_then(|p| p.telegram_users.first()).copied() {
                            tokio::spawn(avisar_falha_login_nativa(user));
                        }
                    }
                })?;
                if needs_2fa {
                    let (id, code) = NATIVE_2FA.issue("native").map_err(String::from)?;
                    let token = zeroize::Zeroizing::new(orion_ai::secrets::get_secret("ORION_TELEGRAM_TOKEN").ok_or("token do bot não configurado")?);
                    if !token.chars().all(|c| c.is_ascii_alphanumeric() || ":_-".contains(c)) {
                        return Err("token do bot inválido".into());
                    }
                    let user = profile.as_ref().and_then(|p| p.telegram_users.first()).ok_or("ID do Telegram não configurado")?;
                    orion_ai::rede::exigir_url("https://api.telegram.org").map_err(|e| e.to_string())?; // F27.02
                    let client = reqwest::Client::builder()
                        .timeout(Duration::from_secs(15))
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                        .map_err(|_| "falha ao iniciar Telegram")?;
                    let sent = client
                        .post(format!("https://api.telegram.org/bot{}/sendMessage", *token))
                        .json(&serde_json::json!({"chat_id":user,"text":format!("Seu código para entrar no Orion: {code}. Válido por 5 minutos.")}))
                        .send()
                        .await;
                    let delivered = match sent {
                        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.is_ok_and(|v| v["ok"] == true),
                        _ => false,
                    };
                    if !delivered {
                        NATIVE_2FA.cancel(&id);
                        return Err("não foi possível entregar o código no Telegram; confira o bot ou use Hello".into());
                    }
                    NATIVE_PENDING.lock().clear();
                    NATIVE_PENDING.lock().insert(id.clone(), senha);
                    let expires = id.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(300)).await;
                        NATIVE_PENDING.lock().remove(&expires);
                    });
                    return Ok(orion_client::net::LoginResult::TwoFactor(id));
                }
                crate::onboarding::unlock(&cfg, &senha).map_err(|_| "senha do banco incorreta".to_string())?;
                abrir_slot(slot, cfg).await?;
                Ok(orion_client::net::LoginResult::Ok)
            })
            .await
            .map_err(|_| "falha ao abrir o Orion".to_string())?
        })
    }
    fn confirmar_entrada(&self, challenge: String, code: String) -> BoxFuture<'static, Result<(), String>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            if !NATIVE_2FA.verify(&challenge, &code, "native") {
                return Err("código incorreto ou expirado; tente novamente ou use Windows Hello".into());
            }
            let senha = NATIVE_PENDING.lock().remove(&challenge).ok_or("entrada expirada; digite sua senha de novo")?;
            rt.spawn(async move {
                crate::onboarding::unlock(&cfg, &senha).map_err(|_| "não foi possível abrir o banco")?;
                abrir_slot(slot, cfg).await?;
                Ok(())
            })
            .await
            .map_err(|_| "falha ao abrir o Orion".to_string())?
        })
    }
    fn initialize(&self) -> BoxFuture<'static, Result<(), String>> {
        let (slot, cfg, rt) = (self.nucleo.clone(), self.settings.clone(), self.rt.clone());
        let open = !self.requires_login && self.primeiro_uso().is_none();
        Box::pin(async move {
            if open { rt.spawn(abrir_slot(slot, cfg)).await.map_err(|e| e.to_string())??; }
            Ok(())
        })
    }
    fn progress(&self) -> Option<String> { BOOT_PROGRESS.lock().clone() }
    fn entrar_usuario(&self, usuario: String, senha: String) -> BoxFuture<'static, Result<orion_client::net::LoginResult, String>> {
        let expected = orion_core::onboarding::Profile::load(&self.settings.data_dir).ok().flatten().map(|p| p.user).unwrap_or_else(|| self.settings.auth_user.clone());
        if usuario != expected { return Box::pin(async { Err("Usuário ou senha incorretos.".into()) }); }
        self.entrar(senha)
    }
    fn logs_dir(&self) -> Option<std::path::PathBuf> { Some(self.settings.data_dir.join("logs")) }
    fn perfil(&self)->Option<serde_json::Value>{
        let p = match orion_core::onboarding::Profile::load(&self.settings.data_dir).ok().flatten() { Some(profile) => profile, None => {
            let language = std::fs::read(self.settings.data_dir.join("interface.json")).ok().filter(|bytes| bytes.len() <= 1024).and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok()).and_then(|value| value["language"].as_str().filter(|language| ["pt-BR", "en"].contains(language)).map(str::to_owned)).unwrap_or_else(|| "pt-BR".into());
            return Some(serde_json::json!({"user": self.settings.auth_user,"language":language}));
        } };
        Some(serde_json::json!({"user":p.user,"name":p.name,"language":p.language}))
    }
    fn cancelar_entrada(&self, challenge: &str) {
        NATIVE_2FA.cancel(challenge);
        NATIVE_PENDING.lock().remove(challenge);
    }
    fn hello_ativo(&self) -> bool {
        orion_core::onboarding::Profile::load(&self.settings.data_dir).ok().flatten().is_some_and(|p| p.hello)
    }
    fn hello(&self) -> BoxFuture<'static, Result<(), String>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            rt.spawn(async move {
                let p = orion_core::onboarding::Profile::load(&cfg.data_dir)
                    .map_err(|e| e.to_string())?
                    .ok_or("perfil não configurado")?;
                if !p.hello {
                    return Err("Windows Hello não foi ativado".into());
                }
                let unlocked = cfg.clone();
                tokio::task::spawn_blocking(move || {
                    crate::onboarding_hello::verify()?;
                    let raw = zeroize::Zeroizing::new(orion_ai::secrets::get_secret("ORION_HELLO_LOGIN").ok_or("credencial Hello não encontrada; use sua senha")?);
                    let value: serde_json::Value = serde_json::from_str(&raw).map_err(|_| "credencial Hello inválida")?;
                    if value["user"] != p.user {
                        return Err("credencial Hello pertence a outro perfil".into());
                    }
                    crate::onboarding::unlock(&unlocked, value["password"].as_str().ok_or("credencial Hello inválida")?)
                        .map_err(|_| "senha alterada; use sua senha e configure Hello novamente".to_string())
                })
                .await
                .map_err(|_| "falha ao verificar Windows Hello".to_string())??;
                abrir_slot(slot, cfg).await?;
                Ok(())
            })
            .await
            .map_err(|_| "falha ao abrir o Orion".to_string())?
        })
    }
    fn face_id_enabled(&self) -> bool {
        let enabled = orion_core::faceid::is_enabled(&self.settings.data_dir);
        if enabled && !FACE_PREWARM_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let dir = self.settings.data_dir.clone();
            self.rt.spawn_blocking(move || {
                if orion_core::faceid::load(&dir, &orion_core::rosto::CofreSistema).is_ok_and(|m| m.version == 3) {
                    if let Err(e) = orion_core::face_neural::shared() { tracing::info!("pré-carga do Face ID: {e}"); }
                }
            });
        }
        enabled
    }
    fn face_id_start(&self, purpose: String) -> BoxFuture<'static, Result<String, FaceFailure>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        let epoch = CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            if !FACE_PURPOSES.contains(&purpose.as_str()) {
                return Err(FaceFailure::Other("pedido inválido".into()));
            }
            // aprovar só existe com o núcleo aberto (você já entrou)
            if purpose != "login" && slot.lock().is_none() {
                return Err(FaceFailure::Other("entre no Orion primeiro".into()));
            }
            let expiry_rt = rt.clone();
            rt.spawn_blocking(move || {
                use orion_core::faceid;
                let _gate = FACE_ENROLL_LOCK.lock();
                if epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(FaceFailure::Other("leitura encerrada".into()));
                }
                if !FACE_SESSIONS.lock().is_empty() {
                    return Err(FaceFailure::Other("o Face ID está usando a câmera agora".into()));
                }
                if faceid::is_locked() {
                    return Err(FaceFailure::Locked);
                }
                if FACE_ENROLL_ACTIVE.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(FaceFailure::Other("aguarde o cadastro do rosto terminar".into()));
                }
                if crate::camera_module::is_open() {
                    return Err(FaceFailure::Other("feche o módulo de câmera para usar o Face ID".into()));
                }
                let model = faceid::load(&cfg.data_dir, &orion_core::rosto::CofreSistema).map_err(|e| match e {
                    faceid::FaceIdError::Inactive => FaceFailure::Inactive,
                    outro => FaceFailure::Other(outro.to_string()),
                })?;
                if model.version == 3 { orion_core::face_neural::shared().map_err(FaceFailure::Other)?; }
                let stream = orion_core::camera::CameraStream::open_with(camera_device(&cfg), Duration::from_secs(4), faceid::INTERVAL, true).map_err(|e| {
                    tracing::info!("Face ID sem câmera: {e}");
                    FaceFailure::NoCamera
                })?;
                if epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    stream.cancel();
                    return Err(FaceFailure::Other("leitura encerrada".into()));
                }
                tracing::info!(target: "orion.audit", "faceid_inicio purpose={purpose}");
                let id = uuid::Uuid::new_v4().simple().to_string();
                let scan = faceid::Session::new(Box::new(stream), model, &purpose).map_err(|e| FaceFailure::Other(e.to_string()))?;
                FACE_SESSIONS.lock().insert(id.clone(), std::sync::Arc::new(parking_lot::Mutex::new(scan)));
                let expires = id.clone();
                expiry_rt.spawn(async move {
                    tokio::time::sleep(faceid::DEADLINE + Duration::from_secs(2)).await;
                    FACE_SESSIONS.lock().remove(&expires);
                });
                Ok(id)
            })
            .await
            .map_err(|_| FaceFailure::Other("falha ao abrir a câmera".into()))?
        })
    }
    fn face_id_step(&self, session: String) -> BoxFuture<'static, FaceEvent> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            let Some(scan) = FACE_SESSIONS.lock().get(&session).cloned() else {
                return FaceEvent::Failed(FaceFailure::Other("leitura encerrada".into()));
            };
            let step = match rt.spawn_blocking(move || scan.lock().step()).await {
                Ok(p) => p,
                Err(_) => orion_core::faceid::Step::Failed(orion_core::faceid::Failure::NoCamera),
            };
            use orion_core::faceid::{Hint, Failure, Step};
            let hint = |d: Hint| match d {
                Hint::Starting => FaceHint::Starting,
                Hint::NoFace => FaceHint::NoFace,
                Hint::LowLight => FaceHint::LowLight,
                Hint::Reading => FaceHint::Reading,
            };
            match step {
                Step::Searching(d) => FaceEvent::Searching(hint(d)),
                Step::Failed(f) => {
                    // soltar a sessão fecha a câmera na hora
                    let done = FACE_SESSIONS.lock().remove(&session);
                    let purpose = done.map(|s| s.lock().purpose.clone()).unwrap_or_default();
                    if !matches!(f, Failure::NoCamera | Failure::ModelUnavailable) {
                        orion_core::faceid::record_failure();
                    }
                    tracing::info!(target: "orion.audit", "faceid_falha purpose={purpose} reason={f:?}");
                    FaceEvent::Failed(match f {
                        Failure::NoCamera => FaceFailure::NoCamera,
                        Failure::ModelUnavailable => FaceFailure::Other("recursos de visão indisponíveis; use a senha".into()),
                        Failure::LowLight => FaceFailure::LowLight,
                        Failure::NotRecognized | Failure::NoFace | Failure::Frozen => FaceFailure::NotRecognized,
                    })
                }
                Step::Success { score } => {
                    let Some(done) = FACE_SESSIONS.lock().remove(&session) else {
                        return FaceEvent::Failed(FaceFailure::Other("leitura encerrada".into()));
                    };
                    let (purpose, user) = {
                        let s = done.lock();
                        (s.purpose.clone(), s.user.clone())
                    };
                    drop(done);
                    orion_core::faceid::reset_failures();
                    tracing::info!(target: "orion.audit", "faceid_ok purpose={purpose} score={score:.3}");
                    if purpose != "login" {
                        return FaceEvent::Approved(orion_core::faceid::TICKETS.issue(&purpose));
                    }
                    let opened = rt
                        .spawn(async move {
                            let unlocked = cfg.clone();
                            tokio::task::spawn_blocking(move || {
                                let raw = zeroize::Zeroizing::new(orion_ai::secrets::get_secret(orion_core::faceid::CREDENTIAL).ok_or("credencial do Face ID não encontrada; use sua senha")?);
                                let value: serde_json::Value = serde_json::from_str(&raw).map_err(|_| "credencial do Face ID inválida")?;
                                let profile_user = orion_core::onboarding::Profile::load(&unlocked.data_dir).ok().flatten().map(|p| p.user).unwrap_or_else(|| unlocked.auth_user.clone());
                                if value["user"] != user.as_str() || value["user"] != profile_user.as_str() {
                                    return Err("o Face ID pertence a outro perfil".to_string());
                                }
                                let password = zeroize::Zeroizing::new(value["password"].as_str().ok_or("credencial do Face ID inválida")?.to_string());
                                crate::onboarding::unlock(&unlocked, &password).map_err(|_| "senha alterada; entre com a senha e cadastre o Face ID de novo".to_string())
                            })
                            .await
                            .map_err(|_| "falha ao abrir o Orion".to_string())??;
                            abrir_slot(slot, cfg).await
                        })
                        .await
                        .map_err(|_| "falha ao abrir o Orion".to_string())
                        .and_then(|r| r);
                    match opened {
                        Ok(()) => FaceEvent::LoggedIn,
                        Err(e) => FaceEvent::Failed(FaceFailure::Other(e)),
                    }
                }
            }
        })
    }
    fn face_id_preview(&self, session: String) -> BoxFuture<'static, Option<FacePreview>> {
        let rt = self.rt.clone();
        Box::pin(async move {
            rt.spawn_blocking(move || {
                let preview = if session == "enroll" {
                    FACE_ENROLL_PREVIEW.lock().clone()
                } else {
                    let scan = FACE_SESSIONS.lock().get(&session).cloned()?;
                    let preview = scan.lock().preview();
                    preview
                }?;
                let enrollment = preview.enrollment.map(|p| {
                    use orion_core::faceid::EnrollmentHint as H;
                    use orion_client::net::{FaceEnrollment, FaceEnrollmentHint as U};
                    FaceEnrollment { accepted: p.accepted, total: p.total, hint: match p.hint {
                        H::WarmingUp => U::WarmingUp,
                        H::NoFace => U::NoFace,
                        H::Lighting => U::Lighting,
                        H::MoveCloser => U::MoveCloser,
                        H::CenterFace => U::CenterFace,
                        H::HoldStill => U::HoldStill,
                        H::VaryPose => U::VaryPose,
                        H::Capturing => U::Capturing,
                        H::Checking => U::Checking,
                        H::Front => U::Front,
                        H::TurnLeft => U::TurnLeft,
                        H::TurnRight => U::TurnRight,
                        H::LookUp => U::LookUp,
                        H::LookDown => U::LookDown,
                    } }
                });
                Some(FacePreview { w: preview.w, h: preview.h, rgba: preview.rgba, face: preview.face, confidence: preview.confidence.map(|c| c as f32), cpu: process_cpu(), enrollment, landmarks: preview.landmarks, accel: preview.accel, infer_ms: preview.infer_ms })
            })
            .await
            .ok()
            .flatten()
        })
    }
    fn camera_open(&self) -> BoxFuture<'static, Result<(), String>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        let epoch = CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            // REGRAS.md: a câmera só liga por pedido seu — e só com o Orion aberto
            let Some(n) = slot.lock().clone() else { return Err("entre no Orion primeiro".into()) };
            if n.st.modos.panico() {
                return Err("modo pânico ligado".into());
            }
            // F18.04: com a vigia de objetos ligada, o vídeo também alimenta o "Onde eu deixei?"
            let sightings = n.st.vigia.as_ref().and_then(|v| v.avistamentos.clone());
            rt.spawn_blocking(move || {
                let _gate = FACE_ENROLL_LOCK.lock();
                if epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err("leitura encerrada".into());
                }
                if FACE_ENROLL_ACTIVE.load(std::sync::atomic::Ordering::SeqCst) || !FACE_SESSIONS.lock().is_empty() {
                    return Err("o Face ID está usando a câmera agora".into());
                }
                let effective = camera_settings(&cfg);
                crate::camera_module::open(effective.camera_device as i32, effective.object_model, sightings)?;
                if epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    crate::camera_module::close();
                    return Err("leitura encerrada".into());
                }
                Ok(())
            }).await.map_err(|_| "falha ao abrir a câmera".to_string())?
        })
    }
    fn camera_poll(&self) -> BoxFuture<'static, Option<CameraSnapshot>> {
        let rt = self.rt.clone();
        Box::pin(async move { rt.spawn_blocking(|| crate::camera_module::poll(process_cpu())).await.ok().flatten() })
    }
    fn vault_sync_on_close(&self) -> BoxFuture<'static, ()> {
        let (slot, rt) = (self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            let Some(n) = slot.lock().clone() else { return };
            if n.st.modos.panico() || !n.st.live.vault_sync.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let Some(vault) = n.st.settings.vault_dir.clone().or_else(orion_vault::detect_vault_path) else { return };
            let memory = n.st.memory.clone();
            // o prazo vale também para o Git: depois dele os processos são mortos, não só esperados
            orion_vault::set_hard_stop(Some(std::time::Duration::from_secs(15)));
            let _ = tokio::time::timeout(std::time::Duration::from_secs(20), rt.spawn_blocking(move || crate::vault_sync::run_blocking(vault, &memory))).await;
        })
    }
    fn camera_close(&self) {
        CAMERA_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        crate::camera_module::close();
    }
    fn face_id_cancel(&self, session: &str) {
        // o cadastro não tem sessão: o pedido de cancelamento vai pela bandeira compartilhada
        if session == "pending" || session == "enroll" {
            CAMERA_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            FACE_ENROLL_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
            return;
        }
        // a câmera desliga quando a última referência à sessão cai
        FACE_SESSIONS.lock().remove(session);
    }
    fn face_id_enroll(&self, password: String) -> BoxFuture<'static, Result<usize, String>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        let epoch = CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            let Some(n) = slot.lock().clone() else { return Err("entre no Orion primeiro".into()) };
            if n.st.modos.panico() {
                return Err("modo pânico ligado".into());
            }
            let auth = n.st.auth.clone();
            let password = zeroize::Zeroizing::new(password);
            rt.spawn_blocking(move || {
                use orion_core::faceid;
                let enrollment_started = std::time::Instant::now();
                if NATIVE_THROTTLE.espera("faceid") > 0 {
                    return Err("Muitas tentativas. Espere um pouco antes de tentar novamente.".to_string());
                }
                if !auth.check_password(&password) {
                    NATIVE_THROTTLE.falhou("faceid");
                    return Err("senha incorreta".into());
                }
                NATIVE_THROTTLE.acertou("faceid");
                let _enrollment = {
                    let _gate = FACE_ENROLL_LOCK.lock();
                    if epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                        return Err("cadastro cancelado".into());
                    }
                    if crate::camera_module::is_open() || !FACE_SESSIONS.lock().is_empty() {
                        return Err("feche a leitura ou o módulo de câmera para cadastrar o rosto".into());
                    }
                    if FACE_ENROLL_ACTIVE.compare_exchange(false, true, std::sync::atomic::Ordering::SeqCst, std::sync::atomic::Ordering::SeqCst).is_err() {
                        return Err("aguarde o cadastro do rosto terminar".into());
                    }
                    FACE_ENROLL_CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
                    FaceEnrollmentGuard
                };
                let user = orion_core::onboarding::Profile::load(&cfg.data_dir).ok().flatten().map(|p| p.user).unwrap_or_else(|| cfg.auth_user.clone());
                orion_core::face_neural::shared().map_err(|e| {
                    tracing::info!("cadastro facial indisponível: {e}");
                    "Instale ou atualize a opção Visão com GPU no instalador antes de cadastrar o Face ID.".to_string()
                })?;
                if FACE_ENROLL_CANCEL.load(std::sync::atomic::Ordering::SeqCst) || epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err("cadastro cancelado".into());
                }
                let stream = orion_core::camera::CameraStream::open_enrollment(camera_device(&cfg), Duration::from_secs(4), faceid::INTERVAL).map_err(|e| format!("câmera indisponível: {e}"))?;
                let remaining = faceid::ENROLL_DEADLINE.saturating_sub(enrollment_started.elapsed());
                let enrolled = faceid::enroll(&stream, &user, remaining, &FACE_ENROLL_CANCEL, &|p| *FACE_ENROLL_PREVIEW.lock() = Some(p));
                stream.close();
                FACE_ENROLL_PREVIEW.lock().take();
                let model = enrolled.map_err(|e| e.to_string())?;
                let vault = orion_core::rosto::CofreSistema;
                let _guard = FACE_ENROLL_LOCK.lock();
                if FACE_ENROLL_CANCEL.load(std::sync::atomic::Ordering::SeqCst) || epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err("cadastro cancelado".into());
                }
                faceid::save(&cfg.data_dir, &vault, &model).map_err(|e| e.to_string())?;
                let credential = zeroize::Zeroizing::new(serde_json::json!({"user": user, "password": &*password}).to_string());
                if orion_ai::secrets::set_secret(faceid::CREDENTIAL, &credential).is_err() {
                    faceid::remove(&cfg.data_dir, &vault);
                    return Err("não foi possível guardar a credencial no cofre do sistema".into());
                }
                if FACE_ENROLL_CANCEL.load(std::sync::atomic::Ordering::SeqCst) || epoch != CAMERA_EPOCH.load(std::sync::atomic::Ordering::SeqCst) {
                    faceid::remove(&cfg.data_dir, &vault);
                    return Err("cadastro cancelado".into());
                }
                faceid::reset_failures();
                tracing::info!(target: "orion.audit", "faceid_cadastrado amostras={} limiar={:.3}", model.samples, model.threshold);
                Ok(model.samples)
            })
            .await
            .map_err(|_| "falha no cadastro do Face ID".to_string())?
        })
    }
    fn face_id_disable(&self) -> BoxFuture<'static, Result<(), String>> {
        let (cfg, rt) = (self.settings.clone(), self.rt.clone());
        CAMERA_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        FACE_ENROLL_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            rt.spawn_blocking(move || {
                let _guard = FACE_ENROLL_LOCK.lock();
                FACE_SESSIONS.lock().clear();
                FACE_ENROLL_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
                orion_core::faceid::remove(&cfg.data_dir, &orion_core::rosto::CofreSistema);
                tracing::info!(target: "orion.audit", "faceid_desligado");
            })
            .await
            .map_err(|_| "não foi possível desligar o Face ID".to_string())
        })
    }
    fn primeiro_uso(&self) -> Option<serde_json::Value> {
        crate::onboarding::needed(&self.settings)
            .ok()
            .filter(|v| *v)
            .map(|_| crate::onboarding::defaults(&self.settings))
    }

    fn testar_config(&self, form: serde_json::Value) -> BoxFuture<'static, Result<serde_json::Value, String>> {
        let allowed = self.primeiro_uso().is_some();
        Box::pin(async move {
            if !allowed {
                return Err("primeiro uso indisponível".into());
            }
            crate::onboarding::test_connection(form).await
        })
    }

    fn configurar(&self, form: serde_json::Value) -> BoxFuture<'static, Result<serde_json::Value, String>> {
        let (mut cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            rt.spawn(async move {
                let _boot = BOOT_LOCK.lock().await;
                if slot.lock().is_some() {
                    return Err("o núcleo já está aberto".into());
                }
                let senha = zeroize::Zeroizing::new(form["password"].as_str().unwrap_or("").to_string());
                let saved_cfg = cfg.clone();
                let result = tokio::task::spawn_blocking(move || crate::onboarding::finish(&saved_cfg, form))
                    .await
                    .map_err(|_| "falha ao preparar primeiro uso".to_string())?
                    .map_err(|e| e.to_string())?;
                if let Some(p) = orion_core::onboarding::Profile::load(&cfg.data_dir).map_err(|e| e.to_string())? {
                    p.apply(&mut cfg);
                }
                crate::onboarding::unlock(&cfg, &senha).map_err(|e| e.to_string())?;
                let n = montar_nucleo(cfg).await.map_err(|_| "configuração salva; reabra o Orion para entrar".to_string())?;
                *slot.lock() = Some(n);
                Ok(result)
            })
            .await
            .map_err(|_| "falha ao iniciar o Orion".to_string())?
        })
    }

    fn recuperar_conta(&self, codigo: String, senha: String) -> BoxFuture<'static, Result<String, String>> {
        let cfg = self.settings.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let codigo = zeroize::Zeroizing::new(codigo);
                let senha = zeroize::Zeroizing::new(senha);
                let novo = orion_core::onboarding::recover_account(&cfg, &codigo, &senha).map_err(|e| e.to_string())?;
                let _ = orion_ai::secrets::delete_secret("ORION_HELLO_LOGIN");
                Ok(novo.to_string())
            })
            .await
            .map_err(|_| "falha ao recuperar a conta".to_string())?
        })
    }

    fn bloqueado(&self) -> bool {
        self.requires_login && self.primeiro_uso().is_none() && self.atual().is_none()
    }

    fn desbloquear(&self, senha: String) -> BoxFuture<'static, Result<(), String>> {
        let (cfg, slot, rt) = (self.settings.clone(), self.nucleo.clone(), self.rt.clone());
        Box::pin(async move {
            if slot.lock().is_some() {
                return Ok(());
            }
            rt.spawn(async move {
                let unlock_cfg = cfg.clone();
                let aberto = tokio::task::spawn_blocking(move || crate::onboarding::unlock(&unlock_cfg, &senha))
                    .await
                    .map_err(|e| e.to_string())?;
                aberto.map_err(|_| "Senha do banco incorreta.".to_string())?;
                abrir_slot(slot, cfg).await?;
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())?
        })
    }
}

fn token_aleatorio() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// Só uma cópia do Orion por pasta de dados: a segunda pede (por arquivo) que a primeira mostre a
/// janela e sai. A trava solta sozinha quando o processo termina.
struct Trava(#[allow(dead_code)] std::fs::File);

fn instancia_unica(dados: &std::path::Path) -> anyhow::Result<Option<Trava>> {
    std::fs::create_dir_all(dados)?;
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dados.join("orion.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(Trava(f))),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

/// Modo único do Orion: janela nativa + núcleo no mesmo processo, sem rede. `fundo` abre escondido
/// na bandeja (início com o Windows), salvo se o banco cifrado ainda pede a senha; clicar na bandeja ou abrir de novo mostra a janela.
pub fn run(mut s: Settings, fundo: bool) -> anyhow::Result<i32> {
    let dados = s.data_dir.clone();
    let mostrar = dados.join("orion.mostrar");
    let Some(_trava) = instancia_unica(&dados)? else {
        // Esta cópia é a que você acabou de abrir: deixa a primeira trazer a janela para a frente.
        #[cfg(windows)]
        orion_platform::allow_foreground();
        let _ = std::fs::write(&mostrar, b"1");
        return Ok(0);
    };
    // F10.15: a versão recém-instalada só vale depois de abrir e ficar de pé; senão a anterior volta.
    // Conta a abertura só depois da trava de instância única: quem só pede para mostrar a janela não vale.
    if let Err(exe) = guardar_atualizacao() {
        // solta a trava antes de reabrir, senão a cópia nova acharia que já há uma aberta e sairia
        drop(_trava);
        let _ = std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn();
        return Ok(0);
    }
    if s.admin_token.is_empty() {
        s.admin_token = token_aleatorio();
    }
    let primeiro_uso = crate::onboarding::needed(&s)?;
    let token = s.admin_token.clone();
    // banco cifrado sem senha em variável: a janela pede a senha antes de abrir o núcleo. Nunca pergunta
    // no terminal: o console anexado pode ser de outro processo e a abertura ficaria sem janela (C1).
    let trancado = match crate::cli_db::unlock_from_env(&s) {
        Ok(unlocked) => !unlocked,
        Err(e) if orion_core::dbopen::is_encrypted(&s.db_path()) && !orion_core::dbopen::is_unlocked() => {
            tracing::info!("banco cifrado: {e}");
            true
        }
        Err(e) => return Err(e),
    };
    let trancado = trancado || (!primeiro_uso && (orion_core::onboarding::Profile::load(&s.data_dir)?.is_some() || crate::onboarding::login_protegido(&s)));
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let slot: Slot = Default::default();
    let local = std::sync::Arc::new(Interno {
        nucleo: slot.clone(),
        settings: s,
        rt: runtime.handle().clone(),
        mostrar: mostrar.clone(),
        requires_login: trancado,
    });
    // F02.05: a edição do settings.toml à mão reconfigura o núcleo pelo mesmo caminho do app.
    {
        let (local_gancho, rt_gancho) = (local.clone(), runtime.handle().clone());
        *crate::rotas::resources::RECONFIGURE_HOOK.lock() = Some(std::sync::Arc::new(move |token: String| {
            let local = local_gancho.clone();
            // Se o núcleo estiver ocupado (resposta, áudio ou aprovação), tenta de novo por um tempo limitado.
            rt_gancho.spawn(async move {
                for _ in 0..60 {
                    match local.reconfigure(Some(token.clone())).await {
                        Ok(_) => return,
                        Err(e) => {
                            tracing::warn!("reconfiguração do settings.toml adiada: {e}");
                            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                        }
                    }
                }
                tracing::warn!("settings.toml não reconfigurou o núcleo; salve de novo nas Configurações");
            });
        }));
    }
    let api = orion_client::net::Api::local(local, token);
    let _ = std::fs::remove_file(&mostrar);
    // folha do código de recuperação que ficou para trás se o Orion caiu antes de apagá-la
    orion_client::recovery::limpar_restos();
    // banco cifrado e trancado: mesmo no início com o Windows a janela abre já na tela de senha
    let fundo = fundo && !trancado && !primeiro_uso;
    // Atualização que ficou guardada (o fechamento anterior não chegou a trocar): troca já; vale na próxima abertura.
    instalar_atualizacao_guardada("na abertura");
    // Primeiro uso: a interface (Dioxus) roda num processo filho; o núcleo daqui atende os pedidos dela.
    let primeiro = api.primeiro_uso().filter(|_| primeiro_uso);
    let r = match primeiro {
        Some(defaults) => match orion_onboarding::host::run(defaults, runtime.handle().clone(), primeiro_uso_handler(api.clone())) {
            Ok(orion_onboarding::host::Outcome::Configured) => abrir_janela(api, &runtime, dados.clone(), fundo),
            Ok(orion_onboarding::host::Outcome::Closed) => Ok(()),
            Err(e) => {
                eprintln!("erro: {e}");
                Ok(())
            }
        },
        None => abrir_janela(api, &runtime, dados.clone(), fundo),
    };
    if let Some(n) = slot.lock().take() {
        if let Some(backup) = n.backup.lock().take() {
            backup.abort();
        }
        let tel = n.telegram.lock().take();
        runtime.block_on(async {
            if tokio::time::timeout(Duration::from_secs(10), crate::encerrar_fundo(&n.st, tel)).await.is_err() {
                tracing::warn!("encerramento do núcleo passou de 10 s");
            }
        });
        // F06.15: relatório da sessão ao fechar o Orion.
        if let Some(vault) = n.st.settings.vault_dir.clone().or_else(orion_vault::detect_vault_path) {
            crate::diary::session_report(&vault);
        }
    }
    *crate::onboarding::BACKUP_KEY.lock() = None;
    orion_client::recovery::apagar_paginas();
    encerrar_tentativa();
    // "Instala ao fechar": o núcleo já encerrou, então é seguro trocar os arquivos.
    instalar_atualizacao_guardada("ao fechar");
    r?;
    Ok(0)
}

/// Abre a janela principal (Dioxus, processo filho; o núcleo daqui atende os pedidos), inclusive em segundo
/// plano (bandeja e atalhos em `segundo_plano`). Sem o WebView2 a janela não abre: o Orion avisa e encerra.
fn abrir_janela(api: orion_client::net::Api, runtime: &tokio::runtime::Runtime, dados: std::path::PathBuf, fundo: bool) -> anyhow::Result<()> {
    use crate::segundo_plano::{iniciar, Despacho};
    let janela = crate::janela::Janela::new(api.clone(), dados.clone());
    let desp = Despacho::novo();
    // notificação e som dos avisos (Configurações › Geral › Avisos), com a janela aberta ou na bandeja
    crate::janela_avisos::iniciar(janela.clone(), runtime.handle(), desp.clone());
    // F18.05: presença na mesa esconde e mostra a janela, e cumprimenta na volta
    crate::janela_avisos::iniciar_presenca(janela.clone(), runtime.handle());
    let bandeja = iniciar(api.clone(), runtime.handle().clone(), desp.clone());
    let mut init = runtime.block_on(janela.init());
    let _ilha = crate::ilha::abrir(runtime.handle().clone(), janela.clone(), init["language"] == "en", desp.clone(), &dados);
    // F15.07, F15.08: barra de voz flutuante e legendas sobre a tela (somem quando a janela fecha de vez)
    let _sobreposicoes = crate::sobreposicoes::abrir(runtime.handle().clone(), janela.clone(), init["language"] == "en");
    // aberto com o Windows: começa escondido na bandeja (sem bandeja não haveria como reabrir)
    let mut espera = fundo && bandeja;
    let mut pendente: Option<serde_json::Value> = None;
    let mut novidades_vistas = false;
    loop {
        if espera {
            let ev = desp.acordar_rx.lock().recv();
            match ev {
                Ok(ev) if ev["nome"] == "sair" => return Ok(()),
                Ok(ev) => pendente = Some(ev),
                Err(_) => return Ok(()),
            }
            init = runtime.block_on(janela.init());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        if let Some(ev) = pendente.take() {
            let _ = tx.send(ev);
        }
        janela.ligar_eventos(Some(tx.clone()));
        desp.definir_ativa(Some(tx));
        // com a ilha de desktop, o Face ID sai da janela e vai para a ilha
        init["desk_island"] = serde_json::json!(_ilha.is_some());
        init["island_hidden"] = serde_json::json!(crate::ilha::oculta(&dados));
        // a tarefa diária atualiza sem janela: as notas esperam a primeira abertura visível
        if !novidades_vistas {
            novidades_vistas = true;
            abrir_o_que_mudou(init["language"] == "en");
        }
        let r = orion_main::host::run_with(init.clone(), runtime.handle().clone(), crate::ilha::com_ilha(janela.handler(), dados.clone()), Some(rx));
        desp.definir_ativa(None);
        crate::ilha::janela_fechada();
        janela.ligar_eventos(None);
        // terminal ao vivo é da janela: fechou a janela, fecha o PowerShell (REGRAS.md: terminal ao vivo é você digitando)
        crate::rotas::trabalho::fechar_terminais();
        let motivo = match r {
            Ok(orion_main::host::Outcome::Closed) => {
                if bandeja && !desp.saindo() {
                    espera = true;
                    continue;
                }
                return Ok(());
            }
            Ok(orion_main::host::Outcome::NeverOpened) => "A janela do Orion não abriu. Instale o Microsoft Edge WebView2 Runtime e abra o Orion de novo.".to_string(),
            Err(e) => format!("A janela do Orion não abriu: {e}"),
        };
        orion_client::onboarding::alert(&motivo);
        anyhow::bail!(motivo);
    }
}

/// "O que mudou": depois de uma atualização, abre uma vez a tela do `Orion Setup.exe` que fica ao lado do app.
/// Só com a marca `whats_new` no manifesto da instalação: um instalador antigo abriria o assistente de instalação.
/// A própria tela marca a versão como vista, então ela não volta na abertura seguinte.
fn abrir_o_que_mudou(english: bool) {
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) else { return };
    let setup = dir.join("Orion Setup.exe");
    if !setup.exists() || orion_updater::pending_whats_new(&dir).is_none() {
        return;
    }
    let marca = std::fs::read(dir.join(orion_updater::MANIFEST))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|manifesto| manifesto["whats_new"].as_bool())
        .unwrap_or(false);
    if !marca {
        return;
    }
    let lang = if english { "--lang=en" } else { "--lang=pt" };
    if let Err(e) = std::process::Command::new(&setup).arg("--whats-new").arg(&dir).arg(lang).spawn() {
        tracing::warn!("\"O que mudou\" não abriu: {e}");
    }
}

/// Pedidos da interface do primeiro uso (processo filho) atendidos com o núcleo deste processo.
fn primeiro_uso_handler(api: orion_client::net::Api) -> orion_onboarding::host::Handler {
    use orion_client::onboarding::{choose, open_link, set_autostart, Field};
    std::sync::Arc::new(move |op: String, arg: serde_json::Value| {
        let api = api.clone();
        Box::pin(async move {
            let text = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
            match op.as_str() {
                "testar" => api.testar_config(arg).await,
                "configurar" => api.configurar(arg).await,
                "escolher" => {
                    let field = match arg.as_str().unwrap_or("") {
                        "recovery" => Field::Recovery,
                        "import_path" => Field::ImportPath,
                        _ => Field::Vault,
                    };
                    let r = tokio::task::spawn_blocking(move || choose(field)).await.map_err(|_| "Não foi possível abrir o seletor".to_string())??;
                    Ok(r.map(serde_json::Value::String).unwrap_or(serde_json::Value::Null))
                }
                "link" => {
                    let url = text(&arg);
                    // só endereços https: a interface nunca manda abrir outra coisa
                    if url.starts_with("https://") {
                        tokio::task::spawn_blocking(move || open_link(&url)).await.ok();
                    }
                    Ok(serde_json::Value::Null)
                }
                "imprimir" => {
                    let code = zeroize::Zeroizing::new(text(&arg["code"]));
                    let english = arg["english"].as_bool();
                    orion_client::recovery::print(&code, english).map(|()| serde_json::Value::Null)
                }
                "autostart" => set_autostart(arg.as_bool().unwrap_or(false)).map(|()| serde_json::Value::Null),
                _ => Ok(serde_json::Value::Null),
            }
        }) as futures::future::BoxFuture<'static, Result<serde_json::Value, String>>
    })
}

/// Conta esta abertura da versão recém-instalada (a confirmação vem depois, em `agendar_confirmacao`). `Err(exe)` quando a
/// atualização foi desfeita: quem chama reabre `exe` (a versão anterior) depois de soltar a trava.
fn guardar_atualizacao() -> Result<(), std::path::PathBuf> {
    let Some(exe) = std::env::current_exe().ok() else { return Ok(()) };
    let Some(pasta) = exe.parent().map(std::path::Path::to_path_buf) else { return Ok(()) };
    let versao = env!("CARGO_PKG_VERSION");
    match orion_updater::guard_startup(&pasta, versao) {
        orion_updater::Guard::RolledBack(v) => {
            eprintln!("a atualização {v} não abriu duas vezes seguidas; a versão anterior foi devolvida e o Orion vai abrir de novo");
            return Err(exe);
        }
        orion_updater::Guard::NeedsPrivilege(v) => {
            eprintln!("a atualização {v} não abriu direito; a tarefa do Windows devolve a versão anterior no próximo login");
        }
        orion_updater::Guard::Normal => {}
    }
    Ok(())
}

/// O núcleo da versão em teste terminou de subir neste processo.
static NUCLEO_PRONTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn pasta_do_app() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok().and_then(|e| e.parent().map(std::path::Path::to_path_buf))
}

/// Começa a contar a tentativa de subir o núcleo (só aqui: abrir o app e sair na tela de login não vale).
fn iniciar_tentativa() {
    if let Some(pasta) = pasta_do_app() {
        orion_updater::begin_attempt(&pasta, env!("CARGO_PKG_VERSION"));
    }
}

/// Fechamento normal depois de o núcleo subir: a tentativa não foi falha. Morrer ou ser morto não passa por aqui.
fn encerrar_tentativa() {
    if NUCLEO_PRONTO.load(std::sync::atomic::Ordering::SeqCst) {
        if let Some(pasta) = pasta_do_app() {
            orion_updater::end_attempt(&pasta, env!("CARGO_PKG_VERSION"));
        }
    }
}

/// A versão nova só conta como boa depois de o núcleo subir (banco aberto, tudo montado) e ficar de pé
/// por `CONFIRM_SECS`. Chamada ao fim de `montar_nucleo`; roda uma vez só.
fn agendar_confirmacao() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    NUCLEO_PRONTO.store(true, std::sync::atomic::Ordering::SeqCst);
    UMA_VEZ.call_once(|| {
        let Some(pasta) = std::env::current_exe().ok().and_then(|e| e.parent().map(std::path::Path::to_path_buf)) else { return };
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(orion_updater::CONFIRM_SECS));
            orion_updater::confirm_boot(&pasta, env!("CARGO_PKG_VERSION"));
        });
    });
}

/// Troca os arquivos pela atualização baixada e conferida pelo atualizador, se houver. Falha só é registrada:
/// o app antigo continua valendo (os `.bak` e o rollback cobrem o resto).
fn instalar_atualizacao_guardada(quando: &str) {
    let Some(pasta) = std::env::current_exe().ok().and_then(|e| e.parent().map(std::path::PathBuf::from)) else { return };
    match orion_updater::apply_staged(&pasta) {
        Ok(Some(v)) => tracing::info!("atualização para {v} instalada {quando}"),
        Ok(None) => {}
        Err(e) => tracing::warn!("atualização guardada não instalada {quando} (a tarefa do Windows tenta de novo): {e}"),
    }
}

/// F14.11: aviso ao dono pelo Telegram quando a senha da janela nativa erra. Funciona com o núcleo
/// trancado (token do cofre do sistema). Não leva senha nem usuário digitado.
async fn avisar_falha_login_nativa(chat_id: i64) {
    let Some(token) = orion_ai::secrets::get_secret("ORION_TELEGRAM_TOKEN").map(zeroize::Zeroizing::new) else { return };
    if !token.chars().all(|c| c.is_ascii_alphanumeric() || ":_-".contains(c)) {
        return;
    }
    if orion_ai::rede::exigir_url("https://api.telegram.org").is_err() {
        return; // F27.02
    }
    let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build() else { return };
    let texto = "⚠️ Tentativa de entrada no Orion com senha errada neste computador. Se não foi você, troque a senha.";
    if client.post(format!("https://api.telegram.org/bot{}/sendMessage", *token)).json(&serde_json::json!({"chat_id": chat_id, "text": texto})).send().await.is_err() {
        tracing::warn!("aviso de login no Telegram falhou");
    }
}

#[cfg(test)]
mod tests {
    /// A interface do primeiro uso (Dioxus) tem a própria lista de provedores: tem de ser a mesma do app.
    #[test]
    fn provedores_do_primeiro_uso_batem_com_os_do_app() {
        assert_eq!(orion_onboarding::form::PROVIDERS, orion_client::onboarding::PROVIDERS);
    }

    use super::*;
    use futures::StreamExt;
    use orion_client::net::{Api, Chat};
    use serde_json::json;

    fn interno_de_teste(st: crate::estado::Estado, dir: &std::path::Path) -> std::sync::Arc<Interno> {
        let n = std::sync::Arc::new(Nucleo {
            backup: Default::default(),
            router: crate::rotas::router(st.clone()),
            st,
            telegram: Default::default(),
        });
        std::sync::Arc::new(Interno {
            nucleo: std::sync::Arc::new(parking_lot::Mutex::new(Some(n))),
            settings: Settings::load().unwrap(),
            rt: tokio::runtime::Handle::current(),
            mostrar: dir.join("mostrar"),
            requires_login: true,
        })
    }

    /// Os testes mexem em variáveis de ambiente do processo: um de cada vez.
    static VEZ: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// O caminho nativo usa o vault configurado, exige login e informa ambas as versões em conflito.
    #[tokio::test(flavor = "multi_thread")]
    async fn vault_nativo_preserva_edicao_e_bloqueia_segredo_sem_login() {
        let _vez = VEZ.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault-escolhido");
        std::fs::create_dir_all(vault.join("01 Projetos/Orion")).unwrap();
        std::fs::write(vault.join("01 Projetos/Orion/Orion.md"), "---\ntype: projeto\n---\n# Orion\n").unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().join("dados");
        s.vault_dir = Some(vault.clone());
        s.admin_token = token_aleatorio();
        s.jobs_enabled = false;
        s.gateway_url.clear();
        s.gateway_model.clear();
        s.provedores.clear();
        s.telegram_token.clear();
        let token = s.admin_token.clone();
        let st = crate::estado::montar(s).await.unwrap();
        let interno = interno_de_teste(st, dir.path());
        let api = Api::local(interno.clone(), token);
        let invalid = Api::local(interno, "token-invalido-0123456789".into());
        let form = json!({"date":"2026-10-20","hora":"22:00","project_name":"Orion","title":"Teste nativo","summary":"Preserve a nota","tags":["orion"],"dialogue":"Conteúdo local"});
        assert!(invalid.post("/vault/save", form.clone()).await.is_err());
        assert!(!vault.join("03 Recursos").exists());
        let saved = api.post("/vault/save", form.clone()).await.unwrap();
        let original = vault.join(saved["file_path"].as_str().unwrap());
        assert!(original.is_file());
        std::fs::write(&original, "Alteração feita no Obsidian").unwrap();
        let conflict = api.post("/vault/save", form.clone()).await.unwrap();
        assert!(conflict["conflict"]["proposed_path"].as_str().is_some());
        assert_eq!(std::fs::read_to_string(original).unwrap(), "Alteração feita no Obsidian");
        let mut secret = form;
        secret["dialogue"] = json!(format!("github_pat_{}", "x".repeat(40)));
        assert!(api.post("/vault/save", secret).await.is_err());
    }

    /// Chat de ponta a ponta pelo caminho sem rede. Só roda com um LLM de teste em `ORION_TEST_GATEWAY`
    /// (ex.: http://127.0.0.1:9099/v1, modelo `mock`).
    #[tokio::test(flavor = "multi_thread")]
    async fn chat_sem_rede_passa_pelas_rotas() {
        let Ok(gw) = std::env::var("ORION_TEST_GATEWAY") else { return };
        let _vez = VEZ.lock().await;
        let dir = std::env::temp_dir().join(format!("orion-appmode-{}", std::process::id()));
        std::env::set_var("ORION_DATA_DIR", &dir);
        std::env::set_var("ORION_GATEWAY_URL", gw);
        std::env::set_var("ORION_GATEWAY_MODEL", "mock");
        let mut s = Settings::load().expect("config");
        s.admin_token = token_aleatorio();
        let token = s.admin_token.clone();
        let st = crate::estado::montar(s).await.expect("estado");
        let api = Api::local(interno_de_teste(st, &dir), token);
        api.health().await.expect("health");
        assert!(api.auth_ok().await, "o token vale como login");
        let sessao = api.post("/sessoes", json!({})).await.unwrap();
        assert!(sessao["sessao_id"].as_str().is_some());
        let (mut texto, mut fim) = (String::new(), false);
        let mut ev = Box::pin(api.stream("/chat", json!({"texto": "oi, Orion", "canal": "web"})));
        while let Some(e) = ev.next().await {
            match e {
                Chat::Text(t) => texto.push_str(&t),
                Chat::Done { .. } => fim = true,
                Chat::Error(e) => panic!("erro no chat: {e}"),
                _ => {}
            }
        }
        assert!(fim && texto.contains("modelo de teste"), "texto: {texto:?}");
        let sem_token = Api::local(
            interno_de_teste(crate::estado::montar(Settings::load().unwrap()).await.unwrap(), &dir),
            "token-errado-0123456789".into(),
        );
        assert!(!sem_token.auth_ok().await, "token errado não autentica");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// O turno vai para a conversa pedida, mesmo que outra tenha sido ativada no meio.
    #[tokio::test(flavor = "multi_thread")]
    async fn chat_vai_para_a_sessao_pedida() {
        let Ok(gw) = std::env::var("ORION_TEST_GATEWAY") else { return };
        let _vez = VEZ.lock().await;
        let dir = std::env::temp_dir().join(format!("orion-appmode-sessao-{}", std::process::id()));
        std::env::set_var("ORION_DATA_DIR", &dir);
        std::env::set_var("ORION_GATEWAY_URL", gw);
        std::env::set_var("ORION_GATEWAY_MODEL", "mock");
        let mut s = Settings::load().expect("config");
        s.admin_token = token_aleatorio();
        let token = s.admin_token.clone();
        let st = crate::estado::montar(s).await.expect("estado");
        let api = Api::local(interno_de_teste(st, &dir), token);
        let a = api.post("/sessoes", json!({})).await.unwrap()["sessao_id"].as_str().unwrap().to_string();
        let b = api.post("/sessoes", json!({})).await.unwrap()["sessao_id"].as_str().unwrap().to_string();
        api.post("/sessoes/ativar", json!({"sessao_id": b})).await.unwrap();
        let mut ev = Box::pin(api.stream("/chat", json!({"texto": "oi, Orion", "canal": "web", "sessao_id": a})));
        while let Some(e) = ev.next().await {
            if let Chat::Error(e) = e {
                panic!("erro no chat: {e}");
            }
        }
        let ha = api.get(&format!("/historico?sessao={a}&limite=10")).await.unwrap();
        let hb = api.get(&format!("/historico?sessao={b}&limite=10")).await.unwrap();
        assert_eq!(ha["mensagens"].as_array().map_or(0, Vec::len), 2, "{ha}");
        assert_eq!(hb["mensagens"].as_array().map_or(0, Vec::len), 0, "{hb}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Aprovação ponta a ponta sem rede: o modelo pede `escrever_arquivo`, o app aprova, o turno retoma
    /// e o arquivo existe. Precisa do mock com `MOCK_PATH=/tmp/orion-teste-aprovado.txt`.
    #[tokio::test(flavor = "multi_thread")]
    async fn aprovar_escrita_sem_rede() {
        let Ok(gw) = std::env::var("ORION_TEST_GATEWAY") else { return };
        let _vez = VEZ.lock().await;
        let alvo = std::path::Path::new("/tmp/orion-teste-aprovado.txt");
        let _ = std::fs::remove_file(alvo);
        let dir = std::env::temp_dir().join(format!("orion-appmode-ap-{}", std::process::id()));
        std::env::set_var("ORION_DATA_DIR", &dir);
        // `escrever_arquivo` só existe com as ferramentas de desktop ligadas (opt-in)
        std::env::set_var("ORION_DESKTOP_TOOLS", "1");
        std::env::set_var("ORION_GATEWAY_URL", gw);
        std::env::set_var("ORION_GATEWAY_MODEL", "mock");
        let mut s = Settings::load().expect("config");
        s.admin_token = token_aleatorio();
        let token = s.admin_token.clone();
        let st = crate::estado::montar(s).await.expect("estado");
        let api = Api::local(interno_de_teste(st, &dir), token);
        api.post("/sessoes", json!({})).await.unwrap();
        let mut id = String::new();
        let mut ev = Box::pin(api.stream("/chat", json!({"texto": "ESCREVER", "canal": "web"})));
        while let Some(e) = ev.next().await {
            if let Chat::Approval { id: i, .. } = e {
                id = i;
            }
        }
        assert!(!id.is_empty(), "o modelo pediu aprovação");
        assert!(!alvo.exists(), "nada escrito antes de aprovar");
        let r = api.post(&format!("/approvals/{id}/decide"), json!({"approved": true})).await.unwrap();
        assert_eq!(r["status"], "approved");
        let mut texto = String::new();
        let mut tools = vec![];
        let mut ev = Box::pin(api.stream(&format!("/approvals/{id}/resume"), json!({"canal": "web"})));
        while let Some(e) = ev.next().await {
            match e {
                Chat::Text(t) => texto.push_str(&t),
                Chat::Tool(t) => tools.push(t),
                Chat::Error(e) => panic!("erro: {e}"),
                _ => {}
            }
        }
        assert!(tools.iter().any(|t| t["state"] == "completed"), "ferramenta concluída: {tools:?}");
        assert!(!texto.is_empty(), "o modelo relatou o resultado");
        assert!(alvo.exists(), "o arquivo foi escrito depois de aprovar");
        let _ = std::fs::remove_file(alvo);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn primeiro_uso_nativo_cria_conta_antes_de_abrir_nucleo() {
        let _vez = VEZ.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().join("dados");
        std::fs::create_dir(&s.data_dir).unwrap();
        s.admin_token = token_aleatorio();
        s.jobs_enabled = false;
        s.camera = false;
        s.wake_enabled = false;
        s.gateway_url.clear();
        s.gateway_model.clear();
        s.provedores.clear();
        s.telegram_token.clear();
        s.telegram_allowed_users.clear();
        let interno = std::sync::Arc::new(Interno {
            nucleo: Default::default(),
            settings: s.clone(),
            rt: tokio::runtime::Handle::current(),
            mostrar: dir.path().join("mostrar"),
            requires_login: true,
        });
        let api = Api::local(interno.clone(), s.admin_token.clone());
        assert!(api.primeiro_uso().is_some());
        assert!(api.health().await.is_err());
        let form = json!({"user":"pessoa","name":"Antônio","language":"pt-BR","password":"senha-de-teste-123","confirmation":"senha-de-teste-123","encrypted":cfg!(feature="sqlcipher"),"recovery":dir.path().join("recuperacao.txt"),"vault":"","projects":"","backup":"","telegram_users":"","telegram_2fa":false,"secrets":{},"imports":[]});
        api.configurar(form.clone()).await.unwrap();
        assert!(api.primeiro_uso().is_none());
        assert!(api.auth_ok().await);
        assert!(api.configurar(form).await.is_err());
        assert_eq!(interno.atual().unwrap().st.settings.auth_user, "pessoa");
        let next = std::sync::Arc::new(Interno {
            nucleo: Default::default(),
            settings: s.clone(),
            rt: tokio::runtime::Handle::current(),
            mostrar: dir.path().join("mostrar"),
            requires_login: true,
        });
        let next = Api::local(next, s.admin_token.clone());
        assert!(next.bloqueado());
        assert!(next.entrar("errada".into()).await.is_err());
        assert!(matches!(next.entrar("senha-de-teste-123".into()).await.unwrap(), orion_client::net::LoginResult::Ok));
    }

    /// A janela em Dioxus entra pela senha, lista conversas e guarda escolhas das Configurações no núcleo de verdade.
    #[tokio::test(flavor = "multi_thread")]
    async fn janela_entra_pela_senha_e_guarda_configuracoes() {
        let _vez = VEZ.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load().unwrap();
        s.data_dir = dir.path().join("dados");
        std::fs::create_dir(&s.data_dir).unwrap();
        s.admin_token = token_aleatorio();
        s.jobs_enabled = false;
        s.camera = false;
        s.wake_enabled = false;
        s.gateway_url.clear();
        s.gateway_model.clear();
        s.provedores.clear();
        s.telegram_token.clear();
        s.telegram_allowed_users.clear();
        let novo = |s: &Settings| std::sync::Arc::new(Interno { nucleo: Default::default(), settings: s.clone(), rt: tokio::runtime::Handle::current(), mostrar: dir.path().join("mostrar"), requires_login: true });
        let api = Api::local(novo(&s), s.admin_token.clone());
        let form = json!({"user":"pessoa","name":"Antônio","language":"pt-BR","password":"senha-de-teste-123","confirmation":"senha-de-teste-123","encrypted":cfg!(feature="sqlcipher"),"recovery":dir.path().join("recuperacao.txt"),"vault":"","projects":"","backup":"","telegram_users":"","telegram_2fa":false,"secrets":{},"imports":[]});
        api.configurar(form).await.unwrap();

        // nova abertura: o núcleo está trancado e a pessoa entra pela senha
        let api = Api::local(novo(&s), s.admin_token.clone());
        let janela = crate::janela::Janela::new(api.clone(), s.data_dir.clone());
        let init = janela.init().await;
        assert_eq!(init["logged_in"], false, "trancado: pede a senha");
        assert_eq!(init["user"], "pessoa");
        assert_eq!(init["name"], "Antônio");
        let h = janela.handler();
        assert!(h("entrar".into(), json!({"user":"pessoa","password":"errada"})).await.is_err());
        assert!(h("entrar".into(), json!({"user":"outra","password":"senha-de-teste-123"})).await.is_err());
        assert_eq!(h("entrar".into(), json!({"user":"pessoa","password":"senha-de-teste-123"})).await.unwrap(), serde_json::Value::Null);
        assert_eq!(h("convs".into(), serde_json::Value::Null).await.unwrap(), json!([]));
        assert_eq!(h("projetos".into(), serde_json::Value::Null).await.unwrap(), json!([]));

        // Configurações: o núcleo é a fonte e o que não tem efeito nele fica guardado ao lado dos dados
        // liberar ferramentas pede a senha: a recusa volta para a tela, em vez de sumir
        assert!(h("cfg_set".into(), json!({"key":"tools.1","value":true})).await.is_err());
        h("cfg_set".into(), json!({"key":"tone","value":2})).await.unwrap();
        h("cfg_set".into(), json!({"key":"auto","value":true})).await.unwrap();
        let v = h("cfg_values".into(), serde_json::Value::Null).await.unwrap();
        assert_eq!(v["tools.1"], false, "liberar ferramenta pede a senha (cfg_action com a senha)");
        assert_eq!(v["tools.0"], false);
        assert_eq!(v["tone"], 2);
        assert_eq!(v["auto"], false, "o modo autônomo não liga sem a senha");
        assert_eq!(v["call"], "Antônio", "como o Orion te chama vem do perfil");
        assert_eq!(v["lang"], 0);
        assert!(h("cfg_action".into(), json!({"name":"inexistente"})).await.is_err());
        assert!(h("cfg_action".into(), json!({"name":"wipe"})).await.is_ok());
    }

    /// Chat da janela em Dioxus ponta a ponta: conversa nova, resposta, histórico e aprovação. Só roda com o LLM de teste
    /// (`ORION_TEST_GATEWAY`; `scripts/mock_llm.py` com `MOCK_PATH=/tmp/orion-janela-aprovado.txt`).
    #[tokio::test(flavor = "multi_thread")]
    async fn janela_conversa_e_aprova_ponta_a_ponta() {
        let Ok(gw) = std::env::var("ORION_TEST_GATEWAY") else { return };
        let _vez = VEZ.lock().await;
        let alvo = std::path::Path::new("/tmp/orion-janela-aprovado.txt");
        let _ = std::fs::remove_file(alvo);
        let dir = std::env::temp_dir().join(format!("orion-janela-{}", std::process::id()));
        std::env::set_var("ORION_DATA_DIR", &dir);
        std::env::set_var("ORION_DESKTOP_TOOLS", "1");
        std::env::set_var("ORION_GATEWAY_URL", gw);
        std::env::set_var("ORION_GATEWAY_MODEL", "mock");
        let mut s = Settings::load().expect("config");
        s.admin_token = token_aleatorio();
        let token = s.admin_token.clone();
        let st = crate::estado::montar(s).await.expect("estado");
        let api = Api::local(interno_de_teste(st, &dir), token);
        let janela = crate::janela::Janela::new(api, dir.clone());
        assert_eq!(janela.init().await["logged_in"], true);
        let h = janela.handler();

        let r = h("enviar".into(), json!({"conv":"novo-1","text":"oi, Orion"})).await.unwrap();
        let real = r["conv"].as_str().unwrap().to_string();
        assert!(!real.is_empty() && !real.starts_with("novo-"), "a conversa nova ganha o id do núcleo");
        assert!(r["text"].as_str().unwrap().contains("modelo de teste"), "{r}");
        // a segunda mensagem da mesma conversa nova não cria outra sessão
        let r2 = h("enviar".into(), json!({"conv":"novo-1","text":"e agora?"})).await.unwrap();
        assert_eq!(r2["conv"], real);
        let convs = h("convs".into(), serde_json::Value::Null).await.unwrap();
        assert_eq!(convs.as_array().unwrap().len(), 1);
        assert_eq!(convs[0]["id"], real.as_str());
        let hist = h("conversa".into(), json!({"id":real})).await.unwrap();
        assert_eq!(hist["messages"].as_array().unwrap().len(), 4, "{hist}");
        assert_eq!(hist["messages"][0]["role"], "user");

        // Parar no meio: volta o que já tinha chegado, a conversa aceita o próximo pedido e o id provisório vale para renomear
        assert_eq!(h("parar".into(), json!({"conv":real})).await.unwrap(), false, "nada em andamento");
        let turno = tokio::spawn(h("enviar".into(), json!({"conv":"novo-parar","text":"conte tudo"})));
        let mut parou = false;
        for _ in 0..400 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            if h("parar".into(), json!({"conv":"novo-parar"})).await.unwrap() == true {
                parou = true;
                break;
            }
        }
        assert!(parou, "o turno começou e foi interrompido");
        let r = turno.await.unwrap().unwrap();
        assert_eq!(r["stopped"], true, "{r}");
        assert!(!r["text"].as_str().unwrap().contains("Fim da resposta"), "o resto não veio: {r}");
        let r3 = h("enviar".into(), json!({"conv":"novo-parar","text":"de novo"})).await.unwrap();
        assert_eq!((r3["stopped"].clone(), r3["conv"].clone()), (json!(false), r["conv"].clone()));
        h("renomear".into(), json!({"id":"novo-parar","title":"Parada"})).await.unwrap();
        let convs = h("convs".into(), serde_json::Value::Null).await.unwrap();
        assert!(convs.as_array().unwrap().iter().any(|c| c["title"] == "Parada"), "{convs}");
        h("apagar".into(), json!({"id":"novo-parar"})).await.unwrap();
        let convs = h("convs".into(), serde_json::Value::Null).await.unwrap();
        assert!(convs.as_array().unwrap().iter().all(|c| c["title"] != "Parada"), "apagar pelo menu tira a conversa de vez: {convs}");

        // pedido que exige aprovação: nada é escrito antes de aprovar
        let r = h("enviar".into(), json!({"conv":real,"text":"ESCREVER"})).await.unwrap();
        let ap = r["approval"].clone();
        assert!(ap["id"].as_str().is_some_and(|i| !i.is_empty()), "{r}");
        assert!(!alvo.exists());
        let negada = h("aprovar".into(), json!({"id":ap["id"],"allow":false})).await.unwrap();
        assert_eq!(negada, serde_json::Value::Null);
        assert!(!alvo.exists(), "negar não escreve");
        let r = h("enviar".into(), json!({"conv":real,"text":"ESCREVER"})).await.unwrap();
        let ap = r["approval"].clone();
        let cont = h("aprovar".into(), json!({"id":ap["id"],"allow":true})).await.unwrap();
        assert!(!cont["text"].as_str().unwrap_or("").is_empty(), "{cont}");
        assert!(alvo.exists(), "aprovar escreve o arquivo");
        let _ = std::fs::remove_file(alvo);

        // clique na notificação do Windows: sem o botão Aprovar só abre o Orion; com ele vale uma vez
        use crate::janela_avisos::decidir;
        let desp = crate::segundo_plano::Despacho::novo();
        let r = h("enviar".into(), json!({"conv":real,"text":"ESCREVER"})).await.unwrap();
        let id = r["approval"]["id"].as_str().unwrap().to_string();
        decidir(&janela, &desp, &id, "aprovar", false).await;
        assert_eq!(desp.acordar_rx.lock().try_recv().unwrap()["nome"], "aprovacoes");
        assert!(!alvo.exists(), "pedido que não coube inteiro não se aprova pela notificação");
        decidir(&janela, &desp, &id, "aprovar", true).await;
        assert!(alvo.exists(), "o botão Aprovar escreve o arquivo");
        let _ = std::fs::remove_file(alvo);
        decidir(&janela, &desp, &id, "aprovar", true).await;
        assert!(!alvo.exists(), "o mesmo pedido não vale duas vezes");
        let r = h("enviar".into(), json!({"conv":real,"text":"ESCREVER"})).await.unwrap();
        let id = r["approval"]["id"].as_str().unwrap().to_string();
        decidir(&janela, &desp, &id, "negar", true).await;
        decidir(&janela, &desp, &id, "aprovar", true).await;
        assert!(!alvo.exists(), "negado não volta a valer");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Banco cifrado: o núcleo só abre depois da senha digitada na janela (senha errada recusa).
    #[cfg(feature = "sqlcipher")]
    #[tokio::test(flavor = "multi_thread")]
    async fn banco_cifrado_abre_pela_janela() {
        use orion_core::dbkey::Kdf;
        let _vez = VEZ.lock().await;
        let dir = std::env::temp_dir().join(format!("orion-appmode-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("ORION_DATA_DIR", &dir);
        let s = Settings::load().expect("config");
        // cria o banco em claro e cifra
        drop(crate::estado::montar(s.clone()).await.expect("estado"));
        let db = s.db_path();
        orion_core::dbopen::encrypt_database(&db, "senha-do-banco-123", Kdf::TESTE).expect("cifra");
        orion_core::dbopen::lock();
        assert!(orion_core::dbopen::is_encrypted(&db) && !orion_core::dbopen::is_unlocked());

        let slot: Slot = Default::default();
        let interno = std::sync::Arc::new(Interno {
            nucleo: slot,
            settings: s,
            rt: tokio::runtime::Handle::current(),
            mostrar: dir.join("mostrar"),
            requires_login: true,
        });
        let mut cfg_token = Settings::load().unwrap();
        cfg_token.admin_token = token_aleatorio();
        let api = Api::local(interno.clone(), "qualquer-token-0123456789".into());
        let _ = &interno;
        assert!(api.bloqueado());
        assert!(api.health().await.is_err(), "trancado não responde");
        assert_eq!(api.desbloquear("senha-errada".into()).await.unwrap_err(), "Senha do banco incorreta.");
        assert!(api.bloqueado());
        let _ = cfg_token;
        api.desbloquear("senha-do-banco-123".into()).await.expect("senha certa abre");
        assert!(!api.bloqueado());
        assert!(api.health().await.is_ok(), "depois de abrir, o núcleo responde");
        let _ = std::fs::remove_dir_all(dir);
    }
}
