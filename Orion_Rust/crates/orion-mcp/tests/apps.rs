//! MCP Apps (F19.04): o que a ferramenta anuncia, o HTML aceito, o documento isolado e o que a
//! interface pode pedir (REGRAS.md: conteúdo externo é dado, não instrução).

use orion_mcp::apps::*;
use serde_json::json;

#[test]
fn ferramenta_com_interface_e_visibilidade() {
    let u = ui_da_ferramenta(&json!({"ui": {"resourceUri": "ui://clima/painel"}})).unwrap();
    assert_eq!((u.recurso.as_str(), u.modelo, u.app), ("ui://clima/painel", true, true));
    let so_app = ui_da_ferramenta(&json!({"ui": {"resourceUri": "ui://x/y", "visibility": ["app"]}})).unwrap();
    assert!(!so_app.modelo && so_app.app, "só o app: o modelo não vê");
    let so_modelo = ui_da_ferramenta(&json!({"ui": {"resourceUri": "ui://x/y", "visibility": ["model"]}})).unwrap();
    assert!(so_modelo.modelo && !so_modelo.app, "a interface não chama ferramenta só do modelo");
    assert!(ui_da_ferramenta(&json!({"ui": {"resourceUri": "ui://x/y", "visibility": ["outro"]}})).unwrap().modelo, "valor desconhecido vale o padrão");
    assert_eq!(ui_da_ferramenta(&json!({"ui/resourceUri": "ui://antigo/a"})).unwrap().recurso, "ui://antigo/a", "chave antiga ainda vale");
    for ruim in [json!({}), json!({"ui": {"resourceUri": "https://site/a"}}), json!({"ui": {"resourceUri": "ui://"}}), json!({"ui": {"resourceUri": "ui://a b"}}), json!(null)] {
        assert!(ui_da_ferramenta(&ruim).is_none(), "{ruim}");
    }
}

#[test]
fn html_so_com_o_tipo_certo_e_dentro_do_teto() {
    let ok = extrair_html("ui://a/b", &[json!({"uri": "ui://a/b", "mimeType": "text/html; profile=mcp-app", "text": "<p>oi</p>", "_meta": {"ui": {"prefersBorder": false, "csp": {"connectDomains": ["https://api.x.com"], "resourceDomains": ["https://cdn.x.com", "https://api.x.com"]}}}})]).unwrap();
    assert_eq!(ok.html, "<p>oi</p>");
    assert_eq!(ok.borda, Some(false));
    assert_eq!(ok.dominios_negados, vec!["https://api.x.com", "https://cdn.x.com"], "pedidos aparecem uma vez e todos são negados");
    use base64::Engine;
    let blob = base64::engine::general_purpose::STANDARD.encode("<b>blob</b>");
    assert_eq!(extrair_html("ui://a/b", &[json!({"uri": "ui://a/b", "mimeType": MIME, "blob": blob})]).unwrap().html, "<b>blob</b>");
    assert!(extrair_html("ui://a/b", &[json!({"uri": "ui://a/b", "mimeType": "text/html", "text": "<p>"})]).is_err(), "text/html sem o perfil não é interface");
    assert!(extrair_html("ui://a/b", &[json!({"uri": "ui://a/b", "mimeType": MIME, "text": "x".repeat(MAX_HTML + 1)})]).is_err());
    assert!(extrair_html("ui://a/b", &[json!({"uri": "ui://a/b", "mimeType": MIME, "text": "  "})]).is_err());
    assert!(extrair_html("ui://a/b", &[json!({"uri": "ui://outro", "mimeType": MIME, "text": "<p>"}), json!({"uri": "ui://mais", "mimeType": MIME, "text": "<p>"})]).is_err(), "outra URI não serve");
    assert!(extrair_html("https://a", &[]).is_err());
}

#[test]
fn documento_traz_a_politica_antes_de_tudo() {
    let d = documento_seguro("\u{feff}  <!doctype HTML><html><head><script>x()</script></head></html>");
    assert!(d.starts_with("<!DOCTYPE html><meta http-equiv=\"Content-Security-Policy\""), "{d}");
    assert!(d.find("Content-Security-Policy").unwrap() < d.find("<script>").unwrap());
    assert_eq!(d.matches("<!DOCTYPE").count() + d.matches("<!doctype").count(), 1, "o doctype do servidor sai");
    for diretiva in ["connect-src 'none'", "default-src 'none'", "frame-src 'none'", "form-action 'none'", "base-uri 'none'", "object-src 'none'"] {
        assert!(CSP.contains(diretiva), "{diretiva}");
    }
    assert!(!CSP.contains("http"), "nenhum domínio de fora");
}

