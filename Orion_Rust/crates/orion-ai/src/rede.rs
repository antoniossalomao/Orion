//! Modo offline (F27.02): com `ORION_OFFLINE=true`, nenhum byte sai do computador.
//!
//! A configuração desliga os recursos que usam a rede (provedores, Telegram, web, voz na nuvem,
//! sincronização do vault). Este interruptor é a segunda barreira: todo cliente que fala com fora
//! pergunta aqui antes de conectar, e só endereço deste computador (loopback) passa. Assim um recurso
//! esquecido ligado, ou um código novo que crie o próprio cliente HTTP, falha com um erro claro em vez
//! de mandar dados (REGRAS.md: toda saída de dado fica registrada; o offline garante que não há saída).

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};

static OFFLINE: AtomicBool = AtomicBool::new(false);

/// Liga ou desliga o modo offline para o processo inteiro.
pub fn set_offline(ligado: bool) {
    OFFLINE.store(ligado, Ordering::SeqCst);
}

pub fn offline() -> bool {
    OFFLINE.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("modo offline: {0} não sai do computador")]
pub struct Offline(pub String);

/// `localhost`, `127.0.0.0/8`, `::1` e o IPv4 de loopback mapeado em IPv6. Nome que não é
/// `localhost` não conta: resolver o nome já seria uma consulta de DNS para fora.
pub fn host_local(host: &str) -> bool {
    let h = host.trim().trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") {
        return true;
    }
    match h.parse::<IpAddr>() {
        Ok(IpAddr::V4(v)) => v.is_loopback(),
        Ok(IpAddr::V6(v)) => v.is_loopback() || v.to_ipv4_mapped().is_some_and(|m| m.is_loopback()),
        Err(_) => false,
    }
}

/// `Ok` se a URL pode ser usada agora: fora do modo offline, sempre; nele, só esquema local
/// (`embedded://`, `file://`) ou host de loopback.
pub fn exigir_url(url: &str) -> Result<(), Offline> {
    if !offline() {
        return Ok(());
    }
    let Ok(u) = url::Url::parse(url.trim()) else {
        return Err(Offline(format!("endereço {url:?}")));
    };
    match u.scheme() {
        "embedded" | "file" => Ok(()),
        _ if u.host_str().is_some_and(host_local) => Ok(()),
        _ => Err(Offline(u.host_str().map(|h| format!("o acesso a {h}")).unwrap_or_else(|| "o endereço".into()))),
    }
}

/// `Ok` fora do modo offline. Para o que sai do computador sem URL conhecida aqui (CLI da assinatura,
/// processo filho, servidor MCP): no modo offline, nem começa.
pub fn exigir_online(o_que: &str) -> Result<(), Offline> {
    if offline() {
        Err(Offline(o_que.to_string()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_loopback_e_local() {
        for h in ["localhost", "127.0.0.1", "127.1.2.3", "::1", "[::1]", "::ffff:127.0.0.1", "LOCALHOST", "app.localhost"] {
            assert!(host_local(h), "{h}");
        }
        for h in ["0.0.0.0", "192.168.0.1", "10.0.0.1", "example.com", "localhost.example.com", "1.1.1.1", "::", "fe80::1"] {
            assert!(!host_local(h), "{h}");
        }
    }
}
