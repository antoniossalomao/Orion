//! Maestro: canvas infinito com espaços, chats, notas, páginas, molduras e as tarefas que o Maestro monta.
//!
//! Regras herdadas (REGRAS.md): a saída de um chat só entra em outro por clique na seta, como dado; o chat do
//! nó só lê e propõe; aprovação só por canal autenticado. Só em 100% os nós mostram o conteúdo; abaixo disso
//! a tela vira mapa de cartões. Posição e tamanho se alinham à grade de 8.
//!
//! Operações com o núcleo: `canvas_carregar` → `{espacos:[{id,nome}], atual, maestro, nos:[…], setas:[{id,a,b}],
//! missoes:[{id,pedido,estado}]}`; `canvas_chat {id,text,agent,model}` → `{text}`; avisos `canvas_mover`,
//! `canvas_tamanho`, `canvas_novo`, `canvas_apagar`, `canvas_seta`, `canvas_nota`, `canvas_titulo`, `canvas_agente`,
//! `canvas_espaco`, `maestro_planejar {pedido,maestro}`, `maestro_cancelar {id}`, `abrir_url {url}`.
use crate::link::Link;
use crate::lista::{copy_text, ic, load, s, spin, tr};
use crate::model::bold_spans;
use dioxus::html::geometry::WheelDelta;
use dioxus::prelude::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

pub const GRID: f64 = 8.0;
pub const HEAD: f64 = 40.0;
pub const ZOOM_STEPS: [f64; 7] = [1.0, 0.85, 0.7, 0.55, 0.4, 0.3, 0.2];
pub const ZOOM_MIN: f64 = 0.2;
const AGENTS: [(&str, &str); 3] = [("orion", "Orion"), ("claude", "Claude"), ("codex", "Codex")];
const CLAUDE_MODELS: [(&str, &str); 3] = [("sonnet", "Sonnet"), ("opus", "Opus"), ("haiku", "Haiku")];

#[derive(Clone, PartialEq, Default, Debug)]
pub struct CMsg {
    /// user | ai | dado | erro
    pub role: String,
    pub text: String,
    pub from: String,
    pub model: String,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Node {
    pub id: String,
    pub space: String,
    /// chat | tarefa | nota | pagina | moldura
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub title: String,
    pub text: String,
    pub url: String,
    pub agent: String,
    pub model: String,
    pub effort: String,
    pub state: String,
    pub out: String,
    pub mission: String,
    pub mission_state: String,
    pub by_maestro: bool,
    pub msgs: Vec<CMsg>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Edge {
    pub id: String,
    pub a: String,
    pub b: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Mission {
    pub id: String,
    pub request: String,
    pub state: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Space {
    pub id: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Debug)]
enum Drag {
    Pan { sx: f64, sy: f64, px: f64, py: f64 },
    Node { sx: f64, sy: f64, items: Vec<(String, f64, f64)> },
    Resize { id: String, sx: f64, sy: f64, w: f64, h: f64 },
    Link { from: String, cx: f64, cy: f64 },
}

// ---------- regras sem interface ----------

pub fn snap(v: f64) -> f64 {
    (v / GRID).round() * GRID
}

pub fn min_size(kind: &str) -> (f64, f64) {
    match kind {
        "chat" => (320.0, 280.0),
        "nota" => (200.0, 120.0),
        "pagina" => (260.0, 130.0),
        "tarefa" => (260.0, 150.0),
        _ => (160.0, 100.0),
    }
}

pub fn default_size(kind: &str) -> (f64, f64) {
    match kind {
        "chat" => (440.0, 380.0),
        "nota" => (260.0, 170.0),
        "pagina" => (320.0, 150.0),
        "tarefa" => (320.0, 210.0),
        _ => (400.0, 300.0),
    }
}

/// Próximo degrau de zoom: `dir` > 0 afasta, < 0 aproxima.
pub fn step_zoom(z: f64, dir: i32) -> f64 {
    if dir > 0 {
        ZOOM_STEPS.iter().copied().find(|s| *s < z - 0.01).unwrap_or(ZOOM_MIN)
    } else {
        ZOOM_STEPS.iter().rev().copied().find(|s| *s > z + 0.01).unwrap_or(1.0)
    }
}

/// Enquadra os nós numa área `(sw, sh)`: devolve `(zoom, pan)`. Nunca passa de 100%.
pub fn fit(nodes: &[&Node], sw: f64, sh: f64) -> (f64, (f64, f64)) {
    if nodes.is_empty() {
        return (1.0, (0.0, 0.0));
    }
    let (minx, miny) = nodes.iter().fold((f64::MAX, f64::MAX), |a, n| (a.0.min(n.x), a.1.min(n.y)));
    let (maxx, maxy) = nodes.iter().fold((f64::MIN, f64::MIN), |a, n| (a.0.max(n.x + n.w), a.1.max(n.y + n.h)));
    let (bw, bh) = ((maxx - minx).max(1.0), (maxy - miny).max(1.0));
    let z = (0.92 * (sw / bw).min(sh / bh)).clamp(ZOOM_MIN, 1.0);
    (z, ((sw - bw * z) / 2.0 - minx * z, (sh - bh * z) / 2.0 - miny * z))
}

/// Curva de Bézier da seta: sai do meio do lado direito de `a` e entra no meio do esquerdo de `b`.
pub fn curve(a: &Node, b: &Node) -> [(f64, f64); 4] {
    let (p0, p3) = ((a.x + a.w, a.y + a.h / 2.0), (b.x, b.y + b.h / 2.0));
    let d = ((p3.0 - p0.0).abs() / 2.0).max(60.0);
    [p0, (p0.0 + d, p0.1), (p3.0 - d, p3.1), p3]
}

pub fn bezier_at(c: &[(f64, f64); 4], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let x = u * u * u * c[0].0 + 3.0 * u * u * t * c[1].0 + 3.0 * u * t * t * c[2].0 + t * t * t * c[3].0;
    let y = u * u * u * c[0].1 + 3.0 * u * u * t * c[1].1 + 3.0 * u * t * t * c[2].1 + t * t * t * c[3].1;
    (x, y)
}

fn agent_label(n: &Node) -> String {
    let base = AGENTS.iter().find(|a| a.0 == n.agent).map(|a| a.1).unwrap_or("Orion");
    match (n.agent.as_str(), n.model.as_str()) {
        ("claude", m) => format!("{base} {}", CLAUDE_MODELS.iter().find(|c| c.0 == m).map(|c| c.1).unwrap_or("Sonnet")),
        _ => base.to_string(),
    }
}

/// Primeira linha útil do nó, para o mapa.
pub fn summary(n: &Node) -> String {
    let raw = match n.kind.as_str() {
        "chat" => n.msgs.iter().rev().find(|m| m.role == "ai" || m.role == "user").map(|m| m.text.clone()).unwrap_or_default(),
        "tarefa" => n.out.clone(),
        "nota" => n.text.clone(),
        "pagina" => n.url.clone(),
        _ => String::new(),
    };
    raw.replace(['*', '`', '#'], "").chars().take(220).collect()
}

fn has_content(n: &Node) -> bool {
    !n.msgs.is_empty() || !n.text.trim().is_empty() || !n.out.is_empty() || !n.url.is_empty()
}

fn dot_color(n: &Node, busy: bool) -> &'static str {
    match n.kind.as_str() {
        "tarefa" => match n.state.as_str() {
            "ok" => "#74cfae",
            "rodando" => "#4a8c99",
            "falhou" => "#f07c88",
            _ => "#4a4f57",
        },
        "chat" if busy => "#4a8c99",
        "nota" => "#a9aeb6",
        "pagina" => "#7d9be0",
        "chat" if n.msgs.iter().any(|m| m.role == "ai") => "#7d838c",
        _ => "#4a4f57",
    }
}

fn state_label(en: bool, st: &str) -> &'static str {
    match (st, en) {
        ("ok", false) => "pronto",
        ("ok", true) => "done",
        ("rodando", false) => "rodando",
        ("rodando", true) => "running",
        ("falhou", false) => "falhou",
        ("falhou", true) => "failed",
        ("pulada", false) => "pulada",
        ("pulada", true) => "skipped",
        (_, false) => "pendente",
        (_, true) => "pending",
    }
}

/// Esforço da tarefa; o núcleo guarda `baixo`, `medio` e `alto`.
fn effort_label(en: bool, effort: &str) -> &str {
    match effort {
        "baixo" => tr(en, "baixo", "low"),
        "medio" => tr(en, "médio", "medium"),
        "alto" => tr(en, "alto", "high"),
        other => other,
    }
}

fn label_of(en: bool, n: &Node) -> String {
    match n.kind.as_str() {
        "chat" => format!("{} · {}", tr(en, "Chat", "Chat"), agent_label(n)),
        "tarefa" => format!("{} · {}", n.agent, effort_label(en, &n.effort)),
        "nota" => tr(en, "Nota", "Note").into(),
        "pagina" => tr(en, "Página", "Page").into(),
        _ => tr(en, "Moldura", "Frame").into(),
    }
}

/// Bloco de texto de uma resposta: parágrafo, item numerado ou item de lista.
#[derive(Debug, PartialEq)]
pub enum Block {
    P(String),
    Num(String, String),
    Bullet(String),
}

/// Markdown mínimo das respostas: parágrafos, `1.` e `-`; o negrito (`**`) fica para quem desenha.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let num = line.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        if let Some((n, rest)) = num {
            out.push(Block::Num(n.to_string(), rest.to_string()));
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            out.push(Block::Bullet(rest.to_string()));
        } else {
            out.push(Block::P(line.to_string()));
        }
    }
    out
}

