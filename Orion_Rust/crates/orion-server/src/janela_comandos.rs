//! Comandos de barra no chat da janela: `/ajuda`, `/mcp`, `/skill`, `/nuvem`, `/tarefa`, `/maestro`, `/tutor` e `/voz`.
//!
//! São comandos seus: não passam pelo modelo e nada que o modelo escreve vira um deles (REGRAS.md: o
//! que o modelo escreve nunca vira comando para o computador). `/nuvem <claude|codex> <tarefa>` abre a
//! tarefa na nuvem pela rota de sempre, que exige `ORION_NUVEM` e recusa o resto (REGRAS.md: tarefa
//! na nuvem só por pedido seu, pelas CLIs oficiais). `/tarefa <objetivo>` abre uma tarefa em segundo
//! plano, que só lê e propõe. `/maestro <pedido>` cria a missão, que espera o
//! Aprovar quando usa CLI. `/tutor <nota ou tema>` liga o modo tutor socrático nesta conversa e `/tutor sair`
//! desliga (F24.02); a nota vai ao modelo como dado. Texto que não começa por um destes segue para o chat normal.
use crate::janela::Janela;
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

pub const AJUDA: &str = "Comandos do chat:\n- `/mcp`: servidores MCP e o estado de cada um\n- `/skill`: skills e se estão ligadas\n- `/nuvem`: tarefas na nuvem; `/nuvem claude <tarefa>` ou `/nuvem codex <tarefa>` abre uma\n- `/tarefa <objetivo>`: o Orion pesquisa sozinho em segundo plano, só lê e propõe\n- `/maestro <pedido>`: monta uma missão no Maestro (com CLI, espera o seu Aprovar)\n- `/tutor <nota ou tema>`: o Orion vira tutor e faz perguntas sobre a nota; `/tutor sair` encerra\n- `/voz`: liga ou desliga a voz ao vivo\n- `/ajuda`: mostra isto";

/// Comando reconhecido: `(nome, resto)`. `None` para texto comum (inclusive caminho como `/home/...`).
pub fn comando(texto: &str) -> Option<(&'static str, String)> {
    let t = texto.trim();
    let (cab, resto) = t.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim().to_string())).unwrap_or((t, String::new()));
    let nome = match cab.to_lowercase().as_str() {
        "/ajuda" | "/help" | "/comandos" => "ajuda",
        "/mcp" => "mcp",
        "/skill" | "/skills" => "skill",
        "/nuvem" => "nuvem",
        "/tarefa" | "/task" => "tarefa",
        "/maestro" => "maestro",
        "/tutor" => "tutor",
        "/voz" => "voz",
        _ => return None,
    };
    Some((nome, resto))
}

pub fn texto_mcp(servidores: &Value, conexoes: &Value) -> String {
    let mut l = vec![];
    for sv in servidores["servidores"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let n = sv["ferramentas"].as_array().map(|a| a.len()).unwrap_or(0);
        let mudaram = sv["mudaram"].as_array().map(|a| a.len()).unwrap_or(0);
        let aviso = if mudaram > 0 { format!(" · {mudaram} ferramenta(s) mudaram e estão bloqueadas") } else { String::new() };
        l.push(format!("- **{}** (mcp.json): {} · {n} ferramenta(s){aviso}", s(sv, "nome"), s(sv, "status")));
    }
    for c in conexoes.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let erro = Some(s(c, "error")).filter(|e| !e.is_empty()).map(|e| format!(" ({e})")).unwrap_or_default();
        l.push(format!("- **{}**: {}{erro}", s(c, "id"), s(c, "state")));
    }
    if l.is_empty() {
        return "Nenhum servidor MCP configurado. Adicione em Configurações › Conectores e extensões.".into();
    }
    format!("Servidores MCP:\n{}", l.join("\n"))
}

pub fn texto_skills(v: &Value) -> String {
    let l: Vec<String> = v
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .map(|k| {
            let nome = Some(s(k, "name")).filter(|n| !n.is_empty()).unwrap_or(s(k, "id"));
            format!("- **{nome}**: {}", if k["enabled"].as_bool().unwrap_or(false) { "ligada" } else { "desligada" })
        })
        .collect();
    if l.is_empty() {
        return "Nenhuma skill instalada.".into();
    }
    format!("Skills:\n{}", l.join("\n"))
}

