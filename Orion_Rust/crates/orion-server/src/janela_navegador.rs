//! F19.07: Configurações › Memória e fontes › Extensão do navegador. Mostra se a ponte escuta, gera o
//! código de pareamento (copiado para a área de transferência, nunca mostrado nem guardado aqui) e
//! desfaz o pareamento. O interruptor é `browser_bridge`, nas preferências do núcleo.
use crate::janela::s;
use orion_client::net::Api;
use serde_json::{json, Map, Value};

/// Linhas de estado da ponte (`nav.estado`) e o valor do interruptor (`nav.ponte`).
pub async fn valores(api: &Api, saved: &Value, v: &mut Map<String, Value>) {
    v.insert("nav.ponte".into(), json!(saved["browser_bridge"].as_bool().unwrap_or(false)));
    if let Ok(e) = api.get("/ponte-navegador").await {
        v.insert("nav.estado".into(), linhas(&e));
    }
}

fn hora(ts: f64) -> String {
    orion_core::util::local(ts).format("%d/%m %H:%M").to_string()
}

/// O que a seção mostra a partir de `GET /ponte-navegador`.
pub fn linhas(e: &Value) -> Value {
    if !e["ligada"].as_bool().unwrap_or(false) {
        return json!([]);
    }
    let porta = e["porta"].as_u64().unwrap_or(0);
    let mut out = vec![];
    if e["escutando"].as_bool().unwrap_or(false) {
        out.push(json!({"title": "Ponte", "desc": format!("Escutando em 127.0.0.1:{porta}, só neste computador"), "badge": "ligada", "tone": "ok"}));
    } else {
        let desc = Some(s(e, "erro")).filter(|m| !m.is_empty()).unwrap_or("Ainda subindo. Reabra esta página em alguns segundos.");
        out.push(json!({"title": "Ponte", "desc": desc, "badge": "parada", "tone": "warn"}));
    }
    if !e["vault"].as_bool().unwrap_or(false) {
        out.push(json!({"title": "Vault", "desc": "Defina a pasta do vault para as capturas terem onde ficar", "badge": "sem vault", "tone": "warn"}));
    }
    if let Some(t) = e["ultima"].as_f64() {
        let n = e["capturas"].as_u64().unwrap_or(0);
        out.push(json!({"title": "Última captura", "desc": format!("{n} desde que o Orion abriu"), "badge": hora(t), "tone": "plain"}));
    }
    Value::Array(out)
}

/// `nav.parear` e `nav.desparear`; `None` para as outras ações.
pub async fn acao(api: &Api, name: &str) -> Option<Result<Value, String>> {
    match name {
        "nav.parear" => Some(parear(api).await),
        "nav.desparear" => Some(api.post("/ponte-navegador/desparear", json!({})).await.map(|_| json!({"toast": "Extensão despareada: o código antigo não vale mais."}))),
        _ => None,
    }
}

async fn parear(api: &Api) -> Result<Value, String> {
    let r = api.post("/ponte-navegador/parear", json!({})).await?;
    let codigo = zeroize::Zeroizing::new(s(&r, "codigo").to_string());
    if codigo.is_empty() {
        return Err("O Orion não devolveu o código.".into());
    }
    let porta = r["porta"].as_u64().unwrap_or(0);
    let copia = codigo.clone();
    let copiado = tokio::task::spawn_blocking(move || arboard::Clipboard::new().and_then(|mut c| c.set_text(copia.as_str())))
        .await
        .map_err(|e| e.to_string())?;
    match copiado {
        Ok(()) => Ok(json!({"toast": format!("Código copiado. Cole nas opções da extensão (porta {porta}). O código anterior deixou de valer.")})),
        Err(_) => Err("Gerei o código, mas não consegui copiá-lo. Tente de novo.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desligada_nao_mostra_nada() {
        assert_eq!(linhas(&json!({"ligada": false, "escutando": true})), json!([]));
    }

    #[test]
    fn ligada_mostra_porta_e_avisa_sem_vault() {
        let l = linhas(&json!({"ligada": true, "escutando": true, "porta": 47823, "vault": false}));
        let l = l.as_array().unwrap();
        assert!(s(&l[0], "desc").contains("127.0.0.1:47823"));
        assert_eq!(s(&l[1], "badge"), "sem vault");
    }

    #[test]
    fn porta_ocupada_aparece() {
        let l = linhas(&json!({"ligada": true, "escutando": false, "porta": 47823, "vault": true, "erro": "A porta 47823 está ocupada."}));
        assert_eq!(s(&l[0], "badge"), "parada");
        assert!(s(&l[0], "desc").contains("ocupada"));
    }
}