fn rich(text: &str) -> Element {
    let spans = bold_spans(text);
    rsx! { for (i, (b, t)) in spans.into_iter().enumerate() { if b { b { key: "{i}", "{t}" } } else { span { key: "{i}", "{t}" } } } }
}

fn md(text: &str) -> Element {
    rsx! {
        for (i, b) in blocks(text).into_iter().enumerate() {
            match b {
                Block::P(t) => rsx! { p { key: "{i}", {rich(&t)} } },
                Block::Num(n, t) => rsx! { p { class: "li", key: "{i}", span { class: "n", "{n}." } span { {rich(&t)} } } },
                Block::Bullet(t) => rsx! { p { class: "li", key: "{i}", span { class: "n", "•" } span { {rich(&t)} } } },
            }
        }
    }
}

// ---------- dados ----------

fn node_from(v: &Value, space: &str) -> Node {
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let kind = s(v, "kind");
    let (dw, dh) = default_size(&kind);
    Node {
        id: s(v, "id"),
        space: if s(v, "espaco").is_empty() { space.to_string() } else { s(v, "espaco") },
        x: f("x"),
        y: f("y"),
        w: if f("w") > 0.0 { f("w") } else { dw },
        h: if f("h") > 0.0 { f("h") } else { dh },
        title: s(v, "title"),
        text: s(v, "text"),
        url: s(v, "url"),
        agent: if s(v, "agent").is_empty() { "orion".into() } else { s(v, "agent") },
        model: s(v, "model"),
        effort: s(v, "effort"),
        state: s(v, "state"),
        out: s(v, "out"),
        mission: s(v, "mission"),
        mission_state: s(v, "mission_state"),
        by_maestro: v["by_maestro"].as_bool().unwrap_or(false),
        msgs: v["msgs"].as_array().map(|a| a.iter().map(|m| CMsg { role: s(m, "role"), text: s(m, "text"), from: s(m, "from"), model: s(m, "model") }).collect()).unwrap_or_default(),
        kind,
    }
}

/// Exemplo da prévia: o mesmo canvas dos prints do iced (auditoria do site, missão do cache, nota e página).
pub fn sample() -> Value {
    json!({
        "espacos":[{"id":"principal","nome":"Maestro"},{"id":"outro","nome":"Portfólio"}],
        "atual":"principal","maestro":"claude",
        "nos":[
            {"id":"f1","kind":"moldura","x":-30,"y":490,"w":1180,"h":450,"title":"Missão: cache do gateway"},
            {"id":"c1","kind":"chat","x":0,"y":0,"w":440,"h":380,"title":"Auditoria do site","agent":"claude","model":"sonnet","msgs":[
                {"role":"user","text":"Audite a página inicial: o que atrapalha a primeira leitura?"},
                {"role":"ai","model":"Claude Sonnet","text":"Três pontos que **atrapalham a primeira leitura**:\n\n1. **Texto de apoio some no céu claro.** O contraste fica abaixo do mínimo.\n2. **Menu com seis itens** e o contato só no rodapé.\n3. **Galeria carrega tudo de uma vez** e pesa no celular."}]},
            {"id":"c2","kind":"chat","x":520,"y":0,"w":440,"h":380,"title":"Acessibilidade","agent":"orion","msgs":[
                {"role":"dado","from":"Auditoria do site","text":"Três pontos: texto de apoio some no céu claro, menu com seis itens, galeria pesada."}]},
            {"id":"t1","kind":"tarefa","x":0,"y":520,"w":320,"h":210,"title":"Pesquisar estratégias de cache","agent":"orion","effort":"baixo","state":"ok","out":"LRU com teto de 64 MB e invalidação por versão do modelo.","mission":"m1","mission_state":"rodando","by_maestro":true},
            {"id":"t2","kind":"tarefa","x":390,"y":520,"w":320,"h":210,"title":"Propor o módulo de cache","agent":"codex","effort":"alto","state":"rodando","mission":"m1","mission_state":"rodando","by_maestro":true},
            {"id":"t3","kind":"tarefa","x":390,"y":770,"w":320,"h":210,"title":"Revisar a proposta","agent":"claude","effort":"medio","state":"pendente","mission":"m1","mission_state":"rodando","by_maestro":true},
            {"id":"n1","kind":"nota","x":780,"y":520,"w":260,"h":170,"title":"Decisão","text":"Manter a estrutura atual e ajustar só o texto de apoio.","by_maestro":true},
            {"id":"p1","kind":"pagina","x":780,"y":740,"w":320,"h":150,"title":"Guia de contraste","url":"https://www.w3.org/WAI/WCAG22/quickref/","by_maestro":true}],
        "setas":[{"id":"e1","a":"c1","b":"c2"},{"id":"e2","a":"t1","b":"t2"},{"id":"e3","a":"t1","b":"t3"}],
        "missoes":[{"id":"m1","pedido":"Pesquisar caches de resposta para o gateway e propor a implementação em Rust","estado":"rodando"}]
    })
}

// ---------- estado ----------

#[derive(Clone, Copy, PartialEq)]
struct Cv {
    link: Signal<Link>,
    en: bool,
    nodes: Signal<Vec<Node>>,
    edges: Signal<Vec<Edge>>,
    missions: Signal<Vec<Mission>>,
    spaces: Signal<Vec<Space>>,
    cur: Signal<String>,
    pan: Signal<(f64, f64)>,
    zoom: Signal<f64>,
    sel: Signal<Vec<String>>,
    sel_edge: Signal<Option<String>>,
    drag: Signal<Option<Drag>>,
    confirm: Signal<Option<Vec<String>>>,
    drafts: Signal<HashMap<String, String>>,
    busy: Signal<HashSet<String>>,
    stage: Signal<(f64, f64)>,
    origin: Signal<(f64, f64)>,
    mounted: Signal<Option<Rc<MountedData>>>,
    seq: Signal<u32>,
    maestro: Signal<String>,
    mission_in: Signal<String>,
    menu: Signal<bool>,
    rename: Signal<Option<String>>,
    /// Última mudança local mandada ao núcleo; a leitura periódica espera ela assentar para não desfazer o que a pessoa digita.
    touched: Signal<Option<std::time::Instant>>,
}

impl Cv {
    fn notify(&self, op: &'static str, arg: Value) {
        let mut touched = self.touched;
        touched.set(Some(std::time::Instant::now()));
        crate::lista::tell(&self.link.peek(), op, arg);
    }

