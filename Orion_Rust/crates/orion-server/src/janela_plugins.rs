//! Configurações › Conectores e extensões › Plugins (F19.03): instalar um ZIP, ver o que o pacote pede e
//! conceder permissão por permissão. Instalar não concede, e o diálogo chega com tudo desmarcado
//! (REGRAS.md: plugin é pacote sem poder próprio).
use crate::janela::s;
use orion_client::net::Api;
use serde_json::{json, Map, Value};

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn capabilities(p: &Value) -> impl Iterator<Item = &str> {
    // scripts de pacote ainda não rodam (falta runner próprio): pedir a concessão só daria erro
    list(p, "capabilities").iter().filter_map(Value::as_str).filter(|c| *c != "scripts")
}

/// `/plugins` → interruptores: ligado é ativo agora. Todo plugin volta desligado quando o Orion reabre.
pub fn rows(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .filter(|p| !s(p, "id").is_empty())
            .map(|p| {
                let status = match s(p, "state") {
                    "active" => "Ligado",
                    "waiting_connection" => "Falta revisar permissões",
                    "error" => "Parou com erro",
                    _ => "Desligado; ligue para revisar as permissões",
                };
                json!({"id": s(p, "id"), "title": format!("{} {}", s(p, "name"), s(p, "version")), "desc": format!("{status}. {}", s(p, "description")), "on": s(p, "state") == "active"})
            })
            .collect(),
    )
}

fn risk_text(risk: &str) -> &'static str {
    match risk {
        "read" => "Classe leitura: roda direto no chat.",
        "write" => "Classe escrita: pede sua confirmação a cada uso.",
        "exec" => "Classe execução: pede sua confirmação a cada uso.",
        "destructive" => "Classe destrutiva: pede sua confirmação a cada uso.",
        _ => "Classe desconhecida.",
    }
}

/// O que uma permissão significa, em palavras: título e explicação.
fn explain(p: &Value, cap: &str) -> (String, String) {
    let parts: Vec<&str> = cap.splitn(3, ':').collect();
    let (kind, id, rest) = (parts[0], parts.get(1).copied().unwrap_or(""), parts.get(2).copied().unwrap_or(""));
    let connection = || list(p, "connections").iter().find(|c| s(c, "id") == id);
    let runs = || match connection().map(|c| s(c, "transport")) {
        Some("stdio") => "Roda um programa deste pacote no seu computador, fora do isolamento.",
        _ => "Fala com um servidor na internet.",
    };
    match kind {
        "wasm" => {
            let m = list(p, "wasm").iter().find(|m| s(m, "id") == id).cloned().unwrap_or(Value::Null);
            (format!("Rodar o módulo {id}"), format!("{} Roda isolado, sem internet e sem disco. {}", s(&m, "description"), risk_text(s(&m, "risk"))))
        }
        "wasm-read" => (format!("{id}: ler arquivos"), "Só leitura, só na pasta que você indicar. Segredos e pastas bloqueadas ficam de fora. O que ele devolve vai ao modelo.".into()),
        "wasm-config" => (format!("{id}: receber “{rest}”"), "O valor que você digitar fica só na memória enquanto o plugin está ligado.".into()),
        "mcp" => {
            let risk = connection().map(|c| s(&c["tools"], rest).to_string()).unwrap_or_default();
            (format!("Ferramenta {rest}"), format!("Servidor {id}. {} {}", runs(), risk_text(&risk)))
        }
        "resource" => (format!("Ler recursos de {id}"), runs().into()),
        "prompt" => (format!("Usar os modelos de pedido de {id}"), runs().into()),
        "native" => (format!("Usar {id}"), "Ferramenta do próprio Orion, com as regras e confirmações de sempre.".into()),
        _ => (cap.to_string(), String::new()),
    }
}

