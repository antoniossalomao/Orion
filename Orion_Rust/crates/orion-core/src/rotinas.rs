//! Rotinas (E9.1; REGRAS.md: automação sua vale pelo arquivo concedido): uma sequência de passos
//! que você escreveu e concedeu.
//!
//! `<dados>/rotinas/<nome>.yaml` com `descricao`, `gatilhos`, `liberar` e `passos`. Quem decide o
//! que roda é o arquivo, não o modelo. Passo de leitura roda direto; `controlar_midia` e, se a
//! rotina listar em `liberar`, `abrir_app` rodam direto com os argumentos fixos do arquivo; tudo o
//! mais vira o pedido de aprovação de sempre (botão) e a rotina para ali. Cada passo vai ao audit.

use crate::automacao::{hash_do_arquivo, yaml_para_json, Concessoes};
use crate::modos::Modos;
use crate::tools::registry::ToolRegistry;
use orion_policy::{PolicyEngine, Risk};
use orion_store::ops::Operations;
use orion_store::Store;
use parking_lot::{Mutex, RwLock};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use unicode_normalization::UnicodeNormalization;

static NOME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9_-]{0,31}$").unwrap());
static HORARIO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([01]\d|2[0-3]):[0-5]\d$").unwrap());
static FERRAMENTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_]{0,63}$").unwrap());
pub const MAX_ARQUIVO: u64 = 16 * 1024;
pub const MAX_PASSOS: usize = 20;
/// Rodam direto em qualquer rotina concedida.
pub const DIRETAS: [&str; 1] = ["controlar_midia"];
/// Só se a rotina listar em `liberar`.
pub const LIBERAVEIS: [&str; 1] = ["abrir_app"];
pub const TIPO: &str = "rotina";
/// O não perturbe segura estes.
pub const GATILHOS_AUTOMATICOS: [&str; 4] = ["palmas", "tecla", "horario", "pasta"];
/// F12.06: caminho da pasta vigiada (o gatilho `pasta` aceita mais que os 80 de um valor comum).
pub const MAX_CAMINHO_PASTA: usize = 400;

