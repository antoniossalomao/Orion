//! MCP Apps (F19.04): instâncias das interfaces que servidores MCP anexam às ferramentas.
//!
//! Quando o agente chama uma ferramenta MCP que anuncia `_meta.ui.resourceUri`, o Orion lê o recurso
//! `ui://` do mesmo servidor, confere o HTML (`orion_mcp::apps::extrair_html`) e guarda aqui uma
//! instância: documento isolado, argumentos e resultado. O resultado que vai ao modelo ganha só o id
//! (`app_mcp`), e o chat mostra a interface pelo id. As últimas [`MAX_INSTANCIAS`] ficam na memória; a
//! que apareceu numa conversa também é guardada no banco ([`arquivar`]) para voltar com o histórico, e
//! sai com a conversa.
//!
//! A interface roda isolada e sem rede, e o que ela pede passa por [`orion_mcp::apps::interpretar`]
//! e pela política (REGRAS.md: conteúdo externo é dado, não instrução). Leitura roda direto; escrita só
//! depois de um cartão no painel da interface, a cada vez ([`avaliar`] e [`decidir`]; REGRAS.md:
//! interface de MCP App roda isolada, sem rede, e só escreve com o seu cartão).

use orion_mcp::apps::{documento_seguro, extrair_html, resultado_para_app, UiFerramenta, ALTURA_MAX, ALTURA_MIN, ALTURA_PADRAO};
use orion_mcp::{CallResult, McpClient};
use orion_policy::approvals::{Approval, Status, SESSAO_DE_INTERFACE};
use orion_policy::{Action, Context, PolicyEngine, Risk, ToolCall};
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use orion_store::Store;

/// Interfaces guardadas ao mesmo tempo; a mais antiga sai primeiro.
pub const MAX_INSTANCIAS: usize = 32;
/// Chave do resultado da ferramenta que leva o id da interface.
pub const CHAVE: &str = "app_mcp";
/// Interfaces guardadas no banco, somando todas as conversas; a mais antiga sai primeiro.
pub const MAX_ARQUIVADAS: usize = 60;
/// Interface maior que isto (documento, argumentos e resultado) não é guardada: some ao fechar o Orion.
const MAX_ARQUIVO: usize = 2 * 1024 * 1024;
/// Chave no banco: `mcp_app:<conversa>:<ms com 14 dígitos>:<id>`. `Store::delete_session` apaga pelo começo.
const PREFIXO: &str = "mcp_app:";
const LEITURA: Duration = Duration::from_secs(20);

static ID_NO_RESULTADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""app_mcp":\{"id":"([a-f0-9]{32})""#).unwrap());

/// De onde veio a ferramenta: um servidor do `mcp.json` ou uma conexão revisada (Conectores).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// Registro único do processo.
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

/// Chaves guardadas (sem o prefixo do banco), da mais antiga para a mais nova.
fn chaves(m: &Store) -> Vec<String> {
    let Ok(linhas) = m.query("SELECT key FROM meta WHERE key LIKE 'valor:mcp\\_app:%' ESCAPE '\\'", &[]) else { return vec![] };
    let mut k: Vec<String> = linhas.iter().filter_map(|l| l.get("key")?.as_str()?.strip_prefix("valor:").map(String::from)).collect();
    // `<conversa>:<ms>:<id>`: a ordem é a do instante, não a da conversa
    k.sort_by(|a, b| a.rsplit(':').nth(1).cmp(&b.rsplit(':').nth(1)));
    k
}

/// Guarda a interface com a conversa em que apareceu. Falha aqui só tira a interface do histórico.
pub fn arquivar(m: &Store, sessao: &str, id: &str) {
    let Some(i) = APPS.obter(id).filter(|_| !sessao.is_empty()) else { return };
    let Ok(texto) = serde_json::to_string(&*i) else { return };
    if texto.len() > MAX_ARQUIVO {
        tracing::info!("interface de MCP App grande demais para o histórico ({} bytes)", texto.len());
        return;
    }
    if let Err(e) = m.meta_set(&format!("{PREFIXO}{sessao}:{:014}:{id}", (m.now() * 1000.0) as u64), Some(&texto)) {
        tracing::warn!("não guardei a interface de MCP App: {e}");
        return;
    }
    let k = chaves(m);
    for velha in k.iter().take(k.len().saturating_sub(MAX_ARQUIVADAS)) {
        let _ = m.meta_set(velha, None);
    }
}

