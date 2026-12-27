use crate::tray_art::{tray_rgba, CameraLight, SIZE};
use crate::DesktopAction;
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuId, MenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

/// F18.06: luz da câmera na bandeja. O núcleo diz o estado; a bandeja troca o ícone, a dica e o item
/// "Cortar câmera" (que só corta; liberar de novo é nas Configurações).
#[derive(Clone)]
pub struct CameraTray {
    pub status: std::sync::Arc<dyn Fn() -> CameraLight + Send + Sync>,
    /// Dica do ícone com a webcam ligada.
    pub tooltip_on: String,
    /// Item do menu com a chave liberada.
    pub cut: String,
    /// Item do menu (desabilitado) com a chave cortada.
    pub cut_done: String,
}

struct CameraMenu {
    tray: CameraTray,
    item: MenuItem,
    /// Último estado mostrado: só mexe no ícone quando muda.
    shown: std::cell::Cell<Option<CameraLight>>,
}

/// Vive na thread que roda o laço de mensagens do Windows (a que [`spawn_shell`] abre).
pub struct NativeShell {
    tray: TrayIcon,
    tooltip: String,
    camera: Option<CameraMenu>,
    keys: GlobalHotKeyManager,
    /// Na ordem de `GLOBAL_ORDER`: mini barra, captura rápida, "Isso?", pânico e modo ao vivo. `None` é atalho
    /// extra que não conseguiu registrar: fica inativo, fora do despacho e da desregistração. Troca em tempo de execução.
    hot: std::sync::Arc<std::sync::Mutex<[Option<HotKey>; 5]>>,
    /// A mini barra pode estar desligada em Sistema: nesse caso trocar a combinação só guarda o valor novo.
    mini_on: std::sync::atomic::AtomicBool,
    menu_ids: Vec<(MenuId, DesktopAction)>,
}
/// Combinações padrão, na ordem de `GLOBAL_ORDER`.
const DEFAULTS: [&str; 5] = ["Ctrl+Alt+Space", "Ctrl+Alt+O", "Ctrl+Alt+I", "Ctrl+Alt+P", "Ctrl+Alt+L"];

/// Ordem dos atalhos globais em `NativeShell::rebind`.
pub const GLOBAL_ORDER: [&str; 5] = ["mini", "captura", "isso", "panico", "ao_vivo"];

