//! Segundo plano da janela Dioxus: bandeja, atalhos globais, palavra de ativação e outra instância.
//! Fecha a janela e o Orion continua na bandeja; um atalho ou clique reabre. Só no Windows (fora dele, fechar encerra).
//! A bandeja roda numa thread própria com o laço de mensagens que os atalhos exigem (`orion_platform::spawn_shell`).
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use parking_lot::Mutex;
use std::sync::Arc;

/// Leva avisos à janela aberta ou, com ela fechada, acorda o laço que a reabre.
pub struct Despacho {
    ativa: Mutex<Option<Sender<Value>>>,
    acordar_tx: Sender<Value>,
    pub acordar_rx: Mutex<Receiver<Value>>,
    sair: AtomicBool,
}

impl Despacho {
    pub fn novo() -> Arc<Self> {
        let (tx, rx) = channel();
        Arc::new(Self { ativa: Mutex::new(None), acordar_tx: tx, acordar_rx: Mutex::new(rx), sair: AtomicBool::new(false) })
    }

    /// `nome`: `mostrar`, `mini`, `captura`, `painel`, `aprovacoes` ou `sair`.
    pub fn avisar(&self, nome: &str) {
        if nome == "sair" {
            self.sair.store(true, Ordering::Relaxed);
        }
        let ev = json!({"ev":"acao","nome":nome});
        if let Some(tx) = self.ativa.lock().as_ref() {
            if tx.send(ev.clone()).is_ok() {
                return;
            }
        }
        let _ = self.acordar_tx.send(ev);
    }

    pub fn definir_ativa(&self, tx: Option<Sender<Value>>) {
        *self.ativa.lock() = tx;
    }

    pub fn saindo(&self) -> bool {
        self.sair.load(Ordering::Relaxed)
    }
}

/// Bandeja e atalhos globais registrados nesta abertura (as Configurações mostram o estado real).
pub static ATALHOS_ATIVOS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Liga bandeja, atalhos e o pulso de ativação. Devolve `false` quando não há bandeja (fora do Windows ou atalho em uso).
pub fn iniciar(api: orion_client::net::Api, rt: tokio::runtime::Handle, d: Arc<Despacho>) -> bool {
    #[cfg(windows)]
    {
        // atalhos personalizados (atalhos.txt) valem também nos globais
        orion_client::keys::enable_persistence();
        let combos = orion_client::keys::GLOBAL.map(|a| orion_client::keys::effective(a.id));
        let t = orion_client::i18n::text;
        let labels = [t("Abrir mini barra"), t("Captura rápida"), t("Isso?"), t("Orçamento e rotinas"), t("Pânico — cortar tudo"), t("Sair do Orion"), t("Modo ao vivo")].map(|s| s.to_string());
        // F18.06: luz da câmera e "Cortar câmera" na bandeja, lidos do núcleo (mesmo processo)
        let camera = orion_platform::CameraTray {
            status: Arc::new(luz_da_bandeja),
            tooltip_on: format!("Orion — {}", t("Câmera ligada")),
            cut: t("Cortar câmera").to_string(),
            cut_done: t("Câmera cortada (libere em Configurações)").to_string(),
        };
        let rx = match orion_platform::spawn_shell(labels, combos.map(|c| c.to_string()), Some(camera)) {
            Ok(rx) => rx,
            Err(e) => {
                eprintln!("bandeja indisponível: {e}");
                return false;
            }
        };
        ATALHOS_ATIVOS.store(true, Ordering::Relaxed);
        std::thread::spawn(move || loop {
            while let Ok(a) = rx.try_recv() {
                use orion_platform::DesktopAction as A;
                match a {
                    A::MiniBar => d.avisar("mini"),
                    A::QuickCapture => d.avisar("captura"),
                    // "Isso?": fotografa a tela antes de trazer a janela, e a janela pergunta o que você quer saber
                    A::Isso => {
                        let (api, d) = (api.clone(), d.clone());
                        rt.spawn(async move {
                            crate::janela_isso::capturar(&api).await;
                            d.avisar("isso");
                        });
                    }
                    A::Budget => d.avisar("painel"),
                    // F28: abre ou encerra o modo ao vivo (gesto seu; nunca por voz nem pelo modelo)
                    A::LiveMode => {
                        let api = api.clone();
                        rt.spawn(async move {
                            if let Err(e) = api.post("/ao-vivo/alternar", serde_json::json!({})).await {
                                let _ = orion_core::tools::system_tools::notificar("Orion", &format!("Modo ao vivo: {e}"), false, std::time::Duration::from_secs(10));
                            }
                        });
                    }
                    A::Panic => {
                        let api = api.clone();
                        rt.spawn(async move {
                            let _ = api.panico();
                        });
                    }
                    A::CutCamera => cortar_camera(),
                    A::Exit => d.avisar("sair"),
                }
            }
            match api.acordar() {
                Some(orion_client::net::Acordar::Voz) => d.avisar("mini"),
                Some(orion_client::net::Acordar::Janela) => d.avisar("mostrar"),
                None => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        });
        true
    }
    #[cfg(not(windows))]
    {
        let _ = (api, rt, d);
        false
    }
}

/// Estado da câmera para a bandeja (F18.06).
#[cfg(windows)]
fn luz_da_bandeja() -> orion_platform::CameraLight {
    let c = orion_core::camera_privacy::status();
    orion_platform::CameraLight { on: c.in_use, allowed: c.allowed }
}

/// "Cortar câmera" da bandeja: o mesmo corte do botão da luz e das Configurações, sem precisar da janela nem do
/// login, porque só restringe (liberar de novo exige as Configurações com login). Fecha o módulo de câmera aberto.
/// (REGRAS.md: a câmera só liga por pedido seu, e cada uso fica registrado.)
#[cfg(windows)]
fn cortar_camera() {
    if let Err(e) = orion_core::camera_privacy::set_camera_allowed(false) {
        tracing::warn!("chave da câmera não foi gravada: {e}");
    }
    crate::camera_module::close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aviso_vai_a_janela_aberta_ou_acorda_o_laco() {
        let d = Despacho::novo();
        d.avisar("mostrar");
        assert_eq!(d.acordar_rx.lock().try_recv().unwrap()["nome"], "mostrar");
        let (tx, rx) = channel();
        d.definir_ativa(Some(tx));
        d.avisar("captura");
        assert_eq!(rx.try_recv().unwrap()["nome"], "captura");
        assert!(d.acordar_rx.lock().try_recv().is_err());
        d.avisar("sair");
        assert!(d.saindo());
    }

    #[cfg(windows)]
    #[test]
    fn bandeja_le_a_luz_do_nucleo() {
        let luz = luz_da_bandeja();
        let c = orion_core::camera_privacy::status();
        assert_eq!((luz.on, luz.allowed), (c.in_use, c.allowed));
    }
}
