//! Ferramentas de sistema da F25: áudio, energia, processos, rede, timers e informações da máquina.
//!
//! Cada uma tem classe fixa na política (REGRAS.md: classe de risco fixa por ferramenta): ler
//! processos, rede e máquina é leitura; volume, brilho, plano de energia, bloquear a tela e timer
//! são escrita; desligar ou suspender o computador e encerrar um processo são destrutivos e pedem
//! confirmação. Nenhum texto do modelo entra numa linha de comando (REGRAS.md: o que o modelo
//! escreve nunca vira comando para o computador): só números conferidos e escolhas de listas
//! fechadas viram argumento, e os programas do sistema saem da pasta do sistema, nunca do `PATH`.

use super::registry::{obj, Tool};
use crate::util::{env_limpo, rodar, which, ErroProcesso, Saida};
use parking_lot::Mutex;
use regex::Regex;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

#[cfg(windows)]
#[path = "system_extra_win.rs"]
mod win;

const T: Duration = Duration::from_secs(15);

fn executar(argv: &[String]) -> Result<Saida, String> {
    rodar(argv, None, T, Some(env_limpo())).map_err(|e| match e {
        ErroProcesso::Tempo => "o sistema não respondeu a tempo".to_string(),
        ErroProcesso::Io(e) => format!("falhou: {:?}", e.kind()),
    })
}

fn saida(r: &Saida) -> String {
    String::from_utf8_lossy(&r.stdout).trim().to_string()
}

