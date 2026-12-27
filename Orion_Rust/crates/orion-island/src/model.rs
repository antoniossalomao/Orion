//! Regras sem interface: modos da ilha, foco e recolhimento, quadro do HUD, telemetria e formas SVG.
//! (REGRAS.md: a ilha só abre e cola o que foi aprovado; palmas só abrem; nunca aprovam nem executam;
//! o rosto é local e o quadro vive só na memória da janela.)
use serde_json::Value;

/// Largura de cada ombro côncavo que funde a ilha à borda superior da tela (como um notch).
pub const SHOULDER: f64 = 14.0;
/// Quanto a ilha demora para mudar de tamanho.
pub const MORPH_MS: u64 = 380;
/// Sem foco após chamar por som, a ilha recolhe depois disto (o Windows pode negar foco).
pub const SETTLE_MS: u64 = 6000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Compact,
    Desktop,
    Expanded,
    /// Verificação do Face ID da janela principal: aparece mesmo antes do login e com o Orion em foco.
    Face(FacePhase),
    /// F28: sessão do modo ao vivo aberta. A ilha vira a bolinha com a fase e o tempo.
    Live,
    /// Modo ao vivo com os controles à mostra (mouse em cima, chamada ou cartão esperando).
    LiveOpen,
}

/// Fase do Face ID mostrada na ilha; quem conduz a leitura é a janela principal
/// (REGRAS.md: o Face ID é opt-in e a senha continua como alternativa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacePhase {
    /// Pílula discreta na entrada: tocar começa a leitura.
    Standby,
    Reading,
    Success,
    Error,
}

impl FacePhase {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "standby" => Some(Self::Standby),
            "reading" => Some(Self::Reading),
            "success" => Some(Self::Success),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

impl Mode {
    /// Corpo da ilha, sem os ombros.
    pub fn body(self) -> (f64, f64) {
        match self {
            Self::Compact => (156.0, 36.0),
            Self::Desktop => (344.0, 60.0),
            Self::Expanded => (496.0, 264.0),
            Self::Face(FacePhase::Standby) => (156.0, 36.0),
            Self::Face(FacePhase::Reading) => (344.0, 64.0),
            Self::Face(FacePhase::Success) => (320.0, 64.0),
            Self::Face(FacePhase::Error) => (372.0, 72.0),
            Self::Live => (372.0, 44.0),
            Self::LiveOpen => (480.0, 190.0),
        }
    }

    /// Tamanho da janela: corpo mais um ombro de cada lado.
    pub fn size(self) -> (f64, f64) {
        let (w, h) = self.body();
        (w + 2.0 * SHOULDER, h)
    }

