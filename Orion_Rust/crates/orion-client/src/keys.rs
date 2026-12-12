//! Atalhos globais do teclado (§25), tratados por assinatura de eventos.
//! Os atalhos da janela e os quatro globais (Ctrl+Alt+Espaço, O, I e P) são personalizáveis com detecção de
//! conflito (F01.22); a escala e as teclas fixas (Enter, Esc, setas) aparecem na tela como reservadas,
//! geradas da lista `RESERVED`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

/// Ação personalizável: id estável, rótulo e atalho padrão.
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
    pub default: &'static str,
}

pub const ACTIONS: [Action; 4] = [
    Action { id: "palette", label: "Buscar conversas e notas", default: "Ctrl+K" },
    Action { id: "new_chat", label: "Nova conversa", default: "Ctrl+Shift+O" },
    Action { id: "sidebar", label: "Recolher barra lateral", default: "Ctrl+B" },
    Action { id: "settings", label: "Configurações", default: "Ctrl+," },
];

/// Atalhos globais do sistema, valem em qualquer app. A ordem acompanha `orion_platform::GLOBAL_ORDER`
/// (mini barra, captura rápida, "Isso?", pânico).
pub const GLOBAL: [Action; 4] = [
    Action { id: "g_mini", label: "Trazer a janela de qualquer lugar (mini barra)", default: "Ctrl+Alt+Space" },
    Action { id: "g_captura", label: "Captura rápida", default: "Ctrl+Alt+O" },
    Action { id: "g_isso", label: "Isso? (capturar a tela)", default: "Ctrl+Alt+I" },
    Action { id: "g_panico", label: "Pânico: corta tudo", default: "Ctrl+Alt+P" },
];

/// Posição do atalho global em `GLOBAL`/`GLOBAL_ORDER`, se o id for global.
pub fn global_index(id: &str) -> Option<usize> {
    GLOBAL.iter().position(|a| a.id == id)
}

fn all_actions() -> impl Iterator<Item = &'static Action> {
    ACTIONS.iter().chain(GLOBAL.iter())
}

/// Todas as grafias dos atalhos de escala (`+` pode vir com ou sem Shift); `map` e `RESERVED` usam esta lista.
const ZOOM_IN: [&str; 4] = ["Ctrl+=", "Ctrl++", "Ctrl+Shift++", "Ctrl+Shift+="];
const ZOOM_OUT: [&str; 3] = ["Ctrl+-", "Ctrl+Shift+-", "Ctrl+Shift+_"];

/// Atalhos que nenhuma ação pode tomar: `(combinação, rótulo, texto na tela)`. Texto vazio esconde a linha
/// (grafia repetida do mesmo atalho); a tela de Atalhos é gerada desta lista.
pub const RESERVED: [(&str, &str, &str); 11] = [
    ("Esc", "Fechar painel", "Esc"),
    ("Enter", "Enviar", "Enter"),
    ("ArrowUp", "Navegar na lista", "↑ ↓"),
    ("ArrowDown", "Navegar na lista", ""),
    (ZOOM_IN[0], "Escala da interface", "Ctrl + / Ctrl −"),
    (ZOOM_IN[1], "Escala da interface", ""),
    (ZOOM_IN[2], "Escala da interface", ""),
    (ZOOM_IN[3], "Escala da interface", ""),
    (ZOOM_OUT[0], "Escala da interface", ""),
    (ZOOM_OUT[1], "Escala da interface", ""),
    (ZOOM_OUT[2], "Escala da interface", ""),
];

/// O campo de texto trata estes atalhos antes da assinatura global; uma ação neles nunca rodaria com o campo focado.
const EDITING_COMBOS: [&str; 7] = ["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z"];
const EDITING_KEYS: [&str; 8] = ["ArrowLeft", "ArrowRight", "Home", "End", "Backspace", "Delete", "PageUp", "PageDown"];
pub const EDITING_LABEL: &str = "Edição de texto";
/// Texto da linha de edição na tela de Atalhos.
pub const EDITING_SHOWN: &str = "Ctrl A · C · V · X · Z · Y";

static OVERRIDES: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);
/// Só o app real lê e grava `atalhos.txt`; testes e capturas ficam só na memória.
static PERSIST: AtomicBool = AtomicBool::new(false);

