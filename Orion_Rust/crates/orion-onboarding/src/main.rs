//! `orion-onboarding`: abre o primeiro uso sozinho, com dados de exemplo, para ver e capturar as telas.
//! Uso: `orion-onboarding [--step=N] [--en]` (N de 0 a 6). Sem `--preview` o processo é o filho do `orion.exe`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use orion_onboarding::ipc::Link;
use orion_onboarding::ui::{run, Launch};
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let start_step = args.iter().find_map(|a| a.strip_prefix("--step=")).and_then(|v| v.parse().ok()).unwrap_or(0);
    run(Launch {
        defaults: json!({"user":"antonio","vault":"C:\\Vault","backup":"D:\\Backups","encrypted_available":true,"hello_available":true,
            "trusted":["D:\\Trabalho\\Clientes"],"blocked":["C:\\Users\\antonio\\Documents\\Fiscal"],
            "detected":[{"source":"Claude","kind":"mcp","path":"C:\\Users\\antonio\\.claude.json"}]}),
        link: Link::preview(),
        start_step,
        preview: true,
        english: args.iter().any(|a| a == "--en"),
    });
}