pub fn normalizar_frase(texto: &str) -> String {
    let sem: String = texto.to_lowercase().nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect();
    let limpo: String = sem.chars().map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ' { c } else { ' ' }).collect();
    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gatilho {
    pub tipo: String,
    #[serde(default)]
    pub valor: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Passo {
    #[serde(default)]
    pub ferramenta: Option<String>,
    #[serde(default)]
    pub argumentos: Map<String, Value>,
    #[serde(default)]
    pub falar: Option<String>,
    #[serde(default)]
    pub briefing: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rotina {
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub gatilhos: Vec<Gatilho>,
    #[serde(default)]
    pub liberar: Vec<String>,
    pub passos: Vec<Passo>,
}

impl Rotina {
    pub fn validar(&self) -> Result<(), String> {
        if self.descricao.chars().count() > 200 || self.gatilhos.len() > 10 || self.liberar.len() > 5 {
            return Err("campo fora do limite".into());
        }
        if self.passos.is_empty() || self.passos.len() > MAX_PASSOS {
            return Err(format!("passos: entre 1 e {MAX_PASSOS}"));
        }
        for g in &self.gatilhos {
            if !["frase", "palmas", "tecla", "telegram", "horario", "pasta"].contains(&g.tipo.as_str()) {
                return Err(format!("gatilhos: tipo '{}' inválido", g.tipo));
            }
            let limite = if g.tipo == "pasta" { MAX_CAMINHO_PASTA } else { 80 };
            if g.valor.as_ref().is_some_and(|v| v.chars().count() > limite) {
                return Err("gatilhos: valor grande demais".into());
            }
            if g.tipo == "pasta" {
                let v = g.valor.as_deref().unwrap_or("").trim();
                if !(v.starts_with('~') || std::path::Path::new(v).is_absolute()) {
                    return Err("gatilho 'pasta' precisa de um caminho completo ou começando com ~ (ex.: ~/Downloads)".into());
                }
            }
            if g.tipo == "frase" && g.valor.as_deref().is_none_or(|v| normalizar_frase(v).is_empty()) {
                return Err("gatilho 'frase' precisa de um valor".into());
            }
            if g.tipo == "horario" && g.valor.as_deref().is_none_or(|v| !HORARIO.is_match(v.trim())) {
                return Err("gatilho 'horario' precisa de um valor HH:MM (ex.: 08:45)".into());
            }
        }
        if let Some(ruim) = self.liberar.iter().find(|x| !LIBERAVEIS.contains(&x.as_str())) {
            return Err(format!("'liberar' só aceita: {} (não {ruim})", LIBERAVEIS.join(", ")));
        }
        for p in &self.passos {
            if p.ferramenta.as_ref().is_some_and(|f| !FERRAMENTA.is_match(f)) || p.falar.as_ref().is_some_and(|f| f.chars().count() > 500) {
                return Err("passo inválido".into());
            }
            let tipos = [p.ferramenta.is_some(), p.falar.is_some(), p.briefing == Some(true)];
            if tipos.iter().filter(|t| **t).count() != 1 {
                return Err("cada passo tem exatamente um de: ferramenta, falar, briefing".into());
            }
            if !p.argumentos.is_empty() && p.ferramenta.is_none() {
                return Err("'argumentos' só vale com 'ferramenta'".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct Carregada {
    pub nome: String,
    pub arquivo: PathBuf,
    pub hash: String,
    pub rotina: Option<Rotina>,
    pub erro: Option<String>,
    /// concedida | mudou | sem_concessao
    pub estado: &'static str,
}

#[derive(Debug, Clone)]
pub struct Resultado {
    pub nome: String,
    /// concluida | aguardando_aprovacao | recusada | falhou | nao_concedida
    pub status: String,
    pub passos: Vec<Value>,
    pub aprovacao_id: Option<String>,
    pub motivo: String,
}

impl Resultado {
    fn novo(nome: &str, status: &str, motivo: &str) -> Self {
        Resultado { nome: nome.into(), status: status.into(), passos: vec![], aprovacao_id: None, motivo: motivo.into() }
    }

    pub fn publico(&self) -> Value {
        json!({"nome": self.nome, "status": self.status, "passos": self.passos, "aprovacao_id": self.aprovacao_id, "motivo": self.motivo})
    }
}

pub struct RotinaStore {
    pub pasta: PathBuf,
    pub concessoes: Concessoes,
}

impl RotinaStore {
    pub fn new(pasta: PathBuf, memory: Arc<Store>) -> Self {
        RotinaStore { pasta, concessoes: Concessoes::new(memory) }
    }

    fn ler(&self, arquivo: &std::path::Path) -> Carregada {
        let nome = arquivo.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let r = (|| -> Result<(Rotina, String), String> {
            let meta = std::fs::symlink_metadata(arquivo).map_err(|e| e.to_string())?;
            if meta.file_type().is_symlink() || meta.len() > MAX_ARQUIVO {
                return Err("arquivo grande demais ou link".into());
            }
            let h = hash_do_arquivo(arquivo).map_err(|e| e.to_string())?;
            let y = yaml_para_json(&std::fs::read_to_string(arquivo).map_err(|e| e.to_string())?)?;
            if !y.is_object() {
                return Err("o arquivo precisa ser um mapa YAML".into());
            }
            let r: Rotina = serde_json::from_value(y).map_err(|e| e.to_string())?;
            r.validar()?;
            Ok((r, h))
        })();
        match r {
            Ok((rotina, h)) => {
                let estado = self.concessoes.estado(TIPO, &nome, &h);
                Carregada { nome, arquivo: arquivo.into(), hash: h, rotina: Some(rotina), erro: None, estado }
            }
            Err(e) => Carregada { nome, arquivo: arquivo.into(), hash: String::new(), rotina: None, erro: Some(e.chars().take(300).collect()), estado: "sem_concessao" },
        }
    }

    pub fn listar(&self) -> Vec<Carregada> {
        let Ok(rd) = std::fs::read_dir(&self.pasta) else { return vec![] };
        let mut arqs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "yaml") && p.is_file()).collect();
        arqs.sort();
        arqs.iter().filter(|a| a.file_stem().is_some_and(|s| NOME.is_match(&s.to_string_lossy()))).map(|a| self.ler(a)).collect()
    }

    pub fn obter(&self, nome: &str) -> Option<Carregada> {
        if !NOME.is_match(nome) {
            return None;
        }
        let a = self.pasta.join(format!("{nome}.yaml"));
        a.is_file().then(|| self.ler(&a))
    }

    /// `Ok(None)`: não existe.
    pub fn conceder(&self, nome: &str) -> Result<Option<Carregada>, String> {
        let Some(c) = self.obter(nome) else { return Ok(None) };
        if c.rotina.is_none() {
            return Err(format!("a rotina '{nome}' tem erro: {}", c.erro.unwrap_or_default()));
        }
        self.concessoes.conceder(TIPO, nome, &c.hash).map_err(|e| e.to_string())?;
        Ok(Some(self.ler(&c.arquivo)))
    }

    pub fn revogar(&self, nome: &str) -> bool {
        self.concessoes.revogar(TIPO, nome).unwrap_or(false)
    }

    /// A rotina concedida cuja frase bate exatamente (sem acento, caixa nem pontuação).
    /// Rotinas concedidas com gatilho `horario` igual a `hhmm` (F12.11). Quem roda decide o executor,
    /// que ainda confere a concessão, o pânico e o não perturbe.
    pub fn devidas(&self, hhmm: &str) -> Vec<String> {
        self.listar()
            .into_iter()
            .filter(|c| c.estado == "concedida")
            .filter(|c| c.rotina.as_ref().is_some_and(|r| r.gatilhos.iter().any(|g| g.tipo == "horario" && g.valor.as_deref().map(str::trim) == Some(hhmm))))
            .map(|c| c.nome)
            .collect()
    }

    /// F12.06: rotinas concedidas com gatilho `pasta` e a pasta (expandida) de cada uma.
    pub fn com_pasta(&self) -> Vec<(String, PathBuf)> {
        let mut v = vec![];
        for c in self.listar().into_iter().filter(|c| c.estado == "concedida") {
            let Some(r) = c.rotina.as_ref() else { continue };
            for g in r.gatilhos.iter().filter(|g| g.tipo == "pasta") {
                if let Some(p) = g.valor.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                    v.push((c.nome.clone(), crate::downloads::expandir(p)));
                }
            }
        }
        v
    }

    pub fn por_frase(&self, texto: &str) -> Option<Carregada> {
        let alvo = normalizar_frase(texto);
        if alvo.is_empty() {
            return None;
        }
        self.listar().into_iter().find(|c| c.estado == "concedida" && c.rotina.as_ref().is_some_and(|r| r.gatilhos.iter().any(|g| g.tipo == "frase" && normalizar_frase(g.valor.as_deref().unwrap_or("")) == alvo)))
    }
}

pub type Briefing = Arc<dyn Fn() -> String + Send + Sync>;

/// Roda uma rotina concedida.
pub struct Executor {
    pub store: Arc<RotinaStore>,
    pub tools: Arc<RwLock<ToolRegistry>>,
    pub policy: Arc<PolicyEngine>,
    pub memory: Arc<Store>,
    pub ops: Arc<Operations>,
    pub briefing: Option<Briefing>,
    pub modos: Option<Arc<Modos>>,
    pub passo_timeout_s: f64,
    rodando: Mutex<HashSet<String>>,
}

impl Executor {
    pub fn new(store: Arc<RotinaStore>, tools: Arc<RwLock<ToolRegistry>>, policy: Arc<PolicyEngine>, memory: Arc<Store>, ops: Arc<Operations>) -> Self {
        Executor { store, tools, policy, memory, ops, briefing: None, modos: None, passo_timeout_s: 60.0, rodando: Mutex::new(HashSet::new()) }
    }

    fn bloqueio(&self, origem: &str) -> &'static str {
        let Some(m) = &self.modos else { return "" };
        if m.panico() {
            "modo pânico"
        } else if GATILHOS_AUTOMATICOS.contains(&origem) && m.nao_perturbe() {
            "não perturbe"
        } else {
            ""
        }
    }

    fn audit(&self, nome: &str, passo: &Passo, acao: &str, risco: Option<&str>, motivo: &str) {
        let args: Map<String, Value> = passo.argumentos.iter().map(|(k, v)| (k.clone(), json!(tipo_py(v)))).collect();
        let _ = self.ops.audit_add(&json!({
            "tool": format!("rotina_{}", passo.ferramenta.as_deref().unwrap_or("texto")),
            "action": acao, "risk": risco,
            "reason": format!("rotina={nome}; {motivo}").chars().take(200).collect::<String>(),
            "args": args,
        }));
    }

    pub async fn executar(&self, nome: &str, origem: &str) -> Resultado {
        let Some(c) = self.store.obter(nome) else { return Resultado::novo(nome, "falhou", "rotina não existe") };
        let Some(rotina) = c.rotina.clone() else { return Resultado::novo(nome, "falhou", c.erro.as_deref().unwrap_or("rotina não existe")) };
        if c.estado != "concedida" {
            let motivo = if c.estado == "mudou" { "o arquivo mudou depois da concessão" } else { "sem concessão" };
            return Resultado::novo(nome, "nao_concedida", &format!("{motivo}: rode `orion rotina conceder {nome}`"));
        }
        let exige: Option<&[&str]> = match origem {
            "frase" => Some(&["frase"]),
            "telegram" => Some(&["telegram", "frase"]),
            "horario" => Some(&["horario"]),
            "pasta" => Some(&["pasta"]),
            _ => None,
        };
        if exige.is_some_and(|e| !rotina.gatilhos.iter().any(|g| e.contains(&g.tipo.as_str()))) {
            return Resultado::novo(nome, "recusada", &format!("a rotina não tem gatilho '{origem}'"));
        }
        let b = self.bloqueio(origem);
        if !b.is_empty() {
            return Resultado::novo(nome, "recusada", b);
        }
        // pasta que muda o dia todo: sem isso cada mudança abria uma conversa e uma aprovação nova da
        // mesma rotina enquanto a primeira esperava você
        if origem == "pasta" {
            let marca = format!(" da rotina {nome}");
            if self.policy.approvals.pending(None, false).iter().any(|a| a.reason.ends_with(&marca)) {
                return Resultado::novo(nome, "recusada", "um passo dela ainda espera a sua aprovação");
            }
        }
        if !self.rodando.lock().insert(nome.to_string()) {
            return Resultado::novo(nome, "recusada", "essa rotina já está rodando");
        }
        // a marca sai no Drop: se o pedido for cancelado no meio (cliente fechou a conexão), a rotina
        // não fica "já rodando" até reiniciar o Orion
        let _vez = Rodando(&self.rodando, nome.to_string());
        self.rodar(&c, &rotina, origem).await
    }

    async fn rodar(&self, c: &Carregada, rotina: &Rotina, origem: &str) -> Resultado {
        let nome = c.nome.as_str();
        let mut res = Resultado::novo(nome, "concluida", "");
        let mut sessao: Option<String> = None;
        for (i, passo) in rotina.passos.iter().enumerate() {
            let i = i + 1;
            if self.store.concessoes.estado(TIPO, nome, &c.hash) != "concedida" {
                res.status = "recusada".into();
                res.motivo = "a concessão caiu durante a rotina".into();
                break;
            }
            let tipo = if passo.falar.is_some() { "falar".to_string() } else if passo.briefing == Some(true) { "briefing".to_string() } else { passo.ferramenta.clone().unwrap_or_default() };
            let mut info = json!({"n": i, "tipo": tipo});
            if let Some(f) = &passo.falar {
                self.audit(nome, passo, "allow", Some("read"), &format!("origem={origem}; falar"));
                let _ = self.ops.notify("rotina", f, None, true);
                info["estado"] = json!("ok");
            } else if passo.briefing == Some(true) {
                self.audit(nome, passo, "allow", Some("read"), &format!("origem={origem}; briefing"));
                // o briefing pode consultar a agenda e o clima (rede): fora da thread do executor
                let texto = match self.briefing.clone() {
                    Some(b) => tokio::task::spawn_blocking(move || b()).await.unwrap_or_else(|_| "(briefing indisponível)".into()),
                    None => "(briefing indisponível)".into(),
                };
                let _ = self.ops.notify("rotina", &texto, None, true);
                info["estado"] = json!("ok");
            } else {
                let fer = passo.ferramenta.clone().unwrap_or_default();
                let spec = self.policy.spec(&fer);
                let existe = self.tools.read().get(&fer).is_some();
                let Some(spec) = spec.filter(|_| existe) else {
                    res.status = "falhou".into();
                    res.motivo = format!("ferramenta '{fer}' não existe aqui");
                    info["estado"] = json!("falhou");
                    res.passos.push(info);
                    break;
                };
                let direto = (spec.risk == Some(Risk::Read) && !spec.egress && !spec.external) || DIRETAS.contains(&fer.as_str()) || (LIBERAVEIS.contains(&fer.as_str()) && rotina.liberar.contains(&fer));
                let risco = spec.risk.map(|r| r.as_str());
                if !direto {
                    if sessao.is_none() {
                        let canal = if origem == "telegram" { "telegram" } else { "web" };
                        match self.memory.new_session(canal, Some(&format!("Rotina: {nome}")), None) {
                            Ok(s) => sessao = Some(s.id),
                            Err(e) => {
                                res.status = "falhou".into();
                                res.motivo = e.to_string();
                                break;
                            }
                        }
                    }
                    let a = self.policy.approvals.request(sessao.as_deref().unwrap_or(""), &fer, &passo.argumentos, &format!("passo {i} da rotina {nome}"), "");
                    self.audit(nome, passo, "confirm", risco, &format!("origem={origem}; passo {i}"));
                    res.status = "aguardando_aprovacao".into();
                    res.aprovacao_id = Some(a.id);
                    res.motivo = format!("o passo {i} ({fer}) espera a sua aprovação");
                    info["estado"] = json!("aguardando_aprovacao");
                    res.passos.push(info);
                    break;
                }
                self.audit(nome, passo, "allow", risco, &format!("origem={origem}; direto"));
                let tool = self.tools.read().get(&fer).cloned();
                let Some(tool) = tool else { continue };
                let bruto = tokio::time::timeout(std::time::Duration::from_secs_f64(self.passo_timeout_s), tool.run(passo.argumentos.clone())).await;
                match bruto {
                    Err(_) => {
                        info["estado"] = json!("falhou");
                        res.status = "falhou".into();
                        res.motivo = format!("passo {i}: tempo esgotado");
                        res.passos.push(info);
                        break;
                    }
                    Ok(texto) => {
                        let dados: Option<Value> = serde_json::from_str(&texto).ok();
                        if let Some(d) = dados.as_ref().filter(|d| d.is_object() && (d["ok"] == json!(false) || d.get("erro").is_some_and(|e| !e.is_null() && e != ""))) {
                            info["estado"] = json!("falhou");
                            let detalhe: String = d["erro"].as_str().filter(|e| !e.is_empty()).unwrap_or("falhou").chars().take(160).collect();
                            res.status = "falhou".into();
                            res.motivo = format!("passo {i}: {detalhe}");
                            res.passos.push(info);
                            break;
                        }
                        info["estado"] = json!("ok");
                    }
                }
            }
            res.passos.push(info);
        }
        // F12.13: falhou, parou e avisa mostrando o passo (o motivo já diz qual)
        if res.status == "falhou" {
            let _ = self.ops.notify("rotina", &format!("Rotina {nome} parou: {}", res.motivo), None, true);
        }
        let _ = self.ops.audit_add(&json!({
            "tool": "rotina", "action": "allow", "risk": "read",
            "reason": format!("{nome}: {}; origem={origem}", res.status).chars().take(200).collect::<String>(),
        }));
        res
    }
}

/// F12.06: a pasta só conta como mudada depois de ficar este tempo sem mexer (download em andamento
/// não dispara a rotina no meio).
pub const ASSENTAR_S: f64 = 10.0;
/// F12.06: a mesma rotina não dispara pela mesma pasta mais de uma vez neste intervalo; o que mudar
/// no meio espera e entra no disparo seguinte.
pub const INTERVALO_PASTA_S: f64 = 60.0;
/// F12.06: acima disso a pasta não é vigiada (avisa uma vez).
pub const MAX_ITENS_PASTA: usize = 5000;

/// O que mudou numa pasta vigiada desde o último disparo. Só contagens: nome de arquivo não vai para
/// aviso nem para a rotina.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mudanca {
    pub novos: usize,
    pub alterados: usize,
    pub removidos: usize,
}

impl Mudanca {
    fn vazia(&self) -> bool {
        self.novos + self.alterados + self.removidos == 0
    }

    fn somar(&mut self, o: Mudanca) {
        self.novos += o.novos;
        self.alterados += o.alterados;
        self.removidos += o.removidos;
    }

    /// "2 novos, 1 alterado".
    pub fn texto(&self) -> String {
        let mut p = vec![];
        if self.novos > 0 {
            p.push(format!("{} {}", self.novos, if self.novos == 1 { "novo" } else { "novos" }));
        }
        if self.alterados > 0 {
            p.push(format!("{} {}", self.alterados, if self.alterados == 1 { "alterado" } else { "alterados" }));
        }
        if self.removidos > 0 {
            p.push(format!("{} {}", self.removidos, if self.removidos == 1 { "removido" } else { "removidos" }));
        }
        p.join(", ")
    }
}

#[derive(Debug, Clone)]
pub enum EventoPasta {
    /// A pasta mudou e assentou: rodar a rotina com origem `pasta`.
    Rodar { nome: String, pasta: PathBuf, mudanca: Mudanca },
    /// A pasta não pode ser vigiada (bloqueada, sumiu, grande demais). Sai uma vez até o motivo mudar.
    Problema { nome: String, pasta: PathBuf, motivo: String },
}

#[derive(Default)]
struct Foto {
    arquivos: std::collections::HashMap<String, (u64, i64)>,
    pendente: Mudanca,
    mudou_em: f64,
    ultimo_disparo: f64,
    problema: Option<String>,
    pronta: bool,
}

/// F12.06: vigia das pastas dos gatilhos `pasta` (REGRAS.md: automação sua vale pelo arquivo
/// concedido). Lê só nome, tamanho e data dos arquivos soltos da pasta, sem abrir nenhum, sem
/// subpasta e sem seguir link. Nada do que está na pasta vira argumento: a rotina roda com os passos
/// fixos do arquivo, e o executor ainda confere concessão, pânico e não perturbe. Pasta bloqueada nas
/// Configurações não é lida (REGRAS.md: pasta bloqueada não é lida nem escrita).
#[derive(Default)]
pub struct VigiaPastas {
    fotos: Mutex<std::collections::HashMap<(String, PathBuf), Foto>>,
}

fn ignorado(nome: &str) -> bool {
    let n = nome.to_lowercase();
    nome.starts_with('.') || nome.starts_with("~$") || crate::downloads::PARCIAIS.iter().any(|p| n.ends_with(p))
}

/// Arquivos soltos da pasta: nome → (tamanho, data em segundos).
fn fotografar(pasta: &std::path::Path) -> Result<std::collections::HashMap<String, (u64, i64)>, String> {
    let meta = std::fs::symlink_metadata(pasta).map_err(|_| "a pasta não existe ou não pode ser lida".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("o caminho não é uma pasta (link não vale)".into());
    }
    let rd = std::fs::read_dir(pasta).map_err(|_| "a pasta não pode ser lida".to_string())?;
    let mut m = std::collections::HashMap::new();
    for e in rd.flatten() {
        if m.len() >= MAX_ITENS_PASTA {
            return Err(format!("a pasta tem mais de {MAX_ITENS_PASTA} arquivos"));
        }
        let nome = e.file_name().to_string_lossy().into_owned();
        if ignorado(&nome) {
            continue;
        }
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if !md.is_file() {
            continue;
        }
        let quando = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
        m.insert(nome, (md.len(), quando));
    }
    Ok(m)
}

fn comparar(antes: &std::collections::HashMap<String, (u64, i64)>, agora: &std::collections::HashMap<String, (u64, i64)>) -> Mudanca {
    let mut d = Mudanca::default();
    for (k, v) in agora {
        match antes.get(k) {
            None => d.novos += 1,
            Some(a) if a != v => d.alterados += 1,
            _ => {}
        }
    }
    d.removidos = antes.keys().filter(|k| !agora.contains_key(*k)).count();
    d
}

impl VigiaPastas {
    pub fn new() -> Self {
        Self::default()
    }

    /// Uma passada: lê as pastas das rotinas concedidas e devolve o que disparar. A primeira leitura
    /// de cada pasta só tira a foto (o que já estava lá não dispara).
    pub fn verificar(&self, store: &RotinaStore, guard: &orion_policy::PathGuard, agora: f64) -> Vec<EventoPasta> {
        let alvos = store.com_pasta();
        let mut fotos = self.fotos.lock();
        fotos.retain(|k, _| alvos.contains(k));
        let mut eventos = vec![];
        for (nome, pasta) in alvos {
            let foto = fotos.entry((nome.clone(), pasta.clone())).or_default();
            let leitura = match guard.check_blocked(&pasta.to_string_lossy()) {
                Some(motivo) => Err(motivo),
                None => fotografar(&pasta),
            };
            let arquivos = match leitura {
                Ok(a) => a,
                Err(motivo) => {
                    if foto.problema.as_deref() != Some(motivo.as_str()) {
                        eventos.push(EventoPasta::Problema { nome: nome.clone(), pasta: pasta.clone(), motivo: motivo.clone() });
                    }
                    // a foto recomeça quando a pasta voltar: o que estiver nela então não dispara
                    *foto = Foto { problema: Some(motivo), ultimo_disparo: foto.ultimo_disparo, ..Default::default() };
                    continue;
                }
            };
            foto.problema = None;
            if !foto.pronta {
                foto.arquivos = arquivos;
                foto.pronta = true;
                continue;
            }
            let d = comparar(&foto.arquivos, &arquivos);
            if !d.vazia() {
                foto.pendente.somar(d);
                foto.mudou_em = agora;
                foto.arquivos = arquivos;
                continue;
            }
            if !foto.pendente.vazia() && agora - foto.mudou_em >= ASSENTAR_S && agora - foto.ultimo_disparo >= INTERVALO_PASTA_S {
                eventos.push(EventoPasta::Rodar { nome: nome.clone(), pasta: pasta.clone(), mudanca: foto.pendente });
                foto.pendente = Mudanca::default();
                foto.ultimo_disparo = agora;
            }
        }
        eventos
    }
}

struct Rodando<'a>(&'a Mutex<HashSet<String>>, String);

impl Drop for Rodando<'_> {
    fn drop(&mut self) {
        self.0.lock().remove(&self.1);
    }
}

fn tipo_py(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

pub const EXEMPLO_BOM_DIA: &str = "\
# Rotina de exemplo. Para valer: orion rotina conceder bom-dia
descricao: Bom dia — o briefing do dia, música e abrir o Orion
gatilhos:
  - {tipo: frase, valor: bom dia orion}
  - {tipo: telegram}
liberar: [abrir_app]   # sem isto o passo abrir_app pediria a sua aprovação
passos:
  - briefing: true
  - ferramenta: controlar_midia
    argumentos: {acao: tocar_pausar}
  - ferramenta: abrir_app
    argumentos: {nome: \"https://calendar.google.com\"}   # Windows/macOS abrem a página; troque pelo que você abre de manhã
  - falar: \"Bom dia! O briefing está nos avisos.\"
";