fn action(id: &str) -> Option<&'static Action> {
    all_actions().find(|a| a.id == id)
}

/// Liga a persistência em disco e carrega os atalhos personalizados (chamado só pelo app real).
pub fn enable_persistence() {
    PERSIST.store(true, Ordering::Relaxed);
    load();
}

/// Atalho em vigor para a ação (personalizado ou padrão).
pub fn effective(id: &str) -> String {
    let custom = OVERRIDES.read().ok().and_then(|g| g.as_ref().and_then(|m| m.get(id).cloned()));
    custom.or_else(|| action(id).map(|a| a.default.to_string())).unwrap_or_default()
}

/// Separa `Ctrl+Shift+O` em modificadores e tecla; a própria tecla pode ser `+` (`Ctrl++`).
fn split(combo: &str) -> (Vec<&str>, &str) {
    if let Some(rest) = combo.strip_suffix('+') {
        let mods = rest.strip_suffix('+').unwrap_or(rest);
        return (mods.split('+').filter(|m| !m.is_empty()).collect(), "+");
    }
    match combo.rsplit_once('+') {
        Some((mods, key)) => (mods.split('+').filter(|m| !m.is_empty()).collect(), key),
        None => (vec![], combo),
    }
}

/// Texto para exibir (`Ctrl+Shift+O` vira `Ctrl Shift O`; `Ctrl++` vira `Ctrl +`).
pub fn display(combo: &str) -> String {
    let (mods, key) = split(combo);
    let key = if key == "Space" && !crate::i18n::english() { "Espaço" } else { key };
    mods.into_iter().chain(std::iter::once(key)).collect::<Vec<_>>().join(" ")
}

/// Motivo de uma recusa ao trocar ou restaurar um atalho.
#[derive(Debug, PartialEq, Eq)]
pub enum ShortcutError {
    Unknown,
    NeedsModifier(String),
    /// Tecla que o sistema não aceita como atalho global.
    Unsupported(String),
    Taken(String, String),
    DefaultTaken(String, String),
    NotSaved(String),
}

impl ShortcutError {
    /// Frase para a interface, traduzida pelo catálogo Fluent.
    pub fn message(&self) -> String {
        use crate::i18n::{formatted, status};
        match self {
            Self::Unknown => String::new(),
            Self::NeedsModifier(c) => formatted("{} precisa de Ctrl ou Alt junto com a tecla", format!("{} precisa de Ctrl ou Alt junto com a tecla", display(c))),
            Self::Unsupported(c) => formatted("{} não pode ser atalho global: use letra, número, F1–F12 ou Espaço", format!("{} não pode ser atalho global: use letra, número, F1–F12 ou Espaço", display(c))),
            Self::Taken(c, who) => formatted("{} já é usado por: {}", format!("{} já é usado por: {}", display(c), status(who))),
            Self::DefaultTaken(c, who) => formatted("O atalho padrão ({}) já é usado por: {}", format!("O atalho padrão ({}) já é usado por: {}", display(c), status(who))),
            Self::NotSaved(e) => formatted("Não foi possível salvar: {e}", format!("Não foi possível salvar: {e}")),
        }
    }
}

/// Atalho aceito: precisa de Ctrl ou Alt (ou ser tecla de função) para não roubar a digitação.
fn typable(combo: &str) -> bool {
    let (mods, key) = split(combo);
    mods.iter().any(|m| *m == "Ctrl" || *m == "Alt") || (key.len() > 1 && key.starts_with('F') && key[1..].chars().all(|c| c.is_ascii_digit()))
}

/// O sistema registra como atalho global só letra, dígito, F1–F12 e Espaço.
fn global_key_ok(combo: &str) -> bool {
    let (_, key) = split(combo);
    key == "Space" || (key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric())) || key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n))
}

