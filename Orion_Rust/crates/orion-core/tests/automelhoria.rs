//! Automelhoria de inteligência (F26.05, ADR 0012) de ponta a ponta, num banco com uso simulado:
//! pedidos com `#pesado`/`#rapido`, respostas aprovadas e notas do vault usadas nas respostas.
//! Mede antes e depois, confere que nenhum caso fixo piorou, que o histórico guarda a versão e que
//! voltar ao padrão desfaz o ajuste. Roda sem rede e sem modelo.

use orion_ai::router::{classificar_com, RouterParams, PESADO, RAPIDO};
use orion_core::learning::cases::{colher, fixos};
use orion_core::learning::score::{avaliar, nota_do_caso, Ambiente};
use orion_core::learning::{Knobs, Learner};
use orion_store::search::SearchTuning;
use orion_store::Store;
use serde_json::json;
use std::sync::Arc;

/// Um turno: pedido, resposta com a proveniência que o agente grava e, se houver, a nota.
fn turno(st: &Store, sid: &str, pedido: &str, resposta: &str, camada: Option<&str>, memoria: &[(&str, i64)], nota: Option<i8>) {
    st.add_message(sid, "user", pedido, None, None).unwrap();
    let mut prov = json!({"persona": "teste"});
    if let Some(c) = camada {
        let motivo = if pedido.trim_start().starts_with('#') { format!("forçado por {}", pedido.split_whitespace().next().unwrap()) } else { "pergunta ou comando curto".into() };
        prov["roteamento"] = json!({"camada": c, "motivo": motivo});
    }
    if !memoria.is_empty() {
        prov["memoria"] = json!(memoria.iter().map(|(t, id)| json!({"tipo": t, "id": id, "fonte": "teste"})).collect::<Vec<_>>());
    }
    let a = st.add_message(sid, "assistant", resposta, Some(&prov), None).unwrap();
    if let Some(n) = nota {
        st.set_message_feedback("chat", sid, a.id, Some(n)).unwrap();
    }
}

fn chunk_de(st: &Store, fonte: &str) -> i64 {
    st.query("SELECT c.id FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.source=? ORDER BY c.id LIMIT 1", &[&fonte]).unwrap()[0]["id"].as_i64().unwrap()
}

/// Uso de um mês de alguém que programa: cola erros e pede `#pesado`, aprova respostas curtas no
/// rápido e consulta as notas do vault, enquanto fatos parecidos (sem a resposta) competem na busca.
fn uso_simulado() -> Arc<Store> {
    let st = Arc::new(Store::open(":memory:").unwrap());
    let s = st.new_session("chat", Some("uso"), None).unwrap();
    let sid = s.id.as_str();
    // erros colados que o roteador padrão manda ao rápido (só o sinal de código, 2 pontos)
    let erros = [
        "Error: cannot borrow `estado` as mutable because it is also borrowed as immutable",
        "Traceback (most recent call last):\n  File \"precos.py\", line 14\nKeyError: 'valor'",
        "Error: ENOENT: no such file or directory, open 'config.json'",
        "Exception: connection refused ao conectar no Postgres local",
        "Traceback (most recent call last):\n  File \"bot.py\", line 3\nModuleNotFoundError: No module named 'telebot'",
        "Error: listen EADDRINUSE: address already in use :::5173",
        "Error: failed to run custom build command for `openssl-sys`",
        "Traceback (most recent call last):\n  File \"main.py\", line 88\nTypeError: 'NoneType' object is not subscriptable",
    ];
    for e in erros {
        turno(&st, sid, &format!("#pesado {e}"), "A causa é esta, e a correção é esta outra.", Some(PESADO), &[], None);
    }
    // pedidos curtos aprovados no rápido
    for p in ["que horas abre a farmácia?", "qual meu próximo compromisso?", "toca lo-fi", "quanto é 15% de 80?", "abre o VS Code", "lembra de pagar a internet sexta"] {
        turno(&st, sid, p, "Pronto.", Some(RAPIDO), &[], Some(1));
    }
    // pedidos de trabalho aprovados no pesado
    for p in [
        "refatore a função de login para separar a validação do acesso ao banco e explique",
        "compare Dioxus e Tauri para o app do Orion, com prós e contras",
        "planeje a migração do banco para o SQLCipher passo a passo",
    ] {
        turno(&st, sid, p, "Segue a análise.", Some(PESADO), &[], Some(1));
    }
    // um pedido que nenhum ajuste permitido leva ao pesado (vira proposta para a fila F26.01)
    turno(&st, sid, "#pesado por que só falha aqui?", "Vamos ver.", Some(PESADO), &[], None);

    // notas do vault com a resposta e fatos parecidos que não a têm
    let notas = [
        ("vault/orion/deploy.md", "# Deploy do Orion\nO instalador assinado sai do workflow release com a chave minisign guardada no cofre do GitHub. O feed latest.json fica no Releases."),
        ("vault/bredas/backup.md", "# Backup Firebird na Bredas\nO backup roda com gbak às 23h e a cópia vai para o NAS no compartilhamento backups-erp, guardada por 30 dias."),
        ("vault/faculdade/precifly.md", "# PreciFly\nA apresentação final do PreciFly é na sala 12 do bloco B, com o Matheus abrindo e a demo do painel de preços no fim."),
        ("vault/casa/internet.md", "# Internet de casa\nO roteador é um Archer C6 e a senha do painel fica no cofre; a operadora atende pelo protocolo no app."),
    ];
    for (fonte, corpo) in notas {
        st.index_document(fonte, fonte, corpo).unwrap();
    }
    for f in [
        "O Antônio quer automatizar o deploy do Orion no futuro.",
        "O Antônio faz backup do Firebird na Bredas toda semana com o pessoal do suporte.",
        "O PreciFly é o projeto da faculdade com o time DevCore e tem apresentação final.",
        "A internet de casa às vezes cai à noite e o Antônio reclama da operadora.",
    ] {
        st.add_fact(f, "conversa", None).unwrap();
    }
    let perguntas = [
        ("como sai o instalador assinado do deploy do Orion?", "vault/orion/deploy.md", "Sai do workflow release, assinado com a chave minisign do cofre do GitHub, e o latest.json fica no Releases."),
        ("para onde vai a cópia do backup do Firebird na Bredas?", "vault/bredas/backup.md", "Vai para o NAS, no compartilhamento backups-erp, e fica 30 dias; o gbak roda às 23h."),
        ("onde é a apresentação final do PreciFly?", "vault/faculdade/precifly.md", "Na sala 12 do bloco B; o Matheus abre e a demo do painel fica no fim."),
        ("qual o modelo do roteador da internet de casa?", "vault/casa/internet.md", "É um Archer C6; a senha do painel está no cofre."),
    ];
    for (pergunta, fonte, resposta) in perguntas {
        let id = chunk_de(&st, fonte);
        turno(&st, sid, pergunta, resposta, Some(RAPIDO), &[("chunk", id)], Some(1));
    }
    st
}

