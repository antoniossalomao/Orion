//! F22.01: o Tailscale do computador, lido pela própria CLI dele (`tailscale status --json`,
//! `tailscale whois`, `tailscale funnel status`).
//!
//! O Orion não guarda conta, chave nem login do Tailscale: só lê o que o programa instalado já sabe.
//! A rede de malha (WireGuard) é quem cifra ponta a ponta o que passa entre os seus aparelhos.
//! O programa sai do caminho de instalação (`C:\Program Files\Tailscale\tailscale.exe` no Windows),
//! nunca do `PATH`, com ambiente limpo e tempo-limite (REGRAS.md: o que o modelo escreve nunca vira
//! comando para o computador; o único argumento variável é um IP já conferido).

use crate::util::{env_limpo, rodar, ErroProcesso};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

const TEMPO: Duration = Duration::from_secs(5);

/// Caminho do programa do Tailscale neste sistema, se estiver instalado.
pub fn programa() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        let p = base.join("Tailscale").join("tailscale.exe");
        p.is_file().then_some(p)
    }
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
        if p.is_file() {
            return Some(p);
        }
        ["/usr/local/bin/tailscale", "/opt/homebrew/bin/tailscale"].iter().map(PathBuf::from).find(|p| p.is_file())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        ["/usr/bin/tailscale", "/usr/local/bin/tailscale", "/usr/sbin/tailscale"].iter().map(PathBuf::from).find(|p| p.is_file())
    }
}

/// IP da faixa do Tailscale: 100.64.0.0/10 (CGNAT) ou fd7a:115c:a1e0::/48.
pub fn ip_do_tailscale(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 100 && (o[1] & 0xc0) == 64
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0
        }
    }
}

/// Um aparelho da sua rede do Tailscale.
#[derive(Debug, Clone, PartialEq)]
pub struct Aparelho {
    pub nome: String,
    pub dns: String,
    pub sistema: String,
    pub ips: Vec<IpAddr>,
    pub online: bool,
    pub usuario: Option<String>,
    pub este: bool,
}

impl Aparelho {
    pub fn ipv4(&self) -> Option<IpAddr> {
        self.ips.iter().copied().find(IpAddr::is_ipv4)
    }

    pub fn json(&self) -> Value {
        json!({
            "nome": self.nome,
            "dns": self.dns,
            "sistema": self.sistema,
            "ip": self.ipv4().map(|i| i.to_string()),
            "online": self.online,
            "usuario": self.usuario,
            "este": self.este,
        })
    }

    /// Computador (não celular nem tablet), pelo sistema que o Tailscale informa.
    pub fn computador(&self) -> bool {
        matches!(self.sistema.as_str(), "windows" | "macOS" | "linux" | "freebsd")
    }
}

/// O que o `tailscale status --json` diz.
#[derive(Debug, Clone, PartialEq)]
pub struct Situacao {
    pub rodando: bool,
    pub estado: String,
    pub rede: Option<String>,
    pub eu: Option<Aparelho>,
    pub outros: Vec<Aparelho>,
}

impl Situacao {
    /// Login do dono deste computador na rede (quem conta como "você").
    pub fn meu_usuario(&self) -> Option<&str> {
        self.eu.as_ref().and_then(|e| e.usuario.as_deref())
    }

    pub fn meu_ipv4(&self) -> Option<IpAddr> {
        self.eu.as_ref().and_then(Aparelho::ipv4)
    }

    pub fn json(&self) -> Value {
        json!({
            "rodando": self.rodando,
            "estado": self.estado,
            "rede": self.rede,
            "este": self.eu.as_ref().map(Aparelho::json),
            "aparelhos": self.outros.iter().map(Aparelho::json).collect::<Vec<_>>(),
        })
    }
}

