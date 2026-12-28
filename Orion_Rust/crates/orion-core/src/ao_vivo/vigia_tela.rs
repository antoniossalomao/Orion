//! A tela da sessão ao vivo entre um pedido e outro (F28, tema tela):
//! - **cache da leitura**: a última leitura da janela em uso volta na hora quando a assinatura do quadro diz que
//!   a tela não mudou ([`super::quadro`]); qualquer ação do Orion apaga (ligado nas Configurações);
//! - **vigia** (opcional, desligado): olha a janela em uso em ritmo por atividade, avisa a legenda quando aparece
//!   uma janela ou diálogo novo e, com a tela parada depois de mudar, já deixa a leitura pronta para o próximo
//!   pedido. Não age sozinho: só mostra e guarda;
//! - **linhas do último OCR** da janela, para conferir o clique por posição pelo nome;
//! - **volta sozinha** depois que você larga o mouse e o teclado (opcional, desligado; [`super::freio::Retomada`]).
//!
//! Tudo só na memória, com teto, e solto no fim da sessão (REGRAS.md: áudio e imagem não vão para o disco; o
//! texto lido na tela é dado, nunca instrução).

use super::freio::{self, Volta};
use super::quadro::CacheLeitura;
use super::tela::{self, Alcance, Candidato};
use super::{agente, Fase, Sessao};
use crate::tools::apps::model::Janela;
use parking_lot::Mutex;
#[cfg(windows)]
use serde_json::json;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// O que as Configurações ligam para a tela da sessão.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Opcoes {
    /// Reaproveitar a leitura quando a tela não mudou e assentar pela assinatura depois de agir.
    pub cache: bool,
    /// Vigia proativo da janela em uso.
    pub vigia: bool,
    /// Voltar sozinho 1,5 s depois que você larga o mouse e o teclado.
    pub retomar_sozinho: bool,
}

/// Avisos do vigia guardados para o próximo pedido, no máximo.
pub const EVENTOS_MAX: usize = 4;
/// Quanto as linhas do último OCR valem para conferir um clique.
pub const VALIDADE_OCR: Duration = Duration::from_secs(60);
/// Janelas já vistas na sessão (para dizer "nova" só uma vez), no máximo.
pub const VISTAS_MAX: usize = 64;
/// O mesmo clique recusado, mandado de novo dentro disto, vai.
pub const RECUSA_VALE: Duration = Duration::from_secs(30);
/// Pontos a menos que isto contam como o mesmo clique.
const MESMO_PONTO: i32 = 30;
/// Pré-leitura do vigia: no máximo uma a cada.
#[cfg(windows)]
const PRE_LEITURA_INTERVALO: Duration = Duration::from_millis(1500);

/// Linhas do último OCR: janela, quando e as linhas (já em pixels da tela).
type UltimoOcr = Option<(isize, Instant, Vec<Candidato>)>;

#[derive(Default)]
pub struct TelaViva {
    pub(super) cache: Arc<CacheLeitura>,
    ocr: Mutex<UltimoOcr>,
    recusa: Mutex<Option<(String, (i32, i32), Instant)>>,
    pub(super) retomada: Mutex<freio::Retomada>,
    eventos: Mutex<VecDeque<String>>,
    parar: Arc<AtomicBool>,
}

impl TelaViva {
    /// Guarda as linhas do OCR da janela (já em pixels da tela), no lugar das anteriores.
    pub fn guardar_ocr(&self, hwnd: isize, linhas: Vec<Candidato>) {
        *self.ocr.lock() = Some((hwnd, Instant::now(), linhas.into_iter().take(200).collect()));
    }

    pub fn ocr_de(&self, hwnd: isize) -> Vec<Candidato> {
        match &*self.ocr.lock() {
            Some((h, t, l)) if *h == hwnd && t.elapsed() < VALIDADE_OCR => l.clone(),
            _ => vec![],
        }
    }

