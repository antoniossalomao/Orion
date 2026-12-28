//! Biblioteca de resultados, imagens, modos, privacidade, atividade, avisos, lembretes e tela.

use crate::estado::Estado;
use crate::http::*;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::response::Response;
use axum::Json;
use chrono::{Local, TimeZone};
use orion_core::resultados::{extensao, previa_imagem, PREVIA_PDF, PREVIA_TEXTO};
use orion_store::{with_scope, DataScope};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::LazyLock;

static NOME_IMAGEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^img-\d{9,12}-[0-9a-f]{8}\.(png|jpg|webp)$").unwrap());

fn previa(nome: &str) -> Value {
    let ext = extensao(std::path::Path::new(nome));
    if PREVIA_TEXTO.contains(&ext.as_str()) {
        json!("texto")
    } else if previa_imagem(&ext).is_some() {
        json!("imagem")
    } else if ext == PREVIA_PDF {
        json!("pdf")
    } else {
        Value::Null
    }
}

#[derive(Deserialize)]
pub struct ProjetoQ {
    projeto: Option<String>,
}

pub async fn listar_resultados(_: Admin, State(st): State<Estado>, Query(q): Query<ProjetoQ>) -> ApiResult<Json<Value>> {
    let itens: Vec<Value> = st
        .memory
        .list_artifacts(q.projeto.as_deref(), 100)?
        .iter()
        .map(|a| {
            json!({
                "id": a["id"], "nome": a["name"], "tipo": a["kind"], "versao": a["version"], "anterior": a["parent_id"],
                "bytes": a["bytes"], "ferramenta": a["tool"], "conversa": a["sessao_titulo"], "sessao_id": a["session_id"],
                "projeto_id": a["project_id"], "criado": iso(a["created_at"].as_f64().unwrap_or(0.0)),
                "previa": previa(a["name"].as_str().unwrap_or("")),
            })
        })
        .collect();
    Ok(Json(json!({"total": itens.len(), "resultados": itens})))
}

pub async fn previa_de_texto(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>) -> ApiResult<Json<Value>> {
    let Some(caminho) = st.biblioteca.caminho(rid) else { return erro(404, "resultado não encontrado") };
    if !PREVIA_TEXTO.contains(&extensao(&caminho).as_str()) {
        return erro(415, "sem prévia de texto para este tipo (baixe o arquivo)");
    }
    let texto = String::from_utf8_lossy(&std::fs::read(&caminho).map_err(anyhow::Error::from)?).into_owned();
    let n = texto.chars().count();
    Ok(Json(json!({"texto": texto.chars().take(20_000).collect::<String>(), "truncado": n > 20_000})))
}

fn arquivo(caminho: &std::path::Path, mime: &str, cabecalhos: &[(&str, String)]) -> ApiResult<Response> {
    let dados = std::fs::read(caminho).map_err(anyhow::Error::from)?;
    let mut r = Response::builder().header("content-type", mime);
    for (k, v) in cabecalhos {
        r = r.header(*k, v);
    }
    Ok(r.body(Body::from(dados)).map_err(anyhow::Error::from)?)
}

fn disposicao(tipo: &str, nome: &str) -> String {
    let ascii: String = nome.chars().map(|c| if c.is_ascii() && c != '"' { c } else { '_' }).collect();
    let codificado: String =
        nome.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("{tipo}; filename=\"{ascii}\"; filename*=utf-8''{codificado}")
}

#[derive(Deserialize)]
pub struct PreviaQ {
    #[serde(default)]
    previa: bool,
}

/// Download (sempre anexo); com `previa=true`, só imagem raster e PDF vão inline. HTML e SVG
/// gerados pelo modelo nunca executam no navegador.
pub async fn arquivo_do_resultado(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>, Query(q): Query<PreviaQ>) -> ApiResult<Response> {
    let (Some(caminho), Some(a)) = (st.biblioteca.caminho(rid), st.memory.get_artifact(rid)?) else {
        return erro(404, "resultado não encontrado");
    };
    let nome = a["name"].as_str().unwrap_or("resultado").to_string();
    let sufixo = extensao(std::path::Path::new(&nome));
    let seguros = vec![("X-Content-Type-Options", "nosniff".to_string()), ("Content-Security-Policy", "sandbox".to_string())];
    if q.previa {
        if let Some(mime) = previa_imagem(&sufixo) {
            return arquivo(&caminho, mime, &seguros);
        }
        if sufixo == PREVIA_PDF {
            // o visualizador de PDF do navegador não abre sob `sandbox`: aqui vale a CSP vazia
            return arquivo(
                &caminho,
                "application/pdf",
                &[
                    ("X-Content-Type-Options", "nosniff".into()),
                    ("Content-Security-Policy", "default-src 'none'".into()),
                    ("Content-Disposition", disposicao("inline", &nome)),
                ],
            );
        }
    }
    let mut cab = seguros;
    cab.push(("Content-Disposition", disposicao("attachment", &nome)));
    arquivo(&caminho, "application/octet-stream", &cab)
}

#[derive(Deserialize)]
pub struct DiffQ {
    com: i64,
}

