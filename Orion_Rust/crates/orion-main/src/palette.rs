//! Regras da paleta (Ctrl K), da captura rápida (Ctrl Alt O) e da mini-janela (Ctrl Alt Espaço), sem interface.
//! Fiel à versão anterior (`orion-app/src/views/overlays.rs`): mesmas ações, mesmos atalhos e mesma busca.

use crate::model::Conv;
use serde_json::Value;

/// O que a paleta faz ao escolher um item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Conv { id: String, title: String },
    Note { path: String },
    NewChat,
    Settings,
    QuickCapture,
    Mini,
    GoMemory,
    GoApprovals,
    GoProjects,
    GoRoutines,
    /// Click to Do (F20.05): foto da tela para clicar no texto ou escolher uma área.
    ClickToDo,
    /// Gravar a reunião agora (F20.06), com indicador visível; parar gera a ata se você pedir.
    RecordMeeting,
    /// Ocultar ou mostrar a ilha de desktop (só existe com ela aberta).
    ToggleIsland,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub icon: &'static str,
    pub title: String,
    pub group: String,
    pub pick: Pick,
}

/// Nota achada no vault (resposta de `buscar_notas`: `[{"title","folder","path"}]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteHit {
    pub title: String,
    pub folder: String,
    pub path: String,
}

pub fn parse_notes(v: &Value) -> Vec<NoteHit> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|n| {
                    let path = n["path"].as_str()?.to_string();
                    let title = n["title"].as_str().map(str::to_string).unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".md").to_string());
                    Some(NoteHit { title, folder: n["folder"].as_str().unwrap_or("").into(), path })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A consulta vira busca nas notas só quando não é vazia nem começa por `>`.
pub fn wants_notes(query: &str) -> bool {
    let q = query.trim();
    !q.is_empty() && !q.starts_with('>')
}

const MAX_CONVS: usize = 6;
const MAX_NOTES: usize = 6;

/// Itens da paleta: conversas (até 6), notas (com consulta, até 6) e ações. `>` no começo restringe às ações.
pub fn items(query: &str, convs: &[Conv], notes: &[NoteHit], en: bool) -> Vec<Item> {
    let raw = query.trim().to_lowercase();
    let only_actions = raw.starts_with('>');
    let q = raw.trim_start_matches('>').trim().to_string();
    let mut out = vec![];
    if !only_actions {
        for c in convs.iter().filter(|c| q.is_empty() || c.title.to_lowercase().contains(&q)).take(MAX_CONVS) {
            out.push(Item { icon: "chat", title: crate::ui::conv_title(en, &c.title), group: format!("{} · {}", if en { "Chat" } else { "Conversa" }, crate::ui::day_label(en, &c.day)), pick: Pick::Conv { id: c.id.clone(), title: c.title.clone() } });
        }
        if !q.is_empty() {
            for n in notes.iter().take(MAX_NOTES) {
                let top = n.folder.split('/').next().unwrap_or("");
                out.push(Item { icon: "file", title: n.title.clone(), group: format!("{} · {top}", if en { "Note" } else { "Nota" }), pick: Pick::Note { path: n.path.clone() } });
            }
        }
    }
    let (act, go) = if en { ("Action", "Go to") } else { ("Ação", "Ir para") };
    let t = |pt: &str, e: &str| if en { e.to_string() } else { pt.to_string() };
    let actions = [
        ("plus", t("Nova conversa", "New chat"), act.to_string(), Pick::NewChat),
        ("tune", t("Configurações", "Settings"), act.to_string(), Pick::Settings),
        ("inbox", t("Captura rápida", "Quick capture"), format!("{act} · Ctrl + Alt + O"), Pick::QuickCapture),
        ("out", t("Mini-janela", "Mini window"), format!("{act} · Ctrl + Alt + {}", if en { "Space" } else { "Espaço" }), Pick::Mini),
        ("graph", format!("{go} {}", t("Memória", "Memory")), go.to_string(), Pick::GoMemory),
        ("shield", format!("{go} {}", t("Aprovações", "Approvals")), go.to_string(), Pick::GoApprovals),
        ("folder", format!("{go} {}", t("Projetos", "Projects")), go.to_string(), Pick::GoProjects),
        ("clock", format!("{go} {}", t("Rotinas", "Routines")), go.to_string(), Pick::GoRoutines),
        ("search", t("Click to Do: clicar na tela", "Click to Do: click on the screen"), format!("{act} · Ctrl + Alt + I"), Pick::ClickToDo),
        ("mic", t("Gravar reunião", "Record meeting"), act.to_string(), Pick::RecordMeeting),
    ];
    for (icon, title, group, pick) in actions {
        if q.is_empty() || format!("{title} {group}").to_lowercase().contains(&q) {
            out.push(Item { icon, title, group, pick });
        }
    }
    out
}

