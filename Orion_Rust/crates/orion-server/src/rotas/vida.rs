//! E10: rotas de finanças, contas, preços e simulação. REGRAS.md: tudo local, nada sai daqui.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{Datelike, NaiveDate};
use orion_core::vida::{lancar_fatura, linha_do_tempo, parse_fatura, parse_gasto, parse_linha_digitavel, parse_valor, simular};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct MesQ {
    ano: Option<i32>,
    mes: Option<u32>,
}

pub async fn resumo(_: Admin, State(st): State<Estado>, Query(q): Query<MesQ>) -> ApiResult<Json<Value>> {
    let h = chrono::Local::now();
    st.financas.resumo_mensal(q.ano.unwrap_or(h.year()), q.mes.unwrap_or(h.month())).map(Json).map_err(|_| ApiError::new(422, "mês inválido"))
}

#[derive(Deserialize)]
pub struct PedidoGasto {
    texto: String,
}

pub async fn lancar_gasto(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoGasto>) -> ApiResult<Json<Value>> {
    if !(1..=300).contains(&c.texto.chars().count()) {
        return erro(422, "texto: entre 1 e 300 caracteres");
    }
    let Some(g) = parse_gasto(&c.texto) else { return erro(422, "não achei o valor (ex.: 'gastei 30 no mercado')") };
    Ok(Json(st.financas.registrar_gasto(g["cents"].as_i64().unwrap_or(0), g["category"].as_str().unwrap_or("outros"), g["description"].as_str().unwrap_or(""), "chat").map_err(|e| ApiError::new(422, e.0))?))
}

pub async fn contas(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({"contas": st.financas.contas_abertas().map_err(|e| ApiError::new(500, e.0))?})))
}

#[derive(Deserialize)]
pub struct PedidoConta {
    descricao: String,
    /// Com a linha digitável, valor e vencimento podem vir dela (0 / vazio = usar o do boleto).
    #[serde(default)]
    reais: f64,
    #[serde(default)]
    vencimento: String,
    /// Linha digitável do boleto (47 dígitos), opcional: guarda o código e preenche o que faltar.
    #[serde(default)]
    linha_digitavel: Option<String>,
}

pub async fn cadastrar_conta(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoConta>) -> ApiResult<Json<Value>> {
    if !(1..=200).contains(&c.descricao.chars().count()) || c.linha_digitavel.as_ref().is_some_and(|l| l.chars().count() > 120) {
        return erro(422, "descrição ou linha digitável fora do limite");
    }
    let boleto = match c.linha_digitavel.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) => Some(parse_linha_digitavel(l).ok_or_else(|| ApiError::new(422, "linha digitável inválida (47 dígitos)"))?),
        None => None,
    };
    let cents = if c.reais != 0.0 {
        if !(c.reais > 0.0 && c.reais <= 10_000_000.0) {
            return erro(422, "valor fora do limite");
        }
        parse_valor(&c.reais.to_string()).map_err(|e| ApiError::new(422, e.0))?
    } else {
        match boleto.as_ref().and_then(|b| b["cents"].as_i64()).filter(|v| *v > 0) {
            Some(v) => v,
            None => return erro(422, "informe o valor"),
        }
    };
    let data = if c.vencimento.trim().is_empty() { boleto.as_ref().and_then(|b| b["due"].as_str().map(String::from)).unwrap_or_default() } else { c.vencimento.clone() };
    let Ok(venc) = NaiveDate::parse_from_str(&data, "%Y-%m-%d") else { return erro(422, "vencimento: use AAAA-MM-DD") };
    let codigo = boleto.as_ref().and_then(|b| b["barcode"].as_str()).unwrap_or("");
    Ok(Json(st.financas.cadastrar_conta(&c.descricao, cents, venc, codigo, "").map_err(|e| ApiError::new(422, e.0))?))
}

pub async fn pagar(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>) -> ApiResult<Json<Value>> {
    st.financas.pagar_conta(rid).map(Json).map_err(|e| ApiError::new(if e.0.contains("já paga") { 409 } else { 404 }, e.0))
}

pub async fn precos(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({"itens": st.precos.listar().map_err(|e| ApiError::new(500, e.0))?})))
}

#[derive(Deserialize)]
pub struct PedidoPreco {
    item: String,
    /// Busca na web (E10.5). Com `url`, fica vazia.
    #[serde(default)]
    consulta: String,
    /// F23.04: página do produto.
    #[serde(default)]
    url: Option<String>,
    alvo_reais: Option<f64>,
}

