//! Ponte com a F26.01 e a F26.03 (ADR 0010): a fila de sugestões vira [`Fila`] e a vez dada pela pausa
//! vira [`Interrupcao`]. A fila só entrega sugestão com evidência, arquivo, linha e trecho; antes de pegar,
//! o Orion confere se o trecho ainda está no código.

use super::regras::Categoria;
use super::{Fila, Interrupcao, Item, Resultado, MAX_DESCRICAO, MAX_TITULO};
use crate::self_improve::evidence::Category;
use crate::self_improve::pause::Turn;
use crate::self_improve::queue::{Item as Sugestao, Queue};
use std::sync::Arc;

/// A vez da pausa: interrompida, o motor para e mata os processos dele.
impl Interrupcao for Turn {
    fn motivo(&self) -> Option<String> {
        self.interrupted().map(|r| r.text(false).to_string())
    }
}

/// Quem pega a sugestão (aparece na página Automelhoria).
pub const QUEM: &str = "PR automático (F26.02)";

/// Categoria da fila → categoria do PR. Correção no backend ganha o limite do backend; o resto da correção
/// é código, provado por teste (front end também: código Rust de janela se prova
/// por teste). O que mexe só no visual (CSS, JS, HTML e SVG das janelas) se prova por prints.
pub fn categoria(s: &Sugestao) -> Option<Categoria> {
    // estilo e script de janela não têm teste em Rust: a prova são os prints
    if s.area == "front_end" && [".css", ".js", ".html", ".svg"].iter().any(|e| s.path.ends_with(e)) {
        return Some(Categoria::FrontEnd);
    }
    Some(match s.category.as_str() {
        "correction" if s.area == "backend" => Categoria::Backend,
        "correction" => Categoria::Codigo,
        "security" => Categoria::Seguranca,
        "performance" => Categoria::Performance,
        "cleanup" => Categoria::Limpeza,
        "dependencies" => Categoria::Frameworks,
        "tools" => Categoria::Ferramentas,
        "intelligence" => Categoria::Inteligencia,
        _ => return None,
    })
}

/// Categorias que viram PR sozinhas. A inteligência fica de fora: a proposta da F26.05 só tem contagens (o
/// texto dos pedidos não sai do banco), então um teste escrito a partir dela seria palpite. Ela espera você
/// na página Automelhoria (ADR 0012).
const AUTOMATICAS: [Category; 6] = [Category::Correction, Category::Security, Category::Performance, Category::Cleanup, Category::Dependencies, Category::Tools];

fn cortar(t: &str, n: usize) -> String {
    t.chars().take(n).collect()
}

/// A sugestão no formato do motor. A descrição leva o que a fila provou: onde, o trecho e quantas vezes.
pub fn item(s: &Sugestao) -> Option<Item> {
    let categoria = categoria(s)?;
    let onde = if s.symbol.is_empty() { format!("{}:{}", s.path, s.line) } else { format!("{}:{} ({})", s.path, s.line, s.symbol) };
    let mut d = format!("{}\n\nOnde: {onde}\nVisto {} vez(es), confiança {:.2}.", s.subject.trim(), s.occurrences, s.confidence);
    if !s.snippet.trim().is_empty() {
        d.push_str(&format!("\nTrecho (a linha marcada com › é a da evidência):\n{}", s.snippet));
    }
    let item = Item { id: format!("s{}", s.id), categoria, titulo: cortar(s.title.trim(), MAX_TITULO), descricao: cortar(&d, MAX_DESCRICAO), arquivos: vec![s.path.clone()] };
    item.validar().ok().map(|_| item)
}

fn id_da_fila(id: &str) -> Option<i64> {
    id.strip_prefix('s')?.parse().ok()
}

pub struct FilaDaAutomelhoria {
    pub queue: Arc<Queue>,
    /// Confiança mínima (a fila já deixa abaixo de 0,6 "em observação").
    pub confianca_minima: f64,
}

