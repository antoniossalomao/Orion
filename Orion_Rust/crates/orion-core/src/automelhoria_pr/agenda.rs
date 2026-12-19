//! Quando o PR automático roda: com a automelhoria ligada (F26.01), a chave "Abrir PRs" ligada, o
//! repositório configurado e o computador livre (F26.03). Um item por vez, dentro da vez dada pela pausa;
//! a vez interrompida para o motor na hora.
//!
//! Depois de um PR aberto ou de um descarte, a próxima tentativa espera 10 minutos; depois de adiar ou de
//! ser interrompido, uma hora; fila vazia, meia hora. O último resultado fica no banco para a página.

use super::ponte::FilaDaAutomelhoria;
use super::{motor_do_orion, Interrupcao, Resultado, REPO_PADRAO};
use crate::config::Settings;
use crate::self_improve::scan::SelfImprove;
use orion_store::Store;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Chave do `meta`: "Abrir PRs" ligado (`1`) ou desligado (`0`). Sem valor, vale `ORION_AUTOMELHORIA_PRS`.
pub const META_PRS: &str = "automelhoria:prs";
/// Último resultado (JSON), para a página.
pub const META_ULTIMO: &str = "automelhoria:prs:ultimo";
/// Confiança mínima para virar PR (acima do 0,6 que tira da observação).
pub const CONFIANCA_MINIMA: f64 = 0.7;

pub struct AgendaPrs {
    si: Arc<SelfImprove>,
    memory: Arc<Store>,
    settings: Settings,
    delegator: Option<Arc<orion_ai::delegate::Delegator>>,
    parar: Arc<AtomicBool>,
    rodando: Mutex<Option<String>>,
    acordar: tokio::sync::Notify,
}

/// Endereço no GitHub do repositório local da automelhoria (pelo `origin`).
pub fn url_do_repo(local: Option<&std::path::Path>) -> Option<String> {
    match local {
        Some(p) => crate::github::repo_do_projeto(p).map(|r| format!("https://github.com/{}", r.slug())),
        None => Some(REPO_PADRAO.to_string()),
    }
}

impl AgendaPrs {
    pub fn new(si: Arc<SelfImprove>, memory: Arc<Store>, settings: Settings, delegator: Option<Arc<orion_ai::delegate::Delegator>>) -> Arc<Self> {
        Arc::new(AgendaPrs { si, memory, settings, delegator, parar: Arc::new(AtomicBool::new(false)), rodando: Mutex::new(None), acordar: tokio::sync::Notify::new() })
    }

    pub fn ligada(&self) -> bool {
        match self.memory.meta_get(META_PRS).as_deref() {
            Some("1") => true,
            Some(_) => false,
            None => self.settings.automelhoria_prs,
        }
    }

    /// Liga ou desliga (pedido seu, pela tela com login).
    pub fn set_ligada(&self, on: bool) {
        let _ = self.memory.meta_set(META_PRS, Some(if on { "1" } else { "0" }));
        if on {
            self.acordar.notify_waiters();
        }
    }

