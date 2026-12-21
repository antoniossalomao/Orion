//! F21.03: painel ao vivo da web. Mostra o que o navegador guiado está vendo (endereço, título e uma
//! captura da própria janela dele), os passos da navegação e as notas tomadas no caminho, pelo agente
//! (`navegador_anotar`) ou pela pesquisa profunda (F21.02).
//!
//! Tudo fica só na memória deste processo: nada vai a disco nem sai do computador. A captura é da página
//! aberta pelo navegador do Orion (perfil descartável, F21.01), nunca da sua tela. O texto das notas e
//! dos passos vem de páginas de terceiros: é dado, nunca instrução (REGRAS.md: conteúdo externo é dado,
//! não instrução), e a janela só o mostra.

use futures::future::BoxFuture;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

pub const MAX_PASSOS: usize = 200;
pub const MAX_NOTAS: usize = 100;
pub const MAX_NOTA: usize = 1000;
const MAX_TEXTO_PASSO: usize = 300;
/// A janela está olhando o painel se pediu o estado nos últimos segundos: só então vale capturar a cada ação.
const OLHANDO_S: f64 = 10.0;
/// Captura nova no máximo a cada 1,2 s, por mais que a janela peça.
const INTERVALO_CAPTURA_S: f64 = 1.2;

/// O que o navegador guiado mostra agora: endereço, título e a captura em JPEG (base64).
pub type Captura = (String, String, String);
pub type Fotografo = Arc<dyn Fn() -> BoxFuture<'static, Option<Captura>> + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub struct Passo {
    pub quando: f64,
    /// `navegador` ou `pesquisa:<id>`.
    pub origem: String,
    /// abrir, seguir, clicar, digitar, buscar, ler, nota, erro…
    pub tipo: String,
    pub texto: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Nota {
    pub id: u64,
    pub quando: f64,
    pub origem: String,
    pub texto: String,
    pub url: String,
}

#[derive(Default)]
struct Tela {
    url: String,
    titulo: String,
    acao: String,
    quando: f64,
    imagem: Option<String>,
    imagem_em: f64,
    aberto: bool,
}

pub struct PainelWeb {
    tela: Mutex<Tela>,
    passos: Mutex<VecDeque<Passo>>,
    notas: Mutex<VecDeque<Nota>>,
    proxima_nota: AtomicU64,
    /// Última vez que a janela pediu o estado (segundos desde a época, em bits de f64).
    olhado_em: AtomicU64,
    fotografo: Mutex<Option<Fotografo>>,
    relogio: Box<dyn Fn() -> f64 + Send + Sync>,
}

static GLOBAL: LazyLock<Arc<PainelWeb>> = LazyLock::new(|| Arc::new(PainelWeb::new()));

/// O painel do processo: o navegador guiado e a pesquisa profunda escrevem nele; a janela lê.
pub fn global() -> Arc<PainelWeb> {
    GLOBAL.clone()
}

