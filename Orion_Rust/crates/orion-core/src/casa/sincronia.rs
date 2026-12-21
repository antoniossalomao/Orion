//! F22.01: sincronização dos fatos da memória pessoal entre os seus computadores, pela rede do Tailscale.
//!
//! - Só fatos da memória pessoal (nunca de projeto: REGRAS.md: o que é de um projeto fica no projeto),
//!   vigentes (fato vencido ou substituído fica onde está) e sem segredo (mesmo detector do vault).
//! - Só soma: fato que o outro PC tem e este não tem entra; fato igual (sem caixa e espaços) só renova a
//!   data; nada é apagado nem reescrito (REGRAS.md: o Orion não decide sozinho qual fato vale). Esquecer
//!   um fato continua sendo em cada PC, por você.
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

/// Junta os fatos recebidos de `pc` na memória pessoal deste computador.
pub fn importar(store: &Store, pc: &str, fatos: &[FatoSync]) -> Resumo {
    let mut r = Resumo { recebidos: fatos.len(), ..Default::default() };
    let antes: std::collections::HashSet<String> = orion_store::scope::with_scope(orion_store::scope::DataScope::default(), || store.facts())
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.project_id.is_none())
        .map(|f| normalizar(&f.text))
        .collect();
    for f in fatos.iter().take(MAX_FATOS) {
        r.ate = r.ate.max(f.atualizado);
        let texto = f.texto.trim();
        if texto.is_empty() || texto.chars().count() > MAX_TEXTO || crate::vault_guard::checar(texto).is_err() {
            r.recusados += 1;
            continue;
        }
        let novo = !antes.contains(&normalizar(texto));
        let gravou = orion_store::scope::with_scope(orion_store::scope::DataScope::default(), || store.add_fact(texto, &fonte_local(pc, &f.fonte), None));
        match gravou {
            Ok(_) if novo => r.novos += 1,
            Ok(_) => {}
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
        let r = importar(&b, "desktop", &fatos);
        assert_eq!(r.novos, 0, "{r:?}");
        let todos = b.facts().unwrap();
        assert_eq!(todos.len(), 2);
        assert!(todos.iter().any(|f| f.text.contains("Marília")));
        let r = importar(&a, "notebook", &exportar(&b, 0.0).unwrap());
        assert_eq!(r.novos, 1);
        let veio = a.facts().unwrap().into_iter().find(|f| f.text.contains("Marília")).unwrap();
        assert_eq!(veio.source, "sincronizado:notebook:chat");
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
        let r = importar(&b, "pc", &[FatoSync { texto: "   ".into(), fonte: "x".into(), criado: 0.0, atualizado: 5.0 }, FatoSync { texto: "x".repeat(MAX_TEXTO + 1), fonte: "x".into(), criado: 0.0, atualizado: 6.0 }]);
        assert_eq!((r.recusados, r.novos, r.ate), (2, 0, 6.0));
    }
}
