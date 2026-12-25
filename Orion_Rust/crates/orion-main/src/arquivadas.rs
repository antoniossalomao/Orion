//! Página "Conversas arquivadas": só arquivam quando a pessoa pede; desarquivar devolve à lista, apagar é de vez.
//!
//! Operações: `arquivadas_listar` → `[{id,t,proj,quando}]`; `desarquivar {id}` e `apagar_arquivada {id}`
//! (se o núcleo recusar, a linha volta e o motivo aparece).
use crate::link::Link;
use crate::lista::{act, failed, ic, load, put_back, s, take, toast, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

#[derive(Clone, PartialEq)]
struct Arq {
    id: String,
    t: String,
    proj: String,
    quando: String,
}

pub fn sample() -> Value {
    json!([
        {"id":"a1","t":"Configurar Tailscale no notebook","proj":"Orion","quando":"agosto"},
        {"id":"a2","t":"Exportar tabelas antes de vender o PC","proj":"Nortis","quando":"julho"}
    ])
}

fn arqs_de(v: &Value) -> Vec<Arq> {
    v.as_array().map(|a| a.iter().enumerate().map(|(i, c)| Arq { id: if s(c, "id").is_empty() { i.to_string() } else { s(c, "id") }, t: s(c, "t"), proj: s(c, "proj"), quando: s(c, "quando") }).collect()).unwrap_or_default()
}

#[component]
pub fn Arquivadas(link: Signal<Link>, en: bool, on_desarquivar: EventHandler<()>) -> Element {
    let mut lista = use_signal(Vec::<Arq>::new);
    // apagar é de vez: o primeiro clique só pede confirmação na própria linha
    let mut apagando = use_signal(|| None::<String>);
    let mut falha = use_signal(|| None::<String>);
    use_hook(|| {
        spawn(async move {
            let l = link.peek().clone();
            match load(l, "arquivadas_listar", sample).await {
                Ok(v) => lista.set(arqs_de(&v)),
                Err(e) => falha.set(Some(e)),
            }
        });
    });
    let itens = lista.read().clone();
    rsx! {
        ListPage { title: tr(en, "Conversas arquivadas", "Archived chats").to_string(), desc: tr(en, "Só arquivam quando você pede. Desarquive para continuar ou apague de vez.", "They only archive when you ask. Unarchive to continue or delete for good.").to_string(), action: None,
            if let Some(e) = falha.read().as_ref() {
                {failed(en, e)}
            } else if itens.is_empty() {
                p { class: "pg-none", {tr(en, "Nenhuma conversa arquivada", "No archived chats")} }
            } else {
                div { class: "pg-rows",
                    for a in itens.iter() {
                        {
                            let (i1, i2, i3) = (a.id.clone(), a.id.clone(), a.id.clone());
                            let apagar_aria = tr(en, "Apagar de vez:", "Delete for good:");
                            let confirmando = apagando.read().as_deref() == Some(a.id.as_str());
                            rsx! {
                                div { class: "pg-li", key: "{a.id}",
                                    div { class: "pg-lx", div { class: "pg-lt", "{a.t}" } div { class: "pg-ld", "{a.proj} · {a.quando}" } }
                                    div { class: "pg-lr",
                                        button { class: "btn ghost sm", onclick: move |_| {
                                            let Some((at, item)) = take(lista, |x| x.id == i1) else { return };
                                            link.peek().act("desarquivar", json!({"id": i1.clone()}), move |r| match r {
                                                Ok(_) => on_desarquivar.call(()),
                                                Err(e) => {
                                                    put_back(lista, at, item);
                                                    toast(e);
                                                }
                                            });
                                        }, {tr(en, "Desarquivar", "Unarchive")} }
                                        if confirmando {
                                            button { class: "btn ghost danger sm", onclick: move |_| {
                                                apagando.set(None);
                                                let Some((at, item)) = take(lista, |x| x.id == i2) else { return };
                                                act(&link.peek(), "apagar_arquivada", json!({"id": i2.clone()}), move || put_back(lista, at, item));
                                            }, {tr(en, "Apagar de vez", "Delete for good")} }
                                            button { class: "btn ghost sm", onclick: move |_| apagando.set(None), {tr(en, "Cancelar", "Cancel")} }
                                        } else {
                                            button { class: "icon-btn", title: tr(en, "Apagar de vez", "Delete for good"), aria_label: "{apagar_aria} {a.t}", onclick: move |_| apagando.set(Some(i3.clone())), {ic("trash")} }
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
    fn exemplo_traz_duas() {
        let a = arqs_de(&sample());
        assert_eq!(a.len(), 2);
        assert_eq!(a[1].proj, "Nortis");
    }

    #[test]
    fn sem_id_usa_a_posicao() {
        assert_eq!(arqs_de(&json!([{"t":"x"}]))[0].id, "0");
    }
}
