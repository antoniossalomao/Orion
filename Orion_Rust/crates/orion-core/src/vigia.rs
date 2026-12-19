//! Vigília local da câmera e presença (E11.2, E11.3, E11.9; REGRAS.md: a câmera só liga por pedido
//! seu, e cada uso fica registrado).
//!
//! Roda nos jobs quando `ORION_CAMERA_WATCH` ou `ORION_PRESENCE_ENABLED` estão ligados. Nunca chama
//! rede, nunca grava foto, nunca aprova ferramenta.

use crate::camera::foto_jpeg;
use crate::desk_presence::DeskCamera;
use crate::presenca::{bloquear_tela, ocioso_segundos, sinais_do_sistema, Presenca, Sinais};
use crate::rosto::Rostos;
use crate::screen_memory::{tela_bloqueada, ScreenMemory};
use crate::visao_local::{olhar_uma_vez, Avistamentos, Detector};
use orion_store::ops::Operations;
use orion_store::Store;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::Arc;

pub const CHAVE_BLOQUEIO: &str = "presenca:bloqueio";

pub fn acoes_de_presenca(
    memory: &Store,
    ops: Option<&Operations>,
    screen: Option<&ScreenMemory>,
    estado: &str,
    lock_enabled: bool,
    bloquear: &dyn Fn() -> bool,
) -> Vec<String> {
    let mut feitas = vec![];
    if estado == "ausente" {
        if let Some(s) = screen.filter(|s| !s.pausada()) {
            s.pausar(true);
            let _ = memory.meta_set("presenca:pausou_tela", Some("1"));
            feitas.push("tela_pausada".into());
        }
        if lock_enabled {
            let modo = memory.meta_get(CHAVE_BLOQUEIO).unwrap_or_default();
            if modo == "sempre" {
                if bloquear() {
                    feitas.push("tela_bloqueada".into());
                }
            } else if modo != "desativado" {
                if let Some(o) = ops {
                    let _ = o.notify(
                        "presenca",
                        "Você levantou — quer que eu bloqueie a tela da próxima vez? (`orion presenca confirmar` ativa; `orion presenca desfazer` desliga)",
                        Some("presenca:primeira"),
                        false,
                    );
                }
                feitas.push("perguntou_bloqueio".into());
            }
        }
    } else if estado == "presente" && memory.meta_get("presenca:pausou_tela").as_deref() == Some("1") {
        if let Some(s) = screen {
            s.pausar(false);
        }
        let _ = memory.meta_set("presenca:pausou_tela", None);
        feitas.push("tela_retomada".into());
    }
    feitas
}

pub type LerSinais = Arc<dyn Fn() -> Sinais + Send + Sync>;
pub type BloquearFn = Arc<dyn Fn() -> bool + Send + Sync>;

pub struct Vigia {
    pub memory: Arc<Store>,
    pub ops: Option<Arc<Operations>>,
    pub screen: Option<Arc<ScreenMemory>>,
    pub dispositivo: i32,
    pub watch_s: f64,
    pub detector: Option<Arc<Detector>>,
    pub avistamentos: Option<Arc<Avistamentos>>,
    pub presenca: Option<Arc<Presenca>>,
    pub rostos: Option<Arc<Rostos>>,
    pub bt_alvo: String,
    pub lock_enabled: bool,
    pub ler_sinais: Option<LerSinais>,
    pub bloquear: BloquearFn,
    /// Presença na mesa pela câmera (F18.05). Com ela, a presença roda no laço rápido
    /// (`tick_presenca`, a cada poucos segundos) e não mais na rodada de 60 s.
    pub desk: Option<Arc<DeskCamera>>,
    ultima_camera: Mutex<f64>,
    ultima_poda: Mutex<String>,
    /// Bluetooth lido no máximo a cada 60 s no laço rápido (no Windows cada leitura sobe um PowerShell).
    ultimo_bt: Mutex<(f64, Option<bool>)>,
}

