//! O Orion como servidor de contexto para ferramentas externas: Claude Code, Cursor e Zed (F19.06).
//!
//! Cada ferramenta ganha a sua credencial de leitura (`export_clients`: hash, validade, permissões e
//! limite por minuto) e conversa com `orion mcp-servidor` por stdio. O token fica no cofre do sistema;
//! a configuração da ferramenta leva só o nome dela (`ORION_MCP_CLIENTE`), então o `mcp.json` do
//! Cursor ou o `settings.json` do Zed podem ir para um repositório de dotfiles sem vazar nada. Sem
//! cofre, o token vai no ambiente da configuração, com aviso.
//!
//! Tudo aqui só lê (REGRAS.md: o Orion como servidor MCP só lê). Conectar de novo troca a credencial e
//! revoga a anterior da mesma ferramenta; desconectar revoga e tira a entrada da configuração.

use crate::export_credentials::{ExportCredentials, PERMISSOES};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Variável com o token (também a do servidor antigo, `omcp_`).
pub const ENV_TOKEN: &str = crate::mcp_servidor::ENV_TOKEN;
/// Variável com o nome da ferramenta: o token sai do cofre do sistema.
pub const ENV_CLIENTE: &str = "ORION_MCP_CLIENTE";
/// O nome do servidor nas configurações das ferramentas.
pub const NOME_SERVIDOR: &str = "orion";
/// Seguro por padrão: busca e fatos. Fontes e resultados (documentos inteiros) só se pedir.
pub const PERMISSOES_PADRAO: [&str; 2] = ["search", "facts"];
/// O teto das credenciais de leitura é 720 h; a padrão usa todo ele.
pub const DIAS_PADRAO: i64 = 30;
pub const DIAS_MAXIMO: i64 = 30;
/// Prefixo das credenciais de leitura (as do servidor antigo começam com `omcp_`).
pub const PREFIXO_CREDENCIAL: &str = "orion_client_";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ferramenta {
    ClaudeCode,
    Cursor,
    Zed,
}

impl Ferramenta {
    pub const TODAS: [Ferramenta; 3] = [Ferramenta::ClaudeCode, Ferramenta::Cursor, Ferramenta::Zed];

    pub fn ler(nome: &str) -> Option<Ferramenta> {
        match nome.trim().to_lowercase().replace([' ', '_'], "-").as_str() {
            "claude-code" | "claude" => Some(Ferramenta::ClaudeCode),
            "cursor" => Some(Ferramenta::Cursor),
            "zed" => Some(Ferramenta::Zed),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Ferramenta::ClaudeCode => "claude-code",
            Ferramenta::Cursor => "cursor",
            Ferramenta::Zed => "zed",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Ferramenta::ClaudeCode => "Claude Code",
            Ferramenta::Cursor => "Cursor",
            Ferramenta::Zed => "Zed",
        }
    }

    /// O nome da credencial em `export_clients` (o mesmo nome é o que se troca ao conectar de novo).
    pub fn credencial(self) -> String {
        format!("{} (servidor de contexto)", self.nome())
    }

    /// O nome do segredo no cofre do sistema.
    pub fn segredo(self) -> String {
        format!("ORION_MCP_CLIENTE_{}", self.slug().to_uppercase().replace('-', "_"))
    }

    /// A chave do JSON onde a ferramenta guarda os servidores MCP; `None` para o Claude Code, que se
    /// configura pelo próprio comando `claude mcp add`.
    pub fn chave_raiz(self) -> Option<&'static str> {
        match self {
            Ferramenta::ClaudeCode => None,
            Ferramenta::Cursor => Some("mcpServers"),
            Ferramenta::Zed => Some("context_servers"),
        }
    }

    /// O arquivo de configuração global da ferramenta, a partir da pasta do usuário e da pasta de
    /// configuração do sistema (`%APPDATA%` no Windows, `~/.config` nos outros).
    pub fn arquivo_config(self, home: &Path, config: &Path) -> Option<PathBuf> {
        match self {
            Ferramenta::ClaudeCode => None,
            Ferramenta::Cursor => Some(home.join(".cursor").join("mcp.json")),
            Ferramenta::Zed if cfg!(windows) => Some(config.join("Zed").join("settings.json")),
            Ferramenta::Zed => Some(home.join(".config").join("zed").join("settings.json")),
        }
    }
}

/// Permissões pedidas (separadas por vírgula) ou as padrão. Só as de leitura existentes.
pub fn permissoes(pedidas: Option<&str>) -> Result<Vec<String>, String> {
    let lista: Vec<String> = match pedidas.map(str::trim).filter(|p| !p.is_empty()) {
        None => PERMISSOES_PADRAO.iter().map(|p| p.to_string()).collect(),
        Some("todas") => PERMISSOES.iter().map(|p| p.to_string()).collect(),
        Some(p) => p.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect(),
    };
    if lista.is_empty() {
        return Err("nenhuma permissão".into());
    }
    if let Some(x) = lista.iter().find(|x| !PERMISSOES.contains(&x.as_str())) {
        return Err(format!("permissão '{x}' não existe (use {})", PERMISSOES.join(", ")));
    }
    Ok(lista)
}

