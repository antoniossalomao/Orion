//! F22: Configurações › Casa e celular. Mostra o Tailscale, a ponte da casa, os outros PCs, o Home
//! Assistant, a Alexa, os atalhos do celular e o Phone Link, e faz as ações de cada seção. Códigos de
//! pareamento vão direto para a área de transferência, nunca para a tela; tokens vão para o cofre.
use crate::janela::s;
use orion_client::net::Api;
use serde_json::{json, Map, Value};

/// Interruptores desta página e o campo das preferências do núcleo que cada um muda.
pub const INTERRUPTORES: [(&str, &str); 4] = [("casa.ponte", "home_bridge"), ("casa.alexa", "alexa_gateway"), ("casa.alexa.perguntas", "alexa_questions"), ("casa.phonelink", "phone_link")];

fn hora(ts: f64) -> String {
    orion_core::util::local(ts).format("%d/%m %H:%M").to_string()
}

fn linha(titulo: &str, desc: impl Into<String>, badge: &str, tone: &str) -> Value {
    json!({"title": titulo, "desc": desc.into(), "badge": badge, "tone": tone})
}

/// Valores dos interruptores (das preferências) e linhas de estado (de `GET /casa`).
pub async fn valores(api: &Api, saved: &Value, v: &mut Map<String, Value>) {
    for (chave, campo) in INTERRUPTORES {
        v.insert(chave.into(), json!(saved[campo].as_bool().unwrap_or(false)));
    }
    if let Ok(c) = api.get("/casa").await {
        linhas(&c, v);
    }
}

/// Todas as linhas de estado da página a partir de `GET /casa`.
pub fn linhas(c: &Value, v: &mut Map<String, Value>) {
    v.insert("casa.ts".into(), json!(linhas_tailscale(&c["tailscale"])));
    v.insert("casa.ponte.estado".into(), json!(linhas_ponte(&c["ponte"])));
    v.insert("casa.pcs".into(), json!(linhas_pcs(&c["pcs"])));
    v.insert("casa.ha.estado".into(), json!(linhas_ha(&c["home_assistant"])));
    v.insert("casa.alexa.estado".into(), json!(linhas_alexa(&c["alexa"])));
    v.insert("casa.atalhos.estado".into(), json!(linhas_atalhos(&c["ponte"])));
    v.insert("casa.phonelink.estado".into(), json!(linhas_phone_link(&c["phone_link"])));
}

pub fn linhas_tailscale(t: &Value) -> Vec<Value> {
    if !t["instalado"].as_bool().unwrap_or(false) {
        return vec![linha("Tailscale", "Não instalado neste computador. Instale pelo site oficial e entre com a sua conta.", "ausente", "warn")];
    }
    if !t["rodando"].as_bool().unwrap_or(false) {
        let desc = Some(s(t, "erro")).filter(|e| !e.is_empty()).map(str::to_string).unwrap_or_else(|| "Abra o Tailscale e conecte.".into());
        return vec![linha("Tailscale", desc, "desligado", "warn")];
    }
    let mut out = vec![];
    let este = &t["este"];
    out.push(linha("Este computador", format!("{} · {}", s(este, "nome"), s(este, "ip")), "conectado", "ok"));
    for a in t["aparelhos"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().take(8) {
        let online = a["online"].as_bool().unwrap_or(false);
        let sistema = s(a, "sistema");
        out.push(linha(s(a, "nome"), if sistema.is_empty() { s(a, "ip").to_string() } else { format!("{sistema} · {}", s(a, "ip")) }, if online { "online" } else { "offline" }, if online { "ok" } else { "plain" }));
    }
    out
}

pub fn linhas_ponte(p: &Value) -> Vec<Value> {
    if !p["ligada"].as_bool().unwrap_or(false) {
        return vec![];
    }
    match p["escutando"].as_str() {
        Some(e) => vec![linha("Ponte", format!("Escutando em {e}, só na sua rede do Tailscale"), "ligada", "ok")],
        None => {
            let desc = Some(s(p, "erro")).filter(|m| !m.is_empty()).unwrap_or("Ainda subindo. Reabra esta página em alguns segundos.");
            vec![linha("Ponte", desc, "parada", "warn")]
        }
    }
}

pub fn linhas_pcs(pcs: &Value) -> Vec<Value> {
    pcs.as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|p| {
            let quando = p["ultima_vez"].as_f64().map(hora);
            match (s(p, "erro"), quando) {
                (e, _) if !e.is_empty() => linha(s(p, "nome"), e, "erro", "warn"),
                (_, Some(q)) => linha(s(p, "nome"), format!("{} fato(s) novo(s) na última vez", p["novos"].as_u64().unwrap_or(0)), &q, "ok"),
                (_, None) => linha(s(p, "nome"), "Ainda não sincronizado", "novo", "plain"),
            }
        })
        .collect()
}