pub async fn diff_do_resultado(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>, Query(q): Query<DiffQ>) -> ApiResult<Json<Value>> {
    match st.biblioteca.diff(rid, q.com) {
        Err(e) => erro(415, e),
        Ok(None) => erro(404, "resultado não encontrado"),
        Ok(Some(v)) => Ok(Json(v)),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimparResultados {
    manter: i64,
    nome: Option<String>,
    #[serde(default)]
    simular: bool,
}

pub async fn limpar_resultados(_: Admin, State(st): State<Estado>, Json(c): Json<LimparResultados>) -> ApiResult<Json<Value>> {
    if !(1..=1000).contains(&c.manter) || c.nome.as_ref().is_some_and(|n| n.is_empty() || n.chars().count() > 120) {
        return erro(422, "parâmetros inválidos");
    }
    let r = st.biblioteca.limpar(c.manter as usize, c.nome.as_deref(), c.simular);
    if !c.simular && r["apagados"].as_u64().unwrap_or(0) > 0 {
        tracing::info!(target: "orion.audit", "resultados_limpos manter={} apagados={}", c.manter, r["apagados"]);
    }
    Ok(Json(r))
}

pub async fn apagar_resultado(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>) -> ApiResult<Json<Value>> {
    if !st.biblioteca.apagar(rid) {
        return erro(404, "resultado não encontrado");
    }
    tracing::info!(target: "orion.audit", "resultado_apagado resultado={rid}");
    Ok(Json(json!({"ok": true})))
}

/// Imagem gerada por `gerar_imagem`: só com login, nome conferido, tipo pela extensão
/// (REGRAS.md: imagem gerada com nome do código, tipo conferido e só com login).
pub async fn imagem(_: Admin, State(st): State<Estado>, Path(nome): Path<String>) -> ApiResult<Response> {
    let Some(c) = NOME_IMAGEM.captures(&nome) else { return erro(404, "imagem inexistente") };
    let caminho = st.settings.data_dir.join("imagens").join(&nome);
    if !caminho.is_file() {
        return erro(404, "imagem inexistente");
    }
    let mime = match &c[1] {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        _ => "image/webp",
    };
    arquivo(
        &caminho,
        mime,
        &[
            ("Cache-Control", "private, max-age=3600".into()),
            ("X-Content-Type-Options", "nosniff".into()),
            ("Content-Security-Policy", "default-src 'none'; sandbox".into()),
        ],
    )
}

// ── modos (REGRAS.md: pânico é corte; não perturbe só segura) ──────────────
pub async fn modo_estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    Json(st.modos.estado())
}

#[derive(Deserialize)]
pub struct PanicoControle {
    ativo: bool,
    #[serde(default)]
    senha: String,
    /// Tíquete do Face ID (emitido só pela janela nativa depois de o rosto bater) no lugar da senha.
    #[serde(default)]
    faceid: String,
}

/// Sair do pânico pela interface pede a senha de novo, com a mesma trava do login.
fn senha_de_novo(st: &Estado, senha: &str, cliente: &str) -> bool {
    if !st.auth.has_password() {
        let esperado = &st.settings.admin_token;
        return !esperado.is_empty() && subtle::ConstantTimeEq::ct_eq(senha.as_bytes(), esperado.as_bytes()).into();
    }
    if st.auth.throttle.espera(cliente) > 0 {
        return false;
    }
    if senha.chars().count() <= 1024 && st.auth.check_password(senha) {
        st.auth.throttle.acertou(cliente);
        return true;
    }
    st.auth.throttle.falhou(cliente);
    false
}

/// F02.17: mudanças sensíveis pedem a senha de novo, com a mesma trava do login (tentativas erradas por cliente
/// esperam). `pedido` diz o que foi pedido e vai à auditoria e à mensagem; a senha nunca vai a log nem à auditoria.
/// Quais são: ligar o modo autônomo, sair do pânico, liberar ferramentas, guardar chave de API e exportar backup.
pub(crate) async fn exigir_senha(st: &Estado, senha: String, cliente: String, pedido: &'static str) -> ApiResult<()> {
    let senha = zeroize::Zeroizing::new(senha);
    if senha.is_empty() {
        return erro(403, format!("Confirme a sua senha para {pedido}."));
    }
    if senha.chars().count() > 1024 {
        return erro(422, "senha longa demais");
    }
    let st2 = st.clone();
    let ok = tokio::task::spawn_blocking(move || senha_de_novo(&st2, &senha, &cliente)).await.unwrap_or(false);
    st.ops.audit_add(&json!({"tool": "senha_de_novo", "action": pedido, "ok": ok}))?;
    if !ok {
        return erro(403, format!("Senha incorreta: para {pedido}, confirme a sua senha."));
    }
    Ok(())
}

/// Entrar é um clique; sair pede a senha de novo (o pânico nunca volta sozinho).
pub async fn modo_panico(
    _: Admin,
    State(st): State<Estado>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(c): Json<PanicoControle>,
) -> ApiResult<Json<Value>> {
    if c.senha.chars().count() > 1024 {
        return erro(422, "senha longa demais");
    }
    if c.ativo {
        st.modos.entrar_panico("web")?;
        // REGRAS.md: pânico é corte; o terminal ao vivo fecha na hora
        super::trabalho::fechar_terminais();
        super::agente_codigo::close_all();
        orion_core::ao_vivo::global().encerrar("modo pânico");
        if let Some(e) = &st.escuta {
            e.set_suspended(true);
        }
        return Ok(Json(st.modos.estado()));
    }
    let (st2, cliente) = (st.clone(), addr.ip().to_string());
    let by_face = !c.faceid.is_empty() && orion_core::faceid::TICKETS.consume(&c.faceid, "panico");
    let ok = by_face || tokio::task::spawn_blocking(move || senha_de_novo(&st2, &c.senha, &cliente)).await.unwrap_or(false);
    if !ok {
        return erro(403, "para sair do modo pânico, confirme a senha");
    }
    st.modos.sair_panico("web").map_err(|e| ApiError::new(503, e.to_string()))?;
    Ok(Json(st.modos.estado()))
}

#[derive(Deserialize)]
pub struct NaoPerturbe {
    ate: Option<String>,
}

pub async fn modo_nao_perturbe(_: Admin, State(st): State<Estado>, Json(c): Json<NaoPerturbe>) -> ApiResult<Json<Value>> {
    match c.ate {
        None => st.modos.desligar_nao_perturbe()?,
        Some(ate) => {
            conferir(&ate, r"^([01]\d|2[0-3]):[0-5]\d$", "ate")?;
            st.modos.ligar_nao_perturbe(&ate).map_err(|e| ApiError::new(422, e.to_string()))?;
        }
    }
    Ok(Json(st.modos.estado()))
}

#[derive(Deserialize)]
pub struct AutonomoControle {
    ativo: bool,
    /// Ligar o modo autônomo pede a senha de novo (PLANO F04.17); desligar não pede.
    senha: Option<String>,
    /// Ou o tíquete do Face ID, de uso único (REGRAS.md: o Face ID é opt-in e só vale na janela nativa).
    faceid: Option<String>,
}

pub async fn modo_autonomo(
    _: Admin,
    State(st): State<Estado>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(c): Json<AutonomoControle>,
) -> ApiResult<Json<Value>> {
    let by_face = c.faceid.as_deref().is_some_and(|t| orion_core::faceid::TICKETS.consume(t, "autonomo"));
    if c.ativo && !by_face {
        exigir_senha(&st, c.senha.unwrap_or_default(), addr.ip().to_string(), "ligar o modo autônomo")
            .await
            .map_err(|_| ApiError::new(403, "Senha incorreta: o modo autônomo só liga com a sua senha"))?;
    }
    st.modos.set_autonomo(c.ativo).map_err(|e| ApiError::new(500, e.to_string()))?;
    Ok(Json(st.modos.estado()))
}

#[derive(Deserialize)]
pub struct DiasQ {
    dias: Option<i64>,
}

fn dia(ts: f64) -> String {
    orion_core::util::local(ts).format("%Y-%m-%d").to_string()
}

/// O que saiu do computador (REGRAS.md: toda saída de dado fica registrada, sem conteúdo): por
/// dia e provedor; nunca o conteúdo. O modelo local não conta como saída.
pub fn privacidade_de(st: &Estado, dias: i64, agora: f64) -> ApiResult<Value> {
    let hoje = Local
        .from_local_datetime(&orion_core::util::local(agora).date_naive().and_hms_opt(0, 0, 0).unwrap())
        .earliest()
        .map(|d| d.timestamp() as f64)
        .unwrap_or(agora);
    let inicio = hoje - ((dias - 1) * 86400) as f64;
    let linhas: Vec<Map<String, Value>> = st
        .memory
        .external_calls(inicio, None, 50_000)?
        .into_iter()
        .filter(|r| {
            let p = r["provider"].as_str().unwrap_or("");
            !orion_ai::saidas::LOCAIS.contains(&p) && !p.starts_with("local")
        })
        .collect();
    let mut por_dia: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for r in &linhas {
        let p = por_dia.entry(dia(r["ts"].as_f64().unwrap_or(0.0))).or_default();
        let prov = r["provider"].as_str().unwrap_or("").to_string();
        let e = p.entry(prov).or_insert_with(|| json!({"envios": 0, "bytes": 0, "tipos": {}}));
        e["envios"] = json!(e["envios"].as_i64().unwrap_or(0) + 1);
        e["bytes"] = json!(e["bytes"].as_i64().unwrap_or(0) + r["bytes_out"].as_i64().unwrap_or(0));
        let tipo = r["content_kind"].as_str().filter(|t| !t.is_empty()).unwrap_or("texto").to_string();
        let n = e["tipos"][&tipo].as_i64().unwrap_or(0) + 1;
        e["tipos"][&tipo] = json!(n);
    }
    let serie: Vec<Value> = (0..dias)
        .rev()
        .map(|i| {
            let d = dia(hoje - (i * 86400) as f64);
            let provs = por_dia.get(&d).cloned().unwrap_or_default();
            json!({
                "dia": d,
                "envios": provs.values().map(|p| p["envios"].as_i64().unwrap_or(0)).sum::<i64>(),
                "bytes": provs.values().map(|p| p["bytes"].as_i64().unwrap_or(0)).sum::<i64>(),
                "provedores": provs,
            })
        })
        .collect();
    let de_hoje: Vec<Value> = linhas
        .iter()
        .filter(|r| r["ts"].as_f64().unwrap_or(0.0) >= hoje)
        .take(200)
        .map(|r| {
            json!({
                "hora": orion_core::util::local(r["ts"].as_f64().unwrap_or(0.0)).format("%H:%M:%S").to_string(),
                "provedor": r["provider"], "tipo": r["kind"],
                "conteudo": r["content_kind"].as_str().filter(|t| !t.is_empty()).unwrap_or("texto"),
                "bytes": r["bytes_out"], "ok": r["ok"].as_i64().unwrap_or(0) != 0,
            })
        })
        .collect();
    let mut provedores: Vec<String> = linhas.iter().filter_map(|r| r["provider"].as_str().map(String::from)).collect();
    provedores.sort();
    provedores.dedup();
    Ok(json!({"dias": dias, "serie": serie, "provedores": provedores, "hoje": de_hoje}))
}

pub async fn privacidade(_: Admin, State(st): State<Estado>, Query(q): Query<DiasQ>) -> ApiResult<Json<Value>> {
    let dias = q.dias.unwrap_or(7);
    if !(1..=90).contains(&dias) {
        return erro(422, "dias fora do intervalo");
    }
    Ok(Json(privacidade_de(&st, dias, orion_core::util::agora())?))
}

#[derive(Deserialize)]
pub struct LimiteQ {
    limite: Option<i64>,
}

/// A caixa de atividade: avisos, aprovações esperando e erros dos jobs. Só leitura.
pub async fn atividade(_: Admin, State(st): State<Estado>, Query(q): Query<LimiteQ>) -> ApiResult<Json<Value>> {
    let limite = q.limite.unwrap_or(30);
    if !(1..=100).contains(&limite) {
        return erro(422, "limite fora do intervalo");
    }
    let avisos: Vec<Value> = st
        .ops
        .recent_notifications(limite)?
        .iter()
        .map(|n| {
            json!({
                "id": n["id"], "tipo": n["kind"],
                "texto": n["text"].as_str().unwrap_or("").chars().take(1500).collect::<String>(),
                "criado": iso(n["created_at"].as_f64().unwrap_or(0.0)),
                "entregue": !n["delivered_at"].is_null(),
            })
        })
        .collect();
    let nao_lidos = avisos.iter().filter(|a| a["entregue"] == json!(false)).count();
    Ok(Json(json!({
        "avisos": avisos, "nao_lidos": nao_lidos,
        "aprovacoes": st.policy.approvals.pending(None, false).len(),
        "erros_dos_jobs": [],
    })))
}

#[derive(Deserialize)]
pub struct ProjetoIdQ {
    project_id: Option<String>,
    minutos: Option<i64>,
}

/// Avisos ainda não entregues; o canal entrega e confirma em `/notifications/{id}/ack`.
pub async fn avisos(_: Admin, State(st): State<Estado>, Query(q): Query<ProjetoIdQ>) -> ApiResult<Json<Value>> {
    let v = with_scope(DataScope::project(q.project_id, false), || st.ops.pending_notifications(50, false))?;
    Ok(Json(json!(v)))
}

pub async fn confirmar_aviso(_: Admin, State(st): State<Estado>, Path(id): Path<i64>, Query(q): Query<ProjetoIdQ>) -> ApiResult<Json<Value>> {
    let ok = with_scope(DataScope::project(q.project_id, false), || st.ops.ack_notification(id))?;
    if !ok {
        return erro(404, "aviso inexistente ou já confirmado");
    }
    Ok(Json(json!({"ok": true})))
}

/// F12.10: lembretes e timers pendentes para a barra lateral (os 20 mais próximos).
pub async fn lembretes(_: Admin, State(st): State<Estado>, Query(q): Query<ProjetoIdQ>) -> ApiResult<Json<Value>> {
    let v = with_scope(DataScope::project(q.project_id, false), || st.ops.list_reminders(false))?;
    let itens: Vec<Value> = v
        .into_iter()
        .take(20)
        .map(|l| json!({"id": l.get("id"), "titulo": l.get("title"), "quando": l.get("due_at"), "avisado": l.get("notified")}))
        .collect();
    Ok(Json(json!(itens)))
}

#[derive(Deserialize)]
pub struct TimerReq {
    minutos: i64,
    #[serde(default)]
    titulo: String,
}

/// F12.10: timer da barra lateral; é um lembrete daqui a N minutos, sobre o mesmo agendador.
pub async fn criar_timer(_: Admin, State(st): State<Estado>, Json(r): Json<TimerReq>) -> ApiResult<Json<Value>> {
    if !(1..=1440).contains(&r.minutos) {
        return erro(422, "o timer vai de 1 a 1440 minutos");
    }
    let titulo = if r.titulo.trim().is_empty() { format!("Timer de {} min", r.minutos) } else { r.titulo.chars().take(120).collect() };
    let quando = orion_store::ops::When::Epoch(st.ops.now() + (r.minutos * 60) as f64);
    let l = with_scope(DataScope::project(None, false), || st.ops.add_reminder(&titulo, &quando, "", 0))?;
    Ok(Json(json!({"ok": true, "lembrete": l})))
}

/// "Feito" conclui (e para de insistir); "adiar" volta a ser um lembrete novo (E9.3).
pub async fn agir_no_lembrete(
    _: Admin,
    State(st): State<Estado>,
    Path((id, acao)): Path<(i64, String)>,
    Query(q): Query<ProjetoIdQ>,
) -> ApiResult<Json<Value>> {
    if acao != "feito" && acao != "adiar" && acao != "remover" {
        return erro(422, "ação inválida");
    }
    let minutos = q.minutos.unwrap_or(60);
    if !(1..=1440).contains(&minutos) {
        return erro(422, "minutos fora do intervalo");
    }
    let r =
        with_scope(
            DataScope::project(q.project_id, false),
            || {
                if acao == "remover" {
                    st.ops.remove_reminder(id).and_then(|ok| if ok { Ok(Default::default()) } else { Err(orion_store::StoreError::NotFound("lembrete".into())) })
                } else if acao == "feito" {
                    st.ops.complete_reminder(id)
                } else {
                    st.ops.snooze_reminder(id, minutos)
                }
            },
        );
    match r {
        Ok(l) => Ok(Json(json!({"ok": true, "lembrete": l}))),
        Err(orion_store::StoreError::NotFound(_)) => erro(404, "lembrete não encontrado"),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
pub struct TelaQ {
    q: String,
    dias: Option<i64>,
    limite: Option<i64>,
}

/// Busca no texto que esteve na tela (E5.1), a pedido do próprio Antônio.
pub async fn tela_busca(_: Admin, State(st): State<Estado>, Query(q): Query<TelaQ>) -> ApiResult<Json<Value>> {
    let (dias, limite) = (q.dias.unwrap_or(7), q.limite.unwrap_or(10));
    let n = q.q.chars().count();
    if !(2..=200).contains(&n) || !(1..=90).contains(&dias) || !(1..=20).contains(&limite) {
        return erro(422, "parâmetros inválidos");
    }
    let achados = st.memory.search_screen(&q.q, limite, dias)?;
    Ok(Json(json!({"resultados": achados.iter().map(|a| json!({
        "id": a["id"], "quando": a["ts"], "janela": a["titulo"], "app": a["app"], "trecho": a["trecho"],
    })).collect::<Vec<_>>()})))
}

/// Apaga TODO o texto de tela guardado.
pub async fn tela_limpar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let n = st.memory.clear_screen()?;
    tracing::info!(target: "orion.audit", "tela_limpa registros={n}");
    Ok(Json(json!({"ok": true, "apagados": n})))
}

/// O estado do Orion numa resposta só (modelos, CLIs, aprovações, política, jobs...).
pub async fn painel_unico(_: Admin, State(st): State<Estado>) -> Json<Value> {
    Json(st.painel.montar())
}

/// Estado da memória da tela: ligada, pausada e contagens; nunca o texto.
pub async fn tela_estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    Json(orion_core::screen_memory::estado_da_tela(st.tela.as_deref()))
}

#[derive(Deserialize)]
pub struct EscutaControle {
    ativa: bool,
}

/// `ativa=false` pausa a captura; `ativa=true` retoma. 409 se a memória da tela está desligada.
pub async fn tela_pausar(_: Admin, State(st): State<Estado>, Json(c): Json<EscutaControle>) -> ApiResult<Json<Value>> {
    let Some(t) = &st.tela else { return erro(409, "a memória da tela está desligada") };
    t.pausar(!c.ativa);
    Ok(Json(json!({"pausada": t.pausada()})))
}

#[derive(Deserialize, Default)]
pub struct CameraPedido {
    #[serde(default)]
    pub pergunta: String,
}

/// Uma foto da webcam, descrita (paleta e `/camera`). Só com `ORION_CAMERA=true`
/// (REGRAS.md: a câmera só liga por pedido seu, e cada uso fica registrado).
pub async fn camera_ver(_: Admin, State(st): State<Estado>, Json(c): Json<CameraPedido>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ativo: a câmera está cortada");
    }
    let Some(cd) = st.camera_descrever.clone() else {
        return erro(409, "câmera desligada (ORION_CAMERA)");
    };
    let pergunta: String = c.pergunta.chars().take(1000).collect();
    let r = tokio::task::spawn_blocking(move || cd(&pergunta)).await.map_err(|e| anyhow::anyhow!(e))?;
    tracing::info!(target: "orion.audit", "câmera: foto pedida pela interface");
    let descricao = if r["ok"] == json!(true) {
        r["descricao"].as_str().unwrap_or("").to_string()
    } else {
        format!("Não consegui olhar: {}", r["erro"].as_str().unwrap_or("falha"))
    };
    Ok(Json(json!({
        "ok": r["ok"],
        "descricao": descricao,
        "provedor": r["provedor"],
        "objetos": r["objetos"],
    })))
}

