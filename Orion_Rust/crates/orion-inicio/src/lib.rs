//! Telas Início (orbe/céu) e Memória (grafo do vault) em Dioxus, no visual compartilhado do `orion-ui`
//! (preto quase puro, névoa azul leve, linhas finas, Geist, direção "A suave").
//!
//! São componentes de palco: ocupam a área de conteúdo e não trazem barra lateral nem barra de título,
//! que ficam com a moldura do app. A esfera é canvas 2D (`assets/ceu.js`); o grafo usa a placa de vídeo pelo WebGPU
//! (`assets/memoria_gpu.js`) e volta sozinho ao canvas 2D (`assets/memoria.js`) quando ela não está disponível.
mod icons;

use dioxus::prelude::*;
use icons::*;
use serde_json::{json, Value};

pub const CSS: &str = include_str!("../assets/inicio.css");
pub const CEU_JS: &str = include_str!("../assets/ceu.js");
pub const MEMORIA_JS: &str = include_str!("../assets/memoria.js");
/// Efeitos visuais (F17): brilho dos nós em WebGPU/WGSL e corte de efeitos fora da tomada. Vem antes do grafo.
pub const EFEITOS_JS: &str = include_str!("../assets/efeitos.js");
/// Física e desenho do grafo na placa de vídeo (F16.02 a F16.04); carregado junto com o `MEMORIA_JS`.
pub const MEMORIA_GPU_JS: &str = include_str!("../assets/memoria_gpu.js");
/// Snapshot do vault (nós, tipos, pastas, links) usado enquanto o servidor não entrega o grafo real.
pub const VAULT_JSON: &str = include_str!("../assets/vault.json");
/// Notas "lidas agora" no exemplo.
pub const READ_NOTES: [&str; 5] = ["Orion", "Orion - Arquitetura", "Rust", "Orion - Estado e plano", "Ollama e LLM Local"];

pub const TIPOS: [(&str, &str, &str); 7] = [
    ("projeto", "Projetos", "#6fb3c0"),
    ("area", "Áreas", "#d98f6a"),
    ("conceito", "Conceitos", "#9fb2ea"),
    ("pesquisa", "Pesquisas", "#82cfa6"),
    ("recurso", "Recursos", "#a7abb6"),
    ("conversa", "Conversas", "#e796bf"),
    ("relatorio", "Relatórios", "#6a6e78"),
];

/// Tipos em inglês, na ordem de [`TIPOS`].
const TIPOS_EN: [&str; 7] = ["Projects", "Areas", "Concepts", "Research", "Resources", "Chats", "Reports"];
/// Um item de cada tipo (legenda e detalhes), em português e inglês.
const TIPO_UM: [(&str, &str); 7] = [("Projeto", "Project"), ("Área", "Area"), ("Conceito", "Concept"), ("Pesquisa", "Research"), ("Recurso", "Resource"), ("Conversa com IA", "AI chat"), ("Relatório", "Report")];

fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

fn tipo_plural(en: bool, i: usize) -> &'static str {
    tr(en, TIPOS[i.min(6)].1, TIPOS_EN[i.min(6)])
}

fn tipo_um(en: bool, i: usize) -> &'static str {
    let (pt, english) = TIPO_UM[i.min(6)];
    tr(en, pt, english)
}

/// `<head>` das janelas desta crate: base do `orion-ui` + CSS das telas + scripts dos canvas.
pub fn head_html() -> String {
    format!("{}<style>{CSS}</style><script>{EFEITOS_JS}{CEU_JS}{MEMORIA_JS}{MEMORIA_GPU_JS}</script>", orion_ui::head_html(""))
}

pub fn greet(hour: u32, en: bool) -> &'static str {
    match hour {
        5..=11 => tr(en, "Bom dia", "Good morning"),
        12..=17 => tr(en, "Boa tarde", "Good afternoon"),
        _ => tr(en, "Boa noite", "Good evening"),
    }
}

/// Fundo do app: névoa azul leve e céu de estrelas esparsas, atrás do conteúdo.
#[component]
pub fn Fundo(children: Element) -> Element {
    use_effect(|| {
        document::eval("(async()=>{let c;while(!(c=document.getElementById('ceu')))await new Promise(r=>setTimeout(r,30));if(!c.dataset.on){c.dataset.on=1;OrionCeu(c);}})()");
    });
    rsx! { div { class: "oi", canvas { id: "ceu", class: "ceu" } {children} } }
}

// ---------------------------------------------------------------- Início