    /// O que falta para rodar (vazio: pode rodar).
    pub fn falta(&self) -> Option<&'static str> {
        if !self.ligada() {
            return Some("desligado");
        }
        if !self.si.enabled() {
            return Some("a automelhoria está desligada");
        }
        if self.si.queue.repo().is_none() {
            return Some("falta a pasta do repositório do Orion");
        }
        if self.delegator.is_none() {
            return Some("nenhuma CLI de assinatura configurada");
        }
        None
    }

    pub fn status(&self) -> Value {
        let ultimo: Value = self.memory.meta_get(META_ULTIMO).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        json!({
            "enabled": self.ligada(),
            "missing": self.falta(),
            "running": *self.rodando.lock(),
            "agent": self.settings.automelhoria_agente,
            "max_open": self.settings.automelhoria_max_prs,
            "last": ultimo,
        })
    }

    pub fn stop(&self) {
        self.parar.store(true, Ordering::SeqCst);
        self.acordar.notify_waiters();
    }

    pub fn start(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            while !me.parar.load(Ordering::Relaxed) {
                let mut espera = Duration::from_secs(30 * 60);
                if me.falta().is_none() {
                    me.si.pause.wait_free(&me.parar).await;
                    if me.parar.load(Ordering::Relaxed) {
                        return;
                    }
                    if let (None, Ok(vez)) = (me.falta(), me.si.pause.request("PR automático")) {
                        let m2 = me.clone();
                        let rt = tokio::runtime::Handle::current();
                        let vez = Arc::new(vez);
                        let r = tokio::task::spawn_blocking(move || m2.uma_vez(vez, rt)).await.ok().flatten();
                        espera = match r {
                            Some(Resultado::Aberto { .. } | Resultado::Descartado { .. }) => Duration::from_secs(10 * 60),
                            Some(_) => Duration::from_secs(60 * 60),
                            None => Duration::from_secs(30 * 60),
                        };
                    } else {
                        espera = Duration::from_secs(5 * 60);
                    }
                }
                tokio::select! {
                    _ = tokio::time::sleep(espera) => {}
                    _ = me.acordar.notified() => {}
                }
            }
        });
    }

    /// Um item, dentro da vez. `None`: fila vazia ou nada a fazer.
    fn uma_vez(&self, vez: Arc<crate::self_improve::pause::Turn>, rt: tokio::runtime::Handle) -> Option<Resultado> {
        let delegator = self.delegator.clone()?;
        let Some(url) = url_do_repo(self.si.repo_path().as_deref()) else {
            self.guardar(None, &Resultado::Adiado { motivo: "o repositório do Orion não aponta para o GitHub".into() });
            return Some(Resultado::Adiado { motivo: String::new() });
        };
        let parar: Arc<dyn Interrupcao> = vez;
        let motor = match motor_do_orion(&self.settings, delegator, &url, parar, rt) {
            Ok(m) => m,
            Err(e) => {
                let r = Resultado::Adiado { motivo: e };
                self.guardar(None, &r);
                return Some(r);
            }
        };
        let fila = FilaDaAutomelhoria { queue: self.si.queue.clone(), confianca_minima: CONFIANCA_MINIMA };
        let item = fila_proximo(&fila)?;
        *self.rodando.lock() = Some(item.titulo.clone());
        let r = motor.rodar(&item);
        super::Fila::concluir(&fila, &item.id, &r);
        *self.rodando.lock() = None;
        self.guardar(Some(&item), &r);
        Some(r)
    }

    fn guardar(&self, item: Option<&super::Item>, r: &Resultado) {
        let url = if let Resultado::Aberto { url, .. } = r { url.clone() } else { String::new() };
        let v = json!({
            "when": self.memory.now(),
            "title": item.map(|i| i.titulo.clone()),
            "category": item.map(|i| i.categoria.rotulo()),
            "state": r.estado(),
            "reason": r.motivo(),
            "url": url,
        });
        let _ = self.memory.meta_set(META_ULTIMO, Some(&v.to_string()));
        tracing::info!(target: "orion.audit", "automelhoria_pr_{}", r.estado());
    }
}

fn fila_proximo(f: &FilaDaAutomelhoria) -> Option<super::Item> {
    super::Fila::proximo(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_do_repo_pelo_origin() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join(".git")).unwrap();
        std::fs::write(d.path().join(".git/config"), "[remote \"origin\"]\n\turl = git@github.com:dono/Orion.git\n").unwrap();
        assert_eq!(url_do_repo(Some(d.path())).as_deref(), Some("https://github.com/dono/Orion"));
        assert_eq!(url_do_repo(None).as_deref(), Some(REPO_PADRAO));
        let sem = tempfile::tempdir().unwrap();
        assert_eq!(url_do_repo(Some(sem.path())), None);
    }
}
