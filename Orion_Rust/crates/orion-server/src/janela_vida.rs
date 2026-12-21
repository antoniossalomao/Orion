//! Página Vida da janela Dioxus (F23): finanças com extratos, agenda do Google, preços e diário. A janela só
//! mostra e pede; o núcleo decide, lê e grava.
//!
//! - `vida_financas {ano,mes}` → `{resumo,contas,lancamentos}`.
//! - `vida_extrato_escolher` → abre o seletor nativo, lê o arquivo (até 5 MB) e devolve a prévia; cancelado: `null`.
//! - `vida_extrato_lancar {conta,linhas,confirmado}` → `{lancadas,conciliadas,puladas,aprendidas}`.
//! - `vida_precos`, `vida_preco_criar {item,url,consulta,alvo_reais}`, `vida_preco_remover {id}`,
//!   `vida_preco_verificar {id}`, `vida_preco_ligar {id,on}`.
//! - `vida_diario {dia}`, `vida_diario_salvar {dia,texto,capsula_dias}`, `vida_diario_apagar {dia}`.
//! - `vida_agenda`, `vida_agenda_configurar {client_id,client_secret}`, `vida_agenda_conectar` (abre o login do
//!   Google no navegador), `vida_agenda_desconectar`, `vida_agenda_sincronizar`, `vida_agenda_pausar {pausado}`,
//!   `vida_agenda_criar {titulo,inicio,fim,local,descricao}`.
//!
//! REGRAS.md: dado financeiro nunca vai à nuvem: o extrato vai do disco ao núcleo local, nunca a provedor.
use crate::janela::{s, Janela};
use serde_json::{json, Value};

/// Id numérico que vem da janela.
fn id_de(arg: &Value) -> Result<i64, String> {
    arg["id"].as_i64().filter(|i| *i > 0).ok_or_else(|| "Item inválido: abra a página de novo.".to_string())
}

/// Dia AAAA-MM-DD (ou vazio, que o núcleo lê como hoje).
fn dia_de(arg: &Value) -> Result<String, String> {
    let d = s(arg, "dia").trim();
    if d.is_empty() || (d.len() == 10 && d.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })) {
        Ok(d.to_string())
    } else {
        Err("Dia inválido.".into())
    }
}

/// Só o login do Google é aberto no navegador a partir daqui.
pub fn login_google(url: &str) -> bool {
    url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?") && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn ler_extrato(path: &std::path::Path) -> Result<(String, Vec<u8>), String> {
    use std::io::Read;
    let nome = path.file_name().ok_or("Nome de arquivo inválido")?.to_string_lossy().to_string();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "ofx" | "csv" | "txt") {
        return Err("Use um extrato OFX ou CSV.".into());
    }
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Escolha um arquivo".into());
    }
    let limite = orion_core::extratos::MAX_BYTES;
    let mut bytes = vec![];
    f.take(limite as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > limite {
        return Err(format!("Arquivo vazio ou maior que {} MB", limite / (1024 * 1024)));
    }
    Ok((nome, bytes))
}

