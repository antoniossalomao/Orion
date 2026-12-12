//! Markdown das respostas no chat: blocos de código com Copiar, títulos, listas, citações e parágrafos.
//!
//! O texto do modelo é conteúdo externo (REGRAS.md: conteúdo externo é dado): aqui só vira forma,
//! nunca link clicável nem HTML. Os trechos inline (`**negrito**`, `` `código` ``, `[[nota]]`) vêm de
//! [`crate::notes::inline`], o mesmo da prévia do editor.

use crate::notes::{inline, Inline};
use dioxus::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatBlock {
    /// Bloco cercado por ```; `lang` é a palavra depois da cerca (pode ser vazia). Sem cerca de fechamento
    /// (resposta ainda chegando), vai até o fim do texto.
    Code { lang: String, body: String },
    Heading(u8, String),
    Quote(String),
    Bullet(String),
    Num(String, String),
    /// Parágrafo com as quebras de linha simples preservadas.
    Para(String),
}

/// Divide a resposta em blocos. Linhas em branco separam parágrafos; dentro do código nada é interpretado.
pub fn parse(text: &str) -> Vec<ChatBlock> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut lines = text.lines();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<ChatBlock>| {
        if !para.is_empty() {
            out.push(ChatBlock::Para(para.join("\n")));
            para.clear();
        }
    };
    while let Some(line) = lines.next() {
        let t = line.trim_end();
        let lead = t.trim_start();
        if let Some(fence) = lead.strip_prefix("```") {
            flush(&mut para, &mut out);
            let lang = fence.trim().to_string();
            let mut body = Vec::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                body.push(l);
            }
            out.push(ChatBlock::Code { lang, body: body.join("\n") });
            continue;
        }
        if lead.is_empty() {
            flush(&mut para, &mut out);
            continue;
        }
        let hashes = lead.chars().take_while(|&c| c == '#').count();
        let num = lead.split_once(". ").filter(|(n, _)| !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit()));
        if (1..=4).contains(&hashes) && lead[hashes..].starts_with(' ') {
            flush(&mut para, &mut out);
            out.push(ChatBlock::Heading(hashes.min(3) as u8, lead[hashes..].trim().to_string()));
        } else if let Some(q) = lead.strip_prefix('>') {
            flush(&mut para, &mut out);
            out.push(ChatBlock::Quote(q.trim().to_string()));
        } else if let Some(b) = lead.strip_prefix("- ").or_else(|| lead.strip_prefix("* ")).or_else(|| lead.strip_prefix("• ")) {
            flush(&mut para, &mut out);
            out.push(ChatBlock::Bullet(b.trim().to_string()));
        } else if let Some((n, rest)) = num {
            flush(&mut para, &mut out);
            out.push(ChatBlock::Num(n.to_string(), rest.trim().to_string()));
        } else {
            para.push(t);
        }
    }
    flush(&mut para, &mut out);
    out
}

fn inl(s: &str) -> Element {
    rsx! {
        for (i, part) in inline(s).into_iter().enumerate() {
            match part {
                Inline::Text(t) => rsx! { span { key: "{i}", "{t}" } },
                Inline::Bold(t) => rsx! { b { key: "{i}", "{t}" } },
                Inline::Code(t) => rsx! { code { key: "{i}", class: "ic-code", "{t}" } },
                Inline::Link(t) => rsx! { span { key: "{i}", class: "wl", "{t}" } },
            }
        }
    }
}

