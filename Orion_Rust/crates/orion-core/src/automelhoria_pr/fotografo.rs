//! Prints de front end (F26.02, ADR 0011): abre cada tela do Orion em modo de prévia, com dados de exemplo,
//! e fotografa só a janela que ele mesmo abriu, nunca a tela (REGRAS.md: captura contínua exige aprovação).
//!
//! As janelas do Orion têm uma prévia (`--preview --screen=…`) que não fala com o núcleo nem lê os seus
//! dados. O ambiente é o dos testes: sem `ORION_*`, sem segredos, com `HOME` e pasta temporária de mentira.
//! No Windows a foto sai por `PrintWindow`; no Linux, de um monitor virtual (Xvfb). Em outro sistema não há
//! fotógrafo e o item de front end é descartado antes de gastar a CLI.
//!
//! Cada tela é fotografada três vezes: antes, depois e antes de novo. O que muda entre as duas fotos de antes
//! (relógio, animação) não conta como mudança; só vai para o PR a tela em que a mudança aparece.

use super::processo::{self, Pedido};
use super::Interrupcao;
use image::RgbImage;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

/// Uma tela que se abre sozinha: o pacote (e binário) e os argumentos da prévia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cena {
    pub pacote: String,
    pub args: Vec<String>,
    /// Nome para o PR, como "orion-main chat".
    pub nome: String,
}

/// Tira a foto de uma tela.
pub trait Fotografo: Send + Sync {
    /// Telas que mostram o que os `crates` tocados desenham.
    fn cenas(&self, crates: &BTreeSet<String>) -> Vec<Cena> {
        cenas_dos_crates(crates)
    }
    /// Abre `exe` na cena, com exatamente o ambiente `env`, e devolve a janela já parada.
    fn fotografar(&self, exe: &Path, cena: &Cena, env: &HashMap<String, String>, parar: &dyn Interrupcao) -> Result<RgbImage, String>;
}

const TELAS_MAIN: &[&str] = &[
    "login", "home", "chat", "memoria", "configuracoes", "aprovacoes", "projetos", "rotinas", "nuvem", "estudo", "conhecimento", "arquivadas", "maestro", "automelhoria", "vida", "web", "paleta", "captura", "mini", "ctx", "ctx-arquivos",
    "ctx-diff", "ctx-terminal", "ctx-artefatos", "ctx-github", "menu-modelo", "menu-conversa", "menu-conta", "editor", "conflito", "face-reading", "face-error", "voz", "camera",
];
const PAGINAS_SETTINGS: &[&str] = &["geral", "conta", "privacidade", "modelos", "uso", "memoria", "conectores", "voz", "casa", "sistema"];
const PASSOS_ONBOARDING: &[&str] = &["0", "1", "2", "3", "4", "5", "6"];
const TELAS_ILHA: &[&str] = &["desktop", "compact", "expanded", "resposta", "luz", "face-reading", "face-success", "face-error", "hud-lendo", "hud-falha", "camera", "voz"];
const TELAS_INICIO: &[&str] = &["inicio", "memoria"];

/// O catálogo de telas por crate. O que é compartilhado (`orion-ui`, `orion-sky`, `orion-client`) aparece nas
/// janelas que o usam. `orion-setup` fica de fora de propósito: abri-lo pede elevação e é um instalador.
pub fn cenas_dos_crates(crates: &BTreeSet<String>) -> Vec<Cena> {
    let tem = |c: &str| crates.contains(c);
    let comum = tem("orion-ui") || tem("orion-sky") || tem("orion-client");
    let mut v = vec![];
    let mut por = |sim: bool, pacote: &str, opcao: &str, telas: &[&str]| {
        if sim {
            v.extend(telas.iter().map(|t| Cena { pacote: pacote.into(), args: vec!["--preview".into(), format!("--{opcao}={t}")], nome: format!("{pacote} {t}") }));
        }
    };
    por(tem("orion-main") || comum, "orion-main", "screen", TELAS_MAIN);
    por(tem("orion-settings") || comum, "orion-settings", "page", PAGINAS_SETTINGS);
    por(tem("orion-onboarding") || comum, "orion-onboarding", "step", PASSOS_ONBOARDING);
    por(tem("orion-island"), "orion-island", "screen", TELAS_ILHA);
    por(tem("orion-inicio"), "orion-inicio", "tela", TELAS_INICIO);
    v
}

/// Diferença de canal (0 a 255) que o olho nota e a suavização do texto não alcança sozinha.
const TOLERANCIA: u8 = 12;
/// Menos pixels que isto é ruído de desenho, não mudança.
pub const MIN_PIXELS: usize = 24;