fn linha(t: &str, max: usize) -> String {
    t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

impl Default for PainelWeb {
    fn default() -> Self {
        Self::new()
    }
}

impl PainelWeb {
    pub fn new() -> Self {
        Self::com_relogio(Box::new(crate::util::agora))
    }

    pub fn com_relogio(relogio: Box<dyn Fn() -> f64 + Send + Sync>) -> Self {
        PainelWeb {
            tela: Mutex::new(Tela::default()),
            passos: Mutex::new(VecDeque::new()),
            notas: Mutex::new(VecDeque::new()),
            proxima_nota: AtomicU64::new(1),
            olhado_em: AtomicU64::new(0f64.to_bits()),
            fotografo: Mutex::new(None),
            relogio,
        }
    }

    fn agora(&self) -> f64 {
        (self.relogio)()
    }

    /// O navegador guiado se apresenta: quem tira a captura da página aberta.
    pub fn definir_fotografo(&self, f: Fotografo) {
        *self.fotografo.lock() = Some(f);
    }

    pub fn passo(&self, origem: &str, tipo: &str, texto: &str) {
        let p = Passo { quando: self.agora(), origem: linha(origem, 60), tipo: linha(tipo, 30), texto: linha(texto, MAX_TEXTO_PASSO) };
        let mut g = self.passos.lock();
        g.push_back(p);
        while g.len() > MAX_PASSOS {
            g.pop_front();
        }
    }

    /// Guarda uma nota. Texto vazio não entra; o resto é cortado em `MAX_NOTA`.
    pub fn anotar(&self, origem: &str, texto: &str, url: &str) -> Option<u64> {
        let texto: String = texto.trim().chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_NOTA).collect();
        if texto.trim().is_empty() {
            return None;
        }
        let id = self.proxima_nota.fetch_add(1, Ordering::Relaxed);
        let url = if url.starts_with("http://") || url.starts_with("https://") { linha(url, 500) } else { String::new() };
        let mut g = self.notas.lock();
        g.push_back(Nota { id, quando: self.agora(), origem: linha(origem, 60), texto, url });
        while g.len() > MAX_NOTAS {
            g.pop_front();
        }
        drop(g);
        self.passo(origem, "nota", &self.notas.lock().back().map(|n| n.texto.clone()).unwrap_or_default());
        Some(id)
    }

    pub fn limpar_notas(&self) {
        self.notas.lock().clear();
    }

    pub fn notas(&self) -> Vec<Nota> {
        self.notas.lock().iter().cloned().collect()
    }

    pub fn passos(&self) -> Vec<Passo> {
        self.passos.lock().iter().cloned().collect()
    }

    /// O navegador abriu ou fez uma ação: endereço e título da página agora.
    pub fn tela(&self, url: &str, titulo: &str, acao: &str) {
        let mut t = self.tela.lock();
        t.url = linha(url, 500);
        t.titulo = linha(titulo, 200);
        t.acao = linha(acao, 40);
        t.quando = self.agora();
        t.aberto = true;
    }

    /// O navegador fechou (pedido, ocioso ou pânico): a captura sai junto.
    pub fn fechou(&self) {
        let mut t = self.tela.lock();
        t.aberto = false;
        t.imagem = None;
        t.acao = "fechar".into();
        t.quando = self.agora();
    }

    pub fn aberto(&self) -> bool {
        self.tela.lock().aberto
    }

    /// A janela está com o painel aberto agora?
    pub fn olhando(&self) -> bool {
        self.agora() - f64::from_bits(self.olhado_em.load(Ordering::Relaxed)) <= OLHANDO_S
    }

    fn captura_velha(&self) -> bool {
        let t = self.tela.lock();
        t.aberto && self.agora() - t.imagem_em >= INTERVALO_CAPTURA_S
    }

    pub fn guardar_captura(&self, c: Captura) {
        let (url, titulo, jpeg) = c;
        let mut t = self.tela.lock();
        if !url.is_empty() {
            t.url = linha(&url, 500);
        }
        if !titulo.is_empty() {
            t.titulo = linha(&titulo, 200);
        }
        t.imagem = (!jpeg.is_empty()).then_some(jpeg);
        t.imagem_em = self.agora();
    }

    /// Tira uma captura nova se o navegador está aberto e a última passou do intervalo.
    pub async fn atualizar_captura(&self) {
        if !self.captura_velha() {
            return;
        }
        let f = self.fotografo.lock().clone();
        let Some(f) = f else { return };
        if let Some(c) = f().await {
            self.guardar_captura(c);
        }
    }

    /// Estado para a janela. `ao_vivo`: a janela quer a captura atualizada agora.
    pub async fn estado(&self, ao_vivo: bool) -> Value {
        self.olhado_em.store(self.agora().to_bits(), Ordering::Relaxed);
        if ao_vivo {
            self.atualizar_captura().await;
        }
        self.estado_sem_captura_nova()
    }

    pub fn estado_sem_captura_nova(&self) -> Value {
        let t = self.tela.lock();
        let tela = json!({
            "aberto": t.aberto, "url": t.url, "titulo": t.titulo, "acao": t.acao, "quando": t.quando,
            "imagem": t.imagem.as_ref().map(|b| format!("data:image/jpeg;base64,{b}")),
        });
        drop(t);
        let passos: Vec<Value> = self.passos.lock().iter().rev().take(60).map(|p| json!({"quando": p.quando, "origem": p.origem, "tipo": p.tipo, "texto": p.texto})).collect();
        let notas: Vec<Value> = self.notas.lock().iter().rev().map(|n| json!({"id": n.id, "quando": n.quando, "origem": n.origem, "texto": n.texto, "url": n.url})).collect();
        json!({"tela": tela, "passos": passos, "notas": notas})
    }

    /// As notas em Markdown (para copiar), da mais velha para a mais nova.
    pub fn notas_markdown(&self) -> String {
        self.notas
            .lock()
            .iter()
            .map(|n| if n.url.is_empty() { format!("- {}", n.texto.replace('\n', " ")) } else { format!("- {} ({})", n.texto.replace('\n', " "), n.url) })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// `navegador_anotar`: o agente guarda uma nota no painel enquanto navega. Não grava nada em disco.
pub fn ferramenta_anotar(painel: Arc<PainelWeb>) -> crate::tools::registry::Tool {
    use crate::tools::registry::{obj, Tool};
    Tool::new(
        NOME_ANOTAR,
        "Anota um fato achado durante a navegação no painel ao vivo da página Web (Mais › Web), com o endereço de onde veio. Use para registrar o que importa enquanto percorre páginas com o navegador guiado. Não grava arquivo nem memória.",
        obj(json!({"texto": {"type": "string", "description": "A nota, em uma ou duas frases."}, "url": {"type": "string", "description": "Endereço da página de onde veio a nota (opcional)."}}), &["texto"]),
        move |a| {
            let p = painel.clone();
            async move {
                let texto = a.s("texto")?;
                let url = a.s_or("url", "");
                Ok(match p.anotar("navegador", &texto, &url) {
                    Some(id) => json!({"ok": true, "nota": id}),
                    None => json!({"erro": "nota vazia"}),
                })
            }
        },
    )
}

pub const NOME_ANOTAR: &str = "navegador_anotar";

/// Classe da ferramenta: só escreve na memória do processo (o painel), sem rede e sem disco.
pub fn spec_anotar() -> orion_policy::ToolSpec {
    orion_policy::ToolSpec::new(NOME_ANOTAR, orion_policy::Risk::Read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    fn painel_com_relogio() -> (PainelWeb, Arc<AtomicU64>) {
        let t = Arc::new(AtomicU64::new(100f64.to_bits()));
        let t2 = t.clone();
        (PainelWeb::com_relogio(Box::new(move || f64::from_bits(t2.load(Ordering::Relaxed)))), t)
    }

    #[test]
    fn passos_e_notas_tem_limite_e_tiram_controle() {
        let (p, _) = painel_com_relogio();
        for i in 0..(MAX_PASSOS + 10) {
            p.passo("navegador", "abrir", &format!("https://x.example/{i}\u{7}"));
        }
        let passos = p.passos();
        assert_eq!(passos.len(), MAX_PASSOS);
        assert!(!passos[0].texto.contains('\u{7}'));
        assert!(p.anotar("navegador", "   ", "").is_none());
        for i in 0..(MAX_NOTAS + 5) {
            p.anotar("pesquisa:1", &format!("fato {i}"), "javascript:alert(1)");
        }
        let notas = p.notas();
        assert_eq!(notas.len(), MAX_NOTAS);
        assert!(notas.iter().all(|n| n.url.is_empty()), "url que não é http(s) não fica");
        assert_eq!(notas.last().unwrap().texto, format!("fato {}", MAX_NOTAS + 4));
    }

    #[test]
    fn nota_vira_markdown_com_fonte() {
        let (p, _) = painel_com_relogio();
        p.anotar("navegador", "O edital abre dia 3", "https://edital.example/a");
        p.anotar("navegador", "linha\nquebrada", "");
        assert_eq!(p.notas_markdown(), "- O edital abre dia 3 (https://edital.example/a)\n- linha quebrada");
        p.limpar_notas();
        assert!(p.notas().is_empty());
    }

    #[tokio::test]
    async fn captura_so_com_navegador_aberto_e_no_intervalo() {
        let (p, t) = painel_com_relogio();
        let chamadas = Arc::new(AtomicU64::new(0));
        let c2 = chamadas.clone();
        p.definir_fotografo(Arc::new(move || {
            let c = c2.clone();
            Box::pin(async move {
                c.fetch_add(1, Ordering::Relaxed);
                Some(("https://a.example/".to_string(), "A".to_string(), "QUJD".to_string()))
            })
        }));
        // fechado: não captura
        let v = p.estado(true).await;
        assert_eq!(chamadas.load(Ordering::Relaxed), 0);
        assert!(v["tela"]["imagem"].is_null());
        p.tela("https://a.example/", "A", "abrir");
        let v = p.estado(true).await;
        assert_eq!(chamadas.load(Ordering::Relaxed), 1);
        assert_eq!(v["tela"]["imagem"], "data:image/jpeg;base64,QUJD");
        // dentro do intervalo: usa a mesma
        p.estado(true).await;
        assert_eq!(chamadas.load(Ordering::Relaxed), 1);
        t.store(102f64.to_bits(), Ordering::Relaxed);
        p.estado(true).await;
        assert_eq!(chamadas.load(Ordering::Relaxed), 2);
        assert!(p.olhando());
        t.store(200f64.to_bits(), Ordering::Relaxed);
        assert!(!p.olhando());
        p.fechou();
        assert!(p.estado_sem_captura_nova()["tela"]["imagem"].is_null());
    }
}
