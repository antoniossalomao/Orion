//! Plugin WASM do pacote até a ferramenta do agente (F19.03): instalar confere e não executa, nada vale sem
//! revisão, e a leitura fica na pasta concedida. Os módulos são componentes em texto (WAT), sem binário no
//! repositório.

use orion_core::extensions::catalog::Catalog;
use orion_core::extensions::host::MCPHost;
use orion_core::extensions::installer::{fingerprint, Package};
use orion_core::extensions::manager::{PluginManager, RuntimeReview};
use orion_core::extensions::plugins::parse_manifest;
use orion_core::extensions::skill_runtime::SkillRuntime;
use orion_core::extensions::wasm::{parse_grants, tool_name};
use orion_core::tools::registry::ToolRegistry;
use orion_policy::{Action, Context, PathGuard, PolicyEngine, ToolCall};
use parking_lot::RwLock;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Memória e alocador (`realloc`) compartilhados pelo módulo principal e pelos `canon lower`.
const LIBC: &str = r#"
  (core module $libc
    (memory (export "memory") 1)
    (global $heap (mut i32) (i32.const 4096))
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $p i32)
      (global.set $heap
        (i32.and
          (i32.add (global.get $heap) (i32.sub (local.get 2) (i32.const 1)))
          (i32.xor (i32.sub (local.get 2) (i32.const 1)) (i32.const -1))))
      (local.set $p (global.get $heap))
      (global.set $heap (i32.add (local.get $p) (local.get 3)))
      (block $ok
        (br_if $ok (i32.le_u (global.get $heap) (i32.mul (memory.size) (i32.const 65536))))
        (drop (memory.grow
          (i32.add
            (i32.div_u (i32.sub (global.get $heap) (i32.mul (memory.size) (i32.const 65536))) (i32.const 65536))
            (i32.const 1)))))
      (local.get $p)))
  (core instance $libc (instantiate $libc))
"#;

/// `describe` e `run` exportados no formato do contrato, a partir das funções do módulo `$m`.
const EXPORTS: &str = r#"
  (type $meta (record (field "name" string) (field "version" string) (field "description" string)))
  (export $meta-e "metadata" (type $meta))
  (func (export "describe") (result $meta-e)
    (canon lift (core func $m "describe") (memory (core memory $libc "memory")) (realloc (core func $libc "realloc"))))
  (func (export "run") (param "input" string) (result (result string (error string)))
    (canon lift (core func $m "run") (memory (core memory $libc "memory")) (realloc (core func $libc "realloc"))))
"#;

/// `describe` padrão do módulo principal: nome "eco", versão "1.0.0".
const DESCRIBE: &str = r#"
    (data (i32.const 64) "eco")
    (data (i32.const 80) "1.0.0")
    (data (i32.const 96) "Devolve a entrada")
    (func (export "describe") (result i32)
      (i32.store (i32.const 600) (i32.const 64))
      (i32.store (i32.const 604) (i32.const 3))
      (i32.store (i32.const 608) (i32.const 80))
      (i32.store (i32.const 612) (i32.const 5))
      (i32.store (i32.const 616) (i32.const 96))
      (i32.store (i32.const 620) (i32.const 17))
      (i32.const 600))
"#;

/// Componente sem importações. `run` recebe o corpo da função principal (parâmetros 0 e 1: ponteiro
/// e tamanho da entrada; devolve o ponteiro do resultado).
fn sem_importacoes(run: &str) -> String {
    format!(
        r#"(component
  {LIBC}
  (core module $main
    (import "libc" "memory" (memory 1))
    {DESCRIBE}
    (func (export "run") (param i32 i32) (result i32) {run}))
  (core instance $m (instantiate $main (with "libc" (instance $libc))))
  {EXPORTS})"#
    )
}

/// `run` que devolve `ok(entrada)`.
const ECO: &str = r#"
      (i32.store8 (i32.const 512) (i32.const 0))
      (i32.store (i32.const 516) (local.get 0))
      (i32.store (i32.const 520) (local.get 1))
      (i32.const 512)"#;

fn eco() -> Vec<u8> {
    wat::parse_str(sem_importacoes(ECO)).unwrap()
}

