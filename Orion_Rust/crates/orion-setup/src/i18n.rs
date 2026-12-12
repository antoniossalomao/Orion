//! Textos das 5 etapas do `Orion Setup.exe` em pt-BR e Inglês
//! (`ORION_INSTALADOR_ESPECIFICACAO.md`, §6).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    PtBr,
    En,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::PtBr, Language::En];

    pub fn label(self) -> &'static str {
        match self {
            Self::PtBr => "Português (Brasil)",
            Self::En => "English",
        }
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Nome da estrela exibida no canto inferior direito do céu por etapa (§6 e §8.11).
pub fn star_name(step: u8, lang: Language) -> &'static str {
    match (step, lang) {
        (1, _) => "Betelgeuse",
        (2, _) => "Bellatrix",
        (3, Language::PtBr) => "Cinturão",
        (3, Language::En) => "Orion's Belt",
        (4, _) => "Saiph",
        _ => "Rigel",
    }
}

pub fn step_counter(step: u8, lang: Language) -> String {
    match lang {
        Language::PtBr => format!("Etapa {step} de 5"),
        Language::En => format!("Step {step} of 5"),
    }
}

pub struct Texts {
    pub back: &'static str,
    pub next: &'static str,
    pub install: &'static str,
    pub open_orion: &'static str,
    pub change: &'static str,
    pub retry: &'static str,
    pub view_details: &'static str,
    pub cancel_title: &'static str,
    pub cancel_confirm: &'static str,
    pub cancel_keep: &'static str,
    // Etapa 1
    pub s1_eyebrow: &'static str,
    pub s1_title: &'static str,
    pub s1_lead: &'static str,
    pub s1_lang_label: &'static str,
    pub s1_pc_eyebrow: &'static str,
    pub s1_sys_label: &'static str,
    pub s1_ram_label: &'static str,
    pub s1_gpu_label: &'static str,
    pub s1_disk_label: &'static str,
    pub s1_footer: &'static str,
    pub s1_win10_block: &'static str,
    // Etapa 2
    pub s2_eyebrow: &'static str,
    pub s2_title: &'static str,
    pub s2_app_label: &'static str,
    pub s2_app_hint: &'static str,
    pub s2_models_label: &'static str,
    pub s2_data_label: &'static str,
    pub s2_data_hint: &'static str,
    pub s2_footer: &'static str,
    // Etapa 3
    pub s3_eyebrow: &'static str,
    pub s3_title: &'static str,
    pub s3_lead: &'static str,
    pub s3_rec_badge: &'static str,
    pub s3_bg_note: &'static str,
    // Etapa 4
    pub s4_eyebrow: &'static str,
    pub s4_title: &'static str,
    pub s4_opt_autostart: (&'static str, &'static str),
    pub s4_opt_voice: (&'static str, &'static str),
    pub s4_opt_gestures: (&'static str, &'static str),
    pub s4_wake_bundle: &'static str,
    pub s4_wake_missing: &'static str,
    pub s4_wake_hint: &'static str,
    pub s4_opt_taskbar: (&'static str, &'static str),
    pub s4_opt_crash: (&'static str, &'static str),
    pub s4_footer: &'static str,
    // Etapa 5
    pub s5_eyebrow: &'static str,
    pub s5_title_installing: &'static str,
    pub s5_title_done: &'static str,
    pub s5_title_error: &'static str,
    pub s5_footer_installing: &'static str,
    pub s5_footer_done: &'static str,
}

