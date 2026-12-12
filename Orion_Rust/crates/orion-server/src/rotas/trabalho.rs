//! Desfazer escritas do Orion (F04.13) e a regra do terminal do painel do chat (`/terminal/run`).
//!
//! O terminal roda só o que você digitou na janela: nada que o modelo escreveu vira comando
//! (REGRAS.md: o que o modelo escreve nunca vira comando para o computador). Comando que não é leitura
//! provada só roda depois da sua confirmação na própria janela (REGRAS.md: shell só roda sem
//! confirmação o que é leitura provada); comando que cita pasta bloqueada é negado; no pânico nada roda
//! (REGRAS.md: pânico é corte).

use crate::estado::Estado;
use crate::http::*;
use axum::extract::Path;
use axum::Json;
use serde_json::{json, Value};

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

#[cfg(test)]
mod tests {
    #[test]
    fn leitura_roda_e_escrita_confirma() {
        assert!(orion_policy::classify_command("dir").read_only || orion_policy::classify_command("ls").read_only);
        assert!(!orion_policy::classify_command("Remove-Item x").read_only);
    }
}
