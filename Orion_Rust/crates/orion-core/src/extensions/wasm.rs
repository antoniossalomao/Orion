//! Plugins WASM no pacote (F19.03): liga o sandbox `orion-wasm` ao manifesto, à revisão das permissões e
//! às ferramentas do agente.
//!
//! O manifesto declara os módulos em `wasm` e o que cada um quer em `capabilities`:
//! `wasm:<id>` (rodar), `wasm-read:<id>` (ler as pastas que você escolher) e `wasm-config:<id>:<chave>`
//! (receber um valor que você digitar). Declarar não concede: as pastas, os valores e a classe de risco
//! chegam na revisão ([`WasmGrant`]) e ficam só na memória, como a ativação do plugin.
//! (REGRAS.md: plugin é pacote sem poder próprio)
//!
//! O que o plugin devolve é conteúdo externo (REGRAS.md: conteúdo externo é dado, não instrução).

use super::plugins::{perr, PluginError, WasmModule};
use crate::tools::registry::{Args, Tool, ToolError};
use orion_policy::{PathGuard, PolicyEngine, Risk, ToolSpec};
use orion_wasm::{LoadedPlugin, PluginGrants, PluginSandbox, ReadGuard};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// Começo do nome de toda ferramenta de plugin WASM.
pub const PREFIX: &str = "wasm_";
/// Pastas que um módulo pode receber.
pub const MAX_ROOTS: usize = 8;
/// Maior valor de configuração, em bytes.
pub const MAX_CONFIG: usize = 4096;
/// Resultado que vai ao modelo, em caracteres; o resto é cortado com aviso.
pub const MAX_RESULT: usize = 60_000;

type R<T> = Result<T, PluginError>;

/// O que você concedeu a um módulo no diálogo de permissões.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct WasmGrant {
    /// Classe de risco revista por você; sem ela o módulo não entra.
    pub risk: Option<Risk>,
    pub read_roots: Vec<PathBuf>,
    pub config: BTreeMap<String, String>,
}

/// Os valores de configuração nunca aparecem em log.
impl std::fmt::Debug for WasmGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasmGrant").field("risk", &self.risk).field("read_roots", &self.read_roots).field("config", &self.config.keys().collect::<Vec<_>>()).finish()
    }
}

/// Concessões da revisão: id do módulo → o que ele recebe.
pub type WasmGrants = HashMap<String, WasmGrant>;

/// `{"<id>": {"risk": "read", "read_roots": ["C:\\…"], "config": {"chave": "valor"}}}` do corpo da ativação.
pub fn parse_grants(v: Option<&Value>) -> R<WasmGrants> {
    let invalid = || perr("plugin_grant_invalid");
    let Some(v) = v else { return Ok(WasmGrants::new()) };
    let o = v.as_object().filter(|o| o.len() <= 32).ok_or_else(invalid)?;
    let mut out = WasmGrants::new();
    for (id, g) in o {
        let g = g.as_object().filter(|g| g.keys().all(|k| ["risk", "read_roots", "config"].contains(&k.as_str()))).ok_or_else(invalid)?;
        let risk = match g.get("risk") {
            None | Some(Value::Null) => None,
            Some(r) => Some(r.as_str().and_then(Risk::parse).ok_or_else(invalid)?),
        };
        let read_roots = match g.get("read_roots") {
            None => vec![],
            Some(Value::Array(a)) if a.len() <= MAX_ROOTS => a.iter().map(|p| p.as_str().map(PathBuf::from).ok_or_else(invalid)).collect::<R<Vec<_>>>()?,
            _ => return Err(invalid()),
        };
        let config = match g.get("config") {
            None => BTreeMap::new(),
            Some(Value::Object(m)) if m.len() <= 32 => {
                m.iter().map(|(k, v)| v.as_str().filter(|v| v.len() <= MAX_CONFIG).map(|v| (k.clone(), v.to_string())).ok_or_else(invalid)).collect::<R<_>>()?
            }
            _ => return Err(invalid()),
        };
        out.insert(id.clone(), WasmGrant { risk, read_roots, config });
    }
    Ok(out)
}