#[test]
fn pedidos_da_interface() {
    assert_eq!(interpretar("ui/initialize", &json!({})).unwrap(), Pedido::Inicializar);
    assert_eq!(interpretar("ping", &json!(null)).unwrap(), Pedido::Ping);
    match interpretar("tools/call", &json!({"name": "previsao", "arguments": {"cidade": "Marília"}})).unwrap() {
        Pedido::Ferramenta { nome, argumentos } => assert_eq!((nome.as_str(), argumentos["cidade"].as_str()), ("previsao", Some("Marília"))),
        p => panic!("{p:?}"),
    }
    assert!(matches!(interpretar("tools/call", &json!({"name": "x"})).unwrap(), Pedido::Ferramenta { ref argumentos, .. } if argumentos.is_empty()));
    assert_eq!(interpretar("tools/call", &json!({"name": "x", "arguments": [1]})).unwrap_err().code, -32602);
    assert_eq!(interpretar("tools/call", &json!({"arguments": {}})).unwrap_err().code, -32602);
    assert_eq!(interpretar("resources/read", &json!({"uri": "ui://a/b"})).unwrap(), Pedido::LerRecurso { uri: "ui://a/b".into() });
    assert_eq!(interpretar("resources/read", &json!({"uri": "file:///C:/segredo.txt"})).unwrap_err().code, RECUSADO);
    assert_eq!(interpretar("ui/message", &json!({"role": "user", "content": {"type": "text", "text": " resuma isto "}})).unwrap(), Pedido::Rascunho { texto: "resuma isto".into() });
    assert_eq!(interpretar("ui/message", &json!({"content": [{"type": "text", "text": "a"}, {"type": "image"}, {"type": "text", "text": "b"}]})).unwrap(), Pedido::Rascunho { texto: "a\nb".into() });
    assert!(interpretar("ui/message", &json!({"content": {"type": "text", "text": "x".repeat(MAX_RASCUNHO + 1)}})).is_err());
    assert_eq!(interpretar("ui/update-model-context", &json!({"content": []})).unwrap_err().code, RECUSADO, "nada entra no modelo pela interface");
    assert_eq!(interpretar("sampling/createMessage", &json!({})).unwrap_err().code, -32601);
    assert_eq!(interpretar("ui/request-display-mode", &json!({"mode": "fullscreen"})).unwrap(), Pedido::ModoExibicao { tela_cheia: true });
}

#[test]
fn links_so_https_sem_credencial() {
    assert_eq!(validar_link("https://linear.app/orion/issue/ORI-1").unwrap(), "https://linear.app/orion/issue/ORI-1");
    for ruim in ["http://site.com", "javascript:alert(1)", "https://user:senha@site.com", "https://", "https://a b.com", "file:///C:/x", "https://site.com/\nx", "data:text/html,oi"] {
        assert!(validar_link(ruim).is_err(), "{ruim}");
    }
    assert_eq!(interpretar("ui/open-link", &json!({"url": "javascript:x"})).unwrap_err().code, RECUSADO);
}

#[test]
fn inicializar_altura_e_resultado() {
    let r = resposta_inicializar("previsao", false, false);
    assert_eq!(r["protocolVersion"], PROTOCOLO_UI);
    assert_eq!(r["hostContext"]["theme"], "dark");
    assert_eq!(r["hostContext"]["locale"], "pt-BR");
    assert_eq!(r["hostContext"]["availableDisplayModes"], json!(["inline", "fullscreen"]));
    assert_eq!(resposta_inicializar("x", true, true)["hostContext"]["locale"], "en");
    assert_eq!(resposta_inicializar("x", true, true)["hostContext"]["displayMode"], "fullscreen");
    assert_eq!((limitar_altura(10.0), limitar_altura(5000.0), limitar_altura(f64::NAN), limitar_altura(300.2)), (ALTURA_MIN, ALTURA_MAX, ALTURA_PADRAO, 301));
    let res = resultado_para_app(&[json!({"type": "text", "text": "ok"})], Some(&json!({"t": 21})), false, &json!(null));
    assert_eq!(res, json!({"content": [{"type": "text", "text": "ok"}], "isError": false, "structuredContent": {"t": 21}}));
    assert_eq!(capacidade_do_cliente()["extensions"][EXTENSAO]["mimeTypes"], json!([MIME]));
}
