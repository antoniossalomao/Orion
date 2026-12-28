//! Janela principal no Windows (F01.25, F01.05, F01.10): cor de fundo, borda, cantos, Mica e Acrylic pelo DWM.
//!
//! Sem dependências extras: chamadas diretas às DLLs do sistema, como o resto do crate. Tudo aqui é
//! estética e foco; nada lê ou envia dados. Efeitos que a versão do Windows não conhece falham em
//! silêncio (o `HRESULT` volta e o resultado diz o que pegou).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn GetWindow(hwnd: isize, cmd: u32) -> isize;
    fn SetClassLongPtrW(hwnd: isize, index: i32, value: isize) -> usize;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn GetForegroundWindow() -> isize;
    fn GetClassNameW(hwnd: isize, class: *mut u16, capacity: i32) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut windows_sys::Win32::Foundation::RECT) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> isize;
    fn CreatePolygonRgn(points: *const windows_sys::Win32::Foundation::POINT, count: i32, mode: i32) -> isize;
    fn DeleteObject(object: isize) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
}

#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

const GW_OWNER: u32 = 4;
const GCLP_HBRBACKGROUND: i32 = -10;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const WS_EX_TRANSPARENT: isize = 0x0000_0020;
const WS_EX_LAYERED: isize = 0x0008_0000;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMWCP_ROUND: u32 = 2;
const DWMSBT_NONE: u32 = 1;
const DWMSBT_MAINWINDOW: u32 = 2;
/// Acrylic do sistema (o "transient window" do DWM, o mesmo dos menus do Windows 11).
const DWMSBT_TRANSIENTWINDOW: u32 = 3;
const ASFW_ANY: u32 = 0xFFFF_FFFF;

struct Busca {
    pid: u32,
    visivel: Option<isize>,
    qualquer: Option<isize>,
}

unsafe extern "system" fn ao_achar(hwnd: isize, lparam: isize) -> i32 {
    let busca = &mut *(lparam as *mut Busca);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    // Só janelas de topo (sem dono) deste processo.
    if pid == busca.pid && GetWindow(hwnd, GW_OWNER) == 0 {
        busca.qualquer.get_or_insert(hwnd);
        if IsWindowVisible(hwnd) != 0 {
            busca.visivel = Some(hwnd);
            return 0;
        }
    }
    1
}

/// A janela de topo deste processo (prefere a visível). Serve de qualquer thread.
pub fn main_window() -> Option<isize> {
    let main = MAIN_WINDOW.load(Ordering::Relaxed);
    if main != 0 { return Some(main); }
    let mut busca = Busca { pid: unsafe { GetCurrentProcessId() }, visivel: None, qualquer: None };
    unsafe { EnumWindows(ao_achar, &mut busca as *mut Busca as isize) };
    busca.visivel.or(busca.qualquer)
}

static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Guarda o HWND da janela principal: a ilha não pode virar alvo do Mica ou do Face ID.
pub fn set_main_window(hwnd: isize) { MAIN_WINDOW.store(hwnd, Ordering::Relaxed); }

/// Só distingue o shell do Windows de um aplicativo; sem títulos, captura ou armazenamento.
/// (REGRAS.md: ponte de desktop só abre e cola o que você aprovou.)
pub fn desktop_focused() -> Option<bool> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd == 0 { return None; }
    let mut class = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if len <= 0 { return None; }
    let class = String::from_utf16_lossy(&class[..len as usize]);
    Some(matches!(class.as_str(), "Progman" | "WorkerW"))
}

pub fn window_focused(hwnd: isize) -> bool { unsafe { GetForegroundWindow() == hwnd } }