pub async fn acompanhar(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoPreco>) -> ApiResult<Json<Value>> {
    let url = c.url.as_deref().map(str::trim).filter(|u| !u.is_empty());
    let consulta_ok = if url.is_some() { c.consulta.chars().count() <= 200 } else { (1..=200).contains(&c.consulta.chars().count()) };
    if !(1..=120).contains(&c.item.chars().count()) || !consulta_ok || c.alvo_reais.is_some_and(|a| !(a > 0.0 && a <= 10_000_000.0)) {
        return erro(422, "campo fora do limite");
    }
    let alvo = match c.alvo_reais {
        Some(a) => Some(parse_valor(&a.to_string()).map_err(|e| ApiError::new(422, e.0))?),
        None => None,
    };
    let r = match url {
        Some(u) => st.precos.adicionar_url(&c.item, u, alvo),
        None => st.precos.adicionar(&c.item, &c.consulta, alvo),
    };
    Ok(Json(r.map_err(|e| ApiError::new(422, e.0))?))
}

pub async fn preco_remover(_: Admin, State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    st.precos.remover(id).map_err(|e| ApiError::new(404, e.0))?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct Ligar {
    on: bool,
}

pub async fn preco_ligar(_: Admin, State(st): State<Estado>, Path(id): Path<i64>, Json(c): Json<Ligar>) -> ApiResult<Json<Value>> {
    st.precos.ligar(id, c.on).map_err(|e| ApiError::new(404, e.0))?;
    Ok(Json(json!({"ok": true})))
}

/// F23.04: lê agora um item com página (o da busca espera a volta diária, que confere a cota). Respeita o pânico,
/// o modo offline e as Ferramentas da web.
pub async fn preco_verificar(_: Admin, State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    if !st.settings.web_tools {
        return erro(409, "as Ferramentas da web estão desligadas");
    }
    if st.modos.panico() {
        return erro(409, "modo pânico ligado: nada sai para a internet");
    }
    let (precos, h) = (st.precos.clone(), tokio::runtime::Handle::current());
    let leitor = orion_core::precos_web::leitor_web();
    let alertas = tokio::task::spawn_blocking(move || {
        let ler = move |u: &str| h.block_on(leitor(u.to_string()));
        precos.verificar_com(None, Some(&ler), orion_core::util::agora(), Some(id))
    })
    .await
    .map_err(anyhow::Error::from)?
    .map_err(|e| ApiError::new(422, e.0))?;
    for a in &alertas {
        let _ = st.ops.notify("preco", &orion_core::vida::texto_alerta_preco(a), Some(&format!("preco:{id}:{}", chrono::Local::now().format("%Y%m%d"))), false);
    }
    let item = st.precos.listar().map_err(|e| ApiError::new(500, e.0))?.into_iter().find(|p| p["id"].as_i64() == Some(id));
    Ok(Json(json!({"alertas": alertas, "item": item})))
}

// ---------- F23.02: extratos OFX e CSV ----------

#[derive(Deserialize)]
pub struct PedidoExtrato {
    #[serde(default)]
    nome: String,
    /// O arquivo em base64 (a janela lê do disco; o núcleo decide o formato pelo conteúdo).
    base64: String,
}

/// Limite do corpo da prévia: o arquivo (5 MB) em base64 e folga.
pub fn limite_extrato() -> usize {
    orion_core::extratos::MAX_BYTES * 4 / 3 + 64 * 1024
}

/// Lê o extrato e devolve a prévia (nada é gravado). REGRAS.md: dado financeiro nunca vai à nuvem: a
/// categoria que a regra não acha vem só do modelo local.
pub async fn extrato_previa(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoExtrato>) -> ApiResult<Json<Value>> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(c.base64.trim()).map_err(|_| ApiError::new(422, "arquivo inválido"))?;
    let extrato = orion_core::extratos::ler(&bytes).map_err(|e| ApiError::new(422, e.0))?;
    let mut v = orion_core::extratos::previa(&st.memory, &extrato, st.gateway_local.as_ref()).await.map_err(|e| ApiError::new(500, e.0))?;
    v["arquivo"] = json!(c.nome.chars().filter(|ch| !ch.is_control()).take(120).collect::<String>());
    v["modelo_local"] = json!(st.gateway_local.is_some());
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct ConfirmacaoExtrato {
    #[serde(default)]
    conta: String,
    linhas: Vec<orion_core::extratos::LinhaConfirmada>,
    confirmado: bool,
}

pub async fn extrato_lancar(_: Admin, State(st): State<Estado>, Json(c): Json<ConfirmacaoExtrato>) -> ApiResult<Json<Value>> {
    if c.linhas.is_empty() {
        return erro(422, "marque ao menos uma linha");
    }
    let m = st.memory.clone();
    let r = tokio::task::spawn_blocking(move || orion_core::extratos::lancar(&m, &c.conta, &c.linhas, c.confirmado)).await.map_err(anyhow::Error::from)?;
    Ok(Json(r.map_err(|e| ApiError::new(422, e.0))?))
}

/// Visão do mês para a página Vida: resumo por categoria, contas abertas e o que veio de extrato.
pub async fn financas_visao(_: Admin, State(st): State<Estado>, Query(q): Query<MesQ>) -> ApiResult<Json<Value>> {
    let h = chrono::Local::now();
    let (ano, mes) = (q.ano.unwrap_or(h.year()), q.mes.unwrap_or(h.month()));
    let resumo = st.financas.resumo_mensal(ano, mes).map_err(|_| ApiError::new(422, "mês inválido"))?;
    let contas = st.financas.contas_abertas().map_err(|e| ApiError::new(500, e.0))?;
    let ini = NaiveDate::from_ymd_opt(ano, mes, 1).ok_or_else(|| ApiError::new(422, "mês inválido"))?;
    let fim = if mes == 12 { NaiveDate::from_ymd_opt(ano + 1, 1, 1) } else { NaiveDate::from_ymd_opt(ano, mes + 1, 1) }.ok_or_else(|| ApiError::new(422, "mês inválido"))?;
    let ts = |d: NaiveDate| d.and_hms_opt(0, 0, 0).and_then(|x| chrono::TimeZone::from_local_datetime(&chrono::Local, &x).earliest()).map(|x| x.timestamp() as f64).unwrap_or(0.0);
    let ultimos = st.memory.query(
        "SELECT id, ts, cents, category, description, source, reconciled FROM transactions WHERE ts >= ? AND ts < ? ORDER BY ts DESC LIMIT 60",
        &[&ts(ini), &ts(fim)],
    )?;
    let lancamentos: Vec<Value> = ultimos
        .iter()
        .map(|r| json!({"id": r["id"], "dia": orion_core::util::local(r["ts"].as_f64().unwrap_or(0.0)).format("%Y-%m-%d").to_string(), "cents": r["cents"], "categoria": r["category"], "descricao": r["description"], "origem": r["source"], "conferido": r["reconciled"].as_i64() == Some(1)}))
        .collect();
    Ok(Json(json!({"resumo": resumo, "contas": contas, "lancamentos": lancamentos})))
}

// ---------- F23.05: diário ----------

#[derive(Deserialize)]
pub struct DiaQ {
    dia: Option<String>,
}

fn dia_ou_hoje(d: Option<&str>) -> ApiResult<NaiveDate> {
    match d.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| ApiError::new(422, "dia: use AAAA-MM-DD")),
        None => Ok(chrono::Local::now().date_naive()),
    }
}