/// F18.06: chave geral e luz da câmera. `liberada` é a chave; `ligada` é a luz (webcam ligada agora);
/// `usos` diz para quê (`photo`, `stream`). O modo pânico também corta a câmera nas rotas que a usam.
fn camera_privacidade_json(st: &Estado) -> Value {
    let c = orion_core::camera_privacy::status();
    json!({"liberada": c.allowed, "ligada": c.in_use, "usos": c.uses, "panico": st.modos.panico()})
}

pub async fn camera_privacidade(_: Admin, State(st): State<Estado>) -> Json<Value> {
    Json(camera_privacidade_json(&st))
}

#[derive(Deserialize)]
pub struct CameraChave {
    liberada: bool,
}

/// Liga ou corta a câmera para o Orion inteiro, na hora. Cortar também fecha o módulo de câmera aberto; o
/// Face ID em andamento cai para a senha. Só pela interface com login: o modelo não tem ferramenta para isso.
pub async fn camera_privacidade_definir(_: Admin, State(st): State<Estado>, Json(c): Json<CameraChave>) -> ApiResult<Json<Value>> {
    let gravou = orion_core::camera_privacy::set_camera_allowed(c.liberada);
    if !c.liberada {
        crate::camera_module::close();
    }
    let mut r = camera_privacidade_json(&st);
    if let Err(e) = gravou {
        tracing::warn!("chave da câmera não foi gravada: {e}");
        r["aviso"] = json!("Vale agora, mas não consegui guardar a escolha: ao reabrir o Orion, confira a chave de novo.");
    }
    Ok(Json(r))
}

