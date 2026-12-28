//! Assinatura do quadro (F28: reler só quando a tela muda): uma miniatura cinza de [`LARGURA`]×[`ALTURA`] da
//! janela em uso, que diz barato se a tela mudou desde a última leitura, se assentou depois de uma ação e em
//! que ritmo vale a pena olhar de novo.
//!
//! Só a miniatura fica guardada (2.304 bytes), nunca o quadro; tudo vive na memória do processo e cai com a
//! sessão (REGRAS.md: áudio e imagem não vão para o disco). As ideias de comparar a miniatura, ignorar o
//! cursor piscando e assentar em amostras seguidas vêm do open-skydive (`Frame::difference`, `wait_settled`,
//! MIT/Apache-2.0), do freefall (`capture/gate.py`, MIT) e do opensky (`tools.py`, MIT); o código é nosso.

use serde_json::Value;
use std::time::{Duration, Instant};

/// Tamanho da miniatura (proporção 16:9).
pub const LARGURA: usize = 64;
pub const ALTURA: usize = 36;
/// Uma casa da miniatura cuja média de cinza andou mais que isto (0 a 255) mudou de verdade.
pub const LIMIAR_CELULA: u8 = 4;
/// Uma casa só, com mudança até isto, é o cursor de texto piscando: não conta.
pub const CURSOR_MAX: u8 = 12;
/// Diferença média (0 a 255) a partir da qual a mudança é grande (janela nova, página nova, diálogo).
pub const LIMIAR_GRANDE: f32 = 6.0;
/// Quanto a leitura guardada vale sem a tela mudar.
pub const VALIDADE_CACHE: Duration = Duration::from_secs(4);
/// Leitura maior que isto (JSON) não é guardada: o cache nunca passa deste teto.
pub const TETO_CACHE_BYTES: usize = 256 * 1024;
/// Uma janela do Orion que cobre mais que esta fração da área não é mascarada: mascarar quase tudo faria
/// qualquer tela parecer igual (o erro perigoso). Sem máscara, ela só causa releituras a mais (o erro seguro).
pub const MASCARA_MAX: f32 = 0.4;

/// Miniatura cinza de uma área da tela, em pixels físicos (`area` = `[x, y, largura, altura]`).
#[derive(Clone, PartialEq, Eq)]
pub struct Assinatura {
    pub area: [i32; 4],
    cinza: Box<[u8; LARGURA * ALTURA]>,
}

impl std::fmt::Debug for Assinatura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Assinatura({:?})", self.area)
    }
}

impl Assinatura {
    /// Reduz pixels BGRA (`largura`×`altura`, de cima para baixo) à miniatura, pela média de cada casa. Os
    /// retângulos de `mascaras` (pixels da tela, como `area`) ficam de fora: as janelas do próprio Orion
    /// (bolinha, marcas, legenda) não contam como mudança da tela. Casa toda mascarada vale 0 nos dois quadros.
    pub fn de_bgra(bgra: &[u8], largura: usize, altura: usize, area: [i32; 4], mascaras: &[[i32; 4]]) -> Option<Self> {
        if largura == 0 || altura == 0 || bgra.len() < largura * altura * 4 || area[2] <= 0 || area[3] <= 0 {
            return None;
        }
        let total = area[2] as f32 * area[3] as f32;
        // máscaras em pixels da imagem, só as que cabem no teto
        let (ex, ey) = (largura as f32 / area[2] as f32, altura as f32 / area[3] as f32);
        let mascaras: Vec<[usize; 4]> = mascaras
            .iter()
            .filter_map(|m| {
                let x0 = m[0].max(area[0]);
                let y0 = m[1].max(area[1]);
                let x1 = (m[0] + m[2]).min(area[0] + area[2]);
                let y1 = (m[1] + m[3]).min(area[1] + area[3]);
                (x1 > x0 && y1 > y0 && ((x1 - x0) as f32 * (y1 - y0) as f32) / total <= MASCARA_MAX).then(|| {
                    let px = |v: i32, base: i32, e: f32, max: usize| (((v - base) as f32 * e).round().max(0.0) as usize).min(max);
                    [px(x0, area[0], ex, largura), px(y0, area[1], ey, altura), px(x1, area[0], ex, largura), px(y1, area[1], ey, altura)]
                })
            })
            .collect();
        let mascarado = |x: usize, y: usize| mascaras.iter().any(|m| x >= m[0] && x < m[2] && y >= m[1] && y < m[3]);
        let mut soma = [0u32; LARGURA * ALTURA];
        let mut conta = [0u32; LARGURA * ALTURA];
        for y in 0..altura {
            let cy = (y * ALTURA / altura).min(ALTURA - 1);
            let linha = &bgra[y * largura * 4..(y + 1) * largura * 4];
            for x in 0..largura {
                if !mascaras.is_empty() && mascarado(x, y) {
                    continue;
                }
                let cx = (x * LARGURA / largura).min(LARGURA - 1);
                let p = &linha[x * 4..x * 4 + 4];
                // luminância aproximada (BT.601) em inteiros
                let l = (u32::from(p[2]) * 77 + u32::from(p[1]) * 150 + u32::from(p[0]) * 29) >> 8;
                soma[cy * LARGURA + cx] += l;
                conta[cy * LARGURA + cx] += 1;
            }
        }
        let mut cinza = Box::new([0u8; LARGURA * ALTURA]);
        for (i, c) in cinza.iter_mut().enumerate() {
            if let Some(m) = soma[i].checked_div(conta[i]) {
                *c = m.min(255) as u8;
            }
        }
        Some(Self { area, cinza })
    }