    /// Raio dos cantos de baixo, suave e proporcional à altura.
    pub fn bottom_radius(self) -> f64 {
        match self {
            Self::Compact | Self::Face(FacePhase::Standby) => 16.0,
            Self::Live => 22.0,
            Self::Desktop | Self::Face(_) => 24.0,
            Self::Expanded | Self::LiveOpen => 28.0,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Desktop => "desktop",
            Self::Expanded => "expanded",
            Self::Face(FacePhase::Standby) => "face standby",
            Self::Face(FacePhase::Reading) => "face reading",
            Self::Face(FacePhase::Success) => "face success",
            Self::Face(FacePhase::Error) => "face error",
            Self::Live => "live",
            Self::LiveOpen => "live open",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "compact" | "compacta" => Some(Self::Compact),
            "desktop" => Some(Self::Desktop),
            "expanded" | "expandida" => Some(Self::Expanded),
            "live" | "ao-vivo" => Some(Self::Live),
            "live-open" | "ao-vivo-aberta" => Some(Self::LiveOpen),
            _ => s.strip_prefix("face-").and_then(FacePhase::parse).map(Self::Face),
        }
    }
}

/// Caminho SVG do corpo: topo reto e colado à tela, ombros côncavos e cantos de baixo suaves.
/// Serve de referência do desenho (o CSS repete a mesma forma) e de máscara para a janela.
pub fn shape_path(w: f64, h: f64, s: f64, r: f64) -> String {
    let r = r.min(h / 2.0);
    format!(
        "M0 0H{w}A{s} {s} 0 0 0 {x1} {s}V{y1}A{r} {r} 0 0 1 {x2} {h}H{x3}A{r} {r} 0 0 1 {s} {y1}V{s}A{s} {s} 0 0 0 0 0Z",
        x1 = w - s,
        y1 = h - r,
        x2 = w - s - r,
        x3 = s + r,
    )
}

/// Eventos que mudam o estado da ilha de desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Contexto do Windows: `desktop` (nenhum app em primeiro plano) e `locked` (tela bloqueada).
    Context { desktop: bool, locked: bool },
    Focus(bool),
    /// Chamada por atalho, clique ou palmas.
    Wake,
    Collapse,
    /// Fim do prazo de foco: a chamada com esta geração e se a janela ganhou foco de verdade.
    Settle(u64, bool),
    /// A sessão do Orion abriu (`true`) ou fechou.
    Logged(bool),
    /// Face ID da janela principal: fase atual ou `None` quando não há verificação na tela.
    Face(Option<FacePhase>),
    /// A janela principal do Orion está em primeiro plano: a ilha some (o Face ID continua aparecendo).
    MainFocus(bool),
    /// Ocultada pela pessoa (paleta: "Ocultar a ilha"); o Face ID continua aparecendo.
    Hidden(bool),
    /// F28: sessão do modo ao vivo aberta (`on`) e se há cartão esperando a sua decisão (`card`).
    Live { on: bool, card: bool },
    /// Mouse em cima da ilha no modo ao vivo: mostra os controles.
    LiveHover(bool),
}

/// O que a janela precisa fazer depois de um evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Effect {
    /// Pede foco de teclado ao campo de texto.
    pub focus: bool,
    /// Agenda `Settle(geração)` para daqui a [`SETTLE_MS`].
    pub settle: Option<u64>,
    /// A janela inteira some/aparece.
    pub visibility: Option<bool>,
    /// Pede ao principal para mostrar a janela principal (chamada sem sessão).
    pub show_main: bool,
}

#[derive(Debug, Clone)]
pub struct Desk {
    pub mode: Mode,
    pub desktop: bool,
    pub focused: bool,
    pub locked: bool,
    pub logged: bool,
    pub shown: bool,
    pub face: Option<FacePhase>,
    pub main_focus: bool,
    pub hidden: bool,
    /// F28: modo ao vivo aberto, cartão esperando e mouse em cima (os três decidem `Live` ou `LiveOpen`).
    pub live: bool,
    pub live_card: bool,
    pub live_hover: bool,
    wake_generation: u64,
}

impl Default for Desk {
    fn default() -> Self {
        Self { mode: Mode::Desktop, desktop: true, focused: false, locked: false, logged: false, shown: false, face: None, main_focus: false, hidden: false, live: false, live_card: false, live_hover: false, wake_generation: 0 }
    }
}

impl Desk {
    /// Modo de repouso: texto no desktop vazio, cápsula curta quando há um app na frente.
    pub fn rest(&self) -> Mode {
        if self.desktop {
            Mode::Desktop
        } else {
            Mode::Compact
        }
    }

    /// Com a tela bloqueada nunca aparece. Verificando o Face ID, sempre aparece; com o modo ao vivo
    /// aberto também (é onde ficam Pausar e Encerrar), mesmo com o Orion em foco ou a ilha oculta; fora
    /// disso, só com sessão aberta, o Orion fora de foco e a ilha não ocultada.
    pub fn visible(&self) -> bool {
        !self.locked && (self.face.is_some() || self.logged && (self.live || !self.main_focus && !self.hidden))
    }