#[derive(Deserialize, Default)]
pub struct LegendaQ {
    #[serde(default)]
    pub limpar: bool,
}

/// Últimas falas da legenda ao vivo (E11.7). Só texto em memória; nada gravado.
pub async fn legenda_estado(_: Admin, State(st): State<Estado>, Query(q): Query<LegendaQ>) -> Json<Value> {
    let Some(leg) = &st.legenda else {
        return Json(json!({"ativa": false, "linhas": []}));
    };
    if q.limpar {
        leg.limpar();
    }
    Json(leg.estado())
}

/// Pausa ou retoma a escuta da palavra de ativação (REGRAS.md: palavra de ativação só abre o
/// microfone; detecção local).
pub async fn escuta_pausar(_: Admin, State(st): State<Estado>, Json(c): Json<EscutaControle>) -> ApiResult<Json<Value>> {
    let Some(e) = &st.escuta else {
        return erro(409, "a escuta da palavra de ativação está desligada");
    };
    if c.ativa && st.modos.panico() {
        return erro(409, "modo pânico ativo: saia dele antes de retomar a escuta");
    }
    e.pausar(!c.ativa);
    Ok(Json(json!({"pausada": e.pausada()})))
}

/// Cota gratuita de cada provedor no período corrente (hoje, ou o mês no Brave), para a página Uso
/// das Configurações. Só lê e não mostra segredo (REGRAS.md: painel só lê e nunca mostra segredo).
pub async fn cota_resumo(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let custos = st.custos.clone();
    let resumo = tokio::task::spawn_blocking(move || custos.resumo()).await.map_err(anyhow::Error::from)?;
    Ok(Json(json!(resumo)))
}

/// REGRAS.md: painel só lê e nunca mostra segredo.
pub async fn budget_status(_: Admin, State(st): State<Estado>) -> Json<Value> {
    // Cada item diz a fonte: `cli` (uso oficial lido da CLI, F13.02) ou a estimativa local em chamadas.
    let quotas = tokio::task::spawn_blocking(move || st.budget.summary()).await.unwrap_or_default();
    Json(json!({"quotas":quotas,"source":"por_item"}))
}
pub async fn budget_configure(
    _: Admin,
    State(st): State<Estado>,
    Json(q): Json<std::collections::BTreeMap<String, orion_ai::budget::Quota>>,
) -> ApiResult<Json<Value>> {
    st.budget.configure(q).map_err(|e| ApiError::new(422, e.to_string()))?;
    Ok(Json(json!({"ok":true})))
}
#[derive(Deserialize)]
pub struct BudgetCalibration {
    provider: String,
    used: i64,
}
pub async fn budget_calibrate(_: Admin, State(st): State<Estado>, Json(c): Json<BudgetCalibration>) -> ApiResult<Json<Value>> {
    st.budget.calibrate(&c.provider, c.used).map_err(|e| ApiError::new(422, e.to_string()))?;
    Ok(Json(json!({"ok":true})))
}