fn argv(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

/// Programa da pasta do sistema do Windows (`System32`), nunca do `PATH`.
#[cfg(windows)]
fn sistema(exe: &str) -> String {
    let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    PathBuf::from(raiz).join("System32").join(exe).to_string_lossy().into_owned()
}

/// Programa do `PATH` fora do Windows (lá não há pasta fixa); `None` se não existe.
#[allow(dead_code)]
fn programa(nome: &str) -> Option<String> {
    which(nome).map(|p: PathBuf| p.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn powershell(script: &str, env: &[(&str, String)]) -> Result<Saida, String> {
    let exe = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut e = env_limpo();
    for (k, v) in env {
        e.insert(k.to_string(), v.clone());
    }
    let a = vec![exe.to_string_lossy().into_owned(), "-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.into()];
    rodar(&a, None, T, Some(e)).map_err(|e| match e {
        ErroProcesso::Tempo => "o sistema não respondeu a tempo".to_string(),
        ErroProcesso::Io(e) => format!("falhou: {:?}", e.kind()),
    })
}

fn pct(a: &super::registry::Args, k: &str) -> Result<Option<u8>, super::ToolError> {
    Ok(match a.opt_i(k)? {
        None => None,
        Some(n) if (0..=100).contains(&n) => Some(n as u8),
        Some(_) => return Err(super::ToolError::valor(format!("'{k}' vai de 0 a 100"))),
    })
}

// =====================================================================================
// controlar_audio
// =====================================================================================

pub const ACOES_AUDIO: [&str; 5] = ["ver", "definir_volume", "mudo", "som", "listar_saidas"];

static PCT_PACTL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,3})%").unwrap());

/// Primeiro "NN%" da saída do `pactl get-sink-volume`.
pub fn volume_do_pactl(s: &str) -> Option<u8> {
    PCT_PACTL.captures(s).and_then(|c| c[1].parse::<u16>().ok()).map(|v| v.min(100) as u8)
}

/// Saídas do `pactl list sinks`: (descrição, é a padrão), com `padrao` vindo do `get-default-sink`.
pub fn saidas_do_pactl(lista: &str, padrao: &str) -> Vec<(String, bool)> {
    let mut out = vec![];
    let mut nome = String::new();
    for l in lista.lines().map(str::trim) {
        if let Some(n) = l.strip_prefix("Name:") {
            nome = n.trim().to_string();
        } else if let Some(d) = l.strip_prefix("Description:") {
            out.push((d.trim().to_string(), !nome.is_empty() && nome == padrao.trim()));
        }
    }
    out
}

#[cfg(windows)]
mod audio_sys {
    pub fn ler() -> Result<(u8, bool, String), String> {
        super::win::ler()
    }
    pub fn volume(p: u8) -> Result<(), String> {
        super::win::definir_volume(p)
    }
    pub fn mudo(m: bool) -> Result<(), String> {
        super::win::definir_mudo(m)
    }
    pub fn saidas() -> Result<Vec<(String, bool)>, String> {
        super::win::saidas()
    }
}

#[cfg(target_os = "macos")]
mod audio_sys {
    use super::*;
    fn osa(s: &str) -> Result<String, String> {
        let r = executar(&argv(&["osascript", "-e", s]))?;
        if r.codigo != Some(0) {
            return Err("o macOS recusou o comando de áudio".into());
        }
        Ok(saida(&r))
    }
    pub fn ler() -> Result<(u8, bool, String), String> {
        let v: u8 = osa("output volume of (get volume settings)")?.parse().unwrap_or(0);
        let m = osa("output muted of (get volume settings)")? == "true";
        Ok((v, m, String::new()))
    }
    pub fn volume(p: u8) -> Result<(), String> {
        osa(&format!("set volume output volume {}", p.min(100))).map(|_| ())
    }
    pub fn mudo(m: bool) -> Result<(), String> {
        osa(&format!("set volume output muted {m}")).map(|_| ())
    }
    pub fn saidas() -> Result<Vec<(String, bool)>, String> {
        Err("o macOS não lista as saídas sem programa extra".into())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod audio_sys {
    use super::*;
    fn pactl(args: &[&str]) -> Result<String, String> {
        let exe = programa("pactl").ok_or("falta o pactl (PulseAudio ou PipeWire); o Orion não instala programas")?;
        let mut a = vec![exe];
        a.extend(args.iter().map(|s| s.to_string()));
        let r = executar(&a)?;
        if r.codigo != Some(0) {
            return Err("o pactl recusou o comando".into());
        }
        Ok(saida(&r))
    }
    pub fn ler() -> Result<(u8, bool, String), String> {
        let v = volume_do_pactl(&pactl(&["get-sink-volume", "@DEFAULT_SINK@"])?).unwrap_or(0);
        let m = pactl(&["get-sink-mute", "@DEFAULT_SINK@"])?.contains("yes");
        let padrao = pactl(&["get-default-sink"]).unwrap_or_default();
        let nome = saidas_do_pactl(&pactl(&["list", "sinks"]).unwrap_or_default(), &padrao).into_iter().find(|s| s.1).map(|s| s.0).unwrap_or_default();
        Ok((v, m, nome))
    }
    pub fn volume(p: u8) -> Result<(), String> {
        pactl(&["set-sink-volume", "@DEFAULT_SINK@", &format!("{}%", p.min(100))]).map(|_| ())
    }
    pub fn mudo(m: bool) -> Result<(), String> {
        pactl(&["set-sink-mute", "@DEFAULT_SINK@", if m { "1" } else { "0" }]).map(|_| ())
    }
    pub fn saidas() -> Result<Vec<(String, bool)>, String> {
        let padrao = pactl(&["get-default-sink"]).unwrap_or_default();
        Ok(saidas_do_pactl(&pactl(&["list", "sinks"])?, &padrao))
    }
}

fn estado_audio() -> Value {
    match audio_sys::ler() {
        Ok((v, m, nome)) => {
            let mut j = json!({"volume": v, "mudo": m});
            if !nome.is_empty() {
                j["saida"] = json!(nome);
            }
            j
        }
        Err(e) => json!({"erro": e}),
    }
}

fn audio_tool() -> Tool {
    Tool::sync(
        "controlar_audio",
        "Volume do computador com número exato: 'ver' mostra volume, mudo e a saída padrão; 'definir_volume' põe o volume em 0 a 100; 'mudo' e 'som' tiram e devolvem o som; 'listar_saidas' mostra as saídas de áudio ativas e qual é a padrão. Para tocar, pausar e pular música, use 'controlar_midia' ou 'spotify'.",
        obj(
            json!({
                "acao": {"type": "string", "enum": ACOES_AUDIO},
                "volume": {"type": "integer", "description": "0 a 100, para 'definir_volume'"},
            }),
            &["acao"],
        ),
        |a| {
            let r = match a.s("acao")?.as_str() {
                "ver" => return Ok(estado_audio()),
                "definir_volume" => {
                    let v = pct(&a, "volume")?.ok_or_else(|| super::ToolError::valor("informe 'volume' de 0 a 100"))?;
                    audio_sys::volume(v)
                }
                "mudo" => audio_sys::mudo(true),
                "som" => audio_sys::mudo(false),
                "listar_saidas" => {
                    return Ok(match audio_sys::saidas() {
                        Ok(s) => json!({"saidas": s.iter().map(|(n, p)| json!({"nome": n, "padrao": p})).collect::<Vec<_>>()}),
                        Err(e) => json!({"ok": false, "erro": e}),
                    })
                }
                outra => Err(format!("ação desconhecida: {outra}")),
            };
            Ok(match r {
                Ok(()) => json!({"ok": true, "estado": estado_audio()}),
                Err(e) => json!({"ok": false, "erro": e}),
            })
        },
    )
}

// =====================================================================================
// ajustar_energia
// =====================================================================================

pub const ACOES_ENERGIA: [&str; 4] = ["ver", "brilho", "plano", "bloquear_tela"];
pub const PLANOS: [&str; 3] = ["economia", "equilibrado", "desempenho"];

/// GUIDs fixos dos planos de energia do Windows.
pub fn guid_do_plano(plano: &str) -> Option<&'static str> {
    Some(match plano {
        "economia" => "a1841308-3541-4fab-bc81-f71556f20b4a",
        "equilibrado" => "381b4222-f694-41f0-9685-ff5bb260df2e",
        "desempenho" => "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
        _ => return None,
    })
}

static GUID_PLANO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\s+\((.+)\)").unwrap());

/// GUID e nome do plano ativo na saída do `powercfg /getactivescheme` (em qualquer idioma).
pub fn plano_do_powercfg(s: &str) -> Option<(String, String)> {
    GUID_PLANO.captures(s).map(|c| (c[1].to_lowercase(), c[2].trim().to_string()))
}

/// Brilho na saída do `brightnessctl -m` (`dispositivo,classe,atual,NN%,max`).
pub fn brilho_do_brightnessctl(s: &str) -> Option<u8> {
    s.lines().next()?.split(',').nth(3)?.trim_end_matches('%').parse().ok()
}

/// Perfil do `powerprofilesctl` para cada plano.
pub fn perfil_linux(plano: &str) -> Option<&'static str> {
    Some(match plano {
        "economia" => "power-saver",
        "equilibrado" => "balanced",
        "desempenho" => "performance",
        _ => return None,
    })
}

#[cfg(windows)]
mod energia_sys {
    use super::*;
    const PS_LER: &str = "$b = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1; [int]$b.CurrentBrightness";
    const PS_DEFINIR: &str = "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1; Invoke-CimMethod -InputObject $m -MethodName WmiSetBrightness -Arguments @{Timeout=[uint32]1; Brightness=[byte][int]$env:ORION_NIVEL} | Out-Null";
    pub fn brilho() -> Option<u8> {
        powershell(PS_LER, &[]).ok().filter(|r| r.codigo == Some(0)).and_then(|r| saida(&r).parse().ok())
    }
    pub fn definir_brilho(n: u8) -> Result<(), String> {
        // o nível vai por variável de ambiente, nunca no texto do script
        let r = powershell(PS_DEFINIR, &[("ORION_NIVEL", n.to_string())])?;
        if r.codigo == Some(0) {
            Ok(())
        } else {
            Err("esta tela não aceita brilho pelo sistema (monitor externo costuma não aceitar)".into())
        }
    }
    pub fn plano() -> Option<(String, String)> {
        executar(&[sistema("powercfg.exe"), "/getactivescheme".into()]).ok().and_then(|r| plano_do_powercfg(&saida(&r)))
    }
    pub fn definir_plano(p: &str) -> Result<(), String> {
        let guid = guid_do_plano(p).ok_or("plano desconhecido")?;
        let r = executar(&[sistema("powercfg.exe"), "/setactive".into(), guid.into()])?;
        if r.codigo == Some(0) {
            Ok(())
        } else {
            Err("este computador não tem esse plano de energia (muitos notebooks só têm o equilibrado)".into())
        }
    }
    pub fn bloquear() -> Result<(), String> {
        executar(&[sistema("rundll32.exe"), "user32.dll,LockWorkStation".into()]).map(|_| ())
    }
}

#[cfg(not(windows))]
mod energia_sys {
    use super::*;
    pub fn brilho() -> Option<u8> {
        let exe = programa("brightnessctl")?;
        executar(&[exe, "-m".into()]).ok().and_then(|r| brilho_do_brightnessctl(&saida(&r)))
    }
    pub fn definir_brilho(n: u8) -> Result<(), String> {
        let exe = programa("brightnessctl").ok_or("falta o brightnessctl; o Orion não instala programas")?;
        let r = executar(&[exe, "-q".into(), "set".into(), format!("{n}%")])?;
        if r.codigo == Some(0) {
            Ok(())
        } else {
            Err("a tela não aceitou o brilho".into())
        }
    }
    pub fn plano() -> Option<(String, String)> {
        let exe = programa("powerprofilesctl")?;
        let r = executar(&[exe, "get".into()]).ok()?;
        let p = saida(&r);
        let nome = PLANOS.iter().find(|n| perfil_linux(n) == Some(p.as_str())).map(|s| s.to_string()).unwrap_or_else(|| p.clone());
        Some((p, nome))
    }
    pub fn definir_plano(p: &str) -> Result<(), String> {
        let perfil = perfil_linux(p).ok_or("plano desconhecido")?;
        let exe = programa("powerprofilesctl").ok_or("falta o powerprofilesctl; o Orion não instala programas")?;
        let r = executar(&[exe, "set".into(), perfil.into()])?;
        if r.codigo == Some(0) {
            Ok(())
        } else {
            Err("o sistema recusou o perfil de energia".into())
        }
    }
    pub fn bloquear() -> Result<(), String> {
        if cfg!(target_os = "macos") {
            return executar(&argv(&["pmset", "displaysleepnow"])).map(|_| ());
        }
        let exe = programa("loginctl").ok_or("falta o loginctl para bloquear a tela")?;
        executar(&[exe, "lock-session".into()]).map(|_| ())
    }
}

fn bateria() -> Value {
    let Ok(m) = starship_battery::Manager::new() else { return Value::Null };
    let Some(Ok(b)) = m.batteries().ok().and_then(|mut it| it.next()) else { return Value::Null };
    let carga = (b.state_of_charge().value * 100.0).round();
    json!({"carga": carga, "carregando": b.state() == starship_battery::State::Charging, "na_tomada": b.state() != starship_battery::State::Discharging})
}

fn estado_energia() -> Value {
    let mut v = json!({});
    if let Some(b) = energia_sys::brilho() {
        v["brilho"] = json!(b);
    }
    if let Some((id, nome)) = energia_sys::plano() {
        v["plano"] = json!(nome);
        v["plano_id"] = json!(id);
    }
    let b = bateria();
    if !b.is_null() {
        v["bateria"] = b;
    }
    v
}

fn energia_tool() -> Tool {
    Tool::sync(
        "ajustar_energia",
        "Energia e tela: 'ver' mostra brilho, plano de energia e bateria; 'brilho' ajusta a tela de 0 a 100 (notebook; monitor externo costuma não aceitar); 'plano' troca entre economia, equilibrado e desempenho; 'bloquear_tela' bloqueia o computador na hora. Para suspender ou desligar, use 'desligar_computador'.",
        obj(
            json!({
                "acao": {"type": "string", "enum": ACOES_ENERGIA},
                "nivel": {"type": "integer", "description": "brilho de 0 a 100"},
                "plano": {"type": "string", "enum": PLANOS},
            }),
            &["acao"],
        ),
        |a| {
            let r = match a.s("acao")?.as_str() {
                "ver" => return Ok(estado_energia()),
                "brilho" => {
                    let n = pct(&a, "nivel")?.ok_or_else(|| super::ToolError::valor("informe 'nivel' de 0 a 100"))?;
                    energia_sys::definir_brilho(n)
                }
                "plano" => {
                    let p = a.s("plano")?;
                    if !PLANOS.contains(&p.as_str()) {
                        return Ok(json!({"ok": false, "erro": "use economia, equilibrado ou desempenho"}));
                    }
                    energia_sys::definir_plano(&p)
                }
                "bloquear_tela" => energia_sys::bloquear(),
                outra => Err(format!("ação desconhecida: {outra}")),
            };
            Ok(match r {
                Ok(()) => json!({"ok": true, "estado": estado_energia()}),
                Err(e) => json!({"ok": false, "erro": e}),
            })
        },
    )
}

// =====================================================================================
// desligar_computador
// =====================================================================================

pub const ACOES_DESLIGAR: [&str; 5] = ["suspender", "hibernar", "reiniciar", "desligar", "cancelar"];
pub const ATRASO_MIN: i64 = 30;
pub const ATRASO_MAX: i64 = 3600;

/// argv de cada ação (com o atraso em segundos para reiniciar e desligar).
pub fn argv_desligar(acao: &str, atraso_s: i64, windows: bool) -> Option<Vec<String>> {
    let atraso_s = atraso_s.clamp(ATRASO_MIN, ATRASO_MAX);
    if windows {
        #[cfg(windows)]
        let shutdown = sistema("shutdown.exe");
        #[cfg(not(windows))]
        let shutdown = "shutdown.exe".to_string();
        let comentario = "Orion: pedido no chat. Para cancelar, peça ao Orion ou rode shutdown /a.".to_string();
        return Some(match acao {
            "reiniciar" => vec![shutdown, "/r".into(), "/t".into(), atraso_s.to_string(), "/c".into(), comentario],
            "desligar" => vec![shutdown, "/s".into(), "/t".into(), atraso_s.to_string(), "/c".into(), comentario],
            "hibernar" => vec![shutdown, "/h".into()],
            "cancelar" => vec![shutdown, "/a".into()],
            _ => return None, // suspender é pelo PowerShell
        });
    }
    let minutos = (atraso_s + 59) / 60;
    Some(match acao {
        "suspender" => argv(&["systemctl", "suspend"]),
        "hibernar" => argv(&["systemctl", "hibernate"]),
        "reiniciar" => vec!["shutdown".into(), "-r".into(), format!("+{minutos}")],
        "desligar" => vec!["shutdown".into(), "-h".into(), format!("+{minutos}")],
        "cancelar" => argv(&["shutdown", "-c"]),
        _ => return None,
    })
}

/// Suspender no Windows é pelo .NET (o `rundll32 powrprof` hiberna quando a hibernação está ligada).
fn argv_suspender_windows() -> Vec<String> {
    let script = "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false) | Out-Null";
    let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = PathBuf::from(raiz).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    vec![exe.to_string_lossy().into_owned(), "-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.into()]
}

fn desligar(acao: &str, atraso_s: i64) -> Result<Value, String> {
    if cfg!(target_os = "macos") && acao != "suspender" {
        return Err("no macOS o Orion só suspende (reiniciar e desligar pedem senha de administrador)".into());
    }
    let atraso = atraso_s.clamp(ATRASO_MIN, ATRASO_MAX);
    let a: Vec<String> = if cfg!(target_os = "macos") {
        argv(&["pmset", "sleepnow"])
    } else if cfg!(windows) && acao == "suspender" {
        argv_suspender_windows()
    } else {
        argv_desligar(acao, atraso, cfg!(windows)).ok_or("ação desconhecida")?
    };
    if matches!(acao, "suspender" | "hibernar") {
        // a resposta sai antes de a máquina dormir
        let a2 = a.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let _ = rodar(&a2, None, Duration::from_secs(30), Some(env_limpo()));
        });
        return Ok(json!({"ok": true, "acao": acao, "em_segundos": 3}));
    }
    let r = executar(&a)?;
    if r.codigo != Some(0) {
        let e = String::from_utf8_lossy(&r.stderr).trim().chars().take(200).collect::<String>();
        return Err(if acao == "cancelar" { "não havia desligamento agendado".into() } else if e.is_empty() { "o sistema recusou".into() } else { e });
    }
    Ok(match acao {
        "cancelar" => json!({"ok": true, "cancelado": true}),
        _ => json!({"ok": true, "acao": acao, "em_segundos": atraso, "como_cancelar": "peça ao Orion para cancelar"}),
    })
}

fn desligar_tool() -> Tool {
    Tool::sync(
        "desligar_computador",
        "Suspende, hiberna, reinicia ou desliga o computador, ou cancela um desligamento agendado. Reiniciar e desligar esperam 'atraso_s' (30 a 3600; padrão 60) e podem ser cancelados nesse tempo. Sempre pede confirmação do Antônio.",
        obj(
            json!({
                "acao": {"type": "string", "enum": ACOES_DESLIGAR},
                "atraso_s": {"type": "integer", "description": "segundos até reiniciar ou desligar (30 a 3600)"},
            }),
            &["acao"],
        ),
        |a| {
            let acao = a.s("acao")?;
            if !ACOES_DESLIGAR.contains(&acao.as_str()) {
                return Ok(json!({"ok": false, "erro": "ação desconhecida"}));
            }
            Ok(desligar(&acao, a.i_or("atraso_s", 60)?).unwrap_or_else(|e| json!({"ok": false, "erro": e})))
        },
    )
}

// =====================================================================================
// processos
// =====================================================================================

/// Processos que nunca são encerrados pelo Orion: o sistema cai ou a sessão some.
const PROTEGIDOS: [&str; 16] = [
    "system",
    "registry",
    "idle",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "svchost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "memory compression",
    "init",
    "systemd",
];

fn nome_normal(n: &str) -> String {
    n.trim().to_lowercase()
}

/// O nome bate com o do processo (com ou sem `.exe`).
pub fn mesmo_nome(pedido: &str, real: &str) -> bool {
    let (p, r) = (nome_normal(pedido), nome_normal(real));
    !p.is_empty() && (p == r || format!("{p}.exe") == r || p == format!("{r}.exe"))
}

/// Por que o processo não pode ser encerrado; `None` se pode.
pub fn recusa_encerrar(pid: u32, nome: &str, do_orion: &[u32]) -> Option<&'static str> {
    if pid <= 4 || PROTEGIDOS.contains(&nome_normal(nome).as_str()) {
        return Some("processo do sistema: encerrar derruba o Windows ou a sua sessão");
    }
    if do_orion.contains(&pid) {
        return Some("processo do próprio Orion: para fechar o Orion, use o menu dele");
    }
    None
}

