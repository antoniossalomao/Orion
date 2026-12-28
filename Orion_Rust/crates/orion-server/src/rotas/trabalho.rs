//! Desfazer escritas do Orion (F04.13), pontos de restauração por tarefa (F04.14), a regra do terminal de um comando do painel do chat
//! (`/terminal/run`) e o terminal ao vivo (`/terminal/vivo`, F11.02).
//!
//! O terminal roda só o que você digitou na janela: nada que o modelo escreveu vira comando
//! (REGRAS.md: o que o modelo escreve nunca vira comando para o computador). Comando que não é leitura
//! provada só roda depois da sua confirmação na própria janela (REGRAS.md: shell só roda sem
//! confirmação o que é leitura provada); comando que cita pasta bloqueada é negado; no pânico nada roda
//! (REGRAS.md: pânico é corte).
//!
//! O terminal ao vivo é um PowerShell num pseudo-console (ConPTY): cada tecla vai direto ao shell, então
//! não há linha para classificar. Por isso abrir pede sua confirmação na janela (dispensada sob a
//! autorização persistente), exige as Ferramentas do computador ligadas e é recusado com pasta bloqueada;
//! pânico ou ferramentas desligadas fecham todos (REGRAS.md: terminal ao vivo é você digitando; o Orion não
//! escreve nele). Nenhuma ferramenta do modelo chega a estas rotas.

use crate::estado::Estado;
use crate::http::*;
use axum::extract::{Path, State};
use axum::Json;
use base64::Engine;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub async fn desfazer_listar(_: Admin) -> Json<Value> {
    Json(json!({"acoes": orion_core::desfazer::listar()}))
}

pub async fn desfazer(_: Admin, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return erro(422, "id inválido");
    }
    let r = tokio::task::spawn_blocking(move || orion_core::desfazer::desfazer(&id)).await.map_err(anyhow::Error::from)?;
    match r {
        Ok(msg) => {
            tracing::info!(target: "orion.audit", "desfazer_escrita");
            Ok(Json(json!({"ok": true, "aviso": msg})))
        }
        Err(e) => erro(409, e),
    }
}

fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Pontos de restauração (F04.14), do mais novo para o mais antigo, sem as cópias.
pub async fn checkpoints_listar(_: Admin) -> Json<Value> {
    let l: Vec<Value> = orion_core::checkpoints::listar()
        .iter()
        .map(|p| {
            json!({"id": p.id, "nome": p.nome, "sessao": p.sessao, "criado": p.criado, "fechado": p.fechado,
                "restaurado": p.restaurado, "aberto": p.aberto(), "mudancas": p.mudancas, "incompleto": p.incompleto,
                "arquivos": p.arquivos()})
        })
        .collect();
    Json(json!({"pontos": l}))
}

/// Volta o que a tarefa do ponto mudou; o que mudou depois dela fica e vai no relatório.
pub async fn checkpoint_restaurar(_: Admin, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    if !id_valido(&id) {
        return erro(422, "id inválido");
    }
    let r = tokio::task::spawn_blocking(move || orion_core::checkpoints::restaurar(&id)).await.map_err(anyhow::Error::from)?;
    match r {
        Ok((aviso, rel)) => {
            tracing::info!(target: "orion.audit", "restaurar_checkpoint");
            Ok(Json(json!({"ok": true, "aviso": aviso, "parcial": rel.parcial(), "relatorio": rel})))
        }
        Err(e) => erro(409, e),
    }
}

pub async fn checkpoint_renomear(_: Admin, Path(id): Path<String>, Json(b): Json<Value>) -> ApiResult<Json<Value>> {
    let nome = b["nome"].as_str().unwrap_or("").trim().to_string();
    if !id_valido(&id) || nome.is_empty() {
        return erro(422, "id ou nome inválido");
    }
    match tokio::task::spawn_blocking(move || orion_core::checkpoints::renomear(&id, &nome)).await.map_err(anyhow::Error::from)? {
        Ok(()) => Ok(Json(json!({"ok": true}))),
        Err(e) => erro(404, e),
    }
}

pub async fn checkpoint_apagar(_: Admin, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    if !id_valido(&id) {
        return erro(422, "id inválido");
    }
    match tokio::task::spawn_blocking(move || orion_core::checkpoints::apagar(&id)).await.map_err(anyhow::Error::from)? {
        Ok(()) => Ok(Json(json!({"ok": true}))),
        Err(e) => erro(404, e),
    }
}