    /// `true` se este clique deve ser recusado agora (a primeira vez); o mesmo clique de novo, logo depois, vai.
    pub fn recusar_uma_vez(&self, alvo: &str, p: (i32, i32), agora: Instant) -> bool {
        let a = alvo.trim().to_lowercase();
        let mut r = self.recusa.lock();
        if let Some((ra, rp, t)) = &*r {
            if *ra == a && (rp.0 - p.0).abs().max((rp.1 - p.1).abs()) <= MESMO_PONTO && agora.saturating_duration_since(*t) < RECUSA_VALE {
                *r = None;
                return false;
            }
        }
        *r = Some((a, p, agora));
        true
    }

    pub fn evento(&self, texto: String) {
        let mut e = self.eventos.lock();
        e.push_back(texto);
        while e.len() > EVENTOS_MAX {
            e.pop_front();
        }
    }

    pub fn tirar_eventos(&self) -> Vec<String> {
        self.eventos.lock().drain(..).collect()
    }

    /// Uma ação do Orion mexeu na tela: a leitura guardada não vale mais.
    pub fn depois_de_agir(&self) {
        self.cache.invalidar();
    }

    /// Fim da sessão: para o vigia e solta tudo.
    pub fn encerrar(&self) {
        self.parar.store(true, Ordering::SeqCst);
        self.cache.invalidar();
        self.ocr.lock().take();
        self.recusa.lock().take();
        self.eventos.lock().clear();
        self.retomada.lock().esquecer();
        #[cfg(windows)]
        super::quadro_win::esquecer();
    }
}

/// Lê a janela, reaproveitando a última leitura se ela é da mesma janela, vale ainda e a tela não mudou. Sem
/// `ligado`, ou fora do Windows, lê sempre. Bloqueante.
pub fn ler_com_cache(cache: &CacheLeitura, j: &Janela, busca: &str, al: &Alcance, ligado: bool) -> Result<Value, String> {
    if !ligado || !busca.is_empty() {
        return tela::ler(j, busca, al);
    }
    #[cfg(windows)]
    {
        // a assinatura vem antes da leitura: se a tela mudar durante a leitura, a próxima conferência erra para
        // o lado seguro (relê)
        let q = super::quadro_win::assinatura_da_janela(j.hwnd);
        if let Some(q) = &q {
            if let Some(mut v) = cache.pegar(j.hwnd, q, Instant::now()) {
                if v.is_object() {
                    v["da_memoria"] = json!(true);
                }
                return Ok(v);
            }
        }
        let v = tela::ler(j, busca, al)?;
        if let Some(q) = q {
            cache.guardar(j.hwnd, q, &v, Instant::now());
        }
        Ok(v)
    }
    #[cfg(not(windows))]
    {
        let _ = cache;
        tela::ler(j, busca, al)
    }
}

impl Sessao {
    /// Liga o vigia proativo, se pedido nas Configurações (só no Windows).
    pub(super) fn ligar_vigia(self: &Arc<Self>) {
        #[cfg(windows)]
        if self.cfg.tela.vigia {
            let fraco = Arc::downgrade(self);
            let parar = self.tela_viva.parar.clone();
            let _ = std::thread::Builder::new().name("orion-ao-vivo-vigia".into()).spawn(move || vigiar(fraco, parar));
        }
    }

    /// Antes de o freio puxar pela sua mão: guarda a tarefa para a volta sozinha.
    #[cfg(windows)]
    pub(super) fn pausa_pela_mao(&self) {
        let tarefa = self.estado.lock().tarefa.clone();
        self.tela_viva.retomada.lock().pausou_pela_mao(tarefa, Instant::now());
    }

