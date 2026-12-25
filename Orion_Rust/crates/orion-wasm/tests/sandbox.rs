//! Sandbox de plugins WASM (F19.03): o plugin só alcança o contrato `orion:plugin`, com teto de
//! memória e combustível. Os plugins de teste são componentes escritos em texto (WAT), montados
//! aqui mesmo, sem binário no repositório.

use orion_wasm::{LogLevel, PluginGrants, PluginSandbox, SandboxError, SandboxLimits};
use std::collections::BTreeMap;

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

fn sandbox() -> PluginSandbox {
    PluginSandbox::new().unwrap()
}

#[test]
fn plugin_comportado_roda_e_informa_metadados() {
    let sb = sandbox();
    let p = sb.load("eco", &eco(), PluginGrants::default()).unwrap();
    let meta = p.describe().unwrap();
    assert_eq!((meta.name.as_str(), meta.version.as_str(), meta.description.as_str()), ("eco", "1.0.0", "Devolve a entrada"));
    let out = p.run("{\"ola\": \"mundo\"}").unwrap();
    assert_eq!(out.result, Ok("{\"ola\": \"mundo\"}".to_string()));
    assert!(out.fuel_used > 0);
    assert_eq!(sb.validate(&eco()).unwrap().name, "eco");
}

#[test]
fn plugin_que_tenta_abrir_socket_e_recusado_sem_afetar_o_orion() {
    let sb = sandbox();
    let err = sb.load("rede", &importa("wasi:sockets/tcp-create-socket@0.2.0", "create-tcp-socket"), PluginGrants::default()).err().unwrap();
    assert_eq!(err, SandboxError::ImportDenied("wasi:sockets/tcp-create-socket@0.2.0".into()));
    assert_eq!(err.code(), "wasm_import_denied");
    assert!(err.to_string().starts_with("sandbox:"));
    // o mesmo motor continua servindo plugins comportados
    let p = sb.load("eco", &eco(), PluginGrants::default()).unwrap();
    assert_eq!(p.run("ainda vivo").unwrap().result, Ok("ainda vivo".into()));
}

#[test]
fn plugin_que_tenta_ler_o_disco_por_wasi_e_recusado() {
    let sb = sandbox();
    let err = sb.load("disco", &importa("wasi:filesystem/preopens@0.2.0", "get-directories"), PluginGrants::default()).err().unwrap();
    assert!(matches!(err, SandboxError::ImportDenied(ref n) if n == "wasi:filesystem/preopens@0.2.0"));
    // concessão de pasta não abre o WASI: o disco só passa pelo read-file do contrato
    let dir = tempfile::tempdir().unwrap();
    let grants = PluginGrants { read_roots: vec![dir.path().to_path_buf()], ..Default::default() };
    assert!(matches!(sb.load("disco", &importa("wasi:filesystem/preopens@0.2.0", "get-directories"), grants), Err(SandboxError::ImportDenied(_))));
    assert!(matches!(sb.validate(&importa("wasi:cli/environment@0.2.0", "get-environment")), Err(SandboxError::ImportDenied(_))));
}

#[test]
fn read_file_so_le_pasta_concedida() {
    let sb = sandbox();
    let dir = tempfile::tempdir().unwrap();
    let concedida = dir.path().join("concedida");
    std::fs::create_dir(&concedida).unwrap();
    std::fs::write(concedida.join("nota.txt"), "conteudo liberado").unwrap();
    std::fs::write(dir.path().join("segredo.txt"), "nao pode").unwrap();

    // sem concessão: o plugin recebe o erro do sandbox
    let sem = sb.load("host", &usa_host(), PluginGrants::default()).unwrap();
    let out = sem.run(concedida.join("nota.txt").to_str().unwrap()).unwrap();
    assert!(out.result.as_ref().unwrap_err().starts_with("sandbox: acesso ao disco não concedido"));

    let grants = PluginGrants { read_roots: vec![concedida.clone()], ..Default::default() };
    let com = sb.load("host", &usa_host(), grants).unwrap();
    assert_eq!(com.run(concedida.join("nota.txt").to_str().unwrap()).unwrap().result, Ok("conteudo liberado".into()));
    let fora = com.run(dir.path().join("segredo.txt").to_str().unwrap()).unwrap();
    assert!(fora.result.unwrap_err().starts_with("sandbox: arquivo fora das pastas concedidas"));
    let escapando = concedida.join("..").join("segredo.txt");
    assert!(com.run(escapando.to_str().unwrap()).unwrap().result.unwrap_err().starts_with("sandbox:"));
}

#[test]
fn log_do_plugin_sai_mascarado() {
    let sb = sandbox();
    let p = sb.load("host", &usa_host(), PluginGrants::default()).unwrap();
    let out = p.run("/nao/existe").unwrap();
    assert_eq!(out.logs.len(), 1);
    assert_eq!(out.logs[0].level, LogLevel::Info);
    let msg = &out.logs[0].message;
    assert!(!msg.contains("sk-abcdefghijklmnopqrstuvwxyz0123"), "{msg}");
    assert!(!msg.contains("a@b.com"), "{msg}");
    assert!(msg.contains("***"), "{msg}");
}