    pub fn apply(&mut self, ev: Event) -> Effect {
        let mut fx = Effect::default();
        match ev {
            Event::Logged(v) => {
                self.logged = v;
                self.focused = false;
                self.mode = if v { self.rest() } else { Mode::Compact };
            }
            Event::Context { desktop, locked } => {
                self.desktop = desktop;
                self.locked = locked;
                if locked || !self.logged {
                    self.focused = false;
                    self.mode = Mode::Compact;
                } else if !self.focused {
                    self.mode = self.rest();
                }
            }
            Event::Focus(f) => {
                self.focused = f;
                if !f {
                    self.mode = self.rest();
                }
            }
            Event::Face(f) => self.face = f,
            Event::MainFocus(f) => self.main_focus = f,
            Event::Hidden(h) => self.hidden = h,
            Event::Live { on, card } => {
                self.live = on;
                self.live_card = on && card;
                if !on {
                    self.live_hover = false;
                }
            }
            Event::LiveHover(h) => self.live_hover = h && self.live,
            Event::Wake if self.live && self.logged && !self.locked && self.face.is_none() => {
                // no modo ao vivo, chamar mostra os controles da sessão em vez do campo de texto
                self.live_hover = true;
            }
            Event::Wake => {
                if self.locked || self.face.is_some() {
                    return fx;
                }
                if !self.logged {
                    fx.show_main = true;
                    return fx;
                }
                self.focused = true;
                self.mode = Mode::Expanded;
                self.wake_generation = self.wake_generation.wrapping_add(1);
                fx.focus = true;
                fx.settle = Some(self.wake_generation);
            }
            Event::Collapse => {
                self.focused = false;
                self.live_hover = false;
                self.mode = self.rest();
            }
            Event::Settle(g, focused) => {
                // só vale para a mesma chamada; sem foco real, recolhe
                if g == self.wake_generation && self.mode == Mode::Expanded {
                    self.focused = focused;
                    if !focused {
                        self.mode = self.rest();
                    }
                }
            }
        }
        // o Face ID manda no formato, depois o modo ao vivo; sem eles volta ao repouso
        match self.face {
            Some(p) => {
                self.focused = false;
                self.mode = Mode::Face(p);
            }
            None if self.live && self.logged => {
                self.focused = false;
                self.mode = if self.live_card || self.live_hover { Mode::LiveOpen } else { Mode::Live };
            }
            None if matches!(self.mode, Mode::Face(_) | Mode::Live | Mode::LiveOpen) => self.mode = if self.logged { self.rest() } else { Mode::Compact },
            None => {}
        }
        let show = self.visible();
        if show != self.shown {
            self.shown = show;
            fx.visibility = Some(show);
        }
        fx
    }
}

// ---------------------------------------------------------------- HUD da câmera

/// Cor semântica de um texto ou de um traço do HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Acc,
    Ok,
    Danger,
    Dim,
    Faint,
}

