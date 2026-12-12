//! Canvas do Maestro na janela Dioxus: traduz as operações `canvas_*` para as rotas `/canvas`.
//! A interface cria nós e espaços com ids próprios; o núcleo dá os ids reais. O mapa guarda os dois e a
//! lista (`canvas_carregar`) devolve sempre o id que a interface conhece, para a seleção não se perder.
use crate::janela::{s, Janela};
use serde_json::{json, Value};

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

/// Nó do núcleo (chaves em português) → nó da interface.
pub fn map_no(n: &Value, espaco: &str, id: &str) -> Value {
    let msgs: Vec<Value> = arr(&n["mensagens"]).iter().map(|m| json!({"role":s(m,"papel"),"text":s(m,"texto"),"from":s(m,"de"),"model":s(m,"modelo")})).collect();
    json!({"id":id,"kind":s(n,"tipo"),"espaco":espaco,"x":n["x"],"y":n["y"],"w":n["w"],"h":n["h"],"title":s(n,"titulo"),
        "text":s(n,"texto"),"url":s(n,"url"),"agent":s(n,"agente"),"model":s(n,"modelo"),"effort":s(n,"esforco"),
        "state":s(n,"estado"),"out":s(n,"saida"),"mission":s(n,"missao"),"mission_state":s(n,"missao_estado"),
        "by_maestro":n["do_maestro"].as_bool().unwrap_or(false),"msgs":msgs})
}

impl Janela {
    fn real(&self, id: &str) -> String {
        self.canvas_ids.lock().get(id).cloned().unwrap_or_else(|| id.to_string())
    }

    fn cliente(&self, real: &str) -> String {
        self.canvas_ids.lock().iter().find(|(_, r)| r.as_str() == real).map(|(c, _)| c.clone()).unwrap_or_else(|| real.to_string())
    }

    async fn espaco_atual(&self) -> Result<String, String> {
        let atual = self.canvas_atual.lock().clone();
        if !atual.is_empty() {
            return Ok(atual);
        }
        let l = self.api.get("/canvas").await?;
        let id = arr(&l["espacos"]).first().map(|e| s(e, "id").to_string()).filter(|i| !i.is_empty()).ok_or("Nenhum espaço no canvas.")?;
        *self.canvas_atual.lock() = id.clone();
        Ok(id)
    }

    pub(crate) async fn canvas_carregar(&self) -> Result<Value, String> {
        let lista = self.api.get("/canvas").await?;
        let ws = self.espaco_atual().await?;
        let w = self.api.get(&format!("/canvas/{ws}")).await?;
        let cws = self.cliente(&ws);
        let nos: Vec<Value> = arr(&w["nos"]).iter().map(|n| map_no(n, &cws, &self.cliente(s(n, "id")))).collect();
        let setas: Vec<Value> = arr(&w["setas"]).iter().map(|e| json!({"id":self.cliente(s(e,"id")),"a":self.cliente(s(e,"de")),"b":self.cliente(s(e,"para"))})).collect();
        let espacos: Vec<Value> = arr(&lista["espacos"]).iter().map(|e| json!({"id":self.cliente(s(e,"id")),"nome":s(e,"nome")})).collect();
        let missoes: Vec<Value> = arr(&w["missoes"]).iter().map(|m| json!({"id":s(m,"id"),"pedido":s(m,"pedido"),"estado":s(m,"estado")})).collect();
        Ok(json!({"espacos":espacos,"atual":cws,"maestro":s(&lista,"maestro"),"nos":nos,"setas":setas,"missoes":missoes}))
    }

    pub(crate) async fn canvas_op(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "canvas_carregar" => self.canvas_carregar().await,
            "canvas_novo" => self.canvas_novo(arg).await,
            "canvas_apagar" => match self.espaco_atual().await {
                Ok(ws) => self.api.delete(&format!("/canvas/{ws}/nos/{}", self.real(s(arg, "id")))).await.map(|_| Value::Null),
                Err(e) => Err(e),
            },
            "canvas_mover" => self.canvas_patch(arg, json!({"x":arg["x"],"y":arg["y"]})).await,
            "canvas_tamanho" => self.canvas_patch(arg, json!({"w":arg["w"],"h":arg["h"]})).await,
            "canvas_titulo" => self.canvas_patch(arg, json!({"titulo":s(arg,"title")})).await,
            "canvas_nota" => self.canvas_patch(arg, json!({"texto":s(arg,"text")})).await,
            "canvas_agente" => {
                let mut p = json!({});
                if arg.get("agent").is_some() {
                    p["agente"] = arg["agent"].clone();
                }
                if arg.get("model").is_some() {
                    p["modelo"] = arg["model"].clone();
                }
                self.canvas_patch(arg, p).await
            }
            "canvas_seta" => match self.espaco_atual().await {
                Ok(ws) => self.api.post(&format!("/canvas/{ws}/setas"), json!({"de":self.real(s(arg,"a")),"para":self.real(s(arg,"b"))})).await.map(|e| {
                    self.canvas_ids.lock().insert(s(arg, "id").to_string(), s(&e, "id").to_string());
                    Value::Null
                }),
                Err(e) => Err(e),
            },
            "canvas_enviar_seta" => match self.espaco_atual().await {
                Ok(ws) => self.api.post(&format!("/canvas/{ws}/setas/{}/enviar", self.real(s(arg, "id"))), json!({})).await.map(|_| Value::Null),
                Err(e) => Err(e),
            },
            "canvas_seta_apagar" => match self.espaco_atual().await {
                Ok(ws) => self.api.delete(&format!("/canvas/{ws}/setas/{}", self.real(s(arg, "id")))).await.map(|_| Value::Null),
                Err(e) => Err(e),
            },
            "canvas_chat" => self.canvas_chat(arg).await,
            // menu do Maestro no canvas: a mesma escolha de Configurações › Sistema › Maestro
            "maestro_agente" => match s(arg, "agent") {
                "" => Err("Escolha quem é o Maestro.".into()),
                agente => self.api.put("/canvas-config", json!({"maestro": agente})).await.map(|_| Value::Null),
            },
            "canvas_espaco" => self.canvas_espaco(arg).await,
            "maestro_planejar" => match self.espaco_atual().await {
                Ok(ws) => {
                    // Maestro recusado (CLI ausente, nome inválido) não planeja em silêncio com o anterior
                    let escolha = match arg["maestro"].as_str().filter(|m| !m.is_empty()) {
                        Some(m) => self.api.put("/canvas-config", json!({"maestro":m})).await.map(|_| ()),
                        None => Ok(()),
                    };
                    match escolha {
                        Ok(()) => self.api.post(&format!("/canvas/{ws}/missao"), json!({"pedido":s(arg,"pedido")})).await.map(|_| Value::Null),
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            },
            _ => return None,
        })
    }

