//! Página "Web" (F21.02 a F21.04): pesquisa profunda, navegador guiado ao vivo e monitores de páginas.
//!
//! Operações com o núcleo: `web_estado {ao_vivo}` → `{ligada,panico,pesquisas:[{id,tema,fase,etapa,lidas,orcamento,
//! fontes,nota,erro,aviso,tem_dossie}],painel:{tela:{aberto,url,titulo,acao,imagem},passos:[{tipo,texto,origem}],
//! notas:[{id,texto,url}]},monitores:[{id,nome,url,intervalo_min,trecho,ativo,ultima_verif,ultima_mudanca,resumo,erro}]}`;
//! `web_pesquisar {tema,profundidade}`, `web_pesquisa {id}` (com o dossiê), `web_pesquisa_cancelar {id}`, `web_notas`,
//! `web_notas_limpar`, `web_monitor_criar {url,nome,intervalo_min,trecho}`, `web_monitor_remover {id}`,
//! `web_monitor_verificar {id}`, `web_monitor_ligar {id,on}`.
//!
//! O texto que aparece aqui (notas, títulos, resumos) vem de páginas de terceiros: a janela só mostra, como texto
//! (REGRAS.md: conteúdo externo é dado, não instrução). A imagem do navegador ao vivo é a captura do navegador
//! do próprio Orion, que o núcleo manda como `data:image/jpeg`; outra origem não é desenhada.
use crate::link::Link;
use crate::lista::{ask, copy_text, ic, s, spin, toast, tr, ListPage};
use dioxus::prelude::*;
use serde_json::{json, Value};