/// Plugin que usa as três funções do host. `describe` devolve a configuração "nome" (ou
/// "sem-config"); `run` registra um log com segredo e devolve o conteúdo do arquivo pedido.
fn usa_host() -> Vec<u8> {
    let wat = format!(
        r#"(component
  (import "orion:plugin/host@0.1.0" (instance $h
    (type $ll (enum "debug" "info" "warn" "error"))
    (export "log-level" (type $ll-e (eq $ll)))
    (export "get-config" (func (param "key" string) (result (option string))))
    (export "log-masked" (func (param "level" $ll-e) (param "message" string)))
    (export "read-file" (func (param "path" string) (result (result (list u8) (error string)))))))
  {LIBC}
  (core func $log (canon lower (func $h "log-masked") (memory (core memory $libc "memory"))))
  (core func $rf (canon lower (func $h "read-file") (memory (core memory $libc "memory")) (realloc (core func $libc "realloc"))))
  (core func $gc (canon lower (func $h "get-config") (memory (core memory $libc "memory")) (realloc (core func $libc "realloc"))))
  (core module $main
    (import "libc" "memory" (memory 1))
    (import "host" "log" (func $log (param i32 i32 i32)))
    (import "host" "read-file" (func $rf (param i32 i32 i32)))
    (import "host" "get-config" (func $gc (param i32 i32 i32)))
    (data (i32.const 64) "nome")
    (data (i32.const 80) "sem-config")
    (data (i32.const 96) "2.0.0")
    (data (i32.const 112) "Usa o host")
    (data (i32.const 200) "token sk-abcdefghijklmnopqrstuvwxyz0123 de a@b.com")
    (func (export "describe") (result i32)
      (call $gc (i32.const 64) (i32.const 4) (i32.const 700))
      (if (i32.load8_u (i32.const 700))
        (then
          (i32.store (i32.const 600) (i32.load (i32.const 704)))
          (i32.store (i32.const 604) (i32.load (i32.const 708))))
        (else
          (i32.store (i32.const 600) (i32.const 80))
          (i32.store (i32.const 604) (i32.const 10))))
      (i32.store (i32.const 608) (i32.const 96))
      (i32.store (i32.const 612) (i32.const 5))
      (i32.store (i32.const 616) (i32.const 112))
      (i32.store (i32.const 620) (i32.const 10))
      (i32.const 600))
    (func (export "run") (param i32 i32) (result i32)
      (call $log (i32.const 1) (i32.const 200) (i32.const 50))
      (call $rf (local.get 0) (local.get 1) (i32.const 800))
      (i32.const 800)))
  (core instance $m (instantiate $main
    (with "libc" (instance $libc))
    (with "host" (instance
      (export "log" (func $log))
      (export "read-file" (func $rf))
      (export "get-config" (func $gc))))))
  {EXPORTS})"#
    );
    wat::parse_str(wat).unwrap()
}

/// Plugin que importa `nome` (uma interface WASI de rede ou de disco) e a chama em `run`.
fn importa(nome: &str, funcao: &str) -> Vec<u8> {
    let wat = format!(
        r#"(component
  (import "{nome}" (instance $w (export "{funcao}" (func (result u32)))))
  {LIBC}
  (core func $abre (canon lower (func $w "{funcao}")))
  (core module $main
    (import "libc" "memory" (memory 1))
    (import "wasi" "abre" (func $abre (result i32)))
    {DESCRIBE}
    (func (export "run") (param i32 i32) (result i32)
      (drop (call $abre))
      (i32.store8 (i32.const 512) (i32.const 0))
      (i32.store (i32.const 516) (local.get 0))
      (i32.store (i32.const 520) (local.get 1))
      (i32.const 512)))
  (core instance $m (instantiate $main
    (with "libc" (instance $libc))
    (with "wasi" (instance (export "abre" (func $abre))))))
  {EXPORTS})"#
    );
    wat::parse_str(wat).unwrap()
}