#[derive(Props, Clone, PartialEq)]
pub struct InicioProps {
    /// Como o Orion chama a pessoa.
    pub nome: String,
    /// Textos em inglês.
    #[props(default)]
    pub en: bool,
    /// Hora local (0–23), para a saudação.
    pub hora: u32,
    /// Projetos recentes (até três aparecem).
    pub projetos: Vec<String>,
    /// Projeto escolhido; vazio mostra "Sem projeto".
    #[props(default)]
    pub projeto_atual: String,
    #[props(default = "Auto".to_string())]
    pub modelo: String,
    /// Texto enviado pelo composer (Enter ou botão).
    #[props(default)]
    pub on_enviar: EventHandler<String>,
    #[props(default)]
    pub on_abrir_projeto: EventHandler<String>,
    /// Atalhos de texto: "Ler o briefing", "Resumir o vault"… preenchem o composer.
    #[props(default)]
    pub on_atalho: EventHandler<String>,
    #[props(default)]
    pub on_memoria: EventHandler<()>,
    /// Texto do composer guardado por quem usa a tela (o ditado escreve nele). Sem valor, fica só aqui.
    #[props(default)]
    pub texto: Option<Signal<String>>,
    /// Escolha no seletor de projeto: o nome, ou vazio para "Sem projeto".
    #[props(default)]
    pub on_projeto: EventHandler<String>,
    #[props(default)]
    pub on_anexar: EventHandler<()>,
    /// Microfone: liga e desliga o ditado.
    #[props(default)]
    pub on_ditar: EventHandler<()>,
    #[props(default)]
    pub ditando: bool,
    #[props(default)]
    pub on_voz: EventHandler<()>,
    /// Seletor de modelo de quem usa a tela; sem ele aparece só o nome do modelo.
    #[props(default)]
    pub seletor_modelo: Option<Element>,
    /// Anexos esperando o próximo envio (nomes).
    #[props(default)]
    pub anexos: Vec<String>,
    /// F15.09: cartão do briefing em áudio; `None` esconde.
    #[props(default)]
    pub briefing_audio: Option<CartaoBriefing>,
    /// Clique no botão do cartão, com a ação dele (`gerar`, `ouvir` ou `parar`).
    #[props(default)]
    pub on_briefing_audio: EventHandler<String>,
}

/// F15.09: o que o cartão do briefing em áudio mostra. Quem usa a tela monta os textos.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CartaoBriefing {
    /// "Briefing de hoje" ou "Briefing de sexta, 19/12".
    pub titulo: String,
    /// Linha fina embaixo: "3 min · narrado no seu computador", "Gerando…", um erro.
    pub detalhe: String,
    /// `gerar`, `ouvir` ou `parar`; vazio esconde o botão.
    pub acao: String,
    pub botao: String,
    /// Enquanto gera: botão desligado.
    pub ocupado: bool,
}