fn sistema_com_processos(cpu: bool) -> sysinfo::System {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    let mut s = sysinfo::System::new();
    let kind = ProcessRefreshKind::new().with_memory().with_exe(UpdateKind::OnlyIfNotSet);
    let kind = if cpu { kind.with_cpu() } else { kind };
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    if cpu {
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(300)));
        s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        s.refresh_cpu_list(sysinfo::CpuRefreshKind::new());
    }
    s
}

/// Processos do próprio Orion: o atual e os que rodam executáveis da mesma pasta.
fn processos_do_orion(sys: &sysinfo::System) -> Vec<u32> {
    let eu = std::process::id();
    let pasta = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let mut pids = vec![eu];
    if let Some(pasta) = pasta {
        pids.extend(sys.processes().iter().filter(|(_, p)| p.exe().and_then(|e| e.parent()).is_some_and(|d| d == pasta)).map(|(pid, _)| pid.as_u32()));
    }
    pids
}

fn listar_processos(ordem: &str, filtro: &str, limite: usize) -> Value {
    let sys = sistema_com_processos(ordem == "cpu");
    let nucleos = sys.cpus().len().max(1) as f32;
    let f = filtro.trim().to_lowercase();
    let mut ps: Vec<(u32, String, u64, f32)> = sys
        .processes()
        .iter()
        .map(|(pid, p)| (pid.as_u32(), p.name().to_string_lossy().into_owned(), p.memory(), p.cpu_usage() / nucleos))
        .filter(|p| f.is_empty() || p.1.to_lowercase().contains(&f))
        .collect();
    if ordem == "cpu" {
        ps.sort_by(|a, b| b.3.total_cmp(&a.3));
    } else {
        ps.sort_by_key(|p| std::cmp::Reverse(p.2));
    }
    let total = ps.len();
    json!({
        "total": total,
        "processos": ps.into_iter().take(limite).map(|(pid, nome, mem, cpu)| json!({"pid": pid, "nome": nome, "memoria_mb": mem / (1024 * 1024), "cpu": (cpu * 10.0).round() / 10.0})).collect::<Vec<_>>(),
    })
}