fn package(module: Vec<u8>, capabilities: Value) -> Package {
    let manifest = json!({"id": "teste", "version": "1.0.0", "name": "Teste", "description": "d", "license": "MIT",
        "wasm": [{"id": "conta", "module": "conta.wasm", "description": "Conta", "risk": "read"}], "capabilities": capabilities});
    let bytes = manifest.to_string().into_bytes();
    let files = BTreeMap::from([("manifest.json".to_string(), bytes.clone()), ("conta.wasm".to_string(), module)]);
    Package { manifest: parse_manifest(&bytes).unwrap(), digest: fingerprint(&files), files }
}

fn manager(root: &std::path::Path) -> PluginManager {
    let policy = Arc::new(PolicyEngine::new(PathGuard::default()));
    let host = Arc::new(MCPHost::new(vec![], std::time::Duration::from_secs(1), None).unwrap());
    let registry = Arc::new(RwLock::new(ToolRegistry::default()));
    let catalog = Arc::new(Catalog::new(host.clone(), registry, policy.clone()));
    PluginManager::new(root, SkillRuntime::new(&[]), host, catalog, policy).unwrap()
}

fn review(p: &Package, caps: &[&str], wasm: Value) -> RuntimeReview {
    RuntimeReview { id: "teste".into(), digest: p.digest.clone(), capabilities: caps.iter().map(|c| c.to_string()).collect(), scope: "personal".into(), wasm: parse_grants(Some(&wasm)).unwrap(), ..Default::default() }
}

async fn run(m: &PluginManager, name: &str, args: Value) -> Value {
    let tool = m.catalog.registry.read().get(name).cloned().expect("ferramenta registrada");
    serde_json::from_str(&tool.run(args.as_object().unwrap().clone()).await).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn plugin_vira_ferramenta_so_depois_da_revisao() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let p = package(eco(), json!(["wasm:conta"]));
    let name = tool_name("teste", "conta", &p.digest);
    m.installer.install_snapshot(&p, "zip", false).unwrap();
    assert!(m.catalog.registry.read().get(&name).is_none(), "instalar não registra nada");

    // sem a classe revista por você, espera
    let r = m.activate(&review(&p, &["wasm:conta"], json!({}))).await.unwrap();
    assert_eq!((r["state"].as_str(), r["error"].as_str()), (Some("waiting_connection"), Some("wasm_review_incomplete")));
    assert!(m.catalog.registry.read().get(&name).is_none());

    let ok = review(&p, &["wasm:conta"], json!({"conta": {"risk": "read"}}));
    assert_eq!(m.activate(&ok).await.unwrap()["state"], "active");
    let call = ToolCall::new(name.clone(), json!({"entrada": "oi"}));
    assert_eq!(m.policy.evaluate(&call, &Context::new("s")).action, Action::Allow);
    assert!(m.policy.spec(&name).unwrap().external, "o que ele devolve é conteúdo externo");
    let out = run(&m, &name, json!({"entrada": "oi"})).await;
    assert_eq!((&out["ok"], &out["resultado"]), (&json!(true), &json!({"entrada": "oi"})), "{out}");
    // o catálogo de MCP se refaz sem levar a ferramenta junto
    m.catalog.refresh().await.unwrap();
    assert!(m.catalog.registry.read().get(&name).is_some());

    let solta = m.catalog.registry.read().get(&name).cloned().unwrap();
    m.deactivate("teste", true).await.unwrap();
    assert!(m.catalog.registry.read().get(&name).is_none() && m.policy.spec(&name).is_none());
    assert!(solta.run(Default::default()).await.contains("origin_revoked"), "chamada em curso não sobrevive à revogação");

    // classe de escrita pede cartão
    let w = review(&p, &["wasm:conta"], json!({"conta": {"risk": "write"}}));
    assert_eq!(m.activate(&w).await.unwrap()["state"], "active");
    assert_eq!(m.policy.evaluate(&call, &Context::new("s")).action, Action::Confirm);
}

#[tokio::test(flavor = "multi_thread")]
async fn modulo_que_pede_rede_ou_disco_nem_instala() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    for (i, f) in [("wasi:sockets/tcp-create-socket@0.2.0", "create-tcp-socket"), ("wasi:filesystem/preopens@0.2.0", "get-directories")] {
        let e = m.installer.install_snapshot(&package(importa(i, f), json!(["wasm:conta"])), "zip", false).unwrap_err();
        assert_eq!(e.0, "wasm_import_denied");
    }
    assert!(m.store.list().unwrap().is_empty(), "nada ficou instalado");
    m.installer.install_snapshot(&package(eco(), json!(["wasm:conta"])), "zip", false).expect("o Orion segue de pé");
}

