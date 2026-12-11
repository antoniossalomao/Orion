//! `orion-settings`: abre as Configurações sozinhas, com dados de exemplo, para ver e capturar as telas.
//! Uso: `orion-settings [--page=geral|conta|privacidade|modelos|uso|memoria|conectores|voz|sistema]`.
//! Com a variável `ORION_CONFIGURACOES_UI` definida, é o filho do `orion.exe` e fala com ele por stdin/stdout.
#![cfg_attr(windows, windows_subsystem = "windows")]

use orion_settings::link::Link;
use orion_settings::ui::{run, Launch};
use serde_json::json;

fn main() {
    let page = std::env::args().find_map(|a| a.strip_prefix("--page=").map(str::to_string));
    if std::env::var_os(orion_settings::CHILD_ENV).is_some() {
        match Link::connect() {
            Ok((link, init)) => run(Launch { init, link, page }),
            Err(e) => eprintln!("orion-settings: {e}"),
        }
        return;
    }
    run(Launch { init: json!({"values":{"name":"Antônio","call":"Antônio","tools.0":true,"auto":false}}), link: Link::preview(), page });
}
