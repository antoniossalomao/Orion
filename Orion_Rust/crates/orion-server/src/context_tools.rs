//! O Orion como servidor de contexto de Claude Code, Cursor e Zed (F19.06): a parte comum da linha de comando
//! (`orion mcp-servidor conectar`) e da tela Configurações › Conectores e extensões.
//!
//! Pela tela, o token só sai daqui para o cofre do sistema. Sem cofre, a credencial é revogada e a tela manda
//! usar a linha de comando (REGRAS.md: segredo nunca aparece em log, prompt nem saída).

use crate::estado::Estado;
use crate::http::*;
use crate::janela::s;
use axum::extract::{Path, State};
use axum::Json;
use orion_client::net::Api;
use orion_core::export_credentials::PERMISSOES;
use orion_core::mcp_contexto::{self, Conexao, Ferramenta};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// Pasta do usuário e pasta de configuração do sistema, para achar o arquivo da ferramenta.
pub fn user_dirs() -> (PathBuf, PathBuf) {
    let home = orion_core::util::home();
    let config = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    (home, config)
}

/// Guarda o token no cofre. Só conta se der para ler de volta: sem cofre de verdade, o keyring aceita e esquece.
pub fn store_token(c: &Conexao) -> bool {
    let key = c.ferramenta.segredo();
    orion_ai::secrets::set_secret(&key, &c.token).is_ok() && orion_ai::secrets::get_secret(&key).as_deref() == Some(c.token.as_str())
}

fn config_target(f: Ferramenta) -> Option<(PathBuf, &'static str)> {
    let (home, config) = user_dirs();
    Some((f.arquivo_config(&home, &config)?, f.chave_raiz()?))
}

/// Tira a entrada `orion` do arquivo da ferramenta. `None`: a ferramenta não tem arquivo que o Orion edite.
pub fn remove_config(f: Ferramenta) -> Option<Result<Option<PathBuf>, String>> {
    let (file, root) = config_target(f)?;
    Some(mcp_contexto::remover_config(&file, root).map(|removed| removed.then_some(file)))
}

fn tool(slug: &str) -> ApiResult<Ferramenta> {
    Ferramenta::TODAS.into_iter().find(|f| f.slug() == slug).ok_or_else(|| ApiError::new(404, "ferramenta desconhecida"))
}