#[tokio::test(flavor = "multi_thread")]
async fn leitura_so_na_pasta_concedida_e_nunca_de_segredo() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let p = package(usa_host(), json!(["wasm:conta", "wasm-read:conta", "wasm-config:conta:nome"]));
    let name = tool_name("teste", "conta", &p.digest);
    m.installer.install_snapshot(&p, "zip", false).unwrap();
    let caps = ["wasm:conta", "wasm-read:conta"];
    // leitura marcada sem pasta: falta revisar; pasta ruim: recusada
    assert_eq!(m.activate(&review(&p, &caps, json!({"conta": {"risk": "read"}}))).await.unwrap()["error"], "wasm_review_incomplete");
    for ruim in ["/", "relativa", "/nao/existe", "/etc"] {
        let e = m.activate(&review(&p, &caps, json!({"conta": {"risk": "read", "read_roots": [ruim]}}))).await.unwrap_err();
        assert_eq!(e.0, "plugin_folder_invalid", "{ruim}");
        assert_eq!(m.store.get("teste").unwrap()["state"], "disabled", "escolha a refazer, não defeito");
    }
    // pasta ou valor sem a permissão marcada não passam
    let notas = tempfile::tempdir().unwrap();
    let pasta = notas.path().to_str().unwrap();
    assert_eq!(m.activate(&review(&p, &["wasm:conta"], json!({"conta": {"risk": "read", "read_roots": [pasta]}}))).await.unwrap_err().0, "plugin_grant_invalid");
    assert_eq!(m.activate(&review(&p, &caps, json!({"conta": {"risk": "read", "read_roots": [pasta], "config": {"nome": "x"}}}))).await.unwrap_err().0, "plugin_grant_invalid");

    assert_eq!(m.activate(&review(&p, &caps, json!({"conta": {"risk": "read", "read_roots": [pasta]}}))).await.unwrap()["state"], "active");
    // o módulo de teste lê o caminho que recebe como entrada; aqui a entrada é o JSON dos argumentos
    let out = run(&m, &name, json!({"entrada": "x"})).await;
    assert_eq!(out["codigo"], "wasm_plugin_error");
    assert!(out["erro"].as_str().unwrap().starts_with("sandbox:"), "{out}");
}

#[test]
fn manifesto_de_modulo_e_conferido() {
    let base = |wasm: Value, caps: Value| json!({"id": "a", "version": "1.0.0", "name": "A", "description": "d", "license": "MIT", "wasm": wasm, "capabilities": caps}).to_string();
    let ok = json!([{"id": "m", "module": "m.wasm", "description": "d", "risk": "read"}]);
    assert!(parse_manifest(base(ok.clone(), json!(["wasm:m", "wasm-read:m", "wasm-config:m:chave"])).as_bytes()).is_ok());
    for (wasm, caps, code) in [
        (ok.clone(), json!([]), "manifest_capability_invalid"),
        (ok.clone(), json!(["wasm:m", "wasm-read:outro"]), "manifest_capability_invalid"),
        (json!([{"id": "m", "module": "../m.wasm", "description": "d", "risk": "read"}]), json!(["wasm:m"]), "manifest_path_invalid"),
        (json!([{"id": "m", "module": "m.exe", "description": "d", "risk": "read"}]), json!(["wasm:m"]), "manifest_wasm_invalid"),
        (json!([{"id": "m", "module": "m.wasm", "description": "d"}]), json!(["wasm:m"]), "manifest_wasm_invalid"),
    ] {
        assert_eq!(parse_manifest(base(wasm, caps).as_bytes()).unwrap_err().0, code);
    }
    // ida e volta pelo JSON gravado
    let m = parse_manifest(base(ok, json!(["wasm:m"])).as_bytes()).unwrap();
    assert_eq!(orion_core::extensions::plugins::PluginManifest::from_value(&m.to_json()).unwrap(), m);
}