pub fn linhas_ha(h: &Value) -> Vec<Value> {
    if h["conectado"].as_bool().unwrap_or(false) {
        vec![linha("Home Assistant", s(h, "url"), "conectado", "ok")]
    } else {
        vec![]
    }
}

pub fn linhas_alexa(a: &Value) -> Vec<Value> {
    if !a["ligada"].as_bool().unwrap_or(false) {
        return vec![];
    }
    let mut out = vec![];
    let porta = a["porta"].as_u64().unwrap_or(0);
    if a["escutando"].as_bool().unwrap_or(false) {
        out.push(linha("Gateway", format!("Escutando em 127.0.0.1:{porta}"), "ligado", "ok"));
    } else {
        let desc = Some(s(a, "erro")).filter(|m| !m.is_empty()).unwrap_or("Ainda subindo. Reabra esta página em alguns segundos.");
        out.push(linha("Gateway", desc, "parado", "warn"));
    }
    match a["funnel"].as_str() {
        Some(u) => out.push(linha("Endereço público", format!("{u} (cole como endpoint HTTPS da skill)"), "funnel", "ok")),
        None => out.push(linha("Endereço público", format!("Ligue o Funnel: tailscale funnel --bg {porta}"), "sem funnel", "warn")),
    }
    if !a["skill"].as_bool().unwrap_or(false) {
        out.push(linha("Skill", "Informe o id da sua skill", "sem id", "warn"));
    }
    if a["pareando"].as_bool().unwrap_or(false) {
        out.push(linha("Conta da Alexa", "Diga agora: Alexa, abrir o Orion", "pareando", "warn"));
    } else if a["pareada"].as_bool().unwrap_or(false) {
        out.push(linha("Conta da Alexa", "Só esta conta fala com o Orion", "pareada", "ok"));
    } else {
        out.push(linha("Conta da Alexa", "Toque em Parear e fale com a Alexa", "não pareada", "warn"));
    }
    if let Some(t) = a["ultimo"].as_f64() {
        out.push(linha("Último pedido", "", &hora(t), "plain"));
    }
    out
}

pub fn linhas_atalhos(p: &Value) -> Vec<Value> {
    let mut out = vec![];
    if p["celular_pareado"].as_bool().unwrap_or(false) {
        out.push(linha("Celular", "Código gerado. Gerar outro invalida o anterior.", "pareado", "ok"));
    }
    if let Some(t) = p["ultimo_atalho"].as_f64() {
        out.push(linha("Último atalho", "", &hora(t), "plain"));
    }
    out
}

pub fn linhas_phone_link(p: &Value) -> Vec<Value> {
    if !p["ligado"].as_bool().unwrap_or(false) {
        return vec![];
    }
    if p["achado"].as_bool().unwrap_or(false) {
        vec![linha("Notificações do Windows", "O Orion lê só as que vieram do Phone Link, quando você pede", "achadas", "ok")]
    } else {
        vec![linha("Notificações do Windows", "Não achei o banco de notificações (só existe no Windows)", "ausente", "warn")]
    }
}

/// Ações desta página; `None` para as outras.
pub async fn acao(api: &Api, name: &str, arg: &Value) -> Option<Result<Value, String>> {
    if !name.starts_with("casa.") {
        return None;
    }
    let r = match name {
        "casa.parear_pc" => parear(api, "pc").await,
        "casa.parear_celular" => parear(api, "celular").await,
        "casa.desparear_celular" => api.post("/casa/desparear", json!({"para": "celular"})).await.map(|_| "Celular despareado: o código antigo não vale mais.".to_string()),
        "casa.desparear_pc" => api.post("/casa/desparear", json!({"para": "pc"})).await.map(|_| "Os outros PCs não leem mais deste.".to_string()),
        "casa.add_pc" => {
            let codigo = zeroize::Zeroizing::new(s(arg, "codigo").to_string());
            api.post("/casa/pcs", json!({"nome": s(arg, "nome"), "codigo": codigo.as_str()})).await.map(|r| format!("{} adicionado. A primeira sincronização sai em seguida.", s(&r, "nome")))
        }
        "casa.rm_pc" => api.post("/casa/pcs/remover", json!({"nome": s(arg, "nome")})).await.map(|_| "PC removido.".to_string()),
        "casa.sync" => api.post("/casa/pcs/sincronizar", json!({})).await.map(|r| {
            let novos: u64 = r["pcs"].as_array().map(|l| l.iter().filter_map(|p| p["novos"].as_u64()).sum()).unwrap_or(0);
            format!("Sincronizado: {novos} fato(s) novo(s).")
        }),
        "casa.ha.conectar" => conectar_ha(api, arg).await,
        "casa.ha.testar" => api.post("/casa/ha/testar", json!({})).await.map(|r| format!("Home Assistant respondeu: {} aparelho(s), {} que o Orion pode ligar e desligar.", r["aparelhos"].as_u64().unwrap_or(0), r["controlaveis"].as_u64().unwrap_or(0))),
        "casa.ha.desconectar" => desconectar_ha(api).await,
        "casa.alexa.skill" => preferencias(api, json!({"alexa_skill_id": s(arg, "skill").trim()})).await.map(|_| "Id da skill guardado.".to_string()),
        "casa.alexa.parear" => api.post("/casa/alexa/parear", json!({})).await.map(|_| "Pareando por 5 minutos: diga \"Alexa, abrir o Orion\".".to_string()),
        "casa.alexa.desparear" => api.post("/casa/alexa/desparear", json!({})).await.map(|_| "Conta da Alexa esquecida.".to_string()),
        _ => return None,
    };
    Some(match r {
        Ok(toast) => {
            let mut values = Map::new();
            if let Ok(c) = api.get("/casa").await {
                linhas(&c, &mut values);
            }
            Ok(json!({"toast": toast, "values": values}))
        }
        Err(e) => Err(e),
    })
}

