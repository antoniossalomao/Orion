//! Parte do Windows da assinatura do quadro ([`super::quadro`]): copia a área da janela em uso direto para uma
//! miniatura de 64×36 (o GDI reduz, então só 9 KB passam pela memória, nunca o quadro inteiro) e acha as janelas
//! do próprio Orion para mascarar.
//!
//! As sobreposições do modo ao vivo pedem ao Windows para ficar fora de qualquer captura
//! (`WDA_EXCLUDEFROMCAPTURE`, Windows 10 2004 ou mais novo). Quando o Windows não aceitou, a janela continua
//! aparecendo na cópia da tela; então ela entra como máscara (REGRAS.md: o próprio Orion fica fora de alcance).

use super::quadro::{Assinatura, ALTURA, LARGURA};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::LazyLock;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HALFTONE, SRCCOPY,
};
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowDisplayAffinity, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, WDA_EXCLUDEFROMCAPTURE,
};

/// Janelas do Orion mascaradas, no máximo (a ilha, a bolinha, as marcas, a legenda e folga).
const MASCARAS_MAX: usize = 32;
/// Processos lembrados como "é ou não é do Orion" (teto do mapa; esvazia ao passar).
const PROCESSOS_MAX: usize = 256;

static E_DO_ORION: LazyLock<Mutex<HashMap<u32, bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// O processo é o Orion ou um filho dele (ilha, sobreposições: `orion*.exe`).
pub fn eh_do_orion(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    if let Some(v) = E_DO_ORION.lock().get(&pid) {
        return *v;
    }
    let v = super::orion_pid(pid);
    let mut m = E_DO_ORION.lock();
    if m.len() >= PROCESSOS_MAX {
        m.clear();
    }
    m.insert(pid, v);
    v
}

/// Esquece os processos lembrados (fim da sessão).
pub fn esquecer() {
    E_DO_ORION.lock().clear();
}

/// Roda `f` com a thread em pixels físicos, como a cópia da tela da memória da tela.
fn em_pixels_fisicos<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    // SAFETY: troca só o contexto de DPI desta thread e devolve o anterior.
    unsafe {
        let antes = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let r = f();
        if !antes.is_invalid() {
            SetThreadDpiAwarenessContext(antes);
        }
        r
    }
}

struct Juntar {
    area: [i32; 4],
    achadas: Vec<[i32; 4]>,
}

unsafe extern "system" fn juntar(h: HWND, l: LPARAM) -> windows::core::BOOL {
    // SAFETY: `l` é o `&mut Juntar` de `mascaras_do_orion`, vivo durante o EnumWindows.
    let j = unsafe { &mut *(l.0 as *mut Juntar) };
    if j.achadas.len() >= MASCARAS_MAX {
        return false.into();
    }
    // SAFETY: leituras sobre um handle que pode ter morrido (devolvem 0 ou erro).
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 || !eh_do_orion(pid) {
            return true.into();
        }
        // fora da captura de verdade: não aparece na cópia, não precisa de máscara
        let mut afinidade = 0u32;
        if GetWindowDisplayAffinity(h, &mut afinidade).is_ok() && afinidade == WDA_EXCLUDEFROMCAPTURE.0 {
            return true.into();
        }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_ok() && r.right > r.left && r.bottom > r.top {
            let a = j.area;
            if r.left < a[0] + a[2] && r.right > a[0] && r.top < a[1] + a[3] && r.bottom > a[1] {
                j.achadas.push([r.left, r.top, r.right - r.left, r.bottom - r.top]);
            }
        }
    }
    true.into()
}

/// Retângulos das janelas do Orion que aparecem na cópia da `area` (as que o Windows não deixou fora da
/// captura). Chame já em pixels físicos.
fn mascaras_do_orion(area: [i32; 4]) -> Vec<[i32; 4]> {
    let mut j = Juntar { area, achadas: vec![] };
    // SAFETY: o callback só escreve em `j`, que vive até o fim da chamada.
    unsafe {
        let _ = EnumWindows(Some(juntar), LPARAM(&mut j as *mut Juntar as isize));
    }
    j.achadas
}

/// Miniatura da área da tela (pixels físicos), com as janelas do Orion que aparecem nela mascaradas.
pub fn assinatura_da_area(area: [i32; 4]) -> Option<Assinatura> {
    em_pixels_fisicos(|| copiar(area))
}

/// Miniatura da janela, onde ela está agora na tela (cortada pela área de trabalho virtual).
pub fn assinatura_da_janela(hwnd: isize) -> Option<Assinatura> {
    em_pixels_fisicos(|| {
        let h = HWND(hwnd as *mut _);
        // SAFETY: leituras sobre o handle; falham se a janela morreu.
        unsafe {
            if IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() {
                return None;
            }
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).ok()?;
            let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let (vl, va) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            let (x, y) = (r.left.max(vx), r.top.max(vy));
            let (w, a) = (r.right.min(vx + vl) - x, r.bottom.min(vy + va) - y);
            copiar([x, y, w, a])
        }
    })
}

fn copiar(area: [i32; 4]) -> Option<Assinatura> {
    let [x, y, w, h] = area;
    if w <= 0 || h <= 0 {
        return None;
    }
    let (lm, am) = (LARGURA as i32, ALTURA as i32);
    // SAFETY: DCs e bitmap criados e soltos aqui; `pixels` tem o tamanho do bitmap pedido.
    let bgra = unsafe {
        let tela = GetDC(None);
        if tela.is_invalid() {
            return None;
        }
        let memoria = CreateCompatibleDC(Some(tela));
        let bitmap = CreateCompatibleBitmap(tela, lm, am);
        let antigo = SelectObject(memoria, bitmap.into());
        // HALFTONE faz a média dos pixels (sem ele, a redução pula linhas e perde a letra digitada)
        SetStretchBltMode(memoria, HALFTONE);
        let _ = SetBrushOrgEx(memoria, 0, 0, None);
        // CAPTUREBLT inclui as janelas em camadas (menus, dicas): sem ele, um menu aberto não mudaria a assinatura
        let copiou = StretchBlt(memoria, 0, 0, lm, am, Some(tela), x, y, w, h, SRCCOPY | CAPTUREBLT).as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: lm, biHeight: -am, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut pixels = vec![0u8; LARGURA * ALTURA * 4];
        let linhas = if copiou { GetDIBits(memoria, bitmap, 0, am as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) } else { 0 };
        SelectObject(memoria, antigo);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memoria);
        ReleaseDC(None, tela);
        if linhas != am {
            return None;
        }
        pixels
    };
    Assinatura::de_bgra(&bgra, LARGURA, ALTURA, area, &mascaras_do_orion(area))
}

/// A janela em primeiro plano, para o vigia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foco {
    pub hwnd: isize,
    pub pid: u32,
    pub titulo: String,
    pub classe: String,
}

pub fn em_foco() -> Option<Foco> {
    // SAFETY: leituras da janela em primeiro plano; os buffers têm o tamanho informado.
    unsafe {
        let h = GetForegroundWindow();
        if h.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let (mut t, mut c) = ([0u16; 256], [0u16; 128]);
        let nt = GetWindowTextW(h, &mut t);
        let nc = GetClassNameW(h, &mut c);
        Some(Foco { hwnd: h.0 as isize, pid, titulo: String::from_utf16_lossy(&t[..nt.max(0) as usize]), classe: String::from_utf16_lossy(&c[..nc.max(0) as usize]) })
    }
}