/// Quais chaves de provedor já estão no cofre do sistema (só sim/não: o valor nunca sai do cofre).
pub async fn chaves_estado(_: Admin, State(_st): State<Estado>) -> ApiResult<Json<Value>> {
    let estado = tokio::task::spawn_blocking(|| {
        let mut m = Map::new();
        for nome in crate::onboarding::SECRET_NAMES {
            m.insert((*nome).into(), json!(orion_ai::secrets::get_secret(nome).is_some_and(|v| !v.is_empty())));
        }
        Value::Object(m)
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(Json(estado))
}

#[derive(Deserialize)]
pub struct ChaveEntrada {
    nome: String,
    valor: String,
    /// F02.17: trocar uma chave de API é mudança sensível e pede a senha de novo.
    #[serde(default)]
    senha: String,
}

/// Guarda no cofre e atualiza os endpoints entre turnos (REGRAS.md: segredos nunca em log).
pub async fn chave_guardar(
    _: Admin,
    State(st): State<Estado>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(c): Json<ChaveEntrada>,
) -> ApiResult<Json<Value>> {
    let valor = c.valor.trim().to_string();
    if !crate::onboarding::SECRET_NAMES.contains(&c.nome.as_str()) {
        return Err(ApiError::new(422, "chave de integração desconhecida"));
    }
    if valor.is_empty() || valor.len() > 16384 || valor.contains(['\r', '\n']) {
        return Err(ApiError::new(422, "a chave está vazia ou tem caracteres inválidos"));
    }
    exigir_senha(&st, c.senha, addr.ip().to_string(), "guardar uma chave de API").await?;
    let nome = c.nome.clone();
    tokio::task::spawn_blocking(move || orion_ai::secrets::set_secret(&nome, &valor))
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|_| ApiError::new(500, "não foi possível guardar no cofre do sistema"))?;
    if c.nome.starts_with("ORION_KEY_") {
        // Parte do que está rodando (com as mudanças já aplicadas pela recarga), não da inicialização.
        let atual = st.live.current.lock().clone().unwrap_or_else(|| st.settings.clone());
        recarregar_gateway(&st, atual).await?;
    }
    // a voz lê a chave do cofre a cada fala: vale na hora, sem reiniciar
    let applies_now = c.nome.starts_with("ORION_KEY_") || c.nome == orion_core::gemini_voice::SECRET_NAME || c.nome == orion_core::gemini_voice::FALLBACK_SECRET_NAME;
    Ok(Json(json!({"ok": true, "reiniciar": !applies_now})))
}

#[derive(Deserialize)]
pub struct LanguageChoice { language: String }

pub async fn tool_permissions_get(_: Admin, State(st): State<Estado>) -> Json<Value> {
    Json(serde_json::to_value(*st.tool_permissions.lock()).expect("permissões serializáveis"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissoesPedido {
    desktop_tools: bool,
    web_tools: bool,
    without_confirmation: bool,
    /// F02.17: só é pedida quando algo é liberado; desligar nunca pede.
    #[serde(default)]
    senha: String,
}

/// O pedido libera algo que hoje está desligado?
fn libera(antes: &orion_core::tool_permissions::ToolPermissions, depois: &orion_core::tool_permissions::ToolPermissions) -> bool {
    (depois.desktop_tools && !antes.desktop_tools) || (depois.web_tools && !antes.web_tools) || (depois.without_confirmation && !antes.without_confirmation)
}

/// A autorização é uma ação da UI autenticada, nunca uma ferramenta do agente. Liberar ferramentas (computador,
/// web ou agir sem confirmar) pede a senha de novo (F02.17); restringir não pede.
pub async fn tool_permissions_save(
    _: Admin,
    State(st): State<Estado>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(pedido): Json<PermissoesPedido>,
) -> ApiResult<Json<Value>> {
    let choice = orion_core::tool_permissions::ToolPermissions {
        desktop_tools: pedido.desktop_tools,
        web_tools: pedido.web_tools,
        without_confirmation: pedido.without_confirmation,
    };
    let antes = *st.tool_permissions.lock();
    let conferida = libera(&antes, &choice);
    if conferida {
        exigir_senha(&st, pedido.senha, addr.ip().to_string(), "liberar ferramentas").await?;
    }
    let mut current = st.tool_permissions.lock();
    // outra mudança entrou durante a conferência: o que este pedido libera é medido de novo
    if !conferida && libera(&current, &choice) {
        return erro(409, "as permissões mudaram enquanto você salvava; tente de novo");
    }
    // Serializa alterações concorrentes e só concede depois de persistir.
    st.ops.audit_add(&json!({"tool":"tool_permissions", "action":"configure", "permissions":choice}))?;
    choice.save(&st.settings.data_dir)?;
    crate::estado::apply_tool_permissions(&st.policy, choice, &st.desktop_tool_names, &st.web_tool_names);
    *current = choice;
    drop(current);
    // revogar vale na hora: o terminal ao vivo é ferramenta do computador
    if !choice.desktop_tools {
        super::trabalho::fechar_terminais();
        super::agente_codigo::close_all();
    }
    Ok(Json(serde_json::to_value(choice).map_err(anyhow::Error::from)?))
}

/// Preferência local autenticada; só altera o idioma (REGRAS.md: toda rota da API exige login).
pub async fn language_save(_: Admin, State(st): State<Estado>, Json(choice): Json<LanguageChoice>) -> ApiResult<Json<Value>> {
    if !["pt-BR", "en"].contains(&choice.language.as_str()) { return Err(ApiError::new(422, "idioma inválido")); }
    let (path, value) = match orion_core::onboarding::Profile::load(&st.settings.data_dir)? {
        Some(mut profile) => {
            profile.language = choice.language;
            (st.settings.data_dir.join(orion_core::onboarding::FILE), serde_json::to_value(profile).map_err(anyhow::Error::from)?)
        }
        // Instalações legadas podem ter conta sem perfil. Não inventa um perfil de primeiro uso.
        None => (st.settings.data_dir.join("interface.json"), json!({"language":choice.language})),
    };
    let mut staged = tempfile::NamedTempFile::new_in(&st.settings.data_dir).map_err(anyhow::Error::from)?;
    use std::io::Write;
    staged.write_all(&serde_json::to_vec_pretty(&value).map_err(anyhow::Error::from)?).map_err(anyhow::Error::from)?;
    staged.as_file().sync_all().map_err(anyhow::Error::from)?;
    staged.persist(path).map_err(|e| anyhow::anyhow!(e.error))?;
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
pub struct NameChoice { name: String }

/// Como o Orion chama a pessoa (Configurações › Conta): o nome do perfil, o mesmo que a persona usa.
/// Vale para a persona quando o núcleo é refeito (`reconfigure`) ou na próxima abertura.
pub async fn name_save(_: Admin, State(st): State<Estado>, Json(choice): Json<NameChoice>) -> ApiResult<Json<Value>> {
    let name = choice.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return erro(422, "informe como o Orion deve chamar você (até 80 caracteres)");
    }
    let Some(mut profile) = orion_core::onboarding::Profile::load(&st.settings.data_dir)? else {
        return erro(409, "sem perfil do primeiro uso: o nome vem da conta");
    };
    profile.name = name;
    let mut staged = tempfile::NamedTempFile::new_in(&st.settings.data_dir).map_err(anyhow::Error::from)?;
    use std::io::Write;
    staged.write_all(&serde_json::to_vec_pretty(&profile).map_err(anyhow::Error::from)?).map_err(anyhow::Error::from)?;
    staged.as_file().sync_all().map_err(anyhow::Error::from)?;
    staged.persist(st.settings.data_dir.join(orion_core::onboarding::FILE)).map_err(|e| anyhow::anyhow!(e.error))?;
    tracing::info!(target: "orion.audit", "nome do perfil alterado");
    Ok(Json(json!({"name": profile.name})))
}

/// A ordem de prioridade dos provedores em uso (a mesma do fallback quando uma cota acaba).
pub async fn provedores_ordem(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    ordem_atual(&st)
}

/// Lê a lista como o gateway a monta: com a ordem guardada e só os provedores que têm chave.
fn ordem_atual(st: &Estado) -> ApiResult<Json<Value>> {
    let mut s = st.live.current.lock().clone().unwrap_or_else(|| st.settings.clone());
    if !s.providers_explicit { s.provedores.clear(); }
    crate::estado::load_providers(&mut s, &st.memory)?;
    let ids: Vec<String> = s.provedores.iter().map(|p| p.id.clone()).collect();
    // F03.04: a ordem efetiva de cada tipo de pedido (a escolhida primeiro, depois o resto na ordem geral)
    let mut por_tipo = serde_json::Map::new();
    for tipo in orion_core::config::TIPOS_COM_ORDEM {
        let escolhida: Vec<String> = s.ordem_por_tipo.get(tipo).map(|v| v.iter().filter(|id| ids.contains(id)).cloned().collect()).unwrap_or_default();
        let mut efetiva = escolhida.clone();
        efetiva.extend(ids.iter().filter(|id| !escolhida.contains(id)).cloned());
        por_tipo.insert(tipo.into(), json!({"ordem": efetiva, "propria": !escolhida.is_empty()}));
    }
    Ok(Json(json!({"ordem": ids, "fixa": s.providers_explicit, "por_tipo": por_tipo})))
}

#[derive(Deserialize)]
pub struct OrdemEntrada {
    ordem: Vec<String>,
    /// F03.04: `rapido`, `pesado` ou `visao` guarda a ordem só daquele tipo de pedido; lista vazia
    /// volta à ordem geral.
    #[serde(default)]
    tipo: Option<String>,
}

/// Guarda a nova ordem e refaz o gateway entre turnos. Só ids do catálogo, sem repetir.
/// Com `ORION_PROVEDORES` explícito no `.env`, a ordem é a do arquivo e não muda por aqui.
pub async fn provedores_ordem_salvar(_: Admin, State(st): State<Estado>, Json(b): Json<OrdemEntrada>) -> ApiResult<Json<Value>> {
    if st.settings.providers_explicit {
        return Err(ApiError::new(409, "a ordem vem de ORION_PROVEDORES no .env"));
    }
    if let Some(tipo) = &b.tipo {
        return ordem_por_tipo_salvar(&st, tipo, &b.ordem).await;
    }
    if b.ordem.is_empty() || b.ordem.len() > 32 {
        return Err(ApiError::new(422, "lista de provedores inválida"));
    }
    let mut vistos = std::collections::HashSet::new();
    for id in &b.ordem {
        if orion_ai::provedores::CATALOGO.iter().all(|(c, _)| c != id) || !vistos.insert(id.clone()) {
            return Err(ApiError::new(422, "provedor desconhecido ou repetido"));
        }
    }
    st.memory.meta_set("providers:order", Some(&serde_json::to_string(&b.ordem).map_err(anyhow::Error::from)?)).map_err(anyhow::Error::from)?;
    let atual = st.live.current.lock().clone().unwrap_or_else(|| st.settings.clone());
    recarregar_gateway(&st, atual).await?;
    ordem_atual(&st)
}

/// F03.04: guarda a ordem de um tipo de pedido e refaz o gateway entre turnos. Só ids do catálogo,
/// sem repetir; lista vazia volta à ordem geral.
async fn ordem_por_tipo_salvar(st: &Estado, tipo: &str, ordem: &[String]) -> ApiResult<Json<Value>> {
    if !orion_core::config::TIPOS_COM_ORDEM.contains(&tipo) {
        return Err(ApiError::new(422, "tipo de pedido desconhecido (use rapido, pesado ou visao)"));
    }
    if ordem.len() > 32 {
        return Err(ApiError::new(422, "lista de provedores inválida"));
    }
    let mut vistos = std::collections::HashSet::new();
    for id in ordem {
        if orion_ai::provedores::CATALOGO.iter().all(|(c, _)| c != id) || !vistos.insert(id.clone()) {
            return Err(ApiError::new(422, "provedor desconhecido ou repetido"));
        }
    }
    let mut por_tipo = st.memory.meta_get(crate::estado::ORDEM_POR_TIPO_META).and_then(|v| orion_core::config::ordem_por_tipo(&v).ok()).unwrap_or_default();
    if ordem.is_empty() {
        por_tipo.remove(tipo);
    } else {
        por_tipo.insert(tipo.to_string(), ordem.to_vec());
    }
    st.memory.meta_set(crate::estado::ORDEM_POR_TIPO_META, Some(&serde_json::to_string(&por_tipo).map_err(anyhow::Error::from)?)).map_err(anyhow::Error::from)?;
    let atual = st.live.current.lock().clone().unwrap_or_else(|| st.settings.clone());
    recarregar_gateway(st, atual).await?;
    ordem_atual(st)
}

/// Refaz os provedores e os endpoints do gateway entre turnos, com as chaves do cofre e o catálogo do banco.
async fn recarregar_gateway(st: &Estado, mut settings: orion_core::config::Settings) -> ApiResult<()> {
    if !settings.providers_explicit { settings.provedores.clear(); }
    crate::estado::load_providers(&mut settings, &st.memory)?;
    if let Some(gateway) = &st.gateway {
        let mut endpoints = crate::estado::endpoints_dos_provedores(&settings, None);
        // Preserva também gateway explícito e reserva local, com seus opt-ins.
        if let Some(configured) = crate::estado::gateway_from_settings(&settings) {
            endpoints = configured.endpoint_snapshot();
        }
        let quotas = orion_ai::costs::cotas_de(&settings.quotas(), &settings.provedores);
        gateway.configure_with(endpoints, || {
            st.custos.configure(quotas);
            crate::estado::configurar_ordem_e_visao(gateway, &settings);
        }).await;
    }
    Ok(())
}

/// Campo a campo do `Debug` das configurações: só nomes e textos para comparar, nunca saem daqui.
fn campos_das_configuracoes(s: &orion_core::config::Settings) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::<String, String>::new();
    let mut atual: Option<String> = None;
    for linha in format!("{s:#?}").lines().skip(1) {
        let nome = linha.strip_prefix("    ").filter(|r| !r.starts_with(' ')).and_then(|r| r.split_once(": ")).filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        match nome {
            Some((n, v)) => {
                atual = Some(n.to_string());
                out.insert(n.to_string(), v.to_string());
            }
            None => {
                if let Some(n) = &atual {
                    out.entry(n.clone()).and_modify(|v| { v.push('\n'); v.push_str(linha); });
                }
            }
        }
    }
    out
}

/// Campos que o servidor define ao iniciar (perfil, instalador, banco): diferem do `.env` sem o usuário ter mudado nada.
const DEFINIDOS_NA_INICIALIZACAO: [&str; 10] = ["data_dir", "vault_dir", "admin_token", "auth_user", "seed_default_password", "host", "port", "allow_public_bind", "cookie_secure", "jobs_enabled"];
/// Mudanças que refazem o gateway na hora.
/// (`provedores` entra só com `ORION_PROVEDORES` explícito; sem isso a lista vem do banco e difere do `.env` sem mudança sua.)
/// Ficam de fora: o modelo embutido (`local_model*`), cujo gerador nasce na inicialização, e os modelos por
/// camada (`gateway_model_fast/heavy`, `vision_model`), porque ligar o roteamento também é decidido na inicialização.
const DO_GATEWAY: [&str; 7] = ["gateway_url", "gateway_model", "gateway_api_key", "local_url", "allow_paid", "providers_explicit", "provedores"];

/// F07.08: relê o `.env` e o ambiente e aplica o que dá sem reiniciar. O resto vai listado em
/// `exigem_reinicio`. Só nomes de campos saem daqui, nunca valores (REGRAS.md: segredos nunca em log).
pub async fn config_recarregar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let novo = tokio::task::spawn_blocking(orion_core::config::Settings::load)
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|e| ApiError::new(422, format!("configuração inválida: {e}")))?;
    // Compara com o que está rodando agora; na primeira recarga, é o que valia na inicialização.
    let antes = st.live.applied.lock().clone().unwrap_or_else(|| campos_das_configuracoes(&st.settings));
    let depois = campos_das_configuracoes(&novo);
    let mudados: Vec<String> = depois.iter().filter(|(n, v)| !DEFINIDOS_NA_INICIALIZACAO.contains(&n.as_str()) && (n.as_str() != "provedores" || novo.providers_explicit) && antes.get(*n) != Some(*v)).map(|(n, _)| n.clone()).collect();
    let (mut aplicados, mut reinicio) = (vec![], vec![]);
    let mut refazer_gateway = false;
    for n in mudados {
        match n.as_str() {
            // F07.08: o limite da sessão de voz ao vivo é lido a cada sessão e vale na hora.
            "voice_live_max_min" => { st.live.voice.write().live_max_min = novo.voice_live_max_min; aplicados.push(n); }
            "injection_guard" => { st.live.injection.store(novo.injection_guard, std::sync::atomic::Ordering::Relaxed); aplicados.push(n); }
            "vault_sync" => { st.live.vault_sync.store(novo.vault_sync, std::sync::atomic::Ordering::Relaxed); orion_vault::set_full_sync(novo.vault_sync); aplicados.push(n); }
            "vault_diario" => { st.live.diary.store(novo.vault_diario, std::sync::atomic::Ordering::Relaxed); aplicados.push(n); }
            // F04.31: o filtro de avisos do Telegram vale na hora
            "telegram_events" => match &st.telegram {
                Some(t) => { *t.eventos.lock() = novo.telegram_events.split(',').map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect(); aplicados.push(n); }
                None => reinicio.push(n),
            },
            // O compactador só existe se nasceu ligado: mudar o limite vale na hora; ligar do zero exige reiniciar.
            "compact_at" => match st.agent.as_ref().and_then(|a| a.compactor.clone()) {
                Some(c) => { c.set_at(novo.compact_at); aplicados.push(n); }
                None => reinicio.push(n),
            },
            n_ if DO_GATEWAY.contains(&n_) => { refazer_gateway = true; aplicados.push(n); }
            _ => reinicio.push(n),
        }
    }
    if refazer_gateway {
        // Só o que foi aplicado entra: o resto da configuração continua como roda agora.
        let mut s = st.live.current.lock().clone().unwrap_or_else(|| st.settings.clone());
        s.gateway_url = novo.gateway_url.clone();
        s.gateway_model = novo.gateway_model.clone();
        s.gateway_api_key = novo.gateway_api_key.clone();
        s.local_url = novo.local_url.clone();
        s.allow_paid = novo.allow_paid;
        s.providers_explicit = novo.providers_explicit;
        if novo.providers_explicit {
            s.provedores = novo.provedores.clone();
        }
        recarregar_gateway(&st, s.clone()).await?;
        *st.live.current.lock() = Some(s);
    }
    // A base passa a valer só para o que foi aplicado; o que exige reinício continua com o valor que roda
    // agora e volta a aparecer até você reiniciar (ou desfazer a mudança).
    let mut base = antes;
    for n in &aplicados {
        if let Some(v) = depois.get(n) {
            base.insert(n.clone(), v.clone());
        }
    }
    *st.live.applied.lock() = Some(base);
    Ok(Json(json!({"ok": true, "aplicados": aplicados, "exigem_reinicio": reinicio})))
}

#[derive(Deserialize)]
pub struct Ouvir {
    texto: String,
}

/// F15.10: botão Ouvir de uma resposta. Clique seu, fala local pela voz configurada (edge-tts ou a
/// voz do Windows). Pânico corta: a síntese pode sair para a rede.
pub async fn voz_ouvir(_: Admin, State(st): State<Estado>, Json(c): Json<Ouvir>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ativo: a leitura em voz alta está cortada");
    }
    let Some(speaker) = st.speaker.clone() else {
        return erro(409, "nenhuma voz configurada para leitura em voz alta");
    };
    if c.texto.trim().is_empty() {
        return erro(422, "texto vazio");
    }
    ler_em_partes(speaker, &c.texto, st).await
}