fn sandbox() -> R<&'static PluginSandbox> {
    static SANDBOX: OnceLock<Option<PluginSandbox>> = OnceLock::new();
    SANDBOX.get_or_init(|| PluginSandbox::new().map_err(|e| tracing::warn!("sandbox WASM indisponível: {e}")).ok()).as_ref().ok_or_else(|| perr("wasm_unavailable"))
}

/// Na instalação: compila e confere o contrato e as importações. Não executa nada do módulo.
pub fn check_module(id: &str, bytes: &[u8]) -> R<()> {
    sandbox()?.load(id, bytes, PluginGrants::default()).map(|_| ()).map_err(|e| {
        tracing::warn!("módulo WASM '{id}' recusado: {e}");
        perr(e.code())
    })
}

/// Pasta que pode ser concedida: absoluta, existente, fora das bloqueadas, do sistema e de segredos, e
/// nunca a raiz do disco ou a pasta do usuário inteira.
fn valid_root(guard: &PathGuard, root: &Path) -> bool {
    let text = root.to_string_lossy();
    if !root.is_absolute() || guard.check_read(&text).is_some() || guard.check_blocked(&text).is_some() || guard.check_system(&text).is_some() {
        return false;
    }
    let Ok(real) = root.canonicalize() else { return false };
    let home = crate::util::home().canonicalize().ok();
    real.is_dir() && real.parent().is_some() && home.is_none_or(|h| !h.starts_with(&real))
}

/// Arquivo que não vai ao plugin nem dentro da pasta concedida: segredo, pasta bloqueada ou do sistema.
fn refuse_file(guard: &PathGuard, path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    // no Windows o caminho resolvido vem como `\\?\C:\…`, que a conferência trataria como rede
    let text = text.strip_prefix(r"\\?\").filter(|t| !t.starts_with("UNC")).unwrap_or(&text);
    guard.check_blocked(text).or_else(|| guard.check_system(text)).or_else(|| guard.check_read(text))
}

/// Junta o que o manifesto pediu, o que foi concedido e o que a pessoa preencheu. `None`: falta revisar.
fn grants_for(module: &WasmModule, effective: &HashSet<String>, grant: Option<&WasmGrant>, policy: &Arc<PolicyEngine>) -> R<Option<(Risk, PluginGrants)>> {
    let Some(grant) = grant else { return Ok(None) };
    let Some(risk) = grant.risk else { return Ok(None) };
    let mut out = PluginGrants::default();
    if effective.contains(&format!("wasm-read:{}", module.id)) {
        if grant.read_roots.is_empty() {
            return Ok(None);
        }
        if !grant.read_roots.iter().all(|r| valid_root(&policy.path_guard, r)) {
            return Err(perr("plugin_folder_invalid"));
        }
        out.read_roots = grant.read_roots.clone();
        let policy = policy.clone();
        out.guard = ReadGuard::new(move |p| refuse_file(&policy.path_guard, p));
    } else if !grant.read_roots.is_empty() {
        return Err(perr("plugin_grant_invalid"));
    }
    for (key, value) in &grant.config {
        if !effective.contains(&format!("wasm-config:{}:{key}", module.id)) {
            return Err(perr("plugin_grant_invalid"));
        }
        out.config.insert(key.clone(), value.clone());
    }
    Ok(Some((risk, out)))
}

/// Uma ferramenta de módulo WASM pronta para o registro e a política.
pub struct Prepared {
    pub tool: Tool,
    pub spec: ToolSpec,
}

/// Quem está ativando: o plugin, a revisão e o escopo.
pub struct Owner<'a> {
    pub plugin: &'a str,
    pub name: &'a str,
    pub digest: &'a str,
    pub scope: &'a str,
}

/// Nome local, ASCII e estável para a mesma revisão do pacote.
pub fn tool_name(plugin: &str, module: &str, digest: &str) -> String {
    format!("{PREFIX}{}", &hex::encode(Sha256::digest(format!("{plugin}:{module}:{digest}").as_bytes()))[..32])
}

