//! Parte do Windows de `app_ler` e `app_agir`: lista as janelas e fala com elas pelo UI Automation, a
//! mesma interface dos leitores de tela. As ações usam os padrões do próprio controle (Invoke, Value,
//! Toggle...), sem mover o mouse, sem simular teclas e sem trazer a janela para a frente.

use super::model::{tipo_do_controle, Item, Janela};
use std::time::Duration;
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, TRUE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, GetDlgCtrlID, GetParent, PostMessageW, SendMessageTimeoutW, BM_CLICK, CBN_SELCHANGE, CB_FINDSTRINGEXACT, CB_SETCURSEL, SMTO_ABORTIFHUNG, WM_COMMAND};

/// Quanto esperar um programa que não responde.
const PRAZO_MS: u32 = 8000;
/// Elementos lidos de uma janela, no máximo.
const MAX_ELEMENTOS: i32 = 6000;

fn programa_do_pid(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    // SAFETY: consulta limitada; `buf` tem `n` posições e o handle é fechado logo depois.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
    }
    let caminho = String::from_utf16_lossy(&buf[..n as usize]);
    Some(std::path::Path::new(&caminho).file_stem()?.to_string_lossy().to_lowercase())
}

unsafe extern "system" fn juntar(h: HWND, l: LPARAM) -> windows::core::BOOL {
    // SAFETY: `l` é o `&mut Vec<HWND>` de `janelas`, vivo durante o EnumWindows.
    unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
    TRUE
}

/// Janela de topo pelo handle; `None` se sumiu ou se o processo não se deixa identificar (sem saber de
/// quem é, fica de fora).
fn janela(h: HWND) -> Option<Janela> {
    let (mut titulo, mut classe, mut pid) = ([0u16; 512], [0u16; 128], 0u32);
    // SAFETY: leituras sobre um handle que pode ter morrido; nesse caso devolvem 0.
    let (nt, nc) = unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        (GetWindowTextW(h, &mut titulo), GetClassNameW(h, &mut classe))
    };
    if pid == 0 {
        return None;
    }
    Some(Janela {
        hwnd: h.0 as isize,
        pid,
        titulo: String::from_utf16_lossy(&titulo[..nt.max(0) as usize]),
        programa: programa_do_pid(pid)?,
        classe: String::from_utf16_lossy(&classe[..nc.max(0) as usize]),
    })
}

/// Janelas de topo visíveis e com título, da frente para trás.
pub fn janelas() -> Vec<Janela> {
    let mut hs: Vec<HWND> = vec![];
    // SAFETY: o callback só escreve em `hs`, que vive até o fim da chamada.
    unsafe {
        let _ = EnumWindows(Some(juntar), LPARAM(&mut hs as *mut _ as isize));
    }
    hs.into_iter()
        .filter(|h| {
            let mut oculta = 0u32;
            // SAFETY: leituras; `oculta` tem o tamanho informado.
            unsafe {
                let _ = DwmGetWindowAttribute(*h, DWMWA_CLOAKED, &mut oculta as *mut _ as *mut _, 4);
                // app da loja suspenso e janela de outra área de trabalho ficam "visíveis", mas ocultas
                IsWindowVisible(*h).as_bool() && oculta == 0
            }
        })
        .filter_map(janela)
        .filter(|j| !j.titulo.trim().is_empty())
        .collect()
}

/// A mesma janela, relida agora (o título muda depois de uma ação).
pub fn reler(j: &Janela) -> Option<Janela> {
    let h = HWND(j.hwnd as *mut _);
    // SAFETY: consulta sobre um handle possivelmente morto. O pid confere que ele não foi reaproveitado.
    let viva = unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() };
    viva.then(|| janela(h)).flatten().filter(|n| n.pid == j.pid)
}