/// Resposta do modelo em blocos. `en` só muda os textos do botão Copiar.
#[component]
pub fn ChatMd(text: String, en: bool) -> Element {
    let blocks = parse(&text);
    rsx! {
        for (i, b) in blocks.into_iter().enumerate() {
            match b {
                ChatBlock::Code { lang, body } => rsx! { CodeBlock { key: "{i}", lang, body, en } },
                ChatBlock::Heading(1, t) => rsx! { h3 { key: "{i}", class: "md-h1", {inl(&t)} } },
                ChatBlock::Heading(2, t) => rsx! { h4 { key: "{i}", class: "md-h2", {inl(&t)} } },
                ChatBlock::Heading(_, t) => rsx! { h5 { key: "{i}", class: "md-h3", {inl(&t)} } },
                ChatBlock::Quote(t) => rsx! { blockquote { key: "{i}", class: "md-q", {inl(&t)} } },
                ChatBlock::Bullet(t) => rsx! { div { key: "{i}", class: "md-li", i { class: "md-bul" } span { {inl(&t)} } } },
                ChatBlock::Num(n, t) => rsx! { div { key: "{i}", class: "md-li", span { class: "md-n", "{n}." } span { {inl(&t)} } } },
                ChatBlock::Para(t) => rsx! { p { key: "{i}", class: "md-p", {inl(&t)} } },
            }
        }
    }
}

#[component]
fn CodeBlock(lang: String, body: String, en: bool) -> Element {
    let mut copied = use_signal(|| false);
    let copy = body.clone();
    let label = if lang.is_empty() { if en { "code" } else { "código" }.to_string() } else { lang.clone() };
    rsx! {
        div { class: "md-code",
            div { class: "md-ch",
                span { class: "md-lang", "{label}" }
                button { class: if *copied.read() { "md-copy on" } else { "md-copy" },
                    aria_label: if en { "Copy code" } else { "Copiar código" },
                    onclick: move |_| {
                        let _ = document::eval(&format!("navigator.clipboard.writeText({})", serde_json::to_string(&copy).unwrap_or_default()));
                        copied.set(true);
                        spawn(async move {
                            esperar_copiado().await;
                            copied.set(false);
                        });
                    },
                    {crate::lista::ic(if *copied.read() { "check" } else { "copy" })}
                    span { {if *copied.read() { if en { "Copied" } else { "Copiado" } } else if en { "Copy" } else { "Copiar" }} }
                }
            }
            pre { code { "{body}" } }
        }
    }
}

/// Espera curta para o "Copiado" voltar a "Copiar", sem depender de runtime: usa o temporizador da página.
async fn esperar_copiado() {
    let _ = document::eval("await new Promise(r => setTimeout(r, 1600)); return 1;").await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separa_codigo_cercado_do_texto() {
        let b = parse("Veja:\n\n```rust\nfn main() {}\n\n// fim\n```\nDepois.");
        assert_eq!(b[0], ChatBlock::Para("Veja:".into()));
        assert_eq!(b[1], ChatBlock::Code { lang: "rust".into(), body: "fn main() {}\n\n// fim".into() });
        assert_eq!(b[2], ChatBlock::Para("Depois.".into()));
    }

    #[test]
    fn codigo_sem_fechar_vai_ate_o_fim() {
        let b = parse("```\nlinha 1\nlinha 2");
        assert_eq!(b, vec![ChatBlock::Code { lang: String::new(), body: "linha 1\nlinha 2".into() }]);
    }

    #[test]
    fn titulos_listas_e_citacao() {
        let b = parse("## Plano\n- um\n* dois\n1. três\n> nota\ntexto\nsegue");
        assert_eq!(b[0], ChatBlock::Heading(2, "Plano".into()));
        assert_eq!(b[1], ChatBlock::Bullet("um".into()));
        assert_eq!(b[2], ChatBlock::Bullet("dois".into()));
        assert_eq!(b[3], ChatBlock::Num("1".into(), "três".into()));
        assert_eq!(b[4], ChatBlock::Quote("nota".into()));
        assert_eq!(b[5], ChatBlock::Para("texto\nsegue".into()));
    }

    #[test]
    fn numero_decimal_nao_vira_item() {
        assert_eq!(parse("3.5 mm"), vec![ChatBlock::Para("3.5 mm".into())]);
        assert_eq!(parse("#semtitulo"), vec![ChatBlock::Para("#semtitulo".into())]);
    }
}
