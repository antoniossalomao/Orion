//! Máquina de estados do instalador `Orion Setup` (5 etapas), sem dependência de interface.
//!
//! A interface (`crate::ui`) só lê este estado e chama as ações abaixo. Toda a lógica de instalação
//! (registro transacional, download de modelos com cancelamento, rollback) vive aqui e em `system`.

use crate::audio::SoundController;
use crate::i18n::Language;
use crate::system::{InstallPlan, LocalModel, ModelCategory, PcInfo, SetupChoices, StepItemStatus, VISION_PACK};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

/// Duração, em segundos, de cada passo simulado da Etapa 5 fora do download real.
const STEP_SECS: f32 = 0.85;

fn preview_root() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("orion-setup-preview-{}-{id}", std::process::id()))
}

/// Efeito que a interface precisa executar depois de uma ação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    CloseWindow,
}

pub struct SetupState {
    pub step: usize,
    /// Progresso da constelação (1..=4 pelas etapas, 6 ao concluir a instalação); nunca diminui.
    pub lit: usize,
    pub pc: PcInfo,
    pub choices: SetupChoices,
    pub install_plan: InstallPlan,
    pub step_statuses: [StepItemStatus; 6],
    pub current_install_idx: usize,
    pub install_substep_progress: f32,
    pub install_started: bool,
    pub install_error: Option<String>,
    /// Pasta recusada no seletor da etapa 2 (pasta do Windows).
    pub folder_error: Option<String>,
    pub confirm_cancel_modal: bool,
    pub show_error_details: bool,
    pub sound: SoundController,
    pub dry_run: bool,
    pub selected_disk_idx: usize,
    /// Busca e categoria da lista de modelos (Etapa 3).
    pub model_query: String,
    pub model_category: Option<ModelCategory>,
    download_worker: Option<mpsc::Receiver<(InstallPlan, Result<String, String>)>>,
    download_cancel: Arc<AtomicBool>,
    download_progress: Arc<AtomicU64>,
    cancel_after_download: bool,
}

impl SetupState {
    pub fn new(pc: PcInfo, dry_run: bool) -> Self {
        let choices = SetupChoices::new(&pc);
        let install_plan = InstallPlan::new(dry_run.then(preview_root));
        let selected_disk_idx = pc
            .disks
            .iter()
            .enumerate()
            .max_by_key(|(_, d)| d.free_gb)
            .map(|(i, _)| i)
            .unwrap_or(0);
        Self {
            step: 1,
            lit: 1,
            pc,
            choices,
            install_plan,
            step_statuses: [StepItemStatus::Pending; 6],
            current_install_idx: 0,
            install_substep_progress: 0.0,
            install_started: false,
            install_error: None,
            folder_error: None,
            confirm_cancel_modal: false,
            show_error_details: false,
            sound: SoundController::new(),
            dry_run,
            selected_disk_idx,
            model_query: String::new(),
            model_category: None,
            download_worker: None,
            download_cancel: Arc::new(AtomicBool::new(false)),
            download_progress: Arc::new(AtomicU64::new(0)),
            cancel_after_download: false,
        }
    }

    pub fn new_with_sound(pc: PcInfo, dry_run: bool) -> Self {
        let mut s = Self::new(pc, dry_run);
        s.sound = SoundController::start_enabled();
        s
    }

    /// Valores de referência da especificação (Windows 11, 32 GB, C: baixo, D: livre).
    pub fn new_prototype_reference() -> Self {
        Self::new(PcInfo::prototype_reference(), true)
    }

    pub fn is_install_completed(&self) -> bool {
        self.step_statuses.iter().all(|s| *s == StepItemStatus::Done)
    }

    /// Há trabalho em andamento que precisa de atualização periódica da tela.
    pub fn needs_tick(&self) -> bool {
        (self.step == 5 && self.install_started && !self.is_install_completed() && self.install_error.is_none())
            || self.cancel_after_download
    }

    pub fn can_go_next(&self) -> bool {
        match self.step {
            1 => self.pc.is_windows_11,
            5 => self.is_install_completed(),
            _ => true,
        }
    }

