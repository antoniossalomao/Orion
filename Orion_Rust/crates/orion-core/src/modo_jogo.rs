//! Modo jogo (F25.05): enquanto você joga, o Orion sai do caminho.
//!
//! A cada 5 s o Orion olha só o executável da janela em primeiro plano e se ela cobre o monitor
//! inteiro; nada é gravado e nada sai do computador. Parece jogo quando o executável está numa
//! pasta de biblioteca de jogos (Steam, Epic, Xbox, Riot, GOG, EA, Ubisoft, Battle.net), está na
//! sua lista (`ORION_GAME_PROCESSES`) ou ocupa a tela cheia sem ser navegador, player de vídeo ou
//! programa de trabalho. Duas leituras seguidas confirmam, para um vídeo em tela cheia de passagem
//! não ligar nada.
//!
//! Ligado, o modo jogo: segura avisos, rotinas automáticas, palavra de ativação e palmas (vale como
//! não perturbe); faz as tarefas em segundo plano e a pesquisa noturna cederem como cedem à
//! conversa (F13.04); interrompe e não deixa começar a automelhoria (F26.03); adia os jobs
//! opcionais e pesados (consolidação, sono, embeddings, índice do vault, backup, memória da tela);
//! e devolve ao sistema a memória RAM que os processos do próprio Orion não estão usando. Nunca
//! fecha, pausa nem mexe em programa seu. Desliga sozinho quando o processo do jogo termina.
//!
//! Você manda: a ferramenta `modo_jogo` liga à mão (até você desligar) e desliga (o jogo atual
//! deixa de contar até fechar). A detecção automática começa desligada; `ORION_GAME_MODE=true` liga.

use crate::modos::Modos;
use crate::preempcao::Preempcao;
use crate::tools::registry::{obj, Tool};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
#[path = "modo_jogo_win.rs"]
mod win;

/// Intervalo entre as olhadas na janela em foco.
pub const INTERVALO: Duration = Duration::from_secs(5);
/// Leituras seguidas que confirmam um jogo.
pub const CONFIRMAR: u8 = 2;

/// Pastas onde os lançadores instalam jogos (comparadas em minúsculas, com `/`).
const PASTAS_DE_JOGOS: [&str; 12] = [
    "/steamapps/common/",
    "/epic games/",
    "/xboxgames/",
    "/windowsapps/microsoft.minecraft",
    "/riot games/",
    "/gog galaxy/games/",
    "/gog games/",
    "/ea games/",
    "/origin games/",
    "/ubisoft game launcher/games/",
    "/battle.net/",
    "/heroic/",
];

/// Programas que não são jogo mesmo em tela cheia ou numa pasta de jogos: navegadores, players, reunião,
/// escritório, os lançadores (moram na pasta dos jogos e ficam na bandeja) e o Orion.
const NAO_SAO_JOGOS: [&str; 42] = [
    "orion.exe",
    "orion",
    "explorer.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "vlc.exe",
    "mpv.exe",
    "mpc-hc64.exe",
    "mpc-be64.exe",
    "potplayermini64.exe",
    "wmplayer.exe",
    "video.ui.exe",
    "microsoft.media.player.exe",
    "spotify.exe",
    "discord.exe",
    "obs64.exe",
    "zoom.exe",
    "ms-teams.exe",
    "teams.exe",
    "powerpnt.exe",
    "winword.exe",
    "excel.exe",
    "acrord32.exe",
    "code.exe",
    "windowsterminal.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "battle.net.exe",
    "battle.net launcher.exe",
    "riot client.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "riotclientuxrender.exe",
    "heroic.exe",
    "heroic",
    "applicationframehost.exe",
];

/// Janela em primeiro plano, como o sistema informa.
#[derive(Debug, Clone, PartialEq)]
pub struct Janela {
    pub pid: u32,
    /// Caminho completo do executável.
    pub exe: String,
    pub tela_cheia: bool,
}

fn nome_do_exe(exe: &str) -> String {
    exe.rsplit(['\\', '/']).next().unwrap_or(exe).trim().to_lowercase()
}

/// Por que a janela parece jogo; `None` se não parece.
pub fn parece_jogo(j: &Janela, lista: &[String]) -> Option<&'static str> {
    let nome = nome_do_exe(&j.exe);
    if nome.is_empty() {
        return None;
    }
    if lista.iter().any(|l| nome_do_exe(l) == nome) {
        return Some("está na sua lista de jogos");
    }
    if NAO_SAO_JOGOS.contains(&nome.as_str()) {
        return None;
    }
    let caminho = j.exe.replace('\\', "/").to_lowercase();
    if PASTAS_DE_JOGOS.iter().any(|p| caminho.contains(p)) {
        return Some("está numa pasta de jogos");
    }
    j.tela_cheia.then_some("está em tela cheia")
}