/// Quem já tem a combinação por regra fixa (sistema, escala, edição de texto, Enter, Esc e setas), se houver.
fn reserved_by(combo: &str) -> Option<String> {
    if let Some((_, what, _)) = RESERVED.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(combo)) {
        return Some((*what).to_string());
    }
    let (_, key) = split(combo);
    if EDITING_COMBOS.iter().any(|c| c.eq_ignore_ascii_case(combo)) || EDITING_KEYS.contains(&key) {
        return Some(EDITING_LABEL.to_string());
    }
    // Enter, Esc e setas valem em qualquer combinação: o campo de mensagem e as listas ignoram os modificadores.
    RESERVED.iter().find(|(k, _, _)| !k.contains('+') && k.eq_ignore_ascii_case(key)).map(|(_, what, _)| (*what).to_string())
}

/// Quem já usa o atalho, se houver, excluindo a própria ação.
pub fn conflict(id: &str, combo: &str) -> Option<String> {
    reserved_by(combo).or_else(|| all_actions().filter(|a| a.id != id).find(|a| effective(a.id).eq_ignore_ascii_case(combo)).map(|a| a.label.to_string()))
}

fn put(id: &str, combo: Option<String>) -> Option<String> {
    let mut g = OVERRIDES.write().ok()?;
    let map = g.get_or_insert_with(HashMap::new);
    match combo {
        Some(c) => map.insert(id.to_string(), c),
        None => map.remove(id),
    }
}

/// Troca o atalho de uma ação. Atalho global só aceita teclas que o sistema registra (letra, dígito, F1–F12, Espaço).
/// Recusa tecla sem Ctrl/Alt e conflito; se não conseguir gravar, desfaz a troca.
pub fn set(id: &str, combo: &str) -> Result<(), ShortcutError> {
    if action(id).is_none() {
        return Err(ShortcutError::Unknown);
    }
    if !typable(combo) {
        return Err(ShortcutError::NeedsModifier(combo.to_string()));
    }
    if global_index(id).is_some() && !global_key_ok(combo) {
        return Err(ShortcutError::Unsupported(combo.to_string()));
    }
    if let Some(who) = conflict(id, combo) {
        return Err(ShortcutError::Taken(combo.to_string(), who));
    }
    let before = put(id, Some(combo.to_string()));
    save().map_err(|e| {
        put(id, before);
        ShortcutError::NotSaved(e.to_string())
    })
}

/// Volta ao atalho padrão. Se o padrão estiver tomado por outra ação, a restauração é recusada.
pub fn reset(id: &str) -> Result<(), ShortcutError> {
    let Some(a) = action(id) else { return Err(ShortcutError::Unknown) };
    if let Some(who) = conflict(id, a.default) {
        return Err(ShortcutError::DefaultTaken(a.default.to_string(), who));
    }
    let before = put(id, None);
    save().map_err(|e| {
        put(id, before);
        ShortcutError::NotSaved(e.to_string())
    })
}

pub fn custom(id: &str) -> bool {
    OVERRIDES.read().ok().is_some_and(|g| g.as_ref().is_some_and(|m| m.contains_key(id)))
}

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("Orion").join("atalhos.txt"))
}

fn save() -> std::io::Result<()> {
    if !PERSIST.load(Ordering::Relaxed) {
        return Ok(());
    }
    let Some(path) = file() else { return Ok(()) };
    let body = OVERRIDES.read().ok().and_then(|g| g.as_ref().map(|m| {
        let mut rows: Vec<String> = m.iter().map(|(k, v)| format!("{k}={v}")).collect();
        rows.sort();
        rows.join("\n")
    })).unwrap_or_default();
    crate::uiprefs::write_atomic(&path, &body)
}