/// O diálogo de permissões de um plugin, com tudo desmarcado.
pub fn review(p: &Value) -> Value {
    let permissions: Vec<Value> = capabilities(p)
        .map(|c| {
            let (title, desc) = explain(p, c);
            json!({"key": c, "title": title, "desc": desc, "on": false})
        })
        .collect();
    let fields: Vec<Value> = capabilities(p)
        .filter_map(|c| {
            if let Some(id) = c.strip_prefix("wasm-read:") {
                return Some(json!({"key": c, "needs": c, "label": format!("Pasta que {id} pode ler"), "placeholder": "C:\\Users\\você\\Documentos\\Notas"}));
            }
            let (id, key) = c.strip_prefix("wasm-config:")?.split_once(':')?;
            // pode ser uma chave: some da tela ao digitar
            Some(json!({"key": c, "needs": c, "label": format!("{key} para {id}"), "placeholder": "Valor", "secret": true}))
        })
        .collect();
    json!({
        "title": format!("Permissões de {}", s(p, "name")),
        "note": format!("Versão {}, licença {}. Marque só o que quer conceder. Vale até você desligar ou fechar o Orion, e só para este pacote exato.", s(p, "version"), s(p, "license")),
        "then": "plug.grant", "id": s(p, "id"), "digest": s(p, "selected_digest"), "ok": "Conceder e ligar",
        "permissions": permissions, "fields": fields,
    })
}

/// Corpo de `POST /plugins/:id/activate` com o que foi marcado no diálogo. A classe de cada ferramenta é a que
/// o diálogo mostrou; permissão que o pacote não pede é recusada.
pub fn activation(p: &Value, arg: &Value) -> Result<Value, String> {
    let digest = s(arg, "digest");
    if digest.is_empty() || digest != s(p, "selected_digest") {
        return Err("O pacote mudou desde a revisão. Abra as permissões de novo.".into());
    }
    let asked: Vec<&str> = capabilities(p).collect();
    let granted: Vec<&str> = list(arg, "permissions").iter().filter_map(Value::as_str).collect();
    if granted.is_empty() || granted.iter().any(|c| !asked.contains(c)) {
        return Err("Marque ao menos uma permissão que o pacote pede.".into());
    }
    let uses = |connection: &str| granted.iter().any(|c| c.split(':').nth(1) == Some(connection) && ["mcp:", "resource:", "prompt:"].iter().any(|k| c.starts_with(k)));
    let any = |transport: &str| list(p, "connections").iter().any(|c| s(c, "transport") == transport && uses(s(c, "id")));
    let mut classifications = Map::new();
    for c in list(p, "connections") {
        let tools: Map<String, Value> = c["tools"].as_object().into_iter().flatten().filter(|(t, _)| granted.contains(&format!("mcp:{}:{t}", s(c, "id")).as_str())).map(|(t, r)| (t.clone(), r.clone())).collect();
        if !tools.is_empty() {
            classifications.insert(s(c, "id").into(), Value::Object(tools));
        }
    }
    let mut wasm = Map::new();
    for m in list(p, "wasm").iter().filter(|m| granted.contains(&format!("wasm:{}", s(m, "id")).as_str())) {
        let id = s(m, "id");
        let read = format!("wasm-read:{id}");
        let roots: Vec<&str> = granted.contains(&read.as_str()).then(|| s(&arg["fields"], &read)).into_iter().filter(|r| !r.is_empty()).collect();
        let prefix = format!("wasm-config:{id}:");
        let config: Map<String, Value> = granted.iter().filter_map(|c| c.strip_prefix(&prefix).map(|k| (k.to_string(), json!(s(&arg["fields"], c))))).collect();
        wasm.insert(id.into(), json!({"risk": m["risk"], "read_roots": roots, "config": config}));
    }
    Ok(json!({"digest": digest, "capabilities": granted, "scope": "personal", "trusted_local": any("stdio"), "authorized_remote": any("http"), "classifications": classifications, "wasm": wasm}))
}