/// Decide se o comando roda já, pede confirmação ou é negado.
pub fn avaliar(st: &Estado, cmd: &str) -> Result<Option<String>, String> {
    if st.modos.panico() {
        return Err("modo pânico: o terminal não executa nada".into());
    }
    let guard = &st.policy.path_guard;
    if let Some(m) = guard.command_touches_blocked(cmd) {
        return Err(format!("negado: {m}"));
    }
    if !guard.blocked_roots.is_empty() {
        return Ok(Some("há pastas bloqueadas: todo comando pede confirmação".into()));
    }
    let v = orion_policy::classify_command(cmd);
    Ok((!v.read_only).then(|| format!("não é só leitura ({})", v.reason)))
}

/// Sessões do terminal ao vivo deste processo.
static TERMINAIS: LazyLock<orion_term::Terminais> = LazyLock::new(orion_term::Terminais::new);

/// Espera de cada leitura do terminal ao vivo: a janela pergunta de novo logo em seguida.
const ESPERA_LEITURA: std::time::Duration = std::time::Duration::from_millis(350);

/// Fecha todos os terminais ao vivo (janela fechada, pânico, ferramentas desligadas). Devolve quantos.
pub fn fechar_terminais() -> usize {
    let n = TERMINAIS.fechar_todos();
    if n > 0 {
        tracing::info!(target: "orion.audit", fechados = n, "terminal_vivo_fechar_todos");
    }
    n
}

/// Por que o terminal ao vivo não pode ficar aberto agora (`None` = pode). Vale para abrir e para cada
/// escrita e leitura: pânico e ferramentas desligadas cortam o que já está aberto.
pub fn vivo_bloqueio(panico: bool, ferramentas: bool, pastas_bloqueadas: bool) -> Option<(u16, &'static str)> {
    if panico {
        return Some((409, "modo pânico: o terminal ao vivo fica fechado"));
    }
    if !ferramentas {
        return Some((409, "habilite Ferramentas do computador nas Configurações"));
    }
    if pastas_bloqueadas {
        return Some((403, "há pastas bloqueadas: o terminal ao vivo fica desligado; use o terminal de um comando, que confere cada linha"));
    }
    None
}

fn bloqueio_agora(st: &Estado) -> Option<(u16, &'static str)> {
    vivo_bloqueio(st.modos.panico(), st.tool_permissions.lock().desktop_tools, !st.policy.path_guard.blocked_roots.is_empty())
}

/// Corta tudo e devolve o erro quando o terminal ao vivo não pode mais ficar aberto.
fn cortar_se_preciso(st: &Estado) -> ApiResult<()> {
    if let Some((status, motivo)) = bloqueio_agora(st) {
        fechar_terminais();
        return erro(status, motivo);
    }
    Ok(())
}

fn conferir_id(id: &str) -> ApiResult<()> {
    if id.is_empty() || id.len() > 16 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return erro(422, "id inválido");
    }
    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VivoAbrir {
    #[serde(default = "cols_padrao")]
    cols: u16,
    #[serde(default = "rows_padrao")]
    rows: u16,
    /// Pasta do projeto da conversa; vazia abre na sua pasta pessoal.
    #[serde(default)]
    pasta: String,
    /// Sua confirmação na janela (o aviso de que cada tecla vai direto ao shell).
    #[serde(default)]
    confirmado: bool,
}

fn cols_padrao() -> u16 {
    80
}
fn rows_padrao() -> u16 {
    24
}

/// Pasta onde o shell começa: a pedida, se existir e for pasta; senão a pessoal.
pub fn pasta_inicial(pedida: &str) -> Result<std::path::PathBuf, &'static str> {
    if pedida.trim().is_empty() {
        return Ok(orion_core::util::home());
    }
    if pedida.len() > 4096 {
        return Err("pasta inválida");
    }
    match std::fs::canonicalize(pedida) {
        Ok(p) if p.is_dir() => Ok(p),
        _ => Err("a pasta do projeto não existe"),
    }
}