fn falha(e: windows::core::Error) -> String {
    match e.code().0 as u32 {
        0x8007_0005 => "acesso negado: o programa roda como administrador e o Orion não".into(),
        0x8013_1505 => "o programa não respondeu a tempo".into(),
        0x8004_0201 => "o item sumiu da janela: leia de novo com app_ler".into(),
        0x8004_0200 => "o item está desativado".into(),
        _ => format!("falha do UI Automation: {e}"),
    }
}

/// Resultado de uma ação. Prazo esgotado não é falha: o programa recebeu o pedido e está ocupado,
/// quase sempre com uma caixa de diálogo que a própria ação abriu.
fn feito(r: windows::core::Result<()>, nome: &'static str) -> Result<&'static str, String> {
    match r {
        Ok(()) => Ok(nome),
        Err(e) if e.code().0 as u32 == 0x8013_1505 => Ok("enviado, mas o programa não respondeu (confira com app_ler)"),
        Err(e) => Err(falha(e)),
    }
}

pub struct Leitura {
    pub itens: Vec<Item>,
    pub textos: Vec<String>,
    pub cortada: bool,
    elementos: Vec<IUIAutomationElement>,
}

pub struct Uia(IUIAutomation);

impl Uia {
    pub fn novo() -> Result<Self, String> {
        // SAFETY: COM no modo multithread desta thread (o recomendado para cliente de UI Automation);
        // chamar de novo devolve S_FALSE e segue valendo.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).map_err(falha)?;
            // sem isto um programa travado prenderia a ferramenta
            let a2: IUIAutomation2 = a.cast().map_err(falha)?;
            a2.SetConnectionTimeout(PRAZO_MS).map_err(falha)?;
            a2.SetTransactionTimeout(PRAZO_MS).map_err(falha)?;
            Ok(Uia(a))
        }
    }

    /// Lê a janela de uma vez (uma ida ao programa, com as propriedades em cache).
    pub fn ler(&self, j: &Janela) -> Result<Leitura, String> {
        let mut l = self.ler_uma_vez(j)?;
        // navegador e app Electron só montam a árvore quando alguém pergunta: a primeira resposta vem vazia
        if l.itens.len() < 6 {
            std::thread::sleep(Duration::from_millis(600));
            l = self.ler_uma_vez(j)?;
        }
        Ok(l)
    }

    fn ler_uma_vez(&self, j: &Janela) -> Result<Leitura, String> {
        // SAFETY: interfaces COM criadas aqui e usadas na mesma thread.
        unsafe {
            let raiz = self.0.ElementFromHandle(HWND(j.hwnd as *mut _)).map_err(falha)?;
            let cache = self.0.CreateCacheRequest().map_err(falha)?;
            for p in [
                UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_HelpTextPropertyId, UIA_AutomationIdPropertyId, UIA_IsEnabledPropertyId, UIA_IsPasswordPropertyId,
                UIA_IsOffscreenPropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_ToggleToggleStatePropertyId,
                UIA_SelectionItemIsSelectedPropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_BoundingRectanglePropertyId,
            ] {
                cache.AddProperty(p).map_err(falha)?;
            }
            let achados = raiz.FindAllBuildCache(TreeScope_Descendants, &self.0.ControlViewCondition().map_err(falha)?, &cache).map_err(falha)?;
            let total = achados.Length().map_err(falha)?;
            let mut l = Leitura { itens: vec![], textos: vec![], cortada: total > MAX_ELEMENTOS, elementos: vec![] };
            for n in 0..total.min(MAX_ELEMENTOS) {
                let Ok(e) = achados.GetElement(n) else { continue };
                let tipo = e.CachedControlType().map(|t| t.0).unwrap_or(0);
                let nome = e.CachedName().map(|s| s.to_string()).unwrap_or_default();
                match tipo_do_controle(tipo) {
                    Some(t) => {
                        l.itens.push(item(&e, t, nome));
                        l.elementos.push(e);
                    }
                    None if tipo == UIA_TextControlTypeId.0 && !e.CachedIsOffscreen().is_ok_and(|b| b.as_bool()) => l.textos.push(nome),
                    None => {}
                }
            }
            Ok(l)
        }
    }
}