#[test]
fn configuracao_so_com_concessao() {
    let sb = sandbox();
    assert_eq!(sb.load("host", &usa_host(), PluginGrants::default()).unwrap().describe().unwrap().name, "sem-config");
    let mut config = BTreeMap::new();
    config.insert("nome".to_string(), "Meu plugin".to_string());
    let p = sb.load("host", &usa_host(), PluginGrants { config, ..Default::default() }).unwrap();
    assert_eq!(p.describe().unwrap().name, "Meu plugin");
}

#[test]
fn laco_infinito_termina_por_combustivel() {
    let sb = PluginSandbox::with_limits(SandboxLimits { fuel: 5_000_000, ..Default::default() }).unwrap();
    let p = sb.load("laco", &wat::parse_str(sem_importacoes("(loop $l (br $l)) (unreachable)")).unwrap(), PluginGrants::default()).unwrap();
    let err = p.run("x").unwrap_err();
    assert_eq!(err, SandboxError::OutOfFuel);
    assert_eq!(err.code(), "wasm_out_of_fuel");
    // a próxima chamada começa com combustível novo e o motor segue de pé
    assert_eq!(sb.load("eco", &eco(), PluginGrants::default()).unwrap().run("ok").unwrap().result, Ok("ok".into()));
}

#[test]
fn memoria_acima_de_64_mb_e_recusada() {
    let sb = sandbox();
    // pede 1024 páginas de 64 KB (64 MB) a mais, em cima da página inicial
    let guloso = sem_importacoes("(drop (memory.grow (i32.const 1024))) (unreachable)");
    let p = sb.load("guloso", &wat::parse_str(guloso).unwrap(), PluginGrants::default()).unwrap();
    let err = p.run("x").unwrap_err();
    assert_eq!(err, SandboxError::MemoryLimit(64 * 1024 * 1024));
    // até o teto passa
    let cabe = sem_importacoes(&format!("(drop (memory.grow (i32.const 1000))) {ECO}"));
    assert_eq!(sb.load("cabe", &wat::parse_str(cabe).unwrap(), PluginGrants::default()).unwrap().run("ok").unwrap().result, Ok("ok".into()));
}

#[test]
fn o_teto_de_memoria_vale_para_a_soma_das_memorias() {
    // cada memória cabe sozinha no teto (62,5 MB); as três juntas, não
    let extras = "(core module $x (memory 1000)) (core instance (instantiate $x)) (core instance (instantiate $x)) (core instance (instantiate $x))\n  (core module $main";
    let wat = sem_importacoes(ECO).replace("(core module $main", extras);
    let p = sandbox().load("soma", &wat::parse_str(wat).unwrap(), PluginGrants::default()).unwrap();
    assert_eq!(p.run("x").unwrap_err(), SandboxError::MemoryLimit(64 * 1024 * 1024));
}

#[test]
fn memoria_inicial_grande_demais_nao_instancia() {
    let sb = sandbox();
    let wat = sem_importacoes(ECO).replace(r#"(memory (export "memory") 1)"#, r#"(memory (export "memory") 2000)"#).replace(r#"(import "libc" "memory" (memory 1))"#, r#"(import "libc" "memory" (memory 2000))"#);
    let p = sb.load("grande", &wat::parse_str(wat).unwrap(), PluginGrants::default()).unwrap();
    assert!(matches!(p.run("x"), Err(SandboxError::MemoryLimit(_))));
    assert!(matches!(sb.validate(&wat::parse_str(sem_importacoes(ECO).replace("1)\n    (global", "2000)\n    (global")).unwrap()), Err(SandboxError::MemoryLimit(_))));
}

#[test]
fn trap_do_plugin_vira_erro_do_sandbox() {
    let sb = sandbox();
    let p = sb.load("quebra", &wat::parse_str(sem_importacoes("(unreachable)")).unwrap(), PluginGrants::default()).unwrap();
    let err = p.run("x").unwrap_err();
    assert!(matches!(err, SandboxError::Trap(_)), "{err:?}");
    assert_eq!(err.code(), "wasm_trap");
}

#[test]
fn binario_invalido_e_contrato_errado_sao_recusados() {
    let sb = sandbox();
    assert!(matches!(sb.load("lixo", b"isto nao e wasm", PluginGrants::default()), Err(SandboxError::Invalid(_))));
    // módulo core puro não é componente
    let core = wat::parse_str("(module (func (export \"run\")))").unwrap();
    assert!(matches!(sb.load("core", &core, PluginGrants::default()), Err(SandboxError::Invalid(_))));
    // componente sem `describe`
    let sem_describe = r#"(component
      (core module $m (func (export "f") (result i32) (i32.const 1)))
      (core instance $i (instantiate $m))
      (func (export "run") (result u32) (canon lift (core func $i "f"))))"#;
    assert!(matches!(sb.load("incompleto", &wat::parse_str(sem_describe).unwrap(), PluginGrants::default()), Err(SandboxError::Contract(_))));
}

#[test]
fn entrada_grande_demais_e_recusada_antes_de_rodar() {
    let sb = sandbox();
    let p = sb.load("eco", &eco(), PluginGrants::default()).unwrap();
    let grande = "a".repeat(orion_wasm::MAX_IO_BYTES + 1);
    assert_eq!(p.run(&grande).unwrap_err(), SandboxError::TooLarge(orion_wasm::MAX_IO_BYTES));
}
