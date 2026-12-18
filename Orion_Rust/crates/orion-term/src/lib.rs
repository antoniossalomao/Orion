//! Terminal ao vivo do painel do chat (F11.02): um shell de verdade dentro de um pseudo-console.
//!
//! No Windows o pseudo-console é o ConPTY (`CreatePseudoConsole`, via `portable-pty`) e o shell é o
//! PowerShell; nos outros sistemas, um pty comum com o `$SHELL` (só para desenvolvimento e testes).
//!
//! Este crate não decide quem pode abrir: só guarda as sessões. A regra fica na rota do servidor
//! (REGRAS.md: terminal ao vivo é você digitando; o Orion não escreve nele). Aqui só entra o que a janela
//! manda, e nada daqui é ferramenta do modelo.
use parking_lot::{Condvar, Mutex};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Sessões abertas ao mesmo tempo, no máximo.
pub const MAX_SESSOES: usize = 4;
/// Saída guardada sem leitura (o que passar disso descarta o mais antigo).
pub const MAX_PENDENTE: usize = 1 << 20;
/// Bytes devolvidos por leitura.
pub const MAX_LEITURA: usize = 64 * 1024;
/// Bytes aceitos por escrita (uma colagem grande cabe; um arquivo inteiro não).
pub const MAX_ESCRITA: usize = 64 * 1024;

/// Colunas e linhas aceitas (o painel nunca pede menos nem mais que isso).
pub fn tamanho(cols: u16, rows: u16) -> (u16, u16) {
    (cols.clamp(20, 500), rows.clamp(5, 200))
}

/// O que abrir: programa, argumentos, pasta, ambiente (já limpo por quem chama) e tamanho.
#[derive(Debug, Clone)]
pub struct Opcoes {
    pub programa: PathBuf,
    pub args: Vec<String>,
    pub pasta: PathBuf,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

impl Opcoes {
    /// Shell padrão: PowerShell do Windows pelo caminho do sistema (nunca pelo `PATH`, que poderia achar um
    /// `powershell.exe` na pasta do projeto); fora do Windows, o `$SHELL` ou `/bin/sh`.
    pub fn shell(pasta: PathBuf, env: Vec<(String, String)>, cols: u16, rows: u16) -> Self {
        let (programa, args) = shell_padrao();
        let (cols, rows) = tamanho(cols, rows);
        Self { programa, args, pasta, env, cols, rows }
    }
}

#[cfg(windows)]
fn shell_padrao() -> (PathBuf, Vec<String>) {
    let raiz = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    (raiz.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"), vec!["-NoLogo".into()])
}

#[cfg(not(windows))]
fn shell_padrao() -> (PathBuf, Vec<String>) {
    let shell = std::env::var_os("SHELL").map(PathBuf::from).filter(|p| p.is_absolute() && p.exists()).unwrap_or_else(|| PathBuf::from("/bin/sh"));
    (shell, vec![])
}

/// Resultado de uma leitura: os bytes novos e, quando o shell já saiu e não sobrou nada, o fim.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Leitura {
    pub dados: Vec<u8>,
    /// `Some(código)` quando o shell terminou e toda a saída já foi entregue; a sessão some em seguida.
    pub fim: Option<i64>,
}

#[derive(Default)]
struct Saida {
    buf: VecDeque<u8>,
    /// O leitor do pseudo-console chegou ao fim (ou falhou).
    eof: bool,
    /// Código de saída do shell, quando ele terminou.
    codigo: Option<i64>,
}

struct Sessao {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    saida: Arc<(Mutex<Saida>, Condvar)>,
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let _ = self.killer.lock().kill();
    }
}

/// Sessões abertas, por id. Uma instância por processo (o servidor guarda a dele).
#[derive(Default)]
pub struct Terminais {
    sessoes: Mutex<HashMap<String, Arc<Sessao>>>,
    proximo: AtomicU64,
}

impl Terminais {
    pub fn new() -> Self {
        Self::default()
    }

    /// Quantas estão abertas agora.
    pub fn abertos(&self) -> usize {
        self.sessoes.lock().len()
    }