pub async fn vivo_abrir(_: Admin, State(st): State<Estado>, Json(r): Json<VivoAbrir>) -> ApiResult<Json<Value>> {
    if let Some((status, motivo)) = bloqueio_agora(&st) {
        return erro(status, motivo);
    }
    let sem_confirmacao = st.tool_permissions.lock().without_confirmation;
    if !r.confirmado && !sem_confirmacao {
        return Ok(Json(json!({"confirmar": true,
            "motivo": "No terminal ao vivo, tudo o que você digitar roda direto no PowerShell, sem a confirmação por comando. O Orion não escreve nele."})));
    }
    let pasta = match pasta_inicial(&r.pasta) {
        Ok(p) => p,
        Err(e) => return erro(422, e),
    };
    // REGRAS.md: falha de auditoria nega a ação (abrir não é leitura)
    st.ops.audit_add(&json!({"tool":"terminal_vivo", "action":"abrir"}))?;
    let env: Vec<(String, String)> = orion_core::util::env_limpo().into_iter().collect();
    let opcoes = orion_term::Opcoes::shell(pasta, env, r.cols, r.rows);
    let id = tokio::task::spawn_blocking(move || TERMINAIS.abrir(opcoes)).await.map_err(anyhow::Error::from)?.map_err(|e| ApiError::new(500, e))?;
    Ok(Json(json!({"id": id})))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VivoEscrever {
    dados: String,
}

pub async fn vivo_escrever(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(r): Json<VivoEscrever>) -> ApiResult<Json<Value>> {
    conferir_id(&id)?;
    cortar_se_preciso(&st)?;
    if r.dados.len() > orion_term::MAX_ESCRITA {
        return erro(413, "texto grande demais para o terminal");
    }
    tokio::task::spawn_blocking(move || TERMINAIS.escrever(&id, r.dados.as_bytes())).await.map_err(anyhow::Error::from)?.map_err(|e| ApiError::new(409, e))?;
    Ok(Json(json!({"ok": true})))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VivoTamanho {
    cols: u16,
    rows: u16,
}

pub async fn vivo_tamanho(_: Admin, State(st): State<Estado>, Path(id): Path<String>, Json(r): Json<VivoTamanho>) -> ApiResult<Json<Value>> {
    conferir_id(&id)?;
    cortar_se_preciso(&st)?;
    TERMINAIS.redimensionar(&id, r.cols, r.rows).map_err(|e| ApiError::new(409, e))?;
    Ok(Json(json!({"ok": true})))
}

/// Saída nova (em base64, os bytes como vieram) e, quando o shell saiu, `fim` com o código.
pub async fn vivo_ler(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    conferir_id(&id)?;
    if let Some((_, motivo)) = bloqueio_agora(&st) {
        fechar_terminais();
        return Ok(Json(json!({"dados": "", "fim": true, "codigo": null, "motivo": motivo})));
    }
    let l = tokio::task::spawn_blocking(move || TERMINAIS.ler(&id, ESPERA_LEITURA)).await.map_err(anyhow::Error::from)?;
    Ok(Json(match l {
        Ok(l) => json!({"dados": base64::engine::general_purpose::STANDARD.encode(&l.dados), "fim": l.fim.is_some(), "codigo": l.fim}),
        Err(e) => json!({"dados": "", "fim": true, "codigo": null, "motivo": e}),
    }))
}

pub async fn vivo_fechar(_: Admin, State(st): State<Estado>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    conferir_id(&id)?;
    let fechou = TERMINAIS.fechar(&id);
    if fechou {
        // fechar nunca é barrado: o audit que falhar só fica no log
        if let Err(e) = st.ops.audit_add(&json!({"tool":"terminal_vivo", "action":"fechar"})) {
            tracing::warn!("audit do fechamento do terminal ao vivo falhou: {e}");
        }
    }
    Ok(Json(json!({"ok": fechou})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_ao_vivo_fecha_no_panico_sem_ferramentas_e_com_pasta_bloqueada() {
        assert_eq!(vivo_bloqueio(false, true, false), None);
        assert_eq!(vivo_bloqueio(true, true, false).map(|b| b.0), Some(409), "pânico é corte");
        assert_eq!(vivo_bloqueio(false, false, false).map(|b| b.0), Some(409));
        assert_eq!(vivo_bloqueio(false, true, true).map(|b| b.0), Some(403), "com pasta bloqueada só o terminal de um comando");
        assert!(vivo_bloqueio(true, false, true).unwrap().1.contains("pânico"), "pânico vem primeiro");
    }

    #[test]
    fn pasta_inicial_so_aceita_pasta_que_existe() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(pasta_inicial(d.path().to_str().unwrap()).unwrap(), std::fs::canonicalize(d.path()).unwrap());
        let f = d.path().join("arquivo.txt");
        std::fs::write(&f, "x").unwrap();
        assert!(pasta_inicial(f.to_str().unwrap()).is_err(), "arquivo não é pasta");
        assert!(pasta_inicial(d.path().join("nao-existe").to_str().unwrap()).is_err());
        assert_eq!(pasta_inicial("  ").unwrap(), orion_core::util::home());
    }

    #[test]
    fn id_do_terminal_so_letras_e_numeros() {
        assert!(conferir_id("t12").is_ok());
        assert!(conferir_id("../x").is_err());
        assert!(conferir_id("").is_err());
    }

    #[test]
    fn leitura_roda_e_escrita_confirma() {
        assert!(orion_policy::classify_command("dir").read_only || orion_policy::classify_command("ls").read_only);
        assert!(!orion_policy::classify_command("Remove-Item x").read_only);
    }
}
