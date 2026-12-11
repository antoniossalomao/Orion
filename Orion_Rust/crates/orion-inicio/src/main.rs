//! Abre as telas Início e Memória sozinhas, com dados de exemplo, para ver e capturar.
//! Uso: `orion-inicio [--tela=inicio|memoria] [--nota=Título]`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use orion_inicio::{Fundo, Inicio, Memoria};

#[derive(Clone)]
struct Args {
    tela: String,
    nota: Option<String>,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().find_map(|x| x.strip_prefix(k).map(str::to_string));
    let args = Args { tela: get("--tela=").unwrap_or_else(|| "inicio".into()), nota: get("--nota=") };
    let w = WindowBuilder::new().with_title("Orion").with_inner_size(LogicalSize::new(1440.0, 900.0));
    let cfg = Config::new()
        .with_window(w)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((5, 6, 10, 255))
        .with_data_directory(std::env::temp_dir().join("orion-inicio-webview"))
        .with_custom_head(orion_inicio::head_html());
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(args).launch(App);
}

#[component]
fn App() -> Element {
    let args = use_context::<Args>();
    let mut tela = use_signal(|| args.tela.clone());
    let hora = { use chrono::Timelike; chrono::Local::now().hour() };
    rsx! {
        Fundo {
            if tela() == "memoria" {
                Memoria { selecionar: args.nota.clone(), nota_sync: "git pull às 09:41".to_string() }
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