fn difere(a: &image::Rgb<u8>, b: &image::Rgb<u8>) -> bool {
    a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > TOLERANCIA)
}

/// Lado do quadro da máscara de animação: o que se mexe sozinho anda pela vizinhança, então o quadro inteiro
/// e os oito em volta deixam de provar qualquer coisa.
const QUADRO: u32 = 32;

/// Quantos pixels a mudança alterou, fora das partes da tela que se mexem sozinhas (diferentes entre as duas
/// fotos de antes). Animação espalhada, como o céu do onboarding, também escapa da máscara: a mudança só vale
/// se passar do dobro do que se mexeu sozinho. Janela que mudou de tamanho conta inteira; se já variava antes, não prova nada.
pub fn pixels_mudados(antes: &RgbImage, depois: &RgbImage, antes_de_novo: &RgbImage) -> usize {
    if antes.dimensions() != antes_de_novo.dimensions() {
        return 0;
    }
    if antes.dimensions() != depois.dimensions() {
        return (depois.width() * depois.height()) as usize;
    }
    let mut mexe = std::collections::HashSet::new();
    let mut sozinhos = 0;
    for ((x, y, a), b) in antes.enumerate_pixels().zip(antes_de_novo.pixels()) {
        if difere(a, b) {
            sozinhos += 1;
            mexe.insert((x / QUADRO, y / QUADRO));
        }
    }
    let parado = |x: u32, y: u32| {
        let (qx, qy) = (x / QUADRO, y / QUADRO);
        mexe.is_empty() || !(qx.saturating_sub(1)..=qx + 1).any(|i| (qy.saturating_sub(1)..=qy + 1).any(|j| mexe.contains(&(i, j))))
    };
    let n =     antes.enumerate_pixels().zip(depois.pixels()).filter(|((x, y, a), d)| difere(a, d) && parado(*x, *y)).count();
    if n > 2 * sozinhos {
        n
    } else {
        0
    }
}

/// Uma cor só (janela ainda não desenhada, sessão bloqueada).
fn vazia(i: &RgbImage) -> bool {
    let Some(p) = i.pixels().next().copied() else { return true };
    i.pixels().filter(|q| difere(&p, q)).count() < MIN_PIXELS
}

/// Quanto esperar a janela desenhar e quanto esperar no máximo por uma foto parada.
const ASSENTAR: Duration = Duration::from_millis(2500);
const PRAZO: Duration = Duration::from_secs(45);
const INTERVALO: Duration = Duration::from_millis(500);
/// Tela que nunca para (animação) vale depois disto.
const DESISTE_DE_PARAR: Duration = Duration::from_secs(10);

/// Espera a janela aparecer e parar, com `capturar` devolvendo o quadro atual.
fn esperar_quadro(filho: &mut processo::Aberto, parar: &dyn Interrupcao, mut capturar: impl FnMut() -> Option<RgbImage>) -> Result<RgbImage, String> {
    let inicio = Instant::now();
    let mut desenhou: Option<Instant> = None;
    let mut anterior: Option<RgbImage> = None;
    loop {
        if let Some(m) = parar.motivo() {
            return Err(m);
        }
        if filho.terminou() {
            return Err("a janela fechou sozinha".into());
        }
        if inicio.elapsed() > PRAZO {
            return Err("a janela não apareceu a tempo".into());
        }
        std::thread::sleep(INTERVALO);
        let Some(q) = capturar().filter(|q| !vazia(q)) else {
            anterior = None;
            continue;
        };
        let visivel_ha = desenhou.get_or_insert_with(Instant::now).elapsed();
        let parada = anterior.as_ref().is_some_and(|a| a.dimensions() == q.dimensions() && a.pixels().zip(q.pixels()).filter(|(x, y)| difere(x, y)).count() < MIN_PIXELS);
        if visivel_ha >= DESISTE_DE_PARAR || (parada && visivel_ha >= ASSENTAR) {
            return Ok(q);
        }
        anterior = Some(q);
    }
}

/// O fotógrafo deste computador.
pub struct FotografoLocal {
    #[cfg(not(windows))]
    xvfb: std::path::PathBuf,
}

impl FotografoLocal {
    /// `None` quando este sistema não tem como fotografar uma janela sem olhar a tela.
    pub fn achar() -> Option<Self> {
        #[cfg(windows)]
        {
            Some(FotografoLocal {})
        }
        #[cfg(not(windows))]
        {
            cfg!(target_os = "linux").then(|| crate::util::which("Xvfb")).flatten().map(|xvfb| FotografoLocal { xvfb })
        }
    }
}