#[component]
pub fn Inicio(props: InicioProps) -> Element {
    let en = props.en;
    let saudacao = greet(props.hora, en);
    let palavras = saudacao.split(' ').count();
    let interno = use_signal(String::new);
    let mut texto = props.texto.unwrap_or(interno);
    let mut menu_proj = use_signal(|| false);
    use_effect(|| {
        document::eval("(async()=>{let c;while(!(c=document.getElementById('esfera')))await new Promise(r=>setTimeout(r,30));if(!c.dataset.on){c.dataset.on=1;OrionEsfera(c);}})()");
    });
    let enviar = {
        let h = props.on_enviar;
        move || {
            let t = texto.read().trim().to_string();
            if !t.is_empty() {
                // limpa antes: quem recebe devolve o texto ao campo quando não pode enviar agora
                texto.set(String::new());
                h.call(t);
            }
        }
    };
    let (mut enviar_a, mut enviar_b) = (enviar, enviar);
    let pronto = !texto.read().trim().is_empty();
    rsx! {
        div { class: "home",
            div { class: "eyebrow", span { dangerous_inner_html: orion_ui::BELT_SVG } {tr(en, "Seu espaço com Orion", "Your space with Orion")} }
            // cada palavra sobe da própria máscara (stackyard.css: palavras-por-mascara); o leitor de tela lê a frase inteira
            h1 { aria_label: "{saudacao}, {props.nome}.",
                for (k, w) in saudacao.split(' ').enumerate() {
                    span { key: "{k}", class: "w sp", aria_hidden: "true", style: "--i:{k}", if k + 1 == palavras { "{w}," } else { "{w}" } }
                }
                i { class: "w", aria_hidden: "true", style: "--i:{palavras}", "{props.nome}" }
                span { class: "w", aria_hidden: "true", style: "--i:{palavras + 1}", "." }
            }
            div { class: "sphere", canvas { id: "esfera" } }
            div { class: "composer",
                div { class: "box",
                    textarea {
                        rows: "2",
                        placeholder: tr(en, "Pergunte ou peça algo ao Orion. / para comandos", "Ask Orion anything. / for commands"),
                        value: "{texto}",
                        oninput: move |e| texto.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter && !e.modifiers().shift() {
                                e.prevent_default();
                                enviar_a();
                            }
                        },
                    }
                    if !props.anexos.is_empty() {
                        div { class: "anexos",
                            for a in props.anexos.iter() { span { key: "{a}", "{a}" } }
                        }
                    }
                    div { class: "tools",
                        button { class: "ic", aria_label: tr(en, "Anexar arquivo", "Attach a file"), title: tr(en, "Anexar arquivo", "Attach a file"), onclick: { let h = props.on_anexar; move |_| h.call(()) }, span { dangerous_inner_html: I_PLUS } }
                        span { class: "gap" }
                        button { class: if props.ditando { "ic on" } else { "ic" }, aria_label: tr(en, "Ditar", "Dictate"), aria_pressed: "{props.ditando}", title: if props.ditando { tr(en, "Parar e transcrever", "Stop and transcribe") } else { tr(en, "Ditar", "Dictate") }, onclick: { let h = props.on_ditar; move |_| h.call(()) }, span { dangerous_inner_html: I_MIC } }
                        button { class: "ic", aria_label: tr(en, "Conversa por voz", "Voice chat"), title: tr(en, "Conversa por voz", "Voice chat"), onclick: { let h = props.on_voz; move |_| h.call(()) }, span { dangerous_inner_html: I_WAVE } }
                        button { class: if pronto { "ic send on" } else { "ic send" }, aria_label: tr(en, "Enviar", "Send"), onclick: move |_| enviar_b(), span { dangerous_inner_html: I_UP } }
                    }
                }
                div { class: "pills",
                    div { class: "pmenu",
                        button { aria_haspopup: "menu", aria_expanded: "{menu_proj}", onclick: move |_| { let a = *menu_proj.peek(); menu_proj.set(!a); }, span { dangerous_inner_html: I_FOLDER } if props.projeto_atual.is_empty() { {tr(en, "Sem projeto", "No project")} } else { "{props.projeto_atual}" } span { dangerous_inner_html: I_CHEV } }
                        if *menu_proj.read() {
                            div { class: "pscrim", onclick: move |_| menu_proj.set(false) }
                            div { class: "plist", role: "menu",
                                button { onclick: { let h = props.on_projeto; move |_| { menu_proj.set(false); h.call(String::new()); } }, {tr(en, "Sem projeto", "No project")} }
                                for p in props.projetos.iter().cloned() {
                                    button { key: "{p}", class: if p == props.projeto_atual { "on" } else { "" },
                                        onclick: { let h = props.on_projeto; let p = p.clone(); move |_| { menu_proj.set(false); h.call(p.clone()); } },
                                        span { dangerous_inner_html: I_FOLDER } "{p}" }
                                }
                            }
                        }
                    }
                    match props.seletor_modelo.clone() {
                        Some(el) => el,
                        None => rsx! { button { "{props.modelo}" span { dangerous_inner_html: I_CHEV } } },
                    }
                }
            }
            if let Some(c) = props.briefing_audio.clone() {
                div { class: if c.acao == "parar" { "brief on" } else { "brief" }, role: "group", aria_label: tr(en, "Briefing em áudio", "Audio briefing"),
                    span { class: "bars", aria_hidden: "true", i {} i {} i {} i {} }
                    div { class: "txt",
                        b { "{c.titulo}" }
                        span { "{c.detalhe}" }
                    }
                    if !c.acao.is_empty() {
                        button { class: "act", disabled: c.ocupado,
                            onclick: { let h = props.on_briefing_audio; let a = c.acao.clone(); move |_| h.call(a.clone()) },
                            span { dangerous_inner_html: if c.acao == "parar" { I_STOP } else { I_PLAY } }
                            "{c.botao}"
                        }
                    }
                }
            }
            if !props.projetos.is_empty() {
                div { class: "recent",
                    span { {tr(en, "Projetos recentes", "Recent projects")} }
                    for p in props.projetos.iter().take(3).cloned() {
                        button { key: "{p}", class: "chip", onclick: { let h = props.on_abrir_projeto; let p = p.clone(); move |_| h.call(p.clone()) },
                            span { dangerous_inner_html: I_FOLDER } "{p}"
                        }
                    }
                }
            }
            div { class: "quick",
                button { onclick: { let h = props.on_atalho; move |_| h.call(tr(en, "Ler o briefing da manhã", "Read the morning briefing").into()) }, {tr(en, "Ler o briefing da manhã", "Read the morning briefing")} }
                button { onclick: { let h = props.on_atalho; move |_| h.call(tr(en, "Resuma o que mudou no vault esta semana", "Summarize what changed in the vault this week").into()) }, {tr(en, "Resumir o vault da semana", "Summarize the vault this week")} }
                button { onclick: { let h = props.on_memoria; move |_| h.call(()) }, {tr(en, "Explorar a memória", "Explore the memory")} }
            }
        }
    }
}