/// O elemento sob um ponto da tela (pixels físicos), com nome, tipo e retângulo (F28: clique por posição
/// conferido pelo nome). Uma ida só ao programa, sem ler a árvore inteira. `None` sem UI Automation no ponto.
pub fn item_no_ponto(x: i32, y: i32) -> Option<Item> {
    use windows::Win32::Foundation::POINT;
    let uia = Uia::novo().ok()?;
    // SAFETY: interfaces COM criadas aqui e usadas na mesma thread.
    unsafe {
        let cache = uia.0.CreateCacheRequest().ok()?;
        for p in [UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_HelpTextPropertyId, UIA_AutomationIdPropertyId, UIA_IsEnabledPropertyId, UIA_IsPasswordPropertyId, UIA_IsOffscreenPropertyId, UIA_BoundingRectanglePropertyId] {
            cache.AddProperty(p).ok()?;
        }
        let e = uia.0.ElementFromPointBuildCache(POINT { x, y }, &cache).ok()?;
        let tipo = e.CachedControlType().map(|t| t.0).unwrap_or(0);
        let nome = e.CachedName().map(|s| s.to_string()).unwrap_or_default();
        Some(item(&e, tipo_do_controle(tipo).unwrap_or("texto"), nome))
    }
}

/// Propriedade em cache; `None` quando o controle não a tem.
fn prop(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<VARIANT> {
    // SAFETY: a propriedade foi pedida no cache; sem suporte vem VT_UNKNOWN, e quem chama confere o tipo.
    unsafe { e.GetCachedPropertyValueEx(id, true).ok() }
}

fn texto_de(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<String> {
    prop(e, id).filter(|v| v.vt() == VT_BSTR).and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string())
}

fn numero_de(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<i32> {
    prop(e, id).filter(|v| v.vt() == VT_I4).and_then(|v| i32::try_from(&v).ok())
}

fn sim(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> bool {
    prop(e, id).is_some_and(|v| v.vt() == VT_BOOL && bool::try_from(&v).unwrap_or(false))
}

fn item(e: &IUIAutomationElement, tipo: &'static str, nome: String) -> Item {
    // SAFETY: leituras do cache.
    let (senha, ligado, fora, caixa) = unsafe {
        (
            // sem resposta, trata como senha (falha fechada)
            e.CachedIsPassword().map_or(true, |b| b.as_bool()),
            e.CachedIsEnabled().map_or(true, |b| b.as_bool()),
            e.CachedIsOffscreen().is_ok_and(|b| b.as_bool()),
            e.CachedBoundingRectangle().ok(),
        )
    };
    let retangulo = caixa.filter(|r| r.right > r.left && r.bottom > r.top).map(|r| [r.left, r.top, r.right - r.left, r.bottom - r.top]);
    let com_valor = matches!(tipo, "campo" | "lista" | "documento" | "ajuste");
    let nome = [Some(nome), texto_de(e, UIA_HelpTextPropertyId), texto_de(e, UIA_AutomationIdPropertyId)].into_iter().flatten().find(|s| !s.trim().is_empty()).unwrap_or_default();
    Item {
        tipo,
        nome,
        valor: (com_valor && !senha).then(|| texto_de(e, UIA_ValueValuePropertyId)).flatten(),
        senha,
        so_leitura: com_valor && sim(e, UIA_ValueIsReadOnlyPropertyId),
        desativado: !ligado,
        fora_da_tela: fora,
        marcado: matches!(tipo, "caixa" | "botao").then(|| numero_de(e, UIA_ToggleToggleStatePropertyId)).flatten().map(|v| v == ToggleState_On.0),
        selecionado: sim(e, UIA_SelectionItemIsSelectedPropertyId),
        aberto: numero_de(e, UIA_ExpandCollapseExpandCollapseStatePropertyId).filter(|v| *v != ExpandCollapseState_LeafNode.0).map(|v| v != ExpandCollapseState_Collapsed.0),
        retangulo: if fora { None } else { retangulo },
    }
}

impl Leitura {
    fn padrao<T: Interface>(&self, n: usize, id: UIA_PATTERN_ID) -> Option<T> {
        // SAFETY: devolve nulo (Err) quando o controle não tem o padrão.
        unsafe { self.elementos[n].GetCurrentPatternAs::<T>(id).ok() }
    }

    /// Texto inteiro de um campo ou documento, até `max` caracteres.
    pub fn valor(&self, n: usize, max: usize) -> Option<String> {
        if self.itens[n].sensivel() {
            return None;
        }
        // SAFETY: leituras de padrões do próprio elemento.
        unsafe {
            if let Some(t) = self.padrao::<IUIAutomationTextPattern>(n, UIA_TextPatternId) {
                if let Ok(s) = t.DocumentRange().and_then(|r| r.GetText(max as i32)) {
                    return Some(s.to_string());
                }
            }
            self.padrao::<IUIAutomationValuePattern>(n, UIA_ValuePatternId).and_then(|v| v.CurrentValue().ok()).map(|s| s.to_string().chars().take(max).collect())
        }
    }

    fn preparar(&self, n: usize) {
        if let Some(s) = self.padrao::<IUIAutomationScrollItemPattern>(n, UIA_ScrollItemPatternId) {
            // SAFETY: só rola a lista até o item; falhar não impede a ação.
            let _ = unsafe { s.ScrollIntoView() };
        }
    }

    /// Clique: o gesto simples do controle (acionar, escolher, marcar ou abrir).
    pub fn clicar(&self, n: usize) -> Result<&'static str, String> {
        self.preparar(n);
        // SAFETY: padrões do próprio elemento, na thread que o leu.
        unsafe {
            if self.clicar_botao_nativo(n) {
                return Ok("clicado");
            }
            if self.itens[n].tipo == "caixa" {
                if let Some(p) = self.padrao::<IUIAutomationTogglePattern>(n, UIA_TogglePatternId) {
                    return feito(p.Toggle(), "alternado");
                }
            }
            // item de lista e aba: clicar é selecionar; acionar (duplo clique) é `abrir`
            if let Some(p) = self.padrao::<IUIAutomationSelectionItemPattern>(n, UIA_SelectionItemPatternId) {
                return feito(p.Select(), "selecionado");
            }
            if let Some(p) = self.padrao::<IUIAutomationInvokePattern>(n, UIA_InvokePatternId) {
                return feito(p.Invoke(), "clicado");
            }
            if let Some(p) = self.padrao::<IUIAutomationTogglePattern>(n, UIA_TogglePatternId) {
                return feito(p.Toggle(), "alternado");
            }
            if let Some(p) = self.padrao::<IUIAutomationExpandCollapsePattern>(n, UIA_ExpandCollapsePatternId) {
                let aberto = p.CurrentExpandCollapseState().map_err(falha)? == ExpandCollapseState_Expanded;
                return if aberto { feito(p.Collapse(), "fechado") } else { feito(p.Expand(), "aberto") };
            }
        }
        self.acao_padrao(n)
    }

    /// Botão clássico (Win32 e WinForms, com janela própria): o `Invoke` dele só volta quando o clique
    /// termina, então um botão que abre um diálogo prenderia o Orion. O clique vai pela fila do programa.
    fn clicar_botao_nativo(&self, n: usize) -> bool {
        if self.itens[n].tipo != "botao" {
            return false;
        }
        let Some((h, classe)) = self.controle_nativo(n) else { return false };
        // SAFETY: a mensagem não leva ponteiro.
        (classe == "button" || classe.contains(".button.")) && unsafe { PostMessageW(Some(h), BM_CLICK, WPARAM(0), LPARAM(0)) }.is_ok()
    }

    /// Janela própria do controle e a classe dela em minúsculas; `None` nos programas modernos.
    fn controle_nativo(&self, n: usize) -> Option<(HWND, String)> {
        let mut classe = [0u16; 128];
        // SAFETY: leituras do elemento e do handle.
        unsafe {
            let h = self.elementos[n].CurrentNativeWindowHandle().ok().filter(|h| !h.0.is_null())?;
            let c = GetClassNameW(h, &mut classe).max(0) as usize;
            Some((h, String::from_utf16_lossy(&classe[..c]).to_lowercase()))
        }
    }

    /// Lista clássica (Win32 e WinForms): não abre por UI Automation, então a opção é escolhida pelas
    /// mensagens da própria lista. `None` se o controle não é uma.
    fn selecionar_nativo(&self, n: usize, opcao: &str) -> Option<Result<&'static str, String>> {
        let (h, classe) = self.controle_nativo(n)?;
        if !(classe == "combobox" || classe.contains(".combobox.")) {
            return None;
        }
        let texto: Vec<u16> = opcao.encode_utf16().chain(std::iter::once(0)).collect();
        let enviar = |alvo: HWND, msg: u32, w: usize, l: isize| -> Option<isize> {
            let mut r = 0usize;
            // SAFETY: o Windows copia o texto de CB_FINDSTRINGEXACT para o outro processo; `texto` e `r`
            // vivem até a volta da chamada.
            let ok = unsafe { SendMessageTimeoutW(alvo, msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, PRAZO_MS, Some(&mut r)) };
            // o retorno das mensagens da lista tem 32 bits: -1 é "não achei"
            (ok.0 != 0).then_some(r as u32 as i32 as isize)
        };
        let Some(i) = enviar(h, CB_FINDSTRINGEXACT, usize::MAX, texto.as_ptr() as isize) else { return Some(Err("o programa não respondeu a tempo".into())) };
        if i < 0 {
            return Some(Err(SEM_OPCAO.into()));
        }
        if enviar(h, CB_SETCURSEL, i as usize, 0) != Some(i) {
            return Some(Err("o programa não aceitou a opção".into()));
        }
        // trocar por mensagem não avisa o programa; o aviso vai ao dono do controle, como no clique
        // SAFETY: leituras do handle.
        if let (Ok(dono), id) = unsafe { (GetParent(h), GetDlgCtrlID(h)) } {
            let _ = enviar(dono, WM_COMMAND, ((CBN_SELCHANGE as usize) << 16) | (id as usize & 0xFFFF), h.0 as isize);
        }
        Some(Ok("selecionado"))
    }

    /// Ação principal do item (o duplo clique): abrir o arquivo, a conversa, a pasta.
    pub fn abrir(&self, n: usize) -> Result<&'static str, String> {
        self.preparar(n);
        // SAFETY: idem `clicar`.
        unsafe {
            if let Some(p) = self.padrao::<IUIAutomationInvokePattern>(n, UIA_InvokePatternId) {
                return feito(p.Invoke(), "aberto");
            }
            if let Some(p) = self.padrao::<IUIAutomationExpandCollapsePattern>(n, UIA_ExpandCollapsePatternId) {
                return feito(p.Expand(), "aberto");
            }
        }
        self.acao_padrao(n)
    }

    fn acao_padrao(&self, n: usize) -> Result<&'static str, String> {
        let p = self.padrao::<IUIAutomationLegacyIAccessiblePattern>(n, UIA_LegacyIAccessiblePatternId).ok_or(SEM_PADRAO)?;
        // SAFETY: idem `clicar`.
        unsafe {
            if p.CurrentDefaultAction().map_or(true, |a| a.is_empty()) {
                return Err(SEM_PADRAO.into());
            }
            feito(p.DoDefaultAction(), "acionado")
        }
    }

    /// Troca o conteúdo do campo (ou acrescenta ao fim) e confere o que ficou.
    pub fn digitar(&self, n: usize, texto: &str, acrescentar: bool) -> Result<&'static str, String> {
        self.preparar(n);
        let p = self
            .padrao::<IUIAutomationValuePattern>(n, UIA_ValuePatternId)
            .ok_or("este campo não aceita texto por UI Automation: use enviar_teclas com o título da janela")?;
        // SAFETY: idem `clicar`.
        unsafe {
            if p.CurrentIsReadOnly().map_err(falha)?.as_bool() {
                return Err("o campo é só leitura".into());
            }
            let novo = if acrescentar { format!("{}{texto}", p.CurrentValue().map_err(falha)?) } else { texto.to_string() };
            p.SetValue(&BSTR::from(novo.as_str())).map_err(falha)?;
            let ficou = p.CurrentValue().map(|v| v.to_string()).unwrap_or_default();
            let igual = |t: &str| t.replace("\r\n", "\n").replace('\r', "\n").trim_end().to_string();
            if igual(&ficou) == igual(&novo) {
                Ok("digitado")
            } else {
                Ok("digitado, mas o campo mostra outro valor: confira")
            }
        }
    }

    /// Escolhe uma opção pelo nome exato numa lista (caixa de combinação).
    pub fn selecionar(&self, uia: &Uia, n: usize, opcao: &str) -> Result<&'static str, String> {
        if let Some(r) = self.selecionar_nativo(n, opcao) {
            return r;
        }
        self.preparar(n);
        let abre = self.padrao::<IUIAutomationExpandCollapsePattern>(n, UIA_ExpandCollapsePatternId);
        // SAFETY: idem `clicar`; a condição e os elementos vivem até o fim do bloco.
        unsafe {
            if let Some(a) = &abre {
                let _ = a.Expand();
                std::thread::sleep(Duration::from_millis(250));
            }
            let fechar = || {
                if let Some(a) = &abre {
                    let _ = a.Collapse();
                }
            };
            let r = (|| {
                let c = uia.0.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(opcao)).map_err(falha)?;
                // a lista aberta fica dentro do controle ou numa janela solta do mesmo programa
                let pid = self.elementos[n].CurrentProcessId().map_err(falha)?;
                let do_programa = uia.0.CreatePropertyCondition(UIA_ProcessIdPropertyId, &VARIANT::from(pid)).map_err(falha)?;
                let soltas = uia.0.GetRootElement().and_then(|r| r.FindAll(TreeScope_Children, &do_programa)).map_err(falha)?;
                let mut lugares = vec![self.elementos[n].clone()];
                lugares.extend((0..soltas.Length().unwrap_or(0)).filter_map(|i| soltas.GetElement(i).ok()).filter(|e| e.CurrentControlType().is_ok_and(|t| t != UIA_WindowControlTypeId)));
                for lugar in &lugares {
                    let achados = lugar.FindAll(TreeScope_Subtree, &c).map_err(falha)?;
                    for i in 0..achados.Length().map_err(falha)? {
                        let e = achados.GetElement(i).map_err(falha)?;
                        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
                            return feito(p.Select(), "selecionado");
                        }
                    }
                }
                Err(SEM_OPCAO.to_string())
            })();
            fechar();
            r
        }
    }
}

