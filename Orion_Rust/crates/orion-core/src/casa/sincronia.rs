//! F22.01: sincronização dos fatos da memória pessoal entre os seus computadores, pela rede do Tailscale.
//!
//! - Só fatos da memória pessoal (nunca de projeto: REGRAS.md: o que é de um projeto fica no projeto),
//!   vigentes (fato vencido ou substituído fica onde está) e sem segredo (mesmo detector do vault).
//! - Só soma: fato que o outro PC tem e este não tem entra; fato igual (sem caixa e espaços) só renova a
//!   data, até a data do outro PC (assim os dois lados assentam em vez de se renovarem para sempre); nada é apagado nem reescrito (REGRAS.md: o Orion não decide sozinho qual fato vale). Esquecer
//!   um fato continua sendo em cada PC, por você.
//! - Fato que saiu deste PC e não está mais aqui foi esquecido por você: não volta pela sincronia. Na
//!   primeira busca de um PC (memória nova ou reinstalada) ele entra normalmente.
//! - A fonte do fato diz de qual PC veio (`sincronizado:<pc>:<fonte original>`).
//! - Quem pede é o outro Orion, pela ponte da casa, com o código que você gerou aqui; a ponte só escuta no
//!   IP do Tailscale e confere que o aparelho é da mesma conta (ver `orion-server/src/ponte_casa.rs`).

use orion_store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Fatos por pedido.
pub const MAX_FATOS: usize = 2000;
const MAX_TEXTO: usize = 2000;

/// Um fato como vai pela rede.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FatoSync {
    pub texto: String,
    pub fonte: String,
    pub criado: f64,
    pub atualizado: f64,
}

/// Fatos pessoais vigentes atualizados depois de `desde`, do mais antigo ao mais novo.
pub fn exportar(store: &Store, desde: f64) -> Result<Vec<FatoSync>, String> {
    let fatos = orion_store::scope::with_scope(orion_store::scope::DataScope::default(), || store.facts()).map_err(|e| e.to_string())?;
    let mut out: Vec<FatoSync> = fatos
        .into_iter()
        .filter(|f| f.project_id.is_none() && !f.old && f.updated_at > desde)
        // fato que veio de outro PC volta só para quem não tem: o destino deduplica pelo texto
        .filter(|f| crate::vault_guard::checar(&f.text).is_ok())
        .map(|f| FatoSync { texto: f.text, fonte: f.source, criado: f.created_at, atualizado: f.updated_at })
        .collect();
    out.sort_by(|a, b| a.atualizado.partial_cmp(&b.atualizado).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(MAX_FATOS);
    Ok(out)
}

/// Nome curto e seguro do PC para a fonte.
pub fn nome_de_pc(nome: &str) -> String {
    let n: String = nome.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(40).collect();
    if n.is_empty() {
        "outro-pc".into()
    } else {
        n
    }
}

/// Fonte guardada aqui para um fato que veio de `pc`. Não empilha: um fato que já veio sincronizado
/// guarda só a fonte original.
pub fn fonte_local(pc: &str, fonte: &str) -> String {
    let original = fonte.strip_prefix("sincronizado:").and_then(|r| r.split_once(':').map(|(_, f)| f)).unwrap_or(fonte);
    let original: String = original.chars().filter(|c| !c.is_control()).take(80).collect();
    format!("sincronizado:{}:{}", nome_de_pc(pc), original)
}

/// Resultado de uma rodada.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Resumo {
    pub recebidos: usize,
    pub novos: usize,
    pub recusados: usize,
    pub ate: f64,
}

impl Resumo {
    pub fn json(&self) -> Value {
        json!({"recebidos": self.recebidos, "novos": self.novos, "recusados": self.recusados, "ate": self.ate})
    }
}

/// O fato nasceu no PC `eu` e está voltando.
fn e_eco(fonte: &str, eu: &str) -> bool {
    fonte.strip_prefix("sincronizado:").and_then(|r| r.split_once(':')).is_some_and(|(pc, _)| pc.eq_ignore_ascii_case(&nome_de_pc(eu)))
}

/// Junta os fatos recebidos de `pc` na memória pessoal deste computador. `eu` é o nome deste PC no
/// Tailscale, para reconhecer um fato daqui que você esqueceu; `None` na primeira busca.
pub fn importar(store: &Store, pc: &str, eu: Option<&str>, fatos: &[FatoSync]) -> Resumo {
    let mut r = Resumo { recebidos: fatos.len(), ..Default::default() };
    let antes: std::collections::HashMap<String, i64> = orion_store::scope::with_scope(orion_store::scope::DataScope::default(), || store.facts())
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.project_id.is_none())
        .map(|f| (normalizar(&f.text), f.id))
        .collect();
    for f in fatos.iter().take(MAX_FATOS) {
        r.ate = r.ate.max(f.atualizado);
        let texto = f.texto.trim();
        if texto.is_empty() || texto.chars().count() > MAX_TEXTO || crate::vault_guard::checar(texto).is_err() {
            r.recusados += 1;
            continue;
        }
        let gravou = orion_store::scope::with_scope(orion_store::scope::DataScope::default(), || match antes.get(&normalizar(texto)) {
            Some(id) => store.renew_fact(*id, f.atualizado).map(|_| false),
            None if eu.is_some_and(|eu| e_eco(&f.fonte, eu)) => Ok(false),
            None => store.add_fact(texto, &fonte_local(pc, &f.fonte), None).map(|_| true),
        });
        match gravou {
            Ok(novo) => r.novos += usize::from(novo),
            Err(_) => r.recusados += 1,
        }
    }
    r
}