impl Janela {
    pub(crate) async fn vida_op(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "vida_financas" => {
                let (a, m) = (arg["ano"].as_i64().unwrap_or(0), arg["mes"].as_i64().unwrap_or(0));
                if (2000..=2100).contains(&a) && (1..=12).contains(&m) {
                    self.api.get(&format!("/financas/visao?ano={a}&mes={m}")).await
                } else {
                    self.api.get("/financas/visao").await
                }
            }
            "vida_extrato_escolher" => {
                let lido = tokio::task::spawn_blocking(|| -> Result<Option<(String, Vec<u8>)>, String> {
                    let Some(path) = orion_client::onboarding::choose(orion_client::onboarding::Field::Statement)? else { return Ok(None) };
                    ler_extrato(std::path::Path::new(&path)).map(Some)
                })
                .await
                .map_err(|e| e.to_string());
                match lido {
                    Ok(Ok(Some((nome, bytes)))) => {
                        use base64::Engine;
                        let b = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        // com o modelo local, categorizar centenas de linhas leva tempo
                        self.api.post_long("/financas/extratos/previa", json!({"nome": nome, "base64": b})).await
                    }
                    Ok(Ok(None)) => Ok(Value::Null),
                    Ok(Err(e)) | Err(e) => Err(e),
                }
            }
            "vida_extrato_lancar" => {
                let corpo = json!({"conta": s(arg, "conta"), "linhas": arg["linhas"].clone(), "confirmado": arg["confirmado"].as_bool().unwrap_or(false)});
                self.api.post("/financas/extratos/lancar", corpo).await
            }
            "vida_precos" => self.api.get("/precos").await,
            "vida_preco_criar" => {
                let mut corpo = json!({"item": s(arg, "item").trim(), "url": s(arg, "url").trim(), "consulta": s(arg, "consulta").trim()});
                if let Some(a) = arg["alvo_reais"].as_f64().filter(|a| *a > 0.0) {
                    corpo["alvo_reais"] = json!(a);
                }
                self.api.post("/precos", corpo).await
            }
            "vida_preco_remover" => match id_de(arg) {
                Ok(id) => self.api.delete(&format!("/precos/{id}")).await,
                Err(e) => Err(e),
            },
            "vida_preco_verificar" => match id_de(arg) {
                Ok(id) => self.api.post_long(&format!("/precos/{id}/verificar"), json!({})).await,
                Err(e) => Err(e),
            },
            "vida_preco_ligar" => match id_de(arg) {
                Ok(id) => self.api.post(&format!("/precos/{id}/ligar"), json!({"on": arg["on"].as_bool().unwrap_or(true)})).await,
                Err(e) => Err(e),
            },
            "vida_diario" => match dia_de(arg) {
                Ok(d) if d.is_empty() => self.api.get("/diario").await,
                Ok(d) => self.api.get(&format!("/diario?dia={d}")).await,
                Err(e) => Err(e),
            },
            "vida_diario_salvar" => match dia_de(arg) {
                Ok(d) => {
                    let mut corpo = json!({"texto": s(arg, "texto")});
                    if !d.is_empty() {
                        corpo["dia"] = json!(d);
                    }
                    if let Some(n) = arg["capsula_dias"].as_i64().filter(|n| *n > 0) {
                        corpo["capsula_dias"] = json!(n);
                    }
                    self.api.post_long("/diario", corpo).await
                }
                Err(e) => Err(e),
            },
            "vida_diario_apagar" => match dia_de(arg) {
                Ok(d) if !d.is_empty() => self.api.delete(&format!("/diario/{d}")).await,
                Ok(_) => Err("Dia inválido.".into()),
                Err(e) => Err(e),
            },
            "vida_agenda" => self.api.get("/agenda-google").await,
            "vida_agenda_configurar" => self.api.post("/agenda-google/configurar", json!({"client_id": s(arg, "client_id").trim(), "client_secret": s(arg, "client_secret").trim()})).await,
            "vida_agenda_conectar" => match self.api.post("/agenda-google/conectar", json!({})).await {
                Ok(v) => {
                    let url = s(&v, "url");
                    if login_google(url) {
                        let _ = crate::janela_extras::webbrowser_open(url);
                        Ok(json!({"aberto": true}))
                    } else {
                        Err("Endereço de login inesperado.".into())
                    }
                }
                Err(e) => Err(e),
            },
            "vida_agenda_desconectar" => self.api.post("/agenda-google/desconectar", json!({})).await,
            "vida_agenda_sincronizar" => self.api.post_long("/agenda-google/sincronizar", json!({})).await,
            "vida_agenda_pausar" => self.api.post("/agenda-google/pausar", json!({"pausado": arg["pausado"].as_bool().unwrap_or(true)})).await,
            "vida_agenda_criar" => {
                let corpo = json!({"titulo": s(arg, "titulo"), "inicio": s(arg, "inicio"), "fim": s(arg, "fim"), "local": s(arg, "local"), "descricao": s(arg, "descricao")});
                self.api.post_long("/agenda-google/eventos", corpo).await
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_abre_o_login_do_google() {
        assert!(login_google("https://accounts.google.com/o/oauth2/v2/auth?client_id=x"));
        assert!(!login_google("https://evil.example/?x=https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(!login_google("http://accounts.google.com/o/oauth2/v2/auth?x"));
    }

    #[test]
    fn dia_e_id() {
        assert_eq!(dia_de(&json!({"dia": "2026-12-21"})).unwrap(), "2026-12-21");
        assert_eq!(dia_de(&json!({})).unwrap(), "");
        assert!(dia_de(&json!({"dia": "../x"})).is_err());
        assert!(id_de(&json!({"id": 0})).is_err());
        assert_eq!(id_de(&json!({"id": 7})).unwrap(), 7);
    }
}