/// Retângulo da janela na tela (pixels físicos): `[esquerda, topo, largura, altura]`.
pub fn retangulo(j: &Janela) -> Option<[i32; 4]> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut r = RECT::default();
    // SAFETY: leitura sobre o handle; falha se a janela morreu.
    unsafe { GetWindowRect(HWND(j.hwnd as *mut _), &mut r) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some([r.left, r.top, r.right - r.left, r.bottom - r.top])
}

/// Traz a janela para a frente (F28.02: "vai para o Excel"). Confere depois se ela ficou em foco.
pub fn focar(j: &Janela) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    let h = HWND(j.hwnd as *mut _);
    // SAFETY: chamadas sobre um handle de topo vivo; o INPUT é só uma tecla sem efeito (0xE8, sem uso), o mesmo
    // truque de `enviar_teclas` para o Windows aceitar a troca de foco vinda de um processo em segundo plano.
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let tecla = |flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        let _ = SendInput(&[tecla(KEYBD_EVENT_FLAGS(0)), tecla(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(h);
        std::thread::sleep(Duration::from_millis(60));
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == j.pid {
            Ok(())
        } else {
            Err("o Windows não trouxe a janela para a frente".into())
        }
    }
}

/// Posição do cursor (pixels físicos).
pub fn cursor() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    // SAFETY: escreve só em `p`.
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
}