pub fn texto_nuvem(v: &Value) -> String {
    let l: Vec<String> = v
        .as_array()
        .or(v["tarefas"].as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .take(15)
        .map(|t| format!("- [{}] {}: {}", s(t, "servico"), s(t, "titulo"), s(t, "estado")))
        .collect();
    if l.is_empty() {
        return "Nenhuma tarefa na nuvem.".into();
    }
    format!("Tarefas na nuvem:\n{}", l.join("\n"))
}

impl Janela {
    /// Responde um comando de barra sem chamar o modelo. `None`: não é comando.
    pub(crate) async fn comando_do_chat(&self, conv: &str, texto: &str) -> Option<Result<Value, String>> {
        let (nome, resto) = comando(texto)?;
        let r: Result<String, String> = match nome {
            "ajuda" => Ok(AJUDA.into()),
            "mcp" => {
                let sv = self.api.get("/mcp/servidores").await.unwrap_or(Value::Null);
                let cx = self.api.get("/mcp/connections").await.unwrap_or(Value::Null);
                Ok(texto_mcp(&sv, &cx))
            }
            "skill" => self.api.get("/skills").await.map(|v| texto_skills(&v)),
            "nuvem" if resto.is_empty() => self.api.get("/nuvem").await.map(|v| texto_nuvem(&v)),
            "nuvem" => match resto.split_once(char::is_whitespace) {
                Some((sv, tarefa)) if matches!(sv.to_lowercase().as_str(), "claude" | "codex") && !tarefa.trim().is_empty() => self
                    .api
                    .post("/nuvem", json!({"servico":sv.to_lowercase(),"tarefa":tarefa.trim()}))
                    .await
                    .map(|t| format!("Tarefa aberta no {}: {}. Acompanhe em Segundo plano.", s(&t, "servico"), s(&t, "titulo"))),
                _ => Err("Use /nuvem claude <tarefa> ou /nuvem codex <tarefa>.".into()),
            },
            "tarefa" if resto.is_empty() => Err("Diga o objetivo: /tarefa <o que pesquisar ou preparar>.".into()),
            "tarefa" => self.api.post("/tarefas-bg", json!({"objetivo":resto})).await.map(|_| "Tarefa aberta. Acompanhe em Segundo plano; eu aviso quando terminar.".to_string()),
            "maestro" if resto.is_empty() => Err("Diga o pedido: /maestro <o que fazer>.".into()),
            "maestro" => self
                .api
                .post("/maestro", json!({"pedido":resto}))
                .await
                .map(|m| format!("Missão criada ({}). Ela aparece no Maestro; se usar Claude ou Codex, espera o seu Aprovar.", s(&m, "estado"))),
            "tutor" => match self.conversa_real(conv).await {
                Ok(id) => self.api.post("/estudo/tutor", json!({"sessao_id": id, "pedido": resto})).await.map(|v| s(&v, "text").to_string()),
                Err(e) => Err(e),
            },
            "voz" => self.voz_ao_vivo().await.map(|_| "Voz ao vivo alternada.".to_string()),
            _ => return None,
        };
        // a resposta do comando aparece como a do Orion; erro do núcleo também, para você ler
        let texto = r.unwrap_or_else(|e| e);
        Some(Ok(json!({"conv":conv,"text":texto,"tools":[],"approval":null})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_comandos_conhecidos() {
        assert_eq!(comando("/tarefa comparar bancos"), Some(("tarefa", "comparar bancos".into())));
        assert_eq!(comando("/nuvem codex corrigir o CI"), Some(("nuvem", "codex corrigir o CI".into())));
        assert_eq!(comando("  /MCP "), Some(("mcp", String::new())));
        assert_eq!(comando("/home/antonio/notas.md o que tem aqui?"), None);
        assert_eq!(comando("me explica /mcp"), None);
        assert_eq!(comando("/tutor Redes de computadores"), Some(("tutor", "Redes de computadores".into())));
    }

    #[test]
    fn listas_legiveis() {
        let sv = json!({"servidores":[{"nome":"fs","status":"ok (3 ferramentas)","ferramentas":[1,2,3],"mudaram":["fs__x"]}]});
        let t = texto_mcp(&sv, &json!([{"id":"gh","state":"failed","error":"saiu"}]));
        assert!(t.contains("**fs** (mcp.json): ok (3 ferramentas) · 3 ferramenta(s) · 1 ferramenta(s) mudaram"));
        assert!(t.contains("**gh**: failed (saiu)"));
        assert!(texto_mcp(&Value::Null, &Value::Null).starts_with("Nenhum servidor"));
        assert_eq!(texto_skills(&json!([{"id":"a","name":"Resumo","enabled":true}])), "Skills:\n- **Resumo**: ligada");
        assert_eq!(texto_nuvem(&json!([{"servico":"codex","titulo":"T","estado":"rodando"}])), "Tarefas na nuvem:\n- [codex] T: rodando");
    }
}