// ---------------------------------------------------------------- Memória

#[derive(Clone, PartialEq, Debug, Default)]
struct Stats {
    shown: u64,
    total: u64,
    links: u64,
    dates: u64,
    date: String,
    first: String,
    /// Notas de cada tipo até a data da alça, sem contar o filtro.
    types: [u64; 7],
    /// Notas que nasceram no dia da alça.
    fresh: u64,
}

/// Medidor do painel Ajustes: onde o grafo é desenhado e quantos quadros por segundo.
#[derive(Clone, Default, PartialEq)]
struct Perf {
    gpu: bool,
    quer: bool,
    fps: u64,
    ms: f64,
}

impl Perf {
    fn linha(&self, en: bool) -> String {
        let onde = if self.gpu {
            tr(en, "Desenho na placa de vídeo", "Drawing on the graphics card")
        } else if self.quer {
            tr(en, "Placa de vídeo indisponível, desenho no processador", "Graphics card unavailable, drawing on the processor")
        } else {
            tr(en, "Desenho no processador", "Drawing on the processor")
        };
        if self.fps == 0 {
            format!("{onde} · {}", tr(en, "parado", "idle"))
        } else {
            let ms = format!("{:.1}", self.ms);
            format!("{onde} · {} {} · {} ms", self.fps, tr(en, "quadros/s", "fps"), if en { ms } else { ms.replace('.', ",") })
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Viz {
    i: i64,
    tipo: usize,
    label: String,
    /// Caminho da nota no vault (`pasta/arquivo.md`); vazio nos nós da memória do núcleo.
    path: String,
    folder: String,
    date: String,
    status: String,
    tags: String,
    deg: u64,
    local: u64,
    nb: Vec<(i64, String, usize)>,
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn parse_viz(n: &Value) -> Option<Viz> {
    if n.is_null() {
        return None;
    }
    Some(Viz {
        i: n["i"].as_i64()?,
        tipo: n["tipo"].as_u64().unwrap_or(4) as usize,
        label: s(n, "label"),
        path: s(n, "path"),
        folder: s(n, "folder"),
        date: s(n, "date"),
        status: s(n, "status"),
        tags: s(n, "tags"),
        deg: n["deg"].as_u64().unwrap_or(0),
        local: n["local"].as_u64().unwrap_or(0),
        nb: n["nb"].as_array().map(|a| a.iter().map(|x| (x["i"].as_i64().unwrap_or(-1), s(x, "label"), x["tipo"].as_u64().unwrap_or(4) as usize)).collect()).unwrap_or_default(),
    })
}

/// `2026-10-15` → `15/10/2026`.
fn br_date(d: &str) -> String {
    let p: Vec<&str> = d.split('-').collect();
    if p.len() == 3 {
        format!("{}/{}/{}", p[2], p[1], p[0])
    } else {
        d.to_string()
    }
}

/// Data como a pessoa lê: `15/10/2026`; em inglês fica `2026-10-15`, que não confunde dia e mês.
fn data(en: bool, d: &str) -> String {
    if en {
        d.to_string()
    } else {
        br_date(d)
    }
}

#[derive(Props, Clone, PartialEq)]
pub struct MemoriaProps {
    /// Textos em inglês.
    #[props(default)]
    pub en: bool,
    /// Grafo no formato do snapshot (`t`, `f`, `n`, `e`). Sem valor, usa o snapshot embutido.
    #[props(default)]
    pub vault: Option<String>,
    #[props(default = READ_NOTES.iter().map(|s| s.to_string()).collect())]
    pub lidas: Vec<String>,
    /// Nota a selecionar ao abrir (por título).
    #[props(default)]
    pub selecionar: Option<String>,
    /// "Abrir nota" no painel de detalhes: caminho `pasta/título.md`.
    #[props(default)]
    pub on_abrir_nota: EventHandler<String>,
    /// Texto à direita do contador (ex.: "git pull às 09:41").
    #[props(default)]
    pub nota_sync: String,
}

#[component]
pub fn Memoria(props: MemoriaProps) -> Element {
    let en = props.en;
    // sem notas lidas nesta conversa o botão "Lidas agora" não teria o que mostrar
    let tem_lidas = !props.lidas.is_empty();
    let mut filt = use_signal(|| [true, true, true, true, true, true, false]);
    let mut q = use_signal(String::new);
    let mut lidas_on = use_signal(|| false);
    let mut cut = use_signal(|| 0u64);
    // A alça segue a data que o grafo mostra (começa no fim e anda sozinha no play). Antes ela era posta no fim a
    // cada contagem, e levá-la ao começo (0) a fazia voltar ao fim.
    let mut playing = use_signal(|| false);
    // Notas por dia (barras da linha do tempo) e por tipo no vault inteiro (tipo sem nota não ganha chip).
    let mut hist = use_signal(Vec::<u64>::new);
    let mut tall = use_signal(|| None::<[u64; 7]>);
    // Tipo isolado pela legenda e os filtros de antes, para voltar a eles.
    let mut solo = use_signal(|| None::<(usize, [bool; 7])>);
    let mut stats = use_signal(Stats::default);
    let mut sel = use_signal(|| None::<Viz>);
    let mut ajustes = use_signal(|| false);
    let mut forcas = use_signal(|| [0.5f32; 4]);
    let mut perf = use_signal(Perf::default);

    let ev = use_hook(|| {
        let data = props.vault.clone().unwrap_or_else(|| VAULT_JSON.to_string());
        let lidas = serde_json::to_string(&props.lidas).unwrap_or_else(|_| "[]".into());
        let inicial = props.selecionar.as_ref().map(|n| json!({"k":"selectByLabel","v":n}).to_string()).unwrap_or_else(|| "null".into());
        // `await`: o script fica vivo esperando os comandos. Sem ele o eval terminava na hora e o Dioxus largava
        // o canal: filtros, busca, forças, zoom e a linha do tempo não chegavam ao grafo.
        document::eval(&format!(
            "await (async()=>{{let c;while(!(c=document.getElementById('grafo')))await new Promise(r=>setTimeout(r,30));\
             const m=OrionMemoria(c,{data},{lidas},v=>dioxus.send(v));const ini={inicial};if(ini)m.cmd(ini);\
             while(true){{const c2=await dioxus.recv();m.cmd(c2);}}}})()"
        ))
    });
    let tx = ev;
    let send = move |v: Value| {
        let _ = tx.send(v);
    };
    let mut rx = ev;
    use_future(move || async move {
        while let Ok(v) = rx.recv::<Value>().await {
            match v["k"].as_str() {
                Some("stats") => {
                    let mut st = stats.write();
                    st.shown = v["shown"].as_u64().unwrap_or(0);
                    st.total = v["total"].as_u64().unwrap_or(0);
                    st.links = v["links"].as_u64().unwrap_or(0);
                    st.dates = v["dates"].as_u64().unwrap_or(0);
                    st.date = s(&v, "date");
                    st.first = s(&v, "first");
                    st.fresh = v["fresh"].as_u64().unwrap_or(0);
                    for (i, n) in v["types"].as_array().into_iter().flatten().take(7).enumerate() {
                        st.types[i] = n.as_u64().unwrap_or(0);
                    }
                    if let Some(c) = v["cut"].as_u64() {
                        if *cut.peek() != c {
                            cut.set(c);
                        }
                    }
                }
                Some("hist") => {
                    hist.set(v["v"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0)).collect()).unwrap_or_default());
                    let mut t = [0u64; 7];
                    for (i, n) in v["all"].as_array().into_iter().flatten().take(7).enumerate() {
                        t[i] = n.as_u64().unwrap_or(0);
                    }
                    tall.set(Some(t));
                }
                Some("play") => playing.set(v["v"].as_bool().unwrap_or(false)),
                Some("sel") => sel.set(parse_viz(&v["node"])),
                Some("perf") => perf.set(Perf {
                    gpu: v["gpu"].as_bool().unwrap_or(false),
                    quer: v["quer"].as_bool().unwrap_or(false),
                    fps: v["fps"].as_u64().unwrap_or(0),
                    ms: v["ms"].as_f64().unwrap_or(0.0),
                }),
                _ => {}
            }
        }
    });

    let st = stats.read().clone();
    let cur = sel.read().clone();
    // Legenda: um clique mostra só aquele tipo e enquadra; outro clique no mesmo tipo volta aos filtros de antes.
    let mut isolar = move |i: usize| {
        let atual = *solo.peek();
        let f = match atual {
            Some((t, antes)) if t == i => {
                solo.set(None);
                antes
            }
            _ => {
                let antes = atual.map(|(_, a)| a).unwrap_or(*filt.peek());
                let mut f = [false; 7];
                f[i] = true;
                solo.set(Some((i, antes)));
                f
            }
        };
        filt.set(f);
        send(json!({"k":"filt","v":f}));
        send(json!({"k":"fit"}));
    };
    // tipo sem nenhuma nota no vault some dos chips e da legenda (antes de o grafo contar, todos aparecem)
    let tem = move |i: usize| tall.read().is_none_or(|t| t[i] > 0);
    // raiz quadrada: o dia da importação do vault não achata os outros
    let barras: Vec<String> = {
        let h = hist.read();
        let pico = h.iter().copied().max().unwrap_or(0).max(1) as f64;
        h.iter().map(|&n| format!("height:{:.1}%", 8.0 + 92.0 * (n as f64 / pico).sqrt())).collect()
    };
    let solo_now = *solo.read();
    rsx! {
        div { class: "mem",
            div { class: "top",
                label { class: "search",
                    span { dangerous_inner_html: I_SEARCH }
                    input {
                        placeholder: tr(en, "Buscar notas, tags ou pastas", "Search notes, tags or folders"),
                        value: "{q}",
                        oninput: move |e| { q.set(e.value()); send(json!({"k":"q","v":e.value()})); },
                    }
                }
                for (i, (_, _, cor)) in TIPOS.iter().enumerate().filter(|(i, _)| tem(*i)) {
                    button {
                        key: "{i}",
                        class: if filt.read()[i] { "flt" } else { "flt off" },
                        style: "--c:{cor}",
                        aria_pressed: "{filt.read()[i]}",
                        onclick: move |_| {
                            let mut f = *filt.read();
                            f[i] = !f[i];
                            filt.set(f);
                            solo.set(None);
                            send(json!({"k":"filt","v":f}));
                        },
                        i { class: "d" } {tipo_plural(en, i)}
                        span { class: "n", "{st.types[i]}" }
                    }
                }
                if let Some((t, antes)) = solo_now {
                    button {
                        class: "flt solo",
                        title: tr(en, "Voltar aos filtros de antes", "Back to the previous filters"),
                        onclick: move |_| {
                            solo.set(None);
                            filt.set(antes);
                            send(json!({"k":"filt","v":antes}));
                            send(json!({"k":"fit"}));
                        },
                        {format!("{} {}", tr(en, "Só", "Only"), tipo_plural(en, t))}
                        span { dangerous_inner_html: I_X }
                    }
                }
                if tem_lidas {
                    button {
                        class: if *lidas_on.read() { "flt on-read" } else { "flt" },
                        aria_pressed: "{lidas_on}",
                        onclick: move |_| { let v = !*lidas_on.read(); lidas_on.set(v); send(json!({"k":"read","v":v})); },
                        span { dangerous_inner_html: I_EYE } {tr(en, "Lidas agora", "Read now")}
                    }
                }
                span { class: "count",
                    "{st.shown} " {tr(en, "de", "of")} " {st.total} " {tr(en, "notas", "notes")} " · {st.links} links"
                    if !props.nota_sync.is_empty() { " · {props.nota_sync}" }
                }
            }
            div { class: "stage2",
                canvas { id: "grafo", class: "g" }
                // F17.02: brilho dos nós somado por cima do grafo; some sozinho sem WebGPU ou com o brilho desligado
                canvas { class: "brilho", aria_hidden: "true" }
                div { class: "legend",
                    for (i, (_, _, cor)) in TIPOS.iter().enumerate().filter(|(i, _)| tem(*i)) {
                        button {
                            key: "{i}",
                            class: match solo_now { Some((t, _)) if t == i => "lg on", _ if !filt.read()[i] => "lg off", _ => "lg" },
                            style: "--c:{cor}",
                            title: if matches!(solo_now, Some((t, _)) if t == i) { tr(en, "Voltar aos filtros de antes", "Back to the previous filters").to_string() } else { format!("{} {}", tr(en, "Mostrar só", "Show only"), tipo_plural(en, i)) },
                            onclick: move |_| isolar(i),
                            i {} {tipo_um(en, i)}
                        }
                    }
                }
                if ajustes() {
                    div { class: "forcas",
                        div { class: "fh", b { {tr(en, "Forças", "Forces")} } button { onclick: move |_| { forcas.set([0.5; 4]); send(json!({"k":"forceReset"})); }, {tr(en, "Restaurar", "Reset")} } }
                        for (i, nome, dica) in [(0usize, tr(en, "Força central", "Center force"), tr(en, "Puxa as notas para o centro", "Pulls notes to the center")), (1, tr(en, "Força de repulsão", "Repel force"), tr(en, "Afasta as notas umas das outras", "Pushes notes apart")), (2, tr(en, "Força dos links", "Link force"), tr(en, "Puxa as notas ligadas", "Pulls linked notes")), (3, tr(en, "Distância dos links", "Link distance"), tr(en, "Tamanho ideal de cada link", "Ideal length of each link"))] {
                            label { key: "{i}",
                                span { "{nome}" } small { "{dica}" }
                                input { r#type: "range", min: "0", max: "1", step: "0.01", value: "{forcas.read()[i]}",
                                    oninput: move |e| { let v = e.value().parse::<f32>().unwrap_or(0.5); forcas.write()[i] = v; let eixo = ["c", "r", "l", "d"][i]; send(json!({"k":"force","i":eixo,"v":v})); } }
                            }
                        }
                        p { {tr(en, "Arraste uma nota: as vizinhas vão junto.", "Drag a note: its neighbors follow.")} }
                        div { class: "gpu",
                            button {
                                class: if perf.read().quer { "flt" } else { "flt off" },
                                onclick: move |_| { let v = !perf.read().quer; perf.write().quer = v; send(json!({"k":"gpu","v":v})); },
                                {tr(en, "Usar a placa de vídeo", "Use the graphics card")}
                            }
                            small { {perf.read().linha(en)} }
                        }
                    }
                }
                div { class: "zoom",
                    button { class: if ajustes() { "ic on" } else { "ic" }, aria_label: tr(en, "Ajustes do grafo", "Graph settings"), onclick: move |_| { let v = !ajustes(); ajustes.set(v); send(json!({"k":"perf","v":v})); }, span { dangerous_inner_html: I_GEAR } }
                    button { class: "ic", aria_label: tr(en, "Aproximar", "Zoom in"), onclick: move |_| send(json!({"k":"zoom","v":1.25})), span { dangerous_inner_html: I_PLUS } }
                    button { class: "ic", aria_label: tr(en, "Afastar", "Zoom out"), onclick: move |_| send(json!({"k":"zoom","v":0.8})), span { dangerous_inner_html: I_MINUS } }
                    button { class: "ic", aria_label: tr(en, "Enquadrar", "Fit"), onclick: move |_| send(json!({"k":"fit"})), span { dangerous_inner_html: I_FIT } }
                }
                if let Some(n) = cur {
                    div { class: "det",
                        div { class: "tp", style: "--c:{TIPOS[n.tipo.min(6)].2}",
                            i {} {tipo_um(en, n.tipo)}
                            button { aria_label: tr(en, "Fechar", "Close"), onclick: move |_| send(json!({"k":"select","v":-1})), span { dangerous_inner_html: I_X } }
                        }
                        h2 { "{n.label}" }
                        dl {
                            dt { {tr(en, "Pasta", "Folder")} } dd { "{n.folder}" }
                            if !n.date.is_empty() { dt { {tr(en, "Data", "Date")} } dd { "{data(en, &n.date)}" } }
                            if !n.status.is_empty() { dt { "Status" } dd { "{n.status}" } }
                            if !n.tags.is_empty() { dt { "Tags" } dd { "{n.tags}" } }
                            dt { {tr(en, "Conexões", "Connections")} } dd { "{n.deg}" }
                        }
                        div { class: "acts",
                            if let Some(p) = note_path(&n) {
                                button { class: "btn ghost", onclick: { let h = props.on_abrir_nota; move |_| h.call(p.clone()) }, {tr(en, "Abrir nota", "Open note")} }
                            }
                            button { class: "btn ghost", onclick: move |_| send(json!({"k":"local"})),
                                {match n.local { 0 => tr(en, "Grafo local", "Local graph"), 1 => tr(en, "Local · 1 nível", "Local · 1 level"), _ => tr(en, "Local · 2 níveis", "Local · 2 levels") }}
                            }
                        }
                        if !n.nb.is_empty() {
                            h3 { {tr(en, "Ligadas", "Linked")} }
                            div { class: "nbs",
                                for (j, nome, tipo) in n.nb.clone() {
                                    button { key: "{j}", style: "--c:{TIPOS[tipo.min(6)].2}", onclick: move |_| send(json!({"k":"select","v":j})), i {} span { "{nome}" } }
                                }
                            }
                        }
                    }
                }
            }
            // Linha do tempo: barras com as notas de cada dia, alça para voltar no tempo e play para ver o vault crescer.
            // Sem nenhuma data no grafo, não aparece.
            if st.dates > 0 {
                div { class: "time",
                    if st.dates > 1 {
                        button {
                            class: if playing() { "ic play on" } else { "ic play" },
                            aria_label: if playing() { tr(en, "Pausar", "Pause") } else { tr(en, "Ver o vault crescer", "Watch the vault grow") },
                            title: if playing() { tr(en, "Pausar", "Pause") } else { tr(en, "Ver o vault crescer", "Watch the vault grow") },
                            onclick: move |_| { let v = !playing(); playing.set(v); send(json!({"k":"play","v":v})); },
                            span { dangerous_inner_html: if playing() { I_PAUSE } else { I_PLAY } }
                        }
                    }
                    span { "{data(en, &st.first)}" }
                    div { class: "track",
                        if !barras.is_empty() {
                            div { class: "hist", aria_hidden: "true",
                                for (k, alt) in barras.iter().enumerate() {
                                    i {
                                        key: "{k}",
                                        class: if k as u64 == cut() { "cur" } else if (k as u64) < cut() { "on" } else { "" },
                                        style: "{alt}",
                                    }
                                }
                            }
                        }
                        input {
                            r#type: "range",
                            min: "0",
                            max: "{st.dates.saturating_sub(1)}",
                            value: "{cut}",
                            aria_label: tr(en, "Data do grafo", "Graph date"),
                            oninput: move |e| {
                                let v: u64 = e.value().parse().unwrap_or(0);
                                cut.set(v);
                                playing.set(false);
                                send(json!({"k":"cut","v":v}));
                            },
                        }
                    }
                    span { class: "ate",
                        {tr(en, "até", "until")} " {data(en, &st.date)}"
                        if st.fresh > 0 { b { " · +{st.fresh} " {tr(en, "neste dia", "that day")} } }
                    }
                }
            }
        }
    }
}

/// Arquivo que "Abrir nota" abre: o caminho do vault; sem ele, `pasta/nome.md` (snapshot de exemplo).
/// Nós da memória do núcleo (fatos, tópicos, conversas) não são arquivos: sem botão.
fn note_path(n: &Viz) -> Option<String> {
    if !n.path.is_empty() {
        return Some(n.path.clone());
    }
    if n.folder.starts_with("Memória/") {
        return None;
    }
    Some(if n.folder.is_empty() { format!("{}.md", n.label) } else { format!("{}/{}.md", n.folder, n.label) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saudacao_por_hora() {
        assert_eq!(greet(3, false), "Boa noite");
        assert_eq!(greet(9, false), "Bom dia");
        assert_eq!(greet(15, false), "Boa tarde");
        assert_eq!(greet(21, false), "Boa noite");
        assert_eq!(greet(9, true), "Good morning");
    }

    #[test]
    fn abrir_nota_usa_o_caminho_do_vault() {
        let mut n = Viz { i: 0, tipo: 0, label: "Orion".into(), path: "01 Projetos/Orion/Orion.md".into(), folder: "01 Projetos/Orion".into(),
            date: String::new(), status: String::new(), tags: String::new(), deg: 0, local: 0, nb: vec![] };
        assert_eq!(note_path(&n).as_deref(), Some("01 Projetos/Orion/Orion.md"));
        n.path.clear();
        assert_eq!(note_path(&n).as_deref(), Some("01 Projetos/Orion/Orion.md"));
        n.folder = "Memória/Fatos".into();
        assert_eq!(note_path(&n), None);
    }

    #[test]
    fn data_brasileira() {
        assert_eq!(br_date("2026-10-15"), "15/10/2026");
        assert_eq!(br_date(""), "");
    }

    #[test]
    fn snapshot_do_vault_valido() {
        let v: Value = serde_json::from_str(VAULT_JSON).unwrap();
        assert_eq!(v["t"].as_array().unwrap().len(), TIPOS.len());
        assert!(v["n"].as_array().unwrap().len() > 100);
    }
}
