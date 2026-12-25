//! Quadros da câmera para o HUD e o painel de câmera da janela Dioxus.
//! O núcleo entrega pixels RGBA; a interface recebe um JPEG em `data:` URL (leve para a ponte JSON).
//! Também a luz da câmera e a linha de estado das Configurações (F18.06).
use crate::janela::Janela;
use base64::Engine;
use orion_client::net::{CameraSnapshot, FacePreview};
use serde_json::{json, Value};

fn jpeg_url(w: u32, h: u32, rgba: &[u8]) -> Option<String> {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70).encode_image(&rgb).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
}

fn pontos(p: &Option<Vec<[f32; 2]>>) -> Value {
    p.as_ref().map(|v| json!(v)).unwrap_or(Value::Null)
}

pub fn frame_face(f: &FacePreview) -> Value {
    json!({"w":f.w,"h":f.h,"img":jpeg_url(f.w, f.h, &f.rgba),"face":f.face,"confidence":f.confidence,"cpu":f.cpu,
        "landmarks":pontos(&f.landmarks),"accel":f.accel,"infer_ms":f.infer_ms})
}

pub fn frame_camera(c: &CameraSnapshot) -> Value {
    let objetos: Vec<Value> = c.objects.iter().map(|o| json!({"label":o.label,"confidence":o.confidence,"bbox":o.bbox})).collect();
    json!({"w":c.w,"h":c.h,"img":jpeg_url(c.w, c.h, &c.rgba),"face":c.face,"hand":pontos(&c.hand),"landmarks":pontos(&c.face_landmarks),
        "objects":objetos,"cpu":c.cpu,"accel":c.accel,"infer_ms":c.infer_ms,"face_accel":c.face_accel,"object_accel":c.object_accel,
        "object_ms":c.object_ms,"awake":c.awake,"note":c.note})
}

/// F18.06: linha de estado da câmera em Configurações › Voz e câmera, a partir de `/camera/privacidade`.
pub fn linhas_luz(c: &Value) -> Value {
    let liberada = c["liberada"].as_bool().unwrap_or(true);
    let ligada = c["ligada"].as_bool().unwrap_or(false);
    let (desc, badge) = if c["panico"].as_bool().unwrap_or(false) {
        ("Modo pânico ativo: a câmera fica cortada até você sair dele", "cortada")
    } else if !liberada {
        ("Cortada pela chave geral. Nada liga até você liberar.", "cortada")
    } else if ligada {
        (if usa_video(c) { "Ligada agora, com vídeo ao vivo" } else { "Ligada agora para uma foto" }, "ligada")
    } else {
        ("Desligada. Liga só quando um recurso pede.", "desligada")
    };
    json!([{"title": "Câmera agora", "desc": desc, "badge": badge, "tone": "plain"}])
}

fn usa_video(c: &Value) -> bool {
    c["usos"].as_array().is_some_and(|u| u.iter().any(|x| x == "stream"))
}

/// F18.06: luz da câmera para a janela, lida direto do núcleo (mesmo processo) a cada leitura das camadas.
pub fn luz() -> Value {
    let c = orion_core::camera_privacy::status();
    json!({"on": c.in_use, "allowed": c.allowed, "video": c.uses.contains(&orion_core::camera_privacy::UseKind::Stream)})
}

impl Janela {
    pub(crate) async fn face_preview(&self, session: &str) -> Value {
        match self.api.face_id_preview(session).await {
            Some(f) => frame_face(&f),
            None => Value::Null,
        }
    }

    /// Camada de câmera: só há painel enquanto o módulo de câmera está aberto no núcleo e a conversa por voz ao vivo.
    pub(crate) async fn overlay_estado(&self) -> Value {
        let camera = match self.api.camera_poll().await {
            Some(c) => {
                if let Some(g) = c.gestures.last() {
                    *self.gesto.lock() = Some(g.clone());
                }
                json!({"frame":frame_camera(&c),"gesture":self.gesto.lock().clone(),"error":null})
            }
            None => {
                self.gesto.lock().take();
                Value::Null
            }
        };
        // F20.06: sugestão de gravar, gravação em andamento e ata (lido no mesmo processo, sem rede)
        let reuniao = self.api.get("/reunioes").await.unwrap_or(Value::Null);
        let audio = self.audio().await;
        let nivel = crate::janela_voz::nivel(&audio);
        json!({"voice":crate::janela_voz::pilula(&audio, nivel),"mic":crate::janela_voz::ditado(&audio, nivel),"camera":camera,"camera_light":luz(),"reuniao":reuniao})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_da_luz_segue_chave_uso_e_panico() {
        let badge = |v: Value| linhas_luz(&v)[0]["badge"].as_str().unwrap().to_string();
        assert_eq!(badge(json!({"liberada":true,"ligada":false,"usos":[]})), "desligada");
        assert_eq!(badge(json!({"liberada":true,"ligada":true,"usos":["stream"]})), "ligada");
        assert_eq!(badge(json!({"liberada":false,"ligada":false,"usos":[]})), "cortada");
        assert_eq!(badge(json!({"liberada":true,"ligada":false,"usos":[],"panico":true})), "cortada");
        assert!(linhas_luz(&json!({"liberada":true,"ligada":true,"usos":["photo"]}))[0]["desc"].as_str().unwrap().contains("foto"));
    }
}
