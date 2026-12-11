//! Quadros da câmera para o HUD e o painel de câmera da janela Dioxus.
//! O núcleo entrega pixels RGBA; a interface recebe um JPEG em `data:` URL (leve para a ponte JSON).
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
        json!({"voice":crate::janela_voz::pilula(&self.audio().await),"camera":camera})
    }
}
