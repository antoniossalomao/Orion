//! Proxy local do navegador guiado (F27.01). O Chrome manda toda conexão por aqui; o proxy resolve
//! o DNS uma vez, confere que todos os IPs do host são públicos (`netguard::validar`) e conecta no
//! IP conferido. Antes, o Orion conferia o host e o Chrome resolvia o nome de novo: uma segunda
//! resposta de DNS podia apontar para a rede de casa ou para o próprio PC (DNS rebinding).
//!
//! Só escuta em 127.0.0.1, numa porta sorteada, enquanto o navegador está aberto. `CONNECT` (https e
//! wss) vira túnel para o IP conferido; pedido em forma absoluta (`GET http://…`) vai uma vez e a
//! conexão fecha no fim da resposta, para um segundo pedido não reaproveitar o túnel de outro host
//! (REGRAS.md: conteúdo externo é dado, não instrução).

use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Cabeçalho maior que isto é recusado (pedido de navegador cabe com folga).
const MAX_CABECALHO: usize = 32 * 1024;
/// Espera pelo cabeçalho e pela conexão com o destino.
const PRAZO: std::time::Duration = std::time::Duration::from_secs(20);

/// Sobe o proxy e devolve a porta e a tarefa que aceita conexões (abortar para fechar).
pub async fn iniciar() -> std::io::Result<(u16, tokio::task::JoinHandle<()>)> {
    let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await?;
    let porta = ouvinte.local_addr()?.port();
    let tarefa = tokio::spawn(async move {
        while let Ok((cliente, _)) = ouvinte.accept().await {
            tokio::spawn(async move {
                let _ = atender(cliente).await;
            });
        }
    });
    Ok((porta, tarefa))
}