fn processos_tool() -> Tool {
    Tool::sync(
        "listar_processos",
        "Lista os programas rodando no computador, os que mais usam memória ou processador, com pid, nome, memória em MB e uso de CPU. 'nome' filtra por parte do nome.",
        obj(
            json!({
                "ordem": {"type": "string", "enum": ["memoria", "cpu"]},
                "nome": {"type": "string"},
                "limite": {"type": "integer", "description": "quantos mostrar (1 a 50; padrão 15)"},
            }),
            &[],
        ),
        |a| {
            let limite = a.i_or("limite", 15)?.clamp(1, 50) as usize;
            Ok(listar_processos(&a.s_or("ordem", "memoria"), &a.s_or("nome", ""), limite))
        },
    )
}

fn encerrar(pid: u32, nome: &str) -> Result<Value, String> {
    let sys = sistema_com_processos(false);
    let p = sys.process(sysinfo::Pid::from_u32(pid)).ok_or("esse processo não está rodando")?;
    let real = p.name().to_string_lossy().into_owned();
    if !mesmo_nome(nome, &real) {
        return Err(format!("o pid {pid} agora é '{real}', não '{nome}': confira a lista de novo"));
    }
    if let Some(m) = recusa_encerrar(pid, &real, &processos_do_orion(&sys)) {
        return Err(m.into());
    }
    // primeiro o pedido educado (o programa pode salvar); depois, se não saiu, o corte
    #[cfg(windows)]
    let _ = executar(&[sistema("taskkill.exe"), "/PID".into(), pid.to_string()]);
    #[cfg(not(windows))]
    let _ = p.kill_with(sysinfo::Signal::Term);
    let inicio = Instant::now();
    let vivo = || {
        let mut s = sysinfo::System::new();
        s.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[sysinfo::Pid::from_u32(pid)]), true);
        s.process(sysinfo::Pid::from_u32(pid)).is_some()
    };
    while vivo() && inicio.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(250));
    }
    let forcado = vivo() && p.kill();
    std::thread::sleep(Duration::from_millis(300));
    if vivo() {
        return Err("o processo não fechou (pode ser de outro usuário ou do sistema)".into());
    }
    Ok(json!({"ok": true, "pid": pid, "nome": real, "forcado": forcado}))
}

