//! Janelas abertas e uso do microfone no Windows, por chamada direta (F20.06).
//!
//! Lê só o título e o executável das janelas visíveis, e se algum programa está com o microfone aberto
//! agora (o mesmo registro que acende o ícone do microfone na barra de tarefas). Nada é gravado nem enviado.

use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM};
use windows::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};

/// Teto de janelas lidas por olhada.
const MAX_JANELAS: usize = 400;

fn exe_do_pid(pid: u32) -> Option<String> {
    unsafe {
        let processo = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut tamanho = buf.len() as u32;
        let r = QueryFullProcessImageNameW(processo, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut tamanho);
        let _ = CloseHandle(processo);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..tamanho as usize]))
    }
}

unsafe extern "system" fn cada_janela(janela: HWND, lista: LPARAM) -> BOOL {
    unsafe {
        let lista = &mut *(lista.0 as *mut Vec<(String, String)>);
        if lista.len() >= MAX_JANELAS {
            return BOOL(0);
        }
        if !IsWindowVisible(janela).as_bool() {
            return BOOL(1);
        }
        let tamanho = GetWindowTextLengthW(janela);
        if tamanho <= 0 {
            return BOOL(1);
        }
        let mut buf = vec![0u16; tamanho as usize + 1];
        let n = GetWindowTextW(janela, &mut buf);
        let titulo = String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string();
        if titulo.is_empty() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(janela, Some(&mut pid));
        let exe = if pid == 0 { String::new() } else { exe_do_pid(pid).unwrap_or_default() };
        lista.push((titulo, exe));
        BOOL(1)
    }
}

/// `(título, caminho do executável)` das janelas visíveis com título.
pub fn janelas() -> Vec<(String, String)> {
    let mut lista: Vec<(String, String)> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cada_janela), LPARAM(&mut lista as *mut Vec<(String, String)> as isize));
    }
    lista
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn abrir(raiz: HKEY, caminho: &str) -> Option<HKEY> {
    let c = wide(caminho);
    let mut chave = HKEY::default();
    let r = unsafe { RegOpenKeyExW(raiz, PCWSTR(c.as_ptr()), None, KEY_READ, &mut chave) };
    (r == ERROR_SUCCESS).then_some(chave)
}

fn qword(chave: HKEY, nome: &str) -> Option<u64> {
    let n = wide(nome);
    let mut valor = 0u64;
    let mut tamanho = std::mem::size_of::<u64>() as u32;
    let r = unsafe { RegQueryValueExW(chave, PCWSTR(n.as_ptr()), None, None, Some(&mut valor as *mut u64 as *mut u8), Some(&mut tamanho)) };
    (r == ERROR_SUCCESS && tamanho == 8).then_some(valor)
}

fn subchaves(chave: HKEY) -> Vec<String> {
    let mut nomes = vec![];
    for i in 0..512u32 {
        let mut buf = vec![0u16; 1024];
        let mut tamanho = buf.len() as u32;
        let r = unsafe { RegEnumKeyExW(chave, i, Some(PWSTR(buf.as_mut_ptr())), &mut tamanho, None, None, None, None) };
        if r != ERROR_SUCCESS {
            break;
        }
        nomes.push(String::from_utf16_lossy(&buf[..tamanho as usize]));
    }
    nomes
}

/// Algum programa está com o microfone aberto agora (início marcado e fim zerado). `None` se o
/// registro não pôde ser lido.
pub fn microfone_em_uso() -> Option<bool> {
    const RAIZ: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    let raiz = abrir(HKEY_CURRENT_USER, RAIZ)?;
    let em_uso = |chave: HKEY| qword(chave, "LastUsedTimeStart").is_some_and(|i| i > 0) && qword(chave, "LastUsedTimeStop") == Some(0);
    let mut algum = false;
    for nome in subchaves(raiz) {
        let Some(filha) = abrir(raiz, &nome) else { continue };
        if nome == "NonPackaged" {
            for programa in subchaves(filha) {
                if let Some(p) = abrir(filha, &programa) {
                    algum |= em_uso(p);
                    unsafe {
                        let _ = RegCloseKey(p);
                    }
                }
            }
        } else {
            algum |= em_uso(filha);
        }
        unsafe {
            let _ = RegCloseKey(filha);
        }
        if algum {
            break;
        }
    }
    unsafe {
        let _ = RegCloseKey(raiz);
    }
    Some(algum)
}
