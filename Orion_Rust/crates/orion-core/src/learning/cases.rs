//! Casos de avaliação: os fixos (escritos à mão, nunca saem) e os aprendidos com o uso.
//!
//! Os aprendidos são montados a cada rodada a partir do banco e vivem só na memória do processo: nada
//! de texto de conversa é gravado de novo, e apagar uma conversa apaga os casos que vinham dela.
//! Só entram sinais que dizem com precisão o que estava certo:
//! - roteamento: `#pesado`/`#rapido` escrito por você (peso 1); resposta refeita numa camada cuja
//!   nova versão, em outra camada, não foi rejeitada (peso 1); resposta com 👍 (peso 0,5);
//! - memória: resposta com 👍 que usou um fato ou trecho recuperado (repete termos dele que não
//!   estavam na pergunta).
//!   👎 sozinho, edição e correção na mensagem seguinte não dizem qual camada ou qual item seria o
//!   certo: entram só nas contagens de sinais.

use orion_ai::router::{sem_acento, PESADO, RAPIDO};
use orion_store::search::Kind;
use orion_store::Store;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Quantas mensagens recentes a colheita relê (as mais novas valem mais que o histórico inteiro).
pub const JANELA_MENSAGENS: i64 = 20_000;
/// Teto de casos de memória aprendidos por rodada (cada um é uma busca por medição).
pub const MAX_CASOS_MEMORIA: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Familia {
    Rota,
    Memoria,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Esperado {
    /// Camada certa para o pedido.
    Camada(String),
    /// Item da memória (fato ou trecho) que precisa aparecer entre os primeiros.
    Item(Kind, i64),
    /// Item da base fixa de avaliação, achado pelo texto.
    Texto(Kind, &'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    Fixo,
    Aprendido,
}

#[derive(Debug, Clone)]
pub struct Case {
    /// Identidade estável (hash), que decide treino ou validação.
    pub chave: String,
    pub familia: Familia,
    pub consulta: String,
    pub esperado: Esperado,
    pub peso: f64,
    pub origem: Origem,
    /// Projeto da conversa de onde o caso veio (a busca roda no mesmo escopo).
    pub projeto: Option<String>,
}

impl Case {
    /// Um em cada três casos vai para a validação, sempre o mesmo.
    pub fn validacao(&self) -> bool {
        let h = Sha256::digest(self.chave.as_bytes());
        h[0] % 3 == 0
    }
}

fn chave(partes: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in partes {
        h.update(p.as_bytes());
        h.update([0u8]);
    }
    format!("{:x}", h.finalize())[..16].to_string()
}

/// Pedidos com a camada certa, escritos à mão pela intenção (não pelo que o roteador de hoje faz).
pub const ROTAS_FIXAS: &[(&str, &str)] = &[
    ("que horas são em Lisboa agora?", RAPIDO),
    ("qual a previsão do tempo para amanhã?", RAPIDO),
    ("me lembra de ligar para o dentista às 15h", RAPIDO),
    ("converte 30 graus celsius para fahrenheit", RAPIDO),
    ("qual é a capital da Austrália?", RAPIDO),
    ("abre o Spotify", RAPIDO),
    ("traduz 'good morning' para português", RAPIDO),
    ("quanto é 17% de 340?", RAPIDO),
    ("qual o nome do meu cachorro?", RAPIDO),
    ("resume em uma frase o que é Rust", RAPIDO),
    ("obrigado, ficou ótimo!", RAPIDO),
    ("toca uma música calma", RAPIDO),
    ("o que tenho na agenda hoje?", RAPIDO),
    ("qual é o comando do git para ver o histórico?", RAPIDO),
    ("analise este erro e me diga a causa:\n```\nthread 'main' panicked at src/main.rs:42:9:\ncalled `Option::unwrap()` on a `None` value\n```", PESADO),
    ("Refatore este módulo para separar a leitura do banco da regra de negócio e explique os trade-offs", PESADO),
    ("compare SQLite e PostgreSQL para um app desktop offline, com prós e contras", PESADO),
    ("planeje a arquitetura de um sistema de filas com prioridade e me explique passo a passo", PESADO),
    ("escreva um script em Python que leia um CSV e gere um relatório por mês", PESADO),
    ("faça uma auditoria de segurança do meu fluxo de login com senha e sessão", PESADO),
    ("otimize esta consulta SQL: SELECT * FROM pedidos WHERE cliente_id IN (SELECT id FROM clientes WHERE cidade='Marília')", PESADO),
    ("depure por que meu componente Dioxus não atualiza quando o sinal muda", PESADO),
    ("elabore um plano de estudos de 8 semanas para aprender Rust, detalhadamente", PESADO),
    ("migre este código de JavaScript para TypeScript com tipos estritos", PESADO),
    ("explique em detalhe como funciona o borrow checker do Rust, com exemplos", PESADO),
    ("implemente uma função em Rust que faça busca binária num vetor ordenado e escreva os testes", PESADO),
];

/// Casos fixos: rotas acima e as perguntas da avaliação da memória (`memory::eval`).
pub fn fixos() -> Vec<Case> {
    let mut out = vec![];
    for (texto, camada) in ROTAS_FIXAS {
        out.push(Case {
            chave: chave(&["fixo", "rota", texto]),
            familia: Familia::Rota,
            consulta: (*texto).into(),
            esperado: Esperado::Camada((*camada).into()),
            peso: 1.0,
            origem: Origem::Fixo,
            projeto: None,
        });
    }
    for c in crate::memory::eval::CASOS_PADRAO {
        out.push(Case {
            chave: chave(&["fixo", "memoria", c.pergunta]),
            familia: Familia::Memoria,
            consulta: c.pergunta.into(),
            esperado: Esperado::Texto(c.tipo.unwrap_or(Kind::Fact), c.esperado),
            peso: 1.0,
            origem: Origem::Fixo,
            projeto: None,
        });
    }
    out
}

/// Quantos sinais de cada tipo a colheita viu (só contagens; vão para o histórico).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sinais {
    pub positivos: usize,
    pub negativos: usize,
    pub refeitas: usize,
    pub editadas: usize,
    pub camada_forcada: usize,
    pub correcoes: usize,
}

impl Sinais {
    /// Respostas desaprovadas, refeitas ou corrigidas.
    pub fn ruins(&self) -> usize {
        self.negativos + self.refeitas + self.correcoes
    }
}

pub struct Colheita {
    pub casos: Vec<Case>,
    pub sinais: Sinais,
}

/// Quantos casos de cada família.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PorFamilia {
    pub rota: usize,
    pub memoria: usize,
}