fn pedido<'a>(exe: &'a Path, args: Vec<String>, cwd: &'a Path, env: HashMap<String, String>) -> Pedido<'a> {
    Pedido { exe, args, cwd, env, prazo: PRAZO, limite: 0, baixa_prioridade: false }
}

/// Pasta temporária só desta abertura: o perfil do WebView nasce vazio e some depois.
fn pasta_do_perfil(env: &HashMap<String, String>) -> Result<tempfile::TempDir, String> {
    let base = env.get("HOME").map(std::path::PathBuf::from).filter(|p| p.is_dir()).ok_or("sem pasta isolada para a janela")?;
    tempfile::Builder::new().prefix("janela-").tempdir_in(base).map_err(|e| format!("pasta da janela: {}", e.kind()))
}

fn com_perfil(env: &HashMap<String, String>, perfil: &Path) -> HashMap<String, String> {
    let mut e = env.clone();
    for k in ["TMP", "TEMP", "TMPDIR"] {
        e.insert(k.into(), perfil.to_string_lossy().into_owned());
    }
    e
}

#[cfg(windows)]
impl Fotografo for FotografoLocal {
    fn fotografar(&self, exe: &Path, cena: &Cena, env: &HashMap<String, String>, parar: &dyn Interrupcao) -> Result<RgbImage, String> {
        let perfil = pasta_do_perfil(env)?;
        let mut e = com_perfil(env, perfil.path());
        // sem animação: o CSS e os canvas do Orion respeitam a preferência
        e.insert("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS".into(), "--force-prefers-reduced-motion".into());
        let mut filho = processo::abrir(&pedido(exe, cena.args.clone(), perfil.path(), e)).map_err(|f| f.texto("a janela"))?;
        let pid = filho.pid();
        esperar_quadro(&mut filho, parar, || {
            let p = crate::tela_windows::capturar_janela_do_processo(pid)?;
            let rgb: Vec<u8> = p.bgra.chunks_exact(4).flat_map(|c| [c[2], c[1], c[0]]).collect();
            RgbImage::from_raw(p.largura, p.altura, rgb)
        })
    }
}