fn texto(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

fn ips(v: &Value) -> Vec<IpAddr> {
    v["TailscaleIPs"].as_array().map(|a| a.iter().filter_map(|i| i.as_str()?.parse().ok()).filter(|i| ip_do_tailscale(*i)).collect()).unwrap_or_default()
}

fn aparelho(no: &Value, usuarios: &Value, este: bool) -> Aparelho {
    let uid = no["UserID"].as_i64().map(|u| u.to_string()).unwrap_or_default();
    let usuario = usuarios[&uid]["LoginName"].as_str().map(str::to_string).filter(|u| !u.is_empty());
    let dns = texto(no, "DNSName").trim_end_matches('.').to_string();
    let mut nome = texto(no, "HostName");
    if nome.is_empty() {
        nome = dns.split('.').next().unwrap_or("").to_string();
    }
    Aparelho {
        nome: nome.chars().filter(|c| !c.is_control()).take(63).collect(),
        dns,
        sistema: texto(no, "OS"),
        ips: ips(no),
        online: no["Online"].as_bool().unwrap_or(este),
        usuario,
        este,
    }
}

/// Lê a saída do `tailscale status --json`.
pub fn ler_status(v: &Value) -> Situacao {
    let estado = texto(v, "BackendState");
    let usuarios = &v["User"];
    let eu = v.get("Self").filter(|s| s.is_object()).map(|s| aparelho(s, usuarios, true));
    let mut outros: Vec<Aparelho> = v["Peer"].as_object().map(|m| m.values().map(|p| aparelho(p, usuarios, false)).collect()).unwrap_or_default();
    outros.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase())));
    let rede = v["CurrentTailnet"]["Name"].as_str().or_else(|| v["MagicDNSSuffix"].as_str()).map(str::to_string).filter(|r| !r.is_empty());
    Situacao { rodando: estado == "Running", estado, rede, eu, outros }
}

/// Lê o `tailscale whois --json <ip>`: o login de quem é dono do aparelho.
pub fn ler_whois(v: &Value) -> Option<String> {
    v["UserProfile"]["LoginName"].as_str().map(str::to_string).filter(|u| !u.is_empty())
}

/// Endereço público do Funnel que leva até `127.0.0.1:<porta>`, a partir do `tailscale funnel status
/// --json` (o `ServeConfig`). `None` quando nenhuma entrada com o Funnel ligado aponta para a porta.
pub fn ler_funnel(v: &Value, porta: u16) -> Option<String> {
    let alvos = [format!("http://127.0.0.1:{porta}"), format!("http://localhost:{porta}")];
    let web = v["Web"].as_object()?;
    for (hostporta, cfg) in web {
        if v["AllowFunnel"][hostporta].as_bool() != Some(true) {
            continue;
        }
        let Some(handlers) = cfg["Handlers"].as_object() else { continue };
        for (caminho, h) in handlers {
            let proxy = h["Proxy"].as_str().unwrap_or("").trim_end_matches('/');
            if alvos.iter().any(|a| a == proxy) {
                let host = hostporta.strip_suffix(":443").unwrap_or(hostporta);
                let caminho = caminho.trim_end_matches('/');
                return Some(format!("https://{host}{caminho}"));
            }
        }
    }
    None
}

fn erro(e: ErroProcesso) -> String {
    match e {
        ErroProcesso::Tempo => "o Tailscale não respondeu a tempo".into(),
        ErroProcesso::Io(e) => format!("não consegui rodar o Tailscale ({:?})", e.kind()),
    }
}

fn rodar_json(args: &[&str]) -> Result<Value, String> {
    let exe = programa().ok_or("o Tailscale não está instalado neste computador")?;
    let mut argv = vec![exe.to_string_lossy().into_owned()];
    argv.extend(args.iter().map(|a| a.to_string()));
    let s = rodar(&argv, None, TEMPO, Some(env_limpo())).map_err(erro)?;
    if s.codigo != Some(0) {
        let msg = String::from_utf8_lossy(&s.stderr);
        let msg = msg.lines().next().unwrap_or("").trim();
        return Err(if msg.is_empty() { "o Tailscale recusou o pedido".into() } else { format!("Tailscale: {}", msg.chars().take(160).collect::<String>()) });
    }
    serde_json::from_slice(&s.stdout).map_err(|_| "o Tailscale respondeu num formato que o Orion não entende".into())
}

/// `tailscale status --json` deste computador.
pub fn status() -> Result<Situacao, String> {
    rodar_json(&["status", "--json"]).map(|v| ler_status(&v))
}

/// Dono do aparelho com esse IP, pela CLI. Só IP da faixa do Tailscale vira argumento.
pub fn whois(ip: IpAddr) -> Result<Option<String>, String> {
    if !ip_do_tailscale(ip) {
        return Ok(None);
    }
    rodar_json(&["whois", "--json", &ip.to_string()]).map(|v| ler_whois(&v))
}