    /// Troca de etapa (`1..=5`); acende a estrela correspondente e inicia a instalação na 5.
    pub fn go_to_step(&mut self, target: usize) {
        let step = target.clamp(1, 5);
        self.step = step;
        self.lit = self.lit.max(step.min(4));
        if step == 5 && !self.install_started {
            self.start_installation();
        }
    }

    pub fn start_installation(&mut self) {
        self.download_cancel.store(false, Ordering::SeqCst);
        self.download_progress.store(0, Ordering::SeqCst);
        let root_override = self
            .dry_run
            .then(|| self.install_plan.root_override.clone().unwrap_or_else(preview_root));
        self.install_plan = InstallPlan::new(root_override);
        self.step_statuses = [StepItemStatus::Pending; 6];
        self.step_statuses[0] = StepItemStatus::Running;
        self.current_install_idx = 0;
        self.install_substep_progress = 0.0;
        self.install_started = true;
        self.install_error = None;
        self.show_error_details = false;
    }

    fn mark_completed(&mut self) {
        self.lit = 6;
    }

    /// Avança o progresso da instalação em `dt` segundos. Downloads reais rodam em outra thread.
    /// Devolve `Effect::CloseWindow` quando o cancelamento pedido durante o download terminou.
    pub fn tick_dt(&mut self, dt: f32) -> Effect {
        if let Some(worker) = &self.download_worker {
            if let Ok((plan, result)) = worker.try_recv() {
                self.download_worker = None;
                self.install_plan = plan;
                match result {
                    Ok(_) if !self.cancel_after_download => {
                        self.step_statuses[5] = StepItemStatus::Done;
                        self.current_install_idx = 6;
                        self.install_substep_progress = 0.0;
                        self.mark_completed();
                    }
                    _ => {
                        self.step_statuses[5] = StepItemStatus::Error;
                        self.install_error = Some(result.err().unwrap_or_else(|| "Instalação cancelada".into()));
                        self.install_plan.rollback();
                    }
                }
            }
        }
        if self.cancel_after_download && self.download_worker.is_none() {
            return Effect::CloseWindow;
        }

        if self.step == 5 && self.install_started && !self.is_install_completed() && self.install_error.is_none() {
            self.install_substep_progress += dt / STEP_SECS;
            while self.install_substep_progress >= 1.0 && self.current_install_idx < 6 && self.install_error.is_none() {
                self.install_substep_progress -= 1.0;
                let idx = self.current_install_idx;
                if idx == 5 && !self.dry_run {
                    self.install_substep_progress = 0.0;
                    if self.download_worker.is_none() {
                        self.spawn_download();
                    }
                    break;
                }
                match self.install_plan.execute_step(idx, &self.choices) {
                    Ok(_) => {
                        self.step_statuses[idx] = StepItemStatus::Done;
                        self.current_install_idx += 1;
                        if self.current_install_idx < 6 {
                            self.step_statuses[self.current_install_idx] = StepItemStatus::Running;
                        } else {
                            self.mark_completed();
                            self.install_substep_progress = 0.0;
                            break;
                        }
                    }
                    Err(e) => {
                        self.step_statuses[idx] = StepItemStatus::Error;
                        self.install_error = Some(e);
                        self.install_plan.rollback();
                        break;
                    }
                }
            }
        }
        Effect::None
    }

    fn spawn_download(&mut self) {
        let mut plan = self.install_plan.clone();
        let choices = self.choices.clone();
        let cancel = self.download_cancel.clone();
        let progress = self.download_progress.clone();
        let (send, receive) = mpsc::channel();
        self.download_worker = Some(receive);
        std::thread::spawn(move || {
            let result = plan.install_models(&choices, &cancel, &|n, total| {
                progress.store(n.saturating_mul(1000) / total.max(1), Ordering::SeqCst);
            });
            let _ = send.send((plan, result));
        });
    }

