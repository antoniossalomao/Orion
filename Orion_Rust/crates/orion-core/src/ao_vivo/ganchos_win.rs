//! Ganchos do Windows enquanto a sessão ao vivo está aberta, numa thread própria com o laço de mensagens que
//! eles exigem. Ligam com a sessão e caem com ela.
//!
//! - **Entrada sua** (F28.04): ganchos de baixo nível do mouse e do teclado. O que o Windows marca como
//!   injetado (o clique por posição do próprio Orion, a tecla de `focar`) é ignorado, então o freio só puxa
//!   com a sua mão. O gancho não guarda nem repassa o que foi digitado: só "houve tecla" e se foi Esc.
//! - **Mudança da janela** (F28.03): `SetWinEventHook` fora do processo conta os avisos de cada programa
//!   (criou, mudou o nome, o valor, a seleção). Depois de agir, o Orion espera o primeiro aviso e um respiro
//!   curto, em vez dos 400 ms fixos do chat.

use parking_lot::{Condvar, Mutex};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

/// O que a sua mão fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entrada {
    Mouse { x: i32, y: i32 },
    Clique { x: i32, y: i32 },
    Tecla,
    Esc,
}

/// Avisos de mudança do Windows: de 0x8000 (objeto criado) a 0x8015 (conteúdo rolou).
const EVENTO_MIN: u32 = 0x8000;
const EVENTO_MAX: u32 = 0x8015;
const LLMHF_INJECTED: u32 = 0x1;
const LLKHF_INJECTED: u32 = 0x10;
const VK_ESCAPE: u32 = 0x1B;

static ENTRADA: Mutex<Option<Sender<Entrada>>> = Mutex::new(None);

struct Mudancas {
    por_pid: Mutex<HashMap<u32, (u64, Instant)>>,
    sinal: Condvar,
}

static MUDANCAS: LazyLock<Mudancas> = LazyLock::new(|| Mudancas { por_pid: Mutex::new(HashMap::new()), sinal: Condvar::new() });

unsafe extern "system" fn mouse(codigo: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if codigo >= 0 {
        // SAFETY: com código >= 0, `l` aponta para o MSLLHOOKSTRUCT desta mensagem.
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        if m.flags & LLMHF_INJECTED == 0 {
            let (x, y) = (m.pt.x, m.pt.y);
            let e = match w.0 as u32 {
                WM_MOUSEMOVE => Some(Entrada::Mouse { x, y }),
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL => Some(Entrada::Clique { x, y }),
                _ => None,
            };
            if let (Some(e), Some(tx)) = (e, ENTRADA.lock().as_ref()) {
                let _ = tx.send(e);
            }
        }
    }
    // SAFETY: repassa ao próximo gancho, sempre (nunca engole a sua entrada).
    unsafe { CallNextHookEx(None, codigo, w, l) }
}

unsafe extern "system" fn teclado(codigo: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if codigo >= 0 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: com código >= 0, `l` aponta para o KBDLLHOOKSTRUCT desta mensagem.
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.flags.0 & LLKHF_INJECTED == 0 {
            let e = if k.vkCode == VK_ESCAPE { Entrada::Esc } else { Entrada::Tecla };
            if let Some(tx) = ENTRADA.lock().as_ref() {
                let _ = tx.send(e);
            }
        }
    }
    // SAFETY: idem `mouse`.
    unsafe { CallNextHookEx(None, codigo, w, l) }
}

unsafe extern "system" fn mudou(_: HWINEVENTHOOK, _evento: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    let mut pid = 0u32;
    // SAFETY: leitura sobre o handle do aviso; 0 se ele já morreu.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == 0 {
        return;
    }
    let mut m = MUDANCAS.por_pid.lock();
    let e = m.entry(pid).or_insert((0, Instant::now()));
    e.0 += 1;
    e.1 = Instant::now();
    // não deixa o mapa crescer com processos que já fecharam
    if m.len() > 512 {
        m.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(60));
    }
    MUDANCAS.sinal.notify_all();
}