/// Barra de voz e legendas por cima da tela (F15.07, F15.08): fora do Alt+Tab e da barra de tarefas e sem
/// roubar o foco de quem você está usando. Com `click_through`, o mouse passa direto para a janela de baixo.
pub fn style_overlay_window(hwnd: isize, click_through: bool) {
    unsafe {
        let original = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut style = (original | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
        if click_through {
            style |= WS_EX_TRANSPARENT | WS_EX_LAYERED;
        }
        if style != original {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
            SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}

/// `WDA_EXCLUDEFROMCAPTURE` (Windows 10 2004 ou mais novo) e `WDA_NONE`.
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const WDA_NONE: u32 = 0;

/// Tira a janela de qualquer captura de tela (F28: a bolinha, as marcas, a legenda e a ilha do modo ao vivo não
/// entram na foto que o próprio Orion tira, nem em print ou compartilhamento de tela) ou devolve ao normal.
/// Só vale para janela deste processo. `false` se o Windows não aceitou (versão antiga): aí o Orion mascara
/// essas janelas na leitura da tela (`orion_core::ao_vivo::quadro_win`).
pub fn exclude_from_capture(hwnd: isize, on: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0 }
}

/// Deixa uma sobreposição receber teclado (F28.14: o campo do pedido na bolinha) ou volta a não roubar o foco.
/// Só chamada com um clique seu no campo, então trazer a janela para a frente é o que você pediu.
pub fn overlay_keyboard(hwnd: isize, on: bool) {
    unsafe {
        let original = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let style = if on { original & !WS_EX_NOACTIVATE } else { original | WS_EX_NOACTIVATE };
        if style != original {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
        }
        if on {
            SetForegroundWindow(hwnd);
        }
    }
}

/// Recorta inclusive no renderizador CPU e centraliza no monitor atual, sem roubar o foco.
/// Coordenadas físicas preservam monitores à esquerda e escalas diferentes do Windows.
pub fn style_island_window(hwnd: isize, radius: i32, shoulder: i32, interactive: bool) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        // Cápsula passiva não rouba foco nem entra no Alt+Tab; ao chamar, volta a receber teclado.
        let original = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let style = (original | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
        let style = if interactive { style & !WS_EX_NOACTIVATE } else { style | WS_EX_NOACTIVATE };
        if style != original { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style); }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 { return; }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        // Fundo da classe em preto, a cor da ilha: o que a superfície do WebView não cobre nas bordas da
        // região (ombros e cantos) aparecia branco, o pincel padrão da classe (mesma faixa branca da janela principal).
        static PINCEL: std::sync::Once = std::sync::Once::new();
        PINCEL.call_once(|| {
            let pincel = CreateSolidBrush(0);
            if pincel != 0 {
                SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, pincel);
            }
        });
        let region = island_region(width, height, radius as f32 * dpi, shoulder as f32 * dpi);
        // O Windows assume a região só quando SetWindowRgn dá certo.
        if region != 0 && SetWindowRgn(hwnd, region, 1) == 0 { DeleteObject(region); }
        let monitor = MonitorFromWindow(hwnd as _, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let work = info.rcWork;
            let x = work.left + ((work.right - work.left - width) / 2).max(0);
            // Colada na borda superior do monitor: os ombros côncavos fundem a ilha à tela.
            let y = info.rcMonitor.top;
            let flags = SWP_NOSIZE | SWP_NOACTIVATE | if style != original { SWP_FRAMECHANGED } else { 0 };
            SetWindowPos(hwnd, -1, x, y, 0, 0, flags);
        }
        atributo(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
        atributo(hwnd, DWMWA_BORDER_COLOR, 0xFFFF_FFFE);
    }
}

/// Região da ilha: topo reto, ombros côncavos nas pontas e cantos de baixo arredondados.
/// A região só recorta; o desenho suave (com alfa) é do app.
unsafe fn island_region(width: i32, height: i32, radius: f32, shoulder: f32) -> isize {
    use windows_sys::Win32::Foundation::POINT;
    let (w, h) = (width as f32, height as f32);
    let radius = radius.min(h / 2.0).max(0.0);
    let mut pts: Vec<(f32, f32)> = vec![(0.0, 0.0), (w, 0.0)];
    let steps = 16;
    let arc = |pts: &mut Vec<(f32, f32)>, cx: f32, cy: f32, r: f32, from: f32, to: f32| {
        for i in 0..=steps {
            let a = (from + (to - from) * i as f32 / steps as f32).to_radians();
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    };
    arc(&mut pts, w, shoulder, shoulder, -90.0, -180.0);
    arc(&mut pts, w - shoulder - radius, h - radius, radius, 0.0, 90.0);
    arc(&mut pts, shoulder + radius, h - radius, radius, 90.0, 180.0);
    arc(&mut pts, 0.0, shoulder, shoulder, 0.0, -90.0);
    let pts: Vec<POINT> = pts.into_iter().map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 }).collect();
    CreatePolygonRgn(pts.as_ptr(), pts.len() as i32, 1) // ALTERNATE
}

