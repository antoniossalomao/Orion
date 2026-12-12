//! Ponto de entrada do executável `orion-setup` (`Orion Setup.exe`).
//!
//! Abre a interface Dioxus (WebView2) numa janela sem borda de 960×600 px, centralizada, com cantos
//! arredondados do Windows 11, e sem abrir console (`windows_subsystem = "windows"`).
//! Desinstalação (`--uninstall`) e notas de versão (`--whats-new`) usam a mesma base Dioxus.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod elevation;

use orion_setup::system::PcInfo;
use orion_setup::ui::Launch;

fn main() {
    if elevation::relaunch_if_needed() {
        return;
    }

    let args: Vec<String> = std::env::args().collect();
    match orion_setup::register::handle_uninstall_args(&args) {
        Some(orion_setup::register::UninstallAction::Exit(code)) => std::process::exit(code),
        Some(orion_setup::register::UninstallAction::Ui(dir)) => {
            orion_setup::uninstall_ui::run(dir);
            return;
        }
        None => {}
    }
    if let Some(i) = args.iter().position(|a| a == "--whats-new") {
        let dir = args.get(i + 1).map(std::path::PathBuf::from).unwrap_or_default();
        let english = args.iter().any(|a| a == "--lang=en");
        orion_setup::whats_new_ui::run(dir, english);
        return;
    }

    let real_install = !args.iter().any(|a| a == "--preview" || a == "--prototype-hw");
    let use_proto_hw = args.iter().any(|a| a == "--prototype-hw");
    let start_step = args
        .iter()
        .find_map(|a| a.strip_prefix("--step="))
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    orion_setup::ui::run(Launch {
        pc: if use_proto_hw { PcInfo::prototype_reference() } else { PcInfo::detect() },
        dry_run: !real_install,
        start_step,
        sound: !args.iter().any(|a| a == "--mute"),
    });
}