/// O código do núcleo em palavras; código sem tradução aparece como veio.
fn message(code: String) -> String {
    let known = [
        ("wasm_import_denied", "O módulo pede acesso que o Orion não oferece (internet, disco ou sistema). Nada foi instalado."),
        ("wasm_contract_mismatch", "O módulo não segue o contrato de plugins do Orion."),
        ("wasm_invalid", "O módulo não é um componente WebAssembly válido."),
        ("plugin_folder_invalid", "Essa pasta não pode ser concedida: use o caminho completo de uma pasta sua que não seja do sistema, bloqueada nem de segredos."),
        ("plugin_id_conflict", "Já existe um plugin com esse nome. Remova o atual antes de instalar outra versão."),
        ("plugin_version_conflict", "Essa versão já foi instalada com outro conteúdo."),
        ("plugin_dependency_unavailable", "Este plugin depende de outro que não está ligado."),
        ("plugin_review_required", "O pacote mudou desde a revisão. Abra as permissões de novo."),
        ("plugin_connection_failed", "O servidor do plugin não conectou."),
        ("manifest_missing", "O ZIP não tem manifest.json na raiz."),
        ("manifest_", "O manifest.json não foi aceito."),
        ("archive_", "O ZIP não foi aceito."),
        ("bundle_", "O pacote não foi aceito."),
    ];
    match known.iter().find(|(k, _)| code.contains(k)) {
        Some((k, text)) if k.ends_with('_') => format!("{text} ({code})"),
        Some((_, text)) => text.to_string(),
        None => code,
    }
}

async fn with_list(api: &Api, mut reply: Value) -> Value {
    if let Ok(l) = api.get("/plugins").await {
        reply["values"] = json!({"plug.lista": rows(&l)});
    }
    reply
}

async fn find(api: &Api, id: &str) -> Result<Value, String> {
    let all = api.get("/plugins").await?;
    all.as_array().and_then(|a| a.iter().find(|p| s(p, "id") == id)).cloned().ok_or_else(|| "Plugin não encontrado.".to_string())
}

/// Id que pode ir no caminho da rota (o mesmo formato do manifesto).
fn valid_id(id: &str) -> Result<&str, String> {
    let ok = !id.is_empty() && id.len() <= 48 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    ok.then_some(id).ok_or_else(|| "Plugin não encontrado.".to_string())
}

pub async fn action(api: &Api, name: &str, arg: &Value) -> Option<Result<Value, String>> {
    Some(match name {
        "plug.add" => install(api).await,
        "plug.set" => toggle(api, s(arg, "id"), arg["on"].as_bool().unwrap_or(false)).await,
        "plug.grant" => grant(api, arg).await,
        "plug.del" => api.get("/plugins").await.map(|l| {
            let items: Vec<Value> = rows(&l).as_array().into_iter().flatten().map(|p| json!({"id": p["id"], "title": p["title"], "desc": "Desliga, revoga as permissões e apaga os arquivos do plugin"})).collect();
            json!({"pick": {"title": "Remover plugin", "then": "plug.remove", "items": items}})
        }),
        "plug.remove" => match valid_id(s(arg, "id")) {
            Err(e) => Err(e),
            Ok(id) => match api.delete(&format!("/plugins/{id}")).await {
                Ok(_) => Ok(with_list(api, json!({"toast": "Plugin removido."})).await),
                Err(e) => Err(message(e)),
            },
        },
        _ => return None,
    })
}

async fn install(api: &Api) -> Result<Value, String> {
    let file = tokio::task::spawn_blocking(|| orion_client::onboarding::choose(orion_client::onboarding::Field::ImportPath)).await.map_err(|e| e.to_string())??;
    let Some(file) = file else { return Ok(Value::Null) };
    let p = api.post_long("/plugins/import-file", json!({"file": file})).await.map_err(message)?;
    Ok(with_list(api, json!({"toast": format!("{} instalado, desligado. Ligue para revisar as permissões.", s(&p, "name"))})).await)
}

async fn toggle(api: &Api, id: &str, on: bool) -> Result<Value, String> {
    let id = valid_id(id)?;
    if on {
        // a lista volta como está: o interruptor só fica ligado depois da concessão
        let p = find(api, id).await?;
        return Ok(with_list(api, json!({"review": review(&p)})).await);
    }
    api.post(&format!("/plugins/{id}/deactivate"), json!({})).await.map_err(message)?;
    Ok(with_list(api, json!({"toast": "Plugin desligado e permissões revogadas."})).await)
}