    /// Compara com outro quadro da mesma área.
    pub fn comparar(&self, outro: &Assinatura) -> Comparacao {
        if self.area[2..] != outro.area[2..] {
            return Comparacao { media: 255.0, celulas: LARGURA * ALTURA, maior: 255, caixa: Some([0, 0, LARGURA, ALTURA]) };
        }
        let mut soma = 0u32;
        let (mut celulas, mut maior) = (0usize, 0u8);
        let (mut x0, mut y0, mut x1, mut y1) = (LARGURA, ALTURA, 0usize, 0usize);
        for (i, (a, b)) in self.cinza.iter().zip(outro.cinza.iter()).enumerate() {
            let d = a.abs_diff(*b);
            soma += u32::from(d);
            maior = maior.max(d);
            if d > LIMIAR_CELULA {
                celulas += 1;
                let (x, y) = (i % LARGURA, i / LARGURA);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        let caixa = (celulas > 0).then(|| [x0, y0, x1 - x0, y1 - y0]);
        Comparacao { media: soma as f32 / (LARGURA * ALTURA) as f32, celulas, maior, caixa }
    }

    /// A parte que mudou, em pixels da tela.
    pub fn caixa_na_tela(&self, c: &Comparacao) -> Option<[i32; 4]> {
        let [x, y, w, h] = c.caixa?;
        let (ex, ey) = (self.area[2] as f32 / LARGURA as f32, self.area[3] as f32 / ALTURA as f32);
        Some([self.area[0] + (x as f32 * ex) as i32, self.area[1] + (y as f32 * ey) as i32, (w as f32 * ex).ceil() as i32, (h as f32 * ey).ceil() as i32])
    }
}

/// Resultado de [`Assinatura::comparar`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Comparacao {
    /// Diferença média por casa, de 0 a 255.
    pub media: f32,
    /// Casas que mudaram mais que [`LIMIAR_CELULA`].
    pub celulas: usize,
    /// A maior mudança de uma casa.
    pub maior: u8,
    /// Caixa das casas que mudaram, em casas da miniatura (`[x, y, largura, altura]`).
    pub caixa: Option<[usize; 4]>,
}

impl Comparacao {
    /// O cursor piscando muda uma casa só, e pouco. Uma letra digitada muda mais e conta.
    pub fn parece_cursor(&self) -> bool {
        self.celulas == 1 && self.maior <= CURSOR_MAX
    }

    pub fn mudou(&self) -> bool {
        self.celulas > 0 && !self.parece_cursor()
    }

    pub fn grande(&self) -> bool {
        self.media >= LIMIAR_GRANDE
    }
}

/// De quanto em quanto tempo o vigia olha a janela em uso: rápido com tarefa rodando, médio logo depois de
/// uma mudança, devagar com a tela parada (ideia do `frame_gap` do freefall).
pub fn ritmo(tarefa_rodando: bool, desde_mudanca: Option<Duration>) -> Duration {
    if tarefa_rodando {
        Duration::from_millis(300)
    } else if desde_mudanca.is_some_and(|d| d < Duration::from_secs(5)) {
        Duration::from_secs(1)
    } else {
        Duration::from_secs(3)
    }
}

/// Espera a tela assentar depois de uma ação: assentou quando mudou em relação ao quadro de antes e duas
/// amostras seguidas saíram iguais. Sem quadro de antes, só a estabilidade não basta (pode não ter mudado
/// nada ainda), então quem chama continua esperando o aviso do Windows ou o prazo.
#[derive(Debug, Default)]
pub struct Assentar {
    antes: Option<Assinatura>,
    ultima: Option<Assinatura>,
    mudou: bool,
    estaveis: u32,
}

impl Assentar {
    pub fn novo(antes: Option<Assinatura>) -> Self {
        Self { antes, ..Default::default() }
    }