fn encerrar_tool() -> Tool {
    Tool::sync(
        "encerrar_processo",
        "Fecha um programa travado pelo pid e pelo nome (os dois precisam bater, para não fechar outro programa que pegou o mesmo pid). Primeiro pede para fechar; se não fechar em 4 s, força. Não fecha processos do sistema nem do Orion. Sempre pede confirmação do Antônio. Use 'listar_processos' antes.",
        obj(json!({"pid": {"type": "integer"}, "nome": {"type": "string", "description": "nome do processo, como em listar_processos"}}), &["pid", "nome"]),
        |a| {
            let pid = a.i("pid")?;
            if !(1..=u32::MAX as i64).contains(&pid) {
                return Ok(json!({"ok": false, "erro": "pid inválido"}));
            }
            Ok(encerrar(pid as u32, &a.s("nome")?).unwrap_or_else(|e| json!({"ok": false, "erro": e})))
        },
    )
}

// =====================================================================================
// diagnosticar_rede
// =====================================================================================

/// Destinos fixos do teste de conexão (o modelo não escolhe para onde o Orion fala).
const ALVOS: [(&str, &str); 2] = [("Cloudflare", "1.1.1.1:443"), ("Google", "8.8.8.8:443")];

/// SSID, sinal e estado na saída do `netsh wlan show interfaces` (português ou inglês).
pub fn wifi_do_netsh(s: &str) -> Value {
    let mut v = json!({});
    for l in s.lines() {
        let Some((k, valor)) = l.split_once(':') else { continue };
        let (k, valor) = (k.trim().to_lowercase(), valor.trim());
        if k == "ssid" {
            v["rede"] = json!(valor);
        } else if (k == "sinal" || k == "signal") && valor.ends_with('%') {
            v["sinal"] = json!(valor.trim_end_matches('%').trim().parse::<u8>().unwrap_or(0));
        } else if k == "estado" || k == "state" {
            v["estado"] = json!(valor);
        }
    }
    v
}