/// O que mudou depois de uma olhada.
#[derive(Debug, Clone, PartialEq)]
pub enum Mudanca {
    Ligou { exe: String, motivo: String },
    Desligou { motivo: String },
}

#[derive(Debug, Clone)]
struct Ativo {
    pid: Option<u32>,
    exe: String,
    motivo: String,
    desde: f64,
    manual: bool,
}

#[derive(Debug, Default)]
struct Interno {
    ativo: Option<Ativo>,
    candidato: Option<(u32, u8)>,
    /// Jogo que você desligou à mão: não conta de novo até o processo terminar.
    dispensado: Option<u32>,
    memoria_liberada: Option<u64>,
}

/// Efeito de ligar e desligar: o estado compartilhado com o resto do Orion.
pub type Efeito = Arc<dyn Fn(bool) + Send + Sync>;

pub struct ModoJogo {
    automatico: bool,
    lista: Vec<String>,
    interno: Mutex<Interno>,
    ligado: AtomicBool,
    efeito: Efeito,
}

impl ModoJogo {
    pub fn new(automatico: bool, lista: Vec<String>, efeito: Efeito) -> Self {
        ModoJogo { automatico, lista, interno: Mutex::new(Interno::default()), ligado: AtomicBool::new(false), efeito }
    }

    pub fn ligado(&self) -> bool {
        self.ligado.load(Ordering::SeqCst)
    }

    fn aplicar(&self, on: bool) {
        if self.ligado.swap(on, Ordering::SeqCst) != on {
            (self.efeito)(on);
            tracing::info!(target: "orion.audit", "modo_jogo {}", if on { "ligado" } else { "desligado" });
        }
    }

    /// Uma olhada: `foco` é a janela em primeiro plano; `vivo` diz se um processo ainda roda.
    pub fn observar(&self, foco: Option<Janela>, vivo: &dyn Fn(u32) -> bool, agora: f64) -> Option<Mudanca> {
        let mut s = self.interno.lock();
        if s.dispensado.is_some_and(|p| !vivo(p)) {
            s.dispensado = None;
        }
        if let Some(a) = s.ativo.clone() {
            if a.manual {
                return None;
            }
            if a.pid.is_some_and(|p| !vivo(p)) {
                s.ativo = None;
                s.candidato = None;
                drop(s);
                self.aplicar(false);
                return Some(Mudanca::Desligou { motivo: "o jogo fechou".into() });
            }
            return None;
        }
        if !self.automatico {
            return None;
        }
        let Some(j) = foco else {
            s.candidato = None;
            return None;
        };
        let motivo = match parece_jogo(&j, &self.lista) {
            Some(m) if s.dispensado != Some(j.pid) => m,
            _ => {
                s.candidato = None;
                return None;
            }
        };
        let vezes = match s.candidato {
            Some((pid, n)) if pid == j.pid => n.saturating_add(1),
            _ => 1,
        };
        if vezes < CONFIRMAR {
            s.candidato = Some((j.pid, vezes));
            return None;
        }
        s.candidato = None;
        let exe = nome_do_exe(&j.exe);
        s.ativo = Some(Ativo { pid: Some(j.pid), exe: exe.clone(), motivo: motivo.into(), desde: agora, manual: false });
        drop(s);
        self.aplicar(true);
        Some(Mudanca::Ligou { exe, motivo: motivo.into() })
    }

    /// Liga à mão: fica até você desligar.
    pub fn ligar(&self, agora: f64) {
        let mut s = self.interno.lock();
        s.ativo = Some(Ativo { pid: None, exe: String::new(), motivo: "ligado por você".into(), desde: agora, manual: true });
        s.candidato = None;
        drop(s);
        self.aplicar(true);
    }

    /// Desliga; se foi a detecção que ligou, aquele jogo não conta de novo até fechar.
    pub fn desligar(&self) -> bool {
        let mut s = self.interno.lock();
        let estava = s.ativo.take();
        if let Some(pid) = estava.as_ref().and_then(|a| a.pid) {
            s.dispensado = Some(pid);
        }
        s.candidato = None;
        drop(s);
        self.aplicar(false);
        estava.is_some()
    }

