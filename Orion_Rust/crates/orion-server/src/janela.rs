//! Janela principal em Dioxus (`orion-main`): o núcleo daqui atende os pedidos da interface, que roda num
//! processo filho e fala por linhas JSON em stdin/stdout (protocolo em `orion_main::link`).
//!
//! Tudo passa por `orion_client::net::Api`, o mesmo caminho da interface anterior (iced): entrada com senha,
//! segundo fator e Face ID, conversas, chat com ferramentas e aprovações, e os valores das Configurações.
//! Nada aqui abre porta ou rede: as rotas são chamadas dentro do processo.
use futures::StreamExt;
use orion_client::net::{Api, Chat, FaceEvent, FaceFailure, FaceHint, LoginResult};
use orion_main::host::Handler;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Arquivo (na pasta de dados) com as escolhas das Configurações que ainda não têm efeito no núcleo.
const CFG_FILE: &str = "janela-config.json";

pub struct Janela {
    pub(crate) api: Api,
    pub(crate) dados: PathBuf,
    /// Leitura de Face ID em andamento (para cancelar sem a interface repetir o id).
    face: parking_lot::Mutex<Option<String>>,
    /// Conversa nova da interface (`novo-N`) → id real criado pelo núcleo.
    pub(crate) alias: parking_lot::Mutex<HashMap<String, String>>,
    /// Conflito do vault aberto: caminho do original → (proposta, sha256 do original mostrado).
    pub(crate) conflitos: parking_lot::Mutex<HashMap<String, (String, String)>>,
    logado: std::sync::atomic::AtomicBool,
    /// Canvas: id da interface → id real (nós, setas, espaços) e espaço aberto.
    pub(crate) canvas_ids: parking_lot::Mutex<HashMap<String, String>>,
    pub(crate) canvas_atual: parking_lot::Mutex<String>,
    /// Último gesto lido da câmera, mostrado no painel enquanto ela estiver aberta.
    pub(crate) gesto: parking_lot::Mutex<Option<String>>,
    /// Respostas em andamento, pela conversa da interface: `parar` corta o fluxo delas.
    turnos: parking_lot::Mutex<HashMap<String, futures::future::AbortHandle>>,
    /// Avisos para a janela aberta (texto da resposta em fluxo). Sem janela, nada é enviado.
    eventos: parking_lot::Mutex<Option<std::sync::mpsc::Sender<Value>>>,
    /// Ids das tarefas da nuvem em andamento na ordem da última lista (o Cancelar chega por posição).
    pub(crate) nuvem: parking_lot::Mutex<Vec<String>>,
    /// Ids das tarefas da nuvem já paradas (Trazer e Descartar chegam por posição nesta lista).
    pub(crate) nuvem_itens: parking_lot::Mutex<Vec<String>>,
    /// Raiz do vault lida de `/vault/status` (que reindexa tudo): guardada até a configuração mudar.
    pub(crate) vault_raiz: parking_lot::Mutex<Option<PathBuf>>,
}

impl Janela {
    pub fn new(api: Api, dados: PathBuf) -> Arc<Self> {
        Arc::new(Self { api, dados, face: Default::default(), alias: Default::default(), conflitos: Default::default(), nuvem: Default::default(), gesto: Default::default(), canvas_ids: Default::default(), canvas_atual: Default::default(), logado: Default::default(), eventos: Default::default(), turnos: Default::default(), nuvem_itens: Default::default(), vault_raiz: Default::default() })
    }

    /// Liga (ou desliga, com `None`) o canal dos avisos para a janela que está aberta.
    pub fn ligar_eventos(&self, tx: Option<std::sync::mpsc::Sender<Value>>) {
        *self.eventos.lock() = tx;
    }

    pub(crate) fn avisar(&self, ev: Value) {
        if let Some(tx) = self.eventos.lock().as_ref() {
            let _ = tx.send(ev);
        }
    }

    /// Primeira linha enviada ao filho: usuário, idioma, Face ID e, se já entrou, conversas e projetos.
    pub async fn init(&self) -> Value {
        let _ = self.api.initialize().await;
        let perfil = self.api.perfil().unwrap_or(Value::Null);
        let user = s(&perfil, "user").to_string();
        let name = Some(s(&perfil, "name")).filter(|n| !n.is_empty()).unwrap_or(&user).to_string();
        let language = Some(s(&perfil, "language")).filter(|l| !l.is_empty()).unwrap_or("pt-BR").to_string();
        // com o banco trancado a pessoa entra pela senha; senão vale o que o núcleo diz (token da máquina)
        let logged_in = !self.api.bloqueado() && self.api.health().await.is_ok() && self.api.auth_ok().await;
        self.logado.store(logged_in, std::sync::atomic::Ordering::Relaxed);
        let (mut convs, mut projects) = (json!([]), json!([]));
        if logged_in {
            convs = self.convs().await.unwrap_or(json!([]));
            projects = self.projetos().await.unwrap_or(json!([]));
        }
        // as páginas de trabalho leem estas listas uma vez; sem elas cairiam nos dados de exemplo
        let (mut approvals, mut acts, mut projects_full, mut routines) = (json!([]), json!([]), json!([]), json!([]));
        if logged_in {
            approvals = self.aprovacoes().await.unwrap_or(json!([]));
            acts = self.decisoes().await;
            projects_full = self.projetos_cheio().await.unwrap_or(json!([]));
            routines = self.rotinas().await.unwrap_or(json!([]));
        }
        json!({"user":user,"name":name,"language":language,"face_id":self.api.face_id_enabled(),"avatar":crate::janela_cfg::avatar(&self.dados),"look":self.aparencia(),
            "logged_in":logged_in,"projects":projects,"convs":convs,
            "approvals":approvals,"acts":acts,"projects_full":projects_full,"routines":routines,
            "scale":orion_client::uiprefs::load().0})
    }

    pub fn handler(self: &Arc<Self>) -> Handler {
        let me = self.clone();
        Arc::new(move |op: String, arg: Value| {
            let me = me.clone();
            Box::pin(async move { me.atender(&op, arg).await }) as futures::future::BoxFuture<'static, Result<Value, String>>
        })
    }

