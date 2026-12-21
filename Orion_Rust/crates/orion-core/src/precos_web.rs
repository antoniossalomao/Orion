//! F23.04: preço lido na página do produto, para o monitor de preços (`vida::Precos`).
//!
//! A leitura segue o caminho dos monitores de páginas da F21: barreira de rede (`netguard`) a cada leitura,
//! modo offline e medição da saída. O preço sai, nesta ordem, dos dados estruturados da loja (JSON-LD
//! `offers.price`, `product:price:amount`, `itemprop="price"`) e, sem eles, do primeiro "R$" do texto
//! legível (leitor da F21.01).
//!
//! REGRAS.md: conteúdo externo é dado: da página só sai um número; o texto não vai ao modelo nem vira aviso.

use crate::vida::{extrair_preco, parse_valor};
use orion_ai::{leitor, netguard};
use regex::Regex;
use serde_json::Value;
use std::sync::{Arc, LazyLock};

static LD_JSON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<script[^>]*type\s*=\s*["']application/ld\+json["'][^>]*>(.*?)</script>"#).unwrap());
static META_PRECO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<meta[^>]*(?:property|name|itemprop)\s*=\s*["'](?:product:price:amount|og:price:amount|price)["'][^>]*>"#).unwrap()
});
static ITEMPROP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<[a-z]+[^>]*itemprop\s*=\s*["']price["'][^>]*>"#).unwrap());
static CONTENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)content\s*=\s*["']([^"']{1,40})["']"#).unwrap());

/// Quem lê a página: o de verdade passa pela barreira de rede; os testes usam um falso.
pub type LeitorPreco = Arc<dyn Fn(String) -> futures::future::BoxFuture<'static, Result<i64, String>> + Send + Sync>;

/// Endereço http(s) com host, sem espaço nem caractere de controle, até 2000 caracteres (o mesmo critério
/// dos monitores de páginas).
pub fn url_valida(bruta: &str) -> Result<String, String> {
    let u = bruta.trim();
    let ok = url::Url::parse(u).ok().is_some_and(|x| matches!(x.scheme(), "http" | "https") && x.host_str().is_some()) && u.chars().count() <= 2000 && !u.chars().any(|c| c.is_whitespace() || c.is_control());
    if ok {
        Ok(u.to_string())
    } else {
        Err("endereço inválido (só http e https)".into())
    }
}

fn numero(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => parse_valor(&n.to_string()).ok(),
        Value::String(s) => parse_valor(s).ok(),
        _ => None,
    }
}

/// Procura `offers` com `price` (ou `lowPrice`) em qualquer nível do JSON-LD; prefere real (BRL).
fn preco_ld(v: &Value, achados: &mut Vec<(i64, bool)>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| preco_ld(x, achados)),
        Value::Object(o) => {
            let moeda_brl = o.get("priceCurrency").and_then(Value::as_str).map(|m| m.eq_ignore_ascii_case("BRL"));
            for chave in ["price", "lowPrice"] {
                if let Some(p) = o.get(chave).and_then(numero) {
                    if o.contains_key("@type") || moeda_brl.is_some() {
                        achados.push((p, moeda_brl.unwrap_or(true)));
                        break;
                    }
                }
            }
            for (k, x) in o {
                if matches!(k.as_str(), "offers" | "@graph" | "mainEntity" | "itemOffered" | "priceSpecification") || x.is_array() || x.is_object() {
                    preco_ld(x, achados);
                }
            }
        }
        _ => {}
    }
}

/// O preço da página em centavos: dados estruturados primeiro, texto legível por último.
pub fn preco_do_html(html: &str, url: &str) -> Option<i64> {
    let mut achados = vec![];
    for c in LD_JSON.captures_iter(html).take(20) {
        if let Ok(v) = serde_json::from_str::<Value>(c[1].trim()) {
            preco_ld(&v, &mut achados);
        }
    }
    if let Some((p, _)) = achados.iter().find(|(_, brl)| *brl).or(achados.first()) {
        return Some(*p);
    }
    for re in [&*META_PRECO, &*ITEMPROP] {
        if let Some(p) = re.find_iter(html).filter_map(|m| CONTENT.captures(m.as_str()).and_then(|c| parse_valor(&c[1]).ok())).next() {
            return Some(p);
        }
    }
    extrair_preco(&leitor::ler_html(html, url).markdown)
}

/// Leitura de verdade: offline e barreira de rede conferidos a cada vez, só página de texto.
pub fn leitor_web() -> LeitorPreco {
    Arc::new(|url: String| {
        Box::pin(async move {
            orion_ai::rede::exigir_online("o monitor de preços").map_err(|e| e.to_string())?;
            let url = url_valida(&url)?;
            let mut m = orion_ai::saidas::medir("web", "preco", "", url.len(), "endereco");
            let r = netguard::buscar(&url, 20.0, netguard::MAX_BYTES).await.map_err(|e| match e.downcast::<netguard::UrlBloqueada>() {
                Ok(b) => format!("endereço bloqueado: {b}"),
                Err(_) => "a página não respondeu".to_string(),
            })?;
            m.ok = true;
            m.bytes_in = r.corpo.len();
            drop(m);
            if r.status >= 400 {
                return Err(format!("HTTP {}", r.status));
            }
            if !netguard::e_texto(&r.tipo) {
                return Err("a página não é texto".into());
            }
            let html = String::from_utf8_lossy(&r.corpo);
            preco_do_html(&html, &r.url_final).ok_or_else(|| "não achei o preço na página".to_string())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_ld_com_offers() {
        let html = r#"<html><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"Fone","offers":{"@type":"Offer","price":"299.90","priceCurrency":"BRL"}}</script><p>R$ 999,00</p></html>"#;
        assert_eq!(preco_do_html(html, "https://loja.exemplo/p"), Some(29990));
    }

    #[test]
    fn json_ld_em_graph_e_numero() {
        let html = r#"<script type='application/ld+json'>{"@graph":[{"@type":"WebPage"},{"@type":"Product","offers":[{"@type":"AggregateOffer","lowPrice":1299,"priceCurrency":"BRL"}]}]}</script>"#;
        assert_eq!(preco_do_html(html, "https://loja.exemplo/p"), Some(129900));
    }

    #[test]
    fn meta_de_preco() {
        let html = r#"<head><meta property="product:price:amount" content="1.499,00"></head>"#;
        assert_eq!(preco_do_html(html, "https://loja.exemplo/p"), Some(149900));
    }

    #[test]
    fn url_so_http() {
        assert!(url_valida("https://loja.exemplo/p?x=1").is_ok());
        assert!(url_valida("file:///c:/x").is_err());
        assert!(url_valida("https://a b").is_err());
    }
}