    pub fn anotar_memoria(&self, bytes: u64) {
        self.interno.lock().memoria_liberada = Some(bytes);
    }

    pub fn estado(&self) -> Value {
        let s = self.interno.lock();
        let mut v = json!({"ligado": self.ligado(), "deteccao_automatica": self.automatico});
        if let Some(a) = &s.ativo {
            v["desde"] = json!(a.desde);
            v["motivo"] = json!(a.motivo);
            v["manual"] = json!(a.manual);
            if !a.exe.is_empty() {
                v["jogo"] = json!(a.exe);
            }
        }
        if let Some(b) = s.memoria_liberada {
            v["memoria_liberada_mb"] = json!(b / (1024 * 1024));
        }
        v
    }
}

/// Efeito padrão: o modo jogo vale como não perturbe e faz o trabalho de fundo ceder.
pub fn efeito(modos: Arc<Modos>, conversa: Arc<Preempcao>) -> Efeito {
    Arc::new(move |on| {
        modos.set_jogando(on);
        conversa.set_jogando(on);
    })
}

// ---------- sistema ----------

/// Janela em primeiro plano agora (`None` se o sistema não informa).
pub fn janela_em_foco() -> Option<Janela> {
    #[cfg(windows)]
    {
        win::janela_em_foco().map(|(pid, exe, tela_cheia)| Janela { pid, exe, tela_cheia })
    }
    #[cfg(not(windows))]
    {
        janela_x11()
    }
}

/// Linux com X11: `xdotool` dá o pid da janela ativa e `xprop` diz se ela está em tela cheia.
#[cfg(not(windows))]
fn janela_x11() -> Option<Janela> {
    use crate::util::{env_limpo, rodar, which};
    let t = Duration::from_secs(3);
    let xdotool = which("xdotool")?;
    let id = rodar(&[xdotool.to_string_lossy().into_owned(), "getactivewindow".into()], None, t, Some(env_limpo())).ok()?;
    let id = String::from_utf8_lossy(&id.stdout).trim().to_string();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let pid = rodar(&[xdotool.to_string_lossy().into_owned(), "getwindowpid".into(), id.clone()], None, t, Some(env_limpo())).ok()?;
    let pid: u32 = String::from_utf8_lossy(&pid.stdout).trim().parse().ok()?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?.to_string_lossy().into_owned();
    let tela_cheia = which("xprop")
        .and_then(|x| rodar(&[x.to_string_lossy().into_owned(), "-id".into(), id, "_NET_WM_STATE".into()], None, t, Some(env_limpo())).ok())
        .is_some_and(|r| String::from_utf8_lossy(&r.stdout).contains("_NET_WM_STATE_FULLSCREEN"));
    Some(Janela { pid, exe, tela_cheia })
}

/// O processo ainda roda.
pub fn processo_vivo(pid: u32) -> bool {
    #[cfg(windows)]
    {
        win::vivo(pid)
    }
    #[cfg(not(windows))]
    {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
}

/// Processos do próprio Orion: o atual e os que rodam executáveis da mesma pasta (worker do modelo
/// local, ilha, ponte). Programa seu nunca entra.
pub fn processos_do_orion(sys: &sysinfo::System) -> Vec<u32> {
    let eu = std::process::id();
    let pasta = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let mut pids = vec![eu];
    if let Some(pasta) = pasta {
        for (pid, p) in sys.processes() {
            if p.exe().and_then(|e| e.parent()).is_some_and(|d| d == pasta) && pid.as_u32() != eu {
                pids.push(pid.as_u32());
            }
        }
    }
    pids
}

/// Devolve ao sistema a memória que os processos do Orion não estão usando. Devolve os bytes que
/// saíram da memória física deles (0 onde o sistema não permite).
pub fn liberar_memoria() -> u64 {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new().with_memory().with_exe(UpdateKind::OnlyIfNotSet));
    let pids = processos_do_orion(&sys);
    let soma = |s: &System| pids.iter().filter_map(|p| s.process(sysinfo::Pid::from_u32(*p))).map(|p| p.memory()).sum::<u64>();
    let antes = soma(&sys);
    #[cfg(windows)]
    {
        win::aparar(&pids);
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim só devolve ao sistema páginas livres do heap deste processo.
    unsafe {
        libc::malloc_trim(0);
    }
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new().with_memory());
    antes.saturating_sub(soma(&sys))
}

