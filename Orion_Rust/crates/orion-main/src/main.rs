//! `orion-main`: abre a janela principal sozinha, com dados de exemplo, para ver e capturar as telas.
//! Uso: `orion-main [--screen=splash|login|face-reading|face-success|face-error|home|chat|chat-agente|chat-vault|memoria|configuracoes|aprovacoes|projetos|rotinas|paleta|captura|mini|nuvem|conhecimento|arquivadas|maestro|automelhoria|vida|web|estudo|ctx|ctx-arquivos|ctx-diff|ctx-terminal|ctx-terminal-vivo|ctx-artefatos|ctx-github|voz|ditado|camera|camera-luz|menu-modelo|menu-conversa|menu-conta|editor|conflito] [--en]`.
//! Sem `--preview` o processo é o filho do `orion.exe`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use orion_main::link::Link;
use orion_main::ui::{run, Launch};
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let scene = args.iter().find_map(|a| a.strip_prefix("--screen=")).unwrap_or("login").to_string();
    if !args.iter().any(|a| a == "--preview") && std::env::var_os(orion_main::CHILD_ENV).is_some() {
        if let Err(e) = orion_main::run_child() {
            eprintln!("orion-main: {e}");
            std::process::exit(1);
        }
        return;
    }
    // cenas de captura das camadas: o principal de exemplo responde `overlay_estado` conforme esta variável
    if matches!(scene.as_str(), "voz" | "ditado" | "camera" | "camera-luz") {
        std::env::set_var("ORION_PREVIEW_OVERLAY", &scene);
    }
    run(Launch {
        init: json!({"user":"antonio","name":"Antônio","face_id":true,
            "projects":["Orion","Vault","Nortis"],
            "convs":[
                {"id":"c1","title":"Janela principal em Dioxus","day":"Hoje","pinned":true},
                {"id":"c2","title":"Resumo da semana no vault","day":"Hoje"},
                {"id":"c3","title":"Ícone novo do Orion","day":"Ontem"},
                {"id":"c4","title":"Voz Charon com a chave do Gemini","day":"Ontem"},
                {"id":"c5","title":"Instalador em Dioxus","day":"7 dias"},
                {"id":"c6","title":"Auditoria das funções","day":"Mais antigos"}]}),
        link: Link::preview(),
        scene,
        english: args.iter().any(|a| a == "--en"),
    });
}