/// Teto da leitura em voz alta de um documento (cerca de 20 minutos de fala).
const MAX_LEITURA: usize = 20_000;

/// Divide o texto em partes que cabem numa síntese, quebrando em parágrafo ou frase.
fn partes_de_fala(texto: &str, max: usize) -> Vec<String> {
    let mut partes = vec![];
    let mut atual = String::new();
    let texto: String = texto.chars().take(MAX_LEITURA).collect();
    for frase in texto.split_inclusive(['\n', '.', '!', '?']) {
        if !atual.is_empty() && atual.chars().count() + frase.chars().count() > max {
            partes.push(std::mem::take(&mut atual));
        }
        // frase sem pontuação maior que uma parte: corta no limite
        let mut resto = frase;
        while resto.chars().count() > max {
            let corte = resto.char_indices().nth(max).map_or(resto.len(), |(i, _)| i);
            partes.push(resto[..corte].to_string());
            resto = &resto[corte..];
        }
        atual.push_str(resto);
    }
    if !atual.trim().is_empty() {
        partes.push(atual);
    }
    partes.retain(|p| p.chars().any(char::is_alphanumeric));
    partes
}

/// F15.10: lê em voz alta parte por parte; o pânico corta entre uma parte e outra (e dentro do toque).
async fn ler_em_partes(speaker: std::sync::Arc<dyn orion_core::voice::Speaker>, texto: &str, st: Estado) -> ApiResult<Json<Value>> {
    let partes = partes_de_fala(texto, orion_core::voice::MAX_TTS_CHARS);
    if partes.is_empty() {
        return erro(422, "nada para ler em voz alta");
    }
    for parte in partes {
        if st.modos.panico() {
            break;
        }
        let audio = speaker.synthesize(&parte).await.map_err(|e| ApiError::new(502, e.to_string()))?;
        tocar(audio, st.clone()).await?;
    }
    Ok(Json(json!({"ok": true})))
}