/// Laço da detecção automática; para quando a tarefa é abortada.
pub fn spawn_loop(modo: Arc<ModoJogo>, relogio: Arc<dyn Fn() -> f64 + Send + Sync>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(INTERVALO).await;
            let m = modo.clone();
            let agora = relogio();
            let mudou = tokio::task::spawn_blocking(move || {
                let r = m.observar(janela_em_foco(), &processo_vivo, agora);
                if matches!(r, Some(Mudanca::Ligou { .. })) {
                    m.anotar_memoria(liberar_memoria());
                }
                r
            })
            .await
            .ok()
            .flatten();
            if let Some(m) = mudou {
                tracing::info!("modo jogo: {m:?}");
            }
        }
    })
}

/// Ferramenta `modo_jogo`: ver, ligar à mão ou desligar. Só mexe no próprio Orion.
pub fn ferramenta(modo: Arc<ModoJogo>, relogio: Arc<dyn Fn() -> f64 + Send + Sync>) -> Tool {
    Tool::sync(
        "modo_jogo",
        "Modo jogo do Orion: enquanto ligado, segura avisos e rotinas automáticas, pausa a automelhoria e as tarefas em segundo plano e libera a memória RAM que o Orion não está usando. Liga sozinho quando um jogo abre e desliga quando ele fecha. 'estado' mostra; 'ligar' liga à mão até desligar; 'desligar' desliga (o jogo atual deixa de contar até fechar). Nunca mexe em outro programa.",
        obj(json!({"acao": {"type": "string", "enum": ["estado", "ligar", "desligar"]}}), &["acao"]),
        move |a| {
            Ok(match a.s("acao")?.as_str() {
                "estado" => modo.estado(),
                "ligar" => {
                    modo.ligar(relogio());
                    modo.anotar_memoria(liberar_memoria());
                    json!({"ok": true, "estado": modo.estado()})
                }
                "desligar" => json!({"ok": true, "estava_ligado": modo.desligar(), "estado": modo.estado()}),
                outra => json!({"ok": false, "erro": format!("ação desconhecida: {outra}")}),
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn janela(pid: u32, exe: &str, cheia: bool) -> Janela {
        Janela { pid, exe: exe.into(), tela_cheia: cheia }
    }

    fn modo(auto: bool) -> (ModoJogo, Arc<AtomicUsize>) {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        (ModoJogo::new(auto, vec!["Factorio.exe".into()], Arc::new(move |_| { c.fetch_add(1, Ordering::SeqCst); })), n)
    }

    #[test]
    fn o_que_parece_jogo() {
        let l = vec!["factorio.exe".to_string()];
        assert_eq!(parece_jogo(&janela(1, r"C:\Program Files (x86)\Steam\steamapps\common\Hades\Hades.exe", false), &l), Some("está numa pasta de jogos"));
        assert_eq!(parece_jogo(&janela(1, r"D:\Jogos\Factorio\bin\x64\factorio.exe", false), &l), Some("está na sua lista de jogos"));
        assert_eq!(parece_jogo(&janela(1, r"C:\Games\Algo\algo.exe", true), &l), Some("está em tela cheia"));
        assert_eq!(parece_jogo(&janela(1, "/home/a/.local/share/Steam/steamapps/common/Celeste/Celeste", false), &l), Some("está numa pasta de jogos"));
        // vídeo em tela cheia e programas de trabalho não contam
        assert_eq!(parece_jogo(&janela(1, r"C:\Program Files\Google\Chrome\Application\chrome.exe", true), &l), None);
        assert_eq!(parece_jogo(&janela(1, r"C:\Program Files\VideoLAN\VLC\vlc.exe", true), &l), None);
        assert_eq!(parece_jogo(&janela(1, r"C:\Program Files (x86)\Steam\steam.exe", true), &l), None);
        // o lançador aberto não é o jogo: o da Riot fica na bandeja e o modo jogo nunca desligaria
        for lancador in [r"C:\Program Files (x86)\Battle.net\Battle.net.exe", r"C:\Riot Games\Riot Client\RiotClientServices.exe", r"C:\Riot Games\Riot Client\UX\RiotClientUx.exe", r"C:\Users\a\AppData\Local\Programs\heroic\Heroic.exe"] {
            assert_eq!(parece_jogo(&janela(1, lancador, false), &l), None, "{lancador}");
        }
        assert_eq!(parece_jogo(&janela(1, r"C:\Riot Games\VALORANT\live\VALORANT.exe", false), &l), Some("está numa pasta de jogos"));
        assert_eq!(parece_jogo(&janela(1, r"C:\Windows\notepad.exe", false), &l), None);
        assert_eq!(parece_jogo(&janela(1, "", true), &l), None);
    }

    #[test]
    fn duas_leituras_ligam_e_o_jogo_fechar_desliga() {
        let (m, efeitos) = modo(true);
        let jogo = || Some(janela(42, r"C:\XboxGames\Forza\Content\forza.exe", true));
        let vivo_sim = |_| true;
        assert_eq!(m.observar(jogo(), &vivo_sim, 10.0), None);
        assert!(!m.ligado());
        assert!(matches!(m.observar(jogo(), &vivo_sim, 15.0), Some(Mudanca::Ligou { .. })));
        assert!(m.ligado());
        // trocar de janela (Discord por cima) não desliga enquanto o jogo vive
        assert_eq!(m.observar(Some(janela(7, r"C:\Discord\discord.exe", false)), &vivo_sim, 20.0), None);
        assert!(m.ligado());
        let vivo_nao = |_| false;
        assert_eq!(m.observar(None, &vivo_nao, 25.0), Some(Mudanca::Desligou { motivo: "o jogo fechou".into() }));
        assert!(!m.ligado());
        assert_eq!(efeitos.load(Ordering::SeqCst), 2);
        assert_eq!(m.estado()["deteccao_automatica"], json!(true));
    }

    #[test]
    fn video_de_passagem_nao_liga() {
        let (m, _) = modo(true);
        let vivo = |_| true;
        assert_eq!(m.observar(Some(janela(1, r"C:\Jogos\x.exe", true)), &vivo, 1.0), None);
        assert_eq!(m.observar(Some(janela(2, r"C:\Jogos\y.exe", true)), &vivo, 2.0), None);
        assert_eq!(m.observar(None, &vivo, 3.0), None);
        assert_eq!(m.observar(Some(janela(2, r"C:\Jogos\y.exe", true)), &vivo, 4.0), None);
        assert!(!m.ligado());
    }

    #[test]
    fn desligar_a_mao_dispensa_o_jogo_ate_fechar() {
        let (m, _) = modo(true);
        let jogo = || Some(janela(9, r"C:\Riot Games\VALORANT\live\VALORANT.exe", false));
        let vivo = |_| true;
        m.observar(jogo(), &vivo, 1.0);
        m.observar(jogo(), &vivo, 2.0);
        assert!(m.ligado());
        assert!(m.desligar());
        assert!(!m.ligado());
        for t in 3..6 {
            assert_eq!(m.observar(jogo(), &vivo, t as f64), None);
        }
        // o jogo fechou e abriu de novo (pid novo): volta a contar
        let morto = |p| p != 9;
        m.observar(None, &morto, 7.0);
        let novo = || Some(janela(10, r"C:\Riot Games\VALORANT\live\VALORANT.exe", false));
        m.observar(novo(), &vivo, 8.0);
        assert!(matches!(m.observar(novo(), &vivo, 9.0), Some(Mudanca::Ligou { .. })));
    }

    #[test]
    fn ligado_a_mao_fica_ate_desligar_e_sem_deteccao_nada_liga() {
        let (m, _) = modo(false);
        let jogo = || Some(janela(9, r"C:\Program Files\Epic Games\Fortnite\FortniteClient.exe", true));
        let vivo = |_| false;
        for t in 0..4 {
            assert_eq!(m.observar(jogo(), &vivo, t as f64), None);
        }
        assert!(!m.ligado());
        m.ligar(5.0);
        assert!(m.ligado() && m.estado()["manual"] == json!(true));
        assert_eq!(m.observar(None, &vivo, 6.0), None);
        assert!(m.ligado());
        assert!(m.desligar());
        assert!(!m.ligado() && m.estado().get("motivo").is_none());
    }

    #[test]
    fn automelhoria_e_fundo_cedem_ao_jogo() {
        use crate::automelhoria_pr::Interrupcao;
        let p = Preempcao::default();
        assert!(p.motivo().is_none() && !p.deve_ceder());
        p.set_jogando(true);
        assert_eq!(p.motivo().as_deref(), Some("você está jogando"));
        assert!(p.deve_ceder() && !p.conversando());
    }

    #[test]
    fn processos_do_orion_comecam_pelo_proprio() {
        let sys = sysinfo::System::new();
        assert_eq!(processos_do_orion(&sys).first(), Some(&std::process::id()));
    }
}
