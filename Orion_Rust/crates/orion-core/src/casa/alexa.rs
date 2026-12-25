//! F22.03: skill privada da Alexa ligada ao gateway do Orion.
//!
//! Como funciona: você cria uma skill sua no console de desenvolvedor da Amazon (modelo de interação em
//! `tools/alexa/`), aponta o endpoint para o endereço do Tailscale Funnel deste computador, e o Orion
//! recebe os pedidos numa porta só em `127.0.0.1`. Nada disso liga sozinho.
//!
//! Cada pedido só é atendido se passar por tudo isto:
//! - assinatura da Amazon conferida: o certificado vem só de `https://s3.amazonaws.com/echo.api/…`, tem
//!   de valer agora, encadear numa raiz pública conhecida e ser emitido para `echo-api.amazon.com`; a
//!   assinatura `Signature-256` (RSA com SHA-256) cobre o corpo inteiro;
//! - hora do pedido a no máximo 150 s da hora do computador (não dá para repetir um pedido velho);
//! - id da skill igual ao que você configurou;
//! - conta da Alexa pareada: só a primeira que falar com o Orion depois de você tocar em "Parear" na
//!   janela, dentro de 5 minutos.
//!
//! O que a Alexa pode pedir: ligar e desligar aparelhos do Home Assistant (a mesma lista fechada da
//! F22.02, sem o modelo no meio) e, se você ligar as perguntas, uma pergunta ao Orion num turno só de
//! leitura. Aprovar nunca é por voz (REGRAS.md: voz por clique é canal do agente; aprovar nunca é por voz).

use base64::Engine;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

/// Janela da hora do pedido, como a Amazon exige.
pub const TOLERANCIA_S: f64 = 150.0;
/// Nome que o certificado precisa ter.
const NOME_DO_CERTIFICADO: &str = "echo-api.amazon.com";
/// Quanto tempo o certificado baixado fica guardado.
const CACHE_S: f64 = 3600.0;
/// Corpo máximo de um pedido da Alexa.
pub const MAX_CORPO: usize = 128 * 1024;
/// Tempo para parear a conta da Alexa depois do botão.
pub const JANELA_PAREAR_S: f64 = 300.0;

/// Confere o endereço do certificado como a Amazon manda: `https`, host `s3.amazonaws.com`, porta 443
/// (ou nenhuma) e caminho que começa em `/echo.api/` depois de normalizado.
pub fn url_do_certificado_valida(endereco: &str) -> bool {
    let Ok(u) = url::Url::parse(endereco.trim()) else { return false };
    if !u.scheme().eq_ignore_ascii_case("https") || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    if !u.host_str().is_some_and(|h| h.eq_ignore_ascii_case("s3.amazonaws.com")) {
        return false;
    }
    if u.port().is_some_and(|p| p != 443) {
        return false;
    }
    // o `Url` já normaliza `..` e `.`; o caminho tem de começar exatamente assim (com caixa)
    u.path().starts_with("/echo.api/") && !endereco.contains("/../")
}