/// Ação da paleta para a ilha de desktop: "Ocultar a ilha" ou, já oculta, "Mostrar a ilha".
/// Some com a busca que não casa, como as outras ações.
pub fn island_item(query: &str, hidden: bool, en: bool) -> Option<Item> {
    let q = query.trim().to_lowercase();
    let q = q.trim_start_matches('>').trim();
    let title = match (hidden, en) {
        (false, false) => "Ocultar a ilha",
        (false, true) => "Hide the island",
        (true, false) => "Mostrar a ilha",
        (true, true) => "Show the island",
    };
    let group = if en { "Action" } else { "Ação" };
    let hay = format!("{title} {group} {}", if en { "dynamic island" } else { "dynamic island ilha" }).to_lowercase();
    (q.is_empty() || hay.contains(q)).then(|| Item { icon: "out", title: title.into(), group: group.into(), pick: Pick::ToggleIsland })
}

/// Move a seleção por `delta` com volta nas pontas; lista vazia fica em 0.
pub fn step(sel: usize, delta: i32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (sel as i32 + delta).rem_euclid(len as i32) as usize
}

// ---------- captura rápida ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapKind {
    Tarefa,
    Lembrete,
    Gasto,
    Nota,
}

pub const CAP_KINDS: [CapKind; 4] = [CapKind::Tarefa, CapKind::Lembrete, CapKind::Gasto, CapKind::Nota];

impl CapKind {
    pub fn key(self) -> &'static str {
        match self {
            CapKind::Tarefa => "tarefa",
            CapKind::Lembrete => "lembrete",
            CapKind::Gasto => "gasto",
            CapKind::Nota => "nota",
        }
    }

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (CapKind::Tarefa, false) => "Tarefa",
            (CapKind::Tarefa, true) => "Task",
            (CapKind::Lembrete, false) => "Lembrete",
            (CapKind::Lembrete, true) => "Reminder",
            (CapKind::Gasto, false) => "Gasto",
            (CapKind::Gasto, true) => "Expense",
            (CapKind::Nota, false) => "Nota",
            (CapKind::Nota, true) => "Note",
        }
    }
}

/// Linha que vai para `00 Inbox`: tarefa e lembrete como caixa de seleção, gasto e nota como item.
/// `None` se o texto estiver vazio (a captura nunca grava vazio).
pub fn capture_line(kind: CapKind, text: &str, date: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    Some(match kind {
        CapKind::Tarefa => format!("- [ ] {t}"),
        CapKind::Lembrete => format!("- [ ] {t} ⏰ {date}"),
        CapKind::Gasto => format!("- 💸 {t} ({date})"),
        CapKind::Nota => format!("- {t}"),
    })
}

// ---------- ditado ----------

/// Botão de microfone: desligado, gravando ou transcrevendo o que foi gravado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mic {
    #[default]
    Off,
    On,
    Transcribing,
}

/// O que a janela faz quando o ditado que ela começou acaba sem o clique dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationEnd {
    /// Ainda gravando (ou nada a fazer).
    Going,
    /// Acabou no tempo máximo ou com erro: busca o texto (ou o motivo).
    Fetch,
    /// Alguém cancelou (barra flutuante, ilha, pânico): só solta o botão.
    Release,
}

/// `seen` diz se esta gravação já foi vista ativa: o estado que chega logo depois do clique ainda pode ser
/// o do ditado anterior.
pub fn dictation_end(mic: Mic, seen: bool, status: &str) -> DictationEnd {
    if mic != Mic::On || !seen {
        return DictationEnd::Going;
    }
    match status {
        "starting" | "recording" => DictationEnd::Going,
        "transcribing" | "done" | "error" => DictationEnd::Fetch,
        _ => DictationEnd::Release,
    }
}

// ---------- atalhos ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Palette,
    QuickCapture,
    Mini,
    Settings,
}

