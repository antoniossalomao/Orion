//! O Orion como servidor de contexto para Claude Code, Cursor e Zed (F19.06): credencial por
//! ferramenta, configuração das ferramentas e a ponte entre `orion mcp-servidor` e o app aberto.
//! Tudo só lê (REGRAS.md: o Orion como servidor MCP só lê).

use orion_core::export_credentials::ExportCredentials;
use orion_core::mcp_contexto::{self as contexto, Ferramenta};
use orion_core::mcp_export::{registrar_specs, Export};
use orion_core::mcp_ponte as ponte;
use orion_core::projects::Projects;
use orion_policy::{PathGuard, PolicyEngine};
use orion_store::ops::Operations;
use orion_store::{with_scope, DataScope, Store};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

struct Banco {
    m: Arc<Store>,
    projeto: String,
    // a pasta da ponte nos testes do proxy (só Unix)
    #[cfg_attr(not(unix), allow(dead_code))]
    d: tempfile::TempDir,
}

fn banco() -> Banco {
    let d = tempfile::tempdir().unwrap();
    let m = Arc::new(Store::open(d.path().join("orion.db")).unwrap());
    m.add_fact("Antônio estuda Sistemas de Informação na Unimar", "manual", None).unwrap();
    let projeto = Projects::new(m.clone()).create("Alfa", "", false, None).unwrap()["id"].as_str().unwrap().to_string();
    with_scope(DataScope::project(Some(projeto.clone()), false), || m.add_fact("O Alfa usa PostgreSQL", "manual", None).unwrap());
    Banco { m, projeto, d }
}

fn export(m: &Arc<Store>) -> Arc<Export> {
    let ops = Arc::new(Operations::new(m.clone()));
    let policy = Arc::new(PolicyEngine::new(PathGuard::default()).with_audit(Arc::new(move |e: &Value| ops.audit_add(e).map(|_| ()).map_err(|e| e.to_string()))));
    registrar_specs(&policy);
    Arc::new(Export { memory: m.clone(), policy, creds: Arc::new(ExportCredentials::new(m.clone())) })
}

fn padrao() -> Vec<String> {
    contexto::permissoes(None).unwrap()
}

// ── credencial por ferramenta ───────────────────────────────────────────────

#[test]
fn conectar_de_novo_troca_a_credencial_e_desconectar_revoga() {
    let b = banco();
    let creds = ExportCredentials::new(b.m.clone());
    let c1 = contexto::conectar(&creds, Ferramenta::Cursor, None, &padrao(), 30).unwrap();
    assert!(c1.token.starts_with(contexto::PREFIXO_CREDENCIAL) && c1.revogadas == 0);
    assert_eq!(c1.permissoes, ["facts", "search"]);
    let z = contexto::conectar(&creds, Ferramenta::Zed, None, &padrao(), 7).unwrap();
    // o token não fica no banco, só o hash
    let guardado = b.m.query("SELECT token_hash FROM export_clients", &[]).unwrap();
    assert!(guardado.iter().all(|r| !r["token_hash"].as_str().unwrap().contains(&c1.token)));

    let c2 = contexto::conectar(&creds, Ferramenta::Cursor, None, &padrao(), 30).unwrap();
    assert_eq!(c2.revogadas, 1);
    assert_eq!(creds.verificar(&c1.token, None).unwrap_err(), "export_unauthorized", "a anterior do Cursor caiu");
    creds.verificar(&c2.token, None).unwrap();
    creds.verificar(&z.token, None).expect("a do Zed continua");
    assert_eq!(contexto::conexoes(&creds).unwrap().len(), 3, "lista só as ferramentas (inclusive a revogada)");

    assert_eq!(contexto::desconectar(&creds, Ferramenta::Cursor).unwrap(), 1);
    assert!(creds.verificar(&c2.token, None).is_err());
    assert_eq!(contexto::desconectar(&creds, Ferramenta::Cursor).unwrap(), 0);
    creds.verificar(&z.token, None).expect("desconectar o Cursor não mexe no Zed");
}

#[test]
fn validade_e_permissoes_tem_limite() {
    let b = banco();
    let creds = ExportCredentials::new(b.m.clone());
    assert!(contexto::conectar(&creds, Ferramenta::ClaudeCode, None, &padrao(), 31).unwrap_err().contains("1 a 30"));
    assert!(contexto::conectar(&creds, Ferramenta::ClaudeCode, None, &padrao(), 0).is_err());
    assert!(contexto::permissoes(Some("search,escrever")).is_err());
    let c = contexto::conectar(&creds, Ferramenta::ClaudeCode, Some(&b.projeto), &contexto::permissoes(Some("todas")).unwrap(), 1).unwrap();
    assert_eq!(c.permissoes, ["artifacts", "facts", "search", "sources"]);
    let linha = creds.verificar(&c.token, None).unwrap();
    assert_eq!(linha["project_id"], json!(b.projeto));
    assert!(c.expira_em - b.m.now() <= 24.0 * 3600.0 + 1.0);
}