/// F15.10: lê em voz alta um documento gerado (PDF, DOCX, planilha, texto) da Biblioteca de resultados.
pub async fn ouvir_resultado(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ativo: a leitura em voz alta está cortada");
    }
    let Some(speaker) = st.speaker.clone() else {
        return erro(409, "nenhuma voz configurada para leitura em voz alta");
    };
    let Some(caminho) = st.biblioteca.caminho(rid) else { return erro(404, "resultado não encontrado") };
    if previa_imagem(&extensao(&caminho)).is_some() {
        return erro(415, "imagem não tem texto para ler");
    }
    let texto = tokio::task::spawn_blocking(move || orion_core::tools::documents::extrair_texto(&caminho))
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|e| ApiError::new(415, format!("não deu para ler o documento: {e}")))?;
    ler_em_partes(speaker, &texto, st).await
}

#[cfg(windows)]
async fn tocar(audio: Vec<u8>, st: Estado) -> ApiResult<()> {
    tokio::task::spawn_blocking(move || orion_voice::play_audio(&audio, &|| st.modos.panico()))
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|e| ApiError::new(500, format!("falha ao tocar o áudio: {e}")))?;
    Ok(())
}

#[cfg(not(windows))]
async fn tocar(_: Vec<u8>, _: Estado) -> ApiResult<()> {
    Err(ApiError::new(501, "leitura em voz alta disponível no Windows"))
}

