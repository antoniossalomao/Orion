//! Operações das telas secundárias da janela Dioxus (notas, captura, conflito do vault, Conhecimento,
//! Arquivadas, Segundo plano e Maestro). Cada uma chama a mesma rota que o iced usava
//! (REGRAS.md: a janela só mostra e pede; o núcleo decide e grava).
use crate::janela::{s, Janela};
use serde_json::{json, Value};

pub(crate) fn enc(t: &str) -> String {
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

/// A tarefa da nuvem ainda está rodando? O Codex recém-enviado também conta (o estado dele vem da CLI na
/// próxima lista); o Claude fica "enviada" para sempre e já pode ser trazido pelo teleporte.
fn nuvem_rodando(t: &Value) -> bool {
    let estado = s(t, "estado").to_lowercase();
    matches!(estado.as_str(), "rodando" | "running" | "pendente" | "pending" | "in_progress" | "queued") || (estado == "enviada" && s(t, "servico") == "codex")
}

/// Tarefas da nuvem → linhas da página: as que rodam vão em `tarefas` (botão Cancelar) e as paradas em
/// `itens` (Trazer e Descartar). Os ids de cada lista ficam guardados na ordem, porque os avisos chegam por posição.
pub fn map_nuvem(v: &Value) -> Nuvem {
    let mut n = Nuvem { tarefas: vec![], ids_tarefas: vec![], itens: vec![], ids_itens: vec![] };
    for t in arr(&v["tarefas"]) {
        let id = s(t, "id").to_string();
        if nuvem_rodando(t) {
            n.tarefas.push(json!({"id":id,"tipo":"nuvem","svc":s(t,"servico"),"t":s(t,"titulo"),"proj":"","running":true,"at":"","link":s(t,"url")}));
            n.ids_tarefas.push(id);
        } else {
            n.itens.push(json!({"id":id,"t":s(t,"titulo"),"svc":s(t,"servico"),"url":s(t,"url"),"estado":s(t,"estado")}));
            n.ids_itens.push(id);
        }
    }
    n
}

/// `/tarefas-bg` → linhas da página: tarefa em segundo plano deste computador, com o relatório e as propostas
/// que ainda esperam você (`i` é a posição que a rota pede de volta).
pub fn map_tarefas_bg(v: &Value) -> Vec<Value> {
    arr(&v["tarefas"])
        .iter()
        .map(|t| {
            let estado = s(t, "status");
            let propostas: Vec<Value> = arr(&t["proposals"])
                .iter()
                .enumerate()
                .filter(|(_, p)| s(p, "estado") == "pendente")
                .map(|(i, p)| json!({"i":i,"texto":s(p,"texto")}))
                .collect();
            json!({"id":t["id"].to_string(),"tipo":"local","svc":"Orion","t":s(t,"objective"),"proj":estado,
                "running":matches!(estado, "rodando" | "pausada"),"at":"","link":"","relatorio":s(t,"report"),"propostas":propostas})
        })
        .collect()
}

/// Tarefas da nuvem separadas para a página Segundo plano.
pub struct Nuvem {
    pub tarefas: Vec<Value>,
    pub ids_tarefas: Vec<String>,
    pub itens: Vec<Value>,
    pub ids_itens: Vec<String>,
}

impl Janela {
    /// Id da conversa no núcleo: a janela pode ainda ter o provisório de uma conversa nova.
    pub(crate) fn id_real(&self, id: &str) -> String {
        self.alias.lock().get(id).cloned().unwrap_or_else(|| id.to_string())
    }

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
                let id = self.id_real(s(arg, "id"));
                self.api.patch(&format!("/sessoes/{id}"), json!({"favorita":arg["pinned"].as_bool().or(arg["on"].as_bool()).unwrap_or(true)})).await.map(|_| Value::Null)
            }
            "renomear" => self.api.patch(&format!("/sessoes/{}", self.id_real(s(arg, "id"))), json!({"titulo":s(arg,"title")})).await.map(|_| Value::Null),
            "arquivar" => self.api.patch(&format!("/sessoes/{}", self.id_real(s(arg, "id"))), json!({"arquivada":true})).await.map(|_| Value::Null),
            // o núcleo só apaga o que está arquivado; a janela já pediu a confirmação, então arquiva e apaga
            "apagar" => {
                let rota = format!("/sessoes/{}", self.id_real(s(arg, "id")));
                match self.api.patch(&rota, json!({"arquivada":true})).await {
                    Ok(_) => self.api.delete(&rota).await.map(|_| Value::Null),
                    Err(e) => Err(e),
                }
            }
            // F26: página Automelhoria (a janela só mostra e pede; o núcleo decide e grava)
            "automelhoria_listar" => {
                let q = format!("/automelhoria?lista={}&categoria={}&en={}", enc(s(arg, "lista")), enc(s(arg, "categoria")), arg["en"].as_bool().unwrap_or(false));
                self.api.get(&q).await
            }
            "automelhoria_ligar" => self.api.post("/automelhoria/ligar", json!({"on": arg["on"].as_bool().unwrap_or(false)})).await,
            "automelhoria_prs" => self.api.post("/automelhoria/prs", json!({"on": arg["on"].as_bool().unwrap_or(false)})).await,
            "automelhoria_repo" => self.api.post("/automelhoria/repo", json!({"path": s(arg, "path")})).await,
            "automelhoria_pausar" => self.api.post("/automelhoria/pausar", json!({"minutos": arg["minutos"].as_u64()})).await,
            "automelhoria_retomar" => self.api.post("/automelhoria/retomar", json!({})).await,
            "automelhoria_varrer" => self.api.post("/automelhoria/varrer", json!({})).await,
            "automelhoria_descartar" => self.api.post(&format!("/automelhoria/itens/{}/descartar", arg["id"].as_i64().unwrap_or(0)), json!({"motivo": s(arg, "motivo")})).await,
            "automelhoria_reabrir" => self.api.post(&format!("/automelhoria/itens/{}/reabrir", arg["id"].as_i64().unwrap_or(0)), json!({})).await,
            // F24: página Estudo (a janela só mostra e pede; o núcleo decide e grava)
            "estudo_resumo" => self.api.get(&format!("/estudo?en={}", arg["en"].as_bool().unwrap_or(false))).await,
            "estudo_revisar" => self.api.post("/estudo/revisar", json!({"id": arg["id"].as_i64().unwrap_or(0), "nota": arg["nota"].as_i64().unwrap_or(0), "en": arg["en"].as_bool().unwrap_or(false)})).await,
            "estudo_cartoes" => self.api.get(&format!("/estudo/cartoes?q={}&fonte={}&en={}", enc(s(arg, "q")), enc(s(arg, "fonte")), arg["en"].as_bool().unwrap_or(false))).await,
            "estudo_criar" => self.api.post("/estudo/cartoes", json!({"front": s(arg, "front"), "back": s(arg, "back")})).await,
            "estudo_editar" => self.api.patch(&format!("/estudo/cartoes/{}", arg["id"].as_i64().unwrap_or(0)), json!({"front": s(arg, "front"), "back": s(arg, "back")})).await,
            "estudo_apagar" => self.api.delete(&format!("/estudo/cartoes/{}", arg["id"].as_i64().unwrap_or(0))).await,
            "estudo_suspender" => self.api.post(&format!("/estudo/cartoes/{}/suspender", arg["id"].as_i64().unwrap_or(0)), json!({"on": arg["on"].as_bool().unwrap_or(true)})).await,
            "estudo_notas" => self.api.get(&format!("/estudo/notas?q={}", enc(s(arg, "q")))).await,
            "estudo_gerar_nota" => self.api.post_long("/estudo/gerar", json!({"fonte": "nota", "rel": s(arg, "rel"), "modelo": arg["modelo"].as_bool().unwrap_or(false)})).await,
            // o seletor abre aqui; o PDF vai ao núcleo como documento e o texto sai no extrator de sempre (processo à parte)
            "estudo_gerar_pdf" => match crate::janela_anexos::anexar(&self.api, None).await {
                Ok(Value::Null) => Ok(Value::Null),
                Ok(a) if s(&a, "kind") == "documento" => self.api.post_long("/estudo/gerar", json!({"fonte": "upload", "id": s(&a, "id"), "modelo": arg["modelo"].as_bool().unwrap_or(false)})).await,
                Ok(_) => Err("Escolha um PDF, texto ou Markdown.".into()),
                Err(e) => Err(e),
            },
            "estudo_salvar" => self.api.post("/estudo/salvar", json!({"source": s(arg, "source"), "source_title": s(arg, "source_title"), "drafts": arg["drafts"].clone()})).await,
            "estudo_lacunas" => self.api.get("/estudo/lacunas").await,
            "nuvem_listar" => self.nuvem_listar().await,
            // Cancelar vem da lista das que rodam; Trazer e Descartar, da lista das paradas (`itens`)
            "nuvem_cancelar" => match self.nuvem_id(arg, false) {
                Some(id) => self.api.delete(&format!("/nuvem/{}", enc(&id))).await,
                None => Err("Essa tarefa saiu da lista: abra a página de novo.".into()),
            },
            "nuvem_descartar" => match self.nuvem_id(arg, true) {
                Some(id) => self.api.delete(&format!("/nuvem/{}", enc(&id))).await,
                None => Err("Essa tarefa saiu da lista: abra a página de novo.".into()),
            },
            "nuvem_trazer" => match self.nuvem_id(arg, true) {
                Some(id) => self.api.post(&format!("/nuvem/{}/trazer", enc(&id)), json!({})).await,
                None => Err("Essa tarefa saiu da lista: abra a página de novo.".into()),
            },
            // só por pedido seu, com serviço e tarefa escritos (a rota recusa o resto)
            "nuvem_nova" => match (s(arg, "servico"), s(arg, "tarefa").trim()) {
                ("", _) | (_, "") => Err("Diga o serviço e a tarefa: na conversa, /nuvem claude <tarefa> ou /nuvem codex <tarefa>.".into()),
                (servico, tarefa) => {
                    let env = Some(s(arg, "env").trim()).filter(|e| !e.is_empty());
                    self.api.post("/nuvem", json!({"servico":servico,"tarefa":tarefa,"env":env})).await
                }
            },
            "tarefa_cancelar" => self.api.post(&format!("/tarefas-bg/{}/cancelar", enc(s(arg, "id"))), json!({})).await.map(|_| Value::Null),
            // aceitar só devolve o texto da proposta para o campo de mensagem; nada é executado aqui
            "tarefa_proposta" => {
                let acao = if arg["aceitar"].as_bool().unwrap_or(false) { "aceitar" } else { "descartar" };
                self.api.post(&format!("/tarefas-bg/{}/propostas/{}", enc(s(arg, "id")), arg["i"].as_u64().unwrap_or(0)), json!({"acao":acao})).await
            }
            "maestro_aprovar" => self.api.post(&format!("/maestro/{}/aprovar", s(arg, "id")), json!({})).await.map(|_| Value::Null),
            "maestro_cancelar" => self.api.post(&format!("/maestro/{}/cancelar", s(arg, "id")), json!({})).await.map(|_| Value::Null),
            "maestro_apagar" => self.api.delete(&format!("/maestro/{}", s(arg, "id"))).await.map(|_| Value::Null),
            "camera_fechar" => {
                self.api.camera_close();
                Ok(Value::Null)
            }
            // o clique é o pedido; o download roda no núcleo e a câmera usa os recursos quando terminar
            "visao_instalar" => self.api.post("/modelos-locais/visao/baixar", json!({})).await.map(|_| json!({"aviso":"Baixando os recursos de visão."})),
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

    /// Id da tarefa: o próprio `id`, se veio, ou a posição `i` na lista da última leitura (`itens` ou `tarefas`).
    fn nuvem_id(&self, arg: &Value, parada: bool) -> Option<String> {
        if let Some(id) = arg["id"].as_str().filter(|x| !x.is_empty()) {
            return Some(id.to_string());
        }
        let i = arg["i"].as_u64()? as usize;
        let lista = if parada { self.nuvem_itens.lock() } else { self.nuvem.lock() };
        lista.get(i).cloned()
    }

    async fn nuvem_listar(&self) -> Result<Value, String> {
        let (t, m, b) = tokio::join!(self.api.get("/nuvem"), self.api.get("/maestro"), self.api.get("/tarefas-bg"));
        // uma parte fora do ar não esconde as outras; sem nenhuma, a página diz que não carregou
        if let (Err(e), Err(_), Err(_)) = (&t, &m, &b) {
            return Err(e.clone());
        }
        let (t, m, b) = (t.unwrap_or(Value::Null), m.unwrap_or(Value::Null), b.unwrap_or(Value::Null));
        let mut n = map_nuvem(&t);
        n.tarefas.extend(map_tarefas_bg(&b));
        *self.nuvem.lock() = n.ids_tarefas;
        *self.nuvem_itens.lock() = n.ids_itens;
        let missoes: Vec<Value> = arr(&m["missoes"])
            .iter()
            .map(|x| json!({"id":s(x,"id"),"pedido":s(x,"pedido"),"estado":s(x,"estado"),"resumo":s(x,"resumo"),
                "erro":s(x,"erro"),"resultado":s(x,"resultado"),"subtarefas":x["subtarefas"].clone()}))
            .collect();
        Ok(json!({"tarefas":n.tarefas,"missoes":missoes,"itens":n.itens}))
    }

    /// Caminho de nota dentro do vault: relativo, sem `..`, `.md` e fora das pastas ocultas (`.git`, `.obsidian`).
    async fn caminho_nota(&self, path: &str) -> Result<std::path::PathBuf, String> {
        let raiz = self.raiz_do_vault().await?;
        let rel = std::path::Path::new(path);
        let ok = !path.is_empty()
            && path.ends_with(".md")
            && !rel.is_absolute()
            && rel.components().all(|c| matches!(c, std::path::Component::Normal(p) if !p.to_string_lossy().starts_with('.')));
        if !ok {
            return Err("Caminho de nota inválido.".into());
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

    /// Raiz do vault. `/vault/status` reindexa o vault inteiro, então o caminho fica guardado até a
    /// configuração mudar (`cfg_set` e `cfg_action` limpam).
    async fn raiz_do_vault(&self) -> Result<std::path::PathBuf, String> {
        if let Some(r) = self.vault_raiz.lock().clone() {
            return Ok(r);
        }
        let st = self.api.get("/vault/status").await?;
        let raiz = std::path::PathBuf::from(s(&st, "path"));
        if !raiz.is_absolute() {
            return Err("O vault não está configurado.".into());
        }
        *self.vault_raiz.lock() = Some(raiz.clone());
        Ok(raiz)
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
        let id = self.id_real(conv);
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
    /// `/sessoes/:id/contexto` não diz o modelo nem o uso da janela: esses campos não vão (a tela esconde).
    async fn contexto(&self, conv: &str) -> Result<Value, String> {
        let id = self.id_real(conv);
        if id.is_empty() || id.starts_with("novo-") {
            return Ok(json!({}));
        }
        let c = self.api.get(&format!("/sessoes/{}/contexto", enc(&id))).await.unwrap_or(Value::Null);
        let pct = c["uso_pct"].as_u64().or(c["used_pct"].as_u64()).unwrap_or(0);
        let (diff, pendentes, diff_id) = self.diff_pendente(&id).await;
        let (nome, raiz) = self.projeto(s(&c, "project_id")).await;
        let raiz_txt = raiz.clone();
        let (tree, alterados, branch) = if raiz.is_empty() {
            (vec![], vec![], String::new())
        } else {
            let r = std::path::PathBuf::from(raiz);
            tokio::task::spawn_blocking(move || crate::janela_trabalho::arvore(&r)).await.unwrap_or_default()
        };
        let changes = if pendentes.is_empty() { alterados } else { pendentes };
        let project = if nome.is_empty() { s(&c, "project_name").to_string() } else { nome };
        Ok(json!({"project":project,"root":raiz_txt,"branch":branch,"model":s(&c,"modelo"),"note_path":"","note_commit":"",
            "used_pct":pct,"used_text":"","changes":changes,"tree":tree,"diff":diff,"diff_id":diff_id,"terminal":[],"artifacts":[]}))
    }
}

pub(crate) fn webbrowser_open(url: &str) -> std::io::Result<()> {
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
    fn nuvem_separa_as_que_rodam_das_paradas_com_ids_na_ordem() {
        let n = map_nuvem(&json!({"tarefas":[
            {"id":"a","servico":"codex","titulo":"T","estado":"rodando"},
            {"id":"b","servico":"claude","titulo":"U","estado":"pronta","url":"https://x"},
            {"id":"c","servico":"codex","titulo":"V","estado":"enviada"},
            {"id":"d","servico":"claude","titulo":"W","estado":"enviada"}]}));
        assert_eq!(n.ids_tarefas, ["a", "c"]);
        assert_eq!(n.ids_itens, ["b", "d"], "Trazer e Descartar resolvem pela posição nesta lista");
        assert_eq!(n.tarefas[0]["running"], true);
        assert_eq!(n.itens[0]["url"], "https://x");
        assert_eq!(n.itens[1]["estado"], "enviada");
        assert_eq!((n.tarefas[1]["id"].as_str(), n.itens[1]["id"].as_str()), (Some("c"), Some("d")));
    }

    #[test]
    fn tarefa_local_mostra_so_as_propostas_pendentes_com_a_posicao_original() {
        let t = map_tarefas_bg(&json!({"tarefas":[{"id":4,"objective":"Comparar bancos","status":"concluida","report":"R",
            "proposals":[{"texto":"a","estado":"aceita"},{"texto":"b","estado":"pendente"}]}]}));
        assert_eq!((t[0]["id"].as_str(), t[0]["running"].as_bool(), t[0]["relatorio"].as_str()), (Some("4"), Some(false), Some("R")));
        assert_eq!(t[0]["propostas"], json!([{"i":1,"texto":"b"}]));
    }


    #[test]
    fn arquivadas_e_fatos_mapeiam_campos() {
        let a = map_arquivadas(&json!({"sessoes":[{"sessao_id":"x","titulo":"T","project_name":"P","ultima_atividade":"2026-12-01T10:00:00Z"}]}));
        assert_eq!(a[0]["quando"], "2026-12-01");
        let f = map_fatos(&json!([{"id":7,"text":"gosta de café","source":"chat"}]));
        assert_eq!(f[0]["id"], "7");
    }
}