/// Ganchos ligados; soltar desliga (o laço recebe WM_QUIT e solta os três).
pub struct Ganchos {
    thread: u32,
    fim: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Ganchos {
    fn drop(&mut self) {
        *ENTRADA.lock() = None;
        // SAFETY: a mensagem não leva ponteiro; a thread pode já ter saído (falha ignorada).
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(f) = self.fim.take() {
            let _ = f.join();
        }
    }
}

/// O processo dono da janela sob o ponto: o Orion e as janelas filhas dele (ilha, sobreposições) não freiam,
/// para você poder clicar em Pausar ou Aprovar.
pub fn programa_no_ponto(x: i32, y: i32) -> Option<u32> {
    // SAFETY: leituras de janela sob um ponto.
    unsafe {
        let h = WindowFromPoint(POINT { x, y });
        if h.0.is_null() {
            return None;
        }
        let raiz = GetAncestor(h, GA_ROOT);
        let mut pid = 0u32;
        GetWindowThreadProcessId(if raiz.0.is_null() { h } else { raiz }, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}

/// O processo dono da janela em primeiro plano (para onde vão as teclas).
pub fn programa_em_foco() -> Option<u32> {
    // SAFETY: leitura da janela em primeiro plano e do processo dono.
    unsafe {
        let h = GetForegroundWindow();
        if h.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}

/// Liga os ganchos. `ao_tocar` recebe cada entrada sua, fora do gancho (numa thread própria), para o gancho
/// nunca atrasar o seu mouse.
pub fn ligar(ao_tocar: Arc<dyn Fn(Entrada) + Send + Sync>) -> Result<Ganchos, String> {
    let (tx, rx) = channel::<Entrada>();
    *ENTRADA.lock() = Some(tx);
    std::thread::Builder::new()
        .name("orion-ao-vivo-entrada".into())
        .spawn(move || {
            for e in rx {
                ao_tocar(e);
            }
        })
        .map_err(|e| e.to_string())?;
    let (pronto_tx, pronto_rx) = channel::<Result<u32, String>>();
    let fim = std::thread::Builder::new()
        .name("orion-ao-vivo-ganchos".into())
        .spawn(move || {
            // SAFETY: os ganchos são instalados e soltos nesta mesma thread, que roda o laço de mensagens.
            unsafe {
                let id = GetCurrentThreadId();
                let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
                let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(teclado), None, 0);
                let ev = SetWinEventHook(EVENTO_MIN, EVENTO_MAX, None, Some(mudou), 0, 0, 0);
                let (m, k) = match (m, k) {
                    (Ok(m), Ok(k)) => (m, k),
                    (m, k) => {
                        if let Ok(m) = m {
                            let _ = UnhookWindowsHookEx(m);
                        }
                        if let Ok(k) = k {
                            let _ = UnhookWindowsHookEx(k);
                        }
                        if !ev.is_invalid() {
                            let _ = UnhookWinEvent(ev);
                        }
                        let _ = pronto_tx.send(Err("o Windows não aceitou os ganchos de mouse e teclado".into()));
                        return;
                    }
                };
                let _ = pronto_tx.send(Ok(id));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
                let _ = UnhookWindowsHookEx(m);
                let _ = UnhookWindowsHookEx(k);
                if !ev.is_invalid() {
                    let _ = UnhookWinEvent(ev);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    match pronto_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(thread)) => Ok(Ganchos { thread, fim: Some(fim) }),
        Ok(Err(e)) => {
            *ENTRADA.lock() = None;
            Err(e)
        }
        Err(_) => {
            *ENTRADA.lock() = None;
            Err("os ganchos de mouse e teclado não responderam".into())
        }
    }
}

/// Quantos avisos o programa já mandou (marque antes de agir).
pub fn marca(pid: u32) -> u64 {
    MUDANCAS.por_pid.lock().get(&pid).map(|(n, _)| *n).unwrap_or(0)
}

/// Espera o programa avisar que mudou depois de `antes` e ficar `respiro` sem mudar, até `max`. Devolve
/// `true` se houve aviso (sem aviso, a janela relida é a mesma de antes, e tudo bem).
pub fn esperar_mudanca(pid: u32, antes: u64, respiro: Duration, max: Duration) -> bool {
    let limite = Instant::now() + max;
    let mut m = MUDANCAS.por_pid.lock();
    let mut viu = false;
    loop {
        let (n, ultimo) = m.get(&pid).copied().unwrap_or((0, Instant::now()));
        if n > antes {
            viu = true;
            if ultimo.elapsed() >= respiro {
                return true;
            }
        }
        let agora = Instant::now();
        if agora >= limite {
            return viu;
        }
        let ate = if viu { (ultimo + respiro).min(limite) } else { limite };
        MUDANCAS.sinal.wait_for(&mut m, ate.saturating_duration_since(agora).max(Duration::from_millis(5)));
    }
}

/// Como [`esperar_mudanca`], mas desiste em `ate`, para quem olha a tela entre uma espera e outra (F28: assentar
/// pela assinatura do quadro). Devolve (houve aviso depois de `antes`, o aviso já ficou `respiro` sem mudar).
pub fn esperar_aviso(pid: u32, antes: u64, respiro: Duration, ate: Duration) -> (bool, bool) {
    let limite = Instant::now() + ate;
    let mut m = MUDANCAS.por_pid.lock();
    loop {
        let (n, ultimo) = m.get(&pid).copied().unwrap_or((0, Instant::now()));
        let viu = n > antes;
        if viu && ultimo.elapsed() >= respiro {
            return (true, true);
        }
        let agora = Instant::now();
        if agora >= limite {
            return (viu, false);
        }
        let ate = if viu { (ultimo + respiro).min(limite) } else { limite };
        MUDANCAS.sinal.wait_for(&mut m, ate.saturating_duration_since(agora).max(Duration::from_millis(2)));
    }
}