fn normalizar(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fontes() {
        assert_eq!(fonte_local("notebook", "chat"), "sincronizado:notebook:chat");
        assert_eq!(fonte_local("desktop", "sincronizado:notebook:chat"), "sincronizado:desktop:chat");
        assert_eq!(fonte_local("../x y", "a"), "sincronizado:xy:a");
        assert_eq!(nome_de_pc(""), "outro-pc");
    }

    #[test]
    fn exporta_e_importa_so_somando() {
        let a = Store::open(":memory:").unwrap();
        let b = Store::open(":memory:").unwrap();
        a.add_fact("Antônio prefere café sem açúcar", "chat", None).unwrap();
        b.add_fact("Antônio mora em Marília", "chat", None).unwrap();
        b.add_fact("ANTÔNIO   prefere café sem açúcar", "chat", None).unwrap();
        let fatos = exportar(&a, 0.0).unwrap();
        assert!(fatos.iter().any(|f| f.texto.contains("café")));
        let r = importar(&b, "desktop", None, &fatos);
        assert_eq!(r.novos, 0, "{r:?}");
        let todos = b.facts().unwrap();
        assert_eq!(todos.len(), 2);
        assert!(todos.iter().any(|f| f.text.contains("Marília")));
        let r = importar(&a, "notebook", None, &exportar(&b, 0.0).unwrap());
        assert_eq!(r.novos, 1);
        let veio = a.facts().unwrap().into_iter().find(|f| f.text.contains("Marília")).unwrap();
        assert_eq!(veio.source, "sincronizado:notebook:chat");
    }

    /// Uma busca de `para` em `de`, com o cursor `ate`; devolve quantos fatos foram pela rede.
    fn busca(de: &Store, nome_de: &str, para: &Store, nome_para: &str, ate: &mut f64) -> usize {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let fatos = exportar(de, *ate).unwrap();
        let r = importar(para, nome_de, (*ate > 0.0).then_some(nome_para), &fatos);
        *ate = ate.max(r.ate);
        fatos.len()
    }

    #[test]
    fn dois_pcs_assentam() {
        let (a, b) = (Store::open(":memory:").unwrap(), Store::open(":memory:").unwrap());
        a.add_fact("o café da manhã é às 7h", "chat", None).unwrap();
        b.add_fact("O café  da manhã é às 7h", "chat", None).unwrap();
        a.add_fact("a reunião é na terça", "chat", None).unwrap();
        let (mut em_a, mut em_b) = (0.0, 0.0);
        for _ in 0..2 {
            busca(&a, "a", &b, "b", &mut em_b);
            busca(&b, "b", &a, "a", &mut em_a);
        }
        let datas = |s: &Store| s.facts().unwrap().iter().map(|f| f.updated_at).collect::<Vec<_>>();
        let antes = (datas(&a), datas(&b));
        for _ in 0..3 {
            assert_eq!((busca(&a, "a", &b, "b", &mut em_b), busca(&b, "b", &a, "a", &mut em_a)), (0, 0));
        }
        assert_eq!((datas(&a), datas(&b)), antes);
    }

    #[test]
    fn fato_esquecido_nao_volta() {
        let (a, b) = (Store::open(":memory:").unwrap(), Store::open(":memory:").unwrap());
        b.add_fact("fato que só o b tinha", "chat", None).unwrap();
        let (mut em_a, mut em_b) = (0.0, 0.0);
        busca(&b, "b", &a, "a", &mut em_a);
        let f = a.add_fact("vou viajar em março", "chat", None).unwrap();
        busca(&a, "a", &b, "b", &mut em_b);
        assert!(a.forget_fact(f.id).unwrap());
        // o b ainda manda o fato uma vez, porque ele é novo lá
        assert!(busca(&b, "b", &a, "a", &mut em_a) > 0);
        assert!(!a.facts().unwrap().iter().any(|x| x.text.contains("março")));
        // reinstalado, sem cursor: recupera o que era dele
        let novo = Store::open(":memory:").unwrap();
        busca(&b, "b", &novo, "a", &mut 0.0);
        assert!(novo.facts().unwrap().iter().any(|x| x.text.contains("março")));
    }

    #[test]
    fn relogio_adiantado_nao_passa_de_agora() {
        let b = Store::open(":memory:").unwrap();
        b.add_fact("um fato", "chat", None).unwrap();
        let futuro = b.now() + 86_400.0;
        importar(&b, "pc", None, &[FatoSync { texto: "um fato".into(), fonte: "chat".into(), criado: 0.0, atualizado: futuro }]);
        assert!(b.facts().unwrap()[0].updated_at < futuro);
    }

    #[test]
    fn projeto_nao_sai() {
        let a = Store::open(":memory:").unwrap();
        a.conn().execute("INSERT INTO projects(id,name,instructions,share_personal,archived,created_at,updated_at) VALUES('p1','P','',0,0,0,0)", []).unwrap();
        orion_store::scope::with_scope(orion_store::scope::DataScope::project(Some("p1".into()), false), || a.add_fact("segredo do projeto", "chat", None)).unwrap();
        assert!(exportar(&a, 0.0).unwrap().is_empty());
    }

    #[test]
    fn recusa_lixo() {
        let b = Store::open(":memory:").unwrap();
        let r = importar(&b, "pc", None, &[FatoSync { texto: "   ".into(), fonte: "x".into(), criado: 0.0, atualizado: 5.0 }, FatoSync { texto: "x".repeat(MAX_TEXTO + 1), fonte: "x".into(), criado: 0.0, atualizado: 6.0 }]);
        assert_eq!((r.recusados, r.novos, r.ate), (2, 0, 6.0));
    }
}