/// Atalhos dentro da janela: Ctrl K, Ctrl vírgula, Ctrl Alt O e Ctrl Alt Espaço (os globais continuam no principal).
pub fn shortcut(ctrl: bool, alt: bool, shift: bool, key: &str) -> Option<Shortcut> {
    if !ctrl || shift {
        return None;
    }
    match (alt, key.to_lowercase().as_str()) {
        (false, "k") => Some(Shortcut::Palette),
        (false, ",") => Some(Shortcut::Settings),
        (true, "o") => Some(Shortcut::QuickCapture),
        (true, " ") => Some(Shortcut::Mini),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ditado_que_acaba_sozinho_solta_o_botao() {
        use DictationEnd::*;
        assert_eq!(dictation_end(Mic::On, true, "recording"), Going);
        assert_eq!(dictation_end(Mic::On, false, "done"), Going, "ainda é o estado do ditado anterior");
        assert_eq!(dictation_end(Mic::On, true, "transcribing"), Fetch, "tempo máximo: o texto está vindo");
        assert_eq!(dictation_end(Mic::On, true, "error"), Fetch, "o motivo aparece");
        assert_eq!(dictation_end(Mic::On, true, "stopped"), Release);
        assert_eq!(dictation_end(Mic::On, true, ""), Release);
        assert_eq!(dictation_end(Mic::Transcribing, true, "done"), Going, "o clique já está buscando");
        assert_eq!(dictation_end(Mic::Off, true, "done"), Going);
    }

    use serde_json::json;

    fn conv(id: &str, title: &str) -> Conv {
        Conv { id: id.into(), title: title.into(), day: "Hoje".into(), pinned: false }
    }

    #[test]
    fn sem_consulta_lista_conversas_e_acoes() {
        let convs = [conv("a", "Orion RAM"), conv("b", "Plano")];
        let v = items("", &convs, &[], false);
        assert_eq!(v[0].pick, Pick::Conv { id: "a".into(), title: "Orion RAM".into() });
        assert!(v.iter().any(|i| i.pick == Pick::QuickCapture && i.group.contains("Ctrl + Alt + O")));
        assert!(v.iter().any(|i| i.pick == Pick::Mini));
    }

    #[test]
    fn maior_que_restringe_as_acoes() {
        let convs = [conv("a", "Configurações do app")];
        let v = items(">config", &convs, &[], false);
        assert!(v.iter().all(|i| !matches!(i.pick, Pick::Conv { .. })));
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].pick, Pick::Settings);
    }

    #[test]
    fn consulta_filtra_conversas_e_traz_notas() {
        let convs = [conv("a", "Orion RAM"), conv("b", "Plano")];
        let notas = [NoteHit { title: "Decisões".into(), folder: "01 Projetos/Orion".into(), path: "01 Projetos/Orion/Decisões.md".into() }];
        let v = items("orion", &convs, &notas, false);
        assert_eq!(v.iter().filter(|i| matches!(i.pick, Pick::Conv { .. })).count(), 1);
        let n = v.iter().find(|i| matches!(i.pick, Pick::Note { .. })).unwrap();
        assert_eq!(n.group, "Nota · 01 Projetos");
        // sem consulta, notas não entram
        assert!(items("", &convs, &notas, false).iter().all(|i| !matches!(i.pick, Pick::Note { .. })));
    }

    #[test]
    fn conversas_param_em_seis() {
        let convs: Vec<_> = (0..10).map(|i| conv(&i.to_string(), "Chat")).collect();
        assert_eq!(items("", &convs, &[], false).iter().filter(|i| matches!(i.pick, Pick::Conv { .. })).count(), 6);
    }

    #[test]
    fn acao_da_ilha_alterna_o_nome_e_respeita_a_busca() {
        assert_eq!(island_item("", false, false).map(|i| i.title), Some("Ocultar a ilha".into()));
        assert_eq!(island_item(">ilha", true, false).map(|i| i.title), Some("Mostrar a ilha".into()));
        assert_eq!(island_item("island", false, true).map(|i| i.pick), Some(Pick::ToggleIsland));
        assert!(island_item("memória", false, false).is_none());
    }

    #[test]
    fn notas_do_vault_em_json() {
        let n = parse_notes(&json!([{"title":"A","folder":"x/y","path":"x/y/A.md"},{"path":"z/B.md"},{"title":"sem caminho"}]));
        assert_eq!(n.len(), 2);
        assert_eq!(n[1].title, "B");
        assert!(wants_notes("rust") && !wants_notes("  ") && !wants_notes(">nova"));
    }

    #[test]
    fn selecao_da_com_a_volta() {
        assert_eq!(step(0, -1, 3), 2);
        assert_eq!(step(2, 1, 3), 0);
        assert_eq!(step(0, 1, 0), 0);
    }

    #[test]
    fn captura_formata_por_tipo_e_recusa_vazio() {
        assert_eq!(capture_line(CapKind::Tarefa, "  pagar luz ", "2026-12-11").as_deref(), Some("- [ ] pagar luz"));
        assert_eq!(capture_line(CapKind::Lembrete, "ligar", "2026-12-11").as_deref(), Some("- [ ] ligar ⏰ 2026-12-11"));
        assert!(capture_line(CapKind::Gasto, "café 8", "2026-12-11").unwrap().contains("café 8"));
        assert_eq!(capture_line(CapKind::Nota, "ideia", "d").as_deref(), Some("- ideia"));
        assert_eq!(capture_line(CapKind::Nota, "   ", "d"), None);
    }

    #[test]
    fn atalhos_da_janela() {
        assert_eq!(shortcut(true, false, false, "k"), Some(Shortcut::Palette));
        assert_eq!(shortcut(true, false, false, "K"), Some(Shortcut::Palette));
        assert_eq!(shortcut(true, true, false, "o"), Some(Shortcut::QuickCapture));
        assert_eq!(shortcut(true, true, false, " "), Some(Shortcut::Mini));
        assert_eq!(shortcut(true, false, false, ","), Some(Shortcut::Settings));
        assert_eq!(shortcut(false, false, false, "k"), None);
        assert_eq!(shortcut(true, false, true, "k"), None);
    }
}
