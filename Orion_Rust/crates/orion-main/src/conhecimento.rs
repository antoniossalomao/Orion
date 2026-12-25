//! Página "Conhecimento": fatos que o Orion aprendeu, agrupados, cada um com a fonte; editar ou esquecer muda a nota no vault.
//!
//! Operações: `fatos_listar` → `[{id,g,t,src}]`; `fato_editar {id,text}` e `fato_esquecer {id}`
//! (se o núcleo recusar, a linha volta e o motivo aparece).
use crate::link::Link;
use crate::lista::{act, failed, ic, load, put_back, s, take, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

#[derive(Clone, PartialEq)]
struct Fato {
    /// Texto: o núcleo manda o id do fato como string (`map_fatos`) e o lê de volta como string.
    id: String,
    g: String,
    t: String,
    src: String,
}

pub fn sample() -> Value {
    json!([
        {"id":1,"g":"Preferências","t":"Respostas diretas, sem preâmbulo","src":"conversa · 12/09"},
        {"id":2,"g":"Preferências","t":"Português, tom técnico","src":"conversa · 12/09"},
        {"id":3,"g":"Projetos","t":"Orion: reescrita em Rust, fase 6","src":"conversa · 14/10"},
        {"id":4,"g":"Projetos","t":"Vault: segundo cérebro","src":"fato · 03/10"},
        {"id":5,"g":"Rotina","t":"Briefing da manhã às 08:45 nos dias úteis","src":"rotina · 01/10"}
    ])
}

/// Fato sem id fica de fora: editar ou esquecer sem id mexeria no fato errado.
fn fatos_de(v: &Value) -> Vec<Fato> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let id = f["id"].as_str().map(str::to_string).or_else(|| f["id"].as_i64().map(|n| n.to_string())).filter(|id| !id.is_empty())?;
                    Some(Fato { id, g: s(f, "g"), t: s(f, "t"), src: s(f, "src") })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Grupos na ordem em que aparecem.
fn grupos(fatos: &[Fato]) -> Vec<String> {
    let mut g: Vec<String> = vec![];
    for f in fatos {
        if !g.contains(&f.g) {
            g.push(f.g.clone());
        }
    }
    g
}

fn grupo_label(en: bool, g: &str) -> String {
    match (g, en) {
        ("Preferências", true) => "Preferences".into(),
        ("Projetos", true) => "Projects".into(),
        ("Rotina", true) => "Routine".into(),
        _ => g.to_string(),
    }
}

#[component]
pub fn Conhecimento(link: Signal<Link>, en: bool, on_grafo: EventHandler<()>) -> Element {
    let mut fatos = use_signal(Vec::<Fato>::new);
    // (id, texto em edição)
    let mut edit = use_signal(|| None::<(String, String)>);
    // esquecer apaga a nota: o primeiro clique só pede confirmação na própria linha
    let mut esquecendo = use_signal(|| None::<String>);
    let mut falha = use_signal(|| None::<String>);
    use_hook(|| {
        spawn(async move {
            let l = link.peek().clone();
            match load(l, "fatos_listar", sample).await {
                Ok(v) => fatos.set(fatos_de(&v)),
                Err(e) => falha.set(Some(e)),
            }
        });
    });
    let lista = fatos.read().clone();
    let acao = rsx! { button { class: "btn ghost", onclick: move |_| on_grafo.call(()), {ic("graph")} {tr(en, "Ver no grafo", "See in graph")} } };
    let mut save = move || {
        let atual = edit.peek().clone();
        if let Some((id, texto)) = atual {
            let texto = texto.trim().to_string();
            let antes = fatos.peek().iter().find(|f| f.id == id).map(|f| f.t.clone()).filter(|t| !texto.is_empty() && *t != texto);
            if let Some(antes) = antes {
                if let Some(f) = fatos.write().iter_mut().find(|f| f.id == id) {
                    f.t = texto.clone();
                }
                act(&link.peek(), "fato_editar", json!({"id": id.clone(), "text": texto}), move || {
                    if let Ok(mut l) = fatos.try_write() {
                        if let Some(f) = l.iter_mut().find(|f| f.id == id) {
                            f.t = antes;
                        }
                    }
                });
            }
            edit.set(None);
        }
    };
    rsx! {
        ListPage { title: tr(en, "Conhecimento", "Knowledge").to_string(), desc: tr(en, "Fatos que o Orion aprendeu, cada um com a fonte. Corrigir ou esquecer muda a nota no vault.", "Facts Orion has learned, each with its source. Fixing or forgetting changes the note in the vault.").to_string(), action: Some(acao),
            if let Some(e) = falha.read().as_ref() {
                {failed(en, e)}
            } else if lista.is_empty() {
                p { class: "pg-none", {tr(en, "Memória vazia", "Memory is empty")} }
            }
            for g in grupos(&lista) {
                div { class: "cn-g", key: "{g}", {grupo_label(en, &g)} }
                div { class: "pg-rows",
                    for f in lista.iter().filter(|f| f.g == g) {
                        {
                            let id = f.id.clone();
                            let editando = edit.read().as_ref().filter(|e| e.0 == id).map(|e| e.1.clone());
                            let t0 = f.t.clone();
                            let (id_in, id_edit, id_ask, id_del) = (id.clone(), id.clone(), id.clone(), id.clone());
                            let confirmando = esquecendo.read().as_deref() == Some(id.as_str());
                            rsx! {
                                div { class: "pg-li", key: "{f.id}",
                                    div { class: "pg-lx",
                                        if let Some(txt) = editando {
                                            input { class: "inp cn-ed", aria_label: tr(en, "Texto do fato", "Fact text"), value: "{txt}", autofocus: true,
                                                oninput: move |e| edit.set(Some((id_in.clone(), e.value()))),
                                                onkeydown: move |e| { if e.key() == Key::Enter { save(); } else if e.key() == Key::Escape { edit.set(None); } } }
                                        } else {
                                            div { class: "pg-lt", "{f.t}" }
                                        }
                                        div { class: "pg-ld", "{f.src}" }
                                    }
                                    div { class: "pg-lr",
                                        if edit.read().as_ref().is_some_and(|e| e.0 == id) {
                                            button { class: "btn primary sm", onclick: move |_| save(), {tr(en, "Salvar", "Save")} }
                                        } else if confirmando {
                                            button { class: "btn ghost danger sm", onclick: move |_| {
                                                esquecendo.set(None);
                                                let Some((at, item)) = take(fatos, |f| f.id == id_del) else { return };
                                                act(&link.peek(), "fato_esquecer", json!({"id": id_del.clone()}), move || put_back(fatos, at, item));
                                            }, {tr(en, "Esquecer", "Forget")} }
                                            button { class: "btn ghost sm", onclick: move |_| esquecendo.set(None), {tr(en, "Cancelar", "Cancel")} }
                                        } else {
                                            button { class: "icon-btn", title: tr(en, "Editar", "Edit"), aria_label: tr(en, "Editar", "Edit"), onclick: move |_| edit.set(Some((id_edit.clone(), t0.clone()))), {ic("edit")} }
                                            button { class: "icon-btn", title: tr(en, "Esquecer", "Forget"), aria_label: tr(en, "Esquecer", "Forget"), onclick: move |_| esquecendo.set(Some(id_ask.clone())), {ic("trash")} }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grupos_na_ordem_de_chegada() {
        let f = fatos_de(&sample());
        assert_eq!(f.len(), 5);
        assert_eq!(grupos(&f), ["Preferências", "Projetos", "Rotina"]);
    }

    #[test]
    fn lista_invalida_vira_vazia() {
        assert!(fatos_de(&Value::Null).is_empty());
    }

    #[test]
    fn id_do_nucleo_vem_como_texto() {
        let f = fatos_de(&json!([{"id":"42","t":"a"},{"id":7,"t":"b"},{"t":"sem id"}]));
        assert_eq!(f.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["42", "7"]);
    }
}