/// F15.09: estado do briefing em áudio para a tela Início: ligado, gerando, tocando e o último guardado.
pub async fn briefing_audio_estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let b = st.briefing_audio.clone();
    let agora = st.memory.now();
    let ligado = st.runtime_preferences.lock().briefing_audio;
    let (hoje, ultimo) = tokio::task::spawn_blocking(move || (b.de_hoje(agora).is_some(), b.ultimo())).await.unwrap_or((false, None));
    let b = &st.briefing_audio;
    Json(json!({
        "ligado": ligado,
        "gerando": b.gerando(),
        "tocando": b.tocando.load(std::sync::atomic::Ordering::Acquire),
        "hoje": hoje,
        "ultimo": ultimo.map(|g| g.json()),
        "ouvir_aqui": cfg!(windows),
    }))
}

/// F15.09: gera agora o briefing de hoje em áudio (clique seu). Narração local, sem rede.
pub async fn briefing_audio_gerar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let b = st.briefing_audio.clone();
    if b.gerando() {
        return erro(409, "o briefing em áudio já está sendo gerado");
    }
    let agora = st.memory.now();
    let g = tokio::task::spawn_blocking(move || b.gerar(agora)).await.map_err(anyhow::Error::from)?.map_err(|e| ApiError::new(502, format!("não deu para gerar o briefing em áudio: {e}")))?;
    Ok(Json(g.json()))
}

/// F15.09: toca o briefing em áudio mais recente (clique seu). Pânico e "Parar" cortam na hora.
pub async fn briefing_audio_ouvir(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    use std::sync::atomic::Ordering;
    if st.modos.panico() {
        return erro(409, "modo pânico ativo: o áudio está cortado");
    }
    let b = st.briefing_audio.clone();
    let Some(g) = b.ultimo() else { return erro(404, "nenhum briefing em áudio gerado ainda") };
    if b.tocando.swap(true, Ordering::AcqRel) {
        return erro(409, "o briefing em áudio já está tocando");
    }
    b.parar.store(false, Ordering::Release);
    let r = tocar_briefing(g.arquivo, st.clone()).await;
    b.tocando.store(false, Ordering::Release);
    r?;
    Ok(Json(json!({"ok": true, "data": g.data})))
}

/// F15.09: para o briefing em áudio que está tocando.
pub async fn briefing_audio_parar(_: Admin, State(st): State<Estado>) -> Json<Value> {
    st.briefing_audio.parar.store(true, std::sync::atomic::Ordering::Release);
    Json(json!({"ok": true}))
}

#[cfg(windows)]
async fn tocar_briefing(arquivo: std::path::PathBuf, st: Estado) -> ApiResult<()> {
    let audio = tokio::fs::read(arquivo).await.map_err(|e| ApiError::new(404, format!("não deu para ler o áudio: {e}")))?;
    tokio::task::spawn_blocking(move || {
        let b = st.briefing_audio.clone();
        // até 15 minutos; o roteiro tem teto bem abaixo disso
        orion_voice::play_long(&audio, 900, &|| st.modos.panico() || b.parar.load(std::sync::atomic::Ordering::Acquire))
    })
    .await
    .map_err(anyhow::Error::from)?
    .map_err(|e| ApiError::new(500, format!("falha ao tocar o áudio: {e}")))?;
    Ok(())
}

#[cfg(not(windows))]
async fn tocar_briefing(_: std::path::PathBuf, _: Estado) -> ApiResult<()> {
    Err(ApiError::new(501, "tocar o briefing em áudio pelo Orion está disponível no Windows; o arquivo fica na pasta briefings"))
}

/// F06.17: backup manual do vault em zip, por clique seu, na pasta de backups do Orion.
pub async fn vault_backup(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let vault = st.settings.vault_dir.clone().or_else(orion_vault::detect_vault_path).ok_or_else(|| ApiError::new(409, "nenhum vault configurado"))?;
    let pasta = st.settings.backup_dir.clone().unwrap_or_else(|| st.settings.data_dir.join("backups"));
    let agora = st.memory.now();
    let (zip, n) = tokio::task::spawn_blocking(move || orion_core::vault_backup::zip_vault(&vault, &pasta, agora))
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|e| ApiError::new(409, e.to_string()))?;
    Ok(Json(json!({"arquivo": zip.display().to_string(), "arquivos": n})))
}

/// Estado da voz do Orion para o app: aviso de indisponível (com `seq` para mostrar uma vez) e o
/// gasto do mês contra o teto. Nunca devolve a chave.
pub async fn voice_status(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let current = st.live.current.lock().clone().unwrap_or_else(|| st.settings.clone());
    let (seq, notice) = orion_core::gemini_voice::notice();
    let spend = crate::estado::gemini_voice_spend(&current).map(|(g, cap)| json!({"mes": g.month, "usd": (g.usd * 100.0).round() / 100.0, "segundos": g.seconds.round(), "teto_usd": cap}));
    let has_key = tokio::task::spawn_blocking(|| orion_core::gemini_voice::api_key().is_some()).await.unwrap_or(false);
    // F15.05: quem decide o que é fala na escuta agora e se o Silero já está no disco
    let vad = st.escuta.as_ref().map(|e| e.estado()["vad"].clone());
    #[cfg(windows)]
    let vad_instalado = crate::estado::discover_model(&current, "vad").is_some_and(|m| orion_core::vision_runtime::runtime_disponivel(&m));
    #[cfg(not(windows))]
    let vad_instalado = false;
    // F15.06: motor da palavra "Orion" em uso e o estado do modelo treinado (candidato ou homologado)
    let detector = st.escuta.as_ref().map(|e| e.estado()["detector"].clone());
    let modelo = crate::cli_extra::bundle_da_palavra(&current);
    let bundle = tokio::task::spawn_blocking(move || {
        let (_, m) = orion_local::wake::load(modelo.parent()?, true).ok()?;
        Some(json!({"status": m.status, "metricas": m.metrics}))
    })
    .await
    .ok()
    .flatten();
    Json(json!({"motor": current.voice_tts_engine, "voz": orion_core::gemini_voice::VOICE, "modelo": orion_core::gemini_voice::MODEL, "chave": has_key, "aviso_seq": seq, "aviso": notice, "gasto": spend, "vad": vad, "vad_instalado": vad_instalado, "palavra_motor": detector, "palavra_modelo": bundle}))
}