/// Rede ativa na saída do `nmcli -t -f ACTIVE,SSID,SIGNAL dev wifi`.
pub fn wifi_do_nmcli(s: &str) -> Value {
    for l in s.lines() {
        let partes: Vec<&str> = l.rsplitn(2, ':').collect();
        if let [sinal, resto] = partes[..] {
            if let Some(ssid) = resto.strip_prefix("yes:").or_else(|| resto.strip_prefix("sim:")) {
                return json!({"rede": ssid.replace("\\:", ":"), "sinal": sinal.parse::<u8>().unwrap_or(0), "estado": "conectado"});
            }
        }
    }
    json!({"estado": "sem Wi-Fi conectado"})
}

fn wifi() -> Value {
    #[cfg(windows)]
    {
        executar(&[sistema("netsh.exe"), "wlan".into(), "show".into(), "interfaces".into()]).map(|r| wifi_do_netsh(&saida(&r))).unwrap_or(Value::Null)
    }
    #[cfg(not(windows))]
    {
        programa("nmcli").and_then(|n| executar(&[n, "-t".into(), "-f".into(), "ACTIVE,SSID,SIGNAL".into(), "dev".into(), "wifi".into()]).ok()).map(|r| wifi_do_nmcli(&saida(&r))).unwrap_or(Value::Null)
    }
}

/// Teste de conexão: só abre e fecha uma conexão TCP com os destinos fixos (nenhum dado vai junto) e
/// resolve um nome. Cada tentativa vai ao registro de saídas (REGRAS.md: toda saída de dado fica
/// registrada, sem conteúdo).
fn conexao() -> Value {
    use std::net::{TcpStream, ToSocketAddrs};
    let mut testes = vec![];
    for (nome, alvo) in ALVOS {
        let inicio = Instant::now();
        let ok = alvo.parse().ok().is_some_and(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok());
        let ms = inicio.elapsed().as_secs_f64() * 1000.0;
        orion_ai::saidas::registrar(&nome.to_lowercase(), "teste_de_conexao", ok, ms, "", 0, 0, "nada");
        testes.push(json!({"destino": nome, "ok": ok, "ms": ok.then_some(ms.round() as u64)}));
    }
    let inicio = Instant::now();
    let dns = ("www.google.com", 443).to_socket_addrs().is_ok_and(|mut a| a.next().is_some());
    json!({"internet": testes.iter().any(|t| t["ok"] == true), "testes": testes, "dns": {"ok": dns, "ms": dns.then(|| inicio.elapsed().as_millis() as u64)}})
}

fn interfaces() -> Vec<Value> {
    let redes = sysinfo::Networks::new_with_refreshed_list();
    let mut out: Vec<Value> = redes
        .iter()
        .filter(|(_, d)| !d.ip_networks().is_empty())
        .map(|(nome, d)| {
            json!({
                "nome": nome,
                "ips": d.ip_networks().iter().filter(|ip| !ip.addr.is_loopback()).map(|ip| ip.addr.to_string()).collect::<Vec<_>>(),
                "recebido_mb": d.total_received() / (1024 * 1024),
                "enviado_mb": d.total_transmitted() / (1024 * 1024),
            })
        })
        .filter(|v| v["ips"].as_array().is_some_and(|a| !a.is_empty()))
        .collect();
    out.truncate(16);
    out
}

/// `panico`: no modo pânico o teste de conexão não sai (REGRAS.md: pânico é corte).
fn rede_tool(panico: Arc<dyn Fn() -> bool + Send + Sync>) -> Tool {
    Tool::sync(
        "diagnosticar_rede",
        "Diagnóstico da rede deste computador: placas com IP e tráfego, Wi-Fi (rede e sinal), se a internet responde (Cloudflare e Google, com o tempo em ms) e se o DNS resolve. Os destinos do teste são fixos.",
        json!({"type": "object", "properties": {}}),
        move |_| {
            let conexao = if panico() { json!({"pulado": "modo pânico ligado: o teste de conexão não sai"}) } else if orion_ai::rede::offline() { json!({"pulado": "modo offline: o teste de conexão não sai"}) } else { conexao() };
            Ok(json!({"interfaces": interfaces(), "wifi": wifi(), "conexao": conexao}))
        },
    )
}

// =====================================================================================
// timer
// =====================================================================================

struct Timer {
    id: u32,
    rotulo: String,
    fim: Instant,
    handle: tokio::task::AbortHandle,
}

static TIMERS: Mutex<Vec<Timer>> = Mutex::new(Vec::new());
static PROXIMO_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
pub const MAX_TIMERS: usize = 20;
pub const TIMER_MAX_S: i64 = 12 * 3600;

/// Duração em segundos a partir de `minutos` e `segundos` (somados), dentro de 5 s a 12 h.
pub fn duracao_timer(minutos: Option<i64>, segundos: Option<i64>) -> Result<i64, String> {
    let total = minutos.unwrap_or(0).saturating_mul(60).saturating_add(segundos.unwrap_or(0));
    if !(5..=TIMER_MAX_S).contains(&total) {
        return Err("o timer vai de 5 segundos a 12 horas".into());
    }
    Ok(total)
}

fn listar_timers() -> Value {
    let agora = Instant::now();
    json!({"timers": TIMERS.lock().iter().map(|t| json!({"id": t.id, "rotulo": t.rotulo, "faltam_s": t.fim.saturating_duration_since(agora).as_secs()})).collect::<Vec<_>>()})
}