/// A credencial nova de uma ferramenta.
#[derive(Debug, Clone)]
pub struct Conexao {
    pub ferramenta: Ferramenta,
    pub id: String,
    pub token: String,
    pub expira_em: f64,
    pub permissoes: Vec<String>,
    /// Quantas credenciais antigas da mesma ferramenta deixaram de valer.
    pub revogadas: usize,
}

/// Emite a credencial da ferramenta e revoga as anteriores dela. Leitura só, no máximo 30 dias.
pub fn conectar(creds: &ExportCredentials, f: Ferramenta, projeto: Option<&str>, perms: &[String], dias: i64) -> Result<Conexao, String> {
    if !(1..=DIAS_MAXIMO).contains(&dias) {
        return Err(format!("validade de 1 a {DIAS_MAXIMO} dias"));
    }
    // emite antes de revogar: se a emissão falhar, a credencial que funcionava continua
    let nova = creds.emitir(&f.credencial(), projeto, perms, dias * 24).map_err(|(_, e)| e)?;
    let id = nova["id"].as_str().unwrap_or_default().to_string();
    let revogadas = creds
        .listar()
        .map_err(|e| e.to_string())?
        .iter()
        .filter(|c| c["name"] == json!(f.credencial()) && c["revoked"] == json!(0) && c["id"] != json!(id))
        .filter_map(|c| c["id"].as_str().map(String::from))
        .filter(|antiga| creds.revogar(antiga).unwrap_or(false))
        .count();
    let mut p = perms.to_vec();
    p.sort();
    p.dedup();
    Ok(Conexao { ferramenta: f, id, token: nova["token"].as_str().unwrap_or_default().to_string(), expira_em: nova["expires_at"].as_f64().unwrap_or(0.0), permissoes: p, revogadas })
}

/// Revoga as credenciais da ferramenta. Devolve quantas valiam.
pub fn desconectar(creds: &ExportCredentials, f: Ferramenta) -> Result<usize, String> {
    creds.revogar_por_nome(&f.credencial()).map_err(|e| e.to_string())
}

/// As credenciais de ferramentas (as outras credenciais de leitura ficam de fora).
pub fn conexoes(creds: &ExportCredentials) -> Result<Vec<Value>, String> {
    let nomes: Vec<String> = Ferramenta::TODAS.iter().map(|f| f.credencial()).collect();
    Ok(creds.listar().map_err(|e| e.to_string())?.into_iter().filter(|c| c["name"].as_str().is_some_and(|n| nomes.iter().any(|x| x == n))).collect())
}

/// O ambiente que a ferramenta passa ao `orion mcp-servidor`: o nome da ferramenta quando o token está
/// no cofre; o próprio token quando não há cofre.
pub fn ambiente(f: Ferramenta, token_fora_do_cofre: Option<&str>) -> Map<String, Value> {
    let mut env = Map::new();
    match token_fora_do_cofre {
        None => {
            env.insert(ENV_CLIENTE.into(), json!(f.slug()));
        }
        Some(t) => {
            env.insert(ENV_TOKEN.into(), json!(t));
        }
    }
    env
}

/// A entrada `orion` da configuração (mesmo formato no Cursor e no Zed).
pub fn entrada(exe: &Path, env: &Map<String, Value>) -> Value {
    json!({"command": exe.to_string_lossy(), "args": ["mcp-servidor"], "env": env})
}

/// O trecho completo para colar no arquivo da ferramenta.
pub fn trecho(f: Ferramenta, exe: &Path, env: &Map<String, Value>) -> Option<Value> {
    f.chave_raiz().map(|raiz| json!({raiz: {NOME_SERVIDOR: entrada(exe, env)}}))
}

fn aspas(t: &str) -> String {
    if t.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:\\=".contains(c)) {
        t.to_string()
    } else {
        format!("\"{}\"", t.replace('"', "\\\""))
    }
}

/// O comando do Claude Code, no escopo do usuário (fora de qualquer repositório: o `.mcp.json` de
/// projeto vai para o Git).
pub fn comando_claude(exe: &Path, env: &Map<String, Value>) -> String {
    let vars: Vec<String> = env.iter().map(|(k, v)| format!("-e {}", aspas(&format!("{k}={}", v.as_str().unwrap_or_default())))).collect();
    format!("claude mcp add --scope user {NOME_SERVIDOR} {} -- {} mcp-servidor", vars.join(" "), aspas(&exe.to_string_lossy()))
}

fn ler_objeto(arquivo: &Path) -> Result<Option<Map<String, Value>>, String> {
    let texto = match std::fs::read_to_string(arquivo) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("não li {}: {e}", arquivo.display())),
    };
    if texto.trim().is_empty() {
        return Ok(Some(Map::new()));
    }
    match serde_json::from_str::<Value>(&texto) {
        Ok(Value::Object(o)) => Ok(Some(o)),
        Ok(_) => Err(format!("{} não é um objeto JSON; cole o trecho à mão", arquivo.display())),
        // o settings.json do Zed aceita comentários: aí o Orion não reescreve o arquivo
        Err(_) => Err(format!("{} tem comentários ou não é JSON puro; para não estragar nada, cole o trecho à mão", arquivo.display())),
    }
}