    /// Sem mudança local nos últimos 3 s: a leitura do núcleo pode substituir o canvas.
    fn settled(&self) -> bool {
        self.touched.peek().is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
    }

    /// Apaga o espaço atual e os nós dele; volta para o primeiro espaço que sobrar.
    fn drop_space(mut self) {
        let c = self.cur.peek().clone();
        self.notify("canvas_espaco", json!({"op":"apagar","id":c}));
        self.spaces.write().retain(|s| s.id != c);
        self.nodes.write().retain(|n| n.space != c);
        let first = self.spaces.peek().first().map(|s| s.id.clone()).unwrap_or_default();
        self.cur.set(first);
    }

    fn upd(mut self, id: &str, f: impl FnOnce(&mut Node)) {
        if let Some(n) = self.nodes.write().iter_mut().find(|n| n.id == id) {
            f(n);
        }
    }

    fn measure(self) {
        let mut stage = self.stage;
        let mut origin = self.origin;
        if let Some(m) = self.mounted.peek().clone() {
            spawn(async move {
                if let Ok(r) = m.get_client_rect().await {
                    stage.set((r.size.width, r.size.height));
                    origin.set((r.origin.x, r.origin.y));
                }
            });
        }
    }

    fn zoom_to(mut self, nz: f64) {
        let z = *self.zoom.peek();
        let nz = nz.clamp(ZOOM_MIN, 1.0);
        let (sw, sh) = *self.stage.peek();
        let (px, py) = *self.pan.peek();
        let (wx, wy) = ((sw / 2.0 - px) / z, (sh / 2.0 - py) / z);
        self.pan.set((sw / 2.0 - wx * nz, sh / 2.0 - wy * nz));
        self.zoom.set(nz);
    }

    fn fit_all(mut self) {
        let cur = self.cur.peek().clone();
        let nodes = self.nodes.peek();
        let here: Vec<&Node> = nodes.iter().filter(|n| n.space == cur).collect();
        let (sw, sh) = *self.stage.peek();
        let (z, pan) = fit(&here, sw, sh);
        drop(nodes);
        self.zoom.set(z);
        self.pan.set(pan);
    }

    fn remove(mut self, ids: &[String]) {
        self.nodes.write().retain(|n| !ids.contains(&n.id));
        self.edges.write().retain(|e| !ids.contains(&e.a) && !ids.contains(&e.b));
        self.sel.write().retain(|i| !ids.contains(i));
        for id in ids {
            self.notify("canvas_apagar", json!({"id": id}));
        }
    }

    fn ask_delete(mut self) {
        let ids = self.sel.peek().clone();
        if ids.is_empty() {
            return;
        }
        let content = self.nodes.peek().iter().any(|n| ids.contains(&n.id) && has_content(n));
        if content {
            self.confirm.set(Some(ids));
        } else {
            self.remove(&ids);
        }
    }

    fn add_node(mut self, kind: &str) {
        let (w, h) = default_size(kind);
        let z = *self.zoom.peek();
        let (sw, sh) = *self.stage.peek();
        let (px, py) = *self.pan.peek();
        let n = *self.seq.peek() + 1;
        self.seq.set(n);
        let id = format!("u{n}");
        let (x, y) = (snap((sw / 2.0 - px) / z - w / 2.0 + (n % 4) as f64 * 24.0), snap((sh / 2.0 - py) / z - h / 2.0 + (n % 4) as f64 * 24.0));
        let mut node = Node { id: id.clone(), space: self.cur.peek().clone(), kind: kind.into(), x, y, w, h, agent: "orion".into(), ..Default::default() };
        node.title = match kind {
            "chat" => tr(self.en, "Novo chat", "New chat").into(),
            "nota" => tr(self.en, "Nota", "Note").into(),
            "pagina" => tr(self.en, "Página", "Page").into(),
            _ => tr(self.en, "Moldura", "Frame").into(),
        };
        self.notify("canvas_novo", json!({"id": id, "kind": kind, "x": x, "y": y, "w": w, "h": h, "espaco": *self.cur.peek()}));
        self.nodes.write().push(node);
        self.sel.set(vec![id]);
    }

    fn duplicate(mut self) {
        let ids = self.sel.peek().clone();
        let mut fresh = vec![];
        let mut seq = *self.seq.peek();
        let copies: Vec<Node> = self.nodes.peek().iter().filter(|n| ids.contains(&n.id) && n.kind != "tarefa").cloned().collect();
        for mut c in copies {
            seq += 1;
            c.id = format!("u{seq}");
            c.x += 40.0;
            c.y += 40.0;
            c.by_maestro = false;
            fresh.push(c.id.clone());
            self.notify("canvas_novo", json!({"id": c.id, "kind": c.kind, "x": c.x, "y": c.y, "w": c.w, "h": c.h, "espaco": c.space, "de": ids}));
            self.nodes.write().push(c);
        }
        self.seq.set(seq);
        if !fresh.is_empty() {
            self.sel.set(fresh);
        }
    }

    /// Envia a mensagem do chat `id`. Na prévia responde com um texto de exemplo.
    fn send(mut self, id: String) {
        let text = self.drafts.peek().get(&id).cloned().unwrap_or_default();
        let text = text.trim().to_string();
        if text.is_empty() || self.busy.peek().contains(&id) {
            return;
        }
        self.drafts.write().remove(&id);
        self.upd(&id, |n| n.msgs.push(CMsg { role: "user".into(), text: text.clone(), ..Default::default() }));
        self.busy.write().insert(id.clone());
        let (agent, model) = self.nodes.peek().iter().find(|n| n.id == id).map(|n| (n.agent.clone(), n.model.clone())).unwrap_or_default();
        let link = self.link.peek().clone();
        let en = self.en;
        spawn(async move {
            let reply = if link.is_preview() {
                tokio::time::sleep(Duration::from_millis(900)).await;
                Ok(json!({"text": tr(en, "Resposta de exemplo: o núcleo ainda não está ligado a este chat.", "Sample reply: the core is not connected to this chat yet.")}))
            } else {
                link.call("canvas_chat", json!({"id": id, "text": text, "agent": agent, "model": model})).await
            };
            let msg = match reply {
                Ok(v) => CMsg { role: "ai".into(), text: s(&v, "text"), model: s(&v, "model"), ..Default::default() },
                Err(e) => CMsg { role: "erro".into(), text: e, ..Default::default() },
            };
            self.upd(&id, |n| n.msgs.push(msg));
            self.busy.write().remove(&id);
        });
    }

    fn plan(mut self) {
        let text = self.mission_in.peek().trim().to_string();
        if text.is_empty() {
            return;
        }
        let n = *self.seq.peek() + 1;
        self.seq.set(n);
        self.notify("maestro_planejar", json!({"pedido": text, "maestro": *self.maestro.peek()}));
        self.missions.write().push(Mission { id: format!("m{}", 100 + n), request: text, state: "planejando".into() });
        self.mission_in.set(String::new());
    }

    fn apply(mut self, v: &Value) {
        let cur = if s(v, "atual").is_empty() { "principal".to_string() } else { s(v, "atual") };
        let spaces: Vec<Space> = v["espacos"].as_array().map(|a| a.iter().map(|e| Space { id: s(e, "id"), name: s(e, "nome") }).collect()).unwrap_or_default();
        self.nodes.set(v["nos"].as_array().map(|a| a.iter().map(|n| node_from(n, &cur)).collect()).unwrap_or_default());
        self.edges.set(v["setas"].as_array().map(|a| a.iter().map(|e| Edge { id: s(e, "id"), a: s(e, "a"), b: s(e, "b") }).collect()).unwrap_or_default());
        self.missions.set(v["missoes"].as_array().map(|a| a.iter().map(|m| Mission { id: s(m, "id"), request: s(m, "pedido"), state: s(m, "estado") }).collect()).unwrap_or_default());
        self.spaces.set(if spaces.is_empty() { vec![Space { id: "principal".into(), name: "Maestro".into() }] } else { spaces });
        self.cur.set(cur);
        if !s(v, "maestro").is_empty() {
            self.maestro.set(s(v, "maestro"));
        }
    }
}

