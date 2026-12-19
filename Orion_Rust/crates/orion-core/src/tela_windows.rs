//! Tela no Windows, sem PowerShell (F20.02, F20.03; REGRAS.md: memória da tela: só texto, local e
//! com opt-in).
//!
//! Com captura a cada 5 segundos, abrir um PowerShell por pergunta (tela bloqueada, título, programa,
//! captura) levaria mais que o próprio intervalo. Aqui tudo é chamada direta ao Windows:
//!
//! - a janela em foco é copiada para a memória (GDI) e lida pelo `Windows.Media.Ocr` do próprio sistema. A
//!   imagem nunca vai para o disco nem para fora: vive só neste processo, durante a leitura;
//! - se os pixels não mudaram desde o último quadro, o OCR nem roda (guarda-se só um resumo numérico
//!   dos pixels, nunca a imagem);
//! - o motor usa os idiomas do perfil do Windows; sem pacote de idioma de OCR, quem chama cai no
//!   tesseract;
//! - telas maiores que o limite do motor (`OcrEngine::MaxImageDimension`), como uma janela esticada em
//!   dois monitores, são lidas em blocos desse tamanho, sem reduzir, para o texto pequeno continuar legível.
//!
//! Fora do Windows, tudo devolve "não sei" (`None` ou `Quadro::Indisponivel`) e quem chama usa os
//! comandos do sistema.

use parking_lot::Mutex;
use std::path::Path;

/// Resultado de uma leitura da tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quadro {
    /// Texto lido, uma linha de texto por linha.
    Texto(String),
    /// Os pixels são os mesmos do quadro anterior: nada a ler.
    Igual,
    /// A cópia da tela ou a leitura falhou.
    Falhou,
    /// Sem OCR do Windows (outro sistema ou sem pacote de idioma).
    Indisponivel,
}

/// Copia a janela em foco para a memória e lê o texto. `anterior` guarda o resumo dos pixels do último
/// quadro para pular o OCR quando nada mudou.
pub fn ler_tela(anterior: &Mutex<u64>) -> Quadro {
    #[cfg(windows)]
    {
        imp::ler_tela(anterior)
    }
    #[cfg(not(windows))]
    {
        let _ = anterior;
        Quadro::Indisponivel
    }
}

/// Texto de um arquivo de imagem pelo OCR do Windows. `None` fora do Windows, sem pacote de idioma
/// ou se a leitura falhou.
pub fn ocr_arquivo(imagem: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        imp::ocr_arquivo(imagem)
    }
    #[cfg(not(windows))]
    {
        let _ = imagem;
        None
    }
}