fn timer_tool() -> Tool {
    Tool::new(
        "timer",
        "Timer local com aviso no computador quando acaba: 'iniciar' (minutos e/ou segundos, até 12 h, com rótulo), 'listar' e 'cancelar' (pelo id). Some se o Orion fechar; para lembrete em data e hora que precisa durar, use 'gerenciar_lembretes'.",
        obj(
            json!({
                "acao": {"type": "string", "enum": ["iniciar", "listar", "cancelar"]},
                "minutos": {"type": "integer"},
                "segundos": {"type": "integer"},
                "rotulo": {"type": "string", "description": "o que avisar (até 80 caracteres)"},
                "id": {"type": "integer"},
            }),
            &["acao"],
        ),
        |a| async move {
            match a.s("acao")?.as_str() {
                "listar" => Ok(listar_timers()),
                "cancelar" => {
                    let id = a.i("id")?;
                    let mut ts = TIMERS.lock();
                    let antes = ts.len();
                    ts.retain(|t| {
                        let fica = t.id as i64 != id;
                        if !fica {
                            t.handle.abort();
                        }
                        fica
                    });
                    Ok(json!({"ok": ts.len() < antes}))
                }
                "iniciar" => {
                    let total = match duracao_timer(a.opt_i("minutos")?, a.opt_i("segundos")?) {
                        Ok(t) => t,
                        Err(e) => return Ok(json!({"ok": false, "erro": e})),
                    };
                    if TIMERS.lock().len() >= MAX_TIMERS {
                        return Ok(json!({"ok": false, "erro": format!("já há {MAX_TIMERS} timers; cancele algum")}));
                    }
                    let rotulo: String = a.s_or("rotulo", "Timer").chars().filter(|c| !c.is_control()).take(80).collect();
                    let rotulo = if rotulo.trim().is_empty() { "Timer".to_string() } else { rotulo };
                    let id = PROXIMO_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let r2 = rotulo.clone();
                    let tarefa = tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(total as u64)).await;
                        TIMERS.lock().retain(|t| t.id != id);
                        let _ = tokio::task::spawn_blocking(move || super::system_tools::notificar("Timer do Orion", &format!("Acabou: {r2}"), true, Duration::from_secs(15))).await;
                    });
                    TIMERS.lock().push(Timer { id, rotulo: rotulo.clone(), fim: Instant::now() + Duration::from_secs(total as u64), handle: tarefa.abort_handle() });
                    Ok(json!({"ok": true, "id": id, "rotulo": rotulo, "segundos": total}))
                }
                outra => Ok(json!({"ok": false, "erro": format!("ação desconhecida: {outra}")})),
            }
        },
    )
}

// =====================================================================================
// informacoes_sistema
// =====================================================================================

fn informacoes() -> Value {
    use sysinfo::{Components, Disks, System};
    let mut s = System::new();
    s.refresh_memory();
    s.refresh_cpu_list(sysinfo::CpuRefreshKind::new().with_frequency());
    let cpu = s.cpus().first();
    let discos = Disks::new_with_refreshed_list();
    let temperaturas = Components::new_with_refreshed_list();
    let gb = |b: u64| (b as f64 / 1024f64.powi(3) * 10.0).round() / 10.0;
    json!({
        "sistema": System::long_os_version().unwrap_or_default(),
        "kernel": System::kernel_version().unwrap_or_default(),
        "arquitetura": System::cpu_arch(),
        "nome_do_computador": System::host_name().unwrap_or_default(),
        "ligado_ha_horas": (System::uptime() as f64 / 3600.0 * 10.0).round() / 10.0,
        "processador": {
            "modelo": cpu.map(|c| c.brand().trim().to_string()).unwrap_or_default(),
            "nucleos_fisicos": s.physical_core_count(),
            "nucleos_logicos": s.cpus().len(),
            "mhz": cpu.map(|c| c.frequency()),
        },
        "memoria_gb": {"total": gb(s.total_memory()), "em_uso": gb(s.used_memory()), "livre": gb(s.available_memory()), "swap_em_uso": gb(s.used_swap())},
        "discos": discos.iter().take(16).map(|d| json!({
            "unidade": d.mount_point().to_string_lossy(),
            "sistema_de_arquivos": d.file_system().to_string_lossy(),
            "tipo": format!("{:?}", d.kind()),
            "total_gb": gb(d.total_space()),
            "livre_gb": gb(d.available_space()),
            "removivel": d.is_removable(),
        })).collect::<Vec<_>>(),
        "temperaturas": temperaturas.iter().take(20).filter(|c| c.temperature().is_finite() && c.temperature() > 0.0).map(|c| json!({"sensor": c.label(), "celsius": c.temperature().round()})).collect::<Vec<_>>(),
    })
}

fn info_tool() -> Tool {
    Tool::sync(
        "informacoes_sistema",
        "Ficha da máquina: sistema e versão, processador (modelo e núcleos), memória, cada disco com espaço livre, há quanto tempo está ligado e temperaturas quando o sistema informa. Para uso de CPU e memória agora, use 'checar_saude_sistema'.",
        json!({"type": "object", "properties": {}}),
        |_| Ok(informacoes()),
    )
}