/// `GET /mcp-export/tools`: as três ferramentas e o que cada uma pode ler hoje. Nunca o token.
pub async fn list(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let now = st.memory.now();
    let all = mcp_contexto::conexoes(&st.export_credentials).map_err(|e| ApiError::new(500, e))?;
    let rows: Vec<Value> = Ferramenta::TODAS
        .iter()
        .map(|f| {
            let active = all.iter().find(|c| c["name"] == json!(f.credencial()) && c["revoked"] == json!(0) && c["expires_at"].as_f64().unwrap_or(0.0) > now);
            json!({"id": f.slug(), "name": f.nome(), "connected": active.is_some(), "permissions": active.map(|c| c["permissions"].clone()), "expires_at": active.map(|c| c["expires_at"].clone()), "config": config_target(*f).map(|(p, _)| p.to_string_lossy().into_owned())})
        })
        .collect();
    Ok(Json(json!(rows)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connect {
    permissions: Vec<String>,
    /// Gravar a entrada `orion` no arquivo da ferramenta (Cursor e Zed), com cópia do anterior.
    #[serde(default)]
    write_config: bool,
}

/// `POST /mcp-export/tools/:id/connect`: credencial nova (a anterior deixa de valer) com o token no cofre.
pub async fn connect(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(b): Json<Connect>) -> ApiResult<Json<Value>> {
    let f = tool(&id)?;
    if b.permissions.is_empty() || b.permissions.iter().any(|p| !PERMISSOES.contains(&p.as_str())) {
        return erro(422, "permissão inválida");
    }
    let c = mcp_contexto::conectar(&st.export_credentials, f, None, &b.permissions, mcp_contexto::DIAS_PADRAO).map_err(|e| ApiError::new(409, e))?;
    if !store_token(&c) {
        let _ = st.export_credentials.revogar(&c.id);
        return erro(503, format!("O cofre do sistema não respondeu e nada foi conectado. Pela linha de comando: orion mcp-servidor conectar {}", f.slug()));
    }
    let env = mcp_contexto::ambiente(f, None);
    let exe = std::env::current_exe().map_err(|e| ApiError::new(500, e.to_string()))?;
    let mut out = json!({"name": f.nome(), "expires_at": c.expira_em});
    match config_target(f) {
        None => out["command"] = json!(mcp_contexto::comando_claude(&exe, &env)),
        Some((file, root)) => {
            let written = b.write_config.then(|| mcp_contexto::mesclar_config(&file, root, &mcp_contexto::entrada(&exe, &env)));
            match written {
                Some(Ok(_)) => out["written"] = json!(file.to_string_lossy()),
                other => {
                    // o trecho não leva segredo: só o nome da ferramenta
                    let snippet = mcp_contexto::trecho(f, &exe, &env).unwrap_or(Value::Null);
                    out["snippet"] = json!(serde_json::to_string_pretty(&snippet).unwrap_or_default());
                    out["file"] = json!(file.to_string_lossy());
                    if let Some(Err(e)) = other {
                        out["write_error"] = json!(e);
                    }
                }
            }
        }
    }
    Ok(Json(out))
}

/// `POST /mcp-export/tools/:id/disconnect`: revoga, apaga o token do cofre e tira a entrada do arquivo.
pub async fn disconnect(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let f = tool(&id)?;
    mcp_contexto::desconectar(&st.export_credentials, f).map_err(|e| ApiError::new(500, e))?;
    let _ = orion_ai::secrets::delete_secret(&f.segredo());
    let config = match remove_config(f) {
        None => "manual",
        Some(Ok(Some(_))) => "removed",
        Some(Ok(None)) => "absent",
        Some(Err(_)) => "failed",
    };
    Ok(Json(json!({"name": f.nome(), "config": config})))
}

// ── tela ──────────────────────────────────────────────────────────────────

/// O que cada permissão deixa ler, como o diálogo mostra. As duas primeiras são o padrão da linha de comando.
const PERMISSIONS: [(&str, &str, &str); 4] = [
    ("search", "Buscar na memória", "Trechos das conversas, notas e documentos que combinam com a busca. O que a ferramenta lê vai ao modelo dela."),
    ("facts", "Ler os fatos", "O que o Orion guardou sobre você e os seus projetos."),
    ("sources", "Ler documentos", "O texto dos documentos e notas que o Orion indexou, trecho a trecho."),
    ("artifacts", "Abrir resultados", "Arquivos e relatórios que o Orion gerou."),
];
const WRITE_CONFIG: &str = "write_config";

fn date(ts: &Value) -> String {
    ts.as_f64().and_then(|t| chrono::DateTime::from_timestamp(t as i64, 0)).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y").to_string()).unwrap_or_default()
}

fn permission_name(key: &str) -> &'static str {
    match key {
        "search" => "busca",
        "facts" => "fatos",
        "sources" => "documentos",
        "artifacts" => "resultados",
        _ => "outra",
    }
}

/// `/mcp-export/tools` → interruptores: ligado é credencial valendo agora.
pub fn rows(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|t| {
                let on = t["connected"] == json!(true);
                let desc = if on {
                    let p: Vec<&str> = t["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str).map(permission_name).collect();
                    format!("Só leitura: {}. Vale até {}", p.join(", "), date(&t["expires_at"]))
                } else {
                    "Desconectado".to_string()
                };
                json!({"id": t["id"], "title": t["name"], "desc": desc, "on": on})
            })
            .collect(),
    )
}

/// O diálogo que mostra o que a ferramenta vai poder ler antes de conectar.
fn review(t: &Value) -> Value {
    let mut permissions: Vec<Value> = PERMISSIONS.iter().map(|(k, title, desc)| json!({"key": k, "title": title, "desc": desc, "on": false})).collect();
    if let Some(file) = t["config"].as_str() {
        permissions.push(json!({"key": WRITE_CONFIG, "title": "Gravar na configuração da ferramenta", "desc": format!("Põe a entrada \"orion\" em {file}, sem mexer no resto, e guarda uma cópia do arquivo antes. Desmarcado, o trecho vai para a área de transferência."), "on": false}));
    }
    json!({
        "title": format!("O que o {} pode ler", s(t, "name")),
        "note": "Só leitura, com registro na auditoria. Vale por 30 dias, com o Orion aberto. O token fica no cofre do sistema.",
        "then": "ctx.grant", "id": t["id"], "ok": "Conectar", "permissions": permissions,
    })
}

async fn with_list(api: &Api, mut reply: Value) -> Value {
    if let Ok(l) = api.get("/mcp-export/tools").await {
        reply["values"] = json!({"ctx.lista": rows(&l)});
    }
    reply
}

async fn find(api: &Api, id: &str) -> Result<Value, String> {
    let l = api.get("/mcp-export/tools").await?;
    l.as_array().and_then(|a| a.iter().find(|t| s(t, "id") == id)).cloned().ok_or_else(|| "Ferramenta desconhecida.".to_string())
}

pub async fn action(api: &Api, name: &str, arg: &Value) -> Option<Result<Value, String>> {
    Some(match name {
        "ctx.set" => toggle(api, s(arg, "id"), arg["on"].as_bool().unwrap_or(false)).await,
        "ctx.grant" => grant(api, arg).await,
        _ => return None,
    })
}

async fn toggle(api: &Api, id: &str, on: bool) -> Result<Value, String> {
    let t = find(api, id).await?;
    if on {
        // o interruptor só fica ligado depois do diálogo
        return Ok(with_list(api, json!({"review": review(&t)})).await);
    }
    let r = api.post(&format!("/mcp-export/tools/{}/disconnect", s(&t, "id")), json!({})).await?;
    let extra = match s(&r, "config") {
        "manual" => " Para tirar a entrada: claude mcp remove --scope user orion",
        "failed" => " Não consegui mexer no arquivo dela: tire a entrada \"orion\" à mão.",
        _ => "",
    };
    Ok(with_list(api, json!({"toast": format!("{} desconectado: a credencial deixou de valer agora.{extra}", s(&r, "name"))})).await)
}

fn body(arg: &Value) -> Result<Value, String> {
    let marked: Vec<&str> = arg["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let permissions: Vec<&str> = marked.iter().copied().filter(|p| PERMISSIONS.iter().any(|(k, ..)| k == p)).collect();
    if permissions.is_empty() {
        return Err("Marque ao menos uma coisa que a ferramenta pode ler.".into());
    }
    let mut m = Map::new();
    m.insert("permissions".into(), json!(permissions));
    m.insert(WRITE_CONFIG.into(), json!(marked.contains(&WRITE_CONFIG)));
    Ok(Value::Object(m))
}

async fn grant(api: &Api, arg: &Value) -> Result<Value, String> {
    let body = body(arg)?;
    let t = find(api, s(arg, "id")).await?;
    let r = api.post(&format!("/mcp-export/tools/{}/connect", s(&t, "id")), body).await?;
    let name = s(&r, "name");
    let toast = if !s(&r, "written").is_empty() {
        format!("{name} conectado. Reinicie o {name} para ele achar o Orion.")
    } else {
        let command = s(&r, "command");
        let (text, how) = if command.is_empty() { (s(&r, "snippet"), format!("cole em {}", s(&r, "file"))) } else { (command, "cole no terminal o comando".to_string()) };
        let copy = text.to_string();
        let copied = tokio::task::spawn_blocking(move || arboard::Clipboard::new().and_then(|mut c| c.set_text(copy))).await.map_err(|e| e.to_string())?.is_ok();
        match (copied, r["write_error"].as_str()) {
            (true, Some(e)) => format!("{name} conectado, mas não gravei a configuração ({e}). O trecho foi copiado: {how}."),
            (true, None) => format!("{name} conectado e copiado: {how}."),
            (false, _) => format!("{name} conectado, mas a área de transferência não respondeu. Rode: orion mcp-servidor conectar {}", s(&t, "id")),
        }
    };
    Ok(with_list(api, json!({"toast": toast})).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lista_diz_o_que_cada_uma_le() {
        let v = json!([
            {"id": "cursor", "name": "Cursor", "connected": true, "permissions": ["facts", "search"], "expires_at": 1_800_000_000.0, "config": "/h/.cursor/mcp.json"},
            {"id": "claude-code", "name": "Claude Code", "connected": false, "permissions": null, "expires_at": null, "config": null}]);
        let r = rows(&v);
        assert_eq!(r[0]["on"], true);
        assert!(r[0]["desc"].as_str().unwrap().starts_with("Só leitura: fatos, busca. Vale até "));
        assert_eq!(r[1], json!({"id": "claude-code", "title": "Claude Code", "desc": "Desconectado", "on": false}));

        let cursor = review(&v[0]);
        let keys: Vec<&str> = cursor["permissions"].as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect();
        assert_eq!(keys, ["search", "facts", "sources", "artifacts", "write_config"]);
        assert!(cursor["permissions"].as_array().unwrap().iter().all(|p| p["on"] == false), "nada vem marcado");
        assert_eq!(review(&v[1])["permissions"].as_array().unwrap().len(), 4, "o Claude Code não tem arquivo para gravar");
    }

    #[test]
    fn as_permissoes_da_tela_sao_as_do_servidor() {
        assert_eq!(PERMISSIONS.map(|p| p.0), PERMISSOES);
    }

    #[test]
    fn conectar_exige_uma_leitura() {
        assert!(body(&json!({"permissions": ["write_config"]})).is_err());
        assert!(body(&json!({"permissions": ["admin"]})).is_err());
        assert_eq!(body(&json!({"permissions": ["search", "write_config"]})).unwrap(), json!({"permissions": ["search"], "write_config": true}));
    }
}