/// Lê os atalhos personalizados do disco com as mesmas regras de `set`. Carrega todos e só depois descarta os
/// duplicados, para que trocas entre ações sobrevivam à reabertura, qualquer que seja a ordem do arquivo.
fn load() {
    let Some(path) = file() else { return };
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let mut loaded: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        if let Some((id, combo)) = line.split_once('=') {
            let (id, combo) = (id.trim(), combo.trim());
            if action(id).is_some() && typable(combo) && reserved_by(combo).is_none() && (global_index(id).is_none() || global_key_ok(combo)) {
                loaded.insert(id.to_string(), combo.to_string());
            }
        }
    }
    if let Ok(mut g) = OVERRIDES.write() {
        *g = Some(loaded);
    }
    for a in all_actions() {
        if custom(a.id) && all_actions().any(|o| o.id != a.id && effective(o.id).eq_ignore_ascii_case(&effective(a.id))) {
            put(a.id, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os atalhos ficam num estado global: os testes que trocam atalho rodam um de cada vez e voltam ao padrão.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn padrao() {
        *OVERRIDES.write().unwrap() = None;
    }

    #[test]
    fn separa_modificadores_e_tecla_inclusive_o_mais() {
        assert_eq!(split("Ctrl+Shift+O"), (vec!["Ctrl", "Shift"], "O"));
        assert_eq!(split("Ctrl++"), (vec!["Ctrl"], "+"));
        assert_eq!(split("Ctrl+Shift++"), (vec!["Ctrl", "Shift"], "+"));
        assert_eq!(split("Esc"), (vec![], "Esc"));
        assert_eq!(display("Ctrl++"), "Ctrl +");
    }

    #[test]
    fn tecla_sem_ctrl_ou_alt_so_vale_se_for_de_funcao() {
        assert!(typable("Ctrl+K") && typable("Alt+1") && typable("F5") && typable("Shift+F12"));
        assert!(!typable("K") && !typable("Shift+K") && !typable("Fim"));
    }

    #[test]
    fn global_so_aceita_letra_numero_funcao_e_espaco() {
        assert!(global_key_ok("Ctrl+Alt+Space") && global_key_ok("Ctrl+Alt+P") && global_key_ok("Alt+9") && global_key_ok("Ctrl+F12"));
        assert!(!global_key_ok("Ctrl+Alt+F13") && !global_key_ok("Ctrl+,") && !global_key_ok("Ctrl+Alt+Home"));
    }

    #[test]
    fn reservados_valem_com_qualquer_modificador_nas_teclas_fixas() {
        assert_eq!(reserved_by("ctrl+=").as_deref(), Some("Escala da interface"));
        assert_eq!(reserved_by("Ctrl+Enter").as_deref(), Some("Enviar"));
        assert_eq!(reserved_by("Ctrl+V").as_deref(), Some(EDITING_LABEL));
        assert_eq!(reserved_by("Alt+Home").as_deref(), Some(EDITING_LABEL));
        assert!(reserved_by("Ctrl+K").is_none());
    }

    #[test]
    fn padroes_nao_conflitam_entre_si() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        padrao();
        for a in all_actions() {
            assert_eq!(conflict(a.id, a.default), None, "{} começa em conflito", a.id);
            assert!(typable(a.default), "{}", a.id);
        }
        for a in &GLOBAL {
            assert!(global_key_ok(a.default), "{}", a.id);
        }
        assert_eq!(global_index("g_panico"), Some(3));
        assert_eq!(global_index("palette"), None);
    }

    #[test]
    fn troca_recusa_conflito_e_restauracao_com_padrao_tomado() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        padrao();
        assert_eq!(set("nada", "Ctrl+J"), Err(ShortcutError::Unknown));
        assert_eq!(set("palette", "J"), Err(ShortcutError::NeedsModifier("J".into())));
        assert_eq!(set("g_panico", "Ctrl+Alt+,"), Err(ShortcutError::Unsupported("Ctrl+Alt+,".into())));
        assert_eq!(set("palette", "Ctrl+B"), Err(ShortcutError::Taken("Ctrl+B".into(), "Recolher barra lateral".into())));
        assert_eq!(set("palette", "Ctrl+C"), Err(ShortcutError::Taken("Ctrl+C".into(), EDITING_LABEL.into())));

        set("sidebar", "Ctrl+J").unwrap();
        set("palette", "Ctrl+B").unwrap();
        assert_eq!(effective("palette"), "Ctrl+B");
        assert!(custom("palette") && !custom("new_chat"));
        // o padrão da barra lateral (Ctrl+B) agora é da paleta: restaurar é recusado e nada muda
        assert_eq!(reset("sidebar"), Err(ShortcutError::DefaultTaken("Ctrl+B".into(), "Buscar conversas e notas".into())));
        assert_eq!(effective("sidebar"), "Ctrl+J");
        reset("palette").unwrap();
        reset("sidebar").unwrap();
        assert_eq!(effective("sidebar"), "Ctrl+B");
        assert!(ShortcutError::Taken("Ctrl+B".into(), "Recolher barra lateral".into()).message().contains("Ctrl B"));
        padrao();
    }
}