pub const PT_BR: Texts = Texts {
    back: "Voltar",
    next: "Continuar",
    install: "Instalar",
    open_orion: "Abrir Orion",
    change: "Alterar",
    retry: "Tentar de novo",
    view_details: "Ver detalhes",
    cancel_title: "Cancelar a instalação?",
    cancel_confirm: "Cancelar",
    cancel_keep: "Continuar instalando",
    s1_eyebrow: "BOAS-VINDAS",
    s1_title: "Vamos instalar o Orion",
    s1_lead: "Seu assistente de desktop. Você escolhe se quer baixar modelos locais. O instalador confere cada arquivo antes de ativar o modo local.",
    s1_lang_label: "Idioma",
    s1_pc_eyebrow: "SEU PC",
    s1_sys_label: "Sistema",
    s1_ram_label: "Memória",
    s1_gpu_label: "GPU",
    s1_disk_label: "Espaço livre",
    s1_footer: "Instalação para todos os usuários",
    s1_win10_block: "O Orion precisa do Windows 11.",
    s2_eyebrow: "ONDE INSTALAR",
    s2_title: "Escolha as pastas",
    s2_app_label: "App",
    s2_app_hint: "~150 MB",
    s2_models_label: "Modelos locais",
    s2_data_label: "Dados (banco cifrado e configurações)",
    s2_data_hint: "O vault do Obsidian é escolhido no primeiro uso.",
    s2_footer: "Pede permissão de administrador uma vez",
    s3_eyebrow: "MODELOS LOCAIS",
    s3_title: "O que roda no seu PC",
    s3_lead: "Todos ficam descarregados e só ocupam RAM quando são chamados. Dá para mudar depois em Configurações › Modelos locais.",
    s3_rec_badge: "Recomendado",
    s3_bg_note: "download e verificação nesta instalação",
    s4_eyebrow: "OPÇÕES",
    s4_title: "Últimos ajustes",
    s4_opt_autostart: ("Iniciar com o Windows", "Abre minimizado na bandeja"),
    s4_opt_voice: ("Ativar voz", "Voz por clique; escuta exige o modelo Orion validado"),
    s4_opt_gestures: ("Visão com GPU: rosto, objetos e gestos", "Baixa os modelos e o motor de visão (~300 MB). Face ID exige cadastro; a câmera liga só durante o uso."),
    s4_wake_bundle: "Pasta do modelo Orion validado (opcional)",
    s4_wake_missing: "Essa pasta não existe. Corrija o caminho ou deixe o campo vazio.",
    s4_wake_hint: "Sem modelo validado, a palavra de ativação permanece desligada.",
    s4_opt_taskbar: ("Fixar na barra de tarefas", "O atalho no Menu Iniciar é sempre criado"),
    s4_opt_crash: ("Enviar relatório de falhas", "Só para a automelhoria do Orion"),
    s4_footer: "Tudo pode ser mudado depois",
    s5_eyebrow: "INSTALANDO",
    s5_title_installing: "Formando a constelação…",
    s5_title_done: "Pronto. O Orion está no céu.",
    s5_title_error: "Algo deu errado",
    s5_footer_installing: "Instalando componentes do sistema…",
    s5_footer_done: "Modelos selecionados verificados e configurados",
};

pub const EN: Texts = Texts {
    back: "Back",
    next: "Continue",
    install: "Install",
    open_orion: "Open Orion",
    change: "Change",
    retry: "Try again",
    view_details: "View details",
    cancel_title: "Cancel installation?",
    cancel_confirm: "Cancel",
    cancel_keep: "Keep installing",
    s1_eyebrow: "WELCOME",
    s1_title: "Let's install Orion",
    s1_lead: "Your desktop assistant. You choose whether to download local models. Setup verifies each file before enabling local inference.",
    s1_lang_label: "Language",
    s1_pc_eyebrow: "YOUR PC",
    s1_sys_label: "System",
    s1_ram_label: "Memory",
    s1_gpu_label: "GPU",
    s1_disk_label: "Free space",
    s1_footer: "Installation for all users",
    s1_win10_block: "Orion requires Windows 11.",
    s2_eyebrow: "WHERE TO INSTALL",
    s2_title: "Choose folders",
    s2_app_label: "App",
    s2_app_hint: "~150 MB",
    s2_models_label: "Local models",
    s2_data_label: "Data (encrypted database and settings)",
    s2_data_hint: "Your Obsidian vault is chosen on first launch.",
    s2_footer: "Requests administrator permission once",
    s3_eyebrow: "LOCAL MODELS",
    s3_title: "What runs on your PC",
    s3_lead: "All models stay unloaded and only use RAM when called. You can change them later in Settings › Local models.",
    s3_rec_badge: "Recommended",
    s3_bg_note: "download and verification during setup",
    s4_eyebrow: "OPTIONS",
    s4_title: "Final adjustments",
    s4_opt_autostart: ("Start with Windows", "Opens minimized to the system tray"),
    s4_opt_voice: ("Enable voice", "Push-to-talk; listening requires a validated Orion model"),
    s4_opt_gestures: ("GPU vision: face, objects and gestures", "Downloads the models and vision engine (~300 MB). Face ID requires enrollment; the camera is active only while in use."),
    s4_wake_bundle: "Validated Orion model folder (optional)",
    s4_wake_missing: "That folder does not exist. Fix the path or leave the field empty.",
    s4_wake_hint: "The wake word stays off without a validated model.",
    s4_opt_taskbar: ("Pin to taskbar", "Start Menu shortcut is always created"),
    s4_opt_crash: ("Send crash reports", "Only for Orion self-improvement"),
    s4_footer: "Everything can be changed later",
    s5_eyebrow: "INSTALLING",
    s5_title_installing: "Forming the constellation…",
    s5_title_done: "Ready. Orion is in the sky.",
    s5_title_error: "Something went wrong",
    s5_footer_installing: "Installing system components…",
    s5_footer_done: "Selected models verified and configured",
};