const CSS: &str = r#"
.wb-form { display: flex; gap: 8px; align-items: center; margin: 4px 0 14px; flex-wrap: wrap; }
.wb-form .inp { flex: 1; min-width: 180px; }
.wb-form select { background: #15181c; color: var(--ink2); border: 1px solid rgba(255,255,255,.07); border-radius: 10px; padding: 8px 10px; font: 400 12.5px var(--font); }
.wb-tela { background: #0b0c0e; border: 1px solid rgba(255,255,255,.07); border-radius: 14px; overflow: hidden; margin-bottom: 12px; }
.wb-tela img { display: block; width: 100%; height: auto; }
.wb-barra { display: flex; align-items: center; gap: 10px; padding: 9px 12px; border-bottom: 1px solid rgba(255,255,255,.06); font-size: 12px; color: var(--mute); }
.wb-barra .wb-url { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink2); }
.wb-vazio { padding: 40px 16px; text-align: center; font-size: 12.5px; color: var(--mute); }
.wb-cols { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
.wb-col h3 { margin: 6px 4px 8px; font: 500 13px var(--font); color: var(--ink); display: flex; align-items: center; gap: 8px; }
.wb-col h3 .wb-sp { flex: 1; }
.wb-lin { padding: 7px 12px; font-size: 12px; color: var(--ink2); line-height: 1.45; word-break: break-word; }
.wb-lin + .wb-lin { border-top: 1px solid rgba(255,255,255,.05); }
.wb-lin .wb-t { color: var(--mute); margin-right: 6px; }
.wb-lin a, .wb-fonte { color: var(--mute); font-size: 11px; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.wb-dossie { margin: 10px 0 0 24px; padding: 12px; max-height: 360px; overflow: auto; white-space: pre-wrap; font: 400 12px var(--mono, monospace); color: var(--ink2); background: #0b0c0e; border: 1px solid rgba(255,255,255,.06); border-radius: 10px; user-select: text; }
.wb-off { margin: 0 0 12px; padding: 10px 12px; border-radius: 10px; font-size: 12.5px; color: var(--ink2); border: 1px solid rgba(255,255,255,.08); }
@media (max-width: 760px) { .wb-cols { grid-template-columns: 1fr; } }
"#;

const ABAS: [(&str, &str, &str); 3] = [("pesquisa", "Pesquisa profunda", "Deep research"), ("vivo", "Navegador ao vivo", "Live browser"), ("monitores", "Monitores", "Monitors")];
const INTERVALOS: [(u64, &str, &str); 5] = [(15, "15 min", "15 min"), (60, "1 hora", "1 hour"), (360, "6 horas", "6 hours"), (1440, "1 dia", "1 day"), (10080, "1 semana", "1 week")];

/// Exemplo da prévia.
pub fn sample() -> Value {
    json!({
        "ligada": true, "panico": false,
        "pesquisas": [
            {"id":"a1","tema":"Mudanças do edital do concurso X em 2027","fase":"lendo","etapa":"lendo: Cronograma oficial","lidas":5,"orcamento":12,"fontes":[{"n":1,"titulo":"Edital X","url":"https://exemplo.gov.br/edital"}],"nota":"","erro":"","aviso":"","tem_dossie":false},
            {"id":"b2","tema":"Comparar runtimes ONNX para Rust no Windows","fase":"concluida","etapa":"","lidas":12,"orcamento":12,"fontes":[],"nota":"Pesquisas/2026-12-20 2210 - Pesquisa Comparar runtimes.md","erro":"","aviso":"","tem_dossie":true}],
        "painel": {
            "tela": {"aberto": true, "url": "https://exemplo.gov.br/edital", "titulo": "Edital X", "acao": "seguir", "imagem": null},
            "passos": [{"tipo":"ler","texto":"https://exemplo.gov.br/edital","origem":"pesquisa:a1"},{"tipo":"buscar","texto":"edital concurso x 2027","origem":"pesquisa:a1"}],
            "notas": [{"id":2,"texto":"Inscrições vão até 10/01","url":"https://exemplo.gov.br/edital"}]
        },
        "monitores": [{"id":"m1","nome":"Docs do Dioxus","url":"https://dioxuslabs.com/learn","intervalo_min":1440,"trecho":"","ativo":true,"ultima_verif":0.0,"ultima_mudanca":0.0,"resumo":"","erro":""}]
    })
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// Rótulo e cor da fase de uma pesquisa.
pub fn fase(en: bool, f: &str) -> (&'static str, &'static str) {
    match (f, en) {
        ("planejando", false) => ("planejando", "acc"),
        ("buscando", false) => ("buscando", "acc"),
        ("lendo", false) => ("lendo", "acc"),
        ("sintetizando", false) => ("escrevendo", "acc"),
        ("salvando", false) => ("salvando", "acc"),
        ("concluida", false) => ("pronta", "mute"),
        ("cancelada", false) => ("cancelada", "mute"),
        ("falhou", false) => ("falhou", "bad"),
        ("planejando", true) => ("planning", "acc"),
        ("buscando", true) => ("searching", "acc"),
        ("lendo", true) => ("reading", "acc"),
        ("sintetizando", true) => ("writing", "acc"),
        ("salvando", true) => ("saving", "acc"),
        ("concluida", true) => ("done", "mute"),
        ("cancelada", true) => ("cancelled", "mute"),
        ("falhou", true) => ("failed", "bad"),
        _ => ("…", "mute"),
    }
}

/// "a cada 6 horas", com o rótulo mais próximo da lista.
pub fn intervalo(en: bool, min: u64) -> String {
    match INTERVALOS.iter().find(|(m, _, _)| *m == min) {
        Some((_, pt, eng)) => tr(en, pt, eng).to_string(),
        None if min.is_multiple_of(60) => format!("{} h", min / 60),
        None => format!("{min} min"),
    }
}

/// Só a captura do próprio navegador (data URL JPEG) é desenhada.
pub fn imagem_segura(v: &Value) -> Option<String> {
    v.as_str().filter(|u| u.starts_with("data:image/jpeg;base64,") && u.len() < 4_000_000).map(str::to_string)
}

#[component]
pub fn Web(link: Signal<Link>, en: bool) -> Element {
    let mut dados = use_signal(|| Value::Null);
    let mut aba = use_signal(|| "pesquisa".to_string());
    let mut erro = use_signal(|| None::<String>);
    let mut tema = use_signal(String::new);
    let mut prof = use_signal(|| "normal".to_string());
    let mut aberta = use_signal(|| None::<String>);
    let mut dossie = use_signal(String::new);
    let mut m_url = use_signal(String::new);
    let mut m_nome = use_signal(String::new);
    let mut m_trecho = use_signal(String::new);
    let mut m_int = use_signal(|| 360u64);
    let mut ao_vivo = use_signal(|| true);
    let recarregar = move || {
        spawn(async move {
            let l = link.peek().clone();
            let v = if l.is_preview() {
                sample()
            } else {
                let vivo = *aba.peek() == "vivo" && *ao_vivo.peek();
                match ask(&l, "web_estado", json!({"ao_vivo": vivo})).await {
                    Some(v) => v,
                    None => return,
                }
            };
            // resposta igual não redesenha a página a cada 2 s
            if *dados.peek() != v {
                dados.set(v);
            }
        });
    };
    use_hook(recarregar);
    // o andamento muda sozinho: relê a cada 2 s (a captura do navegador só vem na aba ao vivo)
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            recarregar();
        }
    });
    let agir = move |op: &'static str, arg: Value| {
        spawn(async move {
            let l = link.peek().clone();
            match l.call(op, arg).await {
                Ok(_) => erro.set(None),
                Err(e) => erro.set(Some(e)),
            }
            recarregar();
        });
    };
    // formulário: o campo só esvazia de vez quando o núcleo aceita; recusado, o texto volta
    let pesquisar = move || {
        spawn(async move {
            let t = tema.peek().clone();
            tema.set(String::new());
            let l = link.peek().clone();
            match l.call("web_pesquisar", json!({"tema": t.clone(), "profundidade": prof.peek().clone()})).await {
                Ok(_) => erro.set(None),
                Err(e) => {
                    erro.set(Some(e));
                    if tema.peek().is_empty() {
                        tema.set(t);
                    }
                }
            }
            recarregar();
        });
    };
    let vigiar = move |_| {
        spawn(async move {
            let l = link.peek().clone();
            let arg = json!({"url": m_url.peek().clone(), "nome": m_nome.peek().clone(), "trecho": m_trecho.peek().clone(), "intervalo_min": *m_int.peek()});
            match l.call("web_monitor_criar", arg).await {
                Ok(_) => {
                    erro.set(None);
                    for mut campo in [m_url, m_nome, m_trecho] {
                        campo.set(String::new());
                    }
                }
                Err(e) => erro.set(Some(e)),
            }
            recarregar();
        });
    };
    let abrir_dossie = move |id: String| {
        spawn(async move {
            if aberta.peek().as_deref() == Some(id.as_str()) {
                aberta.set(None);
                return;
            }
            let l = link.peek().clone();
            let texto = if l.is_preview() {
                "# Pesquisa\n\n## Resumo\n\nExemplo da prévia [1].".to_string()
            } else {
                match ask(&l, "web_pesquisa", json!({"id": id.clone()})).await {
                    Some(v) => s(&v, "dossie"),
                    None => return,
                }
            };
            dossie.set(texto);
            aberta.set(Some(id));
        });
    };
    let copiar_notas = move |_| {
        spawn(async move {
            let l = link.peek().clone();
            if let Some(v) = ask(&l, "web_notas", json!({})).await {
                copy_text(&s(&v, "markdown"));
                toast(tr(en, "Notas copiadas", "Notes copied"));
            }
        });
    };
    let v = dados.read().clone();
    let ligada = v["ligada"].as_bool().unwrap_or(true);
    let panico = v["panico"].as_bool().unwrap_or(false);
    let pesquisas = arr(&v["pesquisas"]);
    let tela = v["painel"]["tela"].clone();
    let passos = arr(&v["painel"]["passos"]);
    let notas = arr(&v["painel"]["notas"]);
    let monitores = arr(&v["monitores"]);
    let aba_now = aba.read().clone();
    rsx! {
        style { {CSS} }
        ListPage { title: "Web".to_string(), desc: tr(en, "Pesquisas que leem várias páginas e viram dossiê, o navegador guiado ao vivo e páginas vigiadas. O que vem das páginas é dado, nunca ordem.", "Research that reads many pages and becomes a dossier, the guided browser live and watched pages. What comes from pages is data, never an order.").to_string(), action: None,
            if !ligada {
                p { class: "wb-off", {tr(en, "As Ferramentas da web estão desligadas. Ligue em Configurações para pesquisar e vigiar páginas.", "Web tools are off. Turn them on in Settings to research and watch pages.")} }
            } else if panico {
                p { class: "wb-off", {tr(en, "Modo pânico ligado: nada sai para a internet.", "Panic mode is on: nothing goes out to the internet.")} }
            }
            if let Some(e) = erro() { p { class: "bg-err", "{e}" } }
            div { class: "mz-tabs au-tabs",
                for (val, pt, eng) in ABAS {
                    {
                        let on = aba_now == val;
                        rsx! { button { class: if on { "mz-tab on" } else { "mz-tab" }, key: "{val}", onclick: move |_| { aba.set(val.to_string()); recarregar(); }, {tr(en, pt, eng)} } }
                    }
                }
            }
            if aba_now == "pesquisa" {
                div { class: "wb-form",
                    input { class: "inp", value: "{tema}", spellcheck: "false", maxlength: "300",
                        placeholder: tr(en, "O que pesquisar (ex.: mudanças do edital do concurso X)", "What to research (e.g. changes in exam notice X)"),
                        oninput: move |e| tema.set(e.value()),
                        onkeydown: move |e| if e.key() == Key::Enter && !tema.peek().trim().is_empty() {
                            pesquisar();
                        } }
                    select { value: "{prof}", onchange: move |e| prof.set(e.value()),
                        option { value: "rapida", {tr(en, "Rápida (6 páginas)", "Quick (6 pages)")} }
                        option { value: "normal", {tr(en, "Normal (12 páginas)", "Normal (12 pages)")} }
                        option { value: "profunda", {tr(en, "Profunda (20 páginas)", "Deep (20 pages)")} }
                    }
                    button { class: "btn primary sm", disabled: tema.read().trim().is_empty() || !ligada || panico, onclick: move |_| pesquisar(), {tr(en, "Pesquisar", "Research")} }
                }
                if pesquisas.is_empty() {
                    div { class: "bg-empty",
                        b { {tr(en, "Nenhuma pesquisa ainda", "No research yet")} }
                        p { {tr(en, "O Orion planeja as buscas, lê as páginas, segue os links que importam e escreve um dossiê com as fontes em Pesquisas/ no vault. Também dá para pedir na conversa.", "Orion plans the searches, reads the pages, follows the links that matter and writes a dossier with sources in Pesquisas/ in the vault. You can also ask in the chat.")} }
                    }
                } else {
                    div { class: "bg-cards",
                        for p in pesquisas.iter() {
                            {
                                let id = s(p, "id");
                                let f = s(p, "fase");
                                let (rot, cor) = fase(en, &f);
                                let rodando = !matches!(f.as_str(), "concluida" | "falhou" | "cancelada");
                                let lidas = p["lidas"].as_u64().unwrap_or(0);
                                let orc = p["orcamento"].as_u64().unwrap_or(1).max(1);
                                let pct = (lidas * 100 / orc).min(100);
                                let n_fontes = arr(&p["fontes"]).len();
                                let tem = p["tem_dossie"].as_bool().unwrap_or(false);
                                let open = aberta.read().as_deref() == Some(id.as_str());
                                let (i1, i2) = (id.clone(), id.clone());
                                let meta = if rodando { s(p, "etapa") } else if !s(p, "nota").is_empty() { s(p, "nota") } else { s(p, "aviso") };
                                rsx! {
                                    div { class: "bg-card", key: "{id}",
                                        div { class: "bg-top",
                                            span { class: "bg-lead", if rodando { {spin()} } else { i { class: "bg-dot {cor}" } } }
                                            div { class: "bg-tx",
                                                div { class: "bg-t", {s(p, "tema")} }
                                                div { class: "bg-meta",
                                                    b { class: "{cor}", "{rot}" }
                                                    span { class: "mono", "{lidas}/{orc}" }
                                                    if n_fontes > 0 { span { {if n_fontes == 1 { tr(en, "1 fonte", "1 source").to_string() } else { format!("{n_fontes} {}", tr(en, "fontes", "sources")) }} } }
                                                    if !meta.is_empty() { span { class: "bg-sum", "{meta}" } }
                                                }
                                            }
                                            div { class: "bg-act",
                                                if rodando {
                                                    button { class: "btn ghost sm", onclick: move |_| agir("web_pesquisa_cancelar", json!({"id": i1.clone()})), {tr(en, "Cancelar", "Cancel")} }
                                                }
                                                if tem {
                                                    button { class: "icon-btn", title: if open { tr(en, "Fechar", "Close") } else { tr(en, "Ver dossiê", "View dossier") },
                                                        onclick: move |_| abrir_dossie(i2.clone()), if open { {ic("chevD")} } else { {ic("chevR")} } }
                                                }
                                            }
                                        }
                                        if rodando { div { class: "bg-bar", i { style: "width:{pct}%" } } }
                                        if f == "falhou" && !s(p, "erro").is_empty() { p { class: "bg-out", {s(p, "erro")} } }
                                        if open {
                                            div { class: "wb-dossie", "{dossie}" }
                                            div { class: "au-repo",
                                                button { class: "btn ghost sm", onclick: move |_| copy_text(&dossie.peek()), {ic("copy")} {tr(en, "Copiar dossiê", "Copy dossier")} }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "vivo" {
                div { class: "wb-tela",
                    div { class: "wb-barra",
                        if tela["aberto"].as_bool().unwrap_or(false) { i { class: "bg-dot acc" } } else { i { class: "bg-dot dim" } }
                        span { class: "wb-url", {if s(&tela, "url").is_empty() { tr(en, "navegador fechado", "browser closed").to_string() } else { s(&tela, "url") }} }
                        button { class: "btn ghost sm", onclick: move |_| { let on = *ao_vivo.peek(); ao_vivo.set(!on); },
                            {if *ao_vivo.read() { tr(en, "Pausar imagem", "Pause image") } else { tr(en, "Imagem ao vivo", "Live image") }} }
                    }
                    if let Some(src) = imagem_segura(&tela["imagem"]) {
                        img { src: "{src}", alt: tr(en, "Página aberta pelo navegador guiado", "Page opened by the guided browser") }
                    } else {
                        div { class: "wb-vazio",
                            {if tela["aberto"].as_bool().unwrap_or(false) { tr(en, "Esperando a próxima imagem do navegador…", "Waiting for the browser's next image…") } else { tr(en, "O navegador guiado aparece aqui quando o Orion abre uma página (peça na conversa, ex.: \"abre o site e procura…\").", "The guided browser shows up here when Orion opens a page (ask in the chat, e.g. \"open the site and look for…\").") }}
                        }
                    }
                }
                div { class: "wb-cols",
                    div { class: "wb-col",
                        h3 { {tr(en, "Passos", "Steps")} }
                        div { class: "bg-list",
                            if passos.is_empty() { div { class: "wb-lin", {tr(en, "Nada ainda.", "Nothing yet.")} } }
                            for (k, p) in passos.iter().enumerate() {
                                div { class: "wb-lin", key: "{k}", span { class: "wb-t", {s(p, "tipo")} } {s(p, "texto")} }
                            }
                        }
                    }
                    div { class: "wb-col",
                        h3 { {tr(en, "Notas", "Notes")} span { class: "wb-sp" }
                            if !notas.is_empty() {
                                button { class: "btn ghost sm", onclick: copiar_notas, {ic("copy")} {tr(en, "Copiar", "Copy")} }
                                button { class: "btn ghost sm", onclick: move |_| agir("web_notas_limpar", json!({})), {tr(en, "Limpar", "Clear")} }
                            }
                        }
                        div { class: "bg-list",
                            if notas.is_empty() { div { class: "wb-lin", {tr(en, "O Orion anota aqui o que acha enquanto navega e pesquisa.", "Orion notes here what it finds while browsing and researching.")} } }
                            for n in notas.iter() {
                                div { class: "wb-lin", key: "{n[\"id\"]}", {s(n, "texto")}
                                    if !s(n, "url").is_empty() { span { class: "wb-fonte", {s(n, "url")} } }
                                }
                            }
                        }
                    }
                }
            }
            if aba_now == "monitores" {
                div { class: "wb-form",
                    input { class: "inp", value: "{m_url}", spellcheck: "false", placeholder: tr(en, "Endereço da página (https://…)", "Page address (https://…)"), oninput: move |e| m_url.set(e.value()) }
                    select { value: "{m_int}", onchange: move |e| m_int.set(e.value().parse().unwrap_or(360)),
                        for (m, pt, eng) in INTERVALOS { option { value: "{m}", key: "{m}", {format!("{} {}", tr(en, "a cada", "every"), tr(en, pt, eng))} } }
                    }
                }
                div { class: "wb-form",
                    input { class: "inp", value: "{m_nome}", maxlength: "80", placeholder: tr(en, "Nome (opcional)", "Name (optional)"), oninput: move |e| m_nome.set(e.value()) }
                    input { class: "inp", value: "{m_trecho}", maxlength: "80", placeholder: tr(en, "Só o trecho com esta palavra (opcional)", "Only the part with this word (optional)"), oninput: move |e| m_trecho.set(e.value()) }
                    button { class: "btn primary sm", disabled: m_url.read().trim().is_empty() || !ligada || panico, onclick: vigiar, {tr(en, "Vigiar", "Watch")} }
                }
                if monitores.is_empty() {
                    div { class: "bg-empty",
                        b { {tr(en, "Nenhuma página vigiada", "No watched pages")} }
                        p { {tr(en, "Preço, edital, documentação: o Orion lê a página no ritmo que você escolher e avisa quando o texto muda. A primeira leitura só guarda a referência.", "Price, notice, docs: Orion reads the page at the pace you choose and tells you when the text changes. The first read only stores the reference.")} }
                    }
                } else {
                    div { class: "bg-list",
                        for m in monitores.iter() {
                            {
                                let id = s(m, "id");
                                let ativo = m["ativo"].as_bool().unwrap_or(true);
                                let erro_m = s(m, "erro");
                                let resumo = s(m, "resumo");
                                let mut meta = format!("{} · {}", intervalo(en, m["intervalo_min"].as_u64().unwrap_or(360)), s(m, "url"));
                                if !s(m, "trecho").is_empty() {
                                    meta.push_str(&format!(" · «{}»", s(m, "trecho")));
                                }
                                let (i1, i2, i3) = (id.clone(), id.clone(), id.clone());
                                rsx! {
                                    div { class: "bg-row", key: "{id}",
                                        span { class: "bg-lead", i { class: if !erro_m.is_empty() { "bg-dot bad" } else if ativo { "bg-dot acc" } else { "bg-dot dim" } } }
                                        div { class: "bg-tx",
                                            div { class: "bg-t", {s(m, "nome")} }
                                            div { class: "bg-meta", "{meta}" }
                                            if !erro_m.is_empty() { div { class: "bg-meta bad", "{erro_m}" } } else if !resumo.is_empty() { div { class: "bg-meta", "{resumo}" } }
                                        }
                                        div { class: "bg-act",
                                            button { class: "btn ghost sm", disabled: !ligada || panico, onclick: move |_| agir("web_monitor_verificar", json!({"id": i1.clone()})), {tr(en, "Verificar", "Check")} }
                                            button { class: "btn ghost sm", onclick: move |_| agir("web_monitor_ligar", json!({"id": i2.clone(), "on": !ativo})), {if ativo { tr(en, "Pausar", "Pause") } else { tr(en, "Retomar", "Resume") }} }
                                            button { class: "icon-btn", title: tr(en, "Remover", "Remove"), onclick: move |_| agir("web_monitor_remover", json!({"id": i3.clone()})), {ic("trash")} }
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
    fn so_desenha_a_captura_do_proprio_navegador() {
        assert!(imagem_segura(&json!("data:image/jpeg;base64,QUJD")).is_some());
        assert!(imagem_segura(&json!("https://rastreio.example/p.png")).is_none());
        assert!(imagem_segura(&json!("data:image/svg+xml;base64,PHN2Zz4=")).is_none());
        assert!(imagem_segura(&Value::Null).is_none());
    }

    #[test]
    fn rotulos_de_fase_e_intervalo() {
        assert_eq!(fase(false, "lendo"), ("lendo", "acc"));
        assert_eq!(fase(true, "falhou"), ("failed", "bad"));
        assert_eq!(intervalo(false, 360), "6 horas");
        assert_eq!(intervalo(true, 120), "2 h");
        assert_eq!(intervalo(false, 45), "45 min");
    }

    #[test]
    fn exemplo_tem_as_tres_partes() {
        let v = sample();
        assert_eq!(arr(&v["pesquisas"]).len(), 2);
        assert_eq!(arr(&v["painel"]["notas"]).len(), 1);
        assert_eq!(arr(&v["monitores"]).len(), 1);
    }
}
