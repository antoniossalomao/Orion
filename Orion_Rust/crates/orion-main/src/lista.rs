//! Peças comuns das páginas de lista (Segundo plano, Conhecimento, Arquivadas): cabeçalho, ícones e carga de dados.
//! Cada página pede os dados ao núcleo por [`load`]; na prévia (sem processo principal) usa o exemplo dela.
use crate::link::Link;
use dioxus::prelude::*;
use serde_json::{json, Value};

pub fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

/// Pede `op` ao núcleo. Na prévia devolve `sample()`; com o principal, a resposta dele (erro vira `Null`).
pub async fn load(link: Link, op: &str, sample: fn() -> Value) -> Value {
    if link.is_preview() {
        return sample();
    }
    link.call(op, json!({})).await.unwrap_or(Value::Null)
}

pub fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

/// Ícones de linha das páginas (24×24, traço 1.6).
pub fn ic(name: &str) -> Element {
    let inner = match name {
        "cloud" => "<path d='M7 18a4 4 0 01-.6-7.96A5.5 5.5 0 0117 8.6 4.7 4.7 0 0117.5 18z'/>",
        "edit" => "<path d='M4 20h4L19 9a2.1 2.1 0 00-3-3L5 17z M14.5 7.5l3 3'/>",
        "trash" => "<path d='M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12M10 11v5M14 11v5'/>",
        "chevR" => "<path d='M9 6l6 6-6 6'/>",
        "chevD" => "<path d='M6 9l6 6 6-6'/>",
        "check" => "<path d='M5 12.5l4.5 4.5L19 7.5'/>",
        "x" => "<path d='M6 6l12 12M18 6L6 18'/>",
        "graph" => "<circle cx='5' cy='6' r='1.6'/><circle cx='19' cy='6' r='1.6'/><circle cx='5' cy='18' r='1.6'/><circle cx='19' cy='18' r='1.6'/><path d='M6.5 7.5l4 3M17.5 7.5l-4 3M6.5 16.5l4-3M17.5 16.5l-4-3'/><circle cx='12' cy='12' r='1.2'/>",
        "bolt" => "<path d='M13 3L5 13h6l-1 8 8-10h-6z'/>",
        "archive" => "<rect x='3' y='5' width='18' height='4' rx='1.5'/><path d='M5 9v9a2 2 0 002 2h10a2 2 0 002-2V9M10 13h4'/>",
        "chat" => "<path d='M5 5h14a2 2 0 012 2v8a2 2 0 01-2 2h-7l-4 3v-3H5a2 2 0 01-2-2V7a2 2 0 012-2z'/>",
        "note" => "<path d='M7 3h7l5 5v11a2 2 0 01-2 2H7a2 2 0 01-2-2V5a2 2 0 012-2zM14 3v5h5'/>",
        "globe" => "<circle cx='12' cy='12' r='9'/><path d='M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18'/>",
        "frame" => "<path d='M4 9V5h4M16 5h4v4M20 15v4h-4M8 19H4v-4'/>",
        "plus" => "<path d='M12 5v14M5 12h14'/>",
        "minus" => "<path d='M5 12h14'/>",
        "fit" => "<path d='M4 9V5h4M16 5h4v4M20 15v4h-4M8 19H4v-4'/>",
        "copy" => "<rect x='8' y='8' width='11' height='11' rx='2'/><path d='M5 15V6a2 2 0 012-2h9'/>",
        "redo" => "<path d='M19 12a7 7 0 11-2.05-4.95M19 4v4h-4'/>",
        "pin" => "<path d='M9 4h6l-1 6 3 3H7l3-3zM12 13v7'/>",
        "up" => "<path d='M12 19V5M6 11l6-6 6 6'/>",
        "keys" => "<rect x='3' y='7' width='18' height='10' rx='2'/><path d='M7 11h.01M11 11h.01M15 11h.01M8 14.5h8'/>",
        "out" => "<path d='M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 01-1 1H5a1 1 0 01-1-1V7a1 1 0 011-1h5'/>",
        "send2" => "<path d='M4 12h14M13 6l6 6-6 6'/>",
        _ => "",
    };
    let svg = format!("<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'>{inner}</svg>");
    rsx! { span { class: "gi", dangerous_inner_html: svg } }
}

/// Copia `text` para a área de transferência pela WebView; sem a API assíncrona, cai no `execCommand`.
pub fn copy_text(text: &str) {
    let lit = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
    let _ = document::eval(&format!(
        "(function(t){{function f(){{var a=document.createElement('textarea');a.value=t;a.style.position='fixed';a.style.opacity='0';document.body.appendChild(a);a.select();try{{document.execCommand('copy')}}catch(e){{}}a.remove();}}try{{navigator.clipboard.writeText(t).catch(f)}}catch(e){{f()}}}})({lit});"
    ));
}

/// Roda de espera de 10 px (tarefa em andamento).
pub fn spin() -> Element {
    rsx! { span { class: "pg-spin" } }
}

/// Cabeçalho e coluna central de 800 px das páginas de lista.
#[component]
pub fn ListPage(title: String, desc: String, action: Option<Element>, children: Element) -> Element {
    rsx! {
        div { class: "pg",
            div { class: "pg-in",
                div { class: "pg-head",
                    div { class: "pg-tt", h1 { "{title}" } p { "{desc}" } }
                    if let Some(a) = action { {a} }
                }
                {children}
            }
        }
    }
}