/// Clique por posição (F28.11), para programa sem texto acessível. Move o cursor de verdade: o Windows
/// marca a entrada como injetada, e o freio do modo ao vivo ignora o que vem marcado assim.
pub fn clicar_posicao(x: i32, y: i32) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, MOUSE_EVENT_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;
    let botao = |f: MOUSE_EVENT_FLAGS| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: f, time: 0, dwExtraInfo: 0 } } };
    // SAFETY: move o cursor e manda um clique; os INPUT vivem até a volta da chamada.
    unsafe {
        SetCursorPos(x, y).map_err(|e| format!("não consegui mover o cursor: {e}"))?;
        let n = SendInput(&[botao(MOUSEEVENTF_LEFTDOWN), botao(MOUSEEVENTF_LEFTUP)], std::mem::size_of::<INPUT>() as i32);
        if n == 2 {
            Ok(())
        } else {
            Err("o Windows recusou o clique (outra janela de administrador em foco?)".into())
        }
    }
}

/// Combinação de teclas (F28.02: "salva", "aperta Enter"): aperta na ordem e solta ao contrário. A entrada
/// sai marcada como injetada, e o freio do modo ao vivo não a conta como sua.
pub fn teclas(combo: &[u16]) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY};
    if combo.is_empty() || combo.len() > 4 {
        return Err("combinação de teclas inválida".into());
    }
    // setas, Home, End, PgUp, PgDn, Insert e Delete são teclas estendidas
    let estendida = |vk: u16| matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B);
    let tecla = |vk: u16, solta: bool| {
        let mut f = KEYBD_EVENT_FLAGS(0);
        if solta {
            f = KEYEVENTF_KEYUP;
        }
        if estendida(vk) {
            f = KEYBD_EVENT_FLAGS(f.0 | KEYEVENTF_EXTENDEDKEY.0);
        }
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: f, time: 0, dwExtraInfo: 0 } } }
    };
    let mut v: Vec<INPUT> = combo.iter().map(|k| tecla(*k, false)).collect();
    v.extend(combo.iter().rev().map(|k| tecla(*k, true)));
    // SAFETY: os INPUT vivem até a volta da chamada.
    let n = unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32) };
    if n as usize == v.len() {
        Ok(())
    } else {
        Err("o Windows recusou as teclas (janela de administrador em foco?)".into())
    }
}

/// Minimizar, maximizar, restaurar ou fechar a janela (fechar é o mesmo pedido do X: o programa pode perguntar).
pub fn janela_op(j: &Janela, op: &str) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_CLOSE};
    let h = HWND(j.hwnd as *mut _);
    // SAFETY: chamadas sobre um handle de topo; `reler` confere antes que ele é a mesma janela.
    unsafe {
        match op {
            "minimizar" => {
                let _ = ShowWindow(h, SW_MINIMIZE);
            }
            "maximizar" => {
                let _ = ShowWindow(h, SW_MAXIMIZE);
            }
            "restaurar" => {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            "fechar" => PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(|e| format!("não consegui fechar a janela: {e}"))?,
            _ => return Err(format!("operação de janela desconhecida: {op}")),
        }
    }
    Ok(())
}

const SEM_PADRAO: &str = "este item não aceita clique por UI Automation: use enviar_teclas com o título da janela";
const SEM_OPCAO: &str = "essa opção não existe na lista (o nome precisa ser exato)";
