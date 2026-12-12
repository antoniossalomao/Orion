//! Janela do desinstalador em Dioxus (WebView2), no visual do instalador: céu à esquerda e três
//! perguntas separadas (app, modelos, dados). O vault nunca é tocado, e modelos e dados começam desmarcados.

use crate::register::{uninstall, UninstallOptions, UninstallReport, WindowsRegistrar};
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use orion_ui::{center, round_corners, SkyPane, TitleBar};
use std::path::PathBuf;

/// CSS só desta janela: botão de desinstalar em vermelho e o switch obrigatório travado.
const CSS: &str = r#"
.btn.primary.del { background: var(--danger); color: #2a0a0f; }
.btn.primary.del:hover:not(:disabled) { background: #f6939d; }
.opt:disabled { cursor: default; } .opt:disabled .sw { opacity: .55; }
.done-h { color: var(--ok); }
.fail-h { color: var(--danger); }
.wait { margin-top: 20px; }
"#;

/// Pasta do app que vai sair (vem de `--uninstall`).
#[derive(Clone)]
struct Target(PathBuf);

#[derive(Clone, PartialEq)]
enum Phase {
    Ask,
    Running,
    Done { summary: String, kept: Option<String> },
    Failed(String),
}

fn finished(report: UninstallReport) -> Phase {
    let summary = format!(
        "{} arquivos do app, {} modelos{}.",
        report.removed_files,
        report.removed_models,
        if report.removed_data { ", dados" } else { "" }
    );
    let kept = (!report.kept_modified.is_empty()).then(|| format!("Mantidos por terem sido alterados: {}", report.kept_modified.join(", ")));
    Phase::Done { summary, kept }
}

/// Abre a janela; o processo termina quando ela fecha.
pub fn run(dir: PathBuf) {
    let cfg = orion_ui::window_config("Desinstalar o Orion", std::env::temp_dir().join("orion-setup-webview"), CSS);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(Target(dir)).launch(App);
}

#[component]
fn App() -> Element {
    let Target(dir) = consume_context::<Target>();
    let window = use_window();
    let mut options = use_signal(UninstallOptions::default);
    let mut phase = use_signal(|| Phase::Ask);

    {
        let window = window.clone();
        use_hook(move || {
            center(&window);
            round_corners(&window);
        });
    }

    // Enquanto remove, a janela não fecha: a desinstalação pela metade deixaria o registro inconsistente.
    let close = {
        let window = window.clone();
        move || {
            if *phase.peek() != Phase::Running {
                window.close();
            }
        }
    };
    let remove = move |_| {
        if *phase.peek() != Phase::Ask {
            return;
        }
        phase.set(Phase::Running);
        let dir = dir.clone();
        let chosen = *options.peek();
        spawn(async move {
            let result = tokio::task::spawn_blocking(move || uninstall(&dir, &WindowsRegistrar, chosen))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            phase.set(match result {
                Ok(report) => finished(report),
                Err(e) => Phase::Failed(e),
            });
        });
    };

    let close_key = close.clone();
    let onkey = move |e: KeyboardEvent| {
        if e.key() == Key::Escape {
            close_key();
        }
    };
    let close_bar = close.clone();
    let close_cancel = close.clone();
    let close_end = close;
    let o = *options.read();
    let current = phase.read().clone();
    let running = current == Phase::Running;
    let star = if matches!(current, Phase::Done { .. }) { "Até logo" } else { "" };

    rsx! {
        div { class: "shell", tabindex: "0", autofocus: true, onkeydown: onkey,
            TitleBar { title: "Desinstalar o Orion", version: env!("CARGO_PKG_VERSION"), on_close: move |_| close_bar() }
            div { class: "body",
                SkyPane { by: "por", counter: "Desinstalação", star }
                div { class: "pane",
                    div { class: "stage",
                        match current.clone() {
                            Phase::Ask | Phase::Running => rsx! {
                                p { class: "eyebrow", "Desinstalar" }
                                h1 { "Desinstalar o Orion" }
                                p { class: "lead", "O app e os atalhos sempre saem. O seu vault nunca é tocado." }
                                div { class: "opts",
                                    button { class: "opt", role: "switch", aria_checked: "true", disabled: true,
                                        div { b { "Remover o app" } span { "Obrigatório: programa, atalhos e o registro no Windows." } }
                                        i { class: "sw on" }
                                    }
                                    button { class: "opt", role: "switch", aria_checked: "{o.remove_models}", disabled: running,
                                        onclick: move |_| { let v = options.read().remove_models; options.write().remove_models = !v; },
                                        div { b { "Remover os modelos" } span { "Só os modelos locais baixados pelo instalador." } }
                                        i { class: if o.remove_models { "sw on" } else { "sw" } }
                                    }
                                    button { class: "opt", role: "switch", aria_checked: "{o.remove_data}", disabled: running,
                                        onclick: move |_| { let v = options.read().remove_data; options.write().remove_data = !v; },
                                        div { b { "Remover os dados" } span { "Banco, configurações e memória do Orion." } }
                                        i { class: if o.remove_data { "sw on" } else { "sw" } }
                                    }
                                }
                                p { class: "hint", "Dados removidos não voltam. Se for reinstalar, deixe desmarcado." }
                                if running {
                                    div { class: "track wait", i { style: "width:100%" } }
                                    p { class: "hint", "Removendo o Orion…" }
                                }
                            },
                            Phase::Done { summary, kept } => rsx! {
                                p { class: "eyebrow", "Desinstalar" }
                                h1 { class: "done-h", "Orion removido" }
                                p { class: "lead", "{summary}" }
                                if let Some(k) = kept {
                                    p { class: "hint", "{k}" }
                                }
                                p { class: "hint", "O seu vault continua onde estava." }
                            },
                            Phase::Failed(err) => rsx! {
                                p { class: "eyebrow", "Desinstalar" }
                                h1 { class: "fail-h", "Não consegui desinstalar" }
                                div { class: "errbox", "{err}" }
                            },
                        }
                    }
                    div { class: "foot",
                        span { class: "cap2" }
                        match current {
                            Phase::Ask => rsx! {
                                button { class: "btn quiet", onclick: move |_| close_cancel(), "Cancelar" }
                                button { class: "btn primary del", onclick: remove, "Desinstalar" }
                            },
                            Phase::Running => rsx! {
                                button { class: "btn primary del", disabled: true, "Desinstalando…" }
                            },
                            _ => rsx! {
                                button { class: "btn primary", onclick: move |_| close_end(), "Fechar" }
                            },
                        }
                    }
                }
            }
        }
    }
}
