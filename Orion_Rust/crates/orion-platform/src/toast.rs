//! Notificação do Windows com botões. O clique volta por uma função dentro deste processo: nada do pedido
//! vai para a linha de comando, para o registro nem para outro programa, e uma notificação que sobrou de
//! outra abertura do Orion não faz nada (REGRAS.md: confirmação fora de banda (canal autenticado)).
use std::path::Path;

/// Identidade das notificações do Orion no Windows (nome e ícone em `HKCU\Software\Classes\AppUserModelId`).
/// O desinstalador apaga esta mesma chave (`orion-setup`, `register.rs`).
pub const APP_ID: &str = "Obelyx.Orion";

pub struct Toast<'a> {
    /// Identifica a notificação para tirá-la depois (até 64 caracteres).
    pub tag: &'a str,
    pub title: &'a str,
    /// Linha principal (até 3 linhas na tela) e linha de apoio (1 linha).
    pub body: &'a str,
    pub note: &'a str,
    /// (rótulo, ação) de cada botão, na ordem.
    pub buttons: &'a [(&'a str, &'a str)],
    /// Ação do clique fora dos botões.
    pub click: &'a str,
    /// Quando some da Central de Ações (segundos desde 1970).
    pub expires_at: f64,
}

/// Texto como conteúdo ou atributo XML; o que o XML não aceita vira espaço.
fn escape(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// O som fica com o Orion (coluna Som de Configurações › Geral › Avisos), por isso a notificação é muda.
fn xml(t: &Toast) -> String {
    let note = if t.note.is_empty() { String::new() } else { format!("<text hint-maxLines=\"1\">{}</text>", escape(t.note)) };
    let buttons: String = t.buttons.iter().map(|(label, action)| format!("<action content=\"{}\" arguments=\"{}\"/>", escape(label), escape(action))).collect();
    format!(
        "<toast launch=\"{}\" duration=\"long\"><visual><binding template=\"ToastGeneric\"><text hint-maxLines=\"2\">{}</text><text hint-maxLines=\"3\">{}</text>{note}</binding></visual><actions>{buttons}</actions><audio silent=\"true\"/></toast>",
        escape(t.click), escape(t.title), escape(t.body),
    )
}

#[cfg(windows)]
mod native {
    use super::{Toast, APP_ID};
    use std::collections::{HashMap, HashSet};
    use std::path::Path;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use windows::core::{IInspectable, Interface, HSTRING};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::{DateTime, IReference, PropertyValue, TypedEventHandler};
    use windows::UI::Notifications::{NotificationMirroring, ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs, ToastNotification, ToastNotificationManager};

    /// Notificações na tela ou na Central de Ações: sem guardar o objeto, o clique não chega aqui.
    static SHOWN: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);

    fn shown() -> MutexGuard<'static, Option<HashMap<String, ToastNotification>>> {
        SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn forget(tag: &str) -> bool {
        let old = shown().as_mut().and_then(|m| m.remove(tag));
        old.is_some()
    }

    fn remove(tag: &str) {
        if let Ok(h) = ToastNotificationManager::History() {
            let _ = h.RemoveGroupedTagWithId(&HSTRING::from(tag), &HSTRING::from("orion"), &HSTRING::from(APP_ID));
        }
    }

    pub fn register(icon: Option<&Path>) -> Result<(), String> {
        let key = windows_registry::CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{APP_ID}")).map_err(|e| e.to_string())?;
        key.set_string("DisplayName", "Orion").map_err(|e| e.to_string())?;
        if let Some(i) = icon {
            key.set_string("IconUri", i.to_string_lossy().as_ref()).map_err(|e| e.to_string())?;
        }
        // sobras de outra abertura: os pedidos delas não existem mais
        if let Ok(h) = ToastNotificationManager::History() {
            let _ = h.ClearWithId(&HSTRING::from(APP_ID));
        }
        Ok(())
    }

    pub fn show(t: &Toast, on_action: impl Fn(String) + Send + Sync + 'static) -> Result<(), String> {
        let run = || -> windows::core::Result<()> {
            let doc = XmlDocument::new()?;
            doc.LoadXml(&HSTRING::from(super::xml(t)))?;
            let toast = ToastNotification::CreateToastNotification(&doc)?;
            toast.SetTag(&HSTRING::from(t.tag))?;
            toast.SetGroup(&HSTRING::from("orion"))?;
            // não vai para outros aparelhos da conta
            toast.SetNotificationMirroring(NotificationMirroring::Disabled)?;
            // `DateTime` conta blocos de 100 ns desde 1601
            let when = DateTime { UniversalTime: ((t.expires_at + 11_644_473_600.0) * 1e7) as i64 };
            toast.SetExpirationTime(&PropertyValue::CreateDateTime(when)?.cast::<IReference<DateTime>>()?)?;
            let tag = t.tag.to_string();
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
                let action = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok()).map(|a| a.to_string());
                // só o primeiro clique vale
                if let (Some(action), true) = (action, forget(&tag)) {
                    remove(&tag);
                    on_action(action);
                }
                Ok(())
            }))?;
            let tag = t.tag.to_string();
            toast.Dismissed(&TypedEventHandler::<ToastNotification, ToastDismissedEventArgs>::new(move |_, args| {
                // tempo esgotado só recolhe para a Central de Ações, onde os botões continuam valendo
                if args.as_ref().and_then(|a| a.Reason().ok()) == Some(ToastDismissalReason::UserCanceled) {
                    forget(&tag);
                }
                Ok(())
            }))?;
            let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?;
            shown().get_or_insert_with(HashMap::new).insert(t.tag.to_string(), toast.clone());
            notifier.Show(&toast).inspect_err(|_| {
                forget(t.tag);
            })
        };
        run().map_err(|e| e.to_string())
    }

    pub fn keep_only(tags: &HashSet<String>) {
        let gone: Vec<String> = shown().as_ref().map(|m| m.keys().filter(|k| !tags.contains(*k)).cloned().collect()).unwrap_or_default();
        for tag in gone {
            forget(&tag);
            remove(&tag);
        }
    }

    pub fn text_scale() -> u32 {
        windows_registry::CURRENT_USER.open(r"Software\Microsoft\Accessibility").and_then(|k| k.get_u32("TextScaleFactor")).unwrap_or(100).clamp(100, 225)
    }
}

