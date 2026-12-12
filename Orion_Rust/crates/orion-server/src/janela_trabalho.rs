//! Pedidos da janela que faltavam atendente: desfazer, decidir o diff, terminal e agente do Maestro.
//!
//! - `desfazer {id}`: ids `u-…` são escritas do Orion com recibo (F04.13, `orion_core::desfazer`).
//! - `diff_decidir {id,allow}`: decide a aprovação pendente mostrada na aba Diff (a mesma de `aprovar`).
//! - `terminal {cmd,confirmed}` → `{lines, confirm}`: roda pelo `/terminal/run` (comando seu; o que não é
//!   leitura provada volta pedindo confirmação, REGRAS.md: shell só roda sem confirmação o que é leitura provada).
//! - `maestro_agente {agent}`: quem planeja as missões (REGRAS.md: o Maestro é o terminal que você escolheu).
use crate::janela::Janela;
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// Linhas do diff mostradas por arquivo pendente.
const MAX_DIFF: usize = 400;

impl Janela {
    pub(crate) async fn trabalho(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "desfazer" => self.desfazer(s(arg, "id")).await,
            "diff_decidir" => {
                let id = s(arg, "id");
                if id.is_empty() {
                    Err("Nenhuma alteração pendente nesta conversa.".into())
                } else {
                    self.aprovar(id, arg["allow"].as_bool().unwrap_or(false)).await.map(|_| Value::Null)
                }
            }
            "terminal" => self.terminal(s(arg, "cmd"), arg["confirmed"].as_bool().unwrap_or(false)).await,
            "maestro_agente" => self.api.put("/canvas-config", json!({"agent":s(arg,"agent")})).await.map(|_| Value::Null),
            _ => return None,
        })
    }

    async fn desfazer(&self, id: &str) -> Result<Value, String> {
        let Some(real) = id.strip_prefix("u-") else { return Err("Esta ação não tem desfazer.".into()) };
        let v = self.api.post(&format!("/desfazer/{real}"), json!({})).await?;
        Ok(json!({"aviso":s(&v,"aviso")}))
    }

    async fn terminal(&self, cmd: &str, confirmed: bool) -> Result<Value, String> {
        let v = self.api.post("/terminal/run", json!({"command":cmd,"confirmed":confirmed})).await?;
        Ok(map_terminal(&v))
    }

    /// Escritas do Orion que ainda podem ser desfeitas, no formato da lista de atividade.
    pub(crate) async fn atos_desfazer(&self) -> Vec<Value> {
        let v = self.api.get("/desfazer").await.unwrap_or(Value::Null);
        map_desfazer(&v)
    }

    /// Aba Diff: escritas de arquivo aguardando aprovação nesta conversa.
    pub(crate) async fn diff_pendente(&self, sessao: &str) -> (Value, Vec<String>, String) {
        let v = self.api.get("/approvals").await.unwrap_or(Value::Null);
        map_diff(&v, sessao)
    }
}

pub(crate) fn map_terminal(v: &Value) -> Value {
    if v["confirmar"].as_bool() == Some(true) {
        return json!({"lines":[format!("Confirme: {}. Pressione Enter de novo para rodar.", s(v,"motivo"))],"confirm":true});
    }
    let mut lines: Vec<String> = vec![];
    for k in ["saida", "erro"] {
        lines.extend(s(v, k).lines().map(str::to_string));
    }
    if let Some(c) = v["codigo"].as_i64().filter(|c| *c != 0) {
        lines.push(format!("(saiu com código {c})"));
    }
    json!({"lines":lines,"confirm":false})
}

pub(crate) fn map_desfazer(v: &Value) -> Vec<Value> {
    v["acoes"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .take(20)
        .map(|e| {
            let quando = e["ts"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
            let desfeito = e["desfeito"].as_bool().unwrap_or(false);
            let verbo = match s(e, "acao") {
                "criou" => "Criou",
                "acrescentou" => "Acrescentou em",
                _ => "Sobrescreveu",
            };
            json!({"id":format!("u-{}",s(e,"id")),"when":quando,"text":format!("{verbo} {}",s(e,"path")),"kind":"ok",
                "label": if desfeito { "desfeito" } else { "automático" },"undoable":true,"undone":desfeito})
        })
        .collect()
}

/// `(diff, arquivos, id da aprovação)` da primeira escrita pendente da sessão.
pub(crate) fn map_diff(v: &Value, sessao: &str) -> (Value, Vec<String>, String) {
    let pend: Vec<&Value> = v.as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().filter(|a| !sessao.is_empty() && s(a, "session_id") == sessao && s(a, "tool") == "escrever_arquivo").collect();
    let Some(a) = pend.first() else { return (json!([]), vec![], String::new()) };
    let path = s(&a["args"], "path");
    let lines = orion_core::desfazer::previa(path, s(&a["args"], "conteudo"), s(&a["args"], "modo") == "a", MAX_DIFF);
    (json!([{"file":path,"lines":lines}]), vec![path.to_string()], s(a, "id").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_mostra_saida_e_pede_confirmacao() {
        let r = map_terminal(&json!({"codigo":1,"saida":"a\nb","erro":"c"}));
        assert_eq!(r["lines"], json!(["a", "b", "c", "(saiu com código 1)"]));
        let r = map_terminal(&json!({"confirmar":true,"motivo":"não é só leitura"}));
        assert_eq!(r["confirm"], true);
    }

    #[test]
    fn desfazer_vira_atividade() {
        let l = map_desfazer(&json!({"acoes":[{"id":"abc","ts":0,"path":"C:/x.txt","acao":"criou","desfeito":false}]}));
        assert_eq!(l[0]["id"], "u-abc");
        assert_eq!(l[0]["undoable"], true);
        assert_eq!(l[0]["text"], "Criou C:/x.txt");
    }

    #[test]
    fn diff_so_da_sessao_e_da_escrita() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.txt");
        std::fs::write(&f, "um\n").unwrap();
        let p = f.to_str().unwrap();
        let v = json!([{"id":"x","session_id":"outra","tool":"escrever_arquivo","args":{"path":p,"conteudo":"dois\n"}},
            {"id":"y","session_id":"s1","tool":"escrever_arquivo","args":{"path":p,"conteudo":"dois\n"}}]);
        let (diff, arqs, id) = map_diff(&v, "s1");
        assert_eq!(id, "y");
        assert_eq!(arqs, [p]);
        assert_eq!(diff[0]["lines"], json!(["-um", "+dois"]));
        assert_eq!(map_diff(&v, "").2, "");
    }
}