pub async fn diario_ver(_: Admin, State(st): State<Estado>, Query(q): Query<DiaQ>) -> ApiResult<Json<Value>> {
    let dia = dia_ou_hoje(q.dia.as_deref())?;
    let entrada = st.diario.entrada(dia).map_err(|e| ApiError::new(500, e.0))?;
    let tendencia = st.diario.tendencia(30).map_err(|e| ApiError::new(500, e.0))?;
    Ok(Json(json!({
        "dia": dia.to_string(), "pergunta": orion_core::diario::Diario::pergunta(dia), "entrada": entrada, "tendencia": tendencia,
        "tem_vault": st.diario.tem_vault(), "modelo_local": st.gateway_local.is_some(), "horario": st.settings.diary_at,
    })))
}

#[derive(Deserialize)]
pub struct PedidoDiario {
    #[serde(default)]
    dia: Option<String>,
    texto: String,
    /// Cápsula do tempo: devolve o texto daqui a N dias (1 a 3650).
    #[serde(default)]
    capsula_dias: Option<i64>,
}

pub async fn diario_salvar(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoDiario>) -> ApiResult<Json<Value>> {
    let dia = dia_ou_hoje(c.dia.as_deref())?;
    if dia > chrono::Local::now().date_naive() {
        return erro(422, "o diário não aceita dia futuro");
    }
    if !(1..=orion_core::diario::MAX_TEXTO).contains(&c.texto.trim().chars().count()) {
        return erro(422, "texto: de 1 a 20000 caracteres");
    }
    if c.capsula_dias.is_some_and(|d| !(1..=3650).contains(&d)) {
        return erro(422, "a cápsula vai de 1 a 3650 dias");
    }
    Ok(Json(st.diario.salvar(dia, &c.texto, c.capsula_dias).await.map_err(|e| ApiError::new(422, e.0))?))
}