    pub fn current_install_percent(&self) -> f32 {
        if self.is_install_completed() {
            return 100.0;
        }
        let done = self.step_statuses.iter().filter(|s| **s == StepItemStatus::Done).count();
        let active = if self.download_worker.is_some() {
            self.download_progress.load(Ordering::SeqCst) as f32 / 1000.0
        } else if self.current_install_idx < 6 {
            self.install_substep_progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        (((done as f32 + active) / 6.0) * 100.0).clamp(0.0, 100.0)
    }

    // ---- ações disparadas pela interface ----

    pub fn toggle_language(&mut self) {
        self.choices.language = match self.choices.language {
            Language::PtBr => Language::En,
            Language::En => Language::PtBr,
        };
    }

    pub fn advance(&mut self) -> Effect {
        if !self.can_go_next() {
            return Effect::None;
        }
        if self.step < 5 {
            self.go_to_step(self.step + 1);
            Effect::None
        } else {
            self.sound.fade_out();
            Effect::CloseWindow
        }
    }

    pub fn prev(&mut self) {
        if self.step > 1 && self.step < 5 {
            self.go_to_step(self.step - 1);
        }
    }

    /// Pasta escolhida no seletor para o app. Recusa pastas do Windows e a raiz de um disco sem subpasta.
    pub fn choose_app_dir(&mut self, picked: &std::path::Path) -> Result<(), String> {
        let dir = app_dir_for(picked);
        if protected_dir(&dir) {
            return Err(self.protected_message());
        }
        if crate::system::path_chars(&dir) > crate::system::MAX_APP_DIR_CHARS {
            return Err(self.too_long(crate::system::MAX_APP_DIR_CHARS));
        }
        self.choices.app_dir = dir;
        Ok(())
    }

    /// Pasta escolhida no seletor para os modelos; o disco dela passa a ser o dos avisos de espaço.
    pub fn choose_models_dir(&mut self, picked: &std::path::Path) -> Result<(), String> {
        let dir = models_dir_for(picked);
        if protected_dir(&dir) {
            return Err(self.protected_message());
        }
        if crate::system::path_chars(&dir) > crate::system::MAX_MODELS_DIR_CHARS {
            return Err(self.too_long(crate::system::MAX_MODELS_DIR_CHARS));
        }
        let raw = dir.to_string_lossy().to_ascii_uppercase();
        if let Some(i) = self.pc.disks.iter().position(|d| !d.mount.is_empty() && raw.starts_with(&d.mount.to_ascii_uppercase())) {
            self.selected_disk_idx = i;
        }
        self.choices.models_dir = dir;
        Ok(())
    }

    /// Caminho longo demais: a tarefa agendada (`schtasks /TR`) e os downloads `.part` não caberiam.
    fn too_long(&self, max: usize) -> String {
        match self.choices.language {
            Language::PtBr => format!("Caminho longo demais (máximo de {max} caracteres). Escolha uma pasta mais curta."),
            Language::En => format!("Path too long (at most {max} characters). Choose a shorter folder."),
        }
    }

    fn protected_message(&self) -> String {
        match self.choices.language {
            Language::PtBr => "Essa pasta é do Windows. Escolha outra.".into(),
            Language::En => "That folder belongs to Windows. Choose another one.".into(),
        }
    }

    pub fn select_models_disk(&mut self, idx: usize) {
        if let Some(d) = self.pc.disks.get(idx) {
            self.selected_disk_idx = idx;
            self.choices.models_dir = PathBuf::from(format!("{}\\Orion\\Modelos", d.mount));
        }
    }

    /// Modelos que passam pelo filtro de categoria e pelo campo de busca.
    pub fn visible_models(&self) -> Vec<&LocalModel> {
        self.choices
            .models
            .iter()
            .filter(|m| self.model_category.is_none_or(|c| c == m.category) && m.matches(&self.model_query))
            .collect()
    }

    pub fn toggle_model(&mut self, id: &str) {
        if id == VISION_PACK {
            let on = !self.choices.enable_gestures;
            self.choices.enable_gestures = on;
            if let Some(m) = self.choices.models.iter_mut().find(|m| m.id == VISION_PACK) {
                m.selected = on;
            }
            return;
        }
        let selected = self.choices.models.iter().find(|m| m.id == id).is_some_and(|m| m.selected);
        if !selected {
            if let Some(a) = orion_local::catalog::find(id) {
                // Um LLM e um STT ativos por vez; rejeita escolhas que excedem o teto.
                let total = self.pc.ram_gb as u64 * 1024 * 1024 * 1024;
                if a.kind == "llm" && !orion_local::admitted(a.bytes, total, total) {
                    return;
                }
                for m in &mut self.choices.models {
                    if orion_local::catalog::find(&m.id).is_some_and(|other| other.kind == a.kind) {
                        m.selected = false;
                    }
                }
            }
        }
        if let Some(m) = self.choices.models.iter_mut().find(|m| m.id == id) {
            m.selected = !m.selected;
        }
    }

    /// Fechar a janela: durante a instalação pede confirmação.
    pub fn request_close(&mut self) -> Effect {
        if self.step == 5 && self.install_started && !self.is_install_completed() {
            self.confirm_cancel_modal = true;
            Effect::None
        } else {
            self.sound.fade_out();
            Effect::CloseWindow
        }
    }

    pub fn confirm_cancel(&mut self, yes: bool) -> Effect {
        self.confirm_cancel_modal = false;
        if !yes {
            return Effect::None;
        }
        if self.download_worker.is_some() {
            self.download_cancel.store(true, Ordering::SeqCst);
            self.cancel_after_download = true;
            return Effect::None;
        }
        self.install_plan.rollback();
        self.sound.fade_out();
        Effect::CloseWindow
    }

    pub fn retry(&mut self) {
        self.start_installation();
    }

    /// Abre o Orion instalado e fecha o instalador.
    ///
    /// O instalador roda como administrador; o Orion aberto direto daqui herdava isso e o primeiro uso
    /// elevado terminava em "O Orion principal não respondeu" (teste de 12/12). Pelo `explorer.exe`, que
    /// roda sem elevação, o Orion abre como o usuário comum, igual ao atalho do Menu Iniciar.
    pub fn open_orion(&mut self) -> Effect {
        if !self.dry_run && open_unelevated(&self.choices.app_dir.join("orion.exe")) {
            self.sound.fade_out();
            return Effect::CloseWindow;
        }
        if !self.dry_run {
            let executable = self.choices.app_dir.join("orion.exe");
            let mut command = std::process::Command::new(executable);
            command.current_dir(&self.choices.app_dir).env_clear();
            // Sem SystemDrive/ProgramData o Windows não expande caminhos do registro como
            // "%SystemDrive%\ProgramData\Microsoft\Windows\Caches" e cria essa pasta literal no diretório de trabalho.
            for key in [
                "SystemRoot", "WINDIR", "PATH", "TEMP", "TMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "SystemDrive",
                "ProgramData", "ALLUSERSPROFILE", "PUBLIC", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432",
                "CommonProgramFiles", "USERNAME", "COMPUTERNAME", "OS", "PATHEXT", "PROCESSOR_ARCHITECTURE",
                "NUMBER_OF_PROCESSORS",
            ] {
                if let Some(value) = std::env::var_os(key) {
                    command.env(key, value);
                }
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x0800_0000);
            }
            if command.spawn().is_err() {
                self.install_error = Some("Não foi possível abrir o Orion instalado. Confira as permissões da pasta.".into());
                return Effect::None;
            }
        }
        self.sound.fade_out();
        Effect::CloseWindow
    }
}

