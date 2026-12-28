//! Ponto de restauração por tarefa (F04.14) pelas ferramentas de verdade: o que `escrever_arquivo`,
//! `organizar_pasta` e `renomear_em_lote` mudam dentro da tarefa de uma sessão volta inteiro.
use orion_core::tools::files_extra::files_extra_tools;
use orion_core::tools::fs_tools::fs_tools;
use orion_core::tools::Tool;
use orion_store::DataScope;
use serde_json::{json, Map, Value};

fn ferramenta(l: &[Tool], nome: &str) -> Tool {
    l.iter().find(|t| t.name == nome).cloned().unwrap()
}

async fn rodar(t: &Tool, sessao: &str, args: Value) -> Value {
    let a: Map<String, Value> = args.as_object().cloned().unwrap();
    let escopo = DataScope { session_id: Some(sessao.into()), ..Default::default() };
    let r = orion_store::scope::scoped(escopo, t.run(a)).await;
    serde_json::from_str(&r).unwrap()
}

#[tokio::test]
async fn tarefa_que_escreve_organiza_e_renomeia_volta_inteira() {
    let d = tempfile::tempdir().unwrap();
    let raiz = d.path().canonicalize().unwrap();
    orion_core::checkpoints::configurar(raiz.join("dados/checkpoints"));
    let pasta = raiz.join("trabalho");
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("notas.txt"), "original").unwrap();
    std::fs::write(pasta.join("foto.png"), "png").unwrap();
    std::fs::write(pasta.join("relatorio.pdf"), "pdf").unwrap();

    let fs = fs_tools(None);
    let extra = files_extra_tools(vec![]);
    let (escrever, organizar, renomear) = (ferramenta(&fs, "escrever_arquivo"), ferramenta(&fs, "organizar_pasta"), ferramenta(&extra, "renomear_em_lote"));

    let id = orion_core::checkpoints::abrir("s1", "Arrumar a pasta de trabalho", false).unwrap();
    let r = rodar(&escrever, "s1", json!({"path": pasta.join("notas.txt"), "conteudo": "reescrito"})).await;
    assert_eq!(r["ok"], true, "{r}");
    rodar(&escrever, "s1", json!({"path": pasta.join("novo.md"), "conteudo": "# novo"})).await;
    let r = rodar(&renomear, "s1", json!({"pasta": pasta, "prefixo": "2026 - ", "extensao": "pdf", "aplicar": true})).await;
    assert_eq!(r["renomeados"], 1, "{r}");
    let r = rodar(&organizar, "s1", json!({"path": pasta, "criterio": "tipo"})).await;
    assert_eq!(r["ok"], true, "{r}");
    // escrita de outra sessão, sem tarefa aberta, não entra no ponto
    rodar(&escrever, "s2", json!({"path": raiz.join("fora.txt"), "conteudo": "x"})).await;
    orion_core::checkpoints::fechar("s1");

    let p = orion_core::checkpoints::listar().into_iter().find(|p| p.id == id).unwrap();
    assert_eq!(p.nome, "Arrumar a pasta de trabalho");
    assert_eq!(p.mudancas, 4);
    assert!(!pasta.join("notas.txt").exists(), "organizar_pasta moveu tudo para subpastas");

    let (resumo, rel) = orion_core::checkpoints::restaurar(&id).unwrap();
    assert!(!rel.parcial(), "{resumo}");
    assert_eq!(std::fs::read_to_string(pasta.join("notas.txt")).unwrap(), "original");
    assert_eq!(std::fs::read_to_string(pasta.join("foto.png")).unwrap(), "png");
    assert_eq!(std::fs::read_to_string(pasta.join("relatorio.pdf")).unwrap(), "pdf");
    assert!(!pasta.join("novo.md").exists());
    assert!(raiz.join("fora.txt").exists());
}