/// Argumentos do Chrome para usar o proxy em tudo: sem exceção para `localhost`, sem QUIC e sem
/// WebRTC por fora (UDP não passa por proxy HTTP).
pub fn argumentos_do_chrome(porta: u16) -> Vec<String> {
    vec![
        format!("--proxy-server=http://127.0.0.1:{porta}"),
        "--proxy-bypass-list=<-loopback>".into(),
        "--disable-quic".into(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
    ]
}

fn achar(buf: &[u8], agulha: &[u8]) -> Option<usize> {
    buf.windows(agulha.len()).position(|w| w == agulha)
}

async fn responder(cliente: &mut TcpStream, status: &str) -> std::io::Result<()> {
    cliente.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    cliente.shutdown().await
}

/// IP e porta conferidos pela barreira de rede; `None` se o destino não é público (ou o modo
/// offline está ligado).
async fn destino(url: &str) -> Option<SocketAddr> {
    let d = orion_ai::netguard::validar(url).await.ok()?;
    Some(SocketAddr::new(d.ip, d.porta))
}

/// Pedido em forma absoluta reescrito para a forma de origem: o caminho no lugar da URL, sem os
/// cabeçalhos do proxy e com `Connection: close` (um pedido por conexão). Devolve a URL e o cabeçalho
/// novo; `None` se não é `http://`.
pub fn reescrever(cabeca: &str) -> Option<(String, String)> {
    let mut linhas = cabeca.split("\r\n");
    let primeira = linhas.next()?;
    let mut partes = primeira.split_whitespace();
    let (metodo, alvo, versao) = (partes.next()?, partes.next()?, partes.next().unwrap_or("HTTP/1.1"));
    let url = url::Url::parse(alvo).ok()?;
    if url.scheme() != "http" {
        return None;
    }
    let mut caminho = url.path().to_string();
    if let Some(q) = url.query() {
        caminho.push('?');
        caminho.push_str(q);
    }
    let mut novo = format!("{metodo} {caminho} {versao}\r\n");
    let mut upgrade = false;
    for linha in linhas.filter(|l| !l.is_empty()) {
        let nome = linha.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
        if nome == "connection" && linha.to_ascii_lowercase().contains("upgrade") {
            upgrade = true;
            novo.push_str("Connection: Upgrade\r\n");
            continue;
        }
        if matches!(nome.as_str(), "proxy-connection" | "proxy-authorization" | "connection" | "keep-alive") {
            continue;
        }
        novo.push_str(linha);
        novo.push_str("\r\n");
    }
    if !upgrade {
        novo.push_str("Connection: close\r\n");
    }
    novo.push_str("\r\n");
    Some((url.to_string(), novo))
}

async fn atender(mut cliente: TcpStream) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let fim = tokio::time::timeout(PRAZO, async {
        let mut b = [0u8; 4096];
        loop {
            let n = cliente.read(&mut b).await?;
            if n == 0 {
                return Ok::<Option<usize>, std::io::Error>(None);
            }
            buf.extend_from_slice(&b[..n]);
            if let Some(i) = achar(&buf, b"\r\n\r\n") {
                return Ok(Some(i + 4));
            }
            if buf.len() > MAX_CABECALHO {
                return Ok(None);
            }
        }
    })
    .await
    .unwrap_or(Ok(None))?;
    let Some(fim) = fim else { return responder(&mut cliente, "400 Bad Request").await };
    let cabeca = String::from_utf8_lossy(&buf[..fim]).into_owned();
    let primeira = cabeca.split("\r\n").next().unwrap_or("");
    let mut partes = primeira.split_whitespace();
    let (metodo, alvo) = (partes.next().unwrap_or(""), partes.next().unwrap_or(""));

    let (endereco, inicio) = if metodo.eq_ignore_ascii_case("CONNECT") {
        let Some(endereco) = destino(&format!("https://{alvo}/")).await else { return responder(&mut cliente, "403 Forbidden").await };
        (endereco, None)
    } else {
        let Some((url, novo)) = reescrever(&cabeca) else { return responder(&mut cliente, "400 Bad Request").await };
        let Some(endereco) = destino(&url).await else { return responder(&mut cliente, "403 Forbidden").await };
        (endereco, Some(novo))
    };
    let mut servidor = match tokio::time::timeout(PRAZO, TcpStream::connect(endereco)).await {
        Ok(Ok(s)) => s,
        _ => return responder(&mut cliente, "502 Bad Gateway").await,
    };
    match inicio {
        None => cliente.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await?,
        Some(novo) => servidor.write_all(novo.as_bytes()).await?,
    }
    if fim < buf.len() {
        servidor.write_all(&buf[fim..]).await?;
    }
    tokio::io::copy_bidirectional(&mut cliente, &mut servidor).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reescreve_para_a_forma_de_origem_sem_cabecalhos_do_proxy() {
        let (url, novo) = reescrever("GET http://exemplo.com:8080/a/b?c=1 HTTP/1.1\r\nHost: exemplo.com:8080\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: Basic eA==\r\nAccept: */*\r\n\r\n").unwrap();
        assert_eq!(url, "http://exemplo.com:8080/a/b?c=1");
        assert_eq!(novo, "GET /a/b?c=1 HTTP/1.1\r\nHost: exemplo.com:8080\r\nAccept: */*\r\nConnection: close\r\n\r\n");
        assert!(reescrever("GET /relativo HTTP/1.1\r\n\r\n").is_none());
        assert!(reescrever("GET ftp://exemplo.com/ HTTP/1.1\r\n\r\n").is_none());
        let (_, ws) = reescrever("GET http://exemplo.com/ws HTTP/1.1\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\n\r\n").unwrap();
        assert!(ws.contains("Connection: Upgrade\r\n") && !ws.contains("close"));
    }

    /// O navegador pede o próprio PC (por IP ou por nome): o proxy recusa e nem conecta.
    #[tokio::test]
    async fn recusa_destino_local_por_ip_e_por_nome() {
        let alvo = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta_alvo = alvo.local_addr().unwrap().port();
        let (porta, tarefa) = iniciar().await.unwrap();
        for pedido in [
            format!("CONNECT 127.0.0.1:{porta_alvo} HTTP/1.1\r\nHost: 127.0.0.1:{porta_alvo}\r\n\r\n"),
            format!("CONNECT localhost:{porta_alvo} HTTP/1.1\r\n\r\n"),
            format!("GET http://localhost:{porta_alvo}/ HTTP/1.1\r\nHost: localhost\r\n\r\n"),
            format!("GET http://[::1]:{porta_alvo}/ HTTP/1.1\r\n\r\n"),
            "GET http://192.168.0.1/ HTTP/1.1\r\n\r\n".to_string(),
        ] {
            let mut c = TcpStream::connect(("127.0.0.1", porta)).await.unwrap();
            c.write_all(pedido.as_bytes()).await.unwrap();
            let mut resposta = String::new();
            c.read_to_string(&mut resposta).await.unwrap();
            assert!(resposta.starts_with("HTTP/1.1 403"), "{pedido}: {resposta}");
        }
        let ninguem = tokio::time::timeout(std::time::Duration::from_millis(200), alvo.accept()).await;
        assert!(ninguem.is_err(), "o proxy conectou num destino local");
        tarefa.abort();
    }

    #[test]
    fn chrome_usa_o_proxy_ate_para_localhost() {
        let a = argumentos_do_chrome(4242);
        assert!(a.contains(&"--proxy-server=http://127.0.0.1:4242".to_string()) && a.contains(&"--proxy-bypass-list=<-loopback>".to_string()));
    }
}