impl Tone {
    pub fn class(self) -> &'static str {
        match self {
            Self::Acc => "t-acc",
            Self::Ok => "t-ok",
            Self::Danger => "t-danger",
            Self::Dim => "t-dim",
            Self::Faint => "t-faint",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Obj {
    pub label: String,
    pub confidence: f32,
    /// `[x, y, largura, altura]` de 0 a 1.
    pub bbox: [f32; 4],
}

/// Um quadro da câmera já analisado pelo núcleo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    /// Imagem pronta para o `<img>` (`data:image/jpeg;base64,…`); sem ela o HUD desenha um fundo cinza.
    pub img: Option<String>,
    pub face: Option<[f32; 4]>,
    /// 21 pontos da mão, de 0 a 1.
    pub hand: Option<Vec<[f32; 2]>>,
    pub landmarks: Option<Vec<[f32; 2]>>,
    pub objects: Vec<Obj>,
    pub cpu: Option<f32>,
    pub confidence: Option<f32>,
    pub accel: Option<String>,
    pub infer_ms: Option<f32>,
    pub face_accel: Option<String>,
    pub object_accel: Option<String>,
    pub object_ms: Option<f32>,
    pub awake: bool,
    pub note: Option<String>,
}

fn f4(v: &Value) -> Option<[f32; 4]> {
    let a = v.as_array()?;
    (a.len() == 4).then(|| [0, 1, 2, 3].map(|i| a[i].as_f64().unwrap_or(0.0) as f32))
}

fn pts(v: &Value) -> Option<Vec<[f32; 2]>> {
    let a = v.as_array()?;
    Some(a.iter().filter_map(|p| p.as_array().filter(|p| p.len() >= 2).map(|p| [p[0].as_f64().unwrap_or(0.0) as f32, p[1].as_f64().unwrap_or(0.0) as f32])).collect())
}

impl Frame {
    /// Quadro vindo do principal (`face_preview` / `camera_quadro`). Campos ausentes ficam vazios.
    pub fn from_json(v: &Value) -> Self {
        let num = |k: &str| v[k].as_f64().map(|n| n as f32);
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        Self {
            w: v["w"].as_u64().unwrap_or(0) as u32,
            h: v["h"].as_u64().unwrap_or(0) as u32,
            img: text("img"),
            face: f4(&v["face"]),
            hand: pts(&v["hand"]).filter(|p| p.len() == 21),
            landmarks: pts(&v["landmarks"]).filter(|p| !p.is_empty()),
            objects: v["objects"]
                .as_array()
                .map(|a| a.iter().filter_map(|o| Some(Obj { label: o["label"].as_str()?.into(), confidence: o["confidence"].as_f64()? as f32, bbox: f4(&o["bbox"])? })).collect())
                .unwrap_or_default(),
            cpu: num("cpu"),
            confidence: num("confidence"),
            accel: text("accel"),
            infer_ms: num("infer_ms"),
            face_accel: text("face_accel"),
            object_accel: text("object_accel"),
            object_ms: num("object_ms"),
            awake: v["awake"].as_bool().unwrap_or(false),
            note: text("note"),
        }
    }

