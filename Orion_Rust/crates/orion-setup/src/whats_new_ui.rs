//! Tela "O que mudou" em Dioxus (WebView2): o céu do instalador com as sete estrelas acesas e as notas da
//! versão que acabou de ser instalada (ORION - INSTALADOR, mesma arte reaproveitada na atualização).

use dioxus::desktop::use_window;
use dioxus::prelude::*;
use orion_ui::{center, round_corners, SkyPane, TitleBar};
use orion_updater::WhatsNew;
use std::path::PathBuf;

/// CSS só desta janela: notas roláveis com as quebras de linha do release.
const CSS: &str = r#"
.ver { margin-top: 8px; font: 500 12px/1 var(--mono); color: var(--acc); letter-spacing: .02em; }
.notes { margin-top: 18px; white-space: pre-wrap; font-size: 13.5px; line-height: 1.65; color: var(--ink2); user-select: text; }
"#;

/// Textos da janela (pt-BR e en), como no resto do instalador.
struct Texts {
    title: &'static str,
    heading: &'static str,
    eyebrow: &'static str,
    version: &'static str,
    fallback: &'static str,
    cont: &'static str,
    by: &'static str,
    counter: &'static str,
}

fn texts(english: bool) -> Texts {
    if english {
        Texts {
            title: "What's new in Orion",
            heading: "What's new",
            eyebrow: "Update",
            version: "Version",
            fallback: "Fixes and improvements.",
            cont: "Continue",
            by: "by",
            counter: "Updated",
        }
    } else {
        Texts {
            title: "O que mudou no Orion",
            heading: "O que mudou",
            eyebrow: "Atualização",
            version: "Versão",
            fallback: "Correções e melhorias.",
            cont: "Continuar",
            by: "por",
            counter: "Atualizado",
        }
    }
}

#[derive(Clone)]
struct Launch {
    app_dir: PathBuf,
    news: WhatsNew,
    english: bool,
}

/// Abre a janela se houver novidade ainda não vista em `app_dir`; o processo termina quando ela fecha.
pub fn run(app_dir: PathBuf, english: bool) {
    let Some(news) = orion_updater::pending_whats_new(&app_dir) else { return };
    let cfg = orion_ui::window_config(texts(english).title, std::env::temp_dir().join("orion-setup-webview"), CSS);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(Launch { app_dir, news, english }).launch(App);
}

#[component]
fn App() -> Element {
    let launch = consume_context::<Launch>();
    let window = use_window();
    let t = texts(launch.english);

    {
        let window = window.clone();
        let dir = launch.app_dir.clone();
        use_hook(move || {
            center(&window);
            round_corners(&window);
            // Abrir a janela já conta como visto: fechar pelo X, Alt+F4 ou Continuar não traz o aviso de volta.
            orion_updater::dismiss_whats_new(&dir);
        });
    }
    // As sete estrelas acesas, com as linhas da constelação.
    use_effect(|| {
        document::eval("window.orionSky&&window.orionSky.setLit(6);");
    });

    let notes = if launch.news.notes.trim().is_empty() { t.fallback.to_string() } else { launch.news.notes.trim().to_string() };
    let subtitle = if launch.news.previous_version.is_empty() {
        format!("{} {}", t.version, launch.news.version)
    } else {
        format!("{} → {}", launch.news.previous_version, launch.news.version)
    };
    let (w_bar, w_key, w_btn) = (window.clone(), window.clone(), window);
    let onkey = move |e: KeyboardEvent| {
        if matches!(e.key(), Key::Escape | Key::Enter) {
            w_key.close();
        }
    };

    rsx! {
        div { class: "shell", tabindex: "0", autofocus: true, onkeydown: onkey,
            TitleBar { title: "Orion", version: launch.news.version.clone(), on_close: move |_| w_bar.close() }
            div { class: "body",
                SkyPane { by: t.by, counter: t.counter, star: "Rigel" }
                div { class: "pane",
                    div { class: "stage",
                        p { class: "eyebrow", "{t.eyebrow}" }
                        h1 { "{t.heading}" }
                        p { class: "ver", "{subtitle}" }
                        p { class: "notes", "{notes}" }
                    }
                    div { class: "foot",
                        span { class: "cap2" }
                        button { class: "btn primary", onclick: move |_| w_btn.close(),
                            "{t.cont}"
                            svg { class: "arr", view_box: "0 0 12 12", path { d: "M2 6h8M6.5 2.5L10 6l-3.5 3.5" } }
                        }
                    }
                }
            }
        }
    }
}