impl Vigia {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        memory: Arc<Store>,
        ops: Option<Arc<Operations>>,
        screen: Option<Arc<ScreenMemory>>,
        dispositivo: i32,
        watch_s: u64,
        detector: Option<Arc<Detector>>,
        avistamentos: Option<Arc<Avistamentos>>,
        presenca: Option<Arc<Presenca>>,
        rostos: Option<Arc<Rostos>>,
        bt_alvo: &str,
        lock_enabled: bool,
    ) -> Self {
        Self {
            memory,
            ops,
            screen,
            dispositivo,
            watch_s: if watch_s > 0 { (watch_s.max(30)) as f64 } else { 0.0 },
            detector,
            avistamentos,
            presenca,
            rostos,
            bt_alvo: bt_alvo.into(),
            lock_enabled,
            ler_sinais: None,
            bloquear: Arc::new(bloquear_tela),
            desk: None,
            ultima_camera: Mutex::new(f64::NEG_INFINITY),
            ultima_poda: Mutex::new(String::new()),
            ultimo_bt: Mutex::new((f64::NEG_INFINITY, None)),
        }
    }

    pub fn com_mesa(mut self, desk: Option<Arc<DeskCamera>>) -> Self {
        self.desk = desk;
        self
    }

    /// Laço rápido da presença na mesa (F18.05): teclado/mouse e tela por chamada direta, Bluetooth em
    /// cache de 60 s e a câmera só quando falta o sinal do teclado. `None` sem presença na mesa.
    pub fn tick_presenca(&self) -> Option<Value> {
        let (pres, desk) = (self.presenca.as_ref()?, self.desk.as_ref()?);
        let agora = (self.memory.clock())();
        let mut sinais = match &self.ler_sinais {
            Some(f) => f(),
            None => {
                let bt = {
                    let mut c = self.ultimo_bt.lock();
                    if agora - c.0 >= 60.0 {
                        *c = (agora, crate::presenca::bt_perto(&self.bt_alvo));
                    }
                    c.1
                };
                Sinais { ocioso_s: ocioso_segundos(), bloqueada: tela_bloqueada(), bt_perto: bt, rosto_presente: None }
            }
        };
        let presente = pres.estado() == "presente";
        let sinal = desk.signal(agora, sinais.ocioso_s, presente, sinais.bloqueada);
        sinais.rosto_presente = sinal.face;
        // sem leitura confiável da câmera, vale o limite de minutos da presença antiga
        let limite = if sinal.reliable { desk.cfg.away_s } else { pres.away_s };
        let (estado, mudou) = pres.avaliar_com(sinais, limite);
        let mut rel = json!({"presenca": estado, "acoes": []});
        if mudou {
            let mut acoes = acoes_de_presenca(&self.memory, self.ops.as_deref(), self.screen.as_deref(), estado, self.lock_enabled, &*self.bloquear);
            // REGRAS.md: presença só pausa e retoma, cumprimenta; a janela esconde e mostra o Orion
            if estado == "ausente" {
                crate::desk_presence::left(agora);
                acoes.push("avisos_segurados".into());
            } else {
                crate::desk_presence::back(agora);
                acoes.push("cumprimentou".into());
            }
            tracing::info!(target: "orion.audit", "presenca_mudou estado={estado} origem=mesa acoes={acoes:?}");
            rel["acoes"] = json!(acoes);
        }
        Some(rel)
    }

    pub fn tick(&self, suspensa: bool) -> Value {
        let mut rel = json!({"objetos": [], "presenca": Value::Null, "acoes": []});
        if suspensa {
            return rel;
        }
        let agora = (self.memory.clock())();
        if let Some(av) = &self.avistamentos {
            let hoje = crate::util::local(agora).format("%Y%m%d").to_string();
            let mut p = self.ultima_poda.lock();
            if *p != hoje {
                *p = hoje;
                av.podar();
            }
        }
        let pode_camera = {
            let u = *self.ultima_camera.lock();
            self.watch_s > 0.0 && (agora - u) >= self.watch_s && tela_bloqueada() != Some(true)
        };
        if pode_camera {
            if let (Some(det), Some(av)) = (&self.detector, &self.avistamentos) {
                *self.ultima_camera.lock() = agora;
                rel["objetos"] = json!(olhar_uma_vez(self.dispositivo, det, av));
            }
        }
        if let Some(pres) = self.presenca.as_ref().filter(|_| self.desk.is_none()) {
            let sinais = match &self.ler_sinais {
                Some(f) => f(),
                None => sinais_padrao(&self.bt_alvo, self.rostos.as_deref(), self.dispositivo, pres.away_s),
            };
            let (estado, mudou) = pres.avaliar(sinais);
            rel["presenca"] = json!(estado);
            if mudou {
                let acoes = acoes_de_presenca(
                    &self.memory,
                    self.ops.as_deref(),
                    self.screen.as_deref(),
                    estado,
                    self.lock_enabled,
                    &*self.bloquear,
                );
                tracing::info!(target: "orion.audit", "presenca_mudou estado={estado} acoes={acoes:?}");
                rel["acoes"] = json!(acoes);
            }
        }
        rel
    }
}