pub async fn diario_apagar(_: Admin, State(st): State<Estado>, Path(dia): Path<String>) -> ApiResult<Json<Value>> {
    let dia = dia_ou_hoje(Some(&dia))?;
    st.diario.apagar(dia).map_err(|e| ApiError::new(500, e.0))?;
    Ok(Json(json!({"ok": true})))
}

// ---------- F23.03: Google Calendar ----------

pub async fn agenda_ver(_: Admin, State(st): State<Estado>) -> Json<Value> {
    let agora = orion_core::util::agora();
    let ini = agora - 6.0 * 3600.0;
    Json(json!({"estado": st.agenda.estado(), "eventos": st.agenda.eventos(ini, agora + 14.0 * 86400.0), "panico": st.modos.panico(), "offline": orion_ai::rede::offline()}))
}

#[derive(Deserialize)]
pub struct PedidoClienteGoogle {
    client_id: String,
    #[serde(default)]
    client_secret: String,
}

pub async fn agenda_configurar(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoClienteGoogle>) -> ApiResult<Json<Value>> {
    st.agenda.configurar(&c.client_id, &c.client_secret).map_err(|e| ApiError::new(422, e.0))?;
    Ok(Json(st.agenda.estado()))
}

/// Devolve o endereço de login do Google; a janela abre no navegador e o núcleo termina sozinho.
pub async fn agenda_conectar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ligado: nada sai para a internet");
    }
    let url = st.agenda.iniciar_conexao().await.map_err(|e| ApiError::new(409, e.0))?;
    Ok(Json(json!({"url": url})))
}

pub async fn agenda_desconectar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    st.agenda.desconectar().await.map_err(|e| ApiError::new(500, e.0))?;
    Ok(Json(st.agenda.estado()))
}

pub async fn agenda_sincronizar(_: Admin, State(st): State<Estado>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ligado: nada sai para a internet");
    }
    let n = st.agenda.sincronizar().await.map_err(|e| ApiError::new(409, e.0))?;
    Ok(Json(json!({"eventos": n})))
}

#[derive(Deserialize)]
pub struct PedidoPausa {
    pausado: bool,
}

pub async fn agenda_pausar(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoPausa>) -> Json<Value> {
    st.agenda.pausar(c.pausado);
    Json(st.agenda.estado())
}

/// Cria o evento. A janela só chama depois do seu clique em Criar, que é a confirmação.
pub async fn agenda_criar(_: Admin, State(st): State<Estado>, Json(e): Json<orion_core::google_agenda::EventoNovo>) -> ApiResult<Json<Value>> {
    if st.modos.panico() {
        return erro(409, "modo pânico ligado: nada sai para a internet");
    }
    Ok(Json(st.agenda.criar(&e).await.map_err(|e| ApiError::new(422, e.0))?))
}

#[derive(Deserialize)]
pub struct PedidoSimulacao {
    saldo_reais: f64,
    #[serde(default)]
    extra_mensal_reais: f64,
    meses: u32,
}

pub async fn simulacao(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoSimulacao>) -> ApiResult<Json<Value>> {
    if c.saldo_reais.abs() > 10_000_000.0 || !(0.0..=10_000_000.0).contains(&c.extra_mensal_reais) || !(1..=120).contains(&c.meses) {
        return erro(422, "campo fora do limite");
    }
    let hist = st.financas.historico_mensal(12).map_err(|e| ApiError::new(500, e.0))?;
    let faixas = simular((c.saldo_reais * 100.0).round() as i64, &hist, (c.extra_mensal_reais * 100.0).round() as i64, c.meses, 10_000, None).map_err(|e| ApiError::new(409, e.0))?;
    Ok(Json(json!({"meses": c.meses, "base_meses": hist.len(), "faixas_cents": faixas, "aviso": "faixas de cenário, não previsão"})))
}

#[derive(Deserialize)]
pub struct PedidoFatura {
    texto: String,
}

/// Lê a fatura (texto já extraído do PDF, localmente) e devolve as linhas para revisar.
pub async fn previa_fatura(_: Admin, Json(c): Json<PedidoFatura>) -> ApiResult<Json<Value>> {
    if !(1..=60_000).contains(&c.texto.chars().count()) {
        return erro(422, "texto: entre 1 e 60000 caracteres");
    }
    let linhas = parse_fatura(&c.texto, None);
    let total: i64 = linhas.iter().map(|x| x["cents"].as_i64().unwrap_or(0)).sum();
    Ok(Json(json!({"linhas": linhas, "total_cents": total})))
}