impl Fila for FilaDaAutomelhoria {
    fn proximo(&self) -> Option<Item> {
        // poucas voltas: sugestão cujo trecho saiu do código é fechada e a próxima é tentada
        for _ in 0..5 {
            let s = self.queue.next(self.confianca_minima, &AUTOMATICAS)?;
            let v = self.queue.reverify(s.id).ok()?;
            if !v.file_exists || !v.line_present {
                let _ = self.queue.dismiss(s.id, "O trecho da evidência não está mais no código.");
                continue;
            }
            let Some(it) = item(&s) else {
                let _ = self.queue.dismiss(s.id, "Esta sugestão não cabe num PR automático.");
                continue;
            };
            if self.queue.claim(s.id, QUEM).is_err() {
                continue;
            }
            return Some(it);
        }
        None
    }

    fn concluir(&self, id: &str, r: &Resultado) {
        let Some(n) = id_da_fila(id) else { return };
        match r {
            Resultado::Aberto { url, numero, .. } => {
                let _ = self.queue.finish(n, if url.is_empty() { format!("PR #{numero}") } else { url.clone() }.as_str());
            }
            Resultado::Descartado { motivo, .. } => {
                let _ = self.queue.release(n);
                let _ = self.queue.dismiss(n, &format!("O PR automático não passou: {motivo}"));
            }
            Resultado::Adiado { .. } | Resultado::Interrompido { .. } => {
                let _ = self.queue.release(n);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sugestao(cat: &str, area: &str) -> Sugestao {
        Sugestao {
            id: 7,
            fingerprint: "f".into(),
            source: "clippy".into(),
            category: cat.into(),
            area: area.into(),
            subject: "clippy::needless_clone".into(),
            title: "Clone desnecessário em grafo.rs".into(),
            path: "Orion_Rust/crates/orion-core/src/grafo.rs".into(),
            line: 42,
            symbol: "fn montar".into(),
            snippet: "  41 │ let a = b;\n› 42 │ let c = a.clone();".into(),
            commit: String::new(),
            approximate: false,
            evidence: serde_json::Value::Null,
            confidence: 0.9,
            occurrences: 3,
            status: "open".into(),
            claimed_by: String::new(),
            result: String::new(),
            first_seen: 0.0,
            last_seen: 0.0,
        }
    }

    #[test]
    fn categorias_da_fila_viram_provas_do_pr() {
        assert_eq!(categoria(&sugestao("correction", "backend")), Some(Categoria::Backend));
        assert_eq!(categoria(&sugestao("correction", "front_end")), Some(Categoria::Codigo), "front end da fila se prova por teste");
        let mut css = sugestao("correction", "front_end");
        css.path = "Orion_Rust/crates/orion-main/assets/main.css".into();
        assert_eq!(categoria(&css), Some(Categoria::FrontEnd), "visual se prova por prints");
        assert_eq!(categoria(&sugestao("dependencies", "build")), Some(Categoria::Frameworks));
        assert_eq!(categoria(&sugestao("intelligence", "backend")), Some(Categoria::Inteligencia));
        assert_eq!(categoria(&sugestao("outra", "backend")), None);
    }

    #[test]
    fn item_leva_onde_trecho_e_id_seguro() {
        let it = item(&sugestao("cleanup", "backend")).unwrap();
        assert_eq!((it.id.as_str(), it.categoria), ("s7", Categoria::Limpeza));
        assert!(it.descricao.contains("Onde: Orion_Rust/crates/orion-core/src/grafo.rs:42 (fn montar)"));
        assert!(it.descricao.contains("› 42 │ let c = a.clone();") && it.descricao.contains("Visto 3 vez(es)"));
        assert_eq!(it.arquivos, ["Orion_Rust/crates/orion-core/src/grafo.rs"]);
        assert_eq!(id_da_fila("s7"), Some(7));
        assert_eq!(id_da_fila("7"), None);
    }
}