#[test]
fn colheita_monta_os_casos_certos_sem_guardar_texto() {
    let st = uso_simulado();
    let c = colher(&st);
    assert_eq!(c.sinais.camada_forcada, 9);
    assert_eq!(c.sinais.positivos, 13);
    let rotas = c.casos.iter().filter(|x| x.familia == orion_core::learning::cases::Familia::Rota).count();
    let memoria = c.casos.len() - rotas;
    // 9 com #pesado, 6 curtos e 3 de trabalho aprovados, e as 4 perguntas da memória (aprovadas no rápido)
    assert_eq!(rotas, 9 + 6 + 3 + 4);
    assert_eq!(memoria, 4, "as 4 respostas aprovadas usaram a nota do vault");
    // nada foi gravado no banco pela colheita
    assert!(st.meta_get(orion_core::learning::history::CHAVE).is_none());
}

#[test]
fn rodada_melhora_sem_piorar_nenhum_caso_e_volta_ao_padrao() {
    let st = uso_simulado();
    let fixos_v = fixos();
    let amb = Ambiente::novo(Some(st.clone()));
    let learner = Learner::new(st.clone());
    learner.carregar();
    let r = learner.rodar("manual").expect("rodada");
    let depois = r.candidato.clone().expect("candidato medido");
    println!(
        "antes: geral {:.1} rota {:.1} memoria {:.1} | depois: geral {:.1} rota {:.1} memoria {:.1} | {} aprendidos, {} fixos | {}",
        r.antes.geral * 100.0,
        r.antes.rota.unwrap() * 100.0,
        r.antes.memoria.unwrap() * 100.0,
        depois.geral * 100.0,
        depois.rota.unwrap() * 100.0,
        depois.memoria.unwrap() * 100.0,
        r.casos_aprendidos,
        r.casos_fixos,
        r.motivo
    );
    let versao = r.aplicada.expect(&r.motivo);
    assert!(depois.geral > r.antes.geral);
    let hist = learner.historico();
    assert_eq!(hist.ativa, versao);
    let novo = hist.ativa_knobs();
    println!("mudou: {}", Knobs::default().diferencas(&novo).join("; "));
    let refs: Vec<_> = fixos_v.iter().collect();
    let (f0, n0) = avaliar(&Knobs::default(), &refs, &amb);
    let (f1, _) = avaliar(&novo, &refs, &amb);
    println!("só os fixos: {:.1} → {:.1}", f0.geral * 100.0, f1.geral * 100.0);
    for (c, n) in fixos_v.iter().zip(&n0) {
        if *n < 1.0 {
            println!("  fixo abaixo de 1 no padrão ({n:.2}): {}", c.consulta.lines().next().unwrap_or(""));
        }
    }
    assert_ne!(novo, Knobs::default());
    // nenhum caso fixo piorou
    for c in &fixos_v {
        assert!(nota_do_caso(&novo, c, &amb) >= nota_do_caso(&Knobs::default(), c, &amb), "piorou: {}", c.consulta);
    }
    // os parâmetros novos valem no turno: o erro colado vai ao pesado
    let erro = "Error: thread 'main' panicked at 'index out of bounds'";
    assert_eq!(classificar_com(erro, 0, &RouterParams::default()).camada, RAPIDO);
    assert_eq!(classificar_com(erro, 0, &learner.live.roteador()).camada, PESADO);
    assert_eq!(st.search_tuning(), novo.busca);
    // o pedido sem sinal nenhum não tem ajuste que resolva: fica como proposta
    assert!(r.sem_solucao.rota >= 1);
    // voltar ao padrão cria uma versão nova e desfaz tudo
    let v = learner.voltar(0).unwrap();
    assert_eq!(v.origem, "voltar");
    assert_eq!(learner.historico().ativa, v.numero);
    assert_eq!(learner.live.roteador(), RouterParams::default());
    assert_eq!(st.search_tuning(), SearchTuning::default());
    assert!(learner.historico().versoes.iter().any(|x| x.numero == versao), "a versão antiga continua no histórico");
}