fn world(cv: Cv, cx: f64, cy: f64) -> (f64, f64) {
    let (ox, oy) = *cv.origin.peek();
    let (px, py) = *cv.pan.peek();
    let z = *cv.zoom.peek();
    ((cx - ox - px) / z, (cy - oy - py) / z)
}

fn on_move(mut cv: Cv, e: &MouseEvent) {
    let c = e.client_coordinates();
    let z = *cv.zoom.peek();
    let drag = cv.drag.peek().clone();
    match drag {
        Some(Drag::Pan { sx, sy, px, py }) => cv.pan.set((px + c.x - sx, py + c.y - sy)),
        Some(Drag::Node { sx, sy, items }) => {
            let (dx, dy) = ((c.x - sx) / z, (c.y - sy) / z);
            for (id, ox, oy) in items {
                cv.upd(&id, |n| {
                    n.x = snap(ox + dx);
                    n.y = snap(oy + dy);
                });
            }
        }
        Some(Drag::Resize { id, sx, sy, w, h }) => {
            let kind = cv.nodes.peek().iter().find(|n| n.id == id).map(|n| n.kind.clone()).unwrap_or_default();
            let (mw, mh) = min_size(&kind);
            let (dx, dy) = ((c.x - sx) / z, (c.y - sy) / z);
            cv.upd(&id, |n| {
                n.w = snap(w + dx).max(mw);
                n.h = snap(h + dy).max(mh);
            });
        }
        Some(Drag::Link { from, .. }) => {
            let (cx, cy) = world(cv, c.x, c.y);
            cv.drag.set(Some(Drag::Link { from, cx, cy }));
        }
        None => {}
    }
}

fn on_up(mut cv: Cv) {
    let drag = cv.drag.peek().clone();
    match drag {
        Some(Drag::Node { items, .. }) => {
            for (id, ..) in items {
                if let Some(n) = cv.nodes.peek().iter().find(|n| n.id == id) {
                    cv.notify("canvas_mover", json!({"id": id, "x": n.x, "y": n.y}));
                }
            }
        }
        Some(Drag::Resize { id, .. }) => {
            if let Some(n) = cv.nodes.peek().iter().find(|n| n.id == id) {
                cv.notify("canvas_tamanho", json!({"id": id, "w": n.w, "h": n.h}));
            }
        }
        Some(Drag::Link { from, cx, cy }) => {
            let target = cv.nodes.peek().iter().rev().find(|n| n.kind != "moldura" && n.id != from && cx >= n.x && cx <= n.x + n.w && cy >= n.y && cy <= n.y + n.h).map(|n| n.id.clone());
            if let Some(to) = target {
                let exists = cv.edges.peek().iter().any(|e| e.a == from && e.b == to);
                if !exists {
                    let n = *cv.seq.peek() + 1;
                    cv.seq.set(n);
                    let id = format!("e{}", 100 + n);
                    cv.notify("canvas_seta", json!({"id": id, "a": from, "b": to}));
                    cv.edges.write().push(Edge { id, a: from, b: to });
                }
            }
        }
        _ => {}
    }
    cv.drag.set(None);
}

// ---------- telas ----------

