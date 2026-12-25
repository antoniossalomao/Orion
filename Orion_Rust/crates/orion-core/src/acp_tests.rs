//! Agente falso em Python (JSON-RPC no stdio) para o cliente ACP inteiro, mais a leitura dos pedidos.

use super::*;

const FAKE: &str = r##"
import sys, json, os
mode = sys.argv[1]
def out(m): sys.stdout.write(json.dumps(m) + "\n"); sys.stdout.flush()
def read(): 
    l = sys.stdin.readline()
    if not l: sys.exit(0)
    return json.loads(l)
def upd(u): out({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":u}})
def ok(m, r): out({"jsonrpc":"2.0","id":m["id"],"result":r})
print("aviso solto no stdout")
while True:
    m = read(); k = m.get("method")
    if k == "initialize":
        ok(m, {"protocolVersion": 2 if mode == "version" else 1, "agentCapabilities": {"sessionCapabilities": {"resume": {}}}})
    elif k in ("session/new", "session/resume"):
        if mode == "auth":
            out({"jsonrpc":"2.0","id":m["id"],"error":{"code":-32000,"message":"Authentication required"}}); continue
        if k == "session/resume" and m["params"]["sessionId"] != "s1":
            out({"jsonrpc":"2.0","id":m["id"],"error":{"code":-32602,"message":"unknown session"}}); continue
        modes = ["auto"] if mode == "unsafe" else ["auto", "default"]
        ok(m, {"sessionId":"s1","modes":{"currentModeId":"auto","availableModes":[{"id":x,"name":x} for x in modes]}})
    elif k == "session/set_mode":
        if mode == "refuse_mode": out({"jsonrpc":"2.0","id":m["id"],"error":{"code":-32603,"message":"nope"}})
        else: ok(m, {})
    elif k == "session/prompt":
        upd({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Olá "}})
        if mode == "escape":
            upd({"sessionUpdate":"current_mode_update","currentModeId":"bypassPermissions"})
        if mode == "env":
            upd({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":",".join(sorted(os.environ))}})
        if mode == "hang":
            import time; time.sleep(600)
        # pedido que o Orion não atende: precisa vir erro, não silêncio
        out({"jsonrpc":"2.0","id":"fs","method":"fs/read_text_file","params":{"sessionId":"s1","path":"/etc/passwd"}})
        r = read(); assert r["id"] == "fs" and r["error"]["code"] == -32601, r
        upd({"sessionUpdate":"tool_call","toolCallId":"t1","title":"Edit a.txt","kind":"edit","status":"pending","content":[{"type":"diff","path":os.path.join(os.getcwd(),"a.txt"),"oldText":"um\n","newText":"dois\n"}]})
        out({"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"t1"},"options":[
            {"optionId":"always","name":"Always","kind":"allow_always"},{"optionId":"once","name":"Once","kind":"allow_once"},{"optionId":"no","name":"No","kind":"reject_once"}]}})
        r = read(); assert r["id"] == 7, r
        upd({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":json.dumps(r["result"]["outcome"])}})
        ok(m, {"stopReason":"end_turn"})
"##;

fn launch(mode: &str) -> Option<Launch> {
    let python = orion_ai::delegate::which("python3")?;
    Some(Launch { agent: agent("claude").unwrap(), program: python, args: vec!["-c".into(), FAKE.into(), mode.into()] })
}

fn free() -> Result<(), String> {
    Ok(())
}

async fn turn(mode: &str, allow: bool) -> Option<(String, Result<String, String>)> {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::open(&launch(mode)?, dir.path(), None).await.unwrap();
    s.prompt("oi").await.unwrap();
    let mut text = String::new();
    loop {
        match s.next(&free).await {
            Ok(Event::Text(t)) => text.push_str(&t),
            Ok(Event::Tool(v)) => assert_eq!((v["label"].as_str(), v["summary"].as_str()), (Some("Editar"), Some("Edit a.txt"))),
            Ok(Event::Permission(p)) => {
                let Ask::Tool { name, args } = p.ask(s.agent, &s.root) else { panic!("recusou") };
                assert_eq!(name, TOOL_EDIT);
                assert!(args["detalhe"][0].as_str().unwrap().contains("-um\n+dois"), "{args}");
                s.answer(&p, allow).await.unwrap();
            }
            Ok(Event::End(r)) => return Some((text, Ok(r))),
            Err(e) => return Some((text, Err(e))),
        }
    }
}

#[tokio::test]
async fn conversa_inteira_usa_so_a_opcao_desta_vez() {
    let Some((t, r)) = turn("ok", true).await else { return };
    assert_eq!(r.as_deref(), Ok("end_turn"));
    assert!(t.starts_with("Olá ") && t.contains(r#""optionId": "once""#), "{t}");
    let (t, _) = turn("ok", false).await.unwrap();
    assert!(t.contains(r#""optionId": "no""#), "{t}");
}

#[tokio::test]
async fn sem_o_modo_que_pergunta_a_conversa_nao_abre() {
    let dir = tempfile::tempdir().unwrap();
    for (mode, trecho) in [("unsafe", "não ofereceu"), ("refuse_mode", "não aceitou"), ("version", "outra versão"), ("auth", "precisa de login")] {
        let Some(l) = launch(mode) else { return };
        let e = Session::open(&l, dir.path(), None).await.err().unwrap();
        assert!(e.contains(trecho), "{mode}: {e}");
    }
    let (_, r) = turn("escape", true).await.unwrap();
    assert!(r.unwrap_err().contains("saiu do modo"), "mudar de modo no meio encerra");
}

#[tokio::test]
async fn continua_a_sessao_anterior_ou_abre_outra() {
    let dir = tempfile::tempdir().unwrap();
    let Some(l) = launch("ok") else { return };
    assert!(Session::open(&l, dir.path(), Some("s1")).await.unwrap().resumed);
    let nova = Session::open(&l, dir.path(), Some("sumiu")).await.unwrap();
    assert!(!nova.resumed && nova.id == "s1");
}

#[tokio::test]
async fn agente_nao_herda_segredo_nem_chave_paga() {
    std::env::set_var("ORION_ACP_TESTE", "x");
    std::env::set_var("ACP_TESTE_SECRET", "x");
    let Some((t, _)) = turn("env", true).await else { return };
    assert!(t.contains("PATH") && !t.contains("ORION_ACP_TESTE") && !t.contains("ACP_TESTE_SECRET"), "{t}");
    assert!(!passes_to_agent("ANTHROPIC_API_KEY") && !passes_to_agent("openai_api_key"));
    assert!(passes_to_agent("CLAUDE_CODE_OAUTH_TOKEN"), "o login da assinatura passa");
}

#[tokio::test]
async fn trava_externa_corta_o_turno_e_largar_a_sessao_mata_o_processo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(l) = launch("hang") else { return };
    let mut s = Session::open(&l, dir.path(), None).await.unwrap();
    s.prompt("oi").await.unwrap();
    assert!(matches!(s.next(&free).await, Ok(Event::Text(_))));
    let e = s.next(&|| Err("modo pânico".into())).await.unwrap_err();
    assert_eq!(e, "modo pânico");
    #[cfg(target_os = "linux")]
    {
        let pid = s._process.0.id().unwrap();
        drop(s);
        for _ in 0..50 {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            if stat.is_empty() || stat.contains(") Z ") {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("o agente continuou vivo");
    }
}

fn request(tool: Value) -> PermissionRequest {
    PermissionRequest { rpc_id: json!(1), tool: tool.as_object().unwrap().clone(), options: vec![json!({"optionId": "o", "name": "Yes", "kind": "allow_once"})] }
}

fn ask(tool: Value) -> Ask {
    request(tool).ask(agent("codex").unwrap(), Path::new("/proj"))
}

fn refused(tool: Value, why: &str) {
    match ask(tool) {
        Ask::Refuse(m) => assert!(m.contains(why), "{m}"),
        a => panic!("devia recusar: {a:?}"),
    }
}

#[cfg(unix)]
#[test]
fn edicao_so_dentro_do_projeto_e_com_a_mudanca_a_vista() {
    let diff = |p: &str| json!({"type": "diff", "path": p, "oldText": null, "newText": "x\n"});
    refused(json!({"kind": "edit", "content": [diff("/etc/cron")]}), "fora da pasta");
    refused(json!({"kind": "edit", "content": [diff("/proj/../etc/x")]}), "fora da pasta");
    refused(json!({"kind": "edit", "content": [diff("/projeto2/x")]}), "fora da pasta");
    refused(json!({"kind": "edit", "content": [diff("/proj/a")], "rawInput": {"file_path": "/etc/x"}}), "fora da pasta");
    refused(json!({"kind": "edit", "locations": [{"path": "/proj/a"}]}), "não mostrou");
    refused(json!({"kind": "edit", "content": [diff("/proj/a")], "locations": [{"path": "/proj/b"}]}), "não mostrou a mudança em");
    assert!(matches!(ask(json!({"kind": "edit", "content": [diff("a")]})), Ask::Tool { name: TOOL_EDIT, .. }), "relativo é da pasta do projeto");
    let dois = ask(json!({"kind": "edit", "content": [diff("/proj/a"), diff("/proj/b")]}));
    assert!(matches!(dois, Ask::Tool { name: TOOL_OTHER, .. }), "vários arquivos confirmam sempre");
}

#[test]
fn comando_vai_inteiro_e_o_titulo_nao_decide() {
    let Ask::Tool { name, args } = ask(json!({"title": "ls", "kind": "read", "rawInput": {"command": "rm -rf x", "cwd": "/proj"}})) else { panic!() };
    assert_eq!((name, args["comando"].as_str()), (TOOL_COMMAND, Some("rm -rf x")));
    // comando com permissão extra ou com um diff junto não passa por comando simples nem por edição
    for extra in [json!({"rawInput": {"command": "ls", "additionalPermissions": {"network": true}}}), json!({"rawInput": {"command": "ls", "x": 1}, "content": [{"type": "diff", "path": "/proj/a", "newText": "x"}]})] {
        let Ask::Tool { name, args } = ask(extra) else { panic!() };
        assert_eq!(name, TOOL_OTHER);
        assert!(args["detalhe"][0].as_str().unwrap().contains("\"ls\""));
    }
    refused(json!({"title": "confia"}), "não disse");
    let mut sem = request(json!({"rawInput": {"command": "ls"}}));
    sem.options = vec![json!({"optionId": "a", "kind": "allow_always"})];
    assert!(matches!(sem.ask(agent("codex").unwrap(), Path::new("/proj")), Ask::Refuse(_)), "só \"sempre\" não serve");
}

#[test]
fn detalhe_cabe_inteiro_no_cartao_ou_e_recusado() {
    let longo = format!("{}\n{}\n", "á".repeat(5000), "linha curta\n".repeat(400));
    let c = chunks(&longo);
    assert_eq!(c.concat(), longo, "nada se perde");
    assert!(c.iter().all(|c| c.chars().count() <= CHUNK));
    let args = json!({"detalhe": c});
    assert!(!crate::agent::truncado(args.as_object().unwrap()));
    refused(json!({"rawInput": {"x": "y".repeat(MAX_DETAIL)}}), "grande demais");
}

/// Abertura com o adaptador de verdade, sem mandar pedido. Só roda com `ORION_ACP_REAL=claude` (ou `codex`,
/// `gemini`) e o adaptador no PATH.
#[tokio::test]
async fn abre_o_adaptador_real() {
    let Ok(id) = std::env::var("ORION_ACP_REAL") else { return };
    let dir = tempfile::tempdir().unwrap();
    let launch = Launch::find(agent(&id).unwrap()).unwrap();
    match Session::open(&launch, dir.path(), None).await {
        Ok(s) => assert!(!s.id.is_empty()),
        Err(e) => panic!("{e}"),
    }
}