fn atributo(hwnd: isize, qual: u32, valor: u32) -> bool {
    unsafe { DwmSetWindowAttribute(hwnd, qual, &valor as *const u32 as *const c_void, 4) >= 0 }
}

/// O que pegou.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estilo {
    /// A janela foi encontrada e o fundo/borda foram aplicados.
    pub aplicado: bool,
    /// O Mica está ligado (Windows 11 22H2 ou mais novo).
    pub mica: bool,
}

/// COLORREF é 0x00BBGGRR.
fn colorref((r, g, b): (u8, u8, u8)) -> u32 {
    (b as u32) << 16 | (g as u32) << 8 | r as u32
}

/// Pinta de grafite tudo o que o Orion não desenha e deixa o Windows 11 consistente com o tema.
///
/// A faixa branca (F01.25/R1.09): sob o renderizador de CPU (WARP) ou com escala fracionária, a
/// superfície do app pode ficar 1 px menor que a janela; o que sobra mostra o pincel de fundo da
/// classe da janela (branco por padrão) e a borda do DWM. Aqui o pincel, a borda e a barra de título
/// viram a cor do tema. Precisa de confirmação na máquina real.
pub fn style_main_window(fundo: (u8, u8, u8), mica: bool) -> Estilo {
    let Some(hwnd) = main_window() else { return Estilo::default() };
    let cor = colorref(fundo);
    unsafe {
        let pincel = CreateSolidBrush(cor);
        if pincel != 0 {
            SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, pincel);
        }
    }
    atributo(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
    atributo(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    atributo(hwnd, DWMWA_BORDER_COLOR, cor);
    atributo(hwnd, DWMWA_CAPTION_COLOR, cor);
    Estilo { aplicado: true, mica: set_mica_em(hwnd, mica) }
}

/// Liga ou desliga o Mica. `true` só se ficou ligado.
pub fn set_mica(ligado: bool) -> bool {
    main_window().is_some_and(|h| set_mica_em(h, ligado))
}

static ESTENDIDO: AtomicBool = AtomicBool::new(false);

fn set_mica_em(hwnd: isize, ligado: bool) -> bool {
    let pedido = if ligado { crate::Backdrop::Mica } else { crate::Backdrop::Solid };
    set_backdrop(hwnd, pedido) == crate::Backdrop::Mica
}

/// Aplica o fundo do sistema (F01.10) na janela `hwnd` e devolve o que pegou.
///
/// Mica e Acrylic pedem o Windows 11 22H2 ou mais novo; em versão anterior o DWM recusa o atributo e
/// a janela volta para o fundo sólido, que é a reserva. O efeito só aparece onde o app desenha com
/// transparência, por isso quem chama deixa a página opaca quando a resposta é [`Backdrop::Solid`].
pub fn set_backdrop(hwnd: isize, pedido: crate::Backdrop) -> crate::Backdrop {
    let tipo = match pedido {
        crate::Backdrop::Solid => None,
        crate::Backdrop::Mica => Some(DWMSBT_MAINWINDOW),
        crate::Backdrop::Acrylic => Some(DWMSBT_TRANSIENTWINDOW),
    };
    if let Some(tipo) = tipo {
        // variante escura do Mica e do Acrylic, a mesma do tema do Orion
        atributo(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        // O efeito aparece onde a janela é transparente: estende o quadro para dentro da área do app.
        let margens = Margins { left: -1, right: -1, top: -1, bottom: -1 };
        let estendeu = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margens) } >= 0;
        ESTENDIDO.store(estendeu, Ordering::Relaxed);
        if estendeu && atributo(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, tipo) {
            return pedido;
        }
    }
    if ESTENDIDO.swap(false, Ordering::Relaxed) {
        let margens = Margins { left: 0, right: 0, top: 0, bottom: 0 };
        unsafe { DwmExtendFrameIntoClientArea(hwnd, &margens) };
    }
    atributo(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
    crate::Backdrop::Solid
}

/// Chamada por quem vai pedir a outra cópia do Orion que mostre a janela: sem isso o Windows só
/// pisca o ícone na barra de tarefas em vez de trazer a janela para a frente.
pub fn allow_foreground() {
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}
