//! OCR nativo do Windows (F20.03; REGRAS.md: memória da tela: só texto, local e com opt-in).
//!
//! Usa o `Windows.Media.Ocr` do próprio sistema: roda no computador, não precisa instalar nada e
//! nenhuma imagem sai daqui. O motor usa os idiomas do perfil do Windows (os mesmos do teclado e da
//! interface); sem idioma com pacote de OCR instalado, devolve `None` e quem chama cai no tesseract.
//!
//! O motor tem um tamanho máximo de imagem (`OcrEngine::MaxImageDimension`). Telas maiores, como
//! dois monitores lado a lado, são lidas em blocos desse tamanho, sem reduzir a imagem, para o texto
//! pequeno continuar legível.

use std::path::Path;

/// Texto da imagem pelo OCR do Windows, uma linha de texto por linha. `None` fora do Windows, sem
/// pacote de idioma de OCR ou se a leitura falhou.
pub fn ocr(imagem: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        imp::ocr(imagem)
    }
    #[cfg(not(windows))]
    {
        let _ = imagem;
        None
    }
}

/// `true` se o Windows tem motor de OCR para algum idioma do perfil.
pub fn disponivel() -> bool {
    #[cfg(windows)]
    {
        imp::motor().is_some()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use windows::{
        core::HSTRING,
        Graphics::Imaging::{BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode},
        Media::Ocr::OcrEngine,
        Storage::{FileAccessMode, StorageFile},
        Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
    };

    /// As chamadas WinRT precisam do apartamento iniciado nesta thread. Se ela já foi iniciada em
    /// outro modo, o erro é ignorado e a chamada segue (o motor de OCR funciona nos dois).
    fn iniciar() {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    }

    pub fn motor() -> Option<OcrEngine> {
        iniciar();
        OcrEngine::TryCreateFromUserProfileLanguages().ok()
    }

    pub fn ocr(imagem: &Path) -> Option<String> {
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
                if let Some(texto) = ler_bloco(&motor, &decoder, bloco) {
                    leu_algum = true;
                    linhas.extend(texto);
                }
                x += lado;
            }
            y += lado;
        }
        leu_algum.then(|| linhas.join("\n"))
    }

    fn ler_bloco(motor: &OcrEngine, decoder: &BitmapDecoder, bloco: BitmapBounds) -> Option<Vec<String>> {
        let transform = BitmapTransform::new().ok()?;
        transform.SetBounds(bloco).ok()?;
        let bitmap = decoder
            .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &transform, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)
            .ok()?
            .get()
            .ok()?;
        let resultado = motor.RecognizeAsync(&bitmap).ok()?.get().ok()?;
        let linhas = resultado.Lines().ok()?;
        let mut saida = vec![];
        for linha in linhas {
            if let Ok(t) = linha.Text() {
                saida.push(t.to_string_lossy());
            }
        }
        Some(saida)
    }
}