#[cfg(not(windows))]
impl Fotografo for FotografoLocal {
    fn fotografar(&self, exe: &Path, cena: &Cena, env: &HashMap<String, String>, parar: &dyn Interrupcao) -> Result<RgbImage, String> {
        let perfil = pasta_do_perfil(env)?;
        let mut e = com_perfil(env, perfil.path());
        // o WebKitGTK tira a preferência de movimento da configuração do GTK
        let gtk = perfil.path().join("config").join("gtk-3.0");
        std::fs::create_dir_all(&gtk).and_then(|_| std::fs::write(gtk.join("settings.ini"), "[Settings]\ngtk-enable-animations=false\n")).map_err(|x| format!("pasta da janela: {}", x.kind()))?;
        e.insert("XDG_CONFIG_HOME".into(), perfil.path().join("config").to_string_lossy().into_owned());

        // o Xvfb escolhe o número do monitor e o escreve na saída; a imagem fica num arquivo XWD
        let numero = perfil.path().join("monitor");
        let args = ["-displayfd", "1", "-screen", "0", "1600x1000x24", "-nolisten", "tcp", "-fbdir"].map(String::from).into_iter().chain([perfil.path().to_string_lossy().into_owned()]).collect();
        let mut monitor = processo::abrir_com_saida(&pedido(&self.xvfb, args, perfil.path(), e.clone()), &numero).map_err(|f| f.texto("o Xvfb"))?;
        let inicio = Instant::now();
        let n = loop {
            // a linha só vale inteira (com a quebra no fim)
            if let Some(n) = std::fs::read_to_string(&numero).ok().filter(|t| t.ends_with('\n')).and_then(|t| t.trim().parse::<u32>().ok()) {
                break n;
            }
            if monitor.terminou() || inicio.elapsed() > Duration::from_secs(15) {
                return Err("o Xvfb não abriu".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        e.insert("DISPLAY".into(), format!(":{n}"));
        e.insert("GDK_BACKEND".into(), "x11".into());
        e.insert("NO_AT_BRIDGE".into(), "1".into());
        e.insert("LIBGL_ALWAYS_SOFTWARE".into(), "1".into());
        e.remove("WAYLAND_DISPLAY");
        e.remove("XAUTHORITY");
        let mut filho = processo::abrir(&pedido(exe, cena.args.clone(), perfil.path(), e)).map_err(|f| f.texto("a janela"))?;
        let quadro = perfil.path().join("Xvfb_screen0");
        esperar_quadro(&mut filho, parar, || std::fs::read(&quadro).ok().and_then(|b| ler_xwd(&b)).and_then(|i| recortar_fundo(&i)))
    }
}

/// Lê o XWD de 32 bits por pixel que o Xvfb mantém em `-fbdir`.
#[cfg(any(test, not(windows)))]
fn ler_xwd(b: &[u8]) -> Option<RgbImage> {
    let campo = |i: usize| b.get(i * 4..i * 4 + 4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]) as usize);
    let (cabecalho, largura, altura) = (campo(0)?, campo(4)?, campo(5)?);
    let (menor_primeiro, bits, passo, cores) = (campo(7)? == 0, campo(11)?, campo(12)?, campo(19)?);
    if bits != 32 || !(1..=8192).contains(&largura) || !(1..=8192).contains(&altura) || passo < largura * 4 {
        return None;
    }
    let dados = b.get(cabecalho.checked_add(cores.checked_mul(12)?)?..)?;
    let mut rgb = Vec::with_capacity(largura * altura * 3);
    for y in 0..altura {
        for c in dados.get(y * passo..y * passo + largura * 4)?.chunks_exact(4) {
            rgb.extend(if menor_primeiro { [c[2], c[1], c[0]] } else { [c[1], c[2], c[3]] });
        }
    }
    RgbImage::from_raw(largura as u32, altura as u32, rgb)
}

/// Só a janela: o fundo do monitor virtual é preto puro, e o do Orion não é.
#[cfg(any(test, not(windows)))]
fn recortar_fundo(i: &RgbImage) -> Option<RgbImage> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, _) in i.enumerate_pixels().filter(|(_, _, p)| p.0 != [0, 0, 0]) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    (x0 <= x1).then(|| image::imageops::crop_imm(i, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn lisa(cor: u8) -> RgbImage {
        RgbImage::from_pixel(40, 40, Rgb([cor; 3]))
    }

    fn quadrado(mut i: RgbImage, x0: u32, cor: u8) -> RgbImage {
        for y in 0..10 {
            for x in x0..x0 + 10 {
                i.put_pixel(x, y, Rgb([cor; 3]));
            }
        }
        i
    }

    #[test]
    fn so_conta_o_que_a_mudanca_alterou() {
        let a = lisa(10);
        assert_eq!(pixels_mudados(&a, &a, &a), 0);
        assert_eq!(pixels_mudados(&a, &quadrado(a.clone(), 20, 200), &a), 100);
        // o relógio andou entre as fotos de antes: aquele canto não prova nada
        let relogio = quadrado(a.clone(), 0, 90);
        assert_eq!(pixels_mudados(&a, &relogio, &quadrado(a.clone(), 0, 150)), 0);
        // a animação andou para o lado: a vizinhança também não prova, o resto da tela sim
        let tela = RgbImage::from_pixel(200, 200, Rgb([10; 3]));
        let (a1, a2) = (quadrado(tela.clone(), 0, 90), quadrado(tela.clone(), 12, 90));
        assert_eq!(pixels_mudados(&a1, &quadrado(tela.clone(), 40, 90), &a2), 0);
        assert_eq!(pixels_mudados(&a1, &RgbImage::from_fn(200, 200, |x, y| if x >= 100 { Rgb([90; 3]) } else { *a1.get_pixel(x, y) }), &a2), 20_000);
        assert_eq!(pixels_mudados(&a1, &quadrado(a1.clone(), 150, 90), &a2), 0);
        // suavização de texto fica dentro da tolerância
        assert_eq!(pixels_mudados(&a, &lisa(20), &a), 0);
        // a janela mudou de tamanho
        assert_eq!(pixels_mudados(&a, &RgbImage::new(10, 10), &a), 100);
        assert_eq!(pixels_mudados(&a, &a, &RgbImage::new(10, 10)), 0);
        assert!(vazia(&a) && !vazia(&quadrado(a, 0, 90)));
    }

    #[test]
    fn telas_seguem_o_crate_tocado_e_o_instalador_nunca_abre() {
        let de = |c: &[&str]| cenas_dos_crates(&c.iter().map(|s| s.to_string()).collect());
        let ilha = de(&["orion-island"]);
        assert!(!ilha.is_empty() && ilha.iter().all(|c| c.pacote == "orion-island" && c.args[0] == "--preview"));
        assert_eq!(de(&["orion-settings"]).len(), PAGINAS_SETTINGS.len());
        assert!(de(&["orion-ui"]).iter().any(|c| c.pacote == "orion-main") && de(&["orion-ui"]).iter().any(|c| c.pacote == "orion-settings"));
        assert!(de(&["orion-setup", "orion-core"]).is_empty());
    }

    #[test]
    fn xwd_do_xvfb_vira_imagem_recortada() {
        let (l, a) = (6usize, 4usize);
        let mut b = vec![];
        for i in 0..25u32 {
            let v = match i {
                0 => 100,
                4 => l as u32,
                5 => a as u32,
                11 => 32,
                12 => (l * 4) as u32,
                19 => 1,
                _ => 0,
            };
            b.extend(v.to_be_bytes());
        }
        b.extend([0u8; 12]); // uma cor no mapa
        for y in 0..a {
            for x in 0..l {
                let dentro = (2..5).contains(&x) && (1..3).contains(&y);
                b.extend(if dentro { [30, 20, 10, 0] } else { [0, 0, 0, 0] });
            }
        }
        let j = recortar_fundo(&ler_xwd(&b).unwrap()).unwrap();
        assert_eq!((j.dimensions(), j.get_pixel(0, 0).0), ((3, 2), [10, 20, 30]));
        assert!(ler_xwd(&b[..b.len() - 1]).is_none());
        assert!(recortar_fundo(&RgbImage::new(4, 4)).is_none());
    }

    /// Aceite no computador de verdade: fotografa as telas dos binários já compilados duas vezes, sem mudar
    /// nada, e confere que nenhuma "mudou". `ORION_PRINTS_BIN` é a pasta dos binários; `ORION_PRINTS_CRATES`
    /// (opcional) escolhe os crates e `ORION_PRINTS_TELAS`, as telas; com `ORION_PRINTS_SAIDA`, guarda os PNGs.
    /// `ORION_PRINTS_DEPOIS` aponta os binários com uma mudança visual: aí só mostra quanto cada tela mudou.
    #[test]
    #[ignore = "abre janelas de verdade; precisa dos binários em ORION_PRINTS_BIN"]
    fn telas_reais_paradas_nao_contam_como_mudanca() {
        let bin = std::path::PathBuf::from(std::env::var("ORION_PRINTS_BIN").expect("defina ORION_PRINTS_BIN"));
        let crates = std::env::var("ORION_PRINTS_CRATES").unwrap_or_else(|_| "orion-main".into());
        let saida = std::env::var("ORION_PRINTS_SAIDA").ok().map(std::path::PathBuf::from);
        let depois_em = std::env::var("ORION_PRINTS_DEPOIS").ok().map(std::path::PathBuf::from);
        let casa = tempfile::tempdir().unwrap();
        let mut env = crate::util::env_limpo();
        for k in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            env.insert(k.into(), casa.path().to_string_lossy().into_owned());
        }
        let f = FotografoLocal::achar().expect("sem fotógrafo neste sistema");
        let telas = std::env::var("ORION_PRINTS_TELAS").unwrap_or_default();
        let mut cenas = f.cenas(&crates.split(',').map(String::from).collect());
        cenas.retain(|c| telas.is_empty() || telas.split(',').any(|t| c.nome.ends_with(&format!(" {t}"))));
        let proxima = std::sync::atomic::AtomicUsize::new(0);
        let ruins = std::sync::Mutex::new(vec![]);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some(c) = cenas.get(proxima.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let nome = format!("{}{}", c.pacote, std::env::consts::EXE_SUFFIX);
                        let foto = |pasta: &Path| f.fotografar(&pasta.join(&nome), c, &env, &super::super::Nunca);
                        let r = foto(&bin).and_then(|a| Ok((foto(depois_em.as_ref().unwrap_or(&bin))?, foto(&bin)?, a)));
                        match r {
                            Ok((depois, de_novo, antes)) => {
                                let n = pixels_mudados(&antes, &depois, &de_novo);
                                println!("{}: {:?}, {n} pixels", c.nome, antes.dimensions());
                                if let Some(d) = &saida {
                                    antes.save(d.join(format!("{}.png", c.nome.replace(' ', "_")))).unwrap();
                                }
                                if n >= MIN_PIXELS && depois_em.is_none() {
                                    ruins.lock().unwrap().push(format!("{}: {n} pixels", c.nome));
                                }
                            }
                            Err(e) => ruins.lock().unwrap().push(format!("{}: {e}", c.nome)),
                        }
                    }
                });
            }
        });
        let ruins = ruins.into_inner().unwrap();
        assert!(ruins.is_empty(), "{}", ruins.join("\n"));
    }
}