/// Abre `exe` pelo `explorer.exe` quando este processo está elevado. Devolve `false` se não estiver
/// elevado ou se o explorer não abriu (aí o chamador abre direto, como antes).
#[cfg(windows)]
fn open_unelevated(exe: &std::path::Path) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn IsUserAnAdmin() -> i32;
    }
    // SAFETY: IsUserAnAdmin não recebe argumentos e só lê o token do processo.
    if unsafe { IsUserAnAdmin() } == 0 || !exe.is_file() {
        return false;
    }
    let Some(windir) = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")) else { return false };
    std::process::Command::new(std::path::Path::new(&windir).join("explorer.exe")).arg(exe).spawn().is_ok()
}

#[cfg(not(windows))]
fn open_unelevated(_exe: &std::path::Path) -> bool {
    false
}

fn last_is(path: &std::path::Path, names: &[&str]) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.iter().any(|x| n.eq_ignore_ascii_case(x)))
}

/// Pasta que o seletor devolveu → pasta do app: sempre termina em `Orion`, para que a desinstalação
/// (que só apaga a pasta se ela ficar vazia) nunca dependa de uma pasta que já tinha outras coisas.
/// Uma pasta `Orion` que já existe e não é uma instalação (um repositório, por exemplo) ganha uma `Orion` dentro.
pub fn app_dir_for(picked: &std::path::Path) -> PathBuf {
    let is_install = picked.join(orion_updater::MANIFEST).is_file();
    let empty = std::fs::read_dir(picked).map(|mut d| d.next().is_none()).unwrap_or(true);
    if last_is(picked, &["Orion"]) && (is_install || empty) {
        picked.to_path_buf()
    } else {
        picked.join("Orion")
    }
}