#[test]
fn sem_uso_so_mede_e_nao_muda_nada() {
    let st = Arc::new(Store::open(":memory:").unwrap());
    let learner = Learner::new(st.clone());
    let r = learner.rodar("diaria").unwrap();
    assert!(r.aplicada.is_none());
    assert!(r.motivo.contains("poucos casos"));
    assert_eq!(learner.historico().ativa, 0);
    let todos = fixos();
    let refs: Vec<_> = todos.iter().collect();
    let (n, _) = avaliar(&Knobs::default(), &refs, &Ambiente::novo(None));
    assert_eq!(r.antes.geral, n.geral);
}

/// Uma rodada com `erros` de `total` pedidos do roteador que nenhum ajuste acerta.
fn rodada_com_rota(erros: usize, total: usize) -> orion_core::learning::Rodada {
    serde_json::from_value(json!({
        "em": 0.0, "origem": "diaria", "antes": {}, "motivo": "nenhum ajuste melhorou sem piorar algum caso",
        "aprendidos": {"rota": total}, "sem_solucao": {"rota": erros},
    }))
    .unwrap()
}

#[test]
fn proposta_vai_para_a_fila_fecha_sozinha_e_nunca_vira_pr_automatico() {
    use orion_core::automelhoria_pr::{ponte::FilaDaAutomelhoria, Fila};
    use orion_core::learning::evidence::evidencias;
    use orion_core::self_improve::queue::Filter;
    use orion_core::self_improve::scan::SelfImprove;

    // o repositório de verdade: o local da evidência precisa existir nele
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap();
    let dados = tempfile::tempdir().unwrap();
    let si = SelfImprove::new(Arc::new(Store::open(":memory:").unwrap()), Default::default(), dados.path(), Some(raiz.to_path_buf()));
    let com_erro = || evidencias(&rodada_com_rota(8, 40));

    // desligada (o padrão), nada entra
    assert_eq!(si.register_evaluations(com_erro()), 0);
    assert!(si.queue.list(&Filter::default()).is_empty());

    si.set_enabled(true);
    assert_eq!(si.register_evaluations(com_erro()), 1);
    assert_eq!(si.register_evaluations(com_erro()), 1, "a segunda rodada soma na mesma sugestão");
    let itens = si.queue.list(&Filter::default());
    assert_eq!(itens.len(), 1);
    let i = &itens[0];
    assert_eq!((i.category.as_str(), i.status.as_str(), i.occurrences), ("intelligence", "open", 2));
    assert_eq!((i.path.as_str(), i.symbol.as_str()), ("Orion_Rust/crates/orion-ai/src/router.rs", "fn classificar_com"));
    assert!(i.title.contains("0.800 contra 1.000") && i.confidence >= 0.7, "{} ({})", i.title, i.confidence);

    // só contagens: sem caso concreto, o PR automático não pega e a sugestão continua aberta para você
    let fila = FilaDaAutomelhoria { queue: si.queue.clone(), confianca_minima: 0.7 };
    assert!(fila.proximo().is_none());
    assert_eq!(si.queue.get(i.id).unwrap().status, "open");

    // a rodada seguinte não tem mais a proposta: resolvida
    si.register_evaluations(evidencias(&rodada_com_rota(0, 40)));
    assert_eq!(si.queue.get(i.id).unwrap().status, "resolved");
    si.set_enabled(false);
}
