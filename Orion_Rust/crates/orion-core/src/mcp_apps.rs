//! MCP Apps (F19.04): instâncias das interfaces que servidores MCP anexam às ferramentas.
//!
//! Quando o agente chama uma ferramenta MCP que anuncia `_meta.ui.resourceUri`, o Orion lê o recurso
//! `ui://` do mesmo servidor, confere o HTML (`orion_mcp::apps::extrair_html`) e guarda aqui uma
//! instância: documento isolado, argumentos e resultado. O resultado que vai ao modelo ganha só o id
//! (`app_mcp`), e o chat mostra a interface pelo id. Nada é gravado em disco; as últimas
//! [`MAX_INSTANCIAS`] ficam na memória enquanto o Orion está aberto.
//!
//! A interface roda isolada e sem rede, e o que ela pede passa por [`orion_mcp::apps::interpretar`]
//! e pela política (REGRAS.md: conteúdo externo é dado, não instrução).

use orion_mcp::apps::{documento_seguro, extrair_html, resultado_para_app, UiFerramenta, ALTURA_MAX, ALTURA_MIN, ALTURA_PADRAO};
use orion_mcp::{CallResult, McpClient};
use parking_lot::Mutex;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// Interfaces guardadas ao mesmo tempo; a mais antiga sai primeiro.
pub const MAX_INSTANCIAS: usize = 32;
/// Chave do resultado da ferramenta que leva o id da interface.
pub const CHAVE: &str = "app_mcp";
const LEITURA: Duration = Duration::from_secs(20);

static ID_NO_RESULTADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""app_mcp":\{"id":"([a-f0-9]{32})""#).unwrap());

/// De onde veio a ferramenta: um servidor do `mcp.json` ou uma conexão revisada (Conectores).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origem {
    McpJson { servidor: String },
    Conexao { id: String },
}

