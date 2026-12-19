//! Parte do Windows de `controlar_audio` (Core Audio): volume e mudo da saída padrão e a lista
//! das saídas ativas. Nenhum texto do modelo chega aqui: só números já conferidos.

use windows::core::{GUID, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

fn enumerador() -> Result<IMMDeviceEnumerator, String> {
    // SAFETY: COM no modo multithread desta thread; chamar de novo devolve S_FALSE e segue valendo.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| format!("Core Audio indisponível: {e}"))
    }
}

fn nome(d: &IMMDevice) -> String {
    // SAFETY: a store é só leitura; a string alocada pela API é liberada com CoTaskMemFree.
    unsafe {
        let Ok(store) = d.OpenPropertyStore(STGM_READ) else { return String::new() };
        let Ok(valor) = store.GetValue(&PKEY_Device_FriendlyName) else { return String::new() };
        let Ok(p) = PropVariantToStringAlloc(&valor) else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn id(d: &IMMDevice) -> String {
    // SAFETY: idem, com a string do id.
    unsafe {
        let Ok(p): Result<PWSTR, _> = d.GetId() else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn volume_padrao() -> Result<(IAudioEndpointVolume, String), String> {
    let e = enumerador()?;
    // SAFETY: interfaces COM obtidas do próprio enumerador.
    unsafe {
        let d = e.GetDefaultAudioEndpoint(eRender, eConsole).map_err(|_| "não há saída de áudio padrão".to_string())?;
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).map_err(|e| format!("não consegui abrir o volume: {e}"))?;
        Ok((v, nome(&d)))
    }
}

/// (volume de 0 a 100, mudo, nome da saída padrão).
pub fn ler() -> Result<(u8, bool, String), String> {
    let (v, nome) = volume_padrao()?;
    // SAFETY: leitura simples na interface obtida acima.
    unsafe {
        let nivel = v.GetMasterVolumeLevelScalar().map_err(|e| e.to_string())?;
        let mudo = v.GetMute().map_err(|e| e.to_string())?.as_bool();
        Ok(((nivel * 100.0).round().clamp(0.0, 100.0) as u8, mudo, nome))
    }
}

pub fn definir_volume(pct: u8) -> Result<(), String> {
    let (v, _) = volume_padrao()?;
    // SAFETY: o nível já vem limitado a 0..=100.
    unsafe { v.SetMasterVolumeLevelScalar(f32::from(pct.min(100)) / 100.0, &GUID::zeroed()).map_err(|e| e.to_string()) }
}

pub fn definir_mudo(mudo: bool) -> Result<(), String> {
    let (v, _) = volume_padrao()?;
    // SAFETY: idem.
    unsafe { v.SetMute(mudo, &GUID::zeroed()).map_err(|e| e.to_string()) }
}

/// Saídas ativas: (nome, é a padrão).
pub fn saidas() -> Result<Vec<(String, bool)>, String> {
    let e = enumerador()?;
    // SAFETY: coleção e dispositivos vêm do enumerador; só leitura.
    unsafe {
        let padrao = e.GetDefaultAudioEndpoint(eRender, eConsole).ok().map(|d| id(&d)).unwrap_or_default();
        let lista = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(|e| e.to_string())?;
        let n = lista.GetCount().map_err(|e| e.to_string())?;
        let mut out = vec![];
        for i in 0..n.min(64) {
            if let Ok(d) = lista.Item(i) {
                out.push((nome(&d), !padrao.is_empty() && id(&d) == padrao));
            }
        }
        Ok(out)
    }
}