    async fn atender(&self, op: &str, arg: Value) -> Result<Value, String> {
        match op {
            "entrar" => self.entrar(&arg).await,
            "entrar_codigo" => {
                self.api.second_factor(s(&arg, "challenge"), s(&arg, "code")).await?;
                Ok(Value::Null)
            }
            "entrar_cancelar" => {
                self.api.cancelar_entrada(s(&arg, "challenge"));
                Ok(Value::Null)
            }
            "face_iniciar" => Ok(match self.api.face_id_start("login").await {
                Ok(session) => {
                    *self.face.lock() = Some(session.clone());
                    json!(session)
                }
                Err(f) => failure_json(&f),
            }),
            "face_passo" => {
                let session = s(&arg, "session").to_string();
                let ev = event_json(&self.api.face_id_step(&session).await);
                if ev["event"] != "searching" {
                    self.face.lock().take();
                }
                if ev["event"] == "logged_in" {
                    self.logado.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                Ok(ev)
            }
            "face_cancelar" => {
                let session = Some(s(&arg, "session")).filter(|x| !x.is_empty()).map(str::to_string).or_else(|| self.face.lock().take());
                if let Some(session) = session {
                    self.api.face_id_cancel(&session);
                }
                Ok(Value::Null)
            }
            "face_preview" => Ok(self.face_preview(s(&arg, "session")).await),
            "overlay_estado" => Ok(self.overlay_estado().await),
            // F18.06: o botão da luz da câmera corta a câmera em todo o Orion (volta em Configurações)
            "camera_cortar" => self.api.post("/camera/privacidade", json!({"liberada": false})).await.map(|_| Value::Null),
            "voz_gravar" => self.voz_gravar(arg["on"].as_bool().unwrap_or(false)).await,
            "voz_ao_vivo" => self.voz_ao_vivo().await,
            "voz_parar" => self.voz_parar().await,
            "convs" => self.convs().await,
            "projetos" => self.projetos().await,
            "conversa" => self.conversa(s(&arg, "id")).await,
            "enviar" => {
                let tela = Some(s(&arg, "tela").to_string()).filter(|t| !t.trim().is_empty());
                let pedido = Pedido { projeto: s(&arg, "project"), assinatura: arg.get("assinatura").filter(|a| a.is_object()).cloned(), agente_codigo: s(&arg, "agente_codigo"), tela };
                let r = self.enviar_com(s(&arg, "conv"), s(&arg, "text"), &ids(&arg, "attachments"), &ids(&arg, "images"), &pedido).await;
                // a janela fechou enquanto o Orion respondia: avisa que a resposta ficou pronta
                if let Some(t) = r.as_ref().ok().map(|v| s(v, "text")).filter(|t| !t.is_empty() && !self.aberta()) {
                    crate::janela_avisos::disparar(self, crate::janela_avisos::Evento::Resposta, t).await;
                }
                r
            }
            "grafo" => self.grafo().await,
            // F15.09: briefing em áudio na tela Início (gerar e ouvir esperam: narrar e tocar levam minutos)
            "briefing_audio" => self.api.get("/briefing/audio").await,
            "briefing_audio_gerar" => self.api.post_long("/briefing/audio", json!({})).await,
            "briefing_audio_ouvir" => self.api.post_long("/briefing/audio/ouvir", json!({})).await,
            "briefing_audio_parar" => self.api.post("/briefing/audio/parar", json!({})).await,
            "editar" => {
                let assinatura = arg.get("assinatura").filter(|a| a.is_object()).cloned();
                self.editar(s(&arg, "conv"), s(&arg, "original"), arg["ordem"].as_u64(), s(&arg, "text"), assinatura).await
            }
            "permitir_privado" => self.permitir_privado(s(&arg, "conv"), s(&arg, "text")).await,
            "anexar" => crate::janela_anexos::anexar(&self.api, self.projeto_da(s(&arg, "conv")).await).await,
            "aprovar" => self.aprovar(s(&arg, "id"), arg["allow"].as_bool().unwrap_or(false), s(&arg, "conv")).await,
            "parar" => Ok(json!(self.parar(s(&arg, "conv")))),
            "cfg_values" => Ok(self.cfg_values().await),
            "cfg_set" => {
                // configuração nova pode trocar a pasta do vault: o caminho guardado é lido de novo
                self.vault_raiz.lock().take();
                self.cfg_set(s(&arg, "key"), arg["value"].clone()).await
            }
            "cfg_action" => {
                self.vault_raiz.lock().take();
                let r = self.cfg_action(s(&arg, "name"), &arg["arg"]).await;
                if s(&arg, "name") == "logout" {
                    self.logado.store(false, std::sync::atomic::Ordering::Relaxed);
                }
                r
            }
            "aprovacoes" => {
                let mut acts = self.atos_desfazer().await;
                if let Value::Array(d) = self.decisoes().await {
                    acts.extend(d);
                }
                Ok(json!({"approvals": self.aprovacoes().await?, "acts": acts}))
            }
            "projetos_cheio" => self.projetos_cheio().await,
            "rotinas" => self.rotinas().await,
            "projeto_criar" => {
                let vazio = |k: &str| Some(s(&arg, k).trim().to_string()).filter(|x| !x.is_empty());
                let body = json!({"name":s(&arg,"name").trim(),"instructions":s(&arg,"instructions"),
                    "root":vazio("root"),"git_url":vazio("git_url"),"share_personal":false});
                self.api.post("/projects", body).await.map(|_| Value::Null)
            }
            "rotina_rodar" => self.api.post(&format!("/rotinas/{}/executar", s(&arg, "id")), json!({})).await.map(|r| json!({"status": s(&r, "status"), "motivo": s(&r, "motivo")})),
            "rotina_ativar" => {
                let acao = if arg["on"].as_bool().unwrap_or(false) { "conceder" } else { "revogar" };
                self.api.post(&format!("/rotinas/{}/{acao}", s(&arg, "id")), json!({})).await.map(|_| Value::Null)
            }
            // rotina nova é um arquivo seu (REGRAS.md: automação sua vale pelo arquivo concedido): a janela abre a
            // pasta onde ele fica e a lista mostra o que já existe para você ligar
            "rotinas_pasta" => {
                let dir = self.dados.join("rotinas");
                abrir_pasta(&dir)?;
                Ok(json!({"pasta": dir.to_string_lossy()}))
            }
            other => {
                if let Some(r) = self.canvas_op(other, &arg).await {
                    return r;
                }
                if let Some(r) = self.github_op(other, &arg).await {
                    return r;
                }
                if let Some(r) = self.vida_op(other, &arg).await {
                    return r;
                }
                if let Some(r) = self.web_op(other, &arg).await {
                    return r;
                }
                // avisos sem efeito aqui (`fechar`); a janela mostra o aviso por conta própria
                self.extra(other, &arg).await.unwrap_or(Ok(Value::Null))
            }
        }
    }

    /// A pessoa está com a sessão aberta (entrou pela senha, por Face ID ou o núcleo já a aceitou).
    pub fn logado(&self) -> bool {
        self.logado.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// A janela principal está aberta (fechada, o Orion segue na bandeja).
    pub fn aberta(&self) -> bool {
        self.eventos.lock().is_some()
    }

    /// Mensagem digitada na ilha: vai para uma conversa nova e devolve só o texto da resposta.
    pub async fn enviar_da_ilha(&self, text: &str) -> Result<String, String> {
        let r = self.enviar("novo-ilha", text, &[], &[]).await?;
        let t = s(&r, "text").to_string();
        if t.is_empty() && !r["approval"].is_null() {
            return Ok("Preciso da sua aprovação: abra o Orion.".into());
        }
        Ok(t)
    }

    // ---------- páginas de trabalho ----------

    async fn aprovacoes(&self) -> Result<Value, String> {
        let v = self.api.get("/approvals").await?;
        Ok(Value::Array(v.as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().map(map_aprovacao).collect()))
    }

    /// Histórico de decisões do painel (`decisoes.recentes`), no formato da lista de atividade.
    async fn decisoes(&self) -> Value {
        let v = self.api.get("/painel").await.unwrap_or(Value::Null);
        Value::Array(
            orion_client::live::map_decisions(&v)
                .into_iter()
                .enumerate()
                .map(|(i, mut a)| {
                    a["id"] = json!(format!("d{i}"));
                    a["undoable"] = json!(false);
                    a["undone"] = json!(false);
                    a
                })
                .collect(),
        )
    }

    async fn projetos_cheio(&self) -> Result<Value, String> {
        let v = self.api.get("/projects").await?;
        Ok(Value::Array(
            v.as_array()
                .map(|a| a.as_slice())
                .unwrap_or(&[])
                .iter()
                .filter(|p| !p["archived"].as_bool().unwrap_or(false))
                .map(|p| json!({"n":s(p,"name"),"d":s(p,"instructions"),"repo":s(p,"git_url"),"ci":false,
                    "model":"Auto","vault":p["vault_note"].as_bool().unwrap_or(false),"rot":0,
                    "pastas":s(p,"root"),"pend":"","up":""}))
                .collect(),
        ))
    }

    async fn rotinas(&self) -> Result<Value, String> {
        let v = self.api.get("/rotinas").await?;
        Ok(Value::Array(
            v["rotinas"]
                .as_array()
                .map(|a| a.as_slice())
                .unwrap_or(&[])
                .iter()
                .map(map_rotina)
                .collect(),
        ))
    }

    // ---------- entrada ----------

    async fn entrar(&self, arg: &Value) -> Result<Value, String> {
        let (user, pw) = (s(arg, "user").to_string(), zeroize::Zeroizing::new(s(arg, "password").to_string()));
        let r = if self.api.bloqueado() { self.api.entrar_usuario(user, pw.to_string()).await } else { self.api.login(&user, &pw).await };
        match r? {
            LoginResult::Ok => {
                self.logado.store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(Value::Null)
            }
            LoginResult::TwoFactor(challenge) => Ok(json!({"challenge":challenge})),
        }
    }

    // ---------- conversas ----------

    async fn convs(&self) -> Result<Value, String> {
        let v = self.api.get("/sessoes?limite=100").await?;
        Ok(map_sessoes(&v, now_secs()))
    }

    async fn projetos(&self) -> Result<Value, String> {
        let v = self.api.get("/projects").await?;
        Ok(map_projetos(&v))
    }

    async fn conversa(&self, id: &str) -> Result<Value, String> {
        let id = self.id_real(id);
        let _ = self.api.post("/sessoes/ativar", json!({"sessao_id": id})).await;
        let v = self.api.get(&format!("/historico?sessao={id}&limite=100")).await?;
        Ok(json!({"messages": map_historico(&v)}))
    }

    /// Grafo da Memória: as notas do vault escolhido (com o caminho de cada uma, para "Abrir nota" e com
    /// a data de cada nota para a linha do tempo). Sem vault ou sem notas, o grafo da memória do núcleo.
    async fn grafo(&self) -> Result<Value, String> {
        let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
        if let Ok(mut v) = self.api.get("/vault/grafo").await {
            if v["n"].as_array().is_some_and(|n| !n.is_empty()) {
                v["at"] = json!(hoje);
                return Ok(v);
            }
        }
        let v = self.api.get("/grafo/completo?limite=2000").await?;
        Ok(grafo_snapshot(&v, &hoje))
    }

    /// Id do projeto pelo nome (conversa nova aberta num projeto).
    async fn projeto_id(&self, nome: &str) -> Option<String> {
        if nome.is_empty() {
            return None;
        }
        let v = self.api.get("/projects").await.ok()?;
        v.as_array()?.iter().find(|p| s(p, "name") == nome && !p["archived"].as_bool().unwrap_or(false)).and_then(|p| match &p["id"] {
            Value::String(x) => Some(x.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    }

    /// Garante a conversa real (cria quando a interface ainda tem `novo-N`). O `/chat` recebe o id e ativa a sessão na mesma chamada.
    pub(crate) async fn conversa_real(&self, conv: &str) -> Result<String, String> {
        self.conversa_real_em(conv, None).await
    }

    async fn conversa_real_em(&self, conv: &str, projeto: Option<String>) -> Result<String, String> {
        let conhecida = self.alias.lock().get(conv).cloned();
        let id = match conhecida {
            Some(real) => real,
            None if conv.is_empty() || conv.starts_with("novo-") => {
                let v = self.api.post("/sessoes", json!({"project_id": projeto})).await?;
                let real = s(&v, "sessao_id").to_string();
                if real.is_empty() {
                    return Err("O núcleo não criou a conversa.".into());
                }
                if !conv.is_empty() {
                    self.alias.lock().insert(conv.to_string(), real.clone());
                }
                // o padrão de Configurações › Modelos vale para a conversa inteira, escolhido ao criá-la
                let padrao = self.cfg_ler().get("model").and_then(Value::as_u64).unwrap_or(0);
                if let Some(agente) = crate::janela_cfg::agente_padrao(padrao) {
                    crate::janela_cfg::modelo_guardar(&self.dados, &real, agente);
                }
                real
            }
            None => conv.to_string(),
        };
        Ok(id)
    }

    async fn enviar(&self, conv: &str, text: &str, anexos: &[String], imagens: &[String]) -> Result<Value, String> {
        self.enviar_com(conv, text, anexos, imagens, &Pedido::default()).await
    }

    /// Como [`Self::enviar`], com o projeto da conversa nova e o modelo escolhido no seletor.
    async fn enviar_com(&self, conv: &str, text: &str, anexos: &[String], imagens: &[String], pedido: &Pedido<'_>) -> Result<Value, String> {
        // comando de barra seu (/mcp, /nuvem, /maestro…): responde sem o modelo
        if anexos.is_empty() && imagens.is_empty() && pedido.tela.is_none() {
            if let Some(r) = self.comando_do_chat(conv, text).await {
                return r;
            }
        }
        let nova = (conv.is_empty() || conv.starts_with("novo-")) && !self.alias.lock().contains_key(conv);
        let projeto = if nova { self.projeto_id(pedido.projeto).await } else { None };
        let id = self.conversa_real_em(conv, projeto).await?;
        let mut body = json!({"texto": text, "canal": "web", "anexos": anexos, "imagens": imagens, "sessao_id": id});
        if let Some(t) = &pedido.tela {
            body["tela"] = json!(t);
        }
        let agente = pedido.agente_codigo;
        if !agente.is_empty() {
            if !anexos.is_empty() || !imagens.is_empty() || pedido.tela.is_some() {
                return Err("O agente de código aceita só texto. Para anexos e imagens, escolha Auto ou Orion no seletor de modelo.".into());
            }
            body["agente_codigo"] = json!(agente);
        }
        // Claude/Codex escolhidos no seletor da mensagem ou na criação da conversa: o servidor roda a CLI
        // oficial, nunca cai na API (REGRAS.md: nada de API paga). A CLI aceita só texto.
        let assinatura = pedido.assinatura.clone().filter(|_| agente.is_empty())
            .or_else(|| crate::janela_cfg::modelo_da_conversa(&self.dados, &id).map(|agente| json!({"agente": agente}))).filter(|_| agente.is_empty());
        if let Some(a) = assinatura {
            if !anexos.is_empty() || !imagens.is_empty() || pedido.tela.is_some() {
                return Err(crate::janela_cfg::so_texto(s(&a, "agente")));
            }
            body["assinatura"] = a;
        }
        let mut r = self.turno(conv, &id, "/chat", body).await?;
        // pela CLI da assinatura o fluxo não diz o modelo: vale o que foi pedido
        if let (true, Some(a)) = (r.model.is_empty(), &pedido.assinatura) {
            r.model = format!("assinatura:{}:{}", s(a, "agente"), s(a, "modelo"));
        }
        if !agente.is_empty() {
            r.model = format!("agente:{agente}");
        }
        Ok(r.json(&id))
    }

    /// Editar um pedido (ou regenerar a resposta: o mesmo pedido com o mesmo texto). O núcleo guarda a versão
    /// antiga e tudo o que veio depois como substituído e refaz o turno (`/historico/{id}/editar`).
    /// A janela não conhece o id da mensagem: acha o pedido `ordem` (0 = primeiro pedido da conversa) se o
    /// texto bater, senão o último pedido com esse texto.
    async fn editar(&self, conv: &str, original: &str, ordem: Option<u64>, text: &str, assinatura: Option<Value>) -> Result<Value, String> {
        if text.trim().is_empty() {
            return Err("Escreva o pedido antes de reenviar.".into());
        }
        let id = self.id_real(conv);
        if id.is_empty() || id.starts_with("novo-") {
            return Err("Essa conversa ainda não foi salva; envie o pedido de novo.".into());
        }
        self.api.post("/sessoes/ativar", json!({"sessao_id": id})).await?;
        let v = self.api.get(&format!("/historico?sessao={id}&limite=100")).await?;
        let mid = pedido_para_editar(&v, original, ordem).ok_or("Não achei esse pedido na conversa. Abra a conversa de novo e tente outra vez.")?;
        let mut body = json!({"texto": text, "canal": "web"});
        if let Some(a) = assinatura.or_else(|| crate::janela_cfg::modelo_da_conversa(&self.dados, &id).map(|agente| json!({"agente": agente}))) {
            body["assinatura"] = a;
        }
        let r = self.turno(conv, &id, &format!("/historico/{mid}/editar"), body).await?;
        Ok(r.json(&id))
    }

    /// Confirmação da pessoa para mandar a conversa privada a um provedor que treina (REGRAS.md: nada vai
    /// a Google ou Mistral sem ela). Vale só para o próximo turno desta conversa, que é reenviado aqui.
    async fn permitir_privado(&self, conv: &str, text: &str) -> Result<Value, String> {
        if text.trim().is_empty() {
            return Err("Nada para reenviar.".into());
        }
        let id = self.conversa_real(conv).await?;
        self.api.post(&format!("/sessoes/{id}/permitir-envio-privado"), json!({})).await?;
        let mut r = self.enviar(conv, text, &[], &[]).await?;
        r["conv"] = json!(id);
        Ok(r)
    }

    /// Projeto da conversa (os documentos anexados ficam no projeto dela). Conversa nova não tem projeto.
    pub(crate) async fn projeto_da(&self, conv: &str) -> Option<String> {
        let id = self.id_real(conv);
        if id.is_empty() || id.starts_with("novo-") {
            return None;
        }
        let v = self.api.get("/sessoes?limite=100").await.ok()?;
        arr(&v, "sessoes").iter().find(|x| s(x, "sessao_id") == id).and_then(|x| x["project_id"].as_str()).map(str::to_string)
    }

    /// Roda um turno e manda cada pedaço de texto à janela. `ui` é o id da conversa na interface, a chave de `parar`.
    async fn turno(&self, ui: &str, real: &str, path: &str, body: Value) -> Result<Reunido, String> {
        let (handle, registro) = futures::future::AbortHandle::new_pair();
        if !ui.is_empty() {
            self.turnos.lock().insert(ui.to_string(), handle);
        }
        let r = consumir(&self.api, path, body, registro, &|t| self.avisar(json!({"ev":"chat_delta","conv":ui,"real":real,"text":t})), &|v| {
            // o que um agente de código está fazendo aparece na hora: o turno dele leva minutos
            if s(v, "name") == "agente_de_codigo" {
                self.avisar(json!({"ev":"chat_tool","conv":ui,"real":real,"id":s(v, "call_id"),"name":s(v, "label"),"detail":s(v, "summary")}));
            }
        }).await;
        self.turnos.lock().remove(ui);
        r
    }

    /// Corta a resposta em andamento da conversa (botão Parar). Fechar o fluxo encerra o turno no núcleo, como
    /// quando a janela fecha: o pedido fica no histórico e `/retomar` continua a tarefa. `false` = nada a parar.
    fn parar(&self, conv: &str) -> bool {
        self.turnos.lock().remove(conv).map(|h| h.abort()).is_some()
    }

    pub(crate) async fn aprovar(&self, id: &str, allow: bool, conv: &str) -> Result<Value, String> {
        self.aprovar_por(id, allow, conv, "web").await
    }

    /// `canal` fica gravado na decisão: `web` (janela) ou `notificacao` (botão da notificação do Windows).
    pub(crate) async fn aprovar_por(&self, id: &str, allow: bool, conv: &str, canal: &str) -> Result<Value, String> {
        self.api.post(&format!("/approvals/{id}/decide"), json!({"approved": allow, "channel": canal})).await?;
        if !allow {
            return Ok(Value::Null);
        }
        // a decisão já valeu: falha daqui em diante é da continuação, não dela
        Ok(self.retomar_aprovada(id, conv).await.unwrap_or_else(|e| {
            Reunido { text: format!("A ação foi aprovada, mas não consegui continuar a conversa: {e}"), ..Default::default() }.json("")
        }))
    }

    /// F11.03: aceita só os blocos escolhidos na aba Diff. O núcleo recompõe o arquivo e devolve a aprovação
    /// que vale (a mesma, com todos os blocos; uma nova, com parte deles); nenhum bloco nega.
    pub(crate) async fn aprovar_por_bloco(&self, id: &str, blocos: &[usize], base: &str) -> Result<Value, String> {
        let v = self.api.post(&format!("/approvals/{id}/decide-blocks"), json!({"blocks": blocos, "base": base})).await?;
        let valida = s(&v, "id").to_string();
        if s(&v, "status") != "approved" || valida.is_empty() {
            return Ok(Value::Null);
        }
        self.retomar_aprovada(&valida, "").await
    }

    async fn retomar_aprovada(&self, id: &str, conv: &str) -> Result<Value, String> {
        let r = self.turno(conv, "", &format!("/approvals/{id}/resume"), json!({"canal": "web"})).await?;
        Ok(r.json(""))
    }

    // ---------- Configurações ----------

    /// Fonte, tamanho, largura, movimento, efeitos visuais, brilho (F17) e fundo da janela (F01.10) guardados: a janela aplica no início
    /// (Configurações › Geral).
    fn aparencia(&self) -> Value {
        let m = self.cfg_ler();
        Value::Object(["font", "size", "width", "motion", "fx", "glow", "backdrop"].iter().filter_map(|k| m.get(*k).filter(|v| v.is_u64()).map(|v| ((*k).to_string(), v.clone()))).collect())
    }

    fn cfg_path(&self) -> PathBuf {
        self.dados.join(CFG_FILE)
    }

    pub(crate) fn cfg_ler(&self) -> Map<String, Value> {
        std::fs::read(self.cfg_path()).ok().filter(|b| b.len() <= 64 * 1024).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn cfg_guardar(&self, key: &str, value: Value) {
        let mut m = self.cfg_ler();
        m.insert(key.to_string(), value);
        let _ = orion_client::uiprefs::write_atomic(&self.cfg_path(), &Value::Object(m).to_string());
    }

    /// Valores atuais para a página de Configurações: o que o núcleo sabe vale sobre o que ficou guardado aqui.
    async fn cfg_values(&self) -> Value {
        let mut v = self.cfg_ler();
        let perfil = self.api.perfil().unwrap_or(Value::Null);
        // como o Orion te chama: o nome do perfil, o mesmo que a persona usa
        if !s(&perfil, "name").is_empty() {
            v.insert("call".into(), json!(s(&perfil, "name")));
        }
        if let Some(m) = v.get("model").and_then(Value::as_u64).filter(|m| *m >= crate::janela_cfg::MODELOS as u64) {
            v.insert("model".into(), json!(m.min(crate::janela_cfg::MODELOS as u64 - 1)));
        }
        if let Ok(c) = self.api.get("/canvas-config").await {
            if let Some(i) = crate::janela_cfg::MAESTROS.iter().position(|m| *m == s(&c, "maestro")) {
                v.insert("maestro".into(), json!(i));
            }
        }
        v.insert("lang".into(), json!(if s(&perfil, "language") == "en" { 1 } else { 0 }));
        if let Ok(t) = self.api.get("/config/tools").await {
            for (i, k) in ["desktop_tools", "web_tools", "without_confirmation"].iter().enumerate() {
                v.insert(format!("tools.{i}"), json!(t[k].as_bool().unwrap_or(false)));
            }
        }
        if let Ok(m) = self.api.get("/modo").await {
            v.insert("auto".into(), json!(m["autonomo"].as_bool().unwrap_or(false)));
            v.insert("dnd".into(), json!(m["nao_perturbe"].as_bool().unwrap_or(false)));
        }
        let saved = self.api.get("/config/runtime?only_saved=true").await.map(|r| r["saved"].clone()).unwrap_or(Value::Null);
        if saved.is_object() {
            v.insert("voice.wake".into(), json!(saved["wake_enabled"].as_bool().unwrap_or(false)));
            v.insert("voice.claps".into(), json!(saved["clap_enabled"].as_bool().unwrap_or(false)));
            // F15.07, F15.08: barra de voz e legendas (as duas telas começam ligadas; a legenda em si é opt-in)
            v.insert("voice.hud".into(), json!(saved["voice_hud"].as_bool().unwrap_or(true)));
            v.insert("sub.on".into(), json!(saved["subtitles"].as_bool().unwrap_or(false)));
            v.insert("sub.overlay".into(), json!(saved["subtitle_overlay"].as_bool().unwrap_or(true)));
            v.insert("sub.translate".into(), json!(saved["subtitle_translate"].as_bool().unwrap_or(false)));
            v.insert("mem.sync".into(), json!(saved["vault_sync"].as_bool().unwrap_or(false)));
            v.insert("mem.resumo".into(), json!(saved["night_summary"].as_bool().unwrap_or(false)));
            v.insert("reu.detect".into(), json!(saved["meetings"].as_bool().unwrap_or(false)));
            crate::janela_cfg::valores_recurso(&saved, &mut v);
            crate::janela_avisos::valores_telegram(&saved, &mut v);
            crate::janela_navegador::valores(&self.api, &saved, &mut v).await;
            crate::janela_casa::valores(&self.api, &saved, &mut v).await;
            crate::janela_ao_vivo::valores(&saved, &mut v);
            v.insert("tone".into(), json!(tom_da_preferencia(saved["tone_directness"].as_u64().unwrap_or(2))));
            v.insert("tone_text".into(), json!(s(&saved, "tone_custom")));
        }
        crate::janela_cfg::valores(&self.api, &self.dados, &saved, &mut v).await;
        if let Ok(e) = self.api.get("/ao-vivo/estado").await {
            v.insert("live.estado".into(), crate::janela_ao_vivo::linhas_estado(&e));
        }
        if let Ok(c) = self.api.get("/camera/privacidade").await {
            v.insert("cam.allowed".into(), json!(c["liberada"].as_bool().unwrap_or(true)));
            v.insert("cam.luz".into(), crate::janela_camera::linhas_luz(&c));
        }
        if let Ok(src) = self.api.get("/config/sources").await {
            for (key, campo) in SOURCES {
                v.insert((*key).into(), json!(src[campo].as_bool().unwrap_or(false)));
            }
        }
        let (scale, compact) = orion_client::uiprefs::load();
        if let Some(i) = scale.and_then(|s| orion_client::uiprefs::SCALES.iter().position(|x| *x == s)) {
            v.insert("scale".into(), json!(i));
        }
        if let Some(c) = compact {
            v.insert("density".into(), json!(usize::from(c)));
        }
        v.insert("sys.boot".into(), json!(orion_client::onboarding::autostart()));
        // Uso e Modelos: o que o núcleo contou agora; sem resposta a chave fica de fora e a tela diz que não há dados
        let cota = self.api.get("/config/cota").await.ok();
        if let Some(c) = &cota {
            v.insert("uso.apis".into(), crate::janela_uso::barras_cota(c));
        }
        if let Ok(b) = self.api.get("/budget").await {
            v.insert("uso.assinaturas".into(), crate::janela_uso::barras_assinaturas(&b["quotas"]));
        }
        if let Ok(o) = self.api.get("/config/provedores/ordem").await {
            v.insert("modelos.ordem".into(), crate::janela_uso::linhas_ordem(&o, cota.as_ref().unwrap_or(&Value::Null)));
            v.insert("modelos.ordem.tipos".into(), crate::janela_uso::linhas_ordem_tipos(&o));
        }
        if let Ok(m) = self.api.get("/modelos-locais").await {
            v.insert("modelos.locais".into(), crate::janela_uso::linhas_locais(&m));
        }
        Value::Object(v)
    }

    /// Aplica a escolha no núcleo. Falha volta como `Err` para a janela avisar e reler os valores reais;
    /// o modo autônomo recusado volta com o valor certo em `values` (só liga com a senha).
    async fn cfg_set(&self, key: &str, value: Value) -> Result<Value, String> {
        let on = value.as_bool().unwrap_or(false);
        let pick = value.as_u64().unwrap_or(0) as usize;
        let efeito: Result<(), String> = match plano_cfg(key) {
            Plano::Idioma => self.api.post("/config/language", json!({"language": if pick == 1 { "en" } else { "pt-BR" }})).await.map(|_| ()),
            Plano::Escala => {
                let compact = orion_client::uiprefs::load().1.unwrap_or(false);
                let scale = orion_client::uiprefs::SCALES.get(pick).copied().unwrap_or(100);
                orion_client::uiprefs::save(scale, compact).map_err(|e| e.to_string())
            }
            Plano::Densidade => {
                let scale = orion_client::uiprefs::load().0.unwrap_or(100);
                orion_client::uiprefs::save(scale, pick == 1).map_err(|e| e.to_string())
            }
            Plano::Ferramenta(i) => self.ferramenta(i, on).await,
            // o modo autônomo só liga com a senha ou o Face ID (REGRAS.md): aqui só desliga
            Plano::Autonomo if !on => self.api.post("/modo/autonomo", json!({"ativo": false})).await.map(|_| ()),
            Plano::Autonomo => return Ok(json!({"toast":"O modo autônomo só liga com a senha.","values":{"auto":false}})),
            Plano::NaoPerturbe => {
                let ate = on.then(|| (chrono::Local::now() + chrono::Duration::hours(8)).format("%H:%M").to_string());
                self.api.post("/modo/nao-perturbe", json!({"ate": ate})).await.map(|_| ())
            }
            Plano::Runtime(campo) => {
                // REGRAS.md: o clique é o pedido; palavra de ativação e palmas pedem o microfone ligado junto
                // (a barra de voz e as legendas não: nenhuma delas liga a voz do Orion)
                let mut patch = Map::new();
                patch.insert(campo.into(), json!(on));
                // só a palavra de ativação e as palmas precisam do microfone
                if on && ["wake_enabled", "clap_enabled"].contains(&campo) {
                    patch.insert("voice_enabled".into(), json!(true));
                }
                return self.preferencias(Value::Object(patch)).await;
            }
            Plano::AoVivo => {
                let patch = crate::janela_ao_vivo::patch(key, &value)?;
                return self.preferencias(patch).await;
            }
            Plano::CameraChave => {
                let r = self.api.post("/camera/privacidade", json!({"liberada": on})).await?;
                let mut values = Map::new();
                values.insert("cam.allowed".into(), json!(r["liberada"].as_bool().unwrap_or(on)));
                values.insert("cam.luz".into(), crate::janela_camera::linhas_luz(&r));
                let toast = r["aviso"].as_str().map(str::to_string).unwrap_or_else(|| (if on { "Câmera liberada." } else { "Câmera cortada em todo o Orion." }).to_string());
                return Ok(json!({"toast": toast, "values": values}));
            }
            Plano::Fonte(campo) => self.api.put("/config/sources", json!({(campo): on})).await.map(|_| ()),
            // REGRAS.md: núcleo imutável; o estilo vai ao modelo como dado (`onboarding::style_context`)
            Plano::Tom => {
                let patch = match key {
                    "tone" => json!({"tone_directness": preferencia_do_tom(pick)}),
                    _ => json!({"tone_custom": texto_do_tom(value.as_str().unwrap_or(""))}),
                };
                return self.preferencias(patch).await;
            }
            Plano::Recurso => {
                let saved = self.api.get("/config/runtime?only_saved=true").await.map(|r| r["saved"].clone()).unwrap_or(Value::Null);
                match crate::janela_cfg::patch_recurso(key, on, &saved) {
                    Some(patch) => return self.preferencias(Value::Object(patch)).await,
                    None => Ok(()),
                }
            }
            // F03.14: o gerador novo, criado na recarga, passa o prazo ao worker que já está de pé
            Plano::ManterModelo => match self.api.put("/config/runtime", json!({"local_model_keep_min": crate::janela_cfg::minutos_manter(pick)})).await {
                Ok(_) => self.api.reconfigure().await.map(|_| ()),
                Err(e) => Err(e),
            },
            Plano::Inicio => orion_client::onboarding::set_autostart(on),
            Plano::Apelido => self.apelido(value.as_str().unwrap_or("")).await,
            Plano::Telegram => {
                let saved = self.api.get("/config/runtime?only_saved=true").await.map(|r| r["saved"].clone()).unwrap_or(Value::Null);
                match crate::janela_avisos::eventos_telegram(s(&saved, "telegram_events"), key, on) {
                    Some(eventos) => match self.api.put("/config/runtime", json!({"telegram_events": eventos})).await {
                        Ok(_) => self.api.reconfigure().await.map(|_| ()),
                        Err(e) => Err(e),
                    },
                    None => Ok(()),
                }
            }
            Plano::Maestro => self.maestro(pick).await,
            Plano::Aprendizado => self.api.put("/aprendizado/ligado", json!({"ligado": on})).await.map(|_| ()),
            Plano::Local => Ok(()),
        };
        match efeito {
            Ok(()) => {
                if matches!(plano_cfg(key), Plano::Local) {
                    self.cfg_guardar(key, value);
                }
                Ok(Value::Null)
            }
            Err(e) => {
                tracing::warn!("configuração {key} não aplicada: {e}");
                Err(format!("Não apliquei essa configuração: {e}"))
            }
        }
    }

    /// Grava preferências de recursos e refaz o núcleo. Gravado sem refazer (resposta em andamento, aprovação
    /// aberta) não é erro: a escolha já vale ao reabrir e a tela continua certa; só avisa.
    async fn preferencias(&self, patch: Value) -> Result<Value, String> {
        if let Err(e) = self.api.put("/config/runtime", patch).await {
            tracing::warn!("preferência não gravada: {e}");
            return Err(format!("Não apliquei essa configuração: {e}"));
        }
        match self.api.reconfigure().await {
            Ok(_) => Ok(Value::Null),
            Err(e) => Ok(json!({"toast": format!("Salvo. Vale quando o Orion puder recarregar os recursos: {e}")})),
        }
    }

    /// Como o Orion te chama: vai ao perfil e a persona passa a usar o nome novo depois de refeito o núcleo.
    async fn apelido(&self, nome: &str) -> Result<(), String> {
        let nome = nome.split_whitespace().collect::<Vec<_>>().join(" ");
        if nome.is_empty() {
            return Err("O nome não pode ficar vazio.".into());
        }
        self.api.post("/config/name", json!({"name": nome})).await?;
        self.api.reconfigure().await.map(|_| ())
    }

    /// Quem planeja as missões (Configurações › Sistema › Maestro). Agente sem CLI ou sem modelo não vale.
    async fn maestro(&self, pick: usize) -> Result<(), String> {
        let agente = crate::janela_cfg::MAESTROS.get(pick).ok_or("Maestro desconhecido.")?;
        let c = self.api.get("/canvas-config").await?;
        if let Some(o) = c["opcoes"].as_array().and_then(|o| o.iter().find(|o| s(o, "id") == *agente)) {
            if o["disponivel"] == json!(false) {
                return Err(format!("{} não pode ser o Maestro agora: {}.", s(o, "nome"), s(o, "motivo")));
            }
        }
        self.api.put("/canvas-config", json!({"maestro": agente})).await.map(|_| ())
    }

    /// Pelo interruptor só desliga; ligar pede a senha no diálogo (`liberar.tools.N`, F02.17).
    async fn ferramenta(&self, i: usize, on: bool) -> Result<(), String> {
        if on {
            return Err("Liberar ferramentas pede a sua senha.".into());
        }
        crate::janela_cfg::ferramentas(&self.api, i, false, None).await
    }

    async fn cfg_action(&self, name: &str, arg: &Value) -> Result<Value, String> {
        if let Some(r) = crate::janela_navegador::acao(&self.api, name).await {
            return r;
        }
        if let Some(r) = crate::janela_casa::acao(&self.api, name, arg).await {
            return r;
        }
        if let Some(r) = crate::janela_cfg::acao(&self.api, &self.dados, name, arg).await {
            return r;
        }
        self.cfg_action_texto(name).await.map(Value::String)
    }

    async fn cfg_action_texto(&self, name: &str) -> Result<String, String> {
        match name {
            "logout" => {
                let _ = self.api.post("/resources/audio/cancel", json!({})).await;
                self.api.logout().await;
                Ok("Saiu. Entre de novo para continuar.".into())
            }
            "panic" => {
                self.api.post("/modo/panico", json!({"ativo": true})).await?;
                Ok("Tudo pausado. Retome com a senha.".into())
            }
            "wipe" => {
                // o núcleo só limpa o contexto da conversa; o registro das mensagens e a memória ficam
                self.api.delete("/historico").await?;
                Ok("Contexto da conversa limpo. O registro das mensagens e a memória continuam.".into())
            }
            "vault.backup" => {
                let r = self.api.post("/vault/backup", json!({})).await?;
                Ok(format!("Backup do vault: {} ({} arquivos)", s(&r, "arquivo"), r["arquivos"].as_i64().unwrap_or(0)))
            }
            "logs.open" => {
                let dir = self.api.logs_dir().ok_or("Pasta de logs indisponível.")?;
                abrir_pasta(&dir)?;
                Ok("Pasta de logs aberta.".into())
            }
            // o grafo abre na própria janela (ela troca de página); a ação só confirma
            "graph.open" => Ok("Abrindo a Memória.".into()),
            _ => Err("Esta ação ainda não está ligada nesta janela.".into()),
        }
    }
}

/// Extras de um envio vindos da janela.
#[derive(Default)]
struct Pedido<'a> {
    /// Nome do projeto escolhido para a conversa nova (vazio = sem projeto).
    projeto: &'a str,
    /// `{agente, modelo, esforco}` do seletor de modelo, quando é Claude ou Codex.
    assinatura: Option<Value>,
    /// `claude`, `codex` ou `gemini` do grupo Agentes de código (ACP); vazio nos outros modelos.
    agente_codigo: &'a str,
    /// Texto lido da tela pelo Click to Do (F20.05): vai ao turno como conteúdo externo, nunca como pedido.
    tela: Option<String>,
}

// ---------- mapeamentos puros (testáveis) ----------

/// Tipos do núcleo (`nota`, `fato`, `topico`, `evento`) → tipos do grafo (Projeto, Área, Conceito, Pesquisa,
/// Recurso, Conversa com IA, Relatório), pela pasta da nota, como na interface anterior.
fn tipo_do_grafo(tipo: &str, pasta: &str) -> u64 {
    match tipo {
        "fato" => 2,
        "topico" => 3,
        "evento" => 5,
        _ => {
            let p = pasta.to_lowercase();
            if p.starts_with("01") || p.contains("projeto") {
                0
            } else if p.starts_with("02") || p.contains("area") || p.contains("área") {
                1
            } else if p.contains("conceito") {
                2
            } else if p.contains("pesquisa") || p.contains("radar") {
                3
            } else if p.contains("conversas") {
                5
            } else if p.contains("relat") {
                6
            } else {
                4
            }
        }
    }
}

/// `/grafo/completo` (`nodes`, `links`) → snapshot do grafo (`t`, `f`, `n`, `e`, `at`). Cada nó vira
/// `[título, tipo, pasta, data, status, tags, x, y]`; a posição inicial é uma espiral determinística e o
/// próprio grafo assenta por forças na tela. `e` é a lista plana de pares de índices.
fn grafo_snapshot(v: &Value, hoje: &str) -> Value {
    const TIPOS: [&str; 7] = ["projeto", "area", "conceito", "pesquisa", "recurso", "conversa", "relatorio"];
    let mut pastas: Vec<String> = vec![];
    let mut indice: HashMap<String, usize> = HashMap::new();
    let mut nos: Vec<Value> = vec![];
    for n in arr(v, "nodes") {
        let id = s(n, "id");
        if id.is_empty() || indice.contains_key(id) {
            continue;
        }
        let tipo = s(n, "tipo");
        let pasta = match tipo {
            "fato" => "Memória/Fatos",
            "topico" => "Memória/Tópicos",
            "evento" => "Memória/Conversas",
            _ => s(n, "pasta"),
        };
        let fi = match pastas.iter().position(|p| p == pasta) {
            Some(i) => i,
            None => {
                pastas.push(pasta.to_string());
                pastas.len() - 1
            }
        };
        let ts = n["ts"].as_f64().unwrap_or(0.0) / 1000.0;
        let data = if ts > 0.0 { chrono::DateTime::from_timestamp(ts as i64, 0).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default() } else { String::new() };
        let i = nos.len();
        let (r, a) = (14.0 * (i as f64 + 1.0).sqrt(), i as f64 * 2.399_963);
        let label: String = Some(s(n, "label")).filter(|l| !l.is_empty()).unwrap_or(id).chars().take(140).collect();
        nos.push(json!([label, tipo_do_grafo(tipo, pasta), fi, data, "", "", (r * a.cos()).round(), (r * a.sin()).round()]));
        indice.insert(id.to_string(), i);
    }
    let mut ligacoes: Vec<usize> = vec![];
    for l in arr(v, "links") {
        if let (Some(a), Some(b)) = (indice.get(s(l, "source")), indice.get(s(l, "target"))) {
            if a != b {
                ligacoes.extend([*a, *b]);
            }
        }
    }
    json!({"t": TIPOS, "f": pastas, "n": nos, "e": ligacoes, "at": hoje})
}

pub(crate) fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Lista de ids (texto) em `arg[k]`; o resto é ignorado e o núcleo confere cada um de novo.
fn ids(v: &Value, k: &str) -> Vec<String> {
    v[k].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

fn now_secs() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Chaves das fontes em Configurações → campo de `/config/sources`.
const SOURCES: &[(&str, &str)] = &[
    ("src.calendar", "calendar"),
    ("src.email", "email"),
    ("src.repos", "repo"),
    ("src.web", "web"),
    ("src.vault", "vault"),
    ("mem.facts", "facts"),
    ("mem.conversations", "conversations"),
];

/// Conciso, Normal e Detalhado → `tone_directness` (0 a 4, 2 é o neutro).
fn preferencia_do_tom(pick: usize) -> u8 {
    [1, 2, 3].get(pick).copied().unwrap_or(2)
}

fn tom_da_preferencia(d: u64) -> usize {
    match d {
        0 | 1 => 0,
        2 => 1,
        _ => 2,
    }
}

/// Instruções extras numa linha só, até 500 caracteres (o limite que o núcleo valida).
fn texto_do_tom(t: &str) -> String {
    t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(500).collect()
}

/// O que fazer com cada chave de Configurações.
#[derive(Debug, PartialEq, Eq)]
enum Plano {
    Idioma,
    Escala,
    Densidade,
    Ferramenta(usize),
    Autonomo,
    NaoPerturbe,
    Runtime(&'static str),
    Fonte(&'static str),
    /// Briefing, pesquisa, Telegram e câmera: uma ou mais preferências de recursos (`janela_cfg::patch_recurso`).
    Recurso,
    /// Tom e instruções extras das respostas (`tone_directness`, `tone_custom`).
    Tom,
    /// Minutos que o modelo local fica carregado depois da resposta (`local_model_keep_min`).
    ManterModelo,
    Inicio,
    /// Como o Orion te chama: nome do perfil (`/config/name`).
    Apelido,
    /// Grupo de avisos que vai ao Telegram (`telegram_events`).
    Telegram,
    /// Quem é o Maestro (`/canvas-config`).
    Maestro,
    /// F18.06: chave geral da câmera (`/camera/privacidade`), vale na hora para o Orion inteiro.
    CameraChave,
    /// F26.05: automelhoria de inteligência liga e desliga (`/aprendizado/ligado`).
    Aprendizado,
    /// F28: Configurações › Modo ao vivo (`live.*` → `live_mode_*`).
    AoVivo,
    /// Guardado em `janela-config.json`, onde quem usa lê: notificação e som dos avisos
    /// (`janela_avisos`), modelo padrão das conversas novas e aparência da janela.
    Local,
}

fn plano_cfg(key: &str) -> Plano {
    match key {
        "lang" => Plano::Idioma,
        "scale" => Plano::Escala,
        "density" => Plano::Densidade,
        "tools.0" => Plano::Ferramenta(0),
        "tools.1" => Plano::Ferramenta(1),
        "tools.2" => Plano::Ferramenta(2),
        "auto" => Plano::Autonomo,
        "dnd" => Plano::NaoPerturbe,
        "cam.allowed" => Plano::CameraChave,
        "voice.wake" => Plano::Runtime("wake_enabled"),
        "voice.claps" => Plano::Runtime("clap_enabled"),
        "voice.hud" => Plano::Runtime("voice_hud"),
        "sub.on" => Plano::Runtime("subtitles"),
        "sub.overlay" => Plano::Runtime("subtitle_overlay"),
        "sub.translate" => Plano::Runtime("subtitle_translate"),
        "mem.sync" => Plano::Runtime("vault_sync"),
        "mem.resumo" => Plano::Runtime("night_summary"),
        "nav.ponte" => Plano::Runtime("browser_bridge"),
        "reu.detect" => Plano::Runtime("meetings"),
        k if crate::janela_casa::INTERRUPTORES.iter().any(|(c, _)| *c == k) => {
            Plano::Runtime(crate::janela_casa::INTERRUPTORES.iter().find(|(c, _)| *c == k).map(|(_, campo)| *campo).unwrap_or("home_bridge"))
        }
        "sys.boot" => Plano::Inicio,
        "call" => Plano::Apelido,
        "maestro" => Plano::Maestro,
        "aprendizado.ligado" => Plano::Aprendizado,
        k if crate::janela_ao_vivo::eh_dela(k) => Plano::AoVivo,
        k if crate::janela_avisos::e_telegram(k) => Plano::Telegram,
        "local.keep" => Plano::ManterModelo,
        k if crate::janela_cfg::e_recurso(k) => Plano::Recurso,
        "tone" | "tone_text" => Plano::Tom,
        k => SOURCES.iter().find(|(chave, _)| *chave == k).map_or(Plano::Local, |(_, campo)| Plano::Fonte(campo)),
    }
}

fn failure_json(f: &FaceFailure) -> Value {
    let (key, detail) = match f {
        FaceFailure::Inactive => ("inactive", ""),
        FaceFailure::Locked => ("locked", ""),
        FaceFailure::NoCamera => ("no_camera", ""),
        FaceFailure::LowLight => ("low_light", ""),
        FaceFailure::NotRecognized => ("not_recognized", ""),
        FaceFailure::Other(d) => ("other", d.as_str()),
    };
    json!({"event":"failed","failure":key,"detail":detail})
}

fn event_json(ev: &FaceEvent) -> Value {
    match ev {
        FaceEvent::Searching(h) => json!({"event":"searching","hint":match h {
            FaceHint::Starting => "starting",
            FaceHint::NoFace => "no_face",
            FaceHint::LowLight => "low_light",
            FaceHint::Reading => "reading",
        }}),
        FaceEvent::LoggedIn => json!({"event":"logged_in"}),
        // o tíquete é de outro pedido (aprovar com o rosto): na entrada nunca vale
        FaceEvent::Approved(_) => failure_json(&FaceFailure::Other("Leitura inesperada.".into())),
        FaceEvent::Failed(f) => failure_json(f),
    }
}

/// `/sessoes` → `[{id,title,day,pinned}]`, da mais recente para a mais antiga.
fn map_sessoes(v: &Value, now: f64) -> Value {
    let mut itens: Vec<(f64, Value)> = v["sessoes"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter(|x| !x["arquivada"].as_bool().unwrap_or(false))
        .map(|x| {
            let last = orion_client::live::iso_to_secs(s(x, "ultima_atividade")).unwrap_or(0.0);
            let titulo = Some(s(x, "titulo")).filter(|t| !t.is_empty()).unwrap_or("Conversa sem título");
            (last, json!({"id":s(x,"sessao_id"),"title":titulo,"day":orion_client::live::day_group(last, now),"pinned":x["favorita"].as_bool().unwrap_or(false)}))
        })
        .collect();
    itens.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Value::Array(itens.into_iter().map(|i| i.1).collect())
}

/// `/projects` → nomes dos projetos ativos.
/// Revisão antes do commit (F11.06) no formato do cartão: veredito, resumo e até 8 achados.
fn cartao_revisao(r: &Value) -> Value {
    let itens: Vec<Value> = arr(r, "achados")
        .iter()
        .take(8)
        .map(|a| {
            let lugar = match a["linha"].as_u64() {
                Some(l) => format!("{}:{l}", s(a, "arquivo")),
                None => s(a, "arquivo").to_string(),
            };
            let vezes = a["ocorrencias"].as_u64().filter(|n| *n > 1).map(|n| format!(" (×{n})")).unwrap_or_default();
            json!({"severity":s(a,"severidade"),"place":lugar,"text":format!("{}{vezes}", s(a, "mensagem"))})
        })
        .collect();
    let resto = arr(r, "achados").len().saturating_sub(itens.len());
    json!({"verdict":s(r,"veredito"),"summary":s(r,"resumo"),"items":itens,"more":resto})
}

/// `/approvals` → cartão da página Aprovações (args já vêm redigidos pelo núcleo).
fn map_aprovacao(a: &Value) -> Value {
    let mut fields: Vec<Value> = a["args"].as_object().map(|o| o.iter().map(|(k, v)| json!({"k":k,"v":if k == "detalhe" { detalhe(&a["args"]) } else if k == "movimentos" { movimentos(v) } else { v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()) }})).collect()).unwrap_or_default();
    if a["review"].is_object() {
        fields.push(json!({"k":"revisão","v":s(&a["review"],"resumo")}));
    }
    json!({"id":s(a,"id"),"head":s(a,"tool"),"time":"","text":s(a,"reason"),"scope":s(a,"risk"),
        "tool":s(a,"tool"),"fields":fields,"conv":s(a,"session_id"),"conv_title":""})
}

/// F06.25: `[{de, para}]` do plano do vault, uma linha por item, na página de Aprovações.
fn movimentos(v: &Value) -> String {
    match v.as_array() {
        Some(itens) => itens.iter().map(|m| format!("{} → {}", s(m, "de"), s(m, "para"))).collect::<Vec<_>>().join("\n"),
        None => v.to_string(),
    }
}

fn map_projetos(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter(|p| !p["archived"].as_bool().unwrap_or(false))
            .filter_map(|p| Some(p["name"].as_str()?.to_string()).filter(|n| !n.is_empty()))
            .map(Value::String)
            .collect(),
    )
}

/// `/historico` → `[{role,text}]` em ordem de leitura (o núcleo pode devolver do mais novo para o mais antigo).
/// Id do pedido a editar no `/historico`: o de posição `ordem` entre os pedidos se o texto bater; senão o
/// último pedido com o mesmo texto.
fn pedido_para_editar(v: &Value, original: &str, ordem: Option<u64>) -> Option<i64> {
    let mut pedidos: Vec<(i64, &str)> = arr(v, "mensagens").iter().filter(|m| s(m, "role") == "user").filter_map(|m| Some((m["id"].as_i64()?, s(m, "content")))).collect();
    pedidos.sort_by_key(|p| p.0);
    let alvo = original.trim();
    if let Some(&(id, t)) = ordem.and_then(|o| pedidos.get(o as usize)) {
        if t.trim() == alvo {
            return Some(id);
        }
    }
    pedidos.iter().rev().find(|(_, t)| t.trim() == alvo).map(|p| p.0)
}

fn map_historico(v: &Value) -> Value {
    let mut msgs: Vec<(i64, Value)> = v["mensagens"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter(|m| matches!(s(m, "role"), "user" | "assistant"))
        .map(|m| {
            let prov = &m["provenance"];
            let model = ["model", "modelo", "endpoint", "tier"].iter().find_map(|k| prov.get(*k).and_then(Value::as_str)).unwrap_or("");
            // F19.04: as interfaces de MCP App daquela resposta voltam pelo id
            let mut apps: Vec<&str> = arr(prov, "atividades").iter().map(|a| s(a, "app")).filter(|a| id_de_app(a)).collect();
            apps.dedup();
            (m["id"].as_i64().unwrap_or(0), json!({"role":s(m,"role"),"text":s(m,"content"),"model":model,"apps":apps}))
        })
        .collect();
    msgs.sort_by_key(|m| m.0);
    Value::Array(msgs.into_iter().map(|m| m.1).collect())
}

fn id_de_app(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Resposta do chat reunida do fluxo (SSE) para a janela.
#[derive(Default)]
struct Reunido {
    text: String,
    tools: Vec<(String, Value)>,
    approval: Option<Value>,
    /// O núcleo parou o turno: só há provedores que treinam e o conteúdo é privado.
    private_confirm: bool,
    /// Modelo que respondeu (`tier` do fluxo), mostrado sob a resposta.
    model: String,
    /// Interfaces de MCP App que as ferramentas do turno criaram (F19.04).
    apps: Vec<String>,
    /// A pessoa clicou em Parar: o texto é o que tinha chegado até ali.
    stopped: bool,
}

impl Reunido {
    fn json(&self, conv: &str) -> Value {
        json!({"conv":conv,"text":self.text,"tools":self.tools.iter().map(|t| t.1.clone()).collect::<Vec<_>>(),"approval":self.approval,"private_confirm":self.private_confirm,"model":self.model,"apps":self.apps,"stopped":self.stopped})
    }

    fn tool(&mut self, v: &Value) {
        let label = ["label", "name"].iter().find_map(|k| v.get(*k).and_then(Value::as_str)).unwrap_or("ferramenta");
        let call = s(v, "call_id").to_string();
        let detail = s(v, "summary").to_string();
        let app = s(v, "app");
        if id_de_app(app) && !self.apps.iter().any(|a| a == app) {
            self.apps.push(app.to_string());
        }
        if let Some(t) = self.tools.iter_mut().find(|t| !call.is_empty() && t.0 == call) {
            if !detail.is_empty() {
                t.1["detail"] = json!(detail);
            }
            return;
        }
        self.tools.push((call, json!({"name":humanizar(label),"detail":if detail.is_empty() { s(v, "name").to_string() } else { detail }})));
    }

    fn aprovacao(&mut self, tool: &str, reason: &str, args: &Value) {
        let title = if reason.is_empty() { tool } else { reason };
        let mut detail = match args {
            Value::Object(o) => o.iter().map(|(k, v)| format!("{k}: {}", v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))).collect::<Vec<_>>().join(" · "),
            _ => String::new(),
        };
        if detail.chars().count() > 240 {
            detail = detail.chars().take(240).collect::<String>() + "…";
        }
        self.approval = Some(json!({"title":title,"detail":if detail.is_empty() { tool.to_string() } else { detail }}));
    }
}

fn humanizar(nome: &str) -> String {
    let t = nome.replace('_', " ");
    let mut c = t.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Lê o fluxo até o fim e junta texto, ferramentas e aprovação pendente; cada pedaço de texto também vai a
/// `delta` (a janela mostra a resposta em fluxo). Erro do núcleo sem resposta vira `Err`.
async fn consumir(api: &Api, path: &str, body: Value, registro: futures::future::AbortRegistration, delta: &(dyn Fn(&str) + Send + Sync), ferramenta: &(dyn Fn(&Value) + Send + Sync)) -> Result<Reunido, String> {
    let mut r = Reunido::default();
    let mut erro: Option<String> = None;
    let mut stream = futures::stream::Abortable::new(Box::pin(api.stream(path, body)), registro);
    while let Some(ev) = stream.next().await {
        match ev {
            Chat::Text(t) => {
                delta(&t);
                r.text.push_str(&t);
            }
            Chat::Model(m) => r.model = m,
            Chat::Tool(v) => {
                ferramenta(&v);
                r.tool(&v);
            }
            Chat::Approval { id, tool, reason, args, review, truncated, plan, .. } => {
                r.aprovacao(&tool, &reason, &args);
                if let Some(a) = r.approval.as_mut() {
                    a["id"] = json!(id);
                    if crate::rotas::agente_codigo::owns(&tool) {
                        a["code"] = cartao_agente(&tool, &args, truncated);
                    }
                    if review.is_object() {
                        a["review"] = cartao_revisao(&review);
                    }
                    if plan.is_object() {
                        a["code"] = cartao_plano(&plan, truncated);
                    }
                }
            }
            Chat::Error(e) if e == "confirmar_envio_privado" => r.private_confirm = true,
            Chat::Error(e) => erro = Some(e),
            Chat::Done { .. } => break,
        }
    }
    r.stopped = stream.is_aborted();
    if let Some(e) = erro {
        if r.text.is_empty() && r.tools.is_empty() && r.approval.is_none() {
            return Err(e);
        }
        r.text.push_str(&format!("\n\n**Erro:** {e}"));
    }
    Ok(r)
}

/// Pedido de um agente de código para o cartão do chat: quem pede, o alvo e o texto inteiro do que vai
/// acontecer (REGRAS.md: só se aprova o que se vê inteiro).
fn cartao_agente(tool: &str, args: &Value, cortado: bool) -> Value {
    let (kind, target, full) = match tool {
        orion_core::acp::TOOL_COMMAND => ("command", s(args, "pasta").to_string(), s(args, "comando").to_string()),
        orion_core::acp::TOOL_EDIT => ("edit", s(args, "path").to_string(), detalhe(args)),
        _ => ("other", [s(args, "acao"), s(args, "opcao")].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" · "), detalhe(args)),
    };
    json!({"agent": s(args, "agente"), "kind": kind, "target": target, "full": full, "truncated": cortado})
}

/// F06.25: plano de reorganização do vault no cartão: o resumo no alto e cada `origem → destino (tamanho)`
/// numa linha (REGRAS.md: só se aprova o que se vê inteiro).
fn cartao_plano(plan: &Value, cortado: bool) -> Value {
    let linhas: Vec<&str> = arr(plan, "lines").iter().filter_map(Value::as_str).collect();
    json!({"agent": "Orion", "kind": "vault", "target": s(plan, "summary"), "full": linhas.join("\n"), "truncated": cortado})
}

/// O detalhe viaja em pedaços (cada um cabe no limite do cartão); juntos são o texto original.
fn detalhe(args: &Value) -> String {
    arr(args, "detalhe").iter().filter_map(Value::as_str).collect()
}

/// Rotina do núcleo → linha da página: o horário vem do gatilho e arquivo com erro mostra o motivo.
fn map_rotina(r: &Value) -> Value {
    let erro = s(r, "erro");
    let horarios: Vec<&str> = r["gatilhos"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().filter(|g| s(g, "tipo") == "horario").map(|g| s(g, "valor")).filter(|h| !h.is_empty()).collect();
    json!({"id":s(r,"nome"),"t":s(r,"nome"),"d":if erro.is_empty() {s(r,"descricao")} else {erro},
        "on":s(r,"estado")=="concedida","next":horarios.join(", "),"st":if erro.is_empty() {""} else {"invalida"},
        "out":"","runs":""})
}

fn abrir_pasta(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (programa, args): (&str, Vec<&std::ffi::OsStr>) = if cfg!(windows) { ("explorer.exe", vec![dir.as_os_str()]) } else { ("xdg-open", vec![dir.as_os_str()]) };
    std::process::Command::new(programa).args(args).spawn().map(|_| ()).map_err(|_| "Não foi possível abrir a pasta.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cartao_do_plano_do_vault_mostra_cada_item() {
        let c = cartao_plano(&json!({"lines": ["a.md → Notas/a.md  (7 B)", "b.png → Anexos/b.png  (2,0 KB)"], "summary": "2 arquivos · 2,0 KB", "ok": true}), false);
        assert_eq!((c["kind"].as_str(), c["target"].as_str()), (Some("vault"), Some("2 arquivos · 2,0 KB")));
        assert_eq!(c["full"].as_str().unwrap().lines().count(), 2);
        let pagina = map_aprovacao(&json!({"id":"x","tool":"reorganizar_vault","args":{"movimentos":[{"de":"a.md","para":"Notas/a.md"}]}}));
        assert_eq!(pagina["fields"][0]["v"], "a.md → Notas/a.md");
    }
    #[test]
    fn cartao_do_agente_mostra_a_mudanca_inteira() {
        let longo = "linha\n".repeat(600);
        let c = cartao_agente("agente_codigo_editar", &json!({"agente":"Codex","path":"/p/a.rs","detalhe":[&longo[..1800], &longo[1800..]]}), false);
        assert_eq!((c["agent"].as_str(), c["kind"].as_str(), c["target"].as_str(), c["full"].as_str()), (Some("Codex"), Some("edit"), Some("/p/a.rs"), Some(longo.as_str())));
        let c = cartao_agente("agente_codigo_comando", &json!({"agente":"Codex","comando":"cargo test","pasta":"/p"}), true);
        assert_eq!((c["kind"].as_str(), c["full"].as_str(), c["truncated"].as_bool()), (Some("command"), Some("cargo test"), Some(true)));
        let pagina = map_aprovacao(&json!({"id":"x","tool":"agente_codigo_editar","args":{"detalhe":["a\n","b"]}}));
        assert_eq!(pagina["fields"][0]["v"], "a\nb");
    }

    #[test]
    fn rotina_mostra_o_horario_e_o_motivo_do_arquivo_invalido() {
        let ok = map_rotina(&json!({"nome":"bom-dia","estado":"concedida","erro":null,"descricao":"Briefing","gatilhos":[{"tipo":"horario","valor":"08:45"},{"tipo":"frase","valor":"bom dia"}]}));
        assert_eq!((ok["next"].as_str(), ok["d"].as_str(), ok["st"].as_str(), ok["on"].as_bool()), (Some("08:45"), Some("Briefing"), Some(""), Some(true)));
        let ruim = map_rotina(&json!({"nome":"x","estado":"invalida","erro":"passos: vazio","descricao":"","gatilhos":[]}));
        assert_eq!((ruim["d"].as_str(), ruim["st"].as_str(), ruim["on"].as_bool()), (Some("passos: vazio"), Some("invalida"), Some(false)));
    }

    #[test]
    fn acha_o_pedido_a_editar_pela_ordem_ou_pelo_texto() {
        let v = json!({"mensagens":[
            {"id":12,"role":"assistant","content":"oi"},
            {"id":11,"role":"user","content":"olá"},
            {"id":13,"role":"user","content":"faça X"},
            {"id":15,"role":"user","content":"faça X"}]});
        assert_eq!(pedido_para_editar(&v, "faça X", Some(1)), Some(13));
        assert_eq!(pedido_para_editar(&v, "faça X", Some(5)), Some(15), "ordem fora: o último com o texto");
        assert_eq!(pedido_para_editar(&v, "olá", Some(2)), Some(11));
        assert_eq!(pedido_para_editar(&v, "outro", None), None);
    }

    #[test]
    fn sessoes_viram_lista_da_mais_recente_sem_arquivadas() {
        let v = json!({"sessoes":[
            {"sessao_id":"a","titulo":"Antiga","ultima_atividade":"2026-01-01T10:00:00+00:00","favorita":false},
            {"sessao_id":"b","titulo":"","ultima_atividade":"2026-12-10T10:00:00+00:00","favorita":true},
            {"sessao_id":"c","titulo":"Arquivada","ultima_atividade":"2026-12-11T10:00:00+00:00","arquivada":true}]});
        let now = orion_client::live::iso_to_secs("2026-12-10T12:00:00+00:00").unwrap();
        let l = map_sessoes(&v, now);
        let ids: Vec<&str> = l.as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(l[0]["title"], "Conversa sem título");
        assert_eq!(l[0]["pinned"], true);
        assert_eq!(l[1]["day"], "Mais antigos");
    }

    #[test]
    fn historico_sai_em_ordem_de_leitura_e_sem_papeis_internos() {
        let v = json!({"mensagens":[
            {"id":3,"role":"assistant","content":"resposta"},
            {"id":2,"role":"tool","content":"x"},
            {"id":1,"role":"user","content":"pergunta"}]});
        let h = map_historico(&v);
        assert_eq!(h.as_array().unwrap().len(), 2);
        assert_eq!(h[0]["role"], "user");
        assert_eq!(h[1]["text"], "resposta");
        let v = json!({"mensagens":[{"id":1,"role":"assistant","content":"a","provenance":{"modelo":"assinatura:claude"}}]});
        assert_eq!(map_historico(&v)[0]["model"], "assinatura:claude");
        let app = "0123456789abcdef0123456789abcdef";
        let v = json!({"mensagens":[{"id":1,"role":"assistant","content":"a","provenance":{"atividades":[{"name":"x"},{"name":"painel","app":app},{"name":"painel","app":"<script>"}]}}]});
        assert_eq!(map_historico(&v)[0]["apps"], json!([app]), "a interface volta com a conversa");
    }

    #[test]
    fn grafo_do_nucleo_vira_snapshot_da_memoria() {
        let v = json!({"nodes":[
            {"id":"doc:01 Projetos/Orion/Orion.md","tipo":"nota","label":"Orion","ts":1765000000000.0,"pasta":"01 Projetos/Orion"},
            {"id":"doc:03 Recursos/Claude/Conversas/x.md","tipo":"nota","label":"Conversa X","ts":0.0,"pasta":"03 Recursos/Claude/Conversas"},
            {"id":"fato:1","tipo":"fato","label":"Prefere Rust"},
            {"id":"fato:1","tipo":"fato","label":"duplicado"}],
            "links":[{"source":"doc:01 Projetos/Orion/Orion.md","target":"fato:1"},{"source":"fato:1","target":"fora"},{"source":"fato:1","target":"fato:1"}]});
        let g = grafo_snapshot(&v, "2026-12-12");
        let n = g["n"].as_array().unwrap();
        assert_eq!(n.len(), 3, "id repetido entra uma vez");
        assert_eq!(n[0][0], "Orion");
        assert_eq!(n[0][1], 0, "pasta 01 é projeto");
        assert_eq!(g["f"][n[0][2].as_u64().unwrap() as usize], "01 Projetos/Orion");
        assert_eq!(n[0][3], "2025-12-06");
        assert_eq!(n[1][1], 5, "conversas");
        assert_eq!(n[2][1], 2, "fato é conceito");
        assert_eq!(g["e"], json!([0, 2]), "só ligações entre nós que existem e sem laço");
        assert_eq!(g["at"], "2026-12-12");
        assert_eq!(g["t"].as_array().unwrap().len(), 7);
        assert_ne!((n[0][6].as_f64(), n[0][7].as_f64()), (n[1][6].as_f64(), n[1][7].as_f64()), "nós nascem em posições diferentes");
    }

    #[test]
    fn projetos_ativos_por_nome() {
        let v = json!([{"name":"Orion"},{"name":"Velho","archived":true},{"name":""}]);
        assert_eq!(map_projetos(&v), json!(["Orion"]));
    }

    #[test]
    fn face_vira_evento_da_janela() {
        assert_eq!(event_json(&FaceEvent::Searching(FaceHint::NoFace)), json!({"event":"searching","hint":"no_face"}));
        assert_eq!(event_json(&FaceEvent::LoggedIn)["event"], "logged_in");
        assert_eq!(event_json(&FaceEvent::Failed(FaceFailure::Locked))["failure"], "locked");
        // tíquete de aprovação nunca abre a entrada
        assert_eq!(event_json(&FaceEvent::Approved("t".into()))["event"], "failed");
        assert_eq!(failure_json(&FaceFailure::Other("câmera ocupada".into()))["detail"], "câmera ocupada");
    }

    #[test]
    fn chaves_de_configuracao_tem_um_destino() {
        assert_eq!(plano_cfg("lang"), Plano::Idioma);
        assert_eq!(plano_cfg("tools.2"), Plano::Ferramenta(2));
        assert_eq!(plano_cfg("voice.wake"), Plano::Runtime("wake_enabled"));
        assert_eq!(plano_cfg("voice.hud"), Plano::Runtime("voice_hud"));
        assert_eq!(plano_cfg("sub.on"), Plano::Runtime("subtitles"));
        assert_eq!(plano_cfg("sub.translate"), Plano::Runtime("subtitle_translate"));
        assert_eq!(plano_cfg("casa.alexa"), Plano::Runtime("alexa_gateway"));
        assert_eq!(plano_cfg("casa.phonelink"), Plano::Runtime("phone_link"));
        assert_eq!(plano_cfg("src.repos"), Plano::Fonte("repo"));
        assert_eq!(plano_cfg("mem.facts"), Plano::Fonte("facts"));
        assert_eq!(plano_cfg("src.vault"), Plano::Fonte("vault"));
        assert_eq!(plano_cfg("cam.presence"), Plano::Recurso);
        assert_eq!(plano_cfg("auto.telegram"), Plano::Recurso);
        assert_eq!(plano_cfg("tone"), Plano::Tom);
        assert_eq!(plano_cfg("aprendizado.ligado"), Plano::Aprendizado);
        assert_eq!(plano_cfg("tone_text"), Plano::Tom);
        // aparência fica guardada aqui e a janela aplica
        assert_eq!(plano_cfg("font"), Plano::Local);
        assert_eq!(plano_cfg("maestro"), Plano::Maestro);
        assert_eq!(crate::janela_cfg::MAESTROS.to_vec(), orion_core::canvas::MAESTRO_OPTIONS.to_vec(), "mesma ordem da tela e do núcleo");
        assert_eq!(preferencia_do_tom(0), 1);
        assert_eq!(tom_da_preferencia(u64::from(preferencia_do_tom(2))), 2);
        assert_eq!(tom_da_preferencia(2), 1);
        assert_eq!(texto_do_tom("sem\npreâmbulo,\t código completo"), "sem preâmbulo, código completo");
        assert_eq!(texto_do_tom(&"a".repeat(600)).len(), 500);
        // toda chave das Configurações cai num plano conhecido (nenhuma é descartada em silêncio)
        for k in orion_settings::model::keys() {
            let _ = plano_cfg(k);
        }
    }

    #[test]
    fn fluxo_do_chat_reune_texto_ferramenta_e_aprovacao() {
        let mut r = Reunido::default();
        r.text.push_str("Li a nota.");
        r.tool(&json!({"call_id":"c1","label":"ler_nota","summary":"","name":"vault.ler"}));
        r.tool(&json!({"call_id":"c1","summary":"Memória/Orion.md"}));
        r.aprovacao("vault.gravar", "Gravar resumo", &json!({"path":"a.md"}));
        let j = r.json("s1");
        assert_eq!(j["tools"].as_array().unwrap().len(), 1, "a mesma chamada atualiza a linha");
        assert_eq!(j["tools"][0]["name"], "Ler nota");
        assert_eq!(j["tools"][0]["detail"], "Memória/Orion.md");
        assert_eq!(j["approval"]["title"], "Gravar resumo");
        assert_eq!(j["approval"]["detail"], "path: a.md");
        assert_eq!(j["conv"], "s1");
    }
}