    /// A cada volta do vigia da sessão (200 ms): volta sozinho se você largou o mouse e o teclado.
    pub(super) async fn talvez_voltar_sozinho(self: &Arc<Self>) {
        let pausado = self.freio.pausado();
        let volta = self.tela_viva.retomada.lock().decidir(self.cfg.tela.retomar_sozinho, pausado, self.freio.motivo(), Instant::now());
        match volta {
            Volta::Nada => {}
            Volta::Esgotou => self.legenda("Você mexeu de novo: fico pausado. Diga \"continua\" quando quiser.", Duration::from_secs(6)),
            Volta::Retomar { tarefa } => {
                self.retomar();
                let tx = self.agente_tx.lock().clone();
                match (tarefa, tx) {
                    (Some(t), Some(tx)) => {
                        {
                            let mut e = self.estado.lock();
                            e.tarefa = Some(t.clone());
                            e.fase = Fase::Pensando;
                        }
                        self.legenda("Voltei: continuo de onde parei.", Duration::from_secs(4));
                        let contexto = self.contexto_da_tela().await;
                        let pedido = format!("[O Antônio mexeu no mouse ou no teclado e o Orion pausou; ele largou e o Orion voltou sozinho. Confira a tela antes de agir: algo pode ter mudado.] Continue a tarefa de onde parou: {t}{contexto}");
                        let _ = tx.send(agente::Ordem::Pedido(pedido));
                    }
                    _ => self.legenda("Voltei.", Duration::from_secs(3)),
                }
            }
        }
    }

    /// Avisos do vigia desde o último pedido, para irem junto da janela em uso.
    pub(super) fn avisos_da_tela(&self) -> String {
        let e = self.tela_viva.tirar_eventos();
        if e.is_empty() {
            String::new()
        } else {
            format!("\nMudou desde o último pedido: {}", e.join("; "))
        }
    }
}

/// Uma janela ou diálogo que apareceu: título curto para a legenda e para o próximo pedido. O título é
/// conteúdo de outro programa: dado, nunca instrução.
pub fn aviso_de_janela(titulo: &str, classe: &str) -> String {
    let t: String = titulo.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let (um, o, tipo) = if classe == "#32770" { ("um", "o", "diálogo") } else { ("uma", "a", "janela") };
    if t.is_empty() {
        format!("apareceu {um} {tipo} sem título")
    } else {
        format!("apareceu {o} {tipo} «{t}»")
    }
}

/// Janelas já vistas na sessão, com teto: a mais antiga sai.
#[derive(Debug, Default)]
pub struct Vistas(VecDeque<isize>);

impl Vistas {
    /// `true` se a janela ainda não tinha sido vista.
    pub fn nova(&mut self, hwnd: isize) -> bool {
        if self.0.contains(&hwnd) {
            return false;
        }
        self.0.push_back(hwnd);
        while self.0.len() > VISTAS_MAX {
            self.0.pop_front();
        }
        true
    }
}

