//! "Isso?" e Click to Do (Ctrl+Alt+I, F20.02 e F20.05): o atalho fotografa o monitor do mouse, lê o
//! texto com a posição de cada palavra e a janela mostra a foto em tela cheia para você clicar.
//!
//! A captura fica só na memória do processo principal por 5 minutos, nunca em disco (o arquivo
//! temporário da captura fora do Windows é apagado na hora). Clicar num texto roda ações locais
//! (copiar, pesquisar na web, abrir link, escrever e-mail); arrastar escolhe uma área (copiar o texto,
//! salvar o recorte em Imagens/Orion/Recortes ou perguntar sobre ela). A imagem só sai do computador
//! quando você pergunta, e na primeira vez o núcleo ainda pede o aceite (REGRAS.md: tela e imagem não
//! saem do PC sem aval). No pânico, nada é enviado (`/ponte/explicar` recusa).
//!
//! Pedidos da janela: `isso_ultima` e `isso_capturar` → `{id,img,w,h,x,y,ocr,blocos}`;
//! `isso_perguntar {id,pergunta,aceito}` → `{texto}` ou `{aviso:"primeira_vez"}`;
//! `isso_acao {acao,texto}` → `{toast}`; `isso_area {x,y,w,h,acao}` → `{toast}`, `{texto}` ou `{id}`.
use crate::janela::Janela;
use base64::Engine;
use orion_core::click_to_do as ctd;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Quanto tempo a captura fica na memória do processo principal.
const VALIDADE: Duration = Duration::from_secs(300);
/// Idiomas do tesseract fora do Windows (no Windows valem os do perfil).
const IDIOMAS: &str = "por+eng";

#[derive(Clone)]
struct Ultima {
    /// Id da captura inteira na memória do núcleo (vazio se ficou grande demais para perguntar).
    id: String,
    jpeg: Vec<u8>,
    largura: u32,
    altura: u32,
    /// Canto do monitor fotografado na área de trabalho (a janela vai para ele em tela cheia).
    x: i32,
    y: i32,
    ocr: &'static str,
    linhas: Vec<ctd::LinhaOcr>,
    quando: Instant,
}

/// Última captura do atalho, ou o motivo da falha.
static ULTIMA: Mutex<Option<Result<Ultima, String>>> = Mutex::new(None);

/// Tira a foto da tela e guarda na memória. Chamada pelo atalho global (só no Windows) e pela paleta.
pub async fn capturar(api: &orion_client::net::Api) {
    let r = capturar_inner(api).await;
    *ULTIMA.lock() = Some(r);
}

async fn capturar_inner(api: &orion_client::net::Api) -> Result<Ultima, String> {
    let c = tokio::task::spawn_blocking(|| ctd::capturar(IDIOMAS)).await.map_err(|e| e.to_string())??;
    // a imagem inteira fica guardada no núcleo para a pergunta; grande demais, só a área pode ser perguntada
    let id = if c.jpeg.len() <= orion_ai::vision::MAX_IMAGEM {
        let v = api.post_bytes_json("/ponte/imagem", c.jpeg.clone()).await?;
        v["id"].as_str().filter(|s| !s.is_empty()).ok_or("o núcleo não guardou a captura")?.to_string()
    } else {
        String::new()
    };
    tracing::info!(target: "orion.audit", "click_to_do captura linhas={} ocr={}", c.linhas.len(), c.ocr);
    Ok(Ultima { id, jpeg: c.jpeg, largura: c.largura, altura: c.altura, x: c.x, y: c.y, ocr: c.ocr, linhas: c.linhas, quando: Instant::now() })
}

/// A captura em vigor (some depois de 5 minutos).
fn atual() -> Result<Ultima, String> {
    let mut g = ULTIMA.lock();
    if let Some(Ok(u)) = g.as_ref() {
        if u.quando.elapsed() > VALIDADE {
            *g = None;
        }
    }
    match g.clone() {
        None => Err("Nenhuma captura: aperte Ctrl+Alt+I de novo.".into()),
        Some(r) => r,
    }
}

fn para_janela(u: &Ultima) -> Value {
    let img = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&u.jpeg));
    json!({"id":u.id,"img":img,"w":u.largura,"h":u.altura,"x":u.x,"y":u.y,"ocr":u.ocr,"blocos":ctd::blocos(&u.linhas)})
}

fn num(arg: &Value, k: &str) -> f32 {
    arg[k].as_f64().unwrap_or(0.0) as f32
}

/// Ação local sobre um texto clicado. Só o texto vira argumento, e só depois de conferido.
pub(crate) fn acao_local(acao: &str, texto: &str) -> Result<Value, String> {
    let texto = texto.trim();
    if texto.is_empty() || texto.chars().count() > 20_000 {
        return Err("Esse texto não pode ser usado.".into());
    }
    let abrir = |url: &str| crate::janela_extras::webbrowser_open(url).map_err(|e| format!("Não consegui abrir: {:?}", e.kind()));
    let toast = match acao {
        "copiar" => {
            if !orion_core::tools::camera::copiar_area_de_transferencia(texto) {
                return Err("Não consegui copiar.".into());
            }
            "Copiado."
        }
        "pesquisar" => {
            abrir(&ctd::url_de_busca(texto))?;
            "Pesquisa aberta no navegador."
        }
        "abrir_link" => {
            let url = ctd::url_de(texto).ok_or("Isso não parece um link.")?;
            abrir(&url)?;
            "Link aberto no navegador."
        }
        "escrever_email" => {
            let m = ctd::mailto(texto).ok_or("Isso não parece um e-mail.")?;
            abrir(&m)?;
            "E-mail aberto."
        }
        _ => return Err("Ação desconhecida.".into()),
    };
    tracing::info!(target: "orion.audit", "click_to_do acao={acao}");
    Ok(json!({"toast": toast}))
}

