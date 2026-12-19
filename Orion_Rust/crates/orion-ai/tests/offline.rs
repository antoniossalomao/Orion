//! F27.02: com o modo offline ligado, nenhum byte sai do computador.
//!
//! Prova com sockets de verdade: um "servidor de fora" escuta no IP de rede desta máquina (não no
//! loopback) e conta as conexões; os clientes do Orion apontam para ele e para um servidor de loopback.
//! Offline, o de fora não recebe nenhuma conexão, nenhum DNS é consultado e o loopback continua servindo
//! o modelo local. Fica num binário de teste próprio porque o interruptor vale para o processo inteiro.

use futures::StreamExt;
use orion_ai::gateway::{ChatGateway, Endpoint, Event};
use orion_ai::{netguard, rede};
use orion_testkit::http::{servidor, sse};
use serde_json::json;
use std::net::{IpAddr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// IP desta máquina numa interface de rede. `connect` de UDP só escolhe a rota: não manda pacote.
fn ip_de_rede() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// Servidor que só conta quantas conexões chegaram.
fn servidor_de_fora(ip: IpAddr) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind((ip, 0)).unwrap();
    let base = format!("http://{}:{}", ip, l.local_addr().unwrap().port());
    let conexoes = Arc::new(AtomicUsize::new(0));
    let c = conexoes.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            if s.is_ok() {
                c.fetch_add(1, Ordering::SeqCst);
            }
        }
    });
    (base, conexoes)
}

fn ep(nome: &str, base: &str) -> Endpoint {
    let mut e = Endpoint::new(nome, base, "modelo");
    e.api_key = Some("chave".into());
    e
}

#[test]
fn offline_nada_sai_e_o_loopback_continua() {
    rede::set_offline(true);
    let Some(ip) = ip_de_rede() else {
        eprintln!("sem interface de rede: teste do socket de fora pulado");
        return;
    };
    let (fora, conexoes) = servidor_de_fora(ip);
    let local = servidor(|_| orion_testkit::http::Resp::Full {
        status: 200,
        headers: vec![("content-type".into(), "text/event-stream".into())],
        body: sse(&[json!({"choices": [{"delta": {"content": "oi daqui"}}]}), json!("[DONE]")]),
    });

    let rt = tokio::runtime::Runtime::new().unwrap();
    let inicio = Instant::now();
    // 1. chat: o provedor de fora nem é tentado; o endpoint de loopback (modelo local) responde
    let gw = rt.block_on(async { ChatGateway::with_client(vec![ep("nuvem", &format!("{fora}/v1")), ep("local", &local.url("/v1"))], reqwest::Client::new(), 60.0).unwrap() });
    let eventos: Vec<_> = rt.block_on(gw.stream(vec![json!({"role": "user", "content": "oi"})], None, None).collect());
    let texto: String = eventos.iter().filter_map(|e| match e {
        Ok(Event::TextDelta(t)) => Some(t.clone()),
        _ => None,
    }).collect();
    assert_eq!(texto, "oi daqui", "{eventos:?}");

    // 2. busca de página: recusada antes do DNS (nome que não existe falharia no DNS, não aqui)
    let e = rt.block_on(netguard::validar("https://nao-existe-mesmo.invalid/a")).unwrap_err().to_string();
    assert!(e.contains("modo offline"), "{e}");
    assert!(rt.block_on(netguard::buscar(&format!("{fora}/pagina"), 5.0, 1000)).is_err());

    // 3. embeddings, transcrição e serviços de nuvem
    let emb = orion_ai::embedders::GeminiEmbedder::new("chave", "m", 8).unwrap().com_base(&fora, 0, 0.0);
    assert!(orion_store::Embedder::embed(&emb, &["x".into()]).unwrap_err().to_string().contains("modo offline"));
    let tr = orion_ai::transcribe::Transcriber::new("chave", &fora, "whisper").unwrap();
    assert!(tr.transcribe_sync(vec![0u8; 64], "a.wav", "audio/wav").unwrap_err().to_string().contains("modo offline"));
    assert!(rt.block_on(tr.transcribe(vec![0u8; 64], "a.wav", "audio/wav")).unwrap_err().to_string().contains("modo offline"));

    // 4. qualquer coisa sem URL (CLI da assinatura) nem começa
    assert!(rede::exigir_online("a CLI").is_err());
    assert!(inicio.elapsed() < Duration::from_secs(5), "recusa é imediata, sem esperar conexão");

    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(conexoes.load(Ordering::SeqCst), 0, "nenhuma conexão chegou ao servidor de fora");
}
