//! Abre as telas Início e Memória sozinhas, com dados de exemplo, para ver e capturar.
//! Uso: `orion-inicio [--tela=inicio|memoria] [--nota=Título] [--nos=10000] [--grafo=cpu]`.
//! `--nos=N` troca o vault de exemplo por um grafo sintético de N notas (teste de carga da F16.04);
//! `--grafo=cpu` desliga a placa de vídeo para comparar com o desenho no processador.
#![cfg_attr(windows, windows_subsystem = "windows")]

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use orion_inicio::{Fundo, Inicio, Memoria};

#[derive(Clone)]
struct Args {
    tela: String,
    nota: Option<String>,
    vault: Option<String>,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().find_map(|x| x.strip_prefix(k).map(str::to_string));
    let vault = get("--nos=").and_then(|n| n.parse::<usize>().ok()).map(|n| sintetico(n.clamp(1, 50_000)));
    let args = Args { tela: get("--tela=").unwrap_or_else(|| "inicio".into()), nota: get("--nota="), vault };
    let cpu = get("--grafo=").is_some_and(|g| g == "cpu");
    let w = WindowBuilder::new().with_title("Orion").with_inner_size(LogicalSize::new(1440.0, 900.0));
    let cfg = Config::new()
        .with_window(w)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((5, 6, 10, 255))
        .with_data_directory(orion_ui::webview_data_dir())
        .with_custom_head(if cpu { format!("<script>window.ORION_GRAFO_CPU=true</script>{}", orion_inicio::head_html()) } else { orion_inicio::head_html() });
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(args).launch(App);
}

#[component]
fn App() -> Element {
    let args = use_context::<Args>();
    orion_ui::use_pause_when_hidden();
    let mut tela = use_signal(|| args.tela.clone());
    let hora = { use chrono::Timelike; chrono::Local::now().hour() };
    rsx! {
        Fundo {
            if tela() == "memoria" {
                Memoria { vault: args.vault.clone(), selecionar: args.nota.clone(), nota_sync: "git pull às 09:41".to_string() }
            } else {
                Inicio {
                    nome: "Antônio".to_string(),
                    hora,
                    projetos: vec!["Orion".to_string(), "Vault".to_string(), "Nortis".to_string()],
                    on_memoria: move |_| tela.set("memoria".into()),
                }
            }
        }
    }
}

/// Grafo sintético no formato do `vault.json`: poucos projetos e áreas, ligações com preferência pelas notas antigas
/// (aparecem hubs, como num vault real) e cerca de duas ligações por nota.
fn sintetico(n: usize) -> String {
    let mut s: u32 = 12345;
    let mut r = move || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        f64::from(s) / 4_294_967_296.0
    };
    let inicio = chrono::NaiveDate::from_ymd_opt(2026, 1, 1);
    let mut nos = Vec::with_capacity(n);
    let mut arestas = Vec::with_capacity(n * 4);
    for i in 0..n {
        let t = if r() < 0.03 { 0 } else if r() < 0.05 { 1 } else { 2 + (r() * 5.0) as u64 };
        let dia = chrono::Days::new((r() * 340.0) as u64);
        let data = inicio.and_then(|d| d.checked_add_days(dia)).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
        let (x, y) = (((r() - 0.5) * 800.0).round() as i64, ((r() - 0.5) * 800.0).round() as i64);
        nos.push(serde_json::json!([format!("Nota {i}"), t, 0, data, "", "", x, y]));
        if i > 0 {
            for _ in 0..1 + (r() * 3.0) as usize {
                arestas.push(i);
                arestas.push((i as f64 * r() * r()) as usize);
            }
        }
    }
    serde_json::json!({ "t": ["projeto", "area", "conceito", "pesquisa", "recurso", "conversa", "relatorio"], "f": ["Sintético"], "n": nos, "e": arestas, "at": "" }).to_string()
}