impl Janela {
    pub(crate) async fn isso(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "isso_ultima" => atual().map(|u| para_janela(&u)),
            // pela paleta: a janela já saiu da frente; espera ela sumir antes da foto
            "isso_capturar" => {
                tokio::time::sleep(Duration::from_millis(450)).await;
                capturar(&self.api).await;
                atual().map(|u| para_janela(&u))
            }
            "isso_perguntar" => {
                let body = json!({"imagem_id":arg["id"].as_str().unwrap_or(""),"pergunta":arg["pergunta"].as_str().unwrap_or(""),
                    "aceito":arg["aceito"].as_bool().unwrap_or(false)});
                self.api.post("/ponte/explicar", body).await
            }
            "isso_acao" => acao_local(arg["acao"].as_str().unwrap_or(""), arg["texto"].as_str().unwrap_or("")),
            "isso_area" => self.isso_area(arg).await,
            "reuniao_ata" => self.api.post("/reunioes/ata", json!({"onde": arg["onde"].as_str().unwrap_or("")})).await,
            _ => return self.reuniao(op).await,
        })
    }

    /// Reunião (F20.06): cada pedido é um clique seu no cartão ou na pílula de gravação.
    async fn reuniao(&self, op: &str) -> Option<Result<Value, String>> {
        Some(match op {
            "reuniao_gravar" => self.api.post("/reunioes/gravar", json!({"consentimento": true})).await,
            "reuniao_parar" => self.api.post("/reunioes/parar", json!({})).await,
            "reuniao_dispensar" => self.api.post("/reunioes/dispensar", json!({})).await,
            "reuniao_esquecer" => self.api.post("/reunioes/esquecer", json!({})).await,
            "reuniao_pasta" => match self.api.get("/reunioes").await {
                Ok(v) => {
                    let pasta = std::path::PathBuf::from(v["pasta"].as_str().unwrap_or(""));
                    if pasta.as_os_str().is_empty() {
                        Err("Pasta das reuniões desconhecida.".into())
                    } else {
                        let _ = std::fs::create_dir_all(&pasta);
                        crate::janela_extras::webbrowser_open(&pasta.to_string_lossy()).map(|_| Value::Null).map_err(|e| format!("Não consegui abrir a pasta: {:?}", e.kind()))
                    }
                }
                Err(e) => Err(e),
            },
            _ => return None,
        })
    }

    async fn isso_area(&self, arg: &Value) -> Result<Value, String> {
        let u = atual()?;
        let (x, y, w, h) = (num(arg, "x"), num(arg, "y"), num(arg, "w"), num(arg, "h"));
        let acao = arg["acao"].as_str().unwrap_or("");
        match acao {
            "copiar_texto" | "texto" => {
                let t = ctd::texto_na_area(&u.linhas, x, y, w, h);
                if t.trim().is_empty() {
                    return Err("Não li texto nessa área.".into());
                }
                if acao == "texto" {
                    return Ok(json!({"texto": ctd::texto_para_chat(&t)}));
                }
                acao_local("copiar", &t)
            }
            "salvar" => {
                let pasta = ctd::pasta_recortes();
                let jpeg = u.jpeg.clone();
                let arq = tokio::task::spawn_blocking(move || {
                    let img = ctd::recortar(&jpeg, x, y, w, h)?;
                    ctd::salvar_recorte(&img, &pasta, chrono::Utc::now().timestamp_millis())
                })
                .await
                .map_err(|e| e.to_string())??;
                tracing::info!(target: "orion.audit", "click_to_do recorte_salvo");
                let nome = arq.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(json!({"toast": format!("Recorte salvo em Imagens/Orion/Recortes ({nome}).")}))
            }
            "perguntar" => {
                let jpeg = u.jpeg.clone();
                let recorte = tokio::task::spawn_blocking(move || ctd::recortar(&jpeg, x, y, w, h).and_then(|i| ctd::recorte_jpeg(&i))).await.map_err(|e| e.to_string())??;
                if recorte.len() > orion_ai::vision::MAX_IMAGEM {
                    return Err("A área é grande demais para perguntar; escolha uma menor.".into());
                }
                // fica na memória do núcleo; só sai quando você envia a pergunta
                let v = self.api.post_bytes_json("/ponte/imagem", recorte).await?;
                let id = v["id"].as_str().filter(|s| !s.is_empty()).ok_or("o núcleo não guardou o recorte")?;
                Ok(json!({"id": id}))
            }
            _ => Err("Ação desconhecida.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_captura_pede_o_atalho_de_novo() {
        *ULTIMA.lock() = None;
        assert!(atual().is_err());
        *ULTIMA.lock() = Some(Err("sem comando de captura".into()));
        assert_eq!(atual().err().as_deref(), Some("sem comando de captura"));
        let velha = Ultima { id: "x".into(), jpeg: vec![], largura: 1, altura: 1, x: 0, y: 0, ocr: "", linhas: vec![], quando: Instant::now() - VALIDADE - Duration::from_secs(1) };
        *ULTIMA.lock() = Some(Ok(velha));
        assert!(atual().is_err());
        assert!(ULTIMA.lock().is_none());
    }

    #[test]
    fn acao_local_confere_o_texto() {
        assert!(acao_local("abrir_link", "javascript:alert(1)").is_err());
        assert!(acao_local("escrever_email", "não é e-mail").is_err());
        assert!(acao_local("formatar_disco", "x").is_err());
        assert!(acao_local("copiar", "   ").is_err());
    }
}