impl Colheita {
    pub fn por_familia(&self) -> PorFamilia {
        let rota = self.casos.iter().filter(|c| c.familia == Familia::Rota).count();
        PorFamilia { rota, memoria: self.casos.len() - rota }
    }
}

static FORCADA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*#(pesado|rapido)\b").unwrap());
static PALAVRA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-z0-9]{4,}").unwrap());
/// Começo de mensagem que corrige a resposta anterior (só conta; não vira caso).
static CORRECAO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(nao|errado|errou|esta errado|ta errado|na verdade|nao foi isso|nao e isso|voce errou|incorreto)\b").unwrap()
});

const VAZIAS: &[&str] = &[
    "para", "como", "isso", "esse", "essa", "este", "esta", "pelo", "pela", "mais", "muito", "quando", "onde", "qual",
    "quais", "voce", "seu", "sua", "meu", "minha", "tem", "fica", "ficou", "sobre", "entre", "depois", "antes", "ainda",
    "tambem", "porque", "aqui", "agora", "sempre", "nunca", "cada", "todo", "toda", "todos", "todas", "outro", "outra",
    "fazer", "feito", "pode", "deve", "sera", "foram", "sendo", "estao", "that", "this", "with", "from", "have",
];

fn termos(texto: &str) -> HashSet<String> {
    let t = sem_acento(texto);
    PALAVRA.find_iter(&t).map(|m| m.as_str().to_string()).filter(|w| !VAZIAS.contains(&w.as_str())).collect()
}

/// A resposta usou o item? Repete termos raros dele que não vieram da pergunta: pelo menos 2 e pelo
/// menos um quarto dos termos do item (no máximo 4 exigidos, para trecho longo).
pub fn usou_item(pergunta: &str, item: &str, resposta: &str) -> bool {
    let (p, i, r) = (termos(pergunta), termos(item), termos(resposta));
    let comuns = i.iter().filter(|w| r.contains(*w) && !p.contains(*w)).count();
    let exigido = (i.len().div_ceil(4)).clamp(2, 4);
    !i.is_empty() && comuns >= exigido
}

#[derive(Debug, Clone)]
struct Msg {
    id: i64,
    papel: String,
    texto: String,
    prov: Option<Value>,
    version_of: Option<i64>,
    nota: Option<i64>,
}

impl Msg {
    fn camada(&self) -> Option<String> {
        let r = self.prov.as_ref()?.get("roteamento")?;
        let motivo = r.get("motivo").and_then(Value::as_str).unwrap_or("");
        // camada forçada ou herdada da aprovação não diz nada sobre o roteador
        if motivo.starts_with("forçado") || motivo.starts_with("retomada") {
            return None;
        }
        r.get("camada").and_then(Value::as_str).filter(|c| *c == RAPIDO || *c == PESADO).map(str::to_string)
    }