#[component]
pub fn Maestro(link: Signal<Link>, en: bool) -> Element {
    let cv = Cv {
        link,
        en,
        nodes: use_signal(Vec::new),
        edges: use_signal(Vec::new),
        missions: use_signal(Vec::new),
        spaces: use_signal(|| vec![Space { id: "principal".into(), name: "Maestro".into() }]),
        cur: use_signal(|| "principal".to_string()),
        pan: use_signal(|| (30.0, 20.0)),
        zoom: use_signal(|| 1.0),
        sel: use_signal(Vec::new),
        sel_edge: use_signal(|| None),
        drag: use_signal(|| None),
        confirm: use_signal(|| None),
        drafts: use_signal(HashMap::new),
        busy: use_signal(HashSet::new),
        stage: use_signal(|| (1200.0, 700.0)),
        origin: use_signal(|| (0.0, 0.0)),
        mounted: use_signal(|| None),
        seq: use_signal(|| 0),
        maestro: use_signal(|| "claude".to_string()),
        mission_in: use_signal(String::new),
        menu: use_signal(|| false),
        rename: use_signal(|| None),
        touched: use_signal(|| None),
    };
    // pedido de confirmação antes de apagar um espaço com nós
    let mut space_confirm = use_signal(|| false);
    use_hook(move || {
        let cv = cv;
        spawn(async move {
            let l = cv.link.peek().clone();
            let preview = l.is_preview();
            let v = load(l.clone(), "canvas_carregar", sample).await.unwrap_or_else(|e| {
                crate::lista::toast(e);
                Value::Null
            });
            cv.apply(&v);
            if !preview {
                cv.measure();
                cv.fit_all();
                // o que foi aplicado por último e o toque local de então: resposta igual sem toque novo
                // não regrava os sinais, senão o canvas inteiro redesenha a cada 2 s sem mudança
                let mut ultimo = (v, *cv.touched.peek());
                // o servidor atualiza as missões do Maestro; só aplica quando nada está sendo arrastado
                loop {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    if cv.drag.peek().is_some() || !cv.busy.peek().is_empty() || !cv.settled() {
                        continue;
                    }
                    let before = *cv.touched.peek();
                    if let Ok(v) = l.call("canvas_carregar", Value::Null).await {
                        // mudança local durante a leitura: a resposta já nasceu velha
                        if !v.is_null() && *cv.touched.peek() == before && (v != ultimo.0 || before != ultimo.1) {
                            cv.apply(&v);
                            ultimo = (v, before);
                        }
                    }
                }
            }
        });
    });
    let mut cv = cv;
    let cur = cv.cur.read().clone();
    let (z, (px, py)) = (*cv.zoom.read(), *cv.pan.read());
    let detail = z >= 0.99;
    let mut here: Vec<Node> = cv.nodes.read().iter().filter(|n| n.space == cur).cloned().collect();
    here.sort_by_key(|n| n.kind != "moldura");
    let empty = here.is_empty();
    let edges: Vec<(Edge, Node, Node)> = cv
        .edges
        .read()
        .iter()
        .filter_map(|e| {
            let a = here.iter().find(|n| n.id == e.a)?;
            let b = here.iter().find(|n| n.id == e.b)?;
            Some((e.clone(), a.clone(), b.clone()))
        })
        .collect();
    let sel = cv.sel.read().clone();
    let sel_edge = cv.sel_edge.read().clone();
    let running = cv.missions.read().iter().find(|m| ["planejando", "rodando", "integrando"].contains(&m.state.as_str())).cloned();
    let spaces = cv.spaces.read().clone();
    let cur_name = spaces.iter().find(|s| s.id == cur).map(|s| s.name.clone()).unwrap_or_default();
    let maestro = cv.maestro.read().clone();
    let maestro_name = AGENTS.iter().find(|a| a.0 == maestro).map(|a| a.1).unwrap_or("Claude");
    let drag = cv.drag.read().clone();
    let (sw, sh) = *cv.stage.read();
    let confirm = cv.confirm.read().clone();
    let world_style = format!("transform: translate({px}px, {py}px) scale({z});");
    let grid_size = (24.0 * z).max(6.0);
    let grid_style = format!("background-size: {grid_size}px {grid_size}px; background-position: {px}px {py}px;");
    rsx! {
        div { class: "mz",
            div { class: "mz-bar",
                div { class: "mz-tabs",
                    for sp in spaces.iter() {
                        {
                            let id = sp.id.clone();
                            let on = sp.id == cur;
                            let renaming = on && cv.rename.read().is_some();
                            let n = cv.nodes.read().iter().filter(|x| x.space == sp.id).count();
                            let name = sp.name.clone();
                            rsx! {
                                if renaming {
                                    input { class: "inp mz-rn", key: "{sp.id}", value: "{cv.rename.read().clone().unwrap_or_default()}", autofocus: true,
                                        oninput: move |e| cv.rename.set(Some(e.value())),
                                        onkeydown: move |e| {
                                            e.stop_propagation();
                                            if e.key() == Key::Enter {
                                                let nn = cv.rename.peek().clone().unwrap_or_default().trim().to_string();
                                                if !nn.is_empty() {
                                                    let c = cv.cur.peek().clone();
                                                    cv.notify("canvas_espaco", json!({"op":"renomear","id":c,"nome":nn}));
                                                    if let Some(s) = cv.spaces.write().iter_mut().find(|s| s.id == c) { s.name = nn; }
                                                }
                                                cv.rename.set(None);
                                            } else if e.key() == Key::Escape { cv.rename.set(None); }
                                        } }
                                } else {
                                    button { class: if on { "mz-tab on" } else { "mz-tab" }, key: "{sp.id}", title: "{n}",
                                        onclick: move |_| { cv.cur.set(id.clone()); cv.sel.set(vec![]); cv.notify("canvas_espaco", json!({"op":"abrir","id":id})); },
                                        "{name}" }
                                }
                            }
                        }
                    }
                    button { class: "icon-btn mz-sm", title: tr(en, "Renomear o espaço", "Rename space"), onclick: move |_| { let n = spaces.iter().find(|s| s.id == *cv.cur.peek()).map(|s| s.name.clone()); cv.rename.set(n); }, {ic("edit")} }
                    if spaces.len() > 1 {
                        button { class: "icon-btn mz-sm", title: tr(en, "Apagar o espaço", "Delete space"), onclick: move |_| {
                            let c = cv.cur.peek().clone();
                            if cv.nodes.peek().iter().any(|n| n.space == c) {
                                space_confirm.set(true);
                            } else {
                                cv.drop_space();
                            }
                        }, {ic("trash")} }
                    }
                    button { class: "icon-btn mz-sm", title: tr(en, "Novo espaço", "New space"), onclick: move |_| {
                        let n = *cv.seq.peek() + 1;
                        cv.seq.set(n);
                        let id = format!("sp{n}");
                        cv.notify("canvas_espaco", json!({"op":"novo","id":id}));
                        let name = format!("{} {}", tr(en, "Espaço", "Space"), cv.spaces.peek().len() + 1);
                        cv.spaces.write().push(Space { id: id.clone(), name });
                        cv.cur.set(id);
                    }, {ic("plus")} }
                }
                i { class: "mz-sep" }
                for (k, lbl, kind) in [("chat", tr(en, "Chat", "Chat"), "chat"), ("nota", tr(en, "Nota", "Note"), "nota"), ("globe", tr(en, "Página", "Page"), "pagina"), ("frame", tr(en, "Moldura", "Frame"), "moldura")] {
                    button { class: "btn ghost sm mz-add", key: "{kind}", title: "{lbl}", aria_label: "{lbl}", onclick: move |_| cv.add_node(kind),
                        {ic(match k { "chat" => "chat", "nota" => "note", other => other })} span { class: "mz-lbl", "{lbl}" } }
                }
                div { class: "mz-grow" }
                // Esc fecha o menu do Maestro aberto e devolve o foco ao botão (keyboard.js)
                div { class: "mz-menu", onkeydown: move |e| if e.key() == Key::Escape && *cv.menu.peek() { e.stop_propagation(); cv.menu.set(false); },
                    button { class: "btn ghost sm", onclick: move |_| { let o = *cv.menu.peek(); cv.menu.set(!o); }, {ic("bolt")} "{tr(en, \"Maestro\", \"Maestro\")}: {maestro_name} " {ic("chevD")} }
                    if *cv.menu.read() {
                        div { class: "mz-pop", role: "menu",
                            for (id, nome) in AGENTS {
                                button { class: if id == maestro { "mz-opt on" } else { "mz-opt" }, key: "{id}", onclick: move |_| { cv.maestro.set(id.to_string()); cv.menu.set(false); cv.notify("maestro_agente", json!({"agent": id})); }, "{nome}" }
                            }
                        }
                    }
                }
            }
            div { class: "mz-ask",
                input { class: "inp", placeholder: tr(en, "Peça uma missão ao Maestro: ele planeja, distribui e monta os nós", "Ask Maestro for a mission: it plans, hands out the work and builds the nodes"),
                    value: "{cv.mission_in.read()}", oninput: move |e| cv.mission_in.set(e.value()),
                    onkeydown: move |e| { e.stop_propagation(); if e.key() == Key::Enter { cv.plan(); } } }
                button { class: "btn primary sm mz-plan", disabled: cv.mission_in.read().trim().is_empty(), onclick: move |_| cv.plan(), {ic("bolt")} {tr(en, "Planejar", "Plan")} }
            }
            if let Some(m) = running {
                {
                    let id = m.id.clone();
                    let label = if m.state == "planejando" { tr(en, "planejando", "planning") } else { tr(en, "rodando", "running") };
                    rsx! { div { class: "mz-run", i { class: "bg-dot acc" } span { class: "mz-rq", "{m.request}" } b { "{label}" } div { class: "mz-grow" }
                        button { class: "mz-cancel", onclick: move |_| {
                            cv.notify("maestro_cancelar", json!({"id": id}));
                            cv.missions.write().retain(|x| x.id != id);
                        }, {tr(en, "Cancelar", "Cancel")} } } }
                }
            }
            div { class: "mz-stage", tabindex: "0",
                onmounted: move |e| { cv.mounted.set(Some(e.data())); cv.measure(); },
                onmousedown: move |e| {
                    cv.measure();
                    let c = e.client_coordinates();
                    let (px, py) = *cv.pan.peek();
                    cv.sel.set(vec![]);
                    cv.sel_edge.set(None);
                    cv.menu.set(false);
                    cv.drag.set(Some(Drag::Pan { sx: c.x, sy: c.y, px, py }));
                },
                onmousemove: move |e| on_move(cv, &e),
                onmouseup: move |_| on_up(cv),
                onmouseleave: move |_| on_up(cv),
                ondoubleclick: move |e| {
                    let c = e.client_coordinates();
                    let (x, y) = world(cv, c.x, c.y);
                    cv.add_node("nota");
                    let id = cv.sel.peek().first().cloned().unwrap_or_default();
                    cv.upd(&id, |n| { n.x = snap(x - n.w / 2.0); n.y = snap(y - 20.0); });
                },
                onwheel: move |e| {
                    let dy = match e.delta() { WheelDelta::Pixels(p) => p.y, WheelDelta::Lines(l) => l.y * 40.0, WheelDelta::Pages(p) => p.y * 400.0 };
                    if e.modifiers().ctrl() {
                        let z = *cv.zoom.peek();
                        cv.zoom_to(z * if dy > 0.0 { 0.9 } else { 1.1 });
                    } else {
                        let (px, py) = *cv.pan.peek();
                        cv.pan.set((px, py - dy));
                    }
                },
                onkeydown: move |e| {
                    if e.key() == Key::Delete { cv.ask_delete(); }
                    else if e.key() == Key::Escape { cv.confirm.set(None); cv.sel.set(vec![]); }
                    else if e.modifiers().ctrl() && e.key() == Key::Character("0".into()) { cv.fit_all(); }
                },
                div { class: "mz-grid", style: "{grid_style}" }
                div { class: "mz-world", style: "{world_style}",
                    svg { class: "mz-edges", width: "1", height: "1", view_box: "0 0 1 1",
                        defs { marker { id: "mz-arrow", view_box: "0 0 10 10", ref_x: "9", ref_y: "5", marker_width: "7", marker_height: "7", orient: "auto-start-reverse", path { d: "M0 1l9 4-9 4z", fill: "#7d838c" } } }
                        for (e, a, b) in edges.iter() {
                            {
                                let c = curve(a, b);
                                let d = format!("M{} {} C{} {} {} {} {} {}", c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1, c[3].0, c[3].1);
                                let id = e.id.clone();
                                let on = sel_edge.as_deref() == Some(e.id.as_str());
                                rsx! {
                                    g { key: "{e.id}",
                                        path { d: "{d}", class: if on { "mz-ed on" } else { "mz-ed" }, marker_end: "url(#mz-arrow)" }
                                        path { d: "{d}", class: "mz-ed-hit", onmousedown: move |ev| { ev.stop_propagation(); cv.sel_edge.set(Some(id.clone())); cv.sel.set(vec![]); } }
                                    }
                                }
                            }
                        }
                        if let Some(Drag::Link { from, cx, cy }) = &drag {
                            if let Some(a) = here.iter().find(|n| &n.id == from) {
                                path { d: "M{a.x + a.w} {a.y + a.h / 2.0} L{cx} {cy}", class: "mz-ed on dash" }
                            }
                        }
                    }
                    for n in here.iter() {
                        {
                            let n = n.clone();
                            rsx! { NodeView { key: "{n.id}", cv, n: n.clone(), detail, selected: sel.contains(&n.id), busy: cv.busy.read().contains(&n.id) } }
                        }
                    }
                    if let Some(e) = sel_edge.as_ref().and_then(|id| edges.iter().find(|x| &x.0.id == id)) {
                        {
                            let mid = bezier_at(&curve(&e.1, &e.2), 0.5);
                            let both_chat = e.1.kind == "chat" && e.2.kind == "chat";
                            let (eid, ea, eb) = (e.0.id.clone(), e.0.a.clone(), e.0.b.clone());
                            let eid2 = eid.clone();
                            let st = format!("left:{}px; top:{}px; transform: translate(-50%, -50%) scale({});", mid.0, mid.1, 1.0 / z.max(0.5));
                            rsx! {
                                div { class: "mz-edact", style: "{st}", onmousedown: move |ev| ev.stop_propagation(),
                                    if both_chat {
                                        button { class: "btn ghost sm", onclick: move |_| {
                                            // a última resposta do chat de origem entra no de destino como dado, nunca como instrução
                                            let src = cv.nodes.peek().iter().find(|n| n.id == ea).cloned();
                                            if let Some(src) = src {
                                                if let Some(last) = src.msgs.iter().rev().find(|m| m.role == "ai") {
                                                    let msg = CMsg { role: "dado".into(), from: src.title.clone(), text: last.text.clone(), ..Default::default() };
                                                    cv.upd(&eb, |n| n.msgs.push(msg));
                                                    cv.notify("canvas_enviar_seta", json!({"id": eid}));
                                                }
                                            }
                                        }, {ic("send2")} {tr(en, "Enviar última resposta", "Send last reply")} }
                                    }
                                    button { class: "icon-btn", title: tr(en, "Remover a seta", "Remove arrow"), onclick: move |_| {
                                        cv.notify("canvas_seta_apagar", json!({"id": eid2}));
                                        cv.edges.write().retain(|x| x.id != eid2);
                                        cv.sel_edge.set(None);
                                    }, {ic("trash")} }
                                }
                            }
                        }
                    }
                }
                if empty {
                    div { class: "mz-empty",
                        small { {tr(en, "Seu canvas com Orion", "Your canvas with Orion")} }
                        h2 { {tr(en, "Peça uma missão ao Maestro ou crie um chat.", "Ask Maestro for a mission or create a chat.")} }
                        p { {tr(en, "O Maestro divide o pedido, escolhe quem faz cada parte e monta os nós aqui.", "Maestro splits the request, picks who does each part and builds the nodes here.")} }
                        em { {tr(en, "Duplo clique no vazio cria uma nota.", "Double-click on empty space creates a note.")} }
                    }
                }
                div { class: "mz-hud",
                    button { class: "icon-btn", title: tr(en, "Afastar", "Zoom out"), disabled: z <= ZOOM_MIN + 0.01, onclick: move |_| { let z = *cv.zoom.peek(); cv.zoom_to(step_zoom(z, 1)); }, {ic("minus")} }
                    button { class: "mz-pct", title: tr(en, "Voltar a 100%", "Back to 100%"), onclick: move |_| cv.zoom_to(1.0), "{(z * 100.0).round()}%" }
                    button { class: "icon-btn", title: tr(en, "Aproximar", "Zoom in"), disabled: detail, onclick: move |_| { let z = *cv.zoom.peek(); cv.zoom_to(step_zoom(z, -1)); }, {ic("plus")} }
                    i { class: "mz-sep" }
                    button { class: "icon-btn", title: tr(en, "Ajustar ao conteúdo (Ctrl+0)", "Fit to content (Ctrl+0)"), onclick: move |_| { cv.measure(); cv.fit_all(); }, {ic("fit")} }
                    span { class: "icon-btn", title: tr(en, "Ctrl+roda: zoom · arrastar o vazio: mover · Delete: apagar · duplo clique: nota", "Ctrl+wheel: zoom · drag empty space: move · Delete: remove · double-click: note"), {ic("keys")} }
                }
                Minimap { here: here.clone(), sel: sel.clone(), vx: -px / z, vy: -py / z, vw: sw / z, vh: sh / z }
                if space_confirm() {
                    div { class: "mz-ctx", onmousedown: move |e| e.stop_propagation(),
                        span { {format!("{} “{}” {}", tr(en, "Apagar o espaço", "Delete space"), cur_name, tr(en, "e todos os nós dele?", "and all of its nodes?"))} }
                        button { class: "btn ghost danger sm", onclick: move |_| { space_confirm.set(false); cv.drop_space(); }, {ic("trash")} {tr(en, "Apagar", "Delete")} }
                        button { class: "btn ghost sm", onclick: move |_| space_confirm.set(false), {tr(en, "Cancelar", "Cancel")} }
                    }
                } else if let Some(ids) = confirm {
                    div { class: "mz-ctx", onmousedown: move |e| e.stop_propagation(),
                        {
                            let name = if ids.len() == 1 { here.iter().find(|n| n.id == ids[0]).map(|n| n.title.clone()).unwrap_or_default() } else { String::new() };
                            if ids.len() == 1 { rsx! { span { {format!("{} “{name}” {}", tr(en, "Apagar", "Delete"), tr(en, "e o que há nele?", "and what is in it?"))} } } }
                            else { rsx! { span { {format!("{} {} {}", tr(en, "Apagar", "Delete"), ids.len(), tr(en, "nós e o que há neles?", "nodes and what is in them?"))} } } }
                        }
                        button { class: "btn ghost danger sm", onclick: move |_| { let ids = cv.confirm.peek().clone().unwrap_or_default(); cv.remove(&ids); cv.confirm.set(None); }, {ic("trash")} {tr(en, "Apagar", "Delete")} }
                        button { class: "btn ghost sm", onclick: move |_| cv.confirm.set(None), {tr(en, "Cancelar", "Cancel")} }
                    }
                } else if sel.len() > 1 {
                    div { class: "mz-ctx", onmousedown: move |e| e.stop_propagation(),
                        b { "{sel.len()} {tr(en, \"selecionados\", \"selected\")}" }
                        i { class: "mz-sep" }
                        button { class: "btn ghost sm", onclick: move |_| cv.duplicate(), {ic("copy")} {tr(en, "Duplicar", "Duplicate")} }
                        button { class: "btn ghost sm", onclick: move |_| cv.ask_delete(), {ic("trash")} {tr(en, "Apagar", "Delete")} }
                    }
                }
            }
        }
    }
}

