//! Operações das telas secundárias da janela Dioxus (notas, captura, conflito do vault, Conhecimento,
//! Arquivadas, Segundo plano e Maestro). Cada uma chama a mesma rota que o iced usava
//! (REGRAS.md: a janela só mostra e pede; o núcleo decide e grava).
use crate::janela::{s, Janela};
use serde_json::{json, Value};

fn enc(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

fn pasta_de(path: &str) -> String {
    path.rsplit_once('/').map(|p| p.0.to_string()).unwrap_or_default()
}

/// `/vault/search` → `[{title,folder,path}]` da paleta.
pub fn map_busca(v: &Value) -> Value {
    Value::Array(
        arr(&v["results"])
            .iter()
            .filter(|n| !n["is_private"].as_bool().unwrap_or(false))
            .filter_map(|n| {
                let p = n["rel_path"].as_str()?;
                Some(json!({"title":s(n,"title"),"folder":pasta_de(p),"path":p}))
            })
            .collect(),
    )
}

/// `/facts` → `[{id,g,t,src}]` (Conhecimento).
pub fn map_fatos(v: &Value) -> Value {
    Value::Array(
        arr(v)
            .iter()
            .map(|f| json!({"id":f["id"].to_string(),"g":"Fatos","t":s(f,"text"),"src":s(f,"source")}))
            .collect(),
    )
}

/// `/sessoes?arquivadas=true` → `[{id,t,proj,quando}]`.
pub fn map_arquivadas(v: &Value) -> Value {
    Value::Array(
        arr(&v["sessoes"])
            .iter()
            .map(|c| json!({"id":s(c,"sessao_id"),"t":s(c,"titulo"),"proj":s(c,"project_name"),
                "quando":s(c,"ultima_atividade").chars().take(10).collect::<String>()}))
            .collect(),
    )
}

/// Tarefas da nuvem → linhas da página; a ordem fica guardada para os avisos por posição.
pub fn map_nuvem(v: &Value) -> (Value, Vec<String>) {
    let ts = arr(&v["tarefas"]);
    let ids = ts.iter().map(|t| s(t, "id").to_string()).collect();
    let rows = ts
        .iter()
        .map(|t| json!({"svc":s(t,"servico"),"t":s(t,"titulo"),"proj":"","running":matches!(s(t,"estado"),"rodando"|"running"|"pendente"),
            "at":"","link":s(t,"url")}))
        .collect();
    (Value::Array(rows), ids)
}

impl Janela {
    pub(crate) async fn extra(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "buscar_notas" => {
                let q = s(arg, "q");
                let r = self.api.get(&format!("/vault/search?q={}", enc(q))).await;
                r.map(|v| map_busca(&v))
            }
            // a regra decide o tipo (tarefa, lembrete, gasto, nota ou link) e grava; nada vai à nuvem por aqui
            "captura" => self.api.post("/captura", json!({"texto":s(arg,"text")})).await.map(|v| json!({"aviso":s(&v,"aviso")})),
            "nota" => self.nota(s(arg, "path")).await,
            "nota_conversa" => self.nota_conversa(s(arg, "conv")).await,
            "salvar_nota" => self.salvar_nota(s(arg, "path"), s(arg, "text")).await,
            "conflito" => self.conflito().await,
            "conflito_salvar" => self.conflito_salvar(s(arg, "path"), s(arg, "text")).await,
            "conflito_descartar" => {
                let prop = self.conflitos.lock().get(s(arg, "path")).map(|c| c.0.clone()).unwrap_or_default();
                self.api.post("/vault/conflitos/descartar", json!({"path":prop})).await
            }
            "contexto" => self.contexto(s(arg, "conv")).await,
            "fatos_listar" => self.api.get("/facts").await.map(|v| map_fatos(&v)),
            "fato_editar" => self.api.patch(&format!("/facts/{}", s(arg, "id")), json!({"texto":s(arg,"text")})).await.map(|_| Value::Null),
            "fato_esquecer" => self.api.delete(&format!("/facts/{}", s(arg, "id"))).await.map(|_| Value::Null),
            "arquivadas_listar" => self.api.get("/sessoes?arquivadas=true&limite=100").await.map(|v| map_arquivadas(&v)),
            "desarquivar" => self.api.patch(&format!("/sessoes/{}", s(arg, "id")), json!({"arquivada":false})).await.map(|_| Value::Null),
            "apagar_arquivada" => self.api.delete(&format!("/sessoes/{}", s(arg, "id"))).await.map(|_| Value::Null),
            // conversa nova: a janela ainda pode ter o id `novo-N`; o núcleo só conhece o id real
            "fixar" => {
                let id = self.alias.lock().get(s(arg, "id")).cloned().unwrap_or_else(|| s(arg, "id").to_string());
                self.api.patch(&format!("/sessoes/{id}"), json!({"favorita":arg["pinned"].as_bool().or(arg["on"].as_bool()).unwrap_or(true)})).await.map(|_| Value::Null)
            }
            "renomear" => self.api.patch(&format!("/sessoes/{}", s(arg, "id")), json!({"titulo":s(arg,"title")})).await.map(|_| Value::Null),
            "arquivar" => self.api.patch(&format!("/sessoes/{}", s(arg, "id")), json!({"arquivada":true})).await.map(|_| Value::Null),
            "apagar" => self.api.delete(&format!("/sessoes/{}", s(arg, "id"))).await.map(|_| Value::Null),
            "nuvem_listar" => self.nuvem_listar().await,
            "nuvem_cancelar" | "nuvem_descartar" => match self.nuvem_id(arg) {
                Some(id) => self.api.delete(&format!("/nuvem/{id}")).await.map(|_| Value::Null),
                None => Ok(Value::Null),
            },
            "nuvem_trazer" => match self.nuvem_id(arg) {
                Some(id) => self.api.post(&format!("/nuvem/{id}/trazer"), json!({})).await.map(|_| Value::Null),
                None => Ok(Value::Null),
            },
            "nuvem_nova" => Err("Abra a tarefa na nuvem pela conversa: peça ao Orion.".into()),
            "maestro_aprovar" => self.api.post(&format!("/maestro/{}/aprovar", s(arg, "id")), json!({})).await.map(|_| Value::Null),
            "maestro_cancelar" => self.api.post(&format!("/maestro/{}/cancelar", s(arg, "id")), json!({})).await.map(|_| Value::Null),
            "maestro_apagar" => self.api.delete(&format!("/maestro/{}", s(arg, "id"))).await.map(|_| Value::Null),
            "camera_fechar" => {
                self.api.camera_close();
                Ok(Value::Null)
            }
            "visao_instalar" => Err("A instalação dos recursos de visão ainda não tem botão nesta janela.".into()),
            "abrir_url" => {
                let u = s(arg, "url");
                if u.starts_with("https://") {
                    let _ = webbrowser_open(u);
                }
                Ok(Value::Null)
            }
            _ => return self.trabalho(op, arg).await,
        })
    }

    fn nuvem_id(&self, arg: &Value) -> Option<String> {
        let i = arg["i"].as_u64()? as usize;
        self.nuvem.lock().get(i).cloned()
    }

    async fn nuvem_listar(&self) -> Result<Value, String> {
        let t = self.api.get("/nuvem").await.unwrap_or(Value::Null);
        let (tarefas, ids) = map_nuvem(&t);
        *self.nuvem.lock() = ids;
        let m = self.api.get("/maestro").await.unwrap_or(Value::Null);
        let missoes: Vec<Value> = arr(&m["missoes"])
            .iter()
            .map(|x| json!({"id":s(x,"id"),"pedido":s(x,"pedido"),"estado":s(x,"estado"),"resumo":s(x,"resumo"),
                "erro":s(x,"erro"),"resultado":s(x,"resultado"),"subtarefas":x["subtarefas"].clone()}))
            .collect();
        Ok(json!({"tarefas":tarefas,"missoes":missoes,"itens":[]}))
    }

    /// Caminho de nota dentro do vault: relativo, sem `..`, `.md` e fora das pastas ocultas (`.git`, `.obsidian`).
    async fn caminho_nota(&self, path: &str) -> Result<std::path::PathBuf, String> {
        let st = self.api.get("/vault/status").await?;
        let rel = std::path::Path::new(path);
        let ok = !path.is_empty()
            && path.ends_with(".md")
            && !rel.is_absolute()
            && rel.components().all(|c| matches!(c, std::path::Component::Normal(p) if !p.to_string_lossy().starts_with('.')));
        if !ok {
            return Err("Caminho de nota inválido.".into());
        }
        let raiz = std::path::PathBuf::from(s(&st, "path"));
        if !raiz.is_absolute() {
            return Err("O vault não está configurado.".into());
        }
        let alvo = raiz.join(rel);
        // atalho (symlink) dentro do vault não leva a nota para fora dele
        if let (Ok(r), Ok(a)) = (std::fs::canonicalize(&raiz), std::fs::canonicalize(&alvo)) {
            if !a.starts_with(&r) {
                return Err("Caminho de nota inválido.".into());
            }
        }
        Ok(alvo)
    }

    /// Grava uma nota que já existe (nunca cria nem sai do vault) e recusa texto com segredo (REGRAS.md: o vault não guarda chaves).
    async fn salvar_nota(&self, path: &str, text: &str) -> Result<Value, String> {
        let alvo = self.caminho_nota(path).await?;
        if text.chars().count() > 500_000 {
            return Err("Nota grande demais.".into());
        }
        orion_vault::SecretScanner::scan(text).map_err(|_| "A nota parece conter uma chave ou senha: tire-a antes de salvar.".to_string())?;
        if !tokio::fs::metadata(&alvo).await.map(|m| m.is_file()).unwrap_or(false) {
            return Err("Essa nota não existe no vault.".into());
        }
        let tmp = alvo.with_extension("md.orion-tmp");
        tokio::fs::write(&tmp, text).await.map_err(|e| e.to_string())?;
        tokio::fs::rename(&tmp, &alvo).await.map_err(|e| e.to_string())?;
        Ok(Value::Null)
    }

    /// Lê a nota do vault pelo caminho relativo (só dentro do vault, sem `..`).
    /// Grava (ou atualiza) a nota da conversa no vault e devolve o texto dela para o editor.
    async fn nota_conversa(&self, conv: &str) -> Result<Value, String> {
        let id = self.alias.lock().get(conv).cloned().unwrap_or_else(|| conv.to_string());
        if id.is_empty() || id.starts_with("novo-") {
            return Err("Envie uma mensagem antes: a nota nasce da conversa.".into());
        }
        let r = self.api.post(&format!("/sessoes/{id}/nota"), json!({})).await?;
        let path = s(&r, "file_path").replace('\\', "/");
        if path.is_empty() {
            return Err("O vault não devolveu a nota desta conversa.".into());
        }
        self.nota(&path).await
    }

    async fn nota(&self, path: &str) -> Result<Value, String> {
        let alvo = self.caminho_nota(path).await?;
        let text = tokio::fs::read_to_string(alvo).await.map_err(|_| "Não achei essa nota no vault.".to_string())?;
        Ok(json!({"path":path,"text":text}))
    }

    async fn conflito(&self) -> Result<Value, String> {
        let l = self.api.get("/vault/conflitos").await?;
        let Some(c) = arr(&l).first() else { return Ok(Value::Null) };
        let prop = s(c, "proposed_path").to_string();
        let d = self.api.get(&format!("/vault/conflitos/ver?path={}", enc(&prop))).await?;
        let orig = s(&d, "original_path").to_string();
        self.conflitos.lock().insert(orig.clone(), (prop, s(&d, "original_sha256").to_string()));
        Ok(json!({"path":orig,"vault":s(&d,"original"),"orion":s(&d,"proposal")}))
    }

    async fn conflito_salvar(&self, path: &str, text: &str) -> Result<Value, String> {
        let Some((prop, sha)) = self.conflitos.lock().get(path).cloned() else { return Err("Abra o conflito de novo.".into()) };
        self.api.post("/vault/conflitos/resolver", json!({"path":prop,"original_sha256":sha,"text":text})).await?;
        self.conflitos.lock().remove(path);
        Ok(Value::Null)
    }

    /// Painel de contexto do chat: só o que o núcleo sabe da conversa; o resto fica vazio (nunca exemplo).
    async fn contexto(&self, conv: &str) -> Result<Value, String> {
        let id = self.alias.lock().get(conv).cloned().unwrap_or_else(|| conv.to_string());
        let c = self.api.get(&format!("/sessoes/{id}/contexto")).await.unwrap_or(Value::Null);
        let pct = c["uso_pct"].as_u64().or(c["used_pct"].as_u64()).unwrap_or(0);
        let (diff, pendentes, diff_id) = self.diff_pendente(&id).await;
        let (nome, raiz) = self.projeto(s(&c, "project_id")).await;
        let (tree, alterados, branch) = if raiz.is_empty() {
            (vec![], vec![], String::new())
        } else {
            let r = std::path::PathBuf::from(raiz);
            tokio::task::spawn_blocking(move || crate::janela_trabalho::arvore(&r)).await.unwrap_or_default()
        };
        let changes = if pendentes.is_empty() { alterados } else { pendentes };
        let project = if nome.is_empty() { s(&c, "project_name").to_string() } else { nome };
        Ok(json!({"project":project,"branch":branch,"model":s(&c,"modelo"),"note_path":"","note_commit":"",
            "used_pct":pct,"used_text":"","changes":changes,"tree":tree,"diff":diff,"diff_id":diff_id,"terminal":[],"artifacts":[]}))
    }
}