    /// Uma amostra nova; `true` quando a tela mudou e já assentou.
    pub fn amostra(&mut self, q: Assinatura) -> bool {
        if self.antes.as_ref().is_some_and(|a| a.comparar(&q).mudou()) {
            self.mudou = true;
        }
        match &self.ultima {
            Some(u) if !u.comparar(&q).mudou() => self.estaveis += 1,
            _ => self.estaveis = 0,
        }
        self.ultima = Some(q);
        self.mudou && self.estaveis >= 1
    }

    /// A tela mudou em relação ao quadro de antes (mesmo sem assentar ainda).
    pub fn mudou(&self) -> bool {
        self.mudou
    }
}

/// A última leitura da janela em uso, com a assinatura de quando foi lida. Uma entrada só, com teto de
/// tamanho e validade curta; qualquer ação do Orion apaga.
#[derive(Default)]
pub struct CacheLeitura {
    entrada: parking_lot::Mutex<Option<Guardado>>,
}

struct Guardado {
    hwnd: isize,
    assinatura: Assinatura,
    quando: Instant,
    valor: Value,
}

impl CacheLeitura {
    /// A leitura guardada, se é da mesma janela, ainda vale e a tela não mudou.
    pub fn pegar(&self, hwnd: isize, agora_q: &Assinatura, agora: Instant) -> Option<Value> {
        let e = self.entrada.lock();
        let g = e.as_ref()?;
        (g.hwnd == hwnd && agora.saturating_duration_since(g.quando) < VALIDADE_CACHE && g.assinatura.area == agora_q.area && !g.assinatura.comparar(agora_q).mudou()).then(|| g.valor.clone())
    }

    /// Guarda a leitura (feita depois de tirar a assinatura `q`). Acima do teto, não guarda e apaga a anterior.
    pub fn guardar(&self, hwnd: isize, q: Assinatura, valor: &Value, agora: Instant) {
        let tamanho = serde_json::to_vec(valor).map(|v| v.len()).unwrap_or(usize::MAX);
        *self.entrada.lock() = (tamanho <= TETO_CACHE_BYTES).then(|| Guardado { hwnd, assinatura: q, quando: agora, valor: valor.clone() });
    }

    /// Esta janela e esta assinatura já estão guardadas e valendo?
    pub fn tem(&self, hwnd: isize, q: &Assinatura, agora: Instant) -> bool {
        self.pegar(hwnd, q, agora).is_some()
    }