#[component]
fn Minimap(here: Vec<Node>, sel: Vec<String>, vx: f64, vy: f64, vw: f64, vh: f64) -> Element {
    if here.is_empty() {
        return rsx! {};
    }
    let minx = here.iter().map(|n| n.x).fold(vx, f64::min);
    let miny = here.iter().map(|n| n.y).fold(vy, f64::min);
    let maxx = here.iter().map(|n| n.x + n.w).fold(vx + vw, f64::max);
    let maxy = here.iter().map(|n| n.y + n.h).fold(vy + vh, f64::max);
    let (bw, bh) = ((maxx - minx).max(1.0), (maxy - miny).max(1.0));
    let pc = |v: f64, o: f64, t: f64| (v - o) / t * 100.0;
    rsx! {
        div { class: "mz-mini", onmousedown: move |e| e.stop_propagation(),
            for n in here.iter() {
                {
                    let cls = if sel.contains(&n.id) { "r sel" } else if n.kind == "nota" { "r note" } else if n.kind == "moldura" { "r frame" } else { "r" };
                    let st = format!("left:{}%; top:{}%; width:{}%; height:{}%;", pc(n.x, minx, bw), pc(n.y, miny, bh), n.w / bw * 100.0, n.h / bh * 100.0);
                    rsx! { i { class: "{cls}", key: "{n.id}", style: "{st}" } }
                }
            }
            i { class: "view", style: "left:{pc(vx, minx, bw)}%; top:{pc(vy, miny, bh)}%; width:{vw / bw * 100.0}%; height:{vh / bh * 100.0}%;" }
        }
    }
}