async fn preferencias(api: &Api, patch: Value) -> Result<(), String> {
    api.put("/config/runtime", patch).await?;
    api.reconfigure().await.map(|_| ())
}

async fn parear(api: &Api, para: &str) -> Result<String, String> {
    let r = api.post("/casa/parear", json!({"para": para})).await?;
    let codigo = zeroize::Zeroizing::new(s(&r, "codigo").to_string());
    if codigo.is_empty() {
        return Err("O Orion não devolveu o código.".into());
    }
    let copia = codigo.clone();
    let copiado = tokio::task::spawn_blocking(move || arboard::Clipboard::new().and_then(|mut c| c.set_text(copia.as_str()))).await.map_err(|e| e.to_string())?;
    if copiado.is_err() {
        return Err("Gerei o código, mas não consegui copiá-lo. Tente de novo.".into());
    }
    let porta = r["porta"].as_u64().unwrap_or(0);
    let ip = Some(s(&r, "ip")).filter(|i| !i.is_empty()).unwrap_or("o IP do Tailscale deste PC");
    Ok(match para {
        "pc" => format!("Código copiado. No outro PC, em Casa e celular › Adicionar PC, cole o código com o nome \"{}\".", Some(s(&r, "nome")).filter(|n| !n.is_empty()).unwrap_or("deste PC")),
        _ => format!("Código copiado. No atalho do celular use http://{ip}:{porta}/v1/atalho com o cabeçalho Authorization: Bearer e o código."),
    })
}

async fn conectar_ha(api: &Api, arg: &Value) -> Result<String, String> {
    let token = zeroize::Zeroizing::new(s(arg, "token").to_string());
    let r = api.post("/casa/ha/conectar", json!({"url": s(arg, "url"), "token": token.as_str()})).await?;
    preferencias(api, json!({"home_assistant_url": s(&r, "url")})).await?;
    Ok(format!("Home Assistant conectado: {} aparelho(s) que o Orion enxerga.", r["aparelhos"].as_u64().unwrap_or(0)))
}

async fn desconectar_ha(api: &Api) -> Result<String, String> {
    api.post("/casa/ha/desconectar", json!({})).await?;
    preferencias(api, json!({"home_assistant_url": ""})).await?;
    Ok("Home Assistant desconectado: o token saiu do cofre.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailscale_ausente_e_ligado() {
        assert_eq!(s(&linhas_tailscale(&json!({"instalado": false}))[0], "badge"), "ausente");
        let l = linhas_tailscale(&json!({"instalado": true, "rodando": true, "este": {"nome": "desktop", "ip": "100.1.1.1"}, "aparelhos": [{"nome": "notebook", "ip": "100.1.1.2", "online": false, "sistema": "windows"}]}));
        assert_eq!(l.len(), 2);
        assert!(s(&l[0], "desc").contains("100.1.1.1"));
        assert_eq!(s(&l[1], "badge"), "offline");
    }

    #[test]
    fn ponte_e_alexa_desligadas_nao_mostram_nada() {
        assert!(linhas_ponte(&json!({"ligada": false})).is_empty());
        assert!(linhas_alexa(&json!({"ligada": false})).is_empty());
        assert!(linhas_phone_link(&json!({"ligado": false})).is_empty());
    }

    #[test]
    fn alexa_sem_funnel_ensina_o_comando() {
        let l = linhas_alexa(&json!({"ligada": true, "escutando": true, "porta": 47825, "skill": false}));
        assert!(l.iter().any(|x| s(x, "desc").contains("tailscale funnel --bg 47825")));
        assert!(l.iter().any(|x| s(x, "badge") == "sem id"));
    }

    #[test]
    fn pcs_com_erro() {
        let l = linhas_pcs(&json!([{"nome": "notebook", "erro": "desligado"}, {"nome": "x"}]));
        assert_eq!(s(&l[0], "badge"), "erro");
        assert_eq!(s(&l[1], "badge"), "novo");
    }
}