/// A interface pelo id: da memória ou do banco. A que vem do banco ganha de novo a política de conteúdo
/// desta versão (duas políticas somam restrição, nunca afrouxam).
pub fn obter(m: &Store, id: &str) -> Option<Arc<Instancia>> {
    if let Some(i) = APPS.obter(id) {
        return Some(i);
    }
    let fim = format!(":{id}");
    let chave = chaves(m).into_iter().find(|k| k.ends_with(&fim))?;
    let mut i: Instancia = serde_json::from_str(&m.meta_get(&chave)?).ok().filter(|i: &Instancia| i.id == id)?;
    i.documento = documento_seguro(&i.documento);
    Some(APPS.guardar(i))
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

/// O que fazer com uma chamada pedida pela interface.
#[derive(Debug)]
pub enum Passagem {
    /// Leitura liberada pela política: roda já.
    Roda,
    /// Escrita: só roda depois do seu cartão no painel.
    Cartao(Box<Approval>),
}

const CANAL: &str = "painel da interface";

fn contexto(id: &str) -> Context {
    Context::new(format!("{SESSAO_DE_INTERFACE}{id}"))
}

/// Nega o que a interface `id` ainda espera: o painel dela foi montado de novo e o cartão antigo sumiu.
pub fn esquecer_pedidos(p: &PolicyEngine, id: &str) {
    for a in p.approvals.pending(Some(&contexto(id).session_id), false) {
        let _ = p.approvals.decide(&a.id, false, CANAL, "sistema");
    }
}

/// Chamada da interface `id` à ferramenta `exposta`. Leitura segue a política sem cartão; escrita sempre
/// pede cartão, mesmo com autorização permanente, e um de cada vez; o resto é recusado e vai pelo chat.
pub fn avaliar(p: &PolicyEngine, id: &str, exposta: &str, args: &Map<String, Value>) -> Result<Passagem, String> {
    if !p.tool_enabled(exposta) {
        return Err("ferramenta desligada".into());
    }
    let risco = p.spec(exposta).and_then(|s| s.risk);
    if !matches!(risco, Some(Risk::Read | Risk::Write)) {
        return Err("pela interface só rodam ferramentas de leitura e de escrita; peça esta pelo chat".into());
    }
    let ctx = contexto(id);
    if !p.approvals.pending(Some(&ctx.session_id), false).is_empty() {
        if risco == Some(Risk::Write) {
            return Err("já há um pedido desta interface esperando a decisão".into());
        }
    } else if risco == Some(Risk::Write) && crate::agent::truncado(args) {
        // REGRAS.md: só se aprova o que se vê inteiro
        return Err("os argumentos são longos demais para o cartão; peça pelo chat".into());
    }
    let d = p.evaluate_opts(&ToolCall::new(exposta, Value::Object(args.clone())), &ctx, false);
    match (d.action, risco) {
        (Action::Allow, Some(Risk::Read)) => Ok(Passagem::Roda),
        (Action::Allow, _) => Ok(Passagem::Cartao(Box::new(p.approvals.request(&ctx.session_id, exposta, args, "", &p.binding(exposta, &ctx))))),
        (Action::Confirm, Some(Risk::Write)) => {
            d.approval_id.and_then(|a| p.approvals.get(&a)).map(|a| Passagem::Cartao(Box::new(a))).ok_or_else(|| "aprovação inexistente".into())
        }
        (acao, _) => {
            if let (Action::Confirm, Some(a)) = (acao, d.approval_id.as_ref()) {
                let _ = p.approvals.decide(a, false, CANAL, "sistema");
            }
            Err(format!("negado pela política: {}", d.reason))
        }
    }
}

/// O seu clique no cartão da interface `id`. Aprovado, devolve os argumentos guardados no pedido (nunca os
/// da janela), para rodar uma única vez; a política é conferida de novo na hora.
pub fn decidir(p: &PolicyEngine, id: &str, pedido: &str, exposta: &str, aprovado: bool) -> Result<Map<String, Value>, String> {
    let ctx = contexto(id);
    let a = p.approvals.get(pedido).filter(|a| a.session_id == ctx.session_id && a.tool == exposta).ok_or("este pedido não é desta interface")?;
    if a.status == Status::Expired {
        return Err("o pedido venceu sem decisão; faça de novo".into());
    }
    p.approvals.decide(pedido, aprovado, CANAL, "antonio").map_err(|e| e.to_string())?;
    if !aprovado {
        return Err("negado por você".into());
    }
    let d = p.evaluate_opts(&ToolCall::new(exposta, Value::Object(a.args.clone())), &ctx, true);
    if d.action == Action::Confirm {
        if let Some(novo) = d.approval_id.as_ref() {
            let _ = p.approvals.decide(novo, false, CANAL, "sistema");
        }
    }
    // com autorização permanente a política não gasta a aprovação sozinha
    let gasta = p.approvals.get(pedido).is_some_and(|x| x.status == Status::Consumed) || p.approvals.consume(&ctx.session_id, exposta, &a.args, &a.binding);
    if d.action != Action::Allow || !gasta || !p.tool_enabled(exposta) {
        return Err(format!("negado pela política: {}", if d.reason.is_empty() { "a ferramenta mudou" } else { &d.reason }));
    }
    Ok(a.args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orion_policy::{PathGuard, ToolSpec};

    fn politica() -> PolicyEngine {
        let p = PolicyEngine::new(PathGuard::default());
        for (n, r) in [("x__ler", Risk::Read), ("x__gravar", Risk::Write), ("x__rodar", Risk::Exec), ("x__apagar", Risk::Destructive)] {
            p.register_tool(ToolSpec::new(n, r), None).unwrap();
        }
        p
    }

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn cartao(p: &PolicyEngine, id: &str, a: &Map<String, Value>) -> Approval {
        match avaliar(p, id, "x__gravar", a).unwrap() {
            Passagem::Cartao(c) => *c,
            Passagem::Roda => panic!("escrita sem cartão"),
        }
    }

    #[test]
    fn escrita_pela_interface_sempre_pede_cartao_e_roda_uma_vez() {
        for permanente in [false, true] {
            let p = politica();
            p.configure_access(permanente, Default::default());
            let a = args(json!({"titulo": "Reunião"}));
            assert!(matches!(avaliar(&p, "a", "x__ler", &a), Ok(Passagem::Roda)));
            let c = cartao(&p, "a", &a);
            assert!(p.approvals.pending(None, false).is_empty(), "fora da lista geral");
            assert!(avaliar(&p, "a", "x__gravar", &args(json!({"titulo": "outro"}))).is_err(), "um de cada vez");
            assert_eq!(decidir(&p, "a", &c.id, "x__gravar", true).unwrap(), a);
            assert_eq!(p.approvals.get(&c.id).unwrap().status, Status::Consumed);
            assert!(decidir(&p, "a", &c.id, "x__gravar", true).is_err(), "uma única vez");
            assert_ne!(cartao(&p, "a", &a).id, c.id, "a mesma chamada pede outro cartão");
        }
    }

    #[test]
    fn negar_ou_trocar_o_pedido_nao_roda() {
        let p = politica();
        let a = args(json!({"n": 1}));
        let c = cartao(&p, "a", &a);
        assert!(decidir(&p, "b", &c.id, "x__gravar", true).is_err(), "cartão de outra interface");
        assert!(decidir(&p, "a", &c.id, "x__ler", true).is_err(), "outra ferramenta");
        assert!(decidir(&p, "a", &c.id, "x__gravar", false).unwrap_err().contains("negado por você"));
        assert!(decidir(&p, "a", &c.id, "x__gravar", true).is_err(), "negado não volta");
        let c = cartao(&p, "a", &a);
        esquecer_pedidos(&p, "a");
        assert!(decidir(&p, "a", &c.id, "x__gravar", true).is_err(), "painel remontado");
        let c = cartao(&p, "a", &a);
        p.configure_access(false, ["x__gravar".to_string()].into());
        assert!(decidir(&p, "a", &c.id, "x__gravar", true).is_err(), "desligada depois do pedido");
    }

    #[test]
    fn pedido_vencido_nao_roda() {
        let agora = Arc::new(Mutex::new(1000.0));
        let relogio = agora.clone();
        let p = politica().with_approvals(Arc::new(orion_policy::ApprovalStore::new(600, Arc::new(move || *relogio.lock()))));
        let c = cartao(&p, "a", &args(json!({})));
        *agora.lock() = 1601.0;
        assert!(decidir(&p, "a", &c.id, "x__gravar", true).unwrap_err().contains("venceu"));
    }

    #[test]
    fn comando_exclusao_e_argumento_cortado_vao_pelo_chat() {
        let p = politica();
        p.configure_access(true, Default::default());
        for n in ["x__rodar", "x__apagar", "x__nao_existe"] {
            assert!(avaliar(&p, "a", n, &Map::new()).is_err(), "{n}");
        }
        assert!(avaliar(&p, "a", "x__gravar", &args(json!({"t": "x".repeat(2001)}))).unwrap_err().contains("longos demais"));
        assert!(p.approvals.pending(Some("mcp-app:a"), false).is_empty(), "nenhum cartão nasceu");
    }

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
    fn a_interface_volta_com_a_conversa_e_sai_com_ela() {
        let m = Store::open(":memory:").unwrap();
        let s = m.new_session("local", None, None).unwrap();
        let id = "cccccccccccccccccccccccccccccccc";
        // só no banco: grava direto, como se o Orion tivesse sido reaberto
        let mut i = inst(id, "mcp_painel");
        i.documento = "<p>sem política</p>".into();
        m.meta_set(&format!("{PREFIXO}{}:{:014}:{id}", s.id, 5), Some(&serde_json::to_string(&i).unwrap())).unwrap();
        let v = obter(&m, id).expect("volta do banco");
        assert_eq!(v.ferramenta, "painel");
        assert!(v.documento.starts_with("<!DOCTYPE html><meta http-equiv=\"Content-Security-Policy\""), "a política volta na frente");
        assert!(obter(&m, "dddddddddddddddddddddddddddddddd").is_none());

        APPS.guardar(inst("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", "mcp_painel"));
        arquivar(&m, &s.id, "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee");
        arquivar(&m, "outra", "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee");
        assert_eq!(chaves(&m).len(), 3);
        m.archive_session(&s.id).unwrap();
        m.delete_session("local", &s.id).unwrap();
        assert_eq!(chaves(&m).len(), 1, "só a da outra conversa ficou");
    }

    #[test]
    fn o_banco_guarda_as_mais_novas() {
        let m = Store::open(":memory:").unwrap();
        for n in 0..MAX_ARQUIVADAS + 3 {
            m.meta_set(&format!("{PREFIXO}s{}:{n:014}:{n:032x}", n % 7), Some("{}")).unwrap();
        }
        APPS.guardar(inst("ffffffffffffffffffffffffffffffff", "x"));
        arquivar(&m, "s", "ffffffffffffffffffffffffffffffff");
        let k = chaves(&m);
        assert_eq!(k.len(), MAX_ARQUIVADAS);
        assert!(k[0].ends_with(&format!("{:032x}", 4)), "{}", k[0]);
        assert!(k.last().unwrap().ends_with("ffff"));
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
