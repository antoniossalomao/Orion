//! Aba GitHub do painel do chat (F11.05): pull requests abertos do repositório do projeto, status de CI
//! e comentários por linha do diff, com resposta e comentário novo.
//!
//! Tudo o que vem do GitHub é texto de outra pessoa: a aba só mostra, como texto puro, e nada daqui vai
//! para o modelo (REGRAS.md: conteúdo externo é dado). Publicar é sempre o seu clique, com o texto que
//! você escreveu; só links do próprio github.com abrem no navegador.
use crate::link::Link;
use dioxus::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const CSS: &str = include_str!("../assets/github.css");

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn tr(en: bool, pt: &'static str, en_: &'static str) -> &'static str {
    if en {
        en_
    } else {
        pt
    }
}

/// `2026-12-16T10:00:00Z` → `16/12/2026`.
pub fn data_curta(iso: &str) -> String {
    let d = iso.get(..10).unwrap_or("");
    let p: Vec<&str> = d.split('-').collect();
    if p.len() == 3 {
        format!("{}/{}/{}", p[2], p[1], p[0])
    } else {
        String::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrItem {
    pub n: u64,
    pub titulo: String,
    pub autor: String,
    pub head: String,
    pub sha: String,
    pub base: String,
    /// PR de fork: o branch de mesmo nome não é o do projeto.
    pub fork: bool,
    pub rascunho: bool,
    pub quando: String,
    pub url: String,
    /// `ok`, `falha`, `pendente`, `nenhum` ou vazio (não lido).
    pub ci: String,
}

impl PrItem {
    fn from_json(v: &Value) -> Self {
        Self {
            n: v["numero"].as_u64().unwrap_or(0),
            titulo: s(v, "titulo"),
            autor: s(v, "autor"),
            head: s(v, "head"),
            sha: s(v, "sha"),
            base: s(v, "base"),
            fork: v["fork"].as_bool().unwrap_or(false),
            rascunho: v["rascunho"].as_bool().unwrap_or(false),
            quando: data_curta(&s(v, "atualizado")),
            url: s(v, "url"),
            ci: s(v, "ci"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lista {
    pub repo: String,
    pub url: String,
    pub branch: String,
    pub autenticado: bool,
    pub prs: Vec<PrItem>,
}

impl Lista {
    pub fn from_json(v: &Value) -> Self {
        Self {
            repo: s(v, "repo"),
            url: s(v, "url"),
            branch: s(v, "branch"),
            autenticado: v["autenticado"].as_bool().unwrap_or(false),
            prs: v["prs"].as_array().map(|a| a.iter().map(PrItem::from_json).collect()).unwrap_or_default(),
        }
    }

    /// PR aberto a partir do branch atual do projeto.
    pub fn do_branch(&self) -> Option<&PrItem> {
        (!self.branch.is_empty()).then(|| self.prs.iter().find(|p| p.head == self.branch && !p.fork)).flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinhaD {
    pub tipo: char,
    pub texto: String,
    pub antiga: Option<u64>,
    pub nova: Option<u64>,
}

impl LinhaD {
    /// Onde um comentário nesta linha entra: linha nova (`RIGHT`) ou, se só existe na antiga, `LEFT`.
    pub fn ancora(&self) -> Option<(u64, &'static str)> {
        match self.tipo {
            '-' => self.antiga.map(|l| (l, "LEFT")),
            '+' | ' ' => self.nova.map(|l| (l, "RIGHT")),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoD {
    pub caminho: String,
    pub adicoes: u64,
    pub remocoes: u64,
    pub linhas: Vec<LinhaD>,
    pub truncado: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    pub id: u64,
    pub autor: String,
    pub corpo: String,
    pub quando: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversaD {
    pub id: u64,
    pub caminho: String,
    pub linha: Option<u64>,
    pub linha_original: Option<u64>,
    pub lado: String,
    pub msgs: Vec<Msg>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub nome: String,
    pub estado: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Det {
    pub pr: PrItem,
    pub corpo: String,
    pub autenticado: bool,
    pub ci: String,
    pub checks: Vec<Check>,
    pub arquivos: Vec<ArquivoD>,
    pub conversas: Vec<ConversaD>,
}

impl Det {
    pub fn from_json(v: &Value) -> Self {
        let msgs = |c: &Value| -> Vec<Msg> {
            c["comentarios"].as_array().map(|a| a.iter().map(|m| Msg { id: m["id"].as_u64().unwrap_or(0), autor: s(m, "autor"), corpo: s(m, "corpo"), quando: data_curta(&s(m, "quando")) }).collect()).unwrap_or_default()
        };
        Self {
            pr: PrItem::from_json(&v["pr"]),
            corpo: s(v, "corpo"),
            autenticado: v["autenticado"].as_bool().unwrap_or(false),
            ci: s(&v["ci"], "estado"),
            checks: v["ci"]["itens"].as_array().map(|a| a.iter().map(|c| Check { nome: s(c, "nome"), estado: s(c, "estado"), url: s(c, "url") }).collect()).unwrap_or_default(),
            arquivos: v["arquivos"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|f| ArquivoD {
                            caminho: s(f, "caminho"),
                            adicoes: f["adicoes"].as_u64().unwrap_or(0),
                            remocoes: f["remocoes"].as_u64().unwrap_or(0),
                            truncado: f["truncado"].as_bool().unwrap_or(false),
                            linhas: f["linhas"]
                                .as_array()
                                .map(|l| l.iter().map(|x| LinhaD { tipo: s(x, "tipo").chars().next().unwrap_or(' '), texto: s(x, "texto"), antiga: x["antiga"].as_u64(), nova: x["nova"].as_u64() }).collect())
                                .unwrap_or_default(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            conversas: v["conversas"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|c| ConversaD { id: c["id"].as_u64().unwrap_or(0), caminho: s(c, "caminho"), linha: c["linha"].as_u64(), linha_original: c["linha_original"].as_u64(), lado: s(c, "lado"), msgs: msgs(c) })
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    /// Conversas presas a esta linha do arquivo.
    pub fn conversas_em(&self, caminho: &str, linha: u64, lado: &str) -> Vec<&ConversaD> {
        self.conversas.iter().filter(|c| c.caminho == caminho && c.linha == Some(linha) && c.lado == lado).collect()
    }

    /// Conversas que não caem em nenhuma linha mostrada (código mudou depois, ou arquivo cortado).
    pub fn conversas_soltas(&self) -> Vec<&ConversaD> {
        self.conversas
            .iter()
            .filter(|c| {
                let Some(l) = c.linha else { return true };
                !self.arquivos.iter().any(|f| f.caminho == c.caminho && f.linhas.iter().any(|x| x.ancora() == Some((l, if c.lado == "LEFT" { "LEFT" } else { "RIGHT" }))))
            })
            .collect()
    }
}

/// Rótulo e classe do status de CI.
pub fn ci_rotulo(estado: &str, en: bool) -> (&'static str, &'static str) {
    match estado {
        "ok" => ("CI ok", "ok"),
        "falha" => (tr(en, "CI falhou", "CI failed"), "bad"),
        "pendente" => (tr(en, "CI rodando", "CI running"), "run"),
        "nenhum" => (tr(en, "sem CI", "no CI"), "none"),
        _ => ("", ""),
    }
}

/// Linha escolhida para o comentário novo.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Alvo {
    caminho: String,
    linha: u64,
    lado: &'static str,
}

#[component]
fn Pill(estado: String, en: bool) -> Element {
    let (t, c) = ci_rotulo(&estado, en);
    if t.is_empty() {
        return rsx! {};
    }
    rsx! { span { class: "ghp {c}", i {} "{t}" } }
}

#[component]
fn Fala(m: Msg) -> Element {
    rsx! {
        div { class: "ghm",
            div { class: "ghmh", b { "{m.autor}" } span { "{m.quando}" } }
            div { class: "ghmb", "{m.corpo}" }
        }
    }
}

/// Aba GitHub: lista de PRs e, ao abrir um, CI, diff e conversas.
#[component]
pub fn GithubTab(link: Link, en: bool, active: Signal<Option<String>>) -> Element {
    let mut recarga = use_signal(|| 0u32);
    let mut aberto = use_signal(|| None::<u64>);
    let mut alvo = use_signal(|| None::<Alvo>);
    let mut texto = use_signal(String::new);
    let mut respostas = use_signal(HashMap::<u64, String>::new);
    let mut busy = use_signal(|| false);
    let mut aviso = use_signal(String::new);

    let l_lista = link.clone();
    let lista = use_resource(move || {
        let l = l_lista.clone();
        let conv = active.read().clone().unwrap_or_default();
        let _ = recarga.read();
        async move { l.call("github_prs", json!({"conv":conv})).await.map(|v| Lista::from_json(&v)) }
    });
    let l_det = link.clone();
    let det = use_resource(move || {
        let l = l_det.clone();
        let conv = active.read().clone().unwrap_or_default();
        let n = *aberto.read();
        let _ = recarga.read();
        async move {
            match n {
                Some(n) => Some(l.call("github_pr", json!({"conv":conv,"n":n})).await.map(|v| Det::from_json(&v))),
                None => None,
            }
        }
    });
    // conversa trocada: volta para a lista
    use_effect(move || {
        let _ = active.read();
        aberto.set(None);
        alvo.set(None);
    });
    // outro PR (ou a lista): o erro de um comentário anterior não fica na tela
    use_effect(move || {
        let _ = aberto.read();
        aviso.set(String::new());
    });

    let l_abrir = link.clone();
    let abrir = use_callback(move |url: String| {
        if !url.is_empty() {
            crate::lista::tell(&l_abrir, "github_abrir", json!({"url":url}));
        }
    });

    let l_pub = link.clone();
    let publicar = use_callback(move |(n, sha, resposta): (u64, String, Option<u64>)| {
            if *busy.peek() {
                return;
            }
            let conv = active.peek().clone().unwrap_or_default();
            let corpo = match resposta {
                Some(id) => respostas.peek().get(&id).cloned().unwrap_or_default(),
                None => texto.peek().clone(),
            };
            if corpo.trim().is_empty() {
                return;
            }
            let mut arg = json!({"conv":conv,"n":n,"corpo":corpo});
            match resposta {
                Some(id) => arg["responder_a"] = json!(id),
                None => {
                    let Some(a) = alvo.peek().clone() else { return };
                    arg["sha"] = json!(sha);
                    arg["caminho"] = json!(a.caminho);
                    arg["linha"] = json!(a.linha);
                    arg["lado"] = json!(a.lado);
                }
            }
            busy.set(true);
            aviso.set(String::new());
            let l = l_pub.clone();
            spawn(async move {
                match l.call("github_comentar", arg).await {
                    Ok(_) => {
                        match resposta {
                            Some(id) => {
                                respostas.write().remove(&id);
                            }
                            None => {
                                texto.set(String::new());
                                alvo.set(None);
                            }
                        }
                        recarga.with_mut(|r| *r += 1);
                    }
                    Err(e) => aviso.set(e),
                }
                busy.set(false);
            });
    });

    let b = *busy.read();
    let av = aviso.read().clone();

    // ---------- PR aberto ----------
    if aberto.read().is_some() {
        let estado = det.read().clone();
                return rsx! {
            div { class: "gh-top",
                button { class: "xbtn", onclick: move |_| { aberto.set(None); alvo.set(None); }, "‹ " {tr(en, "Pull requests", "Pull requests")} }
                span { class: "sp" }
                button { class: "xbtn", disabled: b, onclick: move |_| recarga.with_mut(|r| *r += 1), {tr(en, "Atualizar", "Refresh")} }
            }
            match estado {
                None | Some(None) => rsx! { p { class: "xs pad", {tr(en, "Lendo o PR no GitHub…", "Reading the PR on GitHub…")} } },
                Some(Some(Err(e))) => rsx! { p { class: "gh-err", "{e}" } },
                Some(Some(Ok(d))) => {
                    let soltas: Vec<ConversaD> = d.conversas_soltas().into_iter().cloned().collect();
                    let url_pr = d.pr.url.clone();
                    let (n, sha) = (d.pr.n, d.pr.sha.clone());
                    rsx! {
                        div { class: "xc",
                            div { class: "xch", b { "#{d.pr.n} {d.pr.titulo}" } }
                            div { class: "gh", Pill { estado: d.ci.clone(), en } span { class: "mono xs", "{d.pr.head} → {d.pr.base}" } }
                            if !d.corpo.trim().is_empty() { div { class: "ghbody", "{d.corpo}" } }
                            if !url_pr.is_empty() {
                                button { class: "xbtn", onclick: move |_| abrir.call(url_pr.clone()), {tr(en, "Abrir no GitHub", "Open on GitHub")} }
                            }
                        }
                        if !d.checks.is_empty() {
                            div { class: "xc",
                                div { class: "xch", b { "CI" } span { "{d.checks.len()}" } }
                                for (i, c) in d.checks.iter().enumerate() {
                                    {
                                        let u = c.url.clone();
                                        rsx! {
                                            div { key: "{i}", class: if c.url.is_empty() { "ghc" } else { "ghc link" }, role: if c.url.is_empty() { None } else { Some("link") }, tabindex: if c.url.is_empty() { None } else { Some("0") },
                                                onkeydown: { let u = u.clone(); move |e: KeyboardEvent| if e.key() == Key::Enter && !u.is_empty() { abrir.call(u.clone()) } },
                                                onclick: move |_| if !u.is_empty() { abrir.call(u.clone()) },
                                                span { class: "ghdot {c.estado}" } span { class: "nm", "{c.nome}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if !av.is_empty() { p { class: "gh-err", "{av}" } }
                        if !d.autenticado {
                            p { class: "xs", {tr(en, "Sem token do GitHub: só leitura de repositório público. Guarde o token em Configurações para comentar.", "No GitHub token: public repositories are read-only. Save the token in Settings to comment.")} }
                        }
                        for f in d.arquivos.iter() {
                            div { key: "{f.caminho}", class: "ghf",
                                div { class: "ghfh", span { class: "mono", "{f.caminho}" } span { class: "delta", "+{f.adicoes} −{f.remocoes}" } }
                                div { class: "ghd",
                                    for (i, l) in f.linhas.iter().enumerate() {
                                        {
                                            let anc = l.ancora();
                                            let classe = match l.tipo { '+' => "ghl add", '-' => "ghl del", '@' => "ghl hunk", _ => "ghl" };
                                            let pode = anc.is_some() && d.autenticado;
                                            let caminho = f.caminho.clone();
                                            let aqui = anc.map(|(ln, lado)| d.conversas_em(&f.caminho, ln, lado).into_iter().cloned().collect::<Vec<_>>()).unwrap_or_default();
                                            let marcado = anc.is_some_and(|(ln, lado)| alvo.read().as_ref().is_some_and(|a| a.caminho == f.caminho && a.linha == ln && a.lado == lado));
                                            let cls = if marcado { format!("{classe} on") } else { classe.to_string() };
                                            let (ga, gn) = (l.antiga.map(|x| x.to_string()).unwrap_or_default(), l.nova.map(|x| x.to_string()).unwrap_or_default());
                                            rsx! {
                                                div { key: "{i}", class: "{cls}",
                                                    title: if pode { tr(en, "Comentar nesta linha", "Comment on this line") } else { "" },
                                                    onclick: move |_| if pode { if let Some((ln, lado)) = anc { alvo.set(Some(Alvo { caminho: caminho.clone(), linha: ln, lado })); } },
                                                    span { class: "gn", "{ga}" } span { class: "gn", "{gn}" } span { class: "gt", "{l.texto}" }
                                                }
                                                for c in aqui.iter() { Conversa { key: "{c.id}", c: c.clone(), n, en, busy: b, respostas, on_publicar: publicar, pode: d.autenticado } }
                                                if marcado {
                                                    div { class: "ghnew",
                                                        textarea { value: "{texto}", rows: "3", autofocus: true, placeholder: tr(en, "Comentário nesta linha", "Comment on this line"), oninput: move |e| texto.set(e.value()) }
                                                        div { class: "gh",
                                                            button { class: "xbtn primary", disabled: b || texto.read().trim().is_empty(), onclick: { let sha = sha.clone(); move |_| publicar.call((n, sha.clone(), None)) }, {tr(en, "Publicar comentário", "Post comment")} }
                                                            button { class: "xbtn", onclick: move |_| alvo.set(None), {tr(en, "Cancelar", "Cancel")} }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                if f.truncado { p { class: "xs pad", {tr(en, "Diff grande demais para o painel: veja o resto no GitHub.", "Diff too large for the panel: see the rest on GitHub.")} } }
                            }
                        }
                        if !soltas.is_empty() {
                            div { class: "xc",
                                div { class: "xch", b { {tr(en, "Comentários fora do diff atual", "Comments outside the current diff")} } span { "{soltas.len()}" } }
                                for c in soltas.iter() {
                                    div { key: "{c.id}",
                                        div { class: "xs mono", "{c.caminho}:{c.linha.or(c.linha_original).unwrap_or(0)}" }
                                        Conversa { c: c.clone(), n, en, busy: b, respostas, on_publicar: publicar, pode: d.autenticado }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };
    }

    // ---------- lista ----------
    let estado = lista.read().clone();
    rsx! {
        match estado {
            None => rsx! { p { class: "xs pad", {tr(en, "Lendo os pull requests no GitHub…", "Reading pull requests on GitHub…")} } },
            Some(Err(e)) => rsx! {
                p { class: "gh-err", "{e}" }
                button { class: "xbtn", onclick: move |_| recarga.with_mut(|r| *r += 1), {tr(en, "Tentar de novo", "Try again")} }
            },
            Some(Ok(l)) => {
                let atual = l.do_branch().map(|p| p.n);
                let url_repo = l.url.clone();
                                rsx! {
                    div { class: "gh-top",
                        span { class: "mono xs", "{l.repo}" }
                        span { class: "sp" }
                        button { class: "xbtn", onclick: move |_| recarga.with_mut(|r| *r += 1), {tr(en, "Atualizar", "Refresh")} }
                        if !url_repo.is_empty() { button { class: "xbtn", onclick: move |_| abrir.call(url_repo.clone()), {tr(en, "Abrir", "Open")} } }
                    }
                    if !l.branch.is_empty() && atual.is_none() {
                        p { class: "xs", {tr(en, "Nenhum PR aberto a partir do branch atual", "No open PR from the current branch")} " ({l.branch})." }
                    }
                    if l.prs.is_empty() {
                        p { class: "xs xnone", {tr(en, "Nenhum pull request aberto.", "No open pull requests.")} }
                    }
                    for p in l.prs.iter() {
                        {
                            let n = p.n;
                            rsx! {
                                div { key: "{p.n}", class: if Some(p.n) == atual { "ghpr cur" } else { "ghpr" }, role: "button", tabindex: "0", onkeydown: move |e| if e.key() == Key::Enter { aberto.set(Some(n)) }, onclick: move |_| aberto.set(Some(n)),
                                    div { class: "ghprt", span { class: "num", "#{p.n}" } span { class: "tt", "{p.titulo}" } }
                                    div { class: "gh",
                                        Pill { estado: p.ci.clone(), en }
                                        if p.rascunho { span { class: "ghp none", i {} {tr(en, "rascunho", "draft")} } }
                                        if Some(p.n) == atual { span { class: "ghp cur", i {} {tr(en, "deste branch", "this branch")} } }
                                    }
                                    div { class: "xs ghmeta", span { class: "ghbr", "{p.autor} · {p.head} → {p.base}" } span { class: "ghwhen", "{p.quando}" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Uma conversa por linha: as falas e, com token, o campo de resposta.
#[component]
fn Conversa(c: ConversaD, n: u64, en: bool, busy: bool, respostas: Signal<HashMap<u64, String>>, on_publicar: Callback<(u64, String, Option<u64>)>, pode: bool) -> Element {
    let id = c.id;
    let atual = respostas.read().get(&id).cloned().unwrap_or_default();
    let vazio = atual.trim().is_empty();
    rsx! {
        div { class: "ghconv",
            for m in c.msgs.iter() { Fala { key: "{m.id}", m: m.clone() } }
            if pode {
                div { class: "ghrep",
                    input { value: "{atual}", placeholder: tr(en, "Responder", "Reply"), oninput: move |e| { respostas.write().insert(id, e.value()); },
                        onkeydown: move |e| if e.key() == Key::Enter && !busy { on_publicar.call((n, String::new(), Some(id))); } }
                    button { class: "xbtn", disabled: busy || vazio, onclick: move |_| on_publicar.call((n, String::new(), Some(id))), {tr(en, "Responder", "Reply")} }
                }
            }
        }
    }
}

/// Dados de exemplo da prévia (`--screen=ctx-github`), sem rede.
pub fn sample(op: &str, arg: &Value) -> Value {
    const SHA: &str = "1bda05d0c3a5e7f9b2d4c6e8a0b1c3d5e7f90123";
    let pr = |n: u64, t: &str, head: &str, ci: &str| json!({"numero":n,"titulo":t,"autor":"antoniossalomao","head":head,"sha":SHA,"base":"main","rascunho":false,"atualizado":"2026-12-16T10:00:00Z","url":format!("https://github.com/antoniossalomao/Orion/pull/{n}"),"ci":ci});
    let cab = json!({"repo":"antoniossalomao/Orion","url":"https://github.com/antoniossalomao/Orion","branch":"feat/painel-github","autenticado":true});
    match op {
        "github_prs" => {
            let mut v = cab;
            v["prs"] = json!([pr(254, "Painel do GitHub no chat", "feat/painel-github", "pendente"), pr(253, "Terminal ConPTY no painel", "feat/conpty", "ok"), pr(252, "Troca a chave pública minisign", "fix/minisign", "falha")]);
            v
        }
        "github_pr" => {
            let n = arg["n"].as_u64().unwrap_or(254);
            let mut v = cab;
            v["pr"] = pr(n, "Painel do GitHub no chat", "feat/painel-github", "pendente");
            v["corpo"] = json!("Lista de PRs, CI e comentários por linha dentro do Orion.");
            v["ci"] = json!({"estado":"pendente","itens":[{"nome":"Windows (MSVC)","estado":"pendente","url":""},{"nome":"Linux","estado":"ok","url":""}]});
            v["arquivos"] = json!([{"caminho":"crates/orion-core/src/github.rs","estado":"added","adicoes":3,"remocoes":1,"truncado":false,"linhas":[
                {"tipo":"@","texto":"@@ -10,3 +10,5 @@","antiga":null,"nova":null},
                {"tipo":" ","texto":"pub struct Github {","antiga":10,"nova":10},
                {"tipo":"-","texto":"    base: &'static str,","antiga":11,"nova":null},
                {"tipo":"+","texto":"    base: String,","antiga":null,"nova":11},
                {"tipo":"+","texto":"    token: Option<Zeroizing<String>>,","antiga":null,"nova":12},
                {"tipo":"+","texto":"    http: reqwest::Client,","antiga":null,"nova":13},
                {"tipo":" ","texto":"}","antiga":12,"nova":14}]}]);
            v["conversas"] = json!([{"id":1,"caminho":"crates/orion-core/src/github.rs","linha":12,"linha_original":12,"lado":"RIGHT","comentarios":[
                {"id":1,"autor":"revisor","corpo":"O token precisa ser apagado da memória ao sair.","quando":"2026-12-16T11:00:00Z"},
                {"id":2,"autor":"antoniossalomao","corpo":"Zeroizing resolve.","quando":"2026-12-16T11:05:00Z"}]}]);
            v
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lista_acha_o_pr_do_branch() {
        let l = Lista::from_json(&sample("github_prs", &Value::Null));
        assert_eq!(l.prs.len(), 3);
        assert_eq!(l.do_branch().map(|p| p.n), Some(254));
        assert_eq!(l.prs[0].quando, "16/12/2026");
        assert_eq!(Lista::from_json(&json!({"prs":[],"branch":""})).do_branch(), None);
    }

    #[test]
    fn detalhe_prende_conversa_na_linha_e_separa_as_soltas() {
        let mut v = sample("github_pr", &json!({"n":254}));
        let d = Det::from_json(&v);
        assert_eq!(d.checks.len(), 2);
        assert_eq!(d.arquivos[0].linhas[2].ancora(), Some((11, "LEFT")));
        assert_eq!(d.arquivos[0].linhas[3].ancora(), Some((11, "RIGHT")));
        assert_eq!(d.arquivos[0].linhas[0].ancora(), None);
        assert_eq!(d.conversas_em("crates/orion-core/src/github.rs", 12, "RIGHT").len(), 1);
        assert!(d.conversas_soltas().is_empty());
        v["conversas"][0]["linha"] = Value::Null;
        assert_eq!(Det::from_json(&v).conversas_soltas().len(), 1);
    }

    #[test]
    fn rotulo_do_ci() {
        assert_eq!(ci_rotulo("falha", false), ("CI falhou", "bad"));
        assert_eq!(ci_rotulo("", true).0, "");
    }
}