    fn contexto_externo(&self) -> bool {
        self.texto.starts_with("[CONTEXTO EXTERNO")
    }
}

/// Lê os sinais e monta os casos aprendidos. Só lê o banco.
pub fn colher(store: &Store) -> Colheita {
    let linhas = store
        .query(
            "SELECT m.id, m.session_id, m.role, m.text, m.provenance, m.version_of, s.project_id, f.rating
             FROM messages m JOIN sessions s ON s.id=m.session_id
             LEFT JOIN message_feedback f ON f.message_id=m.id
             WHERE m.role IN ('user','assistant')
             AND m.id > (SELECT coalesce(max(id), 0) FROM messages) - ?
             ORDER BY m.session_id, m.id",
            &[&JANELA_MENSAGENS],
        )
        .unwrap_or_default();
    let mut sessoes: Vec<(Option<String>, Vec<Msg>)> = vec![];
    let mut atual: Option<String> = None;
    for l in linhas {
        let sid = l.get("session_id").and_then(Value::as_str).unwrap_or("").to_string();
        if atual.as_deref() != Some(&sid) {
            atual = Some(sid);
            sessoes.push((l.get("project_id").and_then(Value::as_str).map(str::to_string), vec![]));
        }
        let prov = l.get("provenance").and_then(Value::as_str).and_then(|p| serde_json::from_str(p).ok());
        if let Some((_, msgs)) = sessoes.last_mut() {
            msgs.push(Msg {
                id: l.get("id").and_then(Value::as_i64).unwrap_or(0),
                papel: l.get("role").and_then(Value::as_str).unwrap_or("").to_string(),
                texto: l.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
                prov,
                version_of: l.get("version_of").and_then(Value::as_i64),
                nota: l.get("rating").and_then(Value::as_i64),
            });
        }
    }
    let mut sinais = Sinais::default();
    // rótulo de rota por texto normalizado: (camada, peso, prioridade); a prioridade maior vence e,
    // empatada, vale o mais novo
    let mut rotas: HashMap<String, (String, String, f64, u8)> = HashMap::new();
    let mut memoria: Vec<(i64, Case)> = vec![];
    let mut vistos_mem: HashSet<String> = HashSet::new();
    for (projeto, msgs) in &sessoes {
        let pedidos: Vec<usize> = (0..msgs.len()).filter(|&i| msgs[i].papel == "user" && !msgs[i].contexto_externo()).collect();
        let raiz = |m: &Msg| m.version_of.unwrap_or(m.id);
        for (n, &iu) in pedidos.iter().enumerate() {
            let u = &msgs[iu];
            // `#pesado`/`#rapido` escrito por você
            if let Some(c) = FORCADA.captures(&sem_acento(&u.texto)) {
                sinais.camada_forcada += 1;
                let resto = strip_tag(&u.texto).unwrap_or_default();
                if resto.chars().count() >= 3 {
                    rotular(&mut rotas, &resto, &c[1], 1.0, 3);
                }
            }
            let fim = pedidos.get(n + 1).copied().unwrap_or(msgs.len());
            let Some(a) = msgs[iu + 1..fim].iter().rev().find(|m| m.papel == "assistant") else { continue };
            let seguinte = pedidos.get(n + 1).map(|&i| &msgs[i]);
            let refeita = seguinte.filter(|v| v.version_of.is_some() && raiz(v) == raiz(u));
            match a.nota {
                Some(1) => sinais.positivos += 1,
                Some(-1) => sinais.negativos += 1,
                _ => {}
            }
            if let Some(v) = refeita {
                if v.texto == u.texto {
                    sinais.refeitas += 1;
                } else {
                    sinais.editadas += 1;
                }
            } else if let Some(v) = seguinte {
                if CORRECAO.is_match(&sem_acento(&v.texto)) {
                    sinais.correcoes += 1;
                }
            }
            let forcado = FORCADA.is_match(&sem_acento(&u.texto));
            // 👍 numa resposta roteada: a camada estava certa
            if a.nota == Some(1) && !forcado {
                if let Some(c) = a.camada() {
                    rotular(&mut rotas, &u.texto, &c, 0.5, 1);
                }
            }
            // refeita com o mesmo texto e a nova versão foi para outra camada e não foi rejeitada
            if let (Some(v), Some(x)) = (refeita.filter(|v| v.texto == u.texto), a.camada()) {
                let iv = pedidos[n + 1];
                let fim2 = pedidos.get(n + 2).copied().unwrap_or(msgs.len());
                let a2 = msgs[iv + 1..fim2].iter().rev().find(|m| m.papel == "assistant");
                let v2_refeita = pedidos.get(n + 2).map(|&i| &msgs[i]).is_some_and(|w| w.version_of.is_some() && raiz(w) == raiz(v));
                if let Some(a2) = a2.filter(|a2| a2.nota != Some(-1) && !v2_refeita) {
                    if let Some(y) = a2.camada().filter(|y| *y != x) {
                        rotular(&mut rotas, &u.texto, &y, 1.0, 2);
                    }
                }
            }
            // 👍 numa resposta que usou um item recuperado
            if a.nota == Some(1) {
                for h in a.prov.as_ref().and_then(|p| p.get("memoria")).and_then(Value::as_array).into_iter().flatten() {
                    let kind = match h.get("tipo").and_then(Value::as_str) {
                        Some("fact") => Kind::Fact,
                        Some("chunk") => Kind::Chunk,
                        _ => continue,
                    };
                    let Some(id) = h.get("id").and_then(Value::as_i64) else { continue };
                    let Some(texto_item) = texto_do_item(store, kind, id) else { continue };
                    if !usou_item(&u.texto, &texto_item, &a.texto) {
                        continue;
                    }
                    let k = chave(&["mem", kind.as_str(), &id.to_string(), &sem_acento(&u.texto)]);
                    if vistos_mem.insert(k.clone()) {
                        memoria.push((a.id, Case {
                            chave: k,
                            familia: Familia::Memoria,
                            consulta: u.texto.clone(),
                            esperado: Esperado::Item(kind, id),
                            peso: 1.0,
                            origem: Origem::Aprendido,
                            projeto: projeto.clone(),
                        }));
                    }
                }
            }
        }
    }
    // passou do teto: ficam os mais novos
    memoria.sort_by_key(|(id, _)| *id);
    let sobra = memoria.len().saturating_sub(MAX_CASOS_MEMORIA);
    memoria.drain(..sobra);
    let mut casos: Vec<Case> = rotas
        .into_iter()
        .map(|(norm, (texto, camada, peso, _))| Case {
            chave: chave(&["rota", &norm]),
            familia: Familia::Rota,
            consulta: texto,
            esperado: Esperado::Camada(camada),
            peso,
            origem: Origem::Aprendido,
            projeto: None,
        })
        .collect();
    casos.sort_by(|a, b| a.chave.cmp(&b.chave));
    casos.extend(memoria.into_iter().map(|(_, c)| c));
    Colheita { casos, sinais }
}