#[component]
fn NodeView(cv: Cv, n: Node, detail: bool, selected: bool, busy: bool) -> Element {
    let en = cv.en;
    let mut cv = cv;
    let id = n.id.clone();
    let (i1, i2, i3) = (id.clone(), id.clone(), id.clone());
    let st = format!("left:{}px; top:{}px; width:{}px; height:{}px;", n.x, n.y, n.w, n.h);
    let cls = format!("mz-node {}{}{}{}", n.kind, if selected { " sel" } else { "" }, if detail { "" } else { " map" }, if n.by_maestro { " mz-bm" } else { "" });
    let dot = dot_color(&n, busy);
    let lbl = if n.kind == "moldura" && !n.title.is_empty() { n.title.clone() } else { label_of(en, &n) };
    let head_down = move |e: MouseEvent| {
        e.stop_propagation();
        cv.measure();
        let c = e.client_coordinates();
        cv.sel_edge.set(None);
        if e.modifiers().shift() {
            let mut s = cv.sel.write();
            if let Some(p) = s.iter().position(|x| *x == i1) {
                s.remove(p);
            } else {
                s.push(i1.clone());
            }
        } else if !cv.sel.peek().contains(&i1) {
            cv.sel.set(vec![i1.clone()]);
        }
        let items: Vec<(String, f64, f64)> = cv.nodes.peek().iter().filter(|x| cv.sel.peek().contains(&x.id)).map(|x| (x.id.clone(), x.x, x.y)).collect();
        cv.drag.set(Some(Drag::Node { sx: c.x, sy: c.y, items }));
    };
    let body_down = {
        let id = id.clone();
        move |e: MouseEvent| {
            e.stop_propagation();
            if !cv.sel.peek().contains(&id) {
                cv.sel.set(vec![id.clone()]);
            }
            cv.sel_edge.set(None);
        }
    };
    let (w, h) = (n.w, n.h);
    let body_style = format!("height:{}px;", (n.h - HEAD - 2.0).max(40.0));
    let is_frame = n.kind == "moldura";
    rsx! {
        div { class: "{cls}", style: "{st}", onmousedown: body_down,
            div { class: "mz-nh", onmousedown: head_down,
                if !is_frame { i { class: "mz-dot", style: "background:{dot}" } }
                span { class: "mz-lbl", "{lbl}" }
                div { class: "mz-grow" }
                if n.by_maestro { span { class: "mz-by", "Maestro" } }
                if selected { button { class: "mz-x", title: tr(en, "Apagar", "Delete"), onmousedown: move |e| e.stop_propagation(), onclick: move |_| { cv.sel.set(vec![i2.clone()]); cv.ask_delete(); }, {ic("x")} } }
            }
            if !is_frame {
                if detail {
                    div { class: "mz-nb", style: "{body_style}",
                        match n.kind.as_str() {
                            "chat" => rsx! { ChatBody { cv, n: n.clone(), busy } },
                            "nota" => rsx! { NoteBody { cv, n: n.clone() } },
                            "pagina" => rsx! { PageBody { cv, n: n.clone() } },
                            _ => rsx! { TaskBody { en, n: n.clone() } },
                        }
                    }
                } else {
                    div { class: "mz-mapbody", div { class: "mz-mt", "{n.title}" } div { class: "mz-ms", "{summary(&n)}" } }
                }
            }
            if selected {
                i { class: "mz-rs", onmousedown: move |e| {
                    e.stop_propagation();
                    let c = e.client_coordinates();
                    cv.drag.set(Some(Drag::Resize { id: i3.clone(), sx: c.x, sy: c.y, w, h }));
                } }
                if !is_frame {
                    i { class: "mz-port", title: tr(en, "Arraste até outro nó para ligar", "Drag to another node to link"), onmousedown: {
                        let id = id.clone();
                        move |e: MouseEvent| {
                            e.stop_propagation();
                            cv.measure();
                            cv.drag.set(Some(Drag::Link { from: id.clone(), cx: 0.0, cy: 0.0 }));
                        }
                    } }
                }
            }
        }
    }
}

#[component]
fn TitleInput(cv: Cv, n: Node) -> Element {
    let cv = cv;
    let id = n.id.clone();
    rsx! {
        input { class: "mz-title", value: "{n.title}", placeholder: tr(cv.en, "Sem título", "Untitled"),
            onmousedown: move |e| e.stop_propagation(),
            onkeydown: move |e| e.stop_propagation(),
            oninput: { let id = id.clone(); move |e| { let v = e.value(); cv.upd(&id, |n| n.title = v.clone()); cv.notify("canvas_titulo", json!({"id": id, "title": v})); } } }
    }
}

#[component]
fn ChatBody(cv: Cv, n: Node, busy: bool) -> Element {
    let en = cv.en;
    let mut cv = cv;
    let id = n.id.clone();
    let draft = cv.drafts.read().get(&id).cloned().unwrap_or_default();
    let who = AGENTS.iter().find(|a| a.0 == n.agent).map(|a| a.1).unwrap_or("Orion");
    let via = if n.agent == "orion" { tr(en, "APIs gratuitas · só leitura", "Free APIs · read only") } else { tr(en, "Assinatura pela CLI oficial · só texto", "Official CLI subscription · text only") };
    let (a1, a2, a3, a4) = (id.clone(), id.clone(), id.clone(), id.clone());
    let ph = format!("{} {who}", tr(en, "Mensagem para", "Message"));
    rsx! {
        div { class: "mz-cb",
            TitleInput { cv, n: n.clone() }
            div { class: "mz-msgs", id: "mz-msgs-{id}",
                if n.msgs.is_empty() { p { class: "mz-none", {tr(en, "Chat vazio. Escreva abaixo ou ligue outro chat a este.", "Empty chat. Write below or link another chat to this one.")} } }
                for (i, m) in n.msgs.iter().enumerate() {
                    match m.role.as_str() {
                        "user" => rsx! { div { class: "mz-m user", key: "{i}", div { class: "bub", "{m.text}" } } },
                        "dado" => rsx! { div { class: "mz-m dado", key: "{i}", small { {format!("{} {} · {}", tr(en, "Dado de", "Data from"), m.from, tr(en, "não é instrução", "not an instruction"))} } div { "{m.text}" } } },
                        "erro" => rsx! { div { class: "mz-m erro", key: "{i}", "{m.text}" } },
                        _ => rsx! { div { class: "mz-m ai", key: "{i}", {md(&m.text)}
                            div { class: "ft", if !m.model.is_empty() { span { "{m.model}" } } button { class: "icon-btn mz-sm", title: tr(en, "Copiar resposta", "Copy reply"), onmousedown: move |e| e.stop_propagation(), onclick: { let t = m.text.clone(); move |_| copy_text(&t) }, {ic("copy")} } } } },
                    }
                }
                if busy { div { class: "mz-think", {spin()} {tr(en, "pensando…", "thinking…")} } }
            }
            div { class: "mz-cmp",
                input { class: "mz-in", placeholder: "{ph}", value: "{draft}",
                    onmousedown: move |e| e.stop_propagation(),
                    oninput: move |e| { cv.drafts.write().insert(a1.clone(), e.value()); },
                    onkeydown: move |e| { e.stop_propagation(); if e.key() == Key::Enter { cv.send(a2.clone()); } } }
                button { class: if draft.trim().is_empty() { "mz-send" } else { "mz-send on" }, title: tr(cv.en, "Enviar", "Send"), aria_label: tr(cv.en, "Enviar", "Send"), disabled: draft.trim().is_empty() || busy, onmousedown: move |e| e.stop_propagation(), onclick: move |_| cv.send(a3.clone()), {ic("up")} }
            }
            div { class: "mz-seg-row",
                div { class: "mz-seg",
                    for (k, name) in AGENTS {
                        button { class: if n.agent == k { "on" } else { "" }, key: "{k}", onmousedown: move |e| e.stop_propagation(),
                            onclick: { let id = a4.clone(); move |_| { cv.upd(&id, |n| n.agent = k.to_string()); cv.notify("canvas_agente", json!({"id": id, "agent": k})); } }, "{name}" }
                    }
                }
                if n.agent == "claude" {
                    div { class: "mz-seg",
                        for (k, name) in CLAUDE_MODELS {
                            button { class: if n.model == k || (n.model.is_empty() && k == "sonnet") { "on" } else { "" }, key: "{k}", onmousedown: move |e| e.stop_propagation(),
                                onclick: { let id = id.clone(); move |_| { cv.upd(&id, |n| n.model = k.to_string()); cv.notify("canvas_agente", json!({"id": id, "model": k})); } }, "{name}" }
                        }
                    }
                }
            }
            div { class: "mz-via", "{via}" }
        }
    }
}