/// Registra o nome e o ícone do Orion para as notificações e limpa as que sobraram de outra abertura.
#[cfg(windows)]
pub fn register(icon: Option<&Path>) -> Result<(), String> {
    native::register(icon)
}
#[cfg(not(windows))]
pub fn register(_icon: Option<&Path>) -> Result<(), String> {
    Err("notificação com botões só existe no Windows".into())
}

/// Mostra a notificação. `on_action` recebe a ação do botão clicado, uma vez só, numa thread do Windows.
#[cfg(windows)]
pub fn show(t: &Toast, on_action: impl Fn(String) + Send + Sync + 'static) -> Result<(), String> {
    native::show(t, on_action)
}
#[cfg(not(windows))]
pub fn show(t: &Toast, _on_action: impl Fn(String) + Send + Sync + 'static) -> Result<(), String> {
    let _ = xml(t);
    Err("notificação com botões só existe no Windows".into())
}

/// Tira da tela e da Central de Ações as notificações que não estão em `tags`.
#[cfg(windows)]
pub fn keep_only(tags: &std::collections::HashSet<String>) {
    native::keep_only(tags)
}
#[cfg(not(windows))]
pub fn keep_only(_tags: &std::collections::HashSet<String>) {}

/// "Tamanho do texto" da Acessibilidade do Windows, em % (100 a 225): também aumenta a notificação.
#[cfg(windows)]
pub fn text_scale() -> u32 {
    native::text_scale()
}
#[cfg(not(windows))]
pub fn text_scale() -> u32 {
    100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_do_pedido_nao_vira_botao() {
        let x = xml(&Toast {
            tag: "a",
            title: "Aprovar?",
            body: "cmd: \"</text><action content='x' arguments='aprovar'/>\u{0}",
            note: "",
            buttons: &[("Negar", "negar")],
            click: "abrir",
            expires_at: 0.0,
        });
        assert_eq!(x.matches("<action ").count(), 1);
        assert_eq!(x.matches("<text").count(), 2);
        assert!(x.contains("&lt;/text&gt;&lt;action content=&apos;x&apos;"));
        assert!(!x.contains('\u{0}'));
    }
}