/// Endereço público do Funnel para a porta, se houver.
pub fn funnel(porta: u16) -> Result<Option<String>, String> {
    rodar_json(&["funnel", "status", "--json"]).map(|v| ler_funnel(&v, porta))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exemplo() -> Value {
        json!({
            "Version": "1.78.0",
            "BackendState": "Running",
            "MagicDNSSuffix": "tail1234.ts.net",
            "CurrentTailnet": {"Name": "antonio@exemplo.com", "MagicDNSSuffix": "tail1234.ts.net"},
            "Self": {"HostName": "desktop", "DNSName": "desktop.tail1234.ts.net.", "OS": "windows", "UserID": 7, "TailscaleIPs": ["100.101.1.2", "fd7a:115c:a1e0::1"], "Online": true},
            "Peer": {
                "nodekey:a": {"HostName": "notebook", "DNSName": "notebook.tail1234.ts.net.", "OS": "windows", "UserID": 7, "TailscaleIPs": ["100.101.1.3"], "Online": false},
                "nodekey:b": {"HostName": "iphone", "DNSName": "iphone.tail1234.ts.net.", "OS": "iOS", "UserID": 7, "TailscaleIPs": ["100.101.1.4"], "Online": true},
                "nodekey:c": {"HostName": "fora", "DNSName": "fora.ts.net.", "OS": "linux", "UserID": 9, "TailscaleIPs": ["8.8.8.8"], "Online": true}
            },
            "User": {"7": {"LoginName": "antonio@exemplo.com"}, "9": {"LoginName": "outro@exemplo.com"}}
        })
    }

    #[test]
    fn status_lido() {
        let s = ler_status(&exemplo());
        assert!(s.rodando);
        assert_eq!(s.meu_usuario(), Some("antonio@exemplo.com"));
        assert_eq!(s.meu_ipv4(), Some("100.101.1.2".parse().unwrap()));
        assert_eq!(s.outros.len(), 3);
        // online primeiro
        assert!(s.outros[0].online);
        let nb = s.outros.iter().find(|a| a.nome == "notebook").unwrap();
        assert!(nb.computador() && !nb.online);
        assert_eq!(nb.dns, "notebook.tail1234.ts.net");
        let ip = s.outros.iter().find(|a| a.nome == "iphone").unwrap();
        assert!(!ip.computador());
        // IP fora da faixa do Tailscale é descartado
        assert!(s.outros.iter().find(|a| a.nome == "fora").unwrap().ips.is_empty());
    }

    #[test]
    fn parado() {
        let s = ler_status(&json!({"BackendState": "Stopped"}));
        assert!(!s.rodando && s.eu.is_none() && s.outros.is_empty());
        assert_eq!(s.json()["estado"], "Stopped");
    }

    #[test]
    fn faixa() {
        for ok in ["100.64.0.1", "100.127.255.254", "fd7a:115c:a1e0::5"] {
            assert!(ip_do_tailscale(ok.parse().unwrap()), "{ok}");
        }
        for nao in ["100.63.0.1", "100.128.0.1", "192.168.0.10", "127.0.0.1", "::1", "fd7a:115c:a1e1::5"] {
            assert!(!ip_do_tailscale(nao.parse().unwrap()), "{nao}");
        }
    }

    #[test]
    fn whois_lido() {
        assert_eq!(ler_whois(&json!({"UserProfile": {"LoginName": "a@b.c"}})).as_deref(), Some("a@b.c"));
        assert!(ler_whois(&json!({"UserProfile": {}})).is_none());
    }

    #[test]
    fn funnel_lido() {
        let v = json!({
            "TCP": {"443": {"HTTPS": true}},
            "Web": {"desktop.tail1234.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:47825"}}}},
            "AllowFunnel": {"desktop.tail1234.ts.net:443": true}
        });
        assert_eq!(ler_funnel(&v, 47825).as_deref(), Some("https://desktop.tail1234.ts.net"));
        assert!(ler_funnel(&v, 47824).is_none());
        let sem_funnel = json!({"Web": v["Web"].clone(), "AllowFunnel": {}});
        assert!(ler_funnel(&sem_funnel, 47825).is_none());
        let caminho = json!({
            "Web": {"pc.ts.net:8443": {"Handlers": {"/alexa/": {"Proxy": "http://localhost:47825/"}}}},
            "AllowFunnel": {"pc.ts.net:8443": true}
        });
        assert_eq!(ler_funnel(&caminho, 47825).as_deref(), Some("https://pc.ts.net:8443/alexa"));
    }
}