async fn grant(api: &Api, arg: &Value) -> Result<Value, String> {
    let id = valid_id(s(arg, "id"))?;
    let p = find(api, id).await?;
    let r = api.post_long(&format!("/plugins/{id}/activate"), activation(&p, arg)?).await.map_err(message)?;
    let toast = match s(&r, "state") {
        "active" => format!("{} ligado. As ferramentas já estão no chat.", s(&r, "name")),
        _ if s(&r, "error") == "capability_unavailable" => format!("{} pede uma ferramenta do Orion que está desligada.", s(&r, "name")),
        _ => format!("{} não ligou: falta revisar uma permissão.", s(&r, "name")),
    };
    Ok(with_list(api, json!({"toast": toast})).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin() -> Value {
        json!({"id": "contador", "name": "Contador", "version": "1.0.0", "license": "MIT", "state": "disabled", "description": "Conta palavras", "selected_digest": "ab",
            "capabilities": ["wasm:conta", "wasm-read:conta", "wasm-config:conta:idioma", "mcp:srv:apagar", "scripts"],
            "wasm": [{"id": "conta", "description": "Conta palavras.", "risk": "read"}],
            "connections": [{"id": "srv", "transport": "stdio", "tools": {"apagar": "destructive", "outra": "read"}}]})
    }

    #[test]
    fn dialogo_mostra_tudo_desmarcado() {
        let r = review(&plugin());
        let perms = r["permissions"].as_array().unwrap();
        assert_eq!(perms.len(), 4, "scripts fica de fora");
        assert!(perms.iter().all(|p| p["on"] == json!(false)));
        assert!(perms[0]["desc"].as_str().unwrap().contains("sem internet"));
        assert!(perms[3]["desc"].as_str().unwrap().contains("fora do isolamento") && perms[3]["desc"].as_str().unwrap().contains("destrutiva"));
        assert_eq!(r["fields"].as_array().unwrap().len(), 2);
        assert_eq!(r["fields"][1]["secret"], json!(true));
        assert_eq!(rows(&json!([plugin()]))[0]["on"], json!(false));
    }

    #[test]
    fn ativacao_leva_so_o_que_foi_marcado() {
        let p = plugin();
        let a = activation(&p, &json!({"digest": "ab", "permissions": ["wasm:conta", "wasm-read:conta"], "fields": {"wasm-read:conta": "/notas"}})).unwrap();
        assert_eq!(a["wasm"], json!({"conta": {"risk": "read", "read_roots": ["/notas"], "config": {}}}));
        assert_eq!((&a["trusted_local"], &a["authorized_remote"], &a["classifications"]), (&json!(false), &json!(false), &json!({})));
        let b = activation(&p, &json!({"digest": "ab", "permissions": ["mcp:srv:apagar"], "fields": {}})).unwrap();
        assert_eq!(b["trusted_local"], json!(true));
        assert_eq!(b["classifications"], json!({"srv": {"apagar": "destructive"}}));
        assert_eq!(b["wasm"], json!({}));
        assert!(activation(&p, &json!({"digest": "outro", "permissions": ["wasm:conta"]})).is_err(), "pacote mudou");
        assert!(activation(&p, &json!({"digest": "ab", "permissions": ["native:shell"]})).is_err(), "o pacote não pede");
        assert!(activation(&p, &json!({"digest": "ab", "permissions": []})).is_err());
    }

    #[test]
    fn erros_em_palavras() {
        assert!(message("wasm_import_denied".into()).contains("internet"));
        assert!(message("archive_corrupt".into()).contains("archive_corrupt"));
        assert_eq!(message("outra coisa".into()), "outra coisa");
        assert!(valid_id("../x").is_err() && valid_id("orion-pesquisa").is_ok());
    }
}