/// `true` se o Windows tem motor de OCR para algum idioma do perfil.
pub fn ocr_disponivel() -> bool {
    #[cfg(windows)]
    {
        imp::motor().is_some()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Título da janela em foco. `None` fora do Windows ou sem título.
pub fn titulo_em_foco() -> Option<String> {
    #[cfg(windows)]
    {
        imp::titulo_em_foco()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Nome do executável da janela em foco, sem caminho nem extensão ("chrome", "keepassxc").
pub fn programa_em_foco() -> Option<String> {
    #[cfg(windows)]
    {
        imp::programa_em_foco()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// `Some(true)` se a tela está bloqueada (a área de trabalho de entrada some), `None` fora do Windows.
pub fn bloqueada() -> Option<bool> {
    #[cfg(windows)]
    {
        Some(imp::bloqueada())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Marca de tempo (ms desde o boot) da última tecla ou movimento do mouse. `None` fora do Windows.
pub fn ultima_entrada() -> Option<u32> {
    #[cfg(windows)]
    {
        imp::ultima_entrada()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Segundos sem teclado nem mouse, por chamada direta (`GetLastInputInfo` e `GetTickCount`). A presença
/// na mesa (F18.05) lê isto a cada poucos segundos; o caminho antigo subia um PowerShell por leitura.
/// `None` fora do Windows.
pub fn ocioso_segundos() -> Option<f64> {
    #[cfg(windows)]
    {
        let ultima = imp::ultima_entrada()?;
        // os dois contadores dão a volta juntos em ~49,7 dias: a subtração com volta acerta
        let agora = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
        Some(agora.wrapping_sub(ultima) as f64 / 1000.0)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
mod imp {
    use super::Quadro;
    use parking_lot::Mutex;
    use std::hash::{Hash, Hasher};
    use std::path::Path;
    use windows::{
        core::{HSTRING, PWSTR},
        Graphics::Imaging::{BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Security::Cryptography::CryptographicBuffer,
        Storage::{FileAccessMode, StorageFile},
        Win32::{
            Foundation::{CloseHandle, RECT},
            Graphics::Gdi::{
                BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
                SRCCOPY,
            },
            System::{
                StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS},
                Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
                WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
            },
            UI::{
                HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
                Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
                WindowsAndMessaging::{
                    GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsIconic, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                    SM_YVIRTUALSCREEN,
                },
            },
        },
    };

    /// `DESKTOP_SWITCHDESKTOP`: basta para saber se a área de trabalho de entrada existe.
    const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;

    /// As chamadas WinRT precisam do apartamento iniciado nesta thread. Se ela já foi iniciada em
    /// outro modo, o erro é ignorado e a chamada segue (o motor de OCR funciona nos dois).
    fn iniciar() {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    }

    pub fn motor() -> Option<OcrEngine> {
        iniciar();
        OcrEngine::TryCreateFromUserProfileLanguages().ok()
    }

    pub fn titulo_em_foco() -> Option<String> {
        unsafe {
            let janela = GetForegroundWindow();
            if janela.0.is_null() {
                return None;
            }
            let tamanho = GetWindowTextLengthW(janela);
            if tamanho <= 0 {
                return None;
            }
            let mut buf = vec![0u16; tamanho as usize + 1];
            let n = GetWindowTextW(janela, &mut buf);
            let t = String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string();
            (!t.is_empty()).then_some(t)
        }
    }

    pub fn programa_em_foco() -> Option<String> {
        unsafe {
            let janela = GetForegroundWindow();
            if janela.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(janela, Some(&mut pid));
            if pid == 0 {
                return None;
            }
            let processo = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 1024];
            let mut tamanho = buf.len() as u32;
            let r = QueryFullProcessImageNameW(processo, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut tamanho);
            let _ = CloseHandle(processo);
            r.ok()?;
            let caminho = String::from_utf16_lossy(&buf[..tamanho as usize]);
            let nome = Path::new(&caminho).file_stem()?.to_string_lossy().into_owned();
            (!nome.is_empty()).then_some(nome)
        }
    }

    pub fn bloqueada() -> bool {
        unsafe {
            match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(DESKTOP_SWITCHDESKTOP)) {
                Ok(d) => {
                    let _ = CloseDesktop(d);
                    false
                }
                Err(_) => true,
            }
        }
    }

    pub fn ultima_entrada() -> Option<u32> {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        unsafe { GetLastInputInfo(&mut info) }.as_bool().then_some(info.dwTime)
    }

    /// Pixels só da janela em foco (recortada pela área dos monitores) em BGRA, com alfa opaco.
    ///
    /// As exclusões (lista, janela privada, programa) olham a janela em foco: copiar a tela inteira
    /// levaria ao OCR o cofre de senhas ou a aba InPrivate aberta no outro monitor (REGRAS.md: memória
    /// da tela: só texto, local e com opt-in).
    fn copiar_tela() -> Option<(Vec<u8>, u32, u32)> {
        unsafe {
            // pixels físicos: o processo não declara DPI e, com escala de 125% ou 150%, a cópia saía
            // cortada (só o canto de cima à esquerda)
            let antes = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let r = copiar_janela_em_foco();
            if !antes.is_invalid() {
                SetThreadDpiAwarenessContext(antes);
            }
            r
        }
    }

    unsafe fn copiar_janela_em_foco() -> Option<(Vec<u8>, u32, u32)> {
        unsafe {
            let janela = GetForegroundWindow();
            if janela.0.is_null() || IsIconic(janela).as_bool() {
                return None;
            }
            let mut r = RECT::default();
            GetWindowRect(janela, &mut r).ok()?;
            let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let (vl, va) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            let (x, y) = (r.left.max(vx), r.top.max(vy));
            let (largura, altura) = (r.right.min(vx + vl) - x, r.bottom.min(vy + va) - y);
            if largura <= 0 || altura <= 0 {
                return None;
            }
            let tela = GetDC(None);
            if tela.is_invalid() {
                return None;
            }
            let memoria = CreateCompatibleDC(Some(tela));
            let bitmap = CreateCompatibleBitmap(tela, largura, altura);
            let antigo = SelectObject(memoria, bitmap.into());
            let copiou = BitBlt(memoria, 0, 0, largura, altura, Some(tela), x, y, SRCCOPY | CAPTUREBLT).is_ok();
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: largura,
                    biHeight: -altura,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; largura as usize * altura as usize * 4];
            let linhas = if copiou { GetDIBits(memoria, bitmap, 0, altura as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) } else { 0 };
            SelectObject(memoria, antigo);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memoria);
            ReleaseDC(None, tela);
            if linhas != altura {
                return None;
            }
            for px in pixels.chunks_exact_mut(4) {
                px[3] = 255;
            }
            Some((pixels, largura as u32, altura as u32))
        }
    }

    /// Resumo rápido dos pixels (duas amostras a cada 64 bytes). Serve só para saber se a tela mudou.
    fn resumo(pixels: &[u8], largura: u32, altura: u32) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (largura, altura).hash(&mut h);
        for bloco in pixels.chunks(64) {
            bloco[0].hash(&mut h);
            bloco[bloco.len() / 2].hash(&mut h);
        }
        h.finish()
    }

    pub fn ler_tela(anterior: &Mutex<u64>) -> Quadro {
        let Some(motor) = motor() else { return Quadro::Indisponivel };
        let Some((pixels, largura, altura)) = copiar_tela() else { return Quadro::Falhou };
        let r = resumo(&pixels, largura, altura);
        {
            let mut a = anterior.lock();
            if *a == r {
                return Quadro::Igual;
            }
            *a = r;
        }
        let lado = OcrEngine::MaxImageDimension().unwrap_or(2600).max(1);
        let mut linhas: Vec<String> = vec![];
        let mut leu_algum = false;
        let mut y = 0;
        while y < altura {
            let mut x = 0;
            while x < largura {
                let (w, h) = (lado.min(largura - x), lado.min(altura - y));
                let mut bloco = Vec::with_capacity(w as usize * h as usize * 4);
                for linha in y..y + h {
                    let inicio = (linha as usize * largura as usize + x as usize) * 4;
                    bloco.extend_from_slice(&pixels[inicio..inicio + w as usize * 4]);
                }
                if let Some(texto) = ler_pixels(&motor, &bloco, w, h) {
                    leu_algum = true;
                    linhas.extend(texto);
                }
                x += lado;
            }
            y += lado;
        }
        if leu_algum {
            Quadro::Texto(linhas.join("\n"))
        } else {
            // a leitura falhou: o próximo quadro igual não pode ser pulado
            *anterior.lock() = 0;
            Quadro::Falhou
        }
    }

    fn ler_pixels(motor: &OcrEngine, bgra: &[u8], largura: u32, altura: u32) -> Option<Vec<String>> {
        let buffer = CryptographicBuffer::CreateFromByteArray(bgra).ok()?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&buffer, BitmapPixelFormat::Bgra8, largura as i32, altura as i32, BitmapAlphaMode::Premultiplied).ok()?;
        ler_bitmap(motor, &bitmap)
    }

    fn ler_bitmap(motor: &OcrEngine, bitmap: &SoftwareBitmap) -> Option<Vec<String>> {
        let resultado = motor.RecognizeAsync(bitmap).ok()?.get().ok()?;
        let mut saida = vec![];
        for linha in resultado.Lines().ok()? {
            if let Ok(t) = linha.Text() {
                saida.push(t.to_string_lossy());
            }
        }
        Some(saida)
    }

    pub fn ocr_arquivo(imagem: &Path) -> Option<String> {
        let motor = motor()?;
        let caminho = std::path::absolute(imagem).ok()?;
        let arquivo = StorageFile::GetFileFromPathAsync(&HSTRING::from(caminho.as_path())).ok()?.get().ok()?;
        let fluxo = arquivo.OpenAsync(FileAccessMode::Read).ok()?.get().ok()?;
        let decoder = BitmapDecoder::CreateAsync(&fluxo).ok()?.get().ok()?;
        let (largura, altura) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
        if largura == 0 || altura == 0 {
            return None;
        }
        let lado = OcrEngine::MaxImageDimension().ok()?.max(1);
        let mut linhas: Vec<String> = vec![];
        let mut leu_algum = false;
        let mut y = 0;
        while y < altura {
            let mut x = 0;
            while x < largura {
                let bloco = BitmapBounds { X: x, Y: y, Width: lado.min(largura - x), Height: lado.min(altura - y) };
                if let Some(texto) = ler_bloco_arquivo(&motor, &decoder, bloco) {
                    leu_algum = true;
                    linhas.extend(texto);
                }
                x += lado;
            }
            y += lado;
        }
        leu_algum.then(|| linhas.join("\n"))
    }

    fn ler_bloco_arquivo(motor: &OcrEngine, decoder: &BitmapDecoder, bloco: BitmapBounds) -> Option<Vec<String>> {
        let transform = BitmapTransform::new().ok()?;
        transform.SetBounds(bloco).ok()?;
        let bitmap = decoder
            .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &transform, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)
            .ok()?
            .get()
            .ok()?;
        ler_bitmap(motor, &bitmap)
    }
}