    async fn canvas_patch(&self, arg: &Value, patch: Value) -> Result<Value, String> {
        let ws = self.espaco_atual().await?;
        self.api.put(&format!("/canvas/{ws}/nos/{}", self.real(s(arg, "id"))), patch).await.map(|_| Value::Null)
    }

    async fn canvas_novo(&self, arg: &Value) -> Result<Value, String> {
        let ws = self.espaco_atual().await?;
        let body = json!({"tipo":s(arg,"kind"),"x":arg["x"],"y":arg["y"]});
        let n = self.api.post(&format!("/canvas/{ws}/nos"), body).await?;
        self.canvas_ids.lock().insert(s(arg, "id").to_string(), s(&n, "id").to_string());
        // a interface define o tamanho da área de trabalho
        if arg["w"].is_number() {
            let _ = self.api.put(&format!("/canvas/{ws}/nos/{}", s(&n, "id")), json!({"w":arg["w"],"h":arg["h"]})).await;
        }
        Ok(Value::Null)
    }

    async fn canvas_chat(&self, arg: &Value) -> Result<Value, String> {
        let ws = self.espaco_atual().await?;
        let id = self.real(s(arg, "id"));
        let mut p = json!({});
        if !s(arg, "agent").is_empty() {
            p["agente"] = arg["agent"].clone();
            p["modelo"] = arg["model"].clone();
            let _ = self.api.put(&format!("/canvas/{ws}/nos/{id}"), p).await;
        }
        let n = self.api.post(&format!("/canvas/{ws}/nos/{id}/chat"), json!({"texto":s(arg,"text")})).await?;
        let last = arr(&n["mensagens"]).iter().rev().find(|m| s(m, "papel") == "ai").cloned().unwrap_or(Value::Null);
        Ok(json!({"text":s(&last,"texto"),"model":s(&last,"modelo")}))
    }

    async fn canvas_espaco(&self, arg: &Value) -> Result<Value, String> {
        let cid = s(arg, "id").to_string();
        match s(arg, "op") {
            "abrir" => {
                *self.canvas_atual.lock() = self.real(&cid);
                Ok(Value::Null)
            }
            "novo" => {
                let w = self.api.post("/canvas", json!({"name":"Novo espaço"})).await?;
                self.canvas_ids.lock().insert(cid, s(&w, "id").to_string());
                Ok(Value::Null)
            }
            "renomear" => self.api.patch(&format!("/canvas/{}", self.real(&cid)), json!({"name":s(arg,"nome")})).await.map(|_| Value::Null),
            "apagar" => {
                let real = self.real(&cid);
                let r = self.api.delete(&format!("/canvas/{real}")).await.map(|_| Value::Null);
                let mut atual = self.canvas_atual.lock();
                if *atual == real {
                    atual.clear();
                }
                r
            }
            _ => Ok(Value::Null),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_do_nucleo_vira_no_da_interface() {
        let n = json!({"id":"n1","tipo":"chat","x":8.0,"y":16.0,"w":440.0,"h":380.0,"titulo":"T","agente":"claude","modelo":"opus",
            "mensagens":[{"papel":"ai","texto":"oi","modelo":"Claude Opus"}],"do_maestro":true,"missao_estado":"rodando"});
        let r = map_no(&n, "principal", "c1");
        assert_eq!(r["id"], "c1");
        assert_eq!(r["kind"], "chat");
        assert_eq!(r["msgs"][0]["text"], "oi");
        assert_eq!(r["by_maestro"], true);
        assert_eq!(r["mission_state"], "rodando");
    }
}