fn gravar(arquivo: &Path, obj: &Map<String, Value>) -> Result<(), String> {
    if let Some(pasta) = arquivo.parent() {
        std::fs::create_dir_all(pasta).map_err(|e| format!("não criei {}: {e}", pasta.display()))?;
    }
    let texto = serde_json::to_string_pretty(&Value::Object(obj.clone())).map_err(|e| e.to_string())? + "\n";
    // grava ao lado e troca: o arquivo nunca fica pela metade
    let tmp = arquivo.with_extension("json.orion-tmp");
    std::fs::write(&tmp, texto).map_err(|e| format!("não gravei {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, arquivo).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("não gravei {}: {e}", arquivo.display())
    })
}

/// Põe (ou troca) a entrada `orion` no arquivo da ferramenta, sem tocar no resto. Antes de mudar um
/// arquivo que existia, guarda uma cópia ao lado (`.orion-bak`). Devolve o caminho da cópia.
pub fn mesclar_config(arquivo: &Path, raiz: &str, entrada: &Value) -> Result<Option<PathBuf>, String> {
    let existia = ler_objeto(arquivo)?;
    let mut obj = existia.clone().unwrap_or_default();
    let servidores = obj.entry(raiz.to_string()).or_insert_with(|| json!({}));
    let Some(servidores) = servidores.as_object_mut() else { return Err(format!("\"{raiz}\" em {} não é um objeto; cole o trecho à mão", arquivo.display())) };
    servidores.insert(NOME_SERVIDOR.into(), entrada.clone());
    let copia = match existia {
        Some(_) => {
            let c = arquivo.with_extension("json.orion-bak");
            std::fs::copy(arquivo, &c).map_err(|e| format!("não fiz a cópia {}: {e}", c.display()))?;
            Some(c)
        }
        None => None,
    };
    gravar(arquivo, &obj)?;
    Ok(copia)
}

/// Tira a entrada `orion` do arquivo da ferramenta. `false` se não havia.
pub fn remover_config(arquivo: &Path, raiz: &str) -> Result<bool, String> {
    let Some(mut obj) = ler_objeto(arquivo)? else { return Ok(false) };
    let removeu = obj.get_mut(raiz).and_then(Value::as_object_mut).is_some_and(|s| s.remove(NOME_SERVIDOR).is_some());
    if removeu {
        let c = arquivo.with_extension("json.orion-bak");
        std::fs::copy(arquivo, &c).map_err(|e| format!("não fiz a cópia {}: {e}", c.display()))?;
        gravar(arquivo, &obj)?;
    }
    Ok(removeu)
}

/// O token desta execução de `orion mcp-servidor`: o do ambiente ou, com `ORION_MCP_CLIENTE`, o do
/// cofre do sistema. O valor nunca vai para log (REGRAS.md: segredos nunca em log, audit ou processo
/// filho).
pub fn token_do_ambiente() -> Option<String> {
    if let Some(t) = std::env::var(ENV_TOKEN).ok().filter(|t| !t.trim().is_empty()) {
        return Some(t.trim().to_string());
    }
    let f = Ferramenta::ler(&std::env::var(ENV_CLIENTE).ok()?)?;
    orion_ai::secrets::get_secret(&f.segredo()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomes_das_ferramentas() {
        assert_eq!(Ferramenta::ler("Claude Code"), Some(Ferramenta::ClaudeCode));
        assert_eq!(Ferramenta::ler("claude_code"), Some(Ferramenta::ClaudeCode));
        assert_eq!(Ferramenta::ler("CURSOR"), Some(Ferramenta::Cursor));
        assert_eq!(Ferramenta::ler("vscode"), None);
        assert_eq!(Ferramenta::Zed.segredo(), "ORION_MCP_CLIENTE_ZED");
        assert_eq!(Ferramenta::ClaudeCode.segredo(), "ORION_MCP_CLIENTE_CLAUDE_CODE");
    }

    #[test]
    fn permissoes_so_de_leitura() {
        assert_eq!(permissoes(None).unwrap(), ["search", "facts"]);
        assert_eq!(permissoes(Some("todas")).unwrap().len(), 4);
        assert_eq!(permissoes(Some("facts, sources")).unwrap(), ["facts", "sources"]);
        assert!(permissoes(Some("write")).unwrap_err().contains("não existe"));
        assert!(permissoes(Some(" , ")).is_err());
    }

    #[test]
    fn comando_do_claude_code_no_escopo_do_usuario() {
        let env = ambiente(Ferramenta::ClaudeCode, None);
        let c = comando_claude(Path::new("C:\\Program Files\\Orion\\orion.exe"), &env);
        assert_eq!(c, "claude mcp add --scope user orion -e ORION_MCP_CLIENTE=claude-code -- \"C:\\Program Files\\Orion\\orion.exe\" mcp-servidor");
    }
}
