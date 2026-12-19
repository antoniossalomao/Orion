//! Parte do Windows do modo jogo (F25.05): qual programa está em primeiro plano, se a janela cobre o
//! monitor inteiro, se um processo ainda vive e devolver ao sistema a memória que os processos do
//! próprio Orion não estão usando. Só lê nome de executável e retângulo de janela; nada de conteúdo.

use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT, STILL_ACTIVE};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, SetProcessWorkingSetSize, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

fn caminho(processo: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut tamanho = buf.len() as u32;
    // SAFETY: `buf` tem `tamanho` posições; a API escreve no máximo isso.
    unsafe { QueryFullProcessImageNameW(processo, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut tamanho) }.ok()?;
    Some(String::from_utf16_lossy(&buf[..tamanho as usize]))
}

/// Janela em primeiro plano: (pid, caminho do executável, cobre o monitor inteiro).
pub fn janela_em_foco() -> Option<(u32, String, bool)> {
    // SAFETY: chamadas de leitura sobre a janela em foco; o handle do processo é fechado abaixo.
    unsafe {
        let h = GetForegroundWindow();
        if h.0.is_null() {
            return None;
        }
        let mut classe = [0u16; 64];
        let n = GetClassNameW(h, &mut classe);
        let classe = String::from_utf16_lossy(&classe[..n.max(0) as usize]);
        // a área de trabalho também "cobre a tela"
        if classe == "Progman" || classe == "WorkerW" {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let processo = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let exe = caminho(processo);
        let _ = CloseHandle(processo);
        let mut janela = RECT::default();
        GetWindowRect(h, &mut janela).ok()?;
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let cheia = GetMonitorInfoW(monitor, &mut info).as_bool() && {
            let m = info.rcMonitor;
            janela.left <= m.left && janela.top <= m.top && janela.right >= m.right && janela.bottom >= m.bottom
        };
        Some((pid, exe?, cheia))
    }
}

/// O processo ainda está rodando.
pub fn vivo(pid: u32) -> bool {
    // SAFETY: consulta limitada; o handle é fechado logo depois.
    unsafe {
        let Ok(processo) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut codigo = 0u32;
        let ok = GetExitCodeProcess(processo, &mut codigo).is_ok();
        let _ = CloseHandle(processo);
        ok && codigo == STILL_ACTIVE.0 as u32
    }
}

/// Devolve ao sistema as páginas que cada processo não está usando (working set aparado). Só é chamado
/// para processos do próprio Orion. Devolve quantos aceitaram.
pub fn aparar(pids: &[u32]) -> usize {
    let mut n = 0;
    // SAFETY: o próprio processo usa o pseudo-handle; os outros abrem com o mínimo e fecham em seguida.
    unsafe {
        if SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX).is_ok() {
            n += 1;
        }
        let eu = std::process::id();
        for pid in pids.iter().copied().filter(|p| *p != eu) {
            if let Ok(processo) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                if SetProcessWorkingSetSize(processo, usize::MAX, usize::MAX).is_ok() {
                    n += 1;
                }
                let _ = CloseHandle(processo);
            }
        }
    }
    n
}