/// Converte `Ctrl+Alt+Space` em atalho do sistema. Aceita letras, dígitos, F1–F12 e Espaço, com Ctrl e/ou Alt (e Shift).
pub fn parse_combo(combo: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut code = None;
    for part in combo.split('+') {
        match part.trim() {
            "Ctrl" => mods |= Modifiers::CONTROL,
            "Alt" => mods |= Modifiers::ALT,
            "Shift" => mods |= Modifiers::SHIFT,
            "Space" => code = Some(Code::Space),
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() => {
                code = Some(letter(key.as_bytes()[0].to_ascii_uppercase())?)
            }
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => code = Some(digit(key.as_bytes()[0])?),
            key if key.starts_with('F') => code = Some(function(key[1..].parse().ok()?)?),
            _ => return None,
        }
    }
    // Sem Ctrl ou Alt (exceto tecla de função) o atalho roubaria a digitação.
    if !mods.intersects(Modifiers::CONTROL | Modifiers::ALT) && !matches!(code?, Code::F1 | Code::F2 | Code::F3 | Code::F4 | Code::F5 | Code::F6 | Code::F7 | Code::F8 | Code::F9 | Code::F10 | Code::F11 | Code::F12) {
        return None;
    }
    Some(HotKey::new(Some(mods).filter(|m| !m.is_empty()), code?))
}
fn letter(c: u8) -> Option<Code> {
    use Code::*;
    const L: [Code; 26] = [KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ];
    L.get((c - b'A') as usize).copied()
}
fn digit(c: u8) -> Option<Code> {
    use Code::*;
    const D: [Code; 10] = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
    D.get((c - b'0') as usize).copied()
}
fn function(n: u8) -> Option<Code> {
    use Code::*;
    const F: [Code; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    F.get((n as usize).checked_sub(1)?).copied()
}

impl NativeShell {
    pub fn new() -> anyhow::Result<Self> {
        Self::new_with_labels(["Abrir mini barra", "Captura rápida", "Isso?", "Orçamento e rotinas", "Pânico — cortar tudo", "Sair do Orion", "Modo ao vivo"])
    }
    pub fn new_with_labels(labels: [&str; 7]) -> anyhow::Result<Self> {
        Self::new_with_bindings(labels, DEFAULTS, None)
    }
    /// Registra os cinco atalhos já com as combinações em vigor (ordem de `GLOBAL_ORDER`), de uma vez, para que
    /// trocas entre ações sobrevivam à reabertura. Combinação inválida ou ocupada por outro app volta ao padrão;
    /// mini barra e pânico são obrigatórios, captura rápida, "Isso?" e o modo ao vivo são extras.
    pub fn new_with_bindings(labels: [&str; 7], combos: [&str; 5], camera: Option<CameraTray>) -> anyhow::Result<Self> {
        let keys = GlobalHotKeyManager::new()?;
        let mut chosen: [Option<HotKey>; 5] = [None; 5];
        // obrigatórios (mini barra e pânico) primeiro, para que o plano B de um extra nunca tome a combinação deles
        for i in [0, 3, 1, 2, 4] {
            let mandatory = i == 0 || i == 3;
            let default = parse_combo(DEFAULTS[i]).expect("padrão válido");
            let effective = parse_combo(combos[i]).unwrap_or(default);
            chosen[i] = if keys.register(effective).is_ok() {
                Some(effective)
            } else if effective.id() != default.id() && keys.register(default).is_ok() {
                Some(default)
            } else if mandatory {
                for k in chosen.iter().flatten() {
                    let _ = keys.unregister(*k);
                }
                anyhow::bail!("{} já está em uso", DEFAULTS[i]);
            } else {
                None
            };
        }
        let menu = Menu::new();
        let mut menu_ids = Vec::new();
        for (label, action) in [
            (labels[0], DesktopAction::MiniBar),
            (labels[1], DesktopAction::QuickCapture),
            (labels[2], DesktopAction::Isso),
            (labels[6], DesktopAction::LiveMode),
            (labels[3], DesktopAction::Budget),
        ] {
            let item = MenuItem::new(label, true, None);
            menu.append(&item)?;
            menu_ids.push((item.id().clone(), action));
        }
        // F18.06: cortar a câmera fica ao lado do pânico, sem pedir a janela aberta
        let camera = match camera {
            Some(tray) => {
                let item = MenuItem::new(&tray.cut, true, None);
                menu.append(&item)?;
                menu_ids.push((item.id().clone(), DesktopAction::CutCamera));
                Some(CameraMenu { tray, item, shown: std::cell::Cell::new(None) })
            }
            None => None,
        };
        for (label, action) in [(labels[4], DesktopAction::Panic), (labels[5], DesktopAction::Exit)] {
            let item = MenuItem::new(label, true, None);
            menu.append(&item)?;
            menu_ids.push((item.id().clone(), action));
        }
        let tooltip = format!("Orion — {}", labels[0]);
        let tray = TrayIconBuilder::new()
            .with_tooltip(&tooltip)
            .with_icon(Icon::from_rgba(tray_rgba(false), SIZE as u32, SIZE as u32)?)
            .with_menu(Box::new(menu))
            .build()?;
        let hot = std::sync::Arc::new(std::sync::Mutex::new(chosen));
        let shell = Self { tray, tooltip, camera, keys, hot, mini_on: std::sync::atomic::AtomicBool::new(true), menu_ids };
        shell.refresh_camera();
        Ok(shell)
    }
    /// F18.06: acende ou apaga a luz da câmera no ícone e ajusta o item "Cortar câmera". Barato quando nada mudou.
    pub fn refresh_camera(&self) {
        let Some(cam) = &self.camera else { return };
        let light = (cam.tray.status)();
        let before = cam.shown.replace(Some(light));
        if before.map(|b| b.on) != Some(light.on) {
            if let Ok(icon) = Icon::from_rgba(tray_rgba(light.on), SIZE as u32, SIZE as u32) {
                let _ = self.tray.set_icon(Some(icon));
            }
            let _ = self.tray.set_tooltip(Some(if light.on { cam.tray.tooltip_on.as_str() } else { self.tooltip.as_str() }));
        }
        if before.map(|b| b.allowed) != Some(light.allowed) {
            cam.item.set_text(if light.allowed { &cam.tray.cut } else { &cam.tray.cut_done });
            cam.item.set_enabled(light.allowed);
        }
    }
    /// Troca um atalho global (índice de `GLOBAL_ORDER`). Se a combinação estiver em uso por outro app, volta ao anterior.
    pub fn rebind(&self, index: usize, combo: &str) -> anyhow::Result<()> {
        let next = parse_combo(combo).ok_or_else(|| anyhow::anyhow!("combinação não suportada"))?;
        let mut hot = self.hot.lock().unwrap_or_else(|e| e.into_inner());
        let old = *hot.get(index).ok_or_else(|| anyhow::anyhow!("atalho desconhecido"))?;
        if old.is_some_and(|k| k.id() == next.id()) {
            return Ok(());
        }
        // mini barra desligada em Sistema: só guarda a combinação; ligar depois registra a nova
        if index == 0 && !self.mini_on.load(std::sync::atomic::Ordering::Relaxed) {
            hot[0] = Some(next);
            return Ok(());
        }
        if let Some(old) = old {
            let _ = self.keys.unregister(old);
        }
        if self.keys.register(next).is_err() {
            if let Some(old) = old {
                let _ = self.keys.register(old);
            }
            anyhow::bail!("combinação em uso por outro aplicativo");
        }
        hot[index] = Some(next);
        Ok(())
    }
    pub fn set_shortcut_enabled(&self,on:bool)->anyhow::Result<()>{
        let mini = self.hot.lock().unwrap_or_else(|e| e.into_inner())[0].ok_or_else(|| anyhow::anyhow!("atalho indisponível"))?;
        if on{self.keys.register(mini)?;}else{self.keys.unregister(mini)?;}
        self.mini_on.store(on, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    pub fn poller(&self) -> std::sync::Arc<dyn Fn() -> Vec<DesktopAction> + Send + Sync> {
        let hot = self.hot.clone();
        let menu_ids = self.menu_ids.clone();
        std::sync::Arc::new(move || {
        let [mini, captura, isso, panic, ao_vivo] = hot.lock().unwrap_or_else(|e| e.into_inner()).map(|k| k.map(|k| k.id()));
        let mut actions = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state != HotKeyState::Pressed {
                continue;
            }
            if Some(event.id) == mini {
                actions.push(DesktopAction::MiniBar)
            }
            if Some(event.id) == panic {
                actions.push(DesktopAction::Panic)
            }
            if Some(event.id) == captura {
                actions.push(DesktopAction::QuickCapture)
            }
            if Some(event.id) == isso {
                actions.push(DesktopAction::Isso)
            }
            if Some(event.id) == ao_vivo {
                actions.push(DesktopAction::LiveMode)
            }
        }
        while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
            if matches!(event, tray_icon::TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. }) {
                actions.push(DesktopAction::MiniBar)
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if let Some((_, a)) = menu_ids.iter().find(|(id, _)| *id == event.id) {
                actions.push(*a)
            }
        }
        actions
        })
    }
    pub fn poll(&self) -> Vec<DesktopAction> { self.poller()() }
}
impl Drop for NativeShell {
    fn drop(&mut self) {
        for key in self.hot.lock().unwrap_or_else(|e| e.into_inner()).iter().flatten() {
            let _ = self.keys.unregister(*key);
        }
    }
}

/// Bandeja e atalhos globais numa thread própria, com o laço de mensagens do Windows que eles exigem
/// (na janela em iced era o iced que fornecia). As ações chegam pelo canal devolvido; a bandeja vive enquanto o
/// canal existir. Devolve o erro se um atalho obrigatório já estiver em uso.
pub fn spawn_shell(labels: [String; 7], combos: [String; 5], camera: Option<CameraTray>) -> anyhow::Result<std::sync::mpsc::Receiver<DesktopAction>> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE};
    let (tx, rx) = std::sync::mpsc::channel();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let l: [&str; 7] = std::array::from_fn(|i| labels[i].as_str());
        let c: [&str; 5] = std::array::from_fn(|i| combos[i].as_str());
        let shell = match NativeShell::new_with_bindings(l, c, camera) {
            Ok(s) => {
                let _ = ready_tx.send(Ok(()));
                s
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }
        };
        let mut volta: u32 = 0;
        loop {
            // SAFETY: MSG é um struct de dados simples; as três chamadas só leem e despacham a fila desta thread.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            for a in shell.poll() {
                if tx.send(a).is_err() {
                    return;
                }
            }
            // a luz da câmera é vista a cada ~240 ms (a cada 12 voltas de 20 ms)
            volta = volta.wrapping_add(1);
            if volta.is_multiple_of(12) {
                shell.refresh_camera();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    });
    ready_rx.recv().map_err(|_| anyhow::anyhow!("a bandeja não iniciou"))?.map_err(|e| anyhow::anyhow!(e))?;
    Ok(rx)
}