#[cfg(windows)]
fn vigiar(fraco: std::sync::Weak<Sessao>, parar: Arc<AtomicBool>) {
    use super::quadro::{self, Assinatura};
    use super::quadro_win;
    let mut ultima: Option<(isize, Assinatura)> = None;
    let mut mudou_em: Option<Instant> = None;
    let mut estaveis = 0u32;
    let mut vistas = Vistas::default();
    let mut primeira = true;
    let mut pre_leitura: Option<Instant> = None;
    loop {
        let (rodando, encerrada) = match fraco.upgrade() {
            Some(s) => (matches!(s.estado.lock().fase, Fase::Agindo | Fase::Pensando), s.encerrada()),
            None => return,
        };
        if encerrada || parar.load(Ordering::SeqCst) {
            return;
        }
        let espera = quadro::ritmo(rodando, mudou_em.map(|t| t.elapsed()));
        let ate = Instant::now() + espera;
        while Instant::now() < ate {
            if parar.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50).min(ate.saturating_duration_since(Instant::now())));
        }
        let Some(s) = fraco.upgrade() else { return };
        if s.encerrada() || s.freio.pausado() {
            continue;
        }
        let Some(foco) = quadro_win::em_foco() else { continue };
        if quadro_win::eh_do_orion(foco.pid) {
            continue;
        }
        // janela ou diálogo novo em primeiro plano: avisa a legenda e guarda para o próximo pedido
        let nova = vistas.nova(foco.hwnd);
        if nova && !primeira {
            let aviso = aviso_de_janela(&foco.titulo, &foco.classe);
            s.tela_viva.evento(aviso.clone());
            {
                let mut e = s.estado.lock();
                e.passos.push_back(json!({"hora": super::hora(), "origem": "tela", "texto": aviso}));
                while e.passos.len() > super::PASSOS_GUARDADOS {
                    e.passos.pop_front();
                }
            }
            if !matches!(s.estado.lock().fase, Fase::Falando) {
                let mut l: String = aviso.chars().take(1).flat_map(char::to_uppercase).collect();
                l.extend(aviso.chars().skip(1));
                s.legenda(&l, Duration::from_secs(4));
            }
        }
        primeira = false;
        let Some(q) = quadro_win::assinatura_da_janela(foco.hwnd) else { continue };
        match &ultima {
            Some((h, a)) if *h == foco.hwnd && !a.comparar(&q).mudou() => estaveis += 1,
            _ => {
                mudou_em = Some(Instant::now());
                estaveis = 0;
            }
        }
        // a tela parou depois de mudar, ninguém pedindo nada: deixa a leitura pronta para o próximo pedido
        let pode_ler = s.cfg.tela.cache && estaveis == 1 && !rodando && matches!(s.estado.lock().fase, Fase::Ouvindo) && pre_leitura.is_none_or(|t| t.elapsed() >= PRE_LEITURA_INTERVALO);
        if pode_ler && !s.tela_viva.cache.tem(foco.hwnd, &q, Instant::now()) {
            let al = s.alcance();
            if let Ok(j) = tela::janela(None, &al) {
                if j.hwnd == foco.hwnd {
                    pre_leitura = Some(Instant::now());
                    if let Ok(v) = tela::ler(&j, "", &al) {
                        s.tela_viva.cache.guardar(j.hwnd, q.clone(), &v, Instant::now());
                    }
                }
            }
        }
        drop(s);
        ultima = Some((foco.hwnd, q));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn recusa_uma_vez_e_o_mesmo_clique_de_novo_vai() {
        let t = TelaViva::default();
        let agora = Instant::now();
        assert!(t.recusar_uma_vez("Salvar", (100, 100), agora));
        assert!(!t.recusar_uma_vez("salvar ", (110, 95), agora + Duration::from_secs(2)), "o mesmo clique de novo vai");
        assert!(t.recusar_uma_vez("Salvar", (100, 100), agora + Duration::from_secs(3)), "depois de ir, recusa de novo se errar");
        assert!(t.recusar_uma_vez("Salvar", (400, 100), agora + Duration::from_secs(4)), "outro ponto é outro clique");
        assert!(t.recusar_uma_vez("Salvar", (400, 100), agora + RECUSA_VALE + Duration::from_secs(5)), "passou da validade");
    }

    #[test]
    fn avisos_tem_teto_e_saem_uma_vez() {
        let t = TelaViva::default();
        for n in 0..10 {
            t.evento(format!("e{n}"));
        }
        assert_eq!(t.tirar_eventos(), vec!["e6", "e7", "e8", "e9"]);
        assert!(t.tirar_eventos().is_empty());
    }

    #[test]
    fn ocr_vale_so_para_a_mesma_janela() {
        let t = TelaViva::default();
        t.guardar_ocr(5, vec![Candidato { nome: "Ok".into(), retangulo: [0, 0, 10, 10], clicavel: true }]);
        assert_eq!(t.ocr_de(5).len(), 1);
        assert!(t.ocr_de(6).is_empty());
        t.encerrar();
        assert!(t.ocr_de(5).is_empty(), "o fim da sessão solta tudo");
    }

    #[test]
    fn janela_nova_so_uma_vez_e_com_teto() {
        let mut v = Vistas::default();
        assert!(v.nova(1));
        assert!(!v.nova(1));
        for h in 2..200 {
            v.nova(h);
        }
        assert!(v.0.len() <= VISTAS_MAX);
        assert!(v.nova(1), "a mais antiga saiu");
        assert_eq!(aviso_de_janela("Salvar  como", "#32770"), "apareceu o diálogo «Salvar como»");
        assert_eq!(aviso_de_janela("", "Chrome_WidgetWin_1"), "apareceu uma janela sem título");
    }
}