pub fn texts(lang: Language) -> &'static Texts {
    match lang {
        Language::PtBr => &PT_BR,
        Language::En => &EN,
    }
}

pub fn install_step_texts(total_gb: f32, lang: Language) -> [String; 6] {
    let gb_str = format_gb(total_gb, lang);
    match lang {
        Language::PtBr => [
            "Copiando o Orion para Arquivos de Programas".into(),
            "Registrando o Orion em Apps instalados".into(),
            "Registrando a identidade do pacote e conferindo os arquivos".into(),
            "Criando o atalho no Menu Iniciar".into(),
            "Configurando a atualização automática".into(),
            format!("Baixando e verificando os modelos ({gb_str})"),
        ],
        Language::En => [
            "Copying Orion to Program Files".into(),
            "Registering Orion in Installed apps".into(),
            "Registering package identity and verifying files".into(),
            "Creating the Start Menu shortcut".into(),
            "Configuring automatic updates".into(),
            format!("Downloading and verifying models ({gb_str})"),
        ],
    }
}

pub fn format_gb(gb: f32, lang: Language) -> String {
    let rounded = (gb * 10.0).round() / 10.0;
    let raw = if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:.0} GB", rounded)
    } else {
        format!("{:.1} GB", rounded)
    };
    match lang {
        Language::PtBr => raw.replace('.', ","),
        Language::En => raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gigabytes_com_virgula_em_portugues_e_sem_casa_quando_inteiro() {
        assert_eq!(format_gb(12.0, Language::PtBr), "12 GB");
        assert_eq!(format_gb(12.34, Language::PtBr), "12,3 GB");
        assert_eq!(format_gb(12.34, Language::En), "12.3 GB");
        assert_eq!(format_gb(0.96, Language::En), "1 GB", "arredonda antes de decidir a casa decimal");
        assert_eq!(format_gb(0.0, Language::PtBr), "0 GB");
    }

    #[test]
    fn etapas_e_estrelas_nos_dois_idiomas() {
        assert_eq!(step_counter(3, Language::PtBr), "Etapa 3 de 5");
        assert_eq!(step_counter(3, Language::En), "Step 3 of 5");
        assert_eq!(star_name(1, Language::En), "Betelgeuse");
        assert_eq!(star_name(3, Language::PtBr), "Cinturão");
        assert_eq!(star_name(3, Language::En), "Orion's Belt");
        assert_eq!(star_name(99, Language::PtBr), "Rigel");
        assert_eq!(Language::default(), Language::PtBr);
        assert_eq!(Language::En.to_string(), "English");
    }

    #[test]
    fn passos_da_instalacao_citam_o_tamanho_dos_modelos() {
        for lang in Language::ALL {
            let passos = install_step_texts(7.5, lang);
            assert!(passos.iter().all(|p| !p.trim().is_empty()));
            assert!(passos[5].contains(&format_gb(7.5, lang)), "{}", passos[5]);
        }
    }

    #[test]
    fn textos_dos_dois_idiomas_sao_diferentes_e_nao_vazios() {
        let (pt, en) = (texts(Language::PtBr), texts(Language::En));
        for (a, b) in [(pt.next, en.next), (pt.install, en.install), (pt.s1_title, en.s1_title), (pt.cancel_confirm, en.cancel_confirm)] {
            assert!(!a.trim().is_empty() && !b.trim().is_empty());
            assert_ne!(a, b, "texto sem tradução: {a}");
        }
    }
}
