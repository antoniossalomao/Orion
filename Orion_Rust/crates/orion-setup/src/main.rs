//! Ponto de entrada do executável `orion-setup` (`Orion Setup.exe`).
//!
//! Abre a interface Dioxus (WebView2) numa janela sem borda de 960×600 px, centralizada, com cantos
//! arredondados do Windows 11, e sem abrir console (`windows_subsystem = "windows"`).
//! Desinstalação e notas de versão seguem em `iced` por enquanto e escolhem o renderizador abaixo.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod elevation;

use orion_setup::system::PcInfo;
use orion_setup::ui::Launch;

/// Prefere GPU real nas janelas em `iced`; sem ela, cai para o renderizador de CPU.
fn pick_iced_backend() {
    if std::env::var_os("ICED_BACKEND").is_none() {
        let instance = iced::wgpu::Instance::new(&iced::wgpu::InstanceDescriptor::from_env_or_default());
        let hardware = instance.enumerate_adapters(iced::wgpu::Backends::all()).iter().any(|adapter| {
            let info = adapter.get_info();
            matches!(info.device_type, iced::wgpu::DeviceType::DiscreteGpu | iced::wgpu::DeviceType::IntegratedGpu | iced::wgpu::DeviceType::VirtualGpu)
                && !info.name.contains("Microsoft Basic Render Driver")
        });
        std::env::set_var("ICED_BACKEND", if hardware { "wgpu,tiny-skia" } else { "tiny-skia" });
    }
}

fn main() -> iced::Result {
    if elevation::relaunch_if_needed() {
        return Ok(());
    }

    let args: Vec<String> = std::env::args().collect();
    match orion_setup::register::handle_uninstall_args(&args) {
        Some(orion_setup::register::UninstallAction::Exit(code)) => std::process::exit(code),
        Some(orion_setup::register::UninstallAction::Ui(dir)) => {
            pick_iced_backend();
            return orion_setup::uninstall_ui::run(dir);
        }
        None => {}
    }
    if let Some(i) = args.iter().position(|a| a == "--whats-new") {
        pick_iced_backend();
        let dir = args.get(i + 1).map(std::path::PathBuf::from).unwrap_or_default();
        let english = args.iter().any(|a| a == "--lang=en");
        return orion_setup::whats_new_ui::run(dir, english);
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
    Ok(())
}