    /// Altura do painel para uma largura, mantendo a proporção do quadro.
    pub fn height_for(&self, width: f64) -> f64 {
        (width * f64::from(self.h) / f64::from(self.w.max(1))).round()
    }
}

fn cpu_text(cpu: Option<f32>) -> String {
    cpu.map(|c| format!("{c:.0}%")).unwrap_or_else(|| "--".into())
}

/// Telemetria do Face ID: `[CONFIDENCE]` só quando já há modelo (no cadastro aparece só o processador).
pub fn face_telemetry(f: &Frame, tone: Tone) -> Vec<(String, Tone)> {
    let mut t = vec![];
    if let Some(c) = f.confidence {
        t.push((format!("[CONFIDENCE: {:.1}%]", c * 100.0), tone));
    }
    t.push((format!("[PROCESSOR: {} CPU]", cpu_text(f.cpu)), Tone::Dim));
    if let (Some(a), Some(ms)) = (&f.accel, f.infer_ms) {
        t.push((format!("[FACE: {} {ms:.0} ms]", a.to_uppercase()), Tone::Faint));
    }
    t
}

/// Estado do módulo de câmera: gesto em exibição ou o que o motor está fazendo.
pub fn camera_state(f: &Frame, gesture: Option<&str>) -> String {
    match (gesture, f.hand.is_some(), f.awake, f.accel.is_some()) {
        (Some(g), ..) => g.to_string(),
        (None, true, ..) => "TRACKING".into(),
        (None, false, true, _) => "SCANNING".into(),
        (None, false, false, true) => "STANDBY".into(),
        (None, false, false, false) => "OFF".into(),
    }
}

/// Telemetria do módulo de câmera: gesto, processador, motor de mãos, rosto e objetos.
pub fn camera_telemetry(f: &Frame, gesture: Option<&str>) -> Vec<(String, Tone)> {
    let mut t = vec![(format!("[GESTURE: {}]", camera_state(f, gesture)), if gesture.is_some() { Tone::Acc } else { Tone::Dim }), (format!("[PROCESSOR: {} CPU]", cpu_text(f.cpu)), Tone::Dim)];
    if let (Some(a), Some(ms)) = (&f.accel, f.infer_ms) {
        t.push((format!("[{}: {ms:.0} ms]", a.to_uppercase()), Tone::Faint));
    }
    if let Some(a) = &f.face_accel {
        t.push((format!("[FACE: {}]", a.to_uppercase()), Tone::Faint));
    }
    if let (Some(a), Some(ms)) = (&f.object_accel, f.object_ms) {
        t.push((format!("[OBJECTS: {} · {} {ms:.0} ms]", f.objects.len(), a.to_uppercase()), Tone::Faint));
    }
    t
}

/// Sem o motor de visão, gestos, rosto e objetos ficam parados e o painel oferece baixar tudo.
pub fn needs_vision_install(f: &Frame) -> bool {
    f.note.as_deref().is_some_and(|n| n.contains("recursos de visão"))
}

/// Quatro cantos em L em volta de um retângulo, com braço de `arm` px.
pub fn corners_path(x: f64, y: f64, w: f64, h: f64, arm: f64) -> String {
    let (r, b) = (x + w, y + h);
    format!("M{} {y}H{x}V{}M{} {y}H{r}V{}M{} {b}H{r}V{}M{} {b}H{x}V{}", x + arm, y + arm, r - arm, y + arm, r - arm, b - arm, x + arm, b - arm)
}

/// Retângulo de um rosto normalizado em pixels, com folga em volta (como o recorte da série).
pub fn face_rect(face: [f32; 4], w: f64, h: f64) -> (f64, f64, f64, f64) {
    let m = 0.08;
    let [x, y, fw, fh] = face.map(f64::from);
    ((x - fw * m) * w, (y - fh * m) * h, fw * (1.0 + 2.0 * m) * w, fh * (1.0 + 2.0 * m) * h)
}

/// Ligações dos 21 pontos do MediaPipe Hands: palma, polegar, indicador, médio, anelar, mínimo.
pub const HAND_CHAINS: [&[usize]; 6] = [&[0, 5, 9, 13, 17, 0], &[0, 1, 2, 3, 4], &[5, 6, 7, 8], &[9, 10, 11, 12], &[13, 14, 15, 16], &[17, 18, 19, 20]];
pub const FINGERTIPS: [usize; 5] = [4, 8, 12, 16, 20];

/// Retângulo em volta da mão (px), com 8 px de folga.
pub fn hand_rect(points: &[[f32; 2]], w: f64, h: f64) -> Option<(f64, f64, f64, f64)> {
    if points.is_empty() {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in points {
        let (x, y) = (f64::from(p[0]) * w, f64::from(p[1]) * h);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Some((x0 - 8.0, y0 - 8.0, x1 - x0 + 16.0, y1 - y0 + 16.0))
}

/// Pontos de uma cadeia da mão em pixels, no formato do atributo `points` do SVG.
pub fn chain_points(points: &[[f32; 2]], chain: &[usize], w: f64, h: f64) -> String {
    chain.iter().filter_map(|&i| points.get(i)).map(|p| format!("{:.1},{:.1}", f64::from(p[0]) * w, f64::from(p[1]) * h)).collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------- voz ao vivo

/// Texto do estado da voz ao vivo.
pub fn voice_label(status: &str) -> &'static str {
    match status {
        "recording" => "Gravando…",
        "transcribing" => "Transcrevendo…",
        "thinking" => "Pensando…",
        "speaking" => "Falando…",
        _ => "Voz",
    }
}

/// Texto da pílula de voz: estado e, depois, a resposta ou a transcrição.
pub fn voice_line(status: &str, reply: Option<&str>, transcript: Option<&str>) -> String {
    let detail = reply.filter(|s| !s.is_empty()).or(transcript).unwrap_or("");
    if detail.is_empty() {
        voice_label(status).to_string()
    } else {
        format!("{} · {detail}", voice_label(status))
    }
}

/// Corta um texto longo para caber numa linha, com reticências.
pub fn ellipsize(s: &str, max_chars: usize) -> String {
    let flat: String = s.chars().map(|c| if matches!(c, '\n' | '#' | '*') { ' ' } else { c }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else {
        let cut: String = flat.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Quadro de exemplo (prévia e testes): rosto no centro e, se pedido, uma palma aberta à direita.
pub fn sample_frame(confidence: Option<f32>, hand: bool) -> Frame {
    let hand = hand.then(|| {
        let mut p = vec![[0.80, 0.90]];
        for (dx, dy) in [(-0.07, -0.10), (-0.10, -0.22), (-0.13, -0.32), (-0.15, -0.40), (-0.02, -0.28), (-0.03, -0.42), (-0.04, -0.52), (-0.045, -0.60), (0.02, -0.26), (0.03, -0.40), (0.035, -0.50), (0.04, -0.58), (0.06, -0.22), (0.08, -0.34), (0.095, -0.43), (0.105, -0.5)] {
            p.push([0.80 + dx, 0.90 + dy]);
        }
        while p.len() < 21 {
            p.push([0.85, 0.5]);
        }
        p
    });
    Frame { w: 640, h: 480, face: Some([0.36, 0.2, 0.28, 0.5]), hand, cpu: Some(if confidence.is_some() { 4.0 } else { 2.0 }), confidence, accel: Some("directml".into()), infer_ms: Some(4.0), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn logged() -> Desk {
        let mut d = Desk::default();
        d.apply(Event::Logged(true));
        d
    }

    #[test]
    fn tamanhos_incluem_os_ombros() {
        assert_eq!(Mode::Compact.size(), (184.0, 36.0));
        assert_eq!(Mode::Desktop.size(), (372.0, 60.0));
        assert_eq!(Mode::Expanded.size(), (524.0, 264.0));
    }

    #[test]
    fn forma_comeca_e_termina_no_canto_do_topo() {
        let d = shape_path(372.0, 60.0, SHOULDER, 24.0);
        assert!(d.starts_with("M0 0H372A14 14 0 0 0 358 14V36"));
        assert!(d.ends_with("A14 14 0 0 0 0 0Z"));
    }

    #[test]
    fn so_aparece_com_sessao_e_tela_desbloqueada() {
        let mut d = Desk::default();
        assert!(!d.visible());
        assert_eq!(d.apply(Event::Logged(true)).visibility, Some(true));
        assert_eq!(d.apply(Event::Context { desktop: true, locked: true }).visibility, Some(false));
        assert_eq!(d.apply(Event::Context { desktop: true, locked: false }).visibility, Some(true));
    }

    #[test]
    fn app_na_frente_vira_capsula_curta() {
        let mut d = logged();
        d.apply(Event::Context { desktop: false, locked: false });
        assert_eq!(d.mode, Mode::Compact);
        d.apply(Event::Context { desktop: true, locked: false });
        assert_eq!(d.mode, Mode::Desktop);
    }

    #[test]
    fn chamar_expande_pede_foco_e_recolhe_se_o_foco_for_negado() {
        let mut d = logged();
        let fx = d.apply(Event::Wake);
        assert_eq!(d.mode, Mode::Expanded);
        assert!(fx.focus);
        let g = fx.settle.unwrap();
        d.apply(Event::Settle(g, false));
        assert_eq!(d.mode, Mode::Desktop, "sem foco, recolhe");
    }

    #[test]
    fn prazo_antigo_nao_recolhe_uma_chamada_nova() {
        let mut d = logged();
        let velho = d.apply(Event::Wake).settle.unwrap();
        let novo = d.apply(Event::Wake).settle.unwrap();
        assert_ne!(velho, novo);
        d.apply(Event::Settle(velho, false));
        assert_eq!(d.mode, Mode::Expanded);
    }

    #[test]
    fn com_foco_o_prazo_nao_recolhe_e_perder_foco_recolhe() {
        let mut d = logged();
        let g = d.apply(Event::Wake).settle.unwrap();
        d.apply(Event::Settle(g, true));
        assert_eq!(d.mode, Mode::Expanded);
        d.apply(Event::Focus(false));
        assert_eq!(d.mode, Mode::Desktop);
    }

    #[test]
    fn chamar_sem_sessao_mostra_a_janela_principal_e_bloqueado_nao_faz_nada() {
        let mut d = Desk::default();
        assert!(d.apply(Event::Wake).show_main);
        let mut d = logged();
        d.apply(Event::Context { desktop: true, locked: true });
        assert_eq!(d.apply(Event::Wake), Effect::default());
        assert_ne!(d.mode, Mode::Expanded);
    }

    #[test]
    fn face_id_aparece_antes_do_login_e_com_o_orion_em_foco() {
        let mut d = Desk::default();
        d.apply(Event::MainFocus(true));
        assert_eq!(d.apply(Event::Face(Some(FacePhase::Standby))).visibility, Some(true));
        assert_eq!(d.mode, Mode::Face(FacePhase::Standby));
        d.apply(Event::Face(Some(FacePhase::Reading)));
        assert_eq!(d.mode, Mode::Face(FacePhase::Reading));
        assert_eq!(d.apply(Event::Wake), Effect::default(), "lendo, tocar não abre o painel");
        d.apply(Event::Logged(true));
        assert_eq!(d.mode, Mode::Face(FacePhase::Reading), "o Face ID manda no formato até terminar");
        assert_eq!(d.apply(Event::Face(None)).visibility, Some(false), "com o Orion em foco, some ao terminar");
        assert_eq!(d.mode, Mode::Desktop);
        d.apply(Event::Context { desktop: true, locked: true });
        d.apply(Event::Face(Some(FacePhase::Standby)));
        assert!(!d.visible(), "tela bloqueada nunca mostra");
    }

    #[test]
    fn foco_no_orion_e_ocultar_escondem_a_ilha() {
        let mut d = logged();
        assert_eq!(d.apply(Event::MainFocus(true)).visibility, Some(false));
        assert_eq!(d.apply(Event::MainFocus(false)).visibility, Some(true));
        assert_eq!(d.apply(Event::Hidden(true)).visibility, Some(false));
        d.apply(Event::Face(Some(FacePhase::Error)));
        assert!(d.visible(), "ocultada, a verificação do Face ID ainda aparece");
        d.apply(Event::Face(None));
        assert!(!d.visible());
        assert_eq!(d.apply(Event::Hidden(false)).visibility, Some(true));
    }

    #[test]
    fn modo_ao_vivo_vira_bolinha_e_abre_com_mouse_chamada_ou_cartao() {
        let mut d = logged();
        d.apply(Event::MainFocus(true));
        d.apply(Event::Hidden(true));
        assert!(!d.visible());
        let fx = d.apply(Event::Live { on: true, card: false });
        assert_eq!(d.mode, Mode::Live);
        // a sessão aparece mesmo com o Orion em foco e a ilha oculta: é onde ficam Pausar e Encerrar
        assert_eq!(fx.visibility, Some(true));
        d.apply(Event::LiveHover(true));
        assert_eq!(d.mode, Mode::LiveOpen);
        d.apply(Event::LiveHover(false));
        assert_eq!(d.mode, Mode::Live);
        let fx = d.apply(Event::Wake);
        assert_eq!(d.mode, Mode::LiveOpen);
        assert!(!fx.focus);
        d.apply(Event::Collapse);
        d.apply(Event::Live { on: true, card: true });
        assert_eq!(d.mode, Mode::LiveOpen);
        // o Face ID tem a vez
        d.apply(Event::Face(Some(FacePhase::Reading)));
        assert_eq!(d.mode, Mode::Face(FacePhase::Reading));
        d.apply(Event::Face(None));
        assert_eq!(d.mode, Mode::LiveOpen);
        let fx = d.apply(Event::Live { on: false, card: false });
        assert!(!matches!(d.mode, Mode::Live | Mode::LiveOpen));
        assert_eq!(fx.visibility, Some(false));
    }

    #[test]
    fn formas_do_face_id() {
        assert_eq!(Mode::parse("face-reading"), Some(Mode::Face(FacePhase::Reading)));
        assert_eq!(Mode::Face(FacePhase::Standby).size(), Mode::Compact.size());
        assert_eq!(Mode::Face(FacePhase::Error).key(), "face error");
    }

    #[test]
    fn quadro_do_json() {
        let hand: Vec<Value> = (0..21).map(|i| json!([i as f64 / 21.0, 0.5])).collect();
        let f = Frame::from_json(&json!({"w":640,"h":480,"face":[0.4,0.3,0.2,0.3],"hand":hand,"cpu":4.0,"confidence":0.624,"accel":"directml","infer_ms":4.0,
            "objects":[{"label":"cup","confidence":0.8,"bbox":[0.1,0.1,0.2,0.2]}]}));
        assert_eq!((f.w, f.h), (640, 480));
        assert_eq!(f.hand.as_ref().map(Vec::len), Some(21));
        assert_eq!(f.objects.len(), 1);
        assert_eq!(f.height_for(360.0), 270.0);
        let mal = Frame::from_json(&json!({"hand":[[0.1,0.1]]}));
        assert!(mal.hand.is_none(), "mão com menos de 21 pontos é ignorada");
    }

    #[test]
    fn telemetria_do_face_id_e_da_camera() {
        let f = Frame { confidence: Some(0.624), cpu: Some(4.0), accel: Some("directml".into()), infer_ms: Some(4.0), ..Default::default() };
        let t = face_telemetry(&f, Tone::Acc);
        assert_eq!(t[0].0, "[CONFIDENCE: 62.4%]");
        assert_eq!(t[1].0, "[PROCESSOR: 4% CPU]");
        assert_eq!(t[2].0, "[FACE: DIRECTML 4 ms]");
        let sem_modelo = face_telemetry(&Frame::default(), Tone::Acc);
        assert_eq!(sem_modelo.len(), 1, "no cadastro só aparece o processador");
        assert_eq!(sem_modelo[0].0, "[PROCESSOR: -- CPU]");
        let c = camera_telemetry(&f, Some("OPEN PALM"));
        assert_eq!(c[0], ("[GESTURE: OPEN PALM]".to_string(), Tone::Acc));
        assert_eq!(camera_state(&f, None), "STANDBY");
        assert_eq!(camera_state(&Frame::default(), None), "OFF");
        assert_eq!(camera_state(&Frame { awake: true, ..Default::default() }, None), "SCANNING");
    }

    #[test]
    fn cantos_e_retangulos() {
        assert_eq!(corners_path(10.0, 10.0, 100.0, 50.0, 14.0), "M24 10H10V24M96 10H110V24M96 60H110V46M24 60H10V46");
        let (x, y, w, h) = face_rect([0.5, 0.25, 0.25, 0.5], 400.0, 200.0);
        assert!((x - 192.0).abs() < 0.01 && (y - 42.0).abs() < 0.01 && (w - 116.0).abs() < 0.01 && (h - 116.0).abs() < 0.01);
        assert!(hand_rect(&[], 1.0, 1.0).is_none());
    }

    #[test]
    fn voz_ao_vivo() {
        assert_eq!(voice_line("recording", None, None), "Gravando…");
        assert_eq!(voice_line("speaking", Some("Oi"), Some("ola")), "Falando… · Oi");
        assert_eq!(voice_line("x", None, Some("ola")), "Voz · ola");
    }

    #[test]
    fn reticencias() {
        assert_eq!(ellipsize("# Título\n**ok**", 40), "Título ok");
        assert_eq!(ellipsize("abcdefghij", 5), "abcd…");
    }
}
