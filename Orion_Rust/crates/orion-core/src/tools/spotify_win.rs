//! Parte do Windows de `spotify` (F25.04): acha a janela principal do Spotify do computador pelo
//! executável do processo, lê o título (o Spotify põe "Artista - Música" enquanto toca) e manda
//! `WM_APPCOMMAND` só para essa janela, sem passar pela tecla de mídia global, que iria para
//! qualquer player aberto. Nada aqui recebe texto do modelo.

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_APPCOMMAND};

/// Códigos `APPCOMMAND_*` que o Spotify atende na janela principal.
pub const TOCAR_PAUSAR: u32 = 14;
pub const PROXIMA: u32 = 11;
pub const ANTERIOR: u32 = 12;

/// Executável do processo dono da janela, só o nome do arquivo e em minúsculas.
pub fn exe_da_janela(h: HWND) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: `h` veio do EnumWindows e `pid` é uma variável local válida.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    exe_do_processo(pid)
}

/// Caminho completo do executável de um processo (`None` se ele não abre para consulta).
pub fn caminho_do_processo(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: só consulta limitada; o handle é fechado logo abaixo.
    let processo = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut tamanho = buf.len() as u32;
    // SAFETY: `buf` tem `tamanho` posições; a API escreve no máximo isso.
    let ok = unsafe { QueryFullProcessImageNameW(processo, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut tamanho) }.is_ok();
    // SAFETY: handle aberto acima, fechado uma vez.
    let _ = unsafe { CloseHandle(processo) };
    ok.then(|| String::from_utf16_lossy(&buf[..tamanho as usize]))
}

fn exe_do_processo(pid: u32) -> Option<String> {
    let caminho = caminho_do_processo(pid)?;
    Some(caminho.rsplit(['\\', '/']).next().unwrap_or(&caminho).to_lowercase())
}

fn texto_da_janela(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: o buffer é local e a API respeita o tamanho do slice.
    let n = unsafe { GetWindowTextW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn classe_da_janela(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: idem.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

struct Busca {
    achada: Option<(HWND, String)>,
}

unsafe extern "system" fn visitar(h: HWND, dados: LPARAM) -> BOOL {
    // SAFETY: `dados` é o ponteiro para `Busca` passado por `janela_principal`, vivo durante a enumeração.
    let busca = unsafe { &mut *(dados.0 as *mut Busca) };
    // a janela principal do Spotify é do CEF (Chrome_WidgetWin_*) e tem título; as auxiliares não têm
    if classe_da_janela(h).starts_with("Chrome_WidgetWin") {
        let titulo = texto_da_janela(h);
        if !titulo.trim().is_empty() && exe_da_janela(h).as_deref() == Some("spotify.exe") {
            busca.achada = Some((h, titulo));
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Janela principal do Spotify e o título atual; `None` se o app não está aberto.
pub fn janela_principal() -> Option<(HWND, String)> {
    let mut busca = Busca { achada: None };
    // SAFETY: o callback só usa `busca` enquanto EnumWindows roda; parar cedo devolve erro, que é ignorado.
    let _ = unsafe { EnumWindows(Some(visitar), LPARAM(&mut busca as *mut Busca as isize)) };
    busca.achada
}

/// Manda um `APPCOMMAND` à janela do Spotify, com prazo de 2 s se o app estiver travado.
pub fn comando(h: HWND, app: u32) -> bool {
    let mut resultado = 0usize;
    // SAFETY: `h` é uma janela de outro processo; SendMessageTimeout não bloqueia além do prazo.
    let r = unsafe { SendMessageTimeoutW(h, WM_APPCOMMAND, WPARAM(h.0 as usize), LPARAM((app as isize) << 16), SMTO_ABORTIFHUNG, 2000, Some(&mut resultado)) };
    r.0 != 0
}
