//! `orion-island`: ilha de desktop em Dioxus (ver [`orion_island::app`]).
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    // prévia da barra de voz e das legendas (F15.07, F15.08): `orion-island --overlay=voz|legenda [--en]`
    if std::env::args().any(|a| a.starts_with("--overlay=")) {
        return orion_island::overlay::run();
    }
    orion_island::app::run();
}