    pub fn invalidar(&self) {
        *self.entrada.lock() = None;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Tela de 640×360 com um fundo cinza e um retângulo branco onde pedirem.
    fn tela(ret: Option<[usize; 4]>, fundo: u8) -> Vec<u8> {
        let (w, h) = (640usize, 360usize);
        let mut v = vec![fundo; w * h * 4];
        if let Some([x, y, rw, rh]) = ret {
            for yy in y..(y + rh).min(h) {
                for xx in x..(x + rw).min(w) {
                    let i = (yy * w + xx) * 4;
                    v[i..i + 3].copy_from_slice(&[255, 255, 255]);
                }
            }
        }
        v
    }

    fn q(px: &[u8], mascaras: &[[i32; 4]]) -> Assinatura {
        Assinatura::de_bgra(px, 640, 360, [100, 50, 640, 360], mascaras).unwrap()
    }

    #[test]
    fn mesma_tela_nao_muda_e_dialogo_novo_muda_muito() {
        let a = q(&tela(None, 40), &[]);
        let b = q(&tela(None, 40), &[]);
        assert!(!a.comparar(&b).mudou());
        let dialogo = q(&tela(Some([200, 100, 240, 160]), 40), &[]);
        let c = a.comparar(&dialogo);
        assert!(c.mudou() && c.grande(), "{c:?}");
        let caixa = a.caixa_na_tela(&c).unwrap();
        assert!(caixa[0] >= 100 + 190 && caixa[0] <= 100 + 200 && caixa[2] >= 240, "{caixa:?}");
    }

    #[test]
    fn cursor_piscando_nao_conta_mas_letra_digitada_conta() {
        let a = q(&tela(None, 40), &[]);
        // cursor: 1 px de largura e 5 de altura, dentro de uma casa (10×10 px nesta tela)
        let cursor = q(&tela(Some([301, 101, 1, 5]), 40), &[]);
        let c = a.comparar(&cursor);
        assert!(c.parece_cursor() && !c.mudou(), "{c:?}");
        // letra: 6×8 px
        let letra = q(&tela(Some([301, 101, 6, 8]), 40), &[]);
        assert!(a.comparar(&letra).mudou());
    }

    #[test]
    fn janela_do_orion_mascarada_nao_vira_mudanca() {
        // a bolinha do Orion aparece no topo; com a máscara, a tela continua igual
        let bolinha = [100 + 300, 50, 64, 56];
        let a = q(&tela(None, 40), &[bolinha]);
        let b = q(&tela(Some([300, 0, 64, 56]), 40), &[bolinha]);
        assert!(!a.comparar(&b).mudou());
        // máscara que cobre quase tudo é recusada: mascarar tudo faria tudo parecer igual
        let tudo = [0, 0, 2000, 2000];
        let c = q(&tela(None, 40), &[tudo]);
        let d = q(&tela(Some([0, 0, 640, 360]), 40), &[tudo]);
        assert!(c.comparar(&d).mudou(), "a sobreposição em tela cheia não pode esconder a mudança");
    }

    #[test]
    fn tamanho_diferente_e_sempre_mudanca() {
        let a = q(&tela(None, 40), &[]);
        let b = Assinatura::de_bgra(&tela(None, 40), 640, 360, [100, 50, 800, 360], &[]).unwrap();
        assert!(a.comparar(&b).mudou());
        assert!(Assinatura::de_bgra(&[0; 8], 640, 360, [0, 0, 640, 360], &[]).is_none());
    }

    #[test]
    fn ritmo_por_atividade() {
        assert_eq!(ritmo(true, None), Duration::from_millis(300));
        assert_eq!(ritmo(false, Some(Duration::from_secs(1))), Duration::from_secs(1));
        assert_eq!(ritmo(false, Some(Duration::from_secs(30))), Duration::from_secs(3));
        assert_eq!(ritmo(false, None), Duration::from_secs(3));
    }

    #[test]
    fn assenta_depois_de_mudar_e_ficar_igual_duas_vezes() {
        let antes = q(&tela(None, 40), &[]);
        let mut a = Assentar::novo(Some(antes.clone()));
        assert!(!a.amostra(antes.clone()), "nada mudou ainda");
        let meio = q(&tela(Some([0, 0, 320, 180]), 40), &[]);
        assert!(!a.amostra(meio.clone()), "mudou, mas ainda mexendo");
        let fim = q(&tela(Some([0, 0, 640, 180]), 40), &[]);
        assert!(!a.amostra(fim.clone()));
        assert!(a.amostra(fim), "duas amostras iguais depois da mudança: assentou");
        // sem quadro de antes, estabilidade sozinha não assenta
        let mut b = Assentar::novo(None);
        assert!(!b.amostra(antes.clone()) && !b.amostra(antes.clone()) && !b.mudou());
    }

    #[test]
    fn cache_so_vale_com_a_mesma_janela_e_a_tela_igual() {
        let c = CacheLeitura::default();
        let t = Instant::now();
        let a = q(&tela(None, 40), &[]);
        c.guardar(7, a.clone(), &serde_json::json!({"janela": "x"}), t);
        assert!(c.pegar(7, &a, t + Duration::from_secs(1)).is_some());
        assert!(c.pegar(8, &a, t).is_none(), "outra janela");
        assert!(c.pegar(7, &a, t + VALIDADE_CACHE).is_none(), "venceu");
        let b = q(&tela(Some([0, 0, 100, 100]), 40), &[]);
        assert!(c.pegar(7, &b, t).is_none(), "a tela mudou");
        c.invalidar();
        assert!(c.pegar(7, &a, t).is_none());
        // acima do teto não guarda
        let grande = serde_json::json!({"texto": "x".repeat(TETO_CACHE_BYTES + 1)});
        c.guardar(7, a.clone(), &grande, t);
        assert!(!c.tem(7, &a, t));
    }

    /// Microbenchmark da parte pura: `cargo test -p orion-core quadro -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn medir_assinatura_e_comparacao() {
        let (w, h) = (1920usize, 1080usize);
        let px: Vec<u8> = (0..w * h * 4).map(|i| (i * 31 % 251) as u8).collect();
        let mut tempos = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            let _ = Assinatura::de_bgra(&px, w, h, [0, 0, w as i32, h as i32], &[[900, 0, 64, 56]]).unwrap();
            tempos.push(t.elapsed());
        }
        tempos.sort();
        println!("de_bgra 1920x1080: p50 {:?} p95 {:?}", tempos[15], tempos[28]);
        let mini: Vec<u8> = (0..LARGURA * ALTURA * 4).map(|i| (i % 200) as u8).collect();
        let mut tempos = vec![];
        for _ in 0..200 {
            let t = Instant::now();
            let a = Assinatura::de_bgra(&mini, LARGURA, ALTURA, [0, 0, 1920, 1080], &[[900, 0, 64, 56]]).unwrap();
            let _ = a.comparar(&a);
            tempos.push(t.elapsed());
        }
        tempos.sort();
        println!("miniatura 64x36 + comparar: p50 {:?} p95 {:?}", tempos[100], tempos[190]);
    }
}
