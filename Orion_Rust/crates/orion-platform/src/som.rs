//! Sons do sistema para os avisos do Orion (Configurações › Geral › Avisos, coluna Som).
//! Usa os sons que o próprio Windows associa a cada tipo de alerta: a pessoa troca no Painel de Som.

/// Tipo de som: atenção (algo espera você), pronto (resposta chegou) e concluído (algo terminou).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Som {
    Atencao,
    Pronto,
    Concluido,
}

/// Toca o som do sistema e volta na hora (o Windows toca em segundo plano).
pub fn tocar(som: Som) {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_ICONEXCLAMATION, MB_OK};
    let estilo = match som {
        Som::Atencao => MB_ICONEXCLAMATION,
        Som::Pronto => MB_OK,
        Som::Concluido => MB_ICONASTERISK,
    };
    // SAFETY: MessageBeep só recebe uma constante de estilo e não guarda ponteiros.
    unsafe {
        MessageBeep(estilo);
    }
}
