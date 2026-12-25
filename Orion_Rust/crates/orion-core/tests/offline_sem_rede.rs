//! F27.02: com o modo offline, o Home Assistant e o certificado da Alexa não abrem conexão, e o link do
//! "ler depois" espera na fila em vez de ser dado como falho. Processo próprio, porque o interruptor vale para o processo inteiro.

use orion_core::casa::{alexa::Certificados, home_assistant::Cliente};
use orion_core::ler_depois::LerDepois;
use orion_store::Store;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn nada_sai_no_modo_offline() {
    // um nome sem ponto é da rede local para o cliente e não é loopback para a barreira
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.set_nonblocking(true).unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    let ha = Cliente::novo(&format!("http://homeassistant:{porta}"), "token-de-teste").unwrap();
    orion_ai::rede::set_offline(true);
    for erro in [ha.testar().await.unwrap_err(), ha.aparelhos().await.unwrap_err(), ha.agir("luz", "ligar", None).await.unwrap_err()] {
        assert!(erro.contains("modo offline"), "{erro}");
    }
    let erro = Certificados::default().obter("https://s3.amazonaws.com/echo.api/echo-api-cert.pem", 0.0).await.unwrap_err();
    assert!(erro.contains("modo offline"), "{erro}");
    let vault = tempfile::tempdir().unwrap();
    let ld = LerDepois::new(Arc::new(Store::open(":memory:").unwrap()), Some(vault.path().into()), true, None, None);
    let id = ld.adicionar("https://exemplo.com/artigo").unwrap()["id"].as_i64().unwrap();
    assert_eq!(ld.processar(id).await.unwrap()["status"], "pendente");
    // o que é deste computador passa da barreira e chega à porta
    let local = Cliente::novo(&format!("http://127.0.0.1:{porta}"), "token-de-teste").unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), local.testar()).await;
    assert!(ouvinte.accept().is_ok(), "o loopback continua funcionando");
}
