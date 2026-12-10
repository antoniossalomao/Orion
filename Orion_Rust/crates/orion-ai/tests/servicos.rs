//! Serviços de nuvem por papel (embeddings, rerank, imagem, transcrição, voz) contra um servidor
//! local de mentira. Nenhuma chave real: `CHAVE-SECRETA` só prova que ela vai em cabeçalho e
//! nunca aparece em erro.

use orion_ai::provedores::{parse_provedores, REMOVIDOS};
use orion_ai::servicos::*;
use orion_store::{Embedder, Reranker};
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

const CHAVE: &str = "CHAVE-SECRETA";

/// Atende uma resposta por conexão, na ordem; devolve a "cabeça + corpo" de cada pedido recebido.
fn servidor(respostas: Vec<(u16, &'static str, Vec<u8>)>) -> (String, Receiver<String>) {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", ouvinte.local_addr().unwrap());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for (status, tipo, corpo) in respostas {
            let Ok((mut c, _)) = ouvinte.accept() else { return };
            let mut buf = vec![];
            let mut tmp = [0u8; 4096];
            loop {
                let n = c.read(&mut tmp).unwrap_or(0);
                buf.extend_from_slice(&tmp[..n]);
                let texto = String::from_utf8_lossy(&buf).to_string();
                if let Some(i) = texto.find("\r\n\r\n") {
                    let tam = texto[..i].to_lowercase().split("content-length:").nth(1).and_then(|r| r.lines().next()).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                    if buf.len() >= i + 4 + tam {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
            let cab = format!("HTTP/1.1 {status} X\r\ncontent-type: {tipo}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", corpo.len());
            let _ = c.write_all(cab.as_bytes());
            let _ = c.write_all(&corpo);
        }
    });
    (url, rx)
}

fn json_ok(v: serde_json::Value) -> (u16, &'static str, Vec<u8>) {
    (200, "application/json", v.to_string().into_bytes())
}

fn vetor(dim: usize) -> Vec<f32> {
    vec![0.5; dim]
}

#[test]
fn embeddings_de_cada_servico_usam_o_formato_certo() {
    for (motor, resp, esperado) in [
        (Motor::Jina, json!({"data": [{"embedding": vetor(64)}]}), ["/embeddings", "retrieval.query", "\"dimensions\":64"]),
        (Motor::Voyage, json!({"data": [{"embedding": vetor(64)}]}), ["/embeddings", "\"input_type\":\"query\"", "output_dimension"]),
        (Motor::Cohere, json!({"embeddings": {"float": [vetor(64)]}}), ["/embed", "search_query", "output_dimension"]),
    ] {
        let (url, rx) = servidor(vec![json_ok(resp)]);
        let e = RemoteEmbedder::new(motor, CHAVE, "", 64).unwrap().com_base(&url, 0, 0.0);
        let v = e.embed_query("oi").unwrap();
        assert_eq!(v.len(), 64);
        let pedido = rx.recv().unwrap();
        for trecho in esperado {
            assert!(pedido.contains(trecho), "{motor:?}: falta {trecho} em {pedido}");
        }
        assert!(pedido.to_lowercase().contains(&format!("authorization: bearer {}", CHAVE.to_lowercase())), "chave vai em cabeçalho");
        assert!(!pedido.lines().next().unwrap().contains(CHAVE), "chave nunca na URL");
    }
}

#[test]
fn embeddings_recusam_dimensao_errada_e_nao_vazam_a_chave() {
    let (url, _rx) = servidor(vec![json_ok(json!({"data": [{"embedding": vetor(10)}]}))]);
    let e = RemoteEmbedder::new(Motor::Jina, CHAVE, "", 64).unwrap().com_base(&url, 0, 0.0);
    assert!(e.embed(&["a".into()]).unwrap_err().to_string().contains("dimensões"));
    let (url, _rx) = servidor(vec![(401, "application/json", b"{\"erro\":\"x\"}".to_vec())]);
    let e = RemoteEmbedder::new(Motor::Voyage, CHAVE, "", 64).unwrap().com_base(&url, 0, 0.0);
    let msg = e.embed(&["a".into()]).unwrap_err().to_string();
    assert!(msg.contains("401") && !msg.contains(CHAVE) && !msg.contains("127.0.0.1"), "{msg}");
    assert!(RemoteEmbedder::new(Motor::Cohere, "", "", 64).is_err());
}

#[test]
fn rerank_devolve_notas_na_ordem_de_entrada() {
    for (motor, chave_resp) in [(Motor::Jina, "results"), (Motor::Voyage, "data"), (Motor::Cohere, "results")] {
        let (url, rx) = servidor(vec![json_ok(json!({chave_resp: [{"index": 1, "relevance_score": 0.9}, {"index": 0, "relevance_score": 0.2}]}))]);
        let r = RemoteReranker::new(motor, CHAVE, "").unwrap().com_base(&url);
        let notas = r.score("pergunta", &["a".into(), "b".into()]).unwrap();
        assert_eq!(notas, vec![0.2, 0.9]);
        let pedido = rx.recv().unwrap();
        assert!(pedido.contains("/rerank") && pedido.contains(if motor == Motor::Voyage { "top_k" } else { "top_n" }));
    }
    let r = RemoteReranker::new(Motor::Jina, CHAVE, "").unwrap();
    assert!(r.score("q", &[]).unwrap().is_empty());
}

#[test]
fn imagem_stability_e_pollinations() {
    let png = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
    let (url, rx) = servidor(vec![(200, "image/png", png.clone())]);
    let img = gerar_imagem("stability", CHAVE, "um gato", Some(&url)).unwrap();
    assert_eq!((img.bytes.clone(), img.mime.as_str()), (png.clone(), "image/png"));
    let pedido = rx.recv().unwrap();
    assert!(pedido.contains("/v2beta/stable-image/generate/core") && pedido.contains("name=\"prompt\"") && pedido.to_lowercase().contains("accept: image/*"));
    assert!(!pedido.lines().next().unwrap().contains(CHAVE));

    let (url, rx) = servidor(vec![(200, "image/jpeg", vec![0xFF, 0xD8, 0xFF, 1])]);
    let img = gerar_imagem("pollinations", CHAVE, "gato & cão", Some(&url)).unwrap();
    assert_eq!(img.mime, "image/jpeg");
    let linha = rx.recv().unwrap();
    let linha = linha.lines().next().unwrap().to_string();
    assert!(linha.starts_with("GET /image/gato%20&%20c") && !linha.contains(CHAVE), "{linha}");
    assert!(gerar_imagem("outro", CHAVE, "x", None).is_err());
}

#[test]
fn transcricao_deepgram() {
    let (url, rx) = servidor(vec![json_ok(json!({"results": {"channels": [{"alternatives": [{"transcript": " olá Orion "}]}]}}))]);
    assert_eq!(transcrever("deepgram", CHAVE, "", b"audio", "a.wav", "audio/wav", Some(&url)).unwrap(), "olá Orion");
    let pedido = rx.recv().unwrap();
    assert!(pedido.contains("model=nova-3") && pedido.contains("language=pt-BR") && pedido.contains(&format!("authorization: Token {CHAVE}")) || pedido.to_lowercase().contains(&format!("authorization: token {}", CHAVE.to_lowercase())));
}

#[test]
fn transcricao_assemblyai_envia_cria_e_espera() {
    let (url, rx) = servidor(vec![
        json_ok(json!({"upload_url": "https://cdn/x"})),
        json_ok(json!({"id": "t1"})),
        json_ok(json!({"status": "processing"})),
        json_ok(json!({"status": "completed", "text": "bom dia"})),
    ]);
    assert_eq!(transcrever("assemblyai", CHAVE, "", b"audio", "a.wav", "audio/wav", Some(&url)).unwrap(), "bom dia");
    let ped: Vec<String> = rx.try_iter().collect();
    assert!(ped[0].contains("POST /v2/upload") && ped[1].contains("POST /v2/transcript") && ped[1].contains("\"language_code\":\"pt\"") && ped[3].contains("GET /v2/transcript/t1"));
    assert!(ped.iter().all(|p| p.to_lowercase().contains(&format!("authorization: {}", CHAVE.to_lowercase()))));
}

#[test]
fn transcricao_assemblyai_falha_sem_vazar_chave() {
    let (url, _rx) = servidor(vec![json_ok(json!({"upload_url": "u"})), json_ok(json!({"id": "t"})), json_ok(json!({"status": "error"}))]);
    let e = transcrever("assemblyai", CHAVE, "", b"a", "a.wav", "audio/wav", Some(&url)).unwrap_err();
    assert!(e.contains("falhou") && !e.contains(CHAVE));
}

#[test]
fn transcricao_gladia_e_elevenlabs() {
    let (url, rx) = servidor(vec![
        json_ok(json!({"audio_url": "https://cdn/g"})),
        json_ok(json!({"id": "g1"})),
        json_ok(json!({"status": "done", "result": {"transcription": {"full_transcript": "tudo certo"}}})),
    ]);
    assert_eq!(transcrever("gladia", CHAVE, "", b"audio", "a.wav", "audio/wav", Some(&url)).unwrap(), "tudo certo");
    let ped: Vec<String> = rx.try_iter().collect();
    assert!(ped[0].contains("POST /v2/upload") && ped[1].contains("POST /v2/pre-recorded") && ped[2].contains("GET /v2/pre-recorded/g1"));
    assert!(ped.iter().all(|p| p.to_lowercase().contains(&format!("x-gladia-key: {}", CHAVE.to_lowercase()))));

    let (url, rx) = servidor(vec![json_ok(json!({"text": "oi"}))]);
    assert_eq!(transcrever("elevenlabs", CHAVE, "", b"audio", "a.wav", "audio/wav", Some(&url)).unwrap(), "oi");
    let pedido = rx.recv().unwrap();
    assert!(pedido.contains("/v1/speech-to-text") && pedido.to_lowercase().contains("xi-api-key"));
    assert!(transcrever("nada", CHAVE, "", b"a", "a", "a", None).is_err());
}

#[test]
fn voz_do_elevenlabs_devolve_pcm_e_valida_a_voz() {
    let (url, rx) = servidor(vec![(200, "audio/pcm", vec![1, 2, 3, 4])]);
    assert_eq!(elevenlabs_falar(CHAVE, "pNInz6obpgDQGcFmaJgB", ELEVENLABS_MODELO, "olá", Some(&url)).unwrap(), vec![1, 2, 3, 4]);
    let linha = rx.recv().unwrap();
    assert!(linha.starts_with("POST /v1/text-to-speech/pNInz6obpgDQGcFmaJgB?output_format=pcm_24000"), "{linha}");
    assert!(elevenlabs_falar(CHAVE, "../x", ELEVENLABS_MODELO, "oi", Some(&url)).is_err(), "ID de voz não vira caminho");
}

#[test]
fn transcriber_com_servico_usa_o_motor_e_recusa_desconhecido() {
    assert!(orion_ai::transcribe::Transcriber::servico("deepgram", CHAVE, "").unwrap().has_remote());
    assert!(orion_ai::transcribe::Transcriber::servico("desconhecido", CHAVE, "").is_err());
    assert!(orion_ai::transcribe::Transcriber::servico("gladia", "", "").is_err());
}

#[test]
fn provedores_removidos_do_catalogo_sao_ignorados() {
    let j = json!([{"id": "cerebras", "padrao": "m"}, {"id": "mistral", "padrao": "m"}, {"id": "groq", "padrao": "m"}]).to_string();
    let l = parse_provedores(&j).unwrap();
    assert_eq!(l.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["groq"]);
    assert!(REMOVIDOS.contains(&"github"));
    // com 'url' própria o item continua valendo
    let l = parse_provedores(&json!([{"id": "cerebras", "url": "https://x.example/v1", "padrao": "m"}]).to_string()).unwrap();
    assert_eq!(l.len(), 1);
}

#[test]
fn todo_provedor_do_catalogo_tem_modelo_padrao_e_url_https() {
    for (id, c) in orion_ai::provedores::CATALOGO {
        assert!(orion_ai::provedores::defaults(id).is_some(), "{id} sem modelo padrão");
        assert!(c.base_url.starts_with("https://") || c.base_url.starts_with('{'), "{id}: {}", c.base_url);
    }
}