/// Compila o módulo com as concessões e monta a ferramenta. `Ok(None)`: a revisão está incompleta.
pub fn prepare(owner: &Owner, module: &WasmModule, bytes: &[u8], effective: &HashSet<String>, grant: Option<&WasmGrant>, policy: &Arc<PolicyEngine>, authorized: Arc<dyn Fn() -> bool + Send + Sync>) -> R<Option<Prepared>> {
    let Some((risk, grants)) = grants_for(module, effective, grant, policy)? else { return Ok(None) };
    let loaded = Arc::new(sandbox()?.load(owner.plugin, bytes, grants).map_err(|e| perr(e.code()))?);
    let name = tool_name(owner.plugin, &module.id, owner.digest);
    let origin = format!("wasm:{}:{}:{}", owner.plugin, module.id, owner.digest);
    let description = format!("[{}/{}] {}", owner.name, module.id, module.description);
    let source = format!("{}/{}", owner.plugin, module.id);
    let tool = Tool::sync(&name, &description, module.input_schema.clone(), move |args: Args| {
        if !authorized() {
            return Err(ToolError::exec("PluginError", "origin_revoked"));
        }
        Ok(call(&loaded, &source, &Value::Object(args.0).to_string()))
    })
    .validando()
    .com_origem(&origin);
    let spec = ToolSpec {
        external: true,
        origin: Some(origin),
        revision: Some(owner.digest.into()),
        require_confirmation: risk != Risk::Read,
        display_name: Some(module.id.clone()),
        origin_label: Some(owner.name.into()),
        scope: Some(owner.scope.into()),
        ..ToolSpec::new(name, risk)
    };
    Ok(Some(Prepared { tool, spec }))
}

/// Roda o módulo e devolve o resultado no formato das ferramentas. Erro do sandbox não derruba nada.
fn call(plugin: &LoadedPlugin, source: &str, input: &str) -> Value {
    match plugin.run(input) {
        Err(e) => json!({"ok": false, "codigo": e.code(), "erro": e.to_string(), "origin": source}),
        Ok(out) => match out.result {
            Err(e) => json!({"ok": false, "codigo": "wasm_plugin_error", "erro": cut(&e).0, "origin": source}),
            Ok(text) => {
                let (text, truncated) = cut(&text);
                let result = if truncated { json!(text) } else { serde_json::from_str::<Value>(&text).ok().filter(|v| v.is_object() || v.is_array()).unwrap_or(json!(text)) };
                let mut v = json!({"ok": true, "origin": source, "resultado": result});
                if truncated {
                    v["cortado"] = json!(true);
                }
                v
            }
        },
    }
}

fn cut(text: &str) -> (String, bool) {
    match text.char_indices().nth(MAX_RESULT) {
        Some((i, _)) => (text[..i].to_string(), true),
        None => (text.to_string(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segredo_e_pasta_bloqueada_nao_vao_ao_plugin() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("fechada")).unwrap();
        for f in ["nota.md", ".env", "fechada/a.md"] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let guard = PathGuard { blocked_roots: vec![root.join("fechada")], ..Default::default() };
        assert!(valid_root(&guard, &root));
        assert!(!valid_root(&guard, &root.join("fechada")) && !valid_root(&guard, &crate::util::home()));
        assert!(refuse_file(&guard, &root.join("nota.md")).is_none());
        assert!(refuse_file(&guard, &root.join(".env")).is_some());
        assert!(refuse_file(&guard, &root.join("fechada/a.md")).is_some());
    }

    #[test]
    fn valor_de_configuracao_nao_aparece_no_debug() {
        let g = parse_grants(Some(&json!({"m": {"risk": "read", "config": {"token": "segredo-123"}}}))).unwrap();
        assert!(!format!("{g:?}").contains("segredo-123"));
        for bad in [json!([]), json!({"m": {"outro": 1}}), json!({"m": {"risk": "nada"}}), json!({"m": {"read_roots": [1]}})] {
            assert!(parse_grants(Some(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn resultado_longo_e_cortado_com_aviso() {
        assert_eq!(cut("ab"), ("ab".to_string(), false));
        let (t, c) = cut(&"é".repeat(MAX_RESULT + 1));
        assert!(c && t.chars().count() == MAX_RESULT);
    }
}