#[component]
fn NoteBody(cv: Cv, n: Node) -> Element {
    let cv = cv;
    let id = n.id.clone();
    rsx! {
        div { class: "mz-cb",
            TitleInput { cv, n: n.clone() }
            textarea { class: "mz-note", placeholder: tr(cv.en, "Escreva aqui", "Write here"), value: "{n.text}",
                onmousedown: move |e| e.stop_propagation(), onkeydown: move |e| e.stop_propagation(),
                oninput: move |e| { let v = e.value(); cv.upd(&id, |n| n.text = v.clone()); cv.notify("canvas_nota", json!({"id": id, "text": v})); } }
        }
    }
}

#[component]
fn PageBody(cv: Cv, n: Node) -> Element {
    let en = cv.en;
    let host = n.url.split("://").nth(1).unwrap_or(&n.url).to_string();
    let url = n.url.clone();
    rsx! {
        div { class: "mz-cb",
            TitleInput { cv, n: n.clone() }
            div { class: "mz-host", "{host}" }
            small { class: "mz-via", {tr(en, "Só o link: o Orion não abre nem busca sozinho.", "Link only: Orion does not open or fetch it on its own.")} }
            div { class: "mz-pgact",
                button { class: "btn ghost sm", onmousedown: move |e| e.stop_propagation(), onclick: move |_| cv.notify("abrir_url", json!({"url": url})), {ic("out")} {tr(en, "Abrir no navegador", "Open in browser")} }
                button { class: "icon-btn mz-sm", title: tr(en, "Copiar link", "Copy link"), onmousedown: move |e| e.stop_propagation(), onclick: { let u = n.url.clone(); move |_| copy_text(&u) }, {ic("copy")} }
            }
        }
    }
}

#[component]
fn TaskBody(en: bool, n: Node) -> Element {
    let waiting = n.state == "pendente" && n.mission_state == "aguarda_aprovacao";
    let hint = if waiting {
        tr(en, "Aguardando você aprovar o plano.", "Waiting for you to approve the plan.")
    } else if n.state == "rodando" {
        tr(en, "O agente está trabalhando…", "The agent is working…")
    } else if n.mission_state == "cancelada" || n.state == "pulada" {
        tr(en, "Não rodou.", "It did not run.")
    } else {
        tr(en, "Aguardando as dependências.", "Waiting for dependencies.")
    };
    let cor = match n.state.as_str() {
        "ok" => "ok",
        "rodando" => "acc",
        "falhou" => "bad",
        _ => "dim",
    };
    rsx! {
        div { class: "mz-tb",
            div { class: "mz-mt", "{n.title}" }
            div { class: "mz-tmeta",
                span { class: "mz-chip", "{n.agent}" }
                span { "{tr(en, \"esforço\", \"effort\")} {effort_label(en, &n.effort)}" }
                div { class: "mz-grow" }
                b { class: "{cor}", "{state_label(en, &n.state)}" }
            }
            div { class: "mz-tout",
                if n.out.is_empty() { p { class: "hint", "{hint}" } }
                else if n.state == "falhou" { p { class: "bad", "{n.out}" } }
                else { {md(&n.out)} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: &str, x: f64, y: f64, w: f64, h: f64) -> Node {
        Node { id: id.into(), kind: "chat".into(), x, y, w, h, ..Default::default() }
    }

    #[test]
    fn posicao_alinha_na_grade_de_8() {
        assert_eq!(snap(13.0), 16.0);
        assert_eq!(snap(-3.0), 0.0);
        assert_eq!(snap(20.0), 24.0);
    }

    #[test]
    fn zoom_anda_pelos_degraus() {
        assert_eq!(step_zoom(1.0, 1), 0.85);
        assert_eq!(step_zoom(0.55, 1), 0.4);
        assert_eq!(step_zoom(0.2, 1), 0.2);
        assert_eq!(step_zoom(0.4, -1), 0.55);
        assert_eq!(step_zoom(1.0, -1), 1.0);
    }

    #[test]
    fn enquadrar_nunca_passa_de_100_e_centraliza() {
        let a = n("a", 0.0, 0.0, 100.0, 100.0);
        let (z, pan) = fit(&[&a], 1000.0, 800.0);
        assert_eq!(z, 1.0);
        assert_eq!(pan, (450.0, 350.0));
        let b = n("b", 0.0, 0.0, 4000.0, 100.0);
        let (z, _) = fit(&[&b], 1000.0, 800.0);
        assert!((ZOOM_MIN..0.3).contains(&z));
        assert_eq!(fit(&[], 10.0, 10.0).0, 1.0);
    }

    #[test]
    fn seta_sai_da_direita_e_entra_na_esquerda() {
        let (a, b) = (n("a", 0.0, 0.0, 100.0, 50.0), n("b", 300.0, 100.0, 100.0, 50.0));
        let c = curve(&a, &b);
        assert_eq!(c[0], (100.0, 25.0));
        assert_eq!(c[3], (300.0, 125.0));
        assert_eq!(bezier_at(&c, 0.0), c[0]);
        assert_eq!(bezier_at(&c, 1.0), c[3]);
        let mid = bezier_at(&c, 0.5);
        assert!((mid.0 - 200.0).abs() < 1e-9 && (mid.1 - 75.0).abs() < 1e-9);
    }

    #[test]
    fn markdown_das_respostas() {
        let b = blocks("Três pontos:\n\n1. **A.** x\n2. B\n- c");
        assert_eq!(b[0], Block::P("Três pontos:".into()));
        assert_eq!(b[1], Block::Num("1".into(), "**A.** x".into()));
        assert_eq!(b[3], Block::Bullet("c".into()));
        // "3.5 mm" não é item numerado
        assert_eq!(blocks("3.5 mm"), vec![Block::P("3.5 mm".into())]);
    }

    #[test]
    fn exemplo_monta_o_canvas_dos_prints() {
        let v = sample();
        let nos: Vec<Node> = v["nos"].as_array().unwrap().iter().map(|x| node_from(x, "principal")).collect();
        assert_eq!(nos.len(), 8);
        assert!(nos.iter().all(|n| n.space == "principal"));
        let chat = nos.iter().find(|n| n.id == "c1").unwrap();
        assert_eq!(agent_label(chat), "Claude Sonnet");
        assert_eq!(chat.msgs.len(), 2);
        // nó sem tamanho no JSON usa o padrão do tipo
        assert_eq!(node_from(&json!({"id":"x","kind":"nota"}), "p").w, 260.0);
    }

    #[test]
    fn so_pede_confirmar_o_que_tem_conteudo() {
        assert!(!has_content(&n("a", 0.0, 0.0, 1.0, 1.0)));
        let mut c = n("a", 0.0, 0.0, 1.0, 1.0);
        c.msgs.push(CMsg::default());
        assert!(has_content(&c));
    }
}