/// Pasta que o seletor devolveu → pasta dos modelos. A raiz de um disco ganha `Orion\Modelos`.
pub fn models_dir_for(picked: &std::path::Path) -> PathBuf {
    if picked.parent().is_none() || picked.to_string_lossy().trim_end_matches(['\\', '/']).ends_with(':') {
        picked.join("Orion").join("Modelos")
    } else {
        picked.to_path_buf()
    }
}

/// Pastas do sistema onde o Orion não se instala.
pub fn protected_dir(dir: &std::path::Path) -> bool {
    let s = dir.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let rest = s.get(2..).unwrap_or("");
    ["\\windows", "\\programdata\\microsoft", "\\$recycle.bin", "\\system volume information"]
        .iter()
        .any(|p| rest == *p || rest.starts_with(&format!("{p}\\")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_wizard_state_machine_works() {
        let mut app = SetupState::new_prototype_reference();
        assert_eq!(app.step, 1);
        assert_eq!(app.choices.language, Language::PtBr);

        app.toggle_language();
        assert_eq!(app.choices.language, Language::En);
        app.toggle_language();
        assert_eq!(app.choices.language, Language::PtBr);

        app.advance();
        assert_eq!(app.step, 2);
        assert_eq!(app.lit, 2);

        app.select_models_disk(1);
        assert!(app.choices.models_dir.to_string_lossy().starts_with("D:"));

        app.go_to_step(3);
        assert_eq!(app.lit, 3);

        let initial_gb = app.choices.selected_models_gb();
        app.toggle_model("phi-4-mini-3.8b");
        assert!(app.choices.selected_models_gb() > initial_gb);

        app.go_to_step(4);
        assert_eq!(app.lit, 4);
        app.go_to_step(3);
        assert_eq!(app.lit, 4);

        app.go_to_step(5);
        assert!(app.install_started);
        for _ in 0..200 {
            app.tick_dt(0.05);
        }
        assert!(app.is_install_completed());
        assert_eq!(app.lit, 6);
        assert!((app.current_install_percent() - 100.0).abs() < 0.01);
        app.install_plan.rollback();
    }

    #[test]
    fn closing_during_active_install_opens_confirmation_and_rolls_back() {
        let mut app = SetupState::new_prototype_reference();
        app.go_to_step(5);
        app.tick_dt(0.9);

        assert_eq!(app.request_close(), Effect::None);
        assert!(app.confirm_cancel_modal);

        assert_eq!(app.confirm_cancel(true), Effect::CloseWindow);
        assert!(!app.confirm_cancel_modal);
        assert!(app.install_plan.created_paths.is_empty());
    }

    #[test]
    fn duas_previas_nao_sobrescrevem_nem_desfazem_a_instalacao_uma_da_outra() {
        let mut a = SetupState::new_prototype_reference();
        let mut b = SetupState::new_prototype_reference();
        a.go_to_step(5);
        b.go_to_step(5);
        for _ in 0..200 {
            a.tick_dt(0.05);
            b.tick_dt(0.05);
        }
        assert!(a.is_install_completed() && b.is_install_completed());
        let files = b.install_plan.created_paths.clone();
        a.install_plan.rollback();
        assert!(files.iter().all(|p| p.exists()));
        b.install_plan.rollback();
    }

    #[test]
    fn catalogo_tem_20_ou_mais_modelos_com_busca_e_categorias() {
        let mut app = SetupState::new_prototype_reference();
        assert!(app.choices.models.len() >= 20);
        app.model_query = "gemma".into();
        assert!(app.visible_models().iter().all(|m| m.name.to_lowercase().contains("gemma")));
        assert!(!app.visible_models().is_empty());
        app.model_query = "transcrição".into();
        assert!(app.visible_models().iter().all(|m| m.category == ModelCategory::Voice));
        app.model_query.clear();
        app.model_category = Some(ModelCategory::Vision);
        assert_eq!(app.visible_models().len(), 1);
        app.toggle_model(VISION_PACK);
        assert!(app.choices.enable_gestures);
        assert!(app.choices.models.iter().any(|m| m.id == VISION_PACK && m.selected));
    }

    #[test]
    fn pasta_com_caminho_longo_e_recusada() {
        let mut app = SetupState::new_prototype_reference();
        let antes = app.choices.app_dir.clone();
        let longa = std::env::temp_dir().join("a".repeat(200));
        assert!(app.choose_app_dir(&longa).is_err());
        assert_eq!(app.choices.app_dir, antes);
        assert!(app.choose_models_dir(&longa).is_err());
    }

    #[test]
    fn windows_10_bloqueia_continuar() {
        let mut pc = PcInfo::prototype_reference();
        pc.is_windows_11 = false;
        let mut app = SetupState::new(pc, true);
        assert_eq!(app.advance(), Effect::None);
        assert_eq!(app.step, 1);
    }

    #[test]
    fn pasta_do_app_sempre_termina_em_orion() {
        let tmp = tempfile::tempdir().unwrap();
        let livre = tmp.path().join("Apps");
        std::fs::create_dir_all(&livre).unwrap();
        assert_eq!(app_dir_for(&livre), livre.join("Orion"));
        let vazia = tmp.path().join("Orion");
        std::fs::create_dir_all(&vazia).unwrap();
        assert_eq!(app_dir_for(&vazia), vazia);
        std::fs::write(vazia.join("Cargo.toml"), b"[workspace]").unwrap();
        assert_eq!(app_dir_for(&vazia), vazia.join("Orion"), "repositório chamado Orion não vira pasta do app");
        std::fs::write(vazia.join(orion_updater::MANIFEST), b"{}").unwrap();
        assert_eq!(app_dir_for(&vazia), vazia, "instalação existente é reaproveitada");
    }

    #[test]
    fn modelos_na_raiz_do_disco_ganham_subpasta() {
        assert_eq!(models_dir_for(std::path::Path::new("G:\\")), std::path::Path::new("G:\\").join("Orion").join("Modelos"));
        assert_eq!(models_dir_for(std::path::Path::new("/")), std::path::Path::new("/").join("Orion").join("Modelos"));
        assert_eq!(models_dir_for(std::path::Path::new("G:\\IA\\Modelos")), std::path::Path::new("G:\\IA\\Modelos"));
    }

    #[test]
    fn pastas_do_windows_sao_recusadas() {
        assert!(protected_dir(std::path::Path::new("C:\\Windows")));
        assert!(protected_dir(std::path::Path::new("c:\\windows\\System32\\Orion")));
        assert!(!protected_dir(std::path::Path::new("C:\\Program Files\\Orion")));
        assert!(!protected_dir(std::path::Path::new("D:\\WindowsApps\\Orion")));
        let mut app = SetupState::new_prototype_reference();
        assert!(app.choose_app_dir(std::path::Path::new("C:\\Windows")).is_err());
        assert!(app.choose_models_dir(std::path::Path::new("D:\\IA")).is_ok());
        assert!(app.choices.models_dir.to_string_lossy().starts_with("D:"));
    }
}