#[derive(Deserialize)]
pub struct LinhaFatura {
    descricao: String,
    cents: i64,
}

#[derive(Deserialize)]
pub struct ConfirmacaoFatura {
    linhas: Vec<LinhaFatura>,
    confirmado: bool,
}

pub async fn confirmar_fatura(_: Admin, State(st): State<Estado>, Json(c): Json<ConfirmacaoFatura>) -> ApiResult<Json<Value>> {
    if c.linhas.is_empty() || c.linhas.len() > 500 || c.linhas.iter().any(|l| !(1..=200).contains(&l.descricao.chars().count()) || !(1..=1_000_000_000).contains(&l.cents)) {
        return erro(422, "linhas fora do limite");
    }
    let linhas: Vec<Value> = c.linhas.iter().map(|l| json!({"cents": l.cents, "descricao": l.descricao})).collect();
    let n = lancar_fatura(&st.financas, &linhas, c.confirmado).map_err(|e| ApiError::new(422, e.0))?;
    Ok(Json(json!({"lancadas": n})))
}

#[derive(Deserialize)]
pub struct IntervaloQ {
    de: Option<f64>,
    ate: Option<f64>,
}

/// E10.8: conversas, gastos, tela, área de transferência, cápsulas, documentos, diário e commits.
pub async fn timeline(_: Admin, State(st): State<Estado>, Query(q): Query<IntervaloQ>) -> ApiResult<Json<Value>> {
    let agora = orion_core::util::agora();
    let (ini, fim) = (q.de.unwrap_or(agora - 7.0 * 86400.0), q.ate.unwrap_or(agora));
    if fim < ini || fim - ini > 62.0 * 86400.0 {
        return erro(422, "intervalo inválido (até 62 dias)");
    }
    let (m, v, r) = (st.memory.clone(), st.settings.vault_dir.clone(), st.settings.repos.clone());
    let itens = tokio::task::spawn_blocking(move || linha_do_tempo(&m, ini, fim, v.as_deref(), &r)).await.map_err(anyhow::Error::from)?.map_err(|e| ApiError::new(500, e.0))?;
    Ok(Json(json!({"itens": itens})))
}

fn fechar_sonho(st: &Estado, rid: i64) -> ApiResult<()> {
    let agora = st.memory.now();
    st.memory.tx(|c| Ok(c.execute("UPDATE notifications SET delivered_at=? WHERE id=? AND kind='sonho'", orion_store::rusqlite::params![agora, rid]).map(|_| ())?))?;
    Ok(())
}

/// "boa" grava a ideia como fato (E10.9). Só então ela entra na memória.
pub async fn sonho_boa(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>) -> ApiResult<Json<Value>> {
    let rows = st.memory.query("SELECT text FROM notifications WHERE id=? AND kind='sonho' AND delivered_at IS NULL", &[&rid])?;
    let Some(r) = rows.first() else { return erro(404, "sonho não encontrado") };
    let t = r["text"].as_str().unwrap_or("");
    let ideia = t.strip_prefix("Sonho do dia: ").unwrap_or(t).to_string();
    st.memory.add_fact(&ideia, "sonho", None)?;
    fechar_sonho(&st, rid)?;
    Ok(Json(json!({"fato": ideia})))
}

pub async fn sonho_descartar(_: Admin, State(st): State<Estado>, Path(rid): Path<i64>) -> ApiResult<Json<Value>> {
    fechar_sonho(&st, rid)?;
    Ok(Json(json!({"ok": true})))
}

pub async fn foco_estado(_: Admin, State(st): State<Estado>) -> Json<Value> {
    Json(json!({"ativo": st.foco.ativo()}))
}

#[derive(Deserialize)]
pub struct PedidoFoco {
    minutos: i64,
}

/// REGRAS.md: o bloco só habilita a pergunta discreta; não bloqueia nada.
pub async fn foco_iniciar(_: Admin, State(st): State<Estado>, Json(c): Json<PedidoFoco>) -> ApiResult<Json<Value>> {
    if !(5..=240).contains(&c.minutos) {
        return erro(422, "minutos: de 5 a 240");
    }
    st.foco.iniciar(c.minutos).map_err(|e| ApiError::new(422, e.0))?;
    Ok(Json(json!({"ativo": true, "minutos": c.minutos})))
}