fn webbrowser_open(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut c = std::process::Command::new("rundll32");
    #[cfg(windows)]
    c.args(["url.dll,FileProtocolHandler", url]);
    #[cfg(target_os = "macos")]
    let mut c = std::process::Command::new("open");
    #[cfg(target_os = "macos")]
    c.arg(url);
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = std::process::Command::new("xdg-open");
    #[cfg(all(unix, not(target_os = "macos")))]
    c.arg(url);
    c.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busca_esconde_privadas_e_separa_pasta() {
        let v = json!({"results":[{"title":"A","rel_path":"01 Projetos/Orion/A.md","is_private":false},{"title":"B","rel_path":"X/B.md","is_private":true}]});
        let r = map_busca(&v);
        assert_eq!(r.as_array().unwrap().len(), 1);
        assert_eq!(r[0]["folder"], "01 Projetos/Orion");
    }

    #[test]
    fn nuvem_guarda_ids_na_ordem() {
        let (rows, ids) = map_nuvem(&json!({"tarefas":[{"id":"a","servico":"codex","titulo":"T","estado":"rodando"},{"id":"b","servico":"claude","titulo":"U","estado":"pronta"}]}));
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(rows[0]["running"], true);
        assert_eq!(rows[1]["running"], false);
    }

    #[test]
    fn arquivadas_e_fatos_mapeiam_campos() {
        let a = map_arquivadas(&json!({"sessoes":[{"sessao_id":"x","titulo":"T","project_name":"P","ultima_atividade":"2026-12-01T10:00:00Z"}]}));
        assert_eq!(a[0]["quando"], "2026-12-01");
        let f = map_fatos(&json!([{"id":7,"text":"gosta de café","source":"chat"}]));
        assert_eq!(f[0]["id"], "7");
    }
}