/// As ferramentas de sistema da F25.
pub fn system_extra_tools(panico: Arc<dyn Fn() -> bool + Send + Sync>) -> Vec<Tool> {
    vec![audio_tool(), energia_tool(), desligar_tool(), processos_tool(), encerrar_tool(), rede_tool(panico), timer_tool(), info_tool()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leitores_do_linux() {
        assert_eq!(volume_do_pactl("Volume: front-left: 29491 /  45% / -20.81 dB,   front-right: 29491 /  45% / -20.81 dB"), Some(45));
        assert_eq!(volume_do_pactl("nada"), None);
        let lista = "Sink #0\n\tState: RUNNING\n\tName: alsa_output.pci.analog\n\tDescription: Alto-falantes\nSink #1\n\tName: bluez_output.fone\n\tDescription: Fone Bluetooth\n";
        assert_eq!(saidas_do_pactl(lista, "bluez_output.fone\n"), vec![("Alto-falantes".into(), false), ("Fone Bluetooth".into(), true)]);
        assert_eq!(brilho_do_brightnessctl("intel_backlight,backlight,512,50%,1024"), Some(50));
        assert_eq!(brilho_do_brightnessctl(""), None);
        assert_eq!(perfil_linux("desempenho"), Some("performance"));
        assert_eq!(perfil_linux("turbo"), None);
    }

    #[test]
    fn powercfg_em_portugues_e_ingles() {
        let pt = "GUID do Esquema de Energia: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado)";
        assert_eq!(plano_do_powercfg(pt), Some(("381b4222-f694-41f0-9685-ff5bb260df2e".into(), "Equilibrado".into())));
        let en = "Power Scheme GUID: 8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C  (High performance)";
        assert_eq!(plano_do_powercfg(en).unwrap().0, "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
        assert_eq!(guid_do_plano("economia"), Some("a1841308-3541-4fab-bc81-f71556f20b4a"));
        assert!(guid_do_plano("; rm -rf").is_none());
    }

    #[test]
    fn desligar_tem_atraso_e_argv_fixo() {
        let w = argv_desligar("desligar", 5, true).unwrap();
        assert!(w.contains(&"/s".to_string()) && w.contains(&"30".to_string()), "atraso mínimo de 30 s: {w:?}");
        let w = argv_desligar("reiniciar", 99999, true).unwrap();
        assert!(w.contains(&"3600".to_string()));
        assert_eq!(argv_desligar("cancelar", 60, true).unwrap()[1], "/a");
        assert!(argv_desligar("suspender", 60, true).is_none());
        assert_eq!(argv_desligar("desligar", 61, false).unwrap(), vec!["shutdown".to_string(), "-h".into(), "+2".into()]);
        assert_eq!(argv_desligar("cancelar", 60, false).unwrap(), vec!["shutdown".to_string(), "-c".into()]);
        assert!(argv_desligar("formatar", 60, false).is_none());
    }

    #[test]
    fn encerrar_confere_nome_e_protege_sistema_e_orion() {
        assert!(mesmo_nome("chrome", "chrome.exe") && mesmo_nome("Chrome.exe", "chrome.exe") && mesmo_nome("firefox", "firefox"));
        assert!(!mesmo_nome("", "x") && !mesmo_nome("chrome", "chromium.exe"));
        assert!(recusa_encerrar(4, "System", &[]).is_some());
        assert!(recusa_encerrar(800, "lsass.exe", &[]).is_some());
        assert!(recusa_encerrar(800, "svchost.exe", &[]).is_some());
        assert!(recusa_encerrar(1234, "orion-llama.exe", &[1, 1234]).is_some());
        assert!(recusa_encerrar(1234, "jogo.exe", &[1]).is_none());
    }

    #[test]
    fn wifi_em_portugues_ingles_e_linux() {
        let pt = "    Nome                   : Wi-Fi\n    Estado                 : conectado\n    SSID                   : Casa 5G\n    BSSID                  : aa:bb\n    Sinal                  : 87%\n";
        assert_eq!(wifi_do_netsh(pt), json!({"estado": "conectado", "rede": "Casa 5G", "sinal": 87}));
        let en = "    State : connected\n    SSID : Office\n    Signal : 54%\n";
        assert_eq!(wifi_do_netsh(en)["sinal"], json!(54));
        assert_eq!(wifi_do_nmcli("no:Vizinho:40\nyes:Casa\\:2:72\n"), json!({"rede": "Casa:2", "sinal": 72, "estado": "conectado"}));
        assert_eq!(wifi_do_nmcli("no:Vizinho:40\n")["estado"], json!("sem Wi-Fi conectado"));
    }

    #[test]
    fn timer_tem_limites() {
        assert_eq!(duracao_timer(Some(25), None).unwrap(), 1500);
        assert_eq!(duracao_timer(Some(1), Some(30)).unwrap(), 90);
        assert!(duracao_timer(None, Some(2)).is_err());
        assert!(duracao_timer(Some(13 * 60), None).is_err());
        assert!(duracao_timer(None, None).is_err());
        assert!(duracao_timer(Some(i64::MAX), None).is_err());
    }

    #[tokio::test]
    async fn timer_inicia_lista_e_cancela() {
        let t = timer_tool();
        let r: Value = serde_json::from_str(&t.run(serde_json::from_value(json!({"acao": "iniciar", "minutos": 10, "rotulo": "chá"})).unwrap()).await).unwrap();
        assert_eq!(r["ok"], json!(true));
        let id = r["id"].as_i64().unwrap();
        let l: Value = serde_json::from_str(&t.run(serde_json::from_value(json!({"acao": "listar"})).unwrap()).await).unwrap();
        assert!(l["timers"].as_array().unwrap().iter().any(|x| x["id"] == json!(id) && x["rotulo"] == "chá"));
        let c: Value = serde_json::from_str(&t.run(serde_json::from_value(json!({"acao": "cancelar", "id": id})).unwrap()).await).unwrap();
        assert_eq!(c["ok"], json!(true));
        let r: Value = serde_json::from_str(&t.run(serde_json::from_value(json!({"acao": "iniciar", "segundos": 1})).unwrap()).await).unwrap();
        assert_eq!(r["ok"], json!(false));
    }

    #[tokio::test]
    async fn rede_em_panico_nao_sai() {
        let t = rede_tool(Arc::new(|| true));
        let r: Value = serde_json::from_str(&t.run(serde_json::Map::new()).await).unwrap();
        assert!(r["conexao"]["pulado"].as_str().unwrap().contains("pânico"));
        assert!(r["interfaces"].is_array());
    }

    #[test]
    fn processos_e_ficha_da_maquina() {
        let l = listar_processos("memoria", "", 5);
        assert!(l["processos"].as_array().unwrap().len() <= 5 && l["total"].as_u64().unwrap() >= 1);
        let i = informacoes();
        assert!(i["processador"]["nucleos_logicos"].as_u64().unwrap() >= 1);
        assert!(processos_do_orion(&sistema_com_processos(false)).contains(&std::process::id()));
    }
}