pub fn sinais_padrao(bt_alvo: &str, rostos: Option<&Rostos>, dispositivo: i32, away_s: f64) -> Sinais {
    let ocioso = ocioso_segundos();
    let mut rosto_presente = None;
    if let (Some(r), Some(oc)) = (rostos, ocioso) {
        if oc >= away_s && r.disponivel() && r.cadastrado("antonio") {
            if let Ok(jpeg) = foto_jpeg(dispositivo, 6.0) {
                rosto_presente = r.e_voce(&jpeg, "antonio");
                tracing::info!(target: "orion.audit", "camera_presenca dispositivo={dispositivo} reconhecido={rosto_presente:?}");
            }
        }
    }
    sinais_do_sistema(bt_alvo, ocioso, rosto_presente)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vigia_pausa_e_retoma_tela_e_pede_confirmacao_no_primeiro_bloqueio() {
        let store = Arc::new(Store::open(":memory:").unwrap());
        let ops = Arc::new(Operations::new(store.clone()));
        let tela = Arc::new(ScreenMemory::new(store.clone(), 60, 7, vec![], vec![], true, "por+eng"));
        let bloqueios = Arc::new(Mutex::new(0usize));
        let SinaisRef(sinais) = SinaisRef(Arc::new(Mutex::new(Sinais { ocioso_s: Some(200.0), bloqueada: Some(false), bt_perto: None, rosto_presente: None })));
        struct SinaisRef(Arc<Mutex<Sinais>>);
        let mut v = Vigia::new(
            store.clone(),
            Some(ops.clone()),
            Some(tela.clone()),
            0,
            0,
            None,
            None,
            Some(Arc::new(Presenca::new(2))),
            None,
            "",
            true,
        );
        let s_clone = sinais.clone();
        v.ler_sinais = Some(Arc::new(move || *s_clone.lock()));
        let b_clone = bloqueios.clone();
        v.bloquear = Arc::new(move || {
            *b_clone.lock() += 1;
            true
        });
        let r1 = v.tick(false);
        assert_eq!(r1["presenca"], json!("ausente"));
        assert!(tela.pausada());
        assert_eq!(*bloqueios.lock(), 0);
        assert_eq!(r1["acoes"], json!(["tela_pausada", "perguntou_bloqueio"]));

        *sinais.lock() = Sinais { ocioso_s: Some(1.0), bloqueada: Some(false), bt_perto: None, rosto_presente: None };
        let r2 = v.tick(false);
        assert_eq!(r2["presenca"], json!("presente"));
        assert!(!tela.pausada());

        store.meta_set(CHAVE_BLOQUEIO, Some("sempre")).unwrap();
        *sinais.lock() = Sinais { ocioso_s: Some(200.0), bloqueada: Some(false), bt_perto: None, rosto_presente: None };
        let r3 = v.tick(false);
        assert_eq!(*bloqueios.lock(), 1);
        assert!(r3["acoes"].as_array().unwrap().contains(&json!("tela_bloqueada")));
    }

    #[test]
    fn presenca_na_mesa_esconde_ao_sair_e_cumprimenta_ao_voltar() {
        use crate::desk_presence::{subscribe, DeskConfig, DeskEvent, Seen};
        let _g = crate::desk_presence::TEST_EVENTS.lock();
        let relogio = Arc::new(Mutex::new(1000.0f64));
        let r = relogio.clone();
        let store = Arc::new(Store::open_with(":memory:", None, Arc::new(move || *r.lock())).unwrap());
        let tela = Arc::new(ScreenMemory::new(store.clone(), 60, 7, vec![], vec![], true, "por+eng"));
        let rosto = Arc::new(Mutex::new(true));
        let ro = rosto.clone();
        let grab: crate::desk_presence::Grab = Arc::new(move || {
            let seq = if *ro.lock() { 1 } else { 2 };
            Ok(Arc::new(crate::camera::GrayFrame { w: 8, h: 8, luma: vec![128; 64], seq, rgb: None }))
        });
        let classify: crate::desk_presence::Classify = Arc::new(|f: &crate::camera::GrayFrame| if f.seq == 1 { Seen::Face } else { Seen::Nobody });
        let mesa = DeskCamera::new(DeskConfig::new(90), grab, Arc::new(|| true), None).with_test_hooks(Arc::new(|_| {}), classify);
        let ocioso = Arc::new(Mutex::new(Some(2.0f64)));
        let oc = ocioso.clone();
        let mut v = Vigia::new(store.clone(), None, Some(tela.clone()), 0, 0, None, None, Some(Arc::new(Presenca::new(10))), None, "", false).com_mesa(Some(Arc::new(mesa)));
        v.ler_sinais = Some(Arc::new(move || Sinais { ocioso_s: *oc.lock(), bloqueada: Some(false), bt_perto: None, rosto_presente: None }));
        let rx = subscribe();
        // a rodada de 60 s não cuida mais da presença
        assert_eq!(v.tick(false)["presenca"], Value::Null);
        assert_eq!(v.tick_presenca().unwrap()["presenca"], json!("presente"));
        // parado lendo, com rosto: continua presente
        *ocioso.lock() = Some(60.0);
        *relogio.lock() = 1060.0;
        assert_eq!(v.tick_presenca().unwrap()["presenca"], json!("presente"));
        // levantou: duas leituras vazias e o limite de 90 s
        *rosto.lock() = false;
        for (t, oc) in [(1085.0, 85.0), (1110.0, 110.0)] {
            *relogio.lock() = t;
            *ocioso.lock() = Some(oc);
            v.tick_presenca();
        }
        assert_eq!(v.tick_presenca().unwrap()["presenca"], json!("ausente"));
        assert!(tela.pausada());
        assert!(crate::desk_presence::holding());
        crate::desk_presence::hold_one();
        // sentou: dois quadros com rosto
        *rosto.lock() = true;
        *relogio.lock() = 1200.0;
        *ocioso.lock() = Some(200.0);
        let rel = v.tick_presenca().unwrap();
        assert_eq!(rel["presenca"], json!("presente"));
        assert!(rel["acoes"].as_array().unwrap().contains(&json!("cumprimentou")));
        assert!(!tela.pausada());
        assert_eq!(rx.recv().unwrap(), DeskEvent::Left);
        assert_eq!(rx.recv().unwrap(), DeskEvent::Back { held: 1, away_s: 90.0 });
        crate::desk_presence::release();
    }
}