// ── configuração das ferramentas ────────────────────────────────────────────

fn ler(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn a_configuracao_leva_o_nome_da_ferramenta_e_nao_o_token() {
    let env = contexto::ambiente(Ferramenta::Cursor, None);
    let t = contexto::trecho(Ferramenta::Cursor, Path::new("/opt/orion/orion"), &env).unwrap();
    assert_eq!(t, json!({"mcpServers": {"orion": {"command": "/opt/orion/orion", "args": ["mcp-servidor"], "env": {"ORION_MCP_CLIENTE": "cursor"}}}}));
    let z = contexto::trecho(Ferramenta::Zed, Path::new("orion"), &contexto::ambiente(Ferramenta::Zed, Some("orion_client_x"))).unwrap();
    assert_eq!(z["context_servers"]["orion"]["env"], json!({"ORION_MCP_SERVER_TOKEN": "orion_client_x"}), "sem cofre, o token vai no ambiente");
    assert!(contexto::trecho(Ferramenta::ClaudeCode, Path::new("orion"), &env).is_none());
    let home = Path::new("/home/a");
    assert_eq!(Ferramenta::Cursor.arquivo_config(home, Path::new("/x")).unwrap(), home.join(".cursor/mcp.json"));
}

#[test]
fn mesclar_preserva_o_resto_guarda_copia_e_recusa_arquivo_com_comentario() {
    let d = tempfile::tempdir().unwrap();
    let entrada = contexto::entrada(Path::new("orion"), &contexto::ambiente(Ferramenta::Cursor, None));

    // arquivo novo: cria a pasta, sem cópia
    let novo = d.path().join(".cursor").join("mcp.json");
    assert_eq!(contexto::mesclar_config(&novo, "mcpServers", &entrada).unwrap(), None);
    assert_eq!(ler(&novo)["mcpServers"]["orion"], entrada);

    // arquivo com outros servidores e outras chaves: só a entrada orion muda
    let cursor = d.path().join("mcp.json");
    std::fs::write(&cursor, r#"{"mcpServers": {"github": {"command": "gh-mcp"}, "orion": {"command": "velho"}}, "outra": 1}"#).unwrap();
    let copia = contexto::mesclar_config(&cursor, "mcpServers", &entrada).unwrap().unwrap();
    let v = ler(&cursor);
    assert_eq!(v["mcpServers"]["github"], json!({"command": "gh-mcp"}));
    assert_eq!(v["mcpServers"]["orion"], entrada);
    assert_eq!(v["outra"], 1);
    assert_eq!(ler(&copia)["mcpServers"]["orion"]["command"], "velho", "a cópia é o arquivo de antes");

    // settings.json do Zed com comentário: não reescreve
    let zed = d.path().join("settings.json");
    let original = "{\n  // tema\n  \"theme\": \"One Dark\"\n}\n";
    std::fs::write(&zed, original).unwrap();
    assert!(contexto::mesclar_config(&zed, "context_servers", &entrada).unwrap_err().contains("comentários"));
    assert_eq!(std::fs::read_to_string(&zed).unwrap(), original);

    // a chave raiz com outro tipo também não
    std::fs::write(&zed, r#"{"context_servers": []}"#).unwrap();
    assert!(contexto::mesclar_config(&zed, "context_servers", &entrada).is_err());

    // remover tira só a entrada do Orion
    assert!(contexto::remover_config(&cursor, "mcpServers").unwrap());
    let v = ler(&cursor);
    assert!(v["mcpServers"].get("orion").is_none() && v["mcpServers"]["github"].is_object());
    assert!(!contexto::remover_config(&cursor, "mcpServers").unwrap());
    assert!(!contexto::remover_config(&d.path().join("nao-existe.json"), "mcpServers").unwrap());
}

// ── a ponte, do lado do app ─────────────────────────────────────────────────

struct Cliente {
    r: BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    w: tokio::io::WriteHalf<tokio::io::DuplexStream>,
}

impl Cliente {
    async fn mandar(&mut self, v: Value) -> Value {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
        let mut l = String::new();
        self.r.read_line(&mut l).await.unwrap();
        serde_json::from_str(&l).unwrap_or(Value::Null)
    }
}

fn atender(ex: &Arc<Export>) -> Cliente {
    let (a, b) = tokio::io::duplex(1 << 16);
    let ex = ex.clone();
    tokio::spawn(async move { ponte::atender(&ex, b).await });
    let (r, w) = tokio::io::split(a);
    Cliente { r: BufReader::new(r), w }
}

fn chamada(id: i64, nome: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": nome, "arguments": args}})
}

#[tokio::test]
async fn a_ponte_so_atende_com_credencial_e_so_le() {
    let b = banco();
    let ex = export(&b.m);
    let c = contexto::conectar(&ex.creds, Ferramenta::ClaudeCode, None, &padrao(), 30).unwrap();

    // sem credencial válida, recusa e fecha
    let mut errado = atender(&ex);
    let r = errado.mandar(json!({"orion_ponte": 1, "token": "orion_client_errado"})).await;
    assert_eq!(r["ok"], false);
    assert!(r["erro"].as_str().unwrap().contains("conectar"));
    let mut versao = atender(&ex);
    assert_eq!(versao.mandar(json!({"orion_ponte": 99, "token": c.token})).await["ok"], false);

    let mut cl = atender(&ex);
    assert_eq!(cl.mandar(json!({"orion_ponte": 1, "token": c.token})).await, json!({"ok": true}));
    let init = cl.mandar(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "claude-code"}}})).await;
    assert_eq!(init["result"]["serverInfo"]["name"], "Orion");
    let lista = cl.mandar(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).await;
    let ferr = lista["result"]["tools"].as_array().unwrap();
    let mut nomes: Vec<&str> = ferr.iter().map(|t| t["name"].as_str().unwrap()).collect();
    nomes.sort();
    assert_eq!(nomes, ["list_facts", "search_context"], "só o que a credencial permite");
    assert!(ferr.iter().all(|t| t["annotations"]["readOnlyHint"] == true));

    let fatos = cl.mandar(chamada(3, "list_facts", json!({}))).await;
    let texto = fatos["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("Unimar") && !texto.contains("PostgreSQL"), "a memória pessoal não enxerga o projeto: {texto}");
    let busca = cl.mandar(chamada(4, "search_context", json!({"query": "Unimar"}))).await;
    assert!(busca["result"]["content"][0]["text"].as_str().unwrap().contains("Unimar"));
    // fora da permissão, nada
    assert_eq!(cl.mandar(chamada(5, "list_artifacts", json!({}))).await["result"]["isError"], true);
    // escrita não existe
    assert_eq!(cl.mandar(chamada(6, "salvar_memoria", json!({"texto": "x"}))).await["result"]["isError"], true);

    // cada chamada vai ao audit com a credencial, sem o texto da busca
    let audit = b.m.query("SELECT tool, action, session_id, args FROM audit", &[]).unwrap();
    assert!(audit.iter().any(|r| r["tool"] == "mcp_export_facts" && r["action"] == "allow" && r["session_id"].as_str().unwrap().starts_with("mcp-client:")));
    assert!(!audit.iter().any(|r| r["args"].as_str().unwrap_or("").contains("Unimar")));

    // revogar no meio da conversa derruba a próxima chamada
    contexto::desconectar(&ex.creds, Ferramenta::ClaudeCode).unwrap();
    assert_eq!(cl.mandar(chamada(7, "list_facts", json!({}))).await["result"]["isError"], true);
}