/// Id de skill no formato da Amazon (`amzn1.ask.skill.<uuid>`).
pub fn id_de_skill_valido(id: &str) -> bool {
    id.strip_prefix("amzn1.ask.skill.").is_some_and(|r| (8..=64).contains(&r.len()) && r.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

/// Hora do pedido (ISO 8601) a no máximo 150 s de `agora`.
pub fn hora_valida(carimbo: &str, agora: f64) -> bool {
    chrono::DateTime::parse_from_rfc3339(carimbo.trim()).map(|t| (t.timestamp() as f64 - agora).abs() <= TOLERANCIA_S).unwrap_or(false)
}

/// Confere a cadeia em PEM e a assinatura do corpo. `agora` em segundos Unix.
pub fn verificar_assinatura(pem: &[u8], assinatura_b64: &str, corpo: &[u8], agora: f64) -> Result<(), String> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(pem).collect::<Result<_, _>>().map_err(|_| "certificado da Amazon ilegível")?;
    let (folha, intermediarios) = certs.split_first().ok_or("certificado da Amazon vazio")?;
    let ee = webpki::EndEntityCert::try_from(folha).map_err(|_| "certificado da Amazon inválido")?;
    let hora = UnixTime::since_unix_epoch(Duration::from_secs(agora.max(0.0) as u64));
    ee.verify_for_usage(webpki::ALL_VERIFICATION_ALGS, webpki_roots::TLS_SERVER_ROOTS, intermediarios, hora, webpki::KeyUsage::server_auth(), None, None)
        .map_err(|_| "certificado da Amazon não confere (cadeia ou validade)")?;
    let nome = ServerName::try_from(NOME_DO_CERTIFICADO).map_err(|_| "nome inválido")?;
    ee.verify_is_valid_for_subject_name(&nome).map_err(|_| "certificado não é da Alexa")?;
    let assinatura = base64::engine::general_purpose::STANDARD.decode(assinatura_b64.trim()).map_err(|_| "assinatura ilegível")?;
    ee.verify_signature(webpki::ring::RSA_PKCS1_2048_8192_SHA256, corpo, &assinatura).map_err(|_| "assinatura da Amazon não confere")?;
    Ok(())
}

/// Certificados baixados, por endereço, por uma hora.
#[derive(Default)]
pub struct Certificados {
    cache: parking_lot::Mutex<HashMap<String, (f64, Vec<u8>)>>,
}

impl Certificados {
    /// PEM do endereço (já conferido), do cache ou baixado agora (sem seguir redirecionamento).
    pub async fn obter(&self, endereco: &str, agora: f64) -> Result<Vec<u8>, String> {
        if !url_do_certificado_valida(endereco) {
            return Err("endereço do certificado recusado".into());
        }
        orion_ai::rede::exigir_url(endereco).map_err(|e| e.to_string())?; // F27.02
        if let Some((quando, pem)) = self.cache.lock().get(endereco) {
            if agora - quando < CACHE_S {
                return Ok(pem.clone());
            }
        }
        orion_ai::rede::exigir_url(endereco).map_err(|e| e.to_string())?; // F27.02
        let http = reqwest::Client::builder().timeout(Duration::from_secs(4)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_| "cliente HTTP")?;
        let r = http.get(endereco).send().await.map_err(|_| "não consegui baixar o certificado da Amazon")?;
        if !r.status().is_success() {
            return Err("a Amazon não entregou o certificado".into());
        }
        let pem = r.bytes().await.map_err(|_| "certificado incompleto")?;
        if pem.len() > 64 * 1024 {
            return Err("certificado grande demais".into());
        }
        let pem = pem.to_vec();
        let mut c = self.cache.lock();
        if c.len() > 8 {
            c.clear();
        }
        c.insert(endereco.to_string(), (agora, pem.clone()));
        Ok(pem)
    }
}

/// O que a Alexa pediu, já entendido.
#[derive(Debug, Clone, PartialEq)]
pub enum Pedido {
    Abrir,
    Ligar(String),
    Desligar(String),
    Perguntar(String),
    Ajuda,
    Parar,
    Fim,
    Desconhecido,
}

/// Campos do pedido que o gateway confere.
#[derive(Debug, Clone, PartialEq)]
pub struct Requisicao {
    pub skill: String,
    pub usuario: String,
    pub carimbo: String,
    pub pedido: Pedido,
}

fn slot(intent: &Value, nome: &str) -> String {
    intent["slots"][nome]["value"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect::<String>().trim().to_string()
}

/// Lê o JSON da Alexa. `None` quando falta o essencial.
pub fn ler(v: &Value) -> Option<Requisicao> {
    let sistema = &v["context"]["System"];
    let skill = sistema["application"]["applicationId"].as_str().or_else(|| v["session"]["application"]["applicationId"].as_str())?.to_string();
    let usuario = sistema["user"]["userId"].as_str().or_else(|| v["session"]["user"]["userId"].as_str()).unwrap_or("").to_string();
    let req = &v["request"];
    let carimbo = req["timestamp"].as_str()?.to_string();
    let intent = &req["intent"];
    let pedido = match req["type"].as_str()? {
        "LaunchRequest" => Pedido::Abrir,
        "SessionEndedRequest" => Pedido::Fim,
        "IntentRequest" => match intent["name"].as_str().unwrap_or("") {
            "LigarIntent" => Pedido::Ligar(slot(intent, "aparelho")),
            "DesligarIntent" => Pedido::Desligar(slot(intent, "aparelho")),
            "PerguntarIntent" => Pedido::Perguntar(slot(intent, "pedido")),
            "AMAZON.HelpIntent" => Pedido::Ajuda,
            "AMAZON.StopIntent" | "AMAZON.CancelIntent" | "AMAZON.NavigateHomeIntent" => Pedido::Parar,
            _ => Pedido::Desconhecido,
        },
        _ => Pedido::Desconhecido,
    };
    Some(Requisicao { skill, usuario, carimbo, pedido })
}

/// Resposta falada. `continuar` deixa a sessão aberta esperando outra frase.
pub fn resposta(texto: &str, continuar: bool) -> Value {
    let fala: String = texto.chars().filter(|c| !c.is_control() || *c == '\n').take(6000).collect();
    let mut r = json!({"version": "1.0", "response": {"outputSpeech": {"type": "PlainText", "text": fala}, "shouldEndSession": !continuar}});
    if continuar {
        r["response"]["reprompt"] = json!({"outputSpeech": {"type": "PlainText", "text": "O que você quer que eu faça?"}});
    }
    r
}

/// Resposta vazia (fim de sessão: a Alexa não aceita fala aqui).
pub fn resposta_vazia() -> Value {
    json!({"version": "1.0", "response": {}})
}

pub const AJUDA: &str = "Você pode pedir para ligar ou desligar um aparelho da casa, por exemplo: ligar a luz do escritório. Se as perguntas estiverem ligadas no Orion, também pode perguntar algo, começando com: pergunte.";

/// Tira marcação de Markdown simples para a fala soar natural.
pub fn para_fala(texto: &str) -> String {
    let mut out = String::new();
    for linha in texto.lines() {
        let l = linha.trim().trim_start_matches(['#', '>', '-', '*', '•']).trim();
        if l.is_empty() || l.starts_with("```") {
            continue;
        }
        let l = l.replace("**", "").replace('`', "").replace('_', " ");
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&l);
    }
    out.chars().take(1500).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endereco_do_certificado() {
        for ok in [
            "https://s3.amazonaws.com/echo.api/echo-api-cert.pem",
            "https://s3.amazonaws.com:443/echo.api/echo-api-cert.pem",
            "HTTPS://S3.AMAZONAWS.COM/echo.api/echo-api-cert.pem",
            "https://s3.amazonaws.com/echo.api/../echo.api/echo-api-cert.pem",
        ] {
            // o último normaliza para o mesmo caminho, mas é recusado por segurança
            assert_eq!(url_do_certificado_valida(ok), !ok.contains("/../"), "{ok}");
        }
        for ruim in [
            "http://s3.amazonaws.com/echo.api/echo-api-cert.pem",
            "https://notamazon.com/echo.api/echo-api-cert.pem",
            "https://s3.amazonaws.com/EcHo.aPi/echo-api-cert.pem",
            "https://s3.amazonaws.com/invalid.path/echo-api-cert.pem",
            "https://s3.amazonaws.com:563/echo.api/echo-api-cert.pem",
            "https://s3.amazonaws.com.evil.com/echo.api/x.pem",
            "https://u@s3.amazonaws.com/echo.api/x.pem",
            "",
        ] {
            assert!(!url_do_certificado_valida(ruim), "{ruim}");
        }
    }

    #[test]
    fn id_da_skill() {
        assert!(id_de_skill_valido("amzn1.ask.skill.1a2b3c4d-0000-1111-2222-333344445555"));
        for ruim in ["", "amzn1.ask.skill.", "amzn1.ask.skill.xyz", "amzn1.ask.account.1234abcd", "amzn1.ask.skill.1234abcd; x"] {
            assert!(!id_de_skill_valido(ruim), "{ruim}");
        }
    }

    #[test]
    fn hora_do_pedido() {
        let agora = chrono::DateTime::parse_from_rfc3339("2026-12-21T04:00:00Z").unwrap().timestamp() as f64;
        assert!(hora_valida("2026-12-21T04:00:00Z", agora));
        assert!(hora_valida("2026-12-21T04:02:29Z", agora));
        assert!(!hora_valida("2026-12-21T04:02:31Z", agora));
        assert!(!hora_valida("2026-12-21T03:57:00Z", agora));
        assert!(!hora_valida("ontem", agora));
    }

    #[test]
    fn assinatura_lixo_recusada() {
        assert!(verificar_assinatura(b"nada", "AAAA", b"{}", 0.0).is_err());
        assert!(verificar_assinatura(b"-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n", "AAAA", b"{}", 0.0).is_err());
    }

    /// Certificado verdadeiro da Alexa (público, de 2023, já vencido): a cadeia e o nome conferem na data
    /// em que valia, vencido é recusado, e uma assinatura falsa nunca passa.
    #[test]
    fn certificado_de_verdade() {
        let pem = include_bytes!("testes/echo-api-cert-12.pem");
        let valia = chrono::DateTime::parse_from_rfc3339("2023-09-01T12:00:00Z").unwrap().timestamp() as f64;
        let falsa = base64::engine::general_purpose::STANDARD.encode([7u8; 256]);
        assert_eq!(verificar_assinatura(pem, &falsa, b"{}", valia).unwrap_err(), "assinatura da Amazon não confere");
        let depois = chrono::DateTime::parse_from_rfc3339("2025-01-01T00:00:00Z").unwrap().timestamp() as f64;
        assert!(verificar_assinatura(pem, &falsa, b"{}", depois).unwrap_err().contains("cadeia ou validade"));
    }

    fn pedido(tipo: &str, intent: Value) -> Value {
        json!({
            "version": "1.0",
            "session": {"application": {"applicationId": "amzn1.ask.skill.abc"}, "user": {"userId": "amzn1.ask.account.X"}},
            "context": {"System": {"application": {"applicationId": "amzn1.ask.skill.abc"}, "user": {"userId": "amzn1.ask.account.X"}}},
            "request": {"type": tipo, "timestamp": "2026-12-21T04:00:00Z", "intent": intent}
        })
    }

    #[test]
    fn pedidos_lidos() {
        let r = ler(&pedido("IntentRequest", json!({"name": "LigarIntent", "slots": {"aparelho": {"value": "luz do escritório"}}}))).unwrap();
        assert_eq!(r.skill, "amzn1.ask.skill.abc");
        assert_eq!(r.usuario, "amzn1.ask.account.X");
        assert_eq!(r.pedido, Pedido::Ligar("luz do escritório".into()));
        assert_eq!(ler(&pedido("LaunchRequest", Value::Null)).unwrap().pedido, Pedido::Abrir);
        assert_eq!(ler(&pedido("SessionEndedRequest", Value::Null)).unwrap().pedido, Pedido::Fim);
        assert_eq!(ler(&pedido("IntentRequest", json!({"name": "AMAZON.StopIntent"}))).unwrap().pedido, Pedido::Parar);
        assert_eq!(ler(&pedido("IntentRequest", json!({"name": "PerguntarIntent", "slots": {"pedido": {"value": "minha agenda de hoje"}}}))).unwrap().pedido, Pedido::Perguntar("minha agenda de hoje".into()));
        assert_eq!(ler(&pedido("IntentRequest", json!({"name": "Outro"}))).unwrap().pedido, Pedido::Desconhecido);
        assert!(ler(&json!({"request": {"type": "LaunchRequest"}})).is_none());
    }

    #[test]
    fn respostas() {
        let r = resposta("Pronto.", false);
        assert_eq!(r["response"]["shouldEndSession"], true);
        assert!(r["response"]["reprompt"].is_null());
        let r = resposta("Oi", true);
        assert_eq!(r["response"]["shouldEndSession"], false);
        assert!(r["response"]["reprompt"].is_object());
        assert_eq!(para_fala("## Título\n- **um** item\n```\ncódigo\n```\n`x`"), "Título um item código x");
    }
}