impl Origem {
    pub fn rotulo(&self) -> &str {
        match self {
            Origem::McpJson { servidor } => servidor,
            Origem::Conexao { id } => id,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Instancia {
    pub id: String,
    pub origem: Origem,
    /// Nome da ferramenta no servidor.
    pub ferramenta: String,
    /// Nome com que o Orion registrou a ferramenta (o que o agente chamou).
    pub exposta: String,
    pub uri: String,
    /// Documento pronto para a moldura (política de conteúdo na frente).
    pub documento: String,
    pub borda: Option<bool>,
    pub dominios_negados: Vec<String>,
    pub entrada: Map<String, Value>,
    /// `CallToolResult` como a interface o recebe.
    pub resultado: Value,
}

impl Instancia {
    /// O que a janela recebe: nunca configuração, comando nem segredo do servidor.
    pub fn publico(&self) -> Value {
        json!({
            "id": self.id,
            "servidor": self.origem.rotulo(),
            "ferramenta": self.ferramenta,
            "uri": self.uri,
            "documento": self.documento,
            "borda": self.borda,
            "dominios_negados": self.dominios_negados,
            "entrada": self.entrada,
            "resultado": self.resultado,
            "altura": {"min": ALTURA_MIN, "max": ALTURA_MAX, "inicial": ALTURA_PADRAO},
        })
    }
}

#[derive(Default)]
pub struct Apps {
    lista: Mutex<VecDeque<Arc<Instancia>>>,
}

/// Registro único do processo (as interfaces só existem enquanto o Orion está aberto).
pub static APPS: LazyLock<Apps> = LazyLock::new(Apps::default);

impl Apps {
    pub fn guardar(&self, i: Instancia) -> Arc<Instancia> {
        let i = Arc::new(i);
        let mut g = self.lista.lock();
        g.push_back(i.clone());
        while g.len() > MAX_INSTANCIAS {
            g.pop_front();
        }
        i
    }

    pub fn obter(&self, id: &str) -> Option<Arc<Instancia>> {
        self.lista.lock().iter().find(|i| i.id == id).cloned()
    }

    pub fn len(&self) -> usize {
        self.lista.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lista.lock().is_empty()
    }
}

/// Lê o recurso `ui://` no mesmo servidor e monta a instância. Falha aqui não derruba a ferramenta:
/// o resultado segue sem interface.
pub async fn montar(cliente: &McpClient, origem: Origem, ui: &UiFerramenta, ferramenta: &str, exposta: &str, entrada: &Map<String, Value>, r: &CallResult) -> Result<Instancia, String> {
    let contents = tokio::time::timeout(LEITURA, cliente.read_resource_contents(&ui.recurso)).await.map_err(|_| "tempo esgotado ao ler a interface".to_string())?.map_err(|e| e.to_string())?;
    let html = extrair_html(&ui.recurso, &contents)?;
    Ok(Instancia {
        id: orion_store::uuid_hex(),
        origem,
        ferramenta: ferramenta.to_string(),
        exposta: exposta.to_string(),
        uri: html.uri.clone(),
        documento: documento_seguro(&html.html),
        borda: html.borda,
        dominios_negados: html.dominios_negados,
        entrada: entrada.clone(),
        resultado: resultado_para_app(&r.content, r.structured.as_ref(), r.is_error, &r.meta),
    })
}

/// Põe o id da interface na frente do resultado que vai ao modelo, com um aviso curto.
pub fn marcar(resultado: Value, id: &str) -> Value {
    let mut m = Map::new();
    m.insert(CHAVE.into(), json!({"id": id, "aviso": "a interface desta ferramenta foi mostrada ao Antônio no chat"}));
    match resultado {
        Value::Object(o) => m.extend(o),
        outro => {
            m.insert("resultado".into(), outro);
        }
    }
    Value::Object(m)
}

/// Id de interface no texto do resultado (mesmo dentro da moldura de conteúdo externo).
pub fn id_no_resultado(resultado: &str) -> Option<String> {
    ID_NO_RESULTADO.captures(resultado).map(|c| c[1].to_string())
}

/// Id da interface que esta chamada criou: só vale se a instância é da mesma ferramenta (um texto do
/// servidor imitando a chave não mostra a interface de outra).
pub fn da_chamada(resultado: &str, exposta: &str) -> Option<String> {
    id_no_resultado(resultado).filter(|id| APPS.obter(id).is_some_and(|i| i.exposta == exposta))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(id: &str, exposta: &str) -> Instancia {
        Instancia {
            id: id.into(),
            origem: Origem::Conexao { id: "github".into() },
            ferramenta: "painel".into(),
            exposta: exposta.into(),
            uri: "ui://a/b".into(),
            documento: documento_seguro("<p>oi</p>"),
            borda: None,
            dominios_negados: vec![],
            entrada: Map::new(),
            resultado: json!({"content": []}),
        }
    }

    #[test]
    fn marca_na_frente_e_acha_o_id() {
        let id = "0123456789abcdef0123456789abcdef";
        let v = marcar(json!({"ok": true, "content": [{"type": "text", "text": "x"}]}), id);
        let s = v.to_string();
        assert!(s.starts_with(r#"{"app_mcp":{"id":"0123"#), "{s}");
        assert_eq!(id_no_resultado(&format!("[CONTEÚDO EXTERNO: mcp]\n{s}\n[FIM]")).as_deref(), Some(id));
        assert_eq!(marcar(json!("texto"), id)["resultado"], "texto");
        assert!(id_no_resultado(r#"{"app_mcp":{"id":"curto"}}"#).is_none());
    }

    #[test]
    fn so_a_mesma_ferramenta_mostra_a_interface() {
        let a = APPS.guardar(inst("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "mcp_painel"));
        let texto = marcar(json!({}), &a.id).to_string();
        assert_eq!(da_chamada(&texto, "mcp_painel").as_deref(), Some(a.id.as_str()));
        assert!(da_chamada(&texto, "outra_ferramenta").is_none(), "texto de outro servidor imitando a chave");
        assert!(da_chamada(&marcar(json!({}), "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").to_string(), "mcp_painel").is_none(), "id inexistente");
        let p = a.publico();
        assert!(p["documento"].as_str().unwrap().starts_with("<!DOCTYPE html><meta http-equiv=\"Content-Security-Policy\""));
        assert_eq!(p["servidor"], "github");
        assert!(p.get("command").is_none() && p.get("url").is_none());
    }

    #[test]
    fn guarda_no_maximo_o_teto() {
        let apps = Apps::default();
        for i in 0..(MAX_INSTANCIAS + 5) {
            apps.guardar(inst(&format!("{i:032x}"), "x"));
        }
        assert_eq!(apps.len(), MAX_INSTANCIAS);
        assert!(apps.obter(&format!("{:032x}", 0)).is_none(), "a mais antiga saiu");
        assert!(apps.obter(&format!("{:032x}", MAX_INSTANCIAS + 4)).is_some());
    }
}