#[tokio::test]
async fn panico_corta_a_leitura_de_fora() {
    let b = banco();
    let ex = export(&b.m);
    let c = contexto::conectar(&ex.creds, Ferramenta::Zed, None, &padrao(), 30).unwrap();
    let mut cl = atender(&ex);
    assert_eq!(cl.mandar(json!({"orion_ponte": 1, "token": c.token})).await["ok"], true);
    b.m.meta_set(orion_store::CHAVE_PANICO, Some("1")).unwrap();
    assert_eq!(cl.mandar(chamada(1, "list_facts", json!({}))).await["result"]["isError"], true);
    let mut outro = atender(&ex);
    let r = outro.mandar(json!({"orion_ponte": 1, "token": c.token})).await;
    assert!(r["erro"].as_str().unwrap().contains("pânico"));
}

// ── o proxy (`orion mcp-servidor`) ──────────────────────────────────────────

#[cfg(unix)]
async fn esperar_socket(p: &str) {
    for _ in 0..100 {
        if tokio::net::UnixStream::connect(p).await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("a ponte não subiu");
}

#[cfg(unix)]
#[tokio::test]
async fn proxy_responde_sem_o_app_e_religa_quando_ele_abre() {
    use std::os::unix::fs::PermissionsExt;
    let b = banco();
    let ex = export(&b.m);
    let c = contexto::conectar(&ex.creds, Ferramenta::Cursor, None, &padrao(), 30).unwrap();
    let endereco = ponte::endereco(b.d.path());

    let (ferramenta, proxy_lado) = tokio::io::duplex(1 << 16);
    let (entrada, saida) = tokio::io::split(proxy_lado);
    let (end, tok) = (endereco.clone(), c.token.clone());
    let proxy = tokio::spawn(async move { ponte::proxy(BufReader::new(entrada), saida, &end, &tok, None).await });
    let (r, w) = tokio::io::split(ferramenta);
    let mut cl = Cliente { r: BufReader::new(r), w };

    // app fechado: o initialize responde aqui; o resto pede para abrir o Orion
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "cursor"}}});
    let r = cl.mandar(init).await;
    assert_eq!(r["result"]["serverInfo"]["name"], "Orion");
    cl.w.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n").await.unwrap();
    let r = cl.mandar(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).await;
    assert_eq!(r["error"]["code"], ponte::ERRO_SEM_ORION);
    assert!(r["error"]["message"].as_str().unwrap().contains("abra o app"));

    // o app abre: a próxima mensagem vai pela ponte (o initialize é repetido para o app)
    let ouvinte = tokio::spawn(ponte::ouvir(ex.clone(), endereco.clone()));
    esperar_socket(&endereco).await;
    let modo = std::fs::metadata(&endereco).unwrap().permissions().mode() & 0o777;
    assert_eq!(modo, 0o600, "o socket é só do usuário");
    let r = cl.mandar(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"})).await;
    assert_eq!(r["result"]["tools"].as_array().unwrap().len(), 2);
    let r = cl.mandar(chamada(4, "list_facts", json!({}))).await;
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("Unimar"));

    // o app fecha: volta a responder que está fechado, sem derrubar a ferramenta
    ouvinte.abort();
    let _ = ouvinte.await;
    let _ = std::fs::remove_file(&endereco);
    let r = cl.mandar(chamada(5, "list_facts", json!({}))).await;
    assert_eq!(r["error"]["code"], ponte::ERRO_SEM_ORION, "{r}");

    drop(cl);
    proxy.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn proxy_com_credencial_revogada_explica_como_reconectar() {
    use orion_core::mcp_ponte::Apresentacao;
    let b = banco();
    let ex = export(&b.m);
    let c = contexto::conectar(&ex.creds, Ferramenta::Cursor, None, &padrao(), 30).unwrap();
    contexto::desconectar(&ex.creds, Ferramenta::Cursor).unwrap();
    let endereco = ponte::endereco(b.d.path());
    let ouvinte = tokio::spawn(ponte::ouvir(ex.clone(), endereco.clone()));
    esperar_socket(&endereco).await;
    let fluxo = ponte::abrir(&endereco).await.unwrap();
    match ponte::apresentar(fluxo, &c.token).await.unwrap() {
        Apresentacao::Recusada(m) => assert!(m.contains("orion mcp-servidor conectar"), "{m}"),
        Apresentacao::Aceita(_) => panic!("credencial revogada não entra"),
    }
    let entrada = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n".to_vec();
    let mut saida = Vec::new();
    ponte::proxy(BufReader::new(&entrada[..]), &mut saida, &endereco, &c.token, None).await.unwrap();
    let r: Value = serde_json::from_slice(&saida).unwrap();
    assert_eq!(r["error"]["code"], -32001);
    assert!(r["error"]["message"].as_str().unwrap().contains("revogada"));
    ouvinte.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn sem_app_e_com_banco_aberto_aqui_o_proxy_le_direto() {
    let b = banco();
    let ex = export(&b.m);
    let c = contexto::conectar(&ex.creds, Ferramenta::Zed, None, &padrao(), 30).unwrap();
    let endereco = ponte::endereco(b.d.path());
    let entrada = format!("{}\n{}\n", json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"clientInfo": {"name": "zed"}}}), chamada(2, "list_facts", json!({})));
    let mut saida = Vec::new();
    ponte::proxy(BufReader::new(entrada.as_bytes()), &mut saida, &endereco, &c.token, Some(&*ex)).await.unwrap();
    let linhas: Vec<Value> = saida.split(|x| *x == b'\n').filter(|l| !l.is_empty()).map(|l| serde_json::from_slice(l).unwrap()).collect();
    assert_eq!(linhas.len(), 2);
    assert!(linhas[1]["result"]["content"][0]["text"].as_str().unwrap().contains("Unimar"));
}

#[tokio::test]
async fn linha_grande_demais_e_recusada() {
    let grande = format!("{}\n", "x".repeat(ponte::MAX_LINHA as usize + 10));
    let mut r = BufReader::new(grande.as_bytes());
    assert!(ponte::ler_linha(&mut r).await.is_err());
    let mut ok = BufReader::new(&b"{}\n"[..]);
    assert_eq!(ponte::ler_linha(&mut ok).await.unwrap().unwrap(), "{}");
}