    /// Abre o shell num pseudo-console novo e devolve o id da sessão.
    pub fn abrir(&self, o: Opcoes) -> Result<String, String> {
        if self.abertos() >= MAX_SESSOES {
            return Err(format!("Já há {MAX_SESSOES} terminais abertos: feche um antes."));
        }
        if !o.pasta.is_dir() {
            return Err("A pasta do terminal não existe.".into());
        }
        let (cols, rows) = tamanho(o.cols, o.rows);
        let par = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(|e| format!("Não consegui criar o pseudo-console: {e}"))?;
        let mut cmd = CommandBuilder::new(&o.programa);
        cmd.args(&o.args);
        cmd.cwd(&o.pasta);
        // ambiente só o que quem chamou passou (sem `ORION_*` nem segredos)
        cmd.env_clear();
        for (k, v) in &o.env {
            cmd.env(k, v);
        }
        if cfg!(not(windows)) {
            cmd.env("TERM", "xterm-256color");
        }
        let mut child = par.slave.spawn_command(cmd).map_err(|e| format!("Não consegui abrir o shell: {e}"))?;
        // o lado escravo fica só com o filho: sem isso o leitor nunca vê o fim
        drop(par.slave);
        let reader = par.master.try_clone_reader().map_err(|e| e.to_string());
        let writer = par.master.take_writer().map_err(|e| e.to_string());
        let (mut reader, writer) = match (reader, writer) {
            (Ok(r), Ok(w)) => (r, w),
            (Err(e), _) | (_, Err(e)) => {
                let _ = child.kill();
                return Err(format!("Não consegui ligar o pseudo-console: {e}"));
            }
        };
        let killer = child.clone_killer();
        let saida: Arc<(Mutex<Saida>, Condvar)> = Default::default();
        let s_ler = saida.clone();
        std::thread::Builder::new()
            .name("orion-term-ler".into())
            .spawn(move || {
                let mut b = [0u8; 8192];
                loop {
                    match reader.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let (m, cv) = &*s_ler;
                            let mut g = m.lock();
                            g.buf.extend(&b[..n]);
                            let sobra = g.buf.len().saturating_sub(MAX_PENDENTE);
                            g.buf.drain(..sobra);
                            cv.notify_all();
                        }
                    }
                }
                let (m, cv) = &*s_ler;
                m.lock().eof = true;
                cv.notify_all();
            })
            .map_err(|e| e.to_string())?;
        let s_esperar = saida.clone();
        std::thread::Builder::new()
            .name("orion-term-esperar".into())
            .spawn(move || {
                let codigo = child.wait().map(|s| s.exit_code() as i64).unwrap_or(-1);
                let (m, cv) = &*s_esperar;
                m.lock().codigo = Some(codigo);
                cv.notify_all();
            })
            .map_err(|e| e.to_string())?;
        let id = format!("t{}", self.proximo.fetch_add(1, Ordering::Relaxed) + 1);
        let sessao = Arc::new(Sessao { master: Mutex::new(par.master), writer: Mutex::new(writer), killer: Mutex::new(killer), saida });
        // confere de novo sob a trava: dois pedidos ao mesmo tempo passavam do máximo
        let mut sessoes = self.sessoes.lock();
        if sessoes.len() >= MAX_SESSOES {
            drop(sessoes);
            drop(sessao); // o Drop mata o shell que acabou de abrir
            return Err(format!("Já há {MAX_SESSOES} terminais abertos: feche um antes."));
        }
        sessoes.insert(id.clone(), sessao);
        Ok(id)
    }

    fn sessao(&self, id: &str) -> Result<Arc<Sessao>, String> {
        self.sessoes.lock().get(id).cloned().ok_or_else(|| "Este terminal já foi fechado.".to_string())
    }

    /// Manda bytes ao shell, como se fossem digitados.
    pub fn escrever(&self, id: &str, dados: &[u8]) -> Result<(), String> {
        if dados.len() > MAX_ESCRITA {
            return Err("Texto grande demais para colar no terminal.".into());
        }
        let s = self.sessao(id)?;
        let mut w = s.writer.lock();
        w.write_all(dados).and_then(|()| w.flush()).map_err(|_| "O terminal não aceitou a entrada (o shell saiu?).".to_string())
    }

    /// Ajusta colunas e linhas do pseudo-console (`ResizePseudoConsole` no Windows).
    pub fn redimensionar(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let (cols, rows) = tamanho(cols, rows);
        let s = self.sessao(id)?;
        let m = s.master.lock();
        m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(|e| e.to_string())
    }

    /// Espera até `espera` por saída nova. Quando o shell saiu e não sobrou nada, devolve o fim e fecha a
    /// sessão.
    pub fn ler(&self, id: &str, espera: Duration) -> Result<Leitura, String> {
        let s = self.sessao(id)?;
        let limite = Instant::now() + espera;
        let (m, cv) = &*s.saida;
        let mut g = m.lock();
        // no Windows o leitor do ConPTY só acaba quando o pseudo-console fecha; o código de saída basta
        while g.buf.is_empty() && !g.eof && g.codigo.is_none() {
            if cv.wait_until(&mut g, limite).timed_out() {
                break;
            }
        }
        // shell saiu: dá um instante para a última saída chegar antes de declarar o fim
        if g.buf.is_empty() && g.codigo.is_some() && !g.eof {
            let _ = cv.wait_for(&mut g, Duration::from_millis(150));
        }
        // o leitor viu o fim antes de o shell ser recolhido: espera o código chegar
        let ate = Instant::now() + Duration::from_millis(1000);
        while g.buf.is_empty() && g.eof && g.codigo.is_none() {
            if cv.wait_until(&mut g, ate).timed_out() {
                break;
            }
        }
        let n = g.buf.len().min(MAX_LEITURA);
        let dados: Vec<u8> = g.buf.drain(..n).collect();
        let fim = if dados.is_empty() && (g.codigo.is_some() || g.eof) { Some(g.codigo.unwrap_or(-1)) } else { None };
        drop(g);
        if fim.is_some() {
            self.sessoes.lock().remove(id);
        }
        Ok(Leitura { dados, fim })
    }

    /// Fecha a sessão (mata o shell e o pseudo-console). `false` se ela já não existia.
    pub fn fechar(&self, id: &str) -> bool {
        self.sessoes.lock().remove(id).is_some()
    }

    /// Fecha todas (pânico, janela fechada, autorização revogada). Devolve quantas fechou.
    pub fn fechar_todos(&self) -> usize {
        let todas: Vec<_> = self.sessoes.lock().drain().collect();
        todas.len()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn abrir_sh(t: &Terminais) -> String {
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string()), ("PS1".to_string(), "$ ".to_string())];
        let o = Opcoes { programa: "/bin/sh".into(), args: vec![], pasta: std::env::temp_dir(), env, cols: 80, rows: 24 };
        t.abrir(o).unwrap()
    }

    fn ler_ate(t: &Terminais, id: &str, alvo: &str) -> (String, Option<i64>) {
        let mut tudo = String::new();
        let fim_em = Instant::now() + Duration::from_secs(10);
        while Instant::now() < fim_em {
            let l = t.ler(id, Duration::from_millis(200)).unwrap();
            tudo.push_str(&String::from_utf8_lossy(&l.dados));
            if l.fim.is_some() || tudo.contains(alvo) {
                return (tudo, l.fim);
            }
        }
        (tudo, None)
    }

    #[test]
    fn roda_o_que_foi_digitado_e_devolve_a_saida() {
        let t = Terminais::new();
        let id = abrir_sh(&t);
        t.escrever(&id, b"echo ORION_$((40+2))\r").unwrap();
        let (saida, _) = ler_ate(&t, &id, "ORION_42");
        assert!(saida.contains("ORION_42"), "saída: {saida:?}");
        assert!(t.fechar(&id));
        assert!(!t.fechar(&id), "fechar de novo não acha nada");
        assert!(t.escrever(&id, b"x").is_err());
    }

    #[test]
    fn shell_que_sai_entrega_o_codigo_e_some() {
        let t = Terminais::new();
        let id = abrir_sh(&t);
        t.escrever(&id, b"exit 3\r").unwrap();
        let mut fim = None;
        let ate = Instant::now() + Duration::from_secs(10);
        while fim.is_none() && Instant::now() < ate {
            fim = t.ler(&id, Duration::from_millis(200)).unwrap().fim;
        }
        assert_eq!(fim, Some(3));
        assert_eq!(t.abertos(), 0);
    }

    #[test]
    fn ambiente_e_so_o_que_foi_passado() {
        std::env::set_var("ORION_SEGREDO_TESTE", "vazou");
        let t = Terminais::new();
        let id = abrir_sh(&t);
        t.escrever(&id, b"echo [${ORION_SEGREDO_TESTE:-limpo}]\r").unwrap();
        let (saida, _) = ler_ate(&t, &id, "[limpo]");
        assert!(saida.contains("[limpo]") && !saida.contains("[vazou]"), "saída: {saida:?}");
        t.fechar_todos();
    }

    #[test]
    fn redimensiona_e_respeita_o_limite_de_sessoes() {
        let t = Terminais::new();
        let ids: Vec<String> = (0..MAX_SESSOES).map(|_| abrir_sh(&t)).collect();
        assert!(t.redimensionar(&ids[0], 100, 30).is_ok());
        let o = Opcoes { programa: "/bin/sh".into(), args: vec![], pasta: std::env::temp_dir(), env: vec![], cols: 80, rows: 24 };
        assert!(t.abrir(o).is_err(), "passa do máximo");
        assert_eq!(t.fechar_todos(), MAX_SESSOES);
        assert_eq!(t.abertos(), 0);
    }

    #[test]
    fn pasta_que_nao_existe_e_recusada_e_tamanho_fica_no_limite() {
        let t = Terminais::new();
        let o = Opcoes { programa: "/bin/sh".into(), args: vec![], pasta: "/nao/existe/orion".into(), env: vec![], cols: 80, rows: 24 };
        assert!(t.abrir(o).is_err());
        assert_eq!(tamanho(1, 1), (20, 5));
        assert_eq!(tamanho(9999, 9999), (500, 200));
        assert!(t.escrever("t1", &vec![b'a'; MAX_ESCRITA + 1]).is_err());
    }
}