/// Texto depois da marca `#pesado`/`#rapido`, com acento e caixa originais.
fn strip_tag(texto: &str) -> Option<String> {
    let t = texto.trim_start();
    let corpo = t.strip_prefix('#')?;
    let fim = corpo.find(|c: char| !c.is_alphabetic()).unwrap_or(corpo.len());
    Some(corpo[fim..].trim().to_string())
}

fn rotular(rotas: &mut HashMap<String, (String, String, f64, u8)>, texto: &str, camada: &str, peso: f64, prioridade: u8) {
    let norm = sem_acento(texto).split_whitespace().collect::<Vec<_>>().join(" ");
    match rotas.get(&norm) {
        Some((_, _, _, p)) if *p > prioridade => {}
        _ => {
            rotas.insert(norm, (texto.to_string(), camada.to_string(), peso, prioridade));
        }
    }
}

fn texto_do_item(store: &Store, kind: Kind, id: i64) -> Option<String> {
    let sql = match kind {
        Kind::Fact => "SELECT text FROM facts WHERE id=?",
        Kind::Chunk => "SELECT text FROM chunks WHERE id=?",
        Kind::Message => return None,
    };
    store.query(sql, &[&id]).ok()?.first()?.get("text")?.as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usou_item_exige_termos_que_nao_vieram_da_pergunta() {
        let item = "O cachorro do Antônio chama Thor e toma antipulgas todo dia 10.";
        assert!(usou_item("qual o nome do cachorro?", item, "Seu cachorro se chama Thor e o antipulgas é no dia 10."));
        assert!(!usou_item("qual o nome do cachorro?", item, "Não sei o nome do seu cachorro."));
        // repetir a pergunta não conta
        assert!(!usou_item("o thor toma antipulgas?", item, "Sim, o Thor toma antipulgas."));
    }

    #[test]
    fn marca_de_camada_sai_do_texto() {
        assert_eq!(strip_tag("#pesado analise isso").as_deref(), Some("analise isso"));
        assert_eq!(strip_tag("  #rápido que horas são").as_deref(), Some("que horas são"));
    }

    #[test]
    fn validacao_e_estavel_e_tem_um_terco() {
        let fixos = fixos();
        let n = fixos.iter().filter(|c| c.validacao()).count();
        assert!(n > 0 && n < fixos.len());
        assert_eq!(n, super::fixos().iter().filter(|c| c.validacao()).count());
    }
}
