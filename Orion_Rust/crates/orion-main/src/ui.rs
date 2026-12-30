//! Telas da janela principal em Dioxus, no desenho do instalador: ilha com Face ID no topo, entrada,
//! início com o orbe, barra lateral (Projetos, depois Recentes) e chat com ferramentas em linhas planas.
//! O estado e as regras ficam em [`crate::model`]; o que precisa do núcleo vai por [`crate::link::Link`].
use crate::arquivadas::Arquivadas;
use crate::conhecimento::Conhecimento;
use crate::extras::{self, AccountMenu, ChatHead, Editor, Extras, Host, ModelChip, Panel, VaultConflict};
use crate::link::Link;
use crate::lista::{toast, TOAST};
use crate::work::{Approvals, Projects, Routines};
use crate::maestro::Maestro;
use crate::segundo_plano::SegundoPlano;
use crate::vida::Vida;
use crate::web::Web;
use crate::automelhoria::Automelhoria;
use crate::study::Estudo;
use crate::model::{group_recents, new_conv_id, parse_face_event, sendable, split_attachments, Attachment, Conv, FaceEvent, FaceState, Failure, Message, Phase, Role, Turn};
use dioxus::desktop::tao::window::Icon;
use dioxus::desktop::{use_window, Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use orion_inicio::{CartaoBriefing, Fundo, Inicio, Memoria};
use orion_island::model::{face_telemetry, sample_frame, Frame, Tone};
use orion_island::ui::{Hud, FACE_HUD};
use orion_platform::Backdrop;
use orion_ui::{round_corners, SkyPane, TitleBar};
use serde_json::{json, Value};
use std::time::Duration;

#[path = "layers.rs"]
mod layers;

pub(crate) const CSS: &str = include_str!("../assets/main.css");
/// Estilos das páginas Segundo plano, Conhecimento, Arquivadas e Maestro (classes `pg-`, `bg-`, `cn-`, `mz-`).
const CSS_FUNDO: &str = include_str!("../assets/fundo.css");
pub const WINDOW_W: f64 = 1440.0;
pub const WINDOW_H: f64 = 900.0;

/// Intervalo entre os passos da leitura do Face ID, o mesmo do app anterior.
const FACE_STEP: Duration = Duration::from_millis(250);
/// Brilho de confirmação antes de entrar, e quanto o aviso de erro fica aberto.
const SUCCESS_MS: u64 = 760;
const ERROR_MS: u64 = 3200;

/// Opções de abertura.
#[derive(Clone)]
pub struct Launch {
    /// Dados do núcleo: `user`, `face_id` (bool), `projects`, `convs`.
    pub init: Value,
    pub link: Link,
    /// Cena da prévia (`--screen=`): `login`, `face-reading`, `face-success`, `face-error`, `home`, `chat`.
    pub scene: String,
    pub english: bool,
}

/// Abre a janela principal e só volta quando ela fecha.
pub fn run(launch: Launch) {
    let dir = orion_ui::webview_data_dir();
    orion_ui::remove_old_webview_dirs();
    let icon = Icon::from_rgba(orion_sky::generate_belt_icon_rgba(64), 64, 64).ok();
    // F01.10: Mica e Acrylic só aparecem numa janela criada transparente; o sólido segue opaco como sempre.
    let translucida = pedido_de_fundo(&launch.init) != Backdrop::Solid;
    let window = WindowBuilder::new()
        .with_title("Orion")
        .with_decorations(false)
        .with_resizable(true)
        .with_transparent(translucida)
        .with_inner_size(LogicalSize::new(WINDOW_W, WINDOW_H))
        .with_min_inner_size(LogicalSize::new(1000.0, 640.0))
        .with_window_icon(icon);
    // Base do orion-ui uma só vez, depois o CSS desta janela, o das telas Início/Memória (orion-inicio) e os canvas delas.
    let head = orion_ui::head_html(&format!("{CSS}{CSS_FUNDO}{}{}{}{}{}{}{}{}", crate::overlays::CSS, orion_island::CSS, crate::work::CSS, orion_inicio::CSS, orion_settings::ui::CSS, layers::CSS, extras::CSS, crate::splash::CSS)) + &format!("<style>{}</style><script>{}{}{}{}</script>", crate::efeitos::CSS, orion_inicio::EFEITOS_JS, orion_inicio::CEU_JS, orion_inicio::MEMORIA_JS, orion_inicio::MEMORIA_GPU_JS);
    let cfg = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color(if translucida { (0, 0, 0, 0) } else { (10, 11, 13, 255) })
        .with_data_directory(dir)
        .with_custom_head(head);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

/// Fundo escolhido em Configurações › Geral (`look.backdrop`); ausente ou inválido é o sólido.
fn pedido_de_fundo(init: &Value) -> Backdrop {
    Backdrop::from_index(init["look"]["backdrop"].as_u64().unwrap_or(0))
}

/// Pede ao DWM o Mica ou o Acrylic e devolve o que pegou: recusado (Windows 10 ou 11 antes do 22H2), fica o
/// sólido de reserva e a página continua opaca.
#[cfg(windows)]
fn aplicar_fundo(window: &dioxus::desktop::DesktopContext, pedido: Backdrop) -> Backdrop {
    use dioxus::desktop::tao::platform::windows::WindowExtWindows;
    if pedido == Backdrop::Solid {
        return Backdrop::Solid;
    }
    orion_platform::set_backdrop(window.hwnd(), pedido)
}

#[cfg(not(windows))]
fn aplicar_fundo(_window: &dioxus::desktop::DesktopContext, _pedido: Backdrop) -> Backdrop {
    Backdrop::Solid
}

fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Login,
    Main,
}

#[derive(Clone, PartialEq)]
enum Page {
    Home,
    Chat,
    Memory,
    Approvals,
    Projects,
    Routines,
    /// Segundo plano (tarefas na nuvem e missões do Maestro).
    Nuvem,
    /// Automelhoria (F26): fila de sugestões com prova e pausa obrigatória.
    Automelhoria,
    /// Estudo (F24): revisão espaçada, cartões, geração e lacunas.
    Estudo,
    Conhecimento,
    Arquivadas,
    Maestro,
    /// Vida (F23): finanças com extrato, Google Calendar, preços e diário.
    Vida,
    /// Web (F21.02 a F21.04): pesquisa profunda, navegador guiado ao vivo e monitores de páginas.
    Web,
}

/// Aparência escolhida em Configurações › Geral (índices das opções): fonte do chat, tamanho do texto,
/// largura da transcrição, movimento, efeitos visuais e brilho do grafo (F17). Vira classes na raiz da janela.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub font: usize,
    pub size: usize,
    pub width: usize,
    pub motion: usize,
    /// Efeitos visuais: 0 automático (cortados fora da tomada), 1 sempre, 2 desligados.
    pub fx: usize,
    /// Brilho dos nós do grafo: 0 desligado, 1 sutil, 2 médio.
    pub glow: usize,
}

impl Look {
    pub fn from_init(v: &Value) -> Self {
        let n = |k: &str, d: usize, max: usize| v[k].as_u64().map_or(d, |x| (x as usize).min(max));
        Self { font: n("font", 0, 1), size: n("size", 1, 2), width: n("width", 1, 2), motion: n("motion", 0, 1), fx: n("fx", 0, 2), glow: n("glow", 1, 2) }
    }

    /// Aplica uma opção que mudou; outras chaves não mexem na aparência.
    pub fn with(mut self, key: &str, pick: usize) -> Self {
        match key {
            "font" => self.font = pick.min(1),
            "size" => self.size = pick.min(2),
            "width" => self.width = pick.min(2),
            "motion" => self.motion = pick.min(1),
            "fx" => self.fx = pick.min(2),
            "glow" => self.glow = pick.min(2),
            _ => {}
        }
        self
    }

    /// O movimento reduzido também tira o texto em tempo real (a resposta aparece inteira no fim).
    pub fn reduced(&self) -> bool {
        self.motion == 1
    }

    pub fn class(&self) -> String {
        format!("f-{} s-{} w-{}{}", self.font, self.size, self.width, if self.reduced() { " m-red" } else { "" })
    }
}

/// Tudo o que as telas compartilham. Os sinais são `Copy`: cada tela pega o que precisa.
#[derive(Clone, Copy, PartialEq)]
struct Ctx {
    link: Signal<Link>,
    en: bool,
    user: Signal<String>,
    /// Como o Orion chama a pessoa (saudação).
    name: Signal<String>,
    /// Foto de perfil (`data:` URL) escolhida em Configurações › Conta; vazia mostra a inicial.
    avatar: Signal<String>,
    /// Fonte, tamanho, largura e movimento escolhidos em Configurações › Geral.
    look: Signal<Look>,
    face_available: bool,
    screen: Signal<Screen>,
    page: Signal<Page>,
    face: Signal<FaceState>,
    password: Signal<String>,
    login_err: Signal<String>,
    login_busy: Signal<bool>,
    /// Segundo fator pendente (Telegram): desafio que o núcleo devolveu em `entrar`.
    challenge: Signal<Option<String>>,
    projects: Signal<Vec<String>>,
    /// Projeto das conversas novas (seletor do início e clique num projeto); `None` = sem projeto.
    project: Signal<Option<String>>,
    convs: Signal<Vec<Conv>>,
    active: Signal<Option<String>>,
    title: Signal<String>,
    msgs: Signal<Vec<Message>>,
    busy: Signal<bool>,
    /// Conversa do pedido em andamento: a resposta é dela, mesmo que outra esteja aberta quando chegar.
    turn: Signal<Option<Turn>>,
    /// Texto da resposta chegando em fluxo (`chat_delta`); vazio fora de um turno.
    live: Signal<String>,
    /// O que o agente de código está fazendo neste turno: `(id, nome, detalhe)`.
    live_tools: Signal<Vec<(String, String, String)>>,
    /// Anexos enviados ao núcleo e esperando o próximo pedido.
    attachments: Signal<Vec<Attachment>>,
    /// Escolhendo ou enviando um anexo.
    attaching: Signal<bool>,
    draft: Signal<String>,
    /// Configurações abertas em modal no meio da janela.
    cfg_open: Signal<bool>,
    /// Página em que as Configurações abrem (`None`: a primeira).
    cfg_page: Signal<Option<&'static str>>,
    /// Editor de notas, menus, painel de contexto e conflito do vault (`extras.rs`).
    ex: Extras,
}

impl Ctx {
    fn link(&self) -> Link {
        self.link.peek().clone()
    }
}

fn convs_from(v: &Value) -> Vec<Conv> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| Conv {
                    id: c["id"].as_str().unwrap_or("").into(),
                    title: c["title"].as_str().unwrap_or("Sem título").into(),
                    day: c["day"].as_str().unwrap_or("Mais antigos").into(),
                    pinned: c["pinned"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn strings_from(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

// ---------- ações ----------

fn face_start(ctx: Ctx) {
    let mut face = ctx.face;
    let Some(generation) = face.write().begin() else { return };
    *FACE_HUD.write() = None;
    let link = ctx.link();
    let mut screen = ctx.screen;
    dioxus::core::spawn_forever(async move {
        let session = match link.call("face_iniciar", json!({"purpose":"login"})).await {
            // o núcleo recusou abrir a leitura (sem câmera, travado, desligado): mostra o motivo na ilha
            Ok(v) if v.is_object() => {
                face.write().apply(generation, parse_face_event(&v));
                tokio::time::sleep(Duration::from_millis(ERROR_MS)).await;
                face.write().collapse(generation);
                return;
            }
            Ok(v) => v.as_str().unwrap_or_default().to_string(),
            Err(e) => {
                face.write().apply(generation, FaceEvent::Failed(Failure::Other(e)));
                tokio::time::sleep(Duration::from_millis(ERROR_MS)).await;
                face.write().collapse(generation);
                return;
            }
        };
        loop {
            tokio::time::sleep(FACE_STEP).await;
            {
                let f = face.peek();
                if f.generation != generation || !f.busy() {
                    return; // cancelada ou trocada por outra leitura
                }
            }
            // quadro para o HUD sob a ilha (o núcleo pode não ter câmera ainda: sem quadro, sem HUD)
            if let Ok(v) = link.call("face_preview", json!({"session":session})).await {
                *FACE_HUD.write() = v.is_object().then(|| Frame::from_json(&v));
            }
            let ev = link.call("face_passo", json!({"session":session})).await.map(|v| parse_face_event(&v)).unwrap_or_else(|e| FaceEvent::Failed(Failure::Other(e)));
            if !face.write().apply(generation, ev) {
                return;
            }
            let phase = face.peek().phase;
            match phase {
                Phase::Success => {
                    tokio::time::sleep(Duration::from_millis(SUCCESS_MS)).await;
                    face.write().finish();
                    screen.set(Screen::Main);
                    refresh_convs(ctx);
                    return;
                }
                Phase::Error => {
                    link.notify("face_cancelar", json!({"session":session}));
                    tokio::time::sleep(Duration::from_millis(ERROR_MS)).await;
                    face.write().collapse(generation);
                    return;
                }
                _ => {}
            }
        }
    });
}

fn face_cancel(ctx: Ctx) {
    let mut face = ctx.face;
    if face.peek().busy() {
        face.write().cancel();
        ctx.link().notify("face_cancelar", Value::Null);
    }
}

fn sign_in(ctx: Ctx) {
    let (mut busy, mut err, mut password, mut screen, mut challenge) = (ctx.login_busy, ctx.login_err, ctx.password, ctx.screen, ctx.challenge);
    if *busy.peek() {
        return;
    }
    let pw = password.peek().clone();
    let pending = challenge.peek().clone();
    if pw.is_empty() {
        err.set(if pending.is_some() { tr(ctx.en, "Digite o código.", "Enter the code.") } else { tr(ctx.en, "Digite a senha.", "Enter your password.") }.into());
        return;
    }
    busy.set(true);
    err.set(String::new());
    let (link, user) = (ctx.link(), ctx.user.peek().clone());
    dioxus::core::spawn_forever(async move {
        let r = match &pending {
            Some(ch) => link.call("entrar_codigo", json!({"challenge":ch,"code":pw})).await,
            None => link.call("entrar", json!({"user":user,"password":pw})).await,
        };
        busy.set(false);
        match r {
            Ok(v) => {
                password.set(String::new());
                match v["challenge"].as_str() {
                    // senha certa e código enviado ao Telegram: pede o código
                    Some(ch) => challenge.set(Some(ch.to_string())),
                    None => {
                        challenge.set(None);
                        screen.set(Screen::Main);
                        refresh_convs(ctx);
                    }
                }
            }
            Err(e) => err.set(e),
        }
    });
}

/// Desiste do código do Telegram e volta à senha.
fn cancel_code(ctx: Ctx) {
    let (mut challenge, mut password, mut err) = (ctx.challenge, ctx.password, ctx.login_err);
    if let Some(ch) = challenge.peek().clone() {
        ctx.link().notify("entrar_cancelar", json!({"challenge":ch}));
    }
    challenge.set(None);
    password.set(String::new());
    err.set(String::new());
}

/// Pede a lista de conversas ao núcleo (depois de entrar e de cada resposta, que pode ter criado ou renomeado uma).
fn refresh_convs(ctx: Ctx) {
    let (mut convs, mut projects) = (ctx.convs, ctx.projects);
    let link = ctx.link();
    dioxus::core::spawn_forever(async move {
        if let Ok(v) = link.call("convs", Value::Null).await {
            if v.is_array() {
                convs.set(convs_from(&v));
            }
        }
        if let Ok(v) = link.call("projetos", Value::Null).await {
            if v.is_array() {
                projects.set(strings_from(&v));
            }
        }
    });
}

/// Abre as Configurações na página `page` (`None`: a primeira).
fn open_settings(ctx: Ctx, page: Option<&'static str>) {
    let (mut open, mut at) = (ctx.cfg_open, ctx.cfg_page);
    at.set(page);
    open.set(true);
}

/// Volta à entrada sem nada da sessão na tela (Sair do menu da conta ou das Configurações).
fn reset_to_login(ctx: Ctx) {
    let (mut screen, mut page, mut msgs, mut active, mut convs, mut title, mut project) = (ctx.screen, ctx.page, ctx.msgs, ctx.active, ctx.convs, ctx.title, ctx.project);
    let (mut draft, mut attachments, mut live) = (ctx.draft, ctx.attachments, ctx.live);
    draft.set(String::new());
    attachments.set(vec![]);
    live.set(String::new());
    *TOAST.write() = None;
    ctx.ex.reset();
    msgs.set(vec![]);
    active.set(None);
    convs.set(vec![]);
    title.set(String::new());
    project.set(None);
    page.set(Page::Home);
    screen.set(Screen::Login);
}

/// Sair da conta pelo menu: o núcleo encerra a sessão e a janela volta à entrada.
fn logout(ctx: Ctx) {
    let link = ctx.link();
    dioxus::core::spawn_forever(async move {
        let _ = link.call("cfg_action", json!({"name":"logout"})).await;
        reset_to_login(ctx);
    });
}

/// Abre uma conversa nova no projeto `name` (clique num projeto da barra lateral, do início ou da página Projetos).
fn open_project(ctx: Ctx, name: String) {
    let mut project = ctx.project;
    project.set(Some(name));
    new_chat(ctx);
}

fn new_chat(ctx: Ctx) {
    let (mut page, mut active, mut msgs, mut title) = (ctx.page, ctx.active, ctx.msgs, ctx.title);
    page.set(Page::Home);
    active.set(None);
    msgs.set(vec![]);
    title.set(String::new());
}

/// Conversa nova com `text` já no campo, para a pessoa completar e enviar.
fn ask_in_new_chat(ctx: Ctx, text: String) {
    new_chat(ctx);
    let mut draft = ctx.draft;
    draft.set(text);
}

fn open_conv(ctx: Ctx, id: String, name: String) {
    let (mut page, mut active, mut msgs, mut title) = (ctx.page, ctx.active, ctx.msgs, ctx.title);
    // outra conversa: a anterior sai da tela na hora, para ninguém ler (nem responder) a errada
    if active.peek().as_deref() != Some(id.as_str()) {
        msgs.set(vec![]);
    }
    active.set(Some(id.clone()));
    title.set(name);
    page.set(Page::Chat);
    let (link, en) = (ctx.link(), ctx.en);
    dioxus::core::spawn_forever(async move {
        let r = link.call("conversa", json!({"id":id})).await;
        // a pessoa já abriu outra enquanto esta carregava
        if active.peek().as_deref() != Some(id.as_str()) {
            return;
        }
        match r {
            Ok(v) => {
                if let Some(a) = v["messages"].as_array() {
                    msgs.set(a.iter().map(Message::from_json).collect());
                    scroll_end();
                }
            }
            Err(e) => msgs.set(vec![Message::error(format!("{} {e}", tr(en, "Não consegui abrir esta conversa:", "I couldn't open this chat:")))]),
        }
    });
}

fn scroll_end() {
    let _ = document::eval("setTimeout(()=>{var e=document.getElementById('msgs');if(e)e.scrollTo({top:e.scrollHeight,behavior:'smooth'})},40)");
}

/// Já há uma rolagem da resposta em fluxo marcada para o próximo quadro.
static LIVE_SCROLL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Rolagem durante a resposta em fluxo: no máximo uma por quadro e sem animação. Uma rolagem suave a cada
/// pedaço de texto reiniciava a animação centenas de vezes por resposta.
fn scroll_live() {
    use std::sync::atomic::Ordering;
    if LIVE_SCROLL.swap(true, Ordering::AcqRel) {
        return;
    }
    dioxus::core::spawn_forever(async {
        tokio::time::sleep(LIVE_SCROLL_EVERY).await;
        LIVE_SCROLL.store(false, Ordering::Release);
        let _ = document::eval("var e=document.getElementById('msgs');if(e)e.scrollTop=e.scrollHeight");
    });
}

/// Intervalo mínimo entre duas rolagens da resposta em fluxo (cerca de dois quadros).
const LIVE_SCROLL_EVERY: Duration = Duration::from_millis(32);

/// Intervalo mínimo entre dois redesenhos da resposta em fluxo: 20 por segundo, abaixo do que o olho separa.
const LIVE_EVERY: Duration = Duration::from_millis(50);

fn send(ctx: Ctx) {
    let mut draft = ctx.draft;
    let Some(text) = sendable(&draft.peek()) else { return };
    // com um turno em andamento o texto fica no campo
    if !free(ctx) {
        return;
    }
    draft.set(String::new());
    send_text(ctx, text);
}

/// Nenhum pedido em andamento? Se houver, diz o que fazer.
fn free(ctx: Ctx) -> bool {
    if !*ctx.busy.peek() {
        return true;
    }
    toast(tr(ctx.en, "O Orion ainda está respondendo. Espere ou pare a resposta.", "Orion is still answering. Wait or stop the reply.").to_string());
    false
}

/// Começa um turno na conversa `conv`.
fn begin_turn(ctx: Ctx, conv: &str) {
    let (mut busy, mut live, mut turn, mut live_tools) = (ctx.busy, ctx.live, ctx.turn, ctx.live_tools);
    live.set(String::new());
    live_tools.set(Vec::new());
    turn.set(Some(Turn::new(conv)));
    busy.set(true);
}

/// Fecha o turno e entrega a resposta à conversa dele. `real` é o id que o núcleo devolveu (conversa nova).
/// Com outra conversa aberta a resposta não entra nela: já está no histórico e um aviso diz onde.
fn finish_turn(ctx: Ctx, real: Option<&str>, reply: Option<Message>) {
    let (mut busy, mut live, mut turn, mut active, mut msgs) = (ctx.busy, ctx.live, ctx.turn, ctx.active, ctx.msgs);
    let done = turn.write().take().unwrap_or_default();
    live.set(String::new());
    busy.set(false);
    // saiu da conta enquanto a resposta vinha
    if *ctx.screen.peek() == Screen::Login {
        return;
    }
    let real = real.filter(|r| !r.is_empty());
    let open = active.peek().clone();
    if open.as_deref().is_some_and(|a| done.is(a) || Some(a) == real) {
        if let Some(r) = real.filter(|r| open.as_deref() != Some(*r)) {
            active.set(Some(r.to_string()));
        }
        // reaberta no meio do turno, a resposta pode já ter vindo com o histórico
        let repeated = reply.as_ref().is_some_and(|m| msgs.peek().last().is_some_and(|l| l.role == Role::Assistant && !m.text.is_empty() && l.text == m.text));
        if let Some(m) = reply.filter(|_| !repeated) {
            msgs.write().push(m);
        }
        scroll_end();
    } else if reply.is_some() {
        let title = ctx.convs.peek().iter().find(|c| done.is(&c.id) || Some(c.id.as_str()) == real).map(|c| c.title.clone());
        toast(match title {
            Some(t) => format!("{} {t}", tr(ctx.en, "Resposta pronta em:", "Reply ready in:")),
            None => tr(ctx.en, "Resposta pronta em outra conversa.", "Reply ready in another chat.").to_string(),
        });
    }
    refresh_convs(ctx);
}

/// O turno em andamento é o da conversa aberta?
fn busy_here(ctx: Ctx) -> bool {
    *ctx.busy.read() && ctx.turn.read().as_ref().zip(ctx.active.read().as_deref()).is_some_and(|(t, a)| t.is(a))
}

/// Interrompe a resposta em andamento: o núcleo fecha o fluxo e devolve o que já tinha escrito.
fn stop(ctx: Ctx) {
    let Some(conv) = ctx.turn.peek().as_ref().map(|t| t.id.clone()) else { return };
    let link = ctx.link();
    dioxus::core::spawn_forever(async move {
        let msg = match link.call("parar", json!({"conv":conv})).await {
            Ok(v) if v.as_bool() == Some(true) => return,
            Ok(_) => tr(ctx.en, "Este pedido não dá para interromper agora.", "This request can't be stopped right now.").to_string(),
            Err(e) => e,
        };
        // a resposta pode ter terminado nesse meio-tempo
        if *ctx.busy.peek() {
            toast(msg);
        }
    });
}

/// Resposta do núcleo como mensagem; interrompida, diz isso no fim do texto.
fn reply_message(en: bool, v: &Value, asked: &str) -> Message {
    let mut m = Message::from_reply(v, asked);
    if v["stopped"].as_bool() == Some(true) {
        let note = tr(en, "*Resposta interrompida.*", "*Reply stopped.*");
        m.text = if m.text.trim().is_empty() { note.to_string() } else { format!("{}\n\n{note}", m.text.trim_end()) };
    }
    m
}

/// Envia `text` como mensagem nova (compositor do chat, do início e atalhos).
fn send_text(ctx: Ctx, text: String) {
    send_full(ctx, text, None);
}

/// Como [`send_text`], com o texto que o Click to Do leu da tela (F20.05): ele vai ao núcleo à parte e
/// entra no turno como conteúdo externo, nunca como pedido seu.
fn send_full(ctx: Ctx, text: String, tela: Option<String>) {
    let (mut msgs, mut page, mut active, mut title, mut convs) = (ctx.msgs, ctx.page, ctx.active, ctx.title, ctx.convs);
    if !free(ctx) {
        return;
    }
    if active.peek().is_none() {
        let id = new_conv_id();
        let name: String = text.chars().take(40).collect();
        convs.write().insert(0, Conv { id: id.clone(), title: name.clone(), day: "Hoje".into(), pinned: false });
        active.set(Some(id));
        title.set(name);
    }
    msgs.write().push(Message::user(&text));
    page.set(Page::Chat);
    let (link, conv, en) = (ctx.link(), active.peek().clone().unwrap_or_default(), ctx.en);
    begin_turn(ctx, &conv);
    scroll_end();
    let mut attachments = ctx.attachments;
    let (docs, images) = split_attachments(&attachments.peek());
    attachments.set(Vec::new());
    // modelo escolhido no seletor (Claude e Codex rodam pela CLI oficial) e projeto das conversas novas
    let mut arg = json!({"conv":conv,"text":text,"attachments":docs,"images":images,"project":ctx.project.peek().clone()});
    if let Some(t) = tela {
        arg["tela"] = json!(t);
    }
    if let Some(a) = crate::model::assinatura(&ctx.ex.model.peek(), *ctx.ex.effort.peek()) {
        arg["assinatura"] = a;
    }
    if let Some(a) = crate::model::code_agent(&ctx.ex.model.peek()) {
        arg["agente_codigo"] = json!(a);
    }
    let picked = ctx.ex.model.peek().clone();
    dioxus::core::spawn_forever(async move {
        match link.call("enviar", arg).await {
            Ok(v) => {
                let mut m = reply_message(en, &v, &text);
                if m.model.is_empty() && picked != "Auto" {
                    m.model = picked.clone();
                }
                // conversa nova: o núcleo devolve o id real, que passa a valer nos próximos pedidos
                finish_turn(ctx, v["conv"].as_str(), Some(m));
            }
            Err(e) => finish_turn(ctx, None, Some(Message::error(format!("{} {e}", tr(en, "Não consegui responder:", "I couldn't answer:"))))),
        }
    });
}

/// Abre o seletor no processo principal e guarda o anexo até o próximo pedido.
fn attach(ctx: Ctx) {
    let mut attaching = ctx.attaching;
    if *attaching.peek() {
        return;
    }
    attaching.set(true);
    let (link, conv, en, mut msgs) = (ctx.link(), ctx.active.peek().clone().unwrap_or_default(), ctx.en, ctx.msgs);
    dioxus::core::spawn_forever(async move {
        match link.call("anexar", json!({"conv":conv})).await {
            Ok(v) => {
                if let Some(a) = Attachment::from_json(&v) {
                    let mut files = ctx.attachments;
                    files.write().push(a);
                }
            }
            Err(e) => msgs.write().push(Message::error(format!("{} {e}", tr(en, "Não consegui anexar:", "I couldn't attach:")))),
        }
        attaching.set(false);
    });
}

/// Resposta ao pedido de envio privado: só reenvia com o sim da pessoa (REGRAS.md: nada vai a quem treina sem confirmação).
fn decide_private(ctx: Ctx, index: usize, allow: bool) {
    let mut msgs = ctx.msgs;
    if allow && !free(ctx) {
        return;
    }
    let text = {
        let mut m = msgs.write();
        let Some(p) = m.get_mut(index).and_then(|m| m.private.as_mut()) else { return };
        if p.decision.is_some() {
            return;
        }
        p.decision = Some(allow);
        p.text.clone()
    };
    if !allow {
        return;
    }
    let (link, conv, en) = (ctx.link(), ctx.active.peek().clone().unwrap_or_default(), ctx.en);
    begin_turn(ctx, &conv);
    dioxus::core::spawn_forever(async move {
        let reply = match link.call("permitir_privado", json!({"conv":conv,"text":text})).await {
            Ok(v) => reply_message(en, &v, &text),
            Err(e) => Message::error(format!("{} {e}", tr(en, "Não consegui enviar:", "I couldn't send:"))),
        };
        finish_turn(ctx, None, Some(reply));
    });
}

fn decide(ctx: Ctx, index: usize, allow: bool) {
    let mut msgs = ctx.msgs;
    // aprovar retoma a conversa, então espera a vez; negar vale a qualquer hora
    if allow && !free(ctx) {
        return;
    }
    let id = {
        let mut m = msgs.write();
        let Some(a) = m.get_mut(index).and_then(|m| m.approval.as_mut()) else { return };
        if a.decision.is_some() {
            return;
        }
        a.decision = Some(allow);
        a.id.clone()
    };
    let (link, conv, en) = (ctx.link(), ctx.active.peek().clone().unwrap_or_default(), ctx.en);
    if allow {
        begin_turn(ctx, &conv);
    }
    dioxus::core::spawn_forever(async move {
        let reply = match link.call("aprovar", json!({"id":id,"allow":allow,"conv":conv})).await {
            // aprovada: o núcleo retoma a conversa e devolve o que veio depois
            Ok(v) if allow && v.is_object() => Some(reply_message(en, &v, "")),
            Ok(_) => None,
            Err(e) => {
                // a decisão não valeu: o cartão volta a perguntar
                if let Some(a) = msgs.write().iter_mut().filter_map(|m| m.approval.as_mut()).find(|a| a.id == id) {
                    a.decision = None;
                }
                Some(Message::error(format!("{} {e}", tr(en, "Não consegui aplicar a decisão:", "I couldn't apply the decision:"))))
            }
        };
        if allow {
            finish_turn(ctx, None, reply);
        } else if let Some(m) = reply {
            toast(m.text);
        }
    });
}

// ---------- ícones ----------

fn icon(name: &str) -> Element {
    let inner = match name {
        "plus" => "<path d='M12 5v14M5 12h14'/>",
        "graph" => "<circle cx='6' cy='7' r='2'/><circle cx='18' cy='9' r='2'/><circle cx='12' cy='18' r='2'/><path d='M7.8 8l8.4 1M7 8.8l4 7.4M17 10.8l-4 5.6'/>",
        "shield" => "<path d='M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z'/>",
        "folder" => "<path d='M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z'/>",
        "tune" => "<path d='M4 7h9M19 7h1M4 17h1M11 17h9'/><circle cx='16' cy='7' r='2'/><circle cx='8' cy='17' r='2'/>",
        "panel" => "<rect x='3' y='4' width='18' height='16' rx='3'/><path d='M9 4v16'/>",
        "send" => "<path d='M12 19V5M6 11l6-6 6 6'/>",
        "stop" => "<rect x='7' y='7' width='10' height='10' rx='2'/>",
        "check" => "<path d='M5 12.5l4.5 4.5L19 7.5'/>",
        "x" => "<path d='M6 6l12 12M18 6L6 18'/>",
        "clock" => "<circle cx='12' cy='12' r='8'/><path d='M12 8v4l3 2'/>",
        "chevR" => "<path d='M9 6l6 6-6 6'/>",
        "chevD" => "<path d='M6 9l6 6 6-6'/>",
        "search" => "<circle cx='11' cy='11' r='6.5'/><path d='M16 16l4 4'/>",
        "bolt" => "<path d='M13 3L5 13h6l-1 8 8-10h-6z'/>",
        "leaf" => "<path d='M5 19c0-8 6-14 14-14 0 8-6 14-14 14z'/><path d='M5 19l7-7'/>",
        "globe" => "<circle cx='12' cy='12' r='9'/><path d='M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18'/>",
        "cloud" => "<path d='M7 18a4 4 0 01-.6-7.96A5.5 5.5 0 0117 8.6 4.7 4.7 0 0117.5 18z'/>",
        "spark" => "<path d='M12 4v4M12 16v4M4 12h4M16 12h4M7 7l2 2M15 15l2 2M7 17l2-2M15 9l2-2'/>",
        "book" => "<path d='M5 4h11a3 3 0 013 3v13H8a3 3 0 01-3-3zM5 17a3 3 0 013-3h11'/>",
        "cards" => "<rect x='4' y='7' width='13' height='13' rx='2'/><path d='M8 4h10a2 2 0 012 2v10'/>",
        "archive" => "<rect x='3' y='5' width='18' height='4' rx='1.5'/><path d='M5 9v9a2 2 0 002 2h10a2 2 0 002-2V9M10 13h4'/>",
        "mic" => "<rect x='9' y='3' width='6' height='11' rx='3'/><path d='M5.5 11a6.5 6.5 0 0013 0M12 17.5V21'/>",
        "wave" => "<path d='M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4'/>",
        "face" => "<path d='M4 8V6a2 2 0 012-2h2M16 4h2a2 2 0 012 2v2M20 16v2a2 2 0 01-2 2h-2M8 20H6a2 2 0 01-2-2v-2M9 9.5v1.5M15 9.5v1.5M12 9.5v3.5h-.8M9 16c1.7 1.2 4.3 1.2 6 0'/>",
        _ => "",
    };
    let svg = format!("<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'>{inner}</svg>");
    rsx! { span { class: "gi", dangerous_inner_html: svg } }
}

// ---------- componentes ----------

#[component]
fn App() -> Element {
    let launch = use_context::<Launch>();
    orion_ui::use_pause_when_hidden();
    use_context_provider(crate::mcp_app::Principal::default);
    let window = use_window();
    use_hook({
        let w = window.clone();
        move || round_corners(&w)
    });
    let fundo = use_hook({
        let (w, pedido) = (window.clone(), pedido_de_fundo(&launch.init));
        move || aplicar_fundo(&w, pedido)
    });
    // F01.16: o cinturão abre a janela e sai do DOM sozinho; a cena `splash` da prévia o segura para capturar.
    let mut abertura = use_signal(|| crate::splash::shows(&launch.scene));
    let segura = crate::splash::holds(&launch.scene);
    use_hook(move || {
        if *abertura.peek() && !segura {
            spawn(async move {
                tokio::time::sleep(crate::splash::DURATION).await;
                abertura.set(false);
            });
        }
    });
    let init = &launch.init;
    // Escala escolhida em Configurações (90–150%): vale ao abrir a janela.
    use_hook(|| {
        if let Some(pct) = init["scale"].as_u64().filter(|p| (50..=200).contains(p)) {
            let _ = document::eval(&format!("document.documentElement.style.zoom='{}'", pct as f64 / 100.0));
        }
    });
    let user = init["user"].as_str().unwrap_or("").to_string();
    let scene = launch.scene.clone();
    let main_scene = matches!(scene.as_str(), "home" | "chat" | "memoria" | "configuracoes" | "aprovacoes" | "projetos" | "rotinas" | "voz" | "ditado" | "camera" | "camera-luz" | "paleta" | "captura" | "mini" | "nuvem" | "vida" | "web" | "automelhoria" | "estudo" | "conhecimento" | "arquivadas" | "maestro") || extras::is_chat_scene(&scene);
    let chat_scene = extras::is_chat_scene(&scene) || matches!(scene.as_str(), "paleta" | "mini" | "ditado");
    let ctx = Ctx {
        link: use_signal(|| launch.link.clone()),
        en: launch.english,
        user: use_signal(|| user),
        name: use_signal(|| init["name"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| init["user"].as_str().unwrap_or("").to_string())),
        avatar: use_signal(|| init["avatar"].as_str().filter(|a| a.starts_with("data:image/")).unwrap_or("").to_string()),
        look: use_signal(|| Look::from_init(&init["look"])),
        face_available: init["face_id"].as_bool().unwrap_or(true),
        screen: use_signal(|| if main_scene || init["logged_in"].as_bool() == Some(true) { Screen::Main } else { Screen::Login }),
        page: use_signal(|| match scene.as_str() {
            _ if chat_scene => Page::Chat,
            "memoria" => Page::Memory,
            "nuvem" => Page::Nuvem,
            "automelhoria" => Page::Automelhoria,
            "estudo" => Page::Estudo,
            "conhecimento" => Page::Conhecimento,
            "arquivadas" => Page::Arquivadas,
            "maestro" => Page::Maestro,
            "vida" => Page::Vida,
            "web" => Page::Web,
            "aprovacoes" => Page::Approvals,
            "projetos" => Page::Projects,
            "rotinas" => Page::Routines,
            _ => Page::Home,
        }),
        face: use_signal(|| match scene.as_str() {
            "face-reading" => FaceState { phase: Phase::Reading, hint: crate::model::Hint::Reading, ..Default::default() },
            "face-success" => FaceState { phase: Phase::Success, ..Default::default() },
            "face-error" => FaceState { phase: Phase::Error, failure: Some(Failure::NotRecognized), ..Default::default() },
            _ => FaceState::default(),
        }),
        password: use_signal(String::new),
        login_err: use_signal(String::new),
        login_busy: use_signal(|| false),
        challenge: use_signal(|| None),
        projects: use_signal(|| strings_from(&init["projects"])),
        project: use_signal(|| None),
        convs: use_signal(|| convs_from(&init["convs"])),
        active: use_signal(|| chat_scene.then(|| "c1".to_string())),
        title: use_signal(|| if chat_scene { "Janela principal em Dioxus".to_string() } else { String::new() }),
        msgs: use_signal(|| if scene == "chat-agente" { sample_agent() } else if scene == "chat-vault" { sample_vault() } else if chat_scene { sample_chat() } else { vec![] }),
        busy: use_signal(|| false),
        turn: use_signal(|| None),
        live: use_signal(String::new),
        live_tools: use_signal(Vec::new),
        attachments: use_signal(Vec::new),
        attaching: use_signal(|| false),
        draft: use_signal(String::new),
        cfg_open: use_signal(|| scene == "configuracoes"),
        cfg_page: use_signal(|| None),
        ex: Extras::new(&scene),
    };
    if scene.starts_with("face-") && FACE_HUD.peek().is_none() {
        *FACE_HUD.write() = Some(sample_frame(Some(if scene == "face-error" { 0.31 } else if scene == "face-success" { 0.97 } else { 0.624 }), false));
    }
    use_hook(|| crate::ilha::init(init));
    crate::ilha::use_focus_report(ctx.link());
    let ov = layers::use_ov(&scene);
    layers::use_dictation_watch(ctx, ov);
    // F17.04: fora da tomada o modo Automático corta os efeitos. A leitura roda numa thread à parte, porque o
    // sistema pode demorar a responder, e só troca a classe quando o estado muda.
    let mut bateria = use_signal(|| false);
    use_future(move || async move {
        loop {
            let (tx, rx) = futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::efeitos::na_bateria());
            });
            let agora = rx.await.unwrap_or(false);
            if *bateria.peek() != agora {
                bateria.set(agora);
            }
            tokio::time::sleep(crate::efeitos::LEITURA).await;
        }
    });
    use_future(move || async move {
        let mut rx = crate::link::events();
        let mut last_live = tokio::time::Instant::now();
        while let Some(v) = rx.recv().await {
            if v["ev"] == "acao" {
                layers::on_action(ctx, ov, v["nome"].as_str().unwrap_or(""));
            } else if v["ev"] == "presenca" {
                layers::on_presence(&v);
            } else if v["ev"] == "chat_tool" {
                on_tool(ctx, &v);
            } else if v["ev"] == "chat_delta" && of_turn(ctx, &v) {
                // Resposta em fluxo, só do turno em andamento desta janela. Os pedaços que chegam em até
                // LIVE_EVERY desde o último redesenho entram juntos: cada redesenho refaz o layout e a pintura
                // da conversa no WebView, e o modelo manda centenas de pedaços por segundo. O primeiro pedaço
                // depois de uma pausa aparece na hora.
                let mut chunk = v["text"].as_str().unwrap_or("").to_string();
                let mut next = None;
                let until = last_live + LIVE_EVERY;
                loop {
                    match tokio::time::timeout_at(until, rx.recv()).await {
                        Ok(Some(v)) if v["ev"] == "chat_delta" => {
                            if of_turn(ctx, &v) {
                                chunk.push_str(v["text"].as_str().unwrap_or(""));
                            }
                        }
                        Ok(Some(v)) => {
                            next = Some(v);
                            break;
                        }
                        Ok(None) | Err(_) => break,
                    }
                }
                last_live = tokio::time::Instant::now();
                // a resposta inteira pode ter chegado durante a espera: aí o pedaço já está nela
                if *ctx.busy.peek() {
                    let mut live = ctx.live;
                    live.write().push_str(&chunk);
                    scroll_live();
                }
                if let Some(v) = next {
                    if v["ev"] == "acao" {
                        layers::on_action(ctx, ov, v["nome"].as_str().unwrap_or(""));
                    } else if v["ev"] == "chat_tool" {
                        on_tool(ctx, &v);
                    } else if v["ev"] == "presenca" {
                        layers::on_presence(&v);
                    }
                }
            }
        }
    });
    let close_link = ctx.link();
    let w = window.clone();
    let screen = *ctx.screen.read();
    let version = env!("CARGO_PKG_VERSION").to_string();
    let look = ctx.look.read().class();
    let fx = { let l = ctx.look.read(); crate::efeitos::classes(l.fx, l.glow, *bateria.read()) };
    rsx! {
        div { class: "app {look} {fx} {fundo.class()}", tabindex: "0",
            onkeydown: move |e| {
                if *ctx.screen.peek() == Screen::Main && layers::on_key(ctx, ov, &e) {
                    return;
                }
                if e.key() == Key::Escape && ctx.ex.escape() {
                }
            },
            TitleBar { title: "Orion".to_string(), version, maximizable: true, on_close: move |_| { close_link.notify("fechar", Value::Null); w.close(); } }
            div { class: "root",
                Island { ctx }
                crate::overlays::Overlays { link: ctx.link(), en: ctx.en }
                match screen {
                    Screen::Login => rsx! { Login { ctx } },
                    Screen::Main => rsx! { MainView { ctx, ov } },
                }
            }
            if screen == Screen::Main { layers::Layers { ctx, ov } }
            if *abertura.read() { crate::splash::Splash { hold: segura } }
        }
    }
}

/// Passo de um agente de código no turno em andamento: entra na lista ao vivo ou atualiza a linha dele.
fn on_tool(ctx: Ctx, v: &Value) {
    if !of_turn(ctx, v) || !*ctx.busy.peek() {
        return;
    }
    let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let step = (t("id"), t("name"), t("detail"));
    let mut tools = ctx.live_tools;
    {
        let mut list = tools.write();
        match list.iter_mut().find(|x| x.0 == step.0) {
            Some(x) => *x = step,
            None => list.push(step),
        }
        // só o fim da lista aparece durante o turno; a resposta traz tudo
        let extra = list.len().saturating_sub(LIVE_STEPS);
        list.drain(..extra);
    }
    scroll_live();
}

/// Passos do agente de código à vista durante o turno.
const LIVE_STEPS: usize = 5;

/// O pedaço de resposta é do turno em andamento? (A ilha e a página Aprovações também geram pedaços.)
/// De quebra guarda o id real, que chega junto quando a conversa é nova.
fn of_turn(ctx: Ctx, v: &Value) -> bool {
    let mut turn = ctx.turn;
    let conv = v["conv"].as_str().unwrap_or("");
    let known = match turn.peek().as_ref() {
        Some(t) if t.id == conv => t.real.is_some(),
        _ => return false,
    };
    if let (false, Some(real)) = (known, v["real"].as_str().filter(|r| !r.is_empty())) {
        if let Some(t) = turn.write().as_mut() {
            t.real = Some(real.to_string());
        }
    }
    true
}

/// Conversa de exemplo com um agente de código (`--screen=chat-agente`).
fn sample_agent() -> Vec<Message> {
    let reply = |v: Value| Message::from_reply(&v, "");
    vec![
        Message::user("O teste do parser falha com arquivo vazio. Corrige?"),
        reply(json!({"text":"O `parse` lê a primeira linha sem conferir se ela existe. Vou devolver uma lista vazia nesse caso.","model":"agente:claude",
            "tools":[{"name":"Abrir","detail":"Claude Code em C:\\Projetos\\leitor"},{"name":"Buscar","detail":"fn parse"},{"name":"Ler","detail":"src/parser.rs"},{"name":"Editar","detail":"src/parser.rs"}],
            "approval":{"id":"ap-1","title":"","detail":"","code":{"agent":"Claude Code","kind":"edit","target":"C:\\Projetos\\leitor\\src\\parser.rs","truncated":false,
                "full":"*** src/parser.rs\n@@ -12,5 +12,7 @@\n pub fn parse(text: &str) -> Vec<Row> {\n-    let head = text.lines().next().unwrap();\n+    let Some(head) = text.lines().next() else {\n+        return vec![];\n+    };\n     let cols = head.split(',').count();\n     text.lines().skip(1).map(|l| row(l, cols)).collect()\n"}}})),
    ]
}

/// Plano de reorganização do vault esperando aprovação (`--screen=chat-vault`, F06.25).
fn sample_vault() -> Vec<Message> {
    let reply = |v: Value| Message::from_reply(&v, "");
    vec![
        Message::user("Arruma a Inbox do vault: o que é do Orion vai para Projetos e as imagens para Anexos."),
        reply(json!({"text":"Separei 4 arquivos da `00 Inbox`. Os nomes não mudam, então os links das notas continuam valendo. Nada foi movido ainda.","model":"Claude Opus 5.5",
            "tools":[{"name":"Listar arquivos","detail":"00 Inbox"},{"name":"Propor reorganização vault","detail":"4 arquivos · 1,3 MB"}],
            "approval":{"id":"ap-1","title":"","detail":"","code":{"agent":"Orion","kind":"vault","target":"4 arquivos · 1,3 MB","truncated":false,
                "full":"00 Inbox/Orion F28 modo ao vivo.md → 01 Projetos/Orion/Orion F28 modo ao vivo.md  (6,2 KB)\n00 Inbox/Orion roadmap pós-V1.md → 01 Projetos/Orion/Orion roadmap pós-V1.md  (11,8 KB)\n00 Inbox/print ilha.png → Anexos/print ilha.png  (842,1 KB)\n00 Inbox/esfera.png → Anexos/esfera.png  (468,0 KB)"}}})),
    ]
}

/// Conversa de exemplo da prévia (`--screen=chat`).
fn sample_chat() -> Vec<Message> {
    vec![
        Message::user("Migra a janela principal para Dioxus e coloca o Face ID na ilha."),
        Message {
            role: Role::Assistant,
            text: "Li o estado do app. A **janela principal** ainda é iced; só o instalador, o primeiro uso e as Configurações estão em Dioxus. Vou começar pela ilha e pela entrada.".into(),
            tools: vec![
                crate::model::Tool { name: "Ler arquivo".into(), detail: "crates/orion-app/src/island.rs".into(), done: true },
                crate::model::Tool { name: "Buscar no vault".into(), detail: "“decisões da interface”".into(), done: true },
            ],
            approval: Some(crate::model::Approval { id: "ap-1".into(), title: "Criar o crate orion-main".into(), detail: "Orion_Rust/crates/orion-main/".into(), decision: None, review: None, code: None }),
            private: None,
            model: "Claude Opus 5.5".into(),
            apps: vec![],
        },
        Message::user("Como está o tempo em Marília hoje?"),
        Message {
            role: Role::Assistant,
            text: "O servidor de clima mostrou o painel abaixo.".into(),
            tools: vec![crate::model::Tool { name: "Previsão do tempo".into(), detail: "Concluída".into(), done: true }],
            approval: None,
            private: None,
            model: "Claude Opus 5.5".into(),
            apps: vec![crate::link::PREVIEW_APP.into()],
        },
    ]
}

#[component]
fn Island(ctx: Ctx) -> Element {
    let en = ctx.en;
    // com a ilha de desktop aberta, a verificação vai para ela (crate::ilha); aqui fica só o HUD da câmera
    let sent = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<Option<(Phase, String, String)>>)));
    use_effect(move || {
        let st = ctx.face.read().clone();
        let login = *ctx.screen.read() == Screen::Login;
        let who = ctx.user.read().clone();
        if !crate::ilha::active() {
            return;
        }
        let view = crate::ilha::face_view(&st, login, ctx.face_available, &who, en);
        if sent.borrow().as_ref() != Some(&view) {
            crate::ilha::report_face(&ctx.link.peek(), view.as_ref());
            *sent.borrow_mut() = Some(view);
        }
    });
    let desk = crate::ilha::active();
    let st = ctx.face.read().clone();
    // No login a ilha mostra o Face ID (se cadastrado); no resto só aparece durante uma leitura.
    let visible = *ctx.screen.read() == Screen::Login && ctx.face_available || st.phase != Phase::Standby;
    if !visible {
        return rsx! {};
    }
    let class = format!("island {}", st.phase.class());
    let who = ctx.user.read().clone();
    let (label, sub) = st.texts(&who, en);
    let glyph = match st.phase {
        Phase::Success => "check",
        Phase::Error => "x",
        _ => "face",
    };
    let phase = st.phase;
    // HUD da câmera logo abaixo da ilha enquanto o rosto é lido (e no brilho de sucesso)
    let hud = FACE_HUD.read().clone().filter(|_| phase != Phase::Standby);
    let tone = match phase {
        Phase::Success => Tone::Ok,
        Phase::Error => Tone::Danger,
        _ => Tone::Acc,
    };
    let tag = (phase == Phase::Success && !who.is_empty()).then(|| format!("[{}]", who.to_uppercase()));
    if desk {
        return rsx! {
            if let Some(frame) = hud {
                div { class: "mhud", Hud { telemetry: face_telemetry(&frame, tone), frame, tone, tag, width: 360.0 } }
            }
        };
    }
    let touch = move || match phase {
        Phase::Standby => face_start(ctx),
        Phase::Reading => face_cancel(ctx),
        _ => {}
    };
    rsx! {
        if let Some(frame) = hud {
            div { class: "mhud", Hud { telemetry: face_telemetry(&frame, tone), frame, tone, tag, width: 360.0 } }
        }
        div { class: "{class}", role: "button", tabindex: "0", aria_label: "Face ID. {label}",
            onclick: move |_| touch(),
            onkeydown: move |e| if matches!(e.key(), Key::Enter) || e.key() == Key::Character(" ".into()) { e.prevent_default(); touch(); },
            div { class: "glyph",
                if phase == Phase::Reading {
                    svg { class: "ring", view_box: "0 0 40 40", circle { cx: "20", cy: "20", r: "17" } }
                }
                {icon(glyph)}
            }
            div { class: "txt", key: "{label}{sub}",
                b { "{label}" }
                if !sub.is_empty() { small { "{sub}" } }
            }
        }
    }
}

#[component]
fn Login(ctx: Ctx) -> Element {
    let en = ctx.en;
    let (mut password, mut user) = (ctx.password, ctx.user);
    let err = ctx.login_err.read().clone();
    let busy = *ctx.login_busy.read();
    let face_on = ctx.face_available;
    let code = ctx.challenge.read().is_some();
    rsx! {
        div { class: "login",
            div { class: "lp", aria_hidden: "true",
                SkyPane { by: tr(en, "por", "by"), counter: format!("v{}", env!("CARGO_PKG_VERSION")), star: String::new() }
            }
            div { class: "rp",
                div { class: "card",
                    span { class: "lgd", dangerous_inner_html: PONTOS }
                    h1 { if code { {tr(en, "Confirme sua identidade", "Confirm it's you")} } else { {tr(en, "Bem-vindo de volta", "Welcome back")} } }
                    if !code {
                        div { class: "fld",
                            label { class: "label", {tr(en, "Usuário", "User")} }
                            input { class: "inp", value: "{user}", oninput: move |e| user.set(e.value()), autocomplete: "off" }
                        }
                    }
                    div { class: "fld",
                        label { class: "label", if code { {tr(en, "Código do Telegram", "Telegram code")} } else { {tr(en, "Senha", "Password")} } }
                        input { class: "inp", r#type: if code { "text" } else { "password" }, value: "{password}", autofocus: true,
                            oninput: move |e| password.set(e.value()),
                            onkeydown: move |e| if e.key() == Key::Enter { sign_in(ctx) } }
                    }
                    div { class: if err.is_empty() { "msg" } else { "msg bad" }, "{err}" }
                    div { class: "acts",
                        button { class: "btn primary", disabled: busy, onclick: move |_| sign_in(ctx),
                            if busy { {tr(en, "Entrando…", "Signing in…")} } else { {tr(en, "Entrar", "Sign in")} }
                            {icon("chevR")}
                        }
                        if code {
                            button { class: "btn ghost", onclick: move |_| cancel_code(ctx), {tr(en, "Voltar", "Back")} }
                        } else if face_on {
                            button { class: "btn ghost", onclick: move |_| face_start(ctx), {icon("face")} {tr(en, "Face ID", "Face ID")} }
                        }
                    }
                }
                p { class: "cap", {tr(en, "Tudo fica neste computador", "Everything stays on this computer")} }
            }
        }
    }
}

const PONTOS: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="5" cy="14" r="2" fill="#eef2ff"/><circle cx="11" cy="16.5" r="2.4" fill="#eef2ff"/><circle cx="18" cy="19" r="2" fill="#eef2ff"/></svg>"##;

#[component]
fn MainView(ctx: Ctx, ov: layers::Ov) -> Element {
    let page = ctx.page.read().clone();
    rsx! {
        // a barra lateral fica sempre aberta (pedido do Antônio, 12/12/2026): sem botão nem atalho de recolher
        div { class: "main",
            Sidebar { ctx, ov }
            div { class: "content",
                match page {
                    Page::Home => rsx! { Fundo { Home { ctx, ov } } },
                    Page::Memory => rsx! { Fundo { MemoryPage { ctx } } },
                    Page::Chat => rsx! { div { class: "chatrow", Chat { ctx, ov } Panel { ex: ctx.ex, link: ctx.link(), en: ctx.en, active: ctx.active } } },
                    Page::Approvals => rsx! { Approvals { link: ctx.link(), en: ctx.en, on_open_conv: move |(id, name): (String, String)| open_conv(ctx, id, name) } },
                    Page::Projects => rsx! { Projects { link: ctx.link(), en: ctx.en, on_open: move |name: String| open_project(ctx, name) } },
                    Page::Routines => rsx! { Routines { link: ctx.link(), en: ctx.en } },
                    Page::Nuvem => rsx! { SegundoPlano { link: ctx.link, en: ctx.en, on_pedir: move |t: String| ask_in_new_chat(ctx, t) } },
                    Page::Automelhoria => rsx! { Automelhoria { link: ctx.link, en: ctx.en } },
                    Page::Estudo => rsx! { Estudo { link: ctx.link, en: ctx.en } },
                    Page::Conhecimento => rsx! { Conhecimento { link: ctx.link, en: ctx.en, on_grafo: move |()| { let mut p = ctx.page; p.set(Page::Memory); } } },
                    Page::Arquivadas => rsx! { Arquivadas { link: ctx.link, en: ctx.en, on_desarquivar: move |()| refresh_convs(ctx) } },
                    Page::Maestro => rsx! { Maestro { link: ctx.link, en: ctx.en } },
                    Page::Vida => rsx! { Vida { link: ctx.link, en: ctx.en } },
                    Page::Web => rsx! { Web { link: ctx.link, en: ctx.en } },
                }
            }
            if *ctx.cfg_open.read() { SettingsHost { ctx } }
            Host { ex: ctx.ex, link: ctx.link(), active: ctx.active }
            Editor { ex: ctx.ex, link: ctx.link(), en: ctx.en }
            VaultConflict { ex: ctx.ex, link: ctx.link(), en: ctx.en }
            AccountMenu { ex: ctx.ex, en: ctx.en, name: ctx.user.read().clone(), on_settings: move |p: Option<&'static str>| open_settings(ctx, p), on_logout: move |()| logout(ctx) }
        }
    }
}

#[component]
fn Sidebar(ctx: Ctx, ov: layers::Ov) -> Element {
    let en = ctx.en;
    let page_now = ctx.page.read().clone();
    let active = ctx.active.read().clone();
    let projects = ctx.projects.read().clone();
    let convs = ctx.convs.read().clone();
    let groups = group_recents(&convs);
    let user = ctx.user.read().clone();
    let initial = user.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "O".into());
    let avatar = ctx.avatar.read().clone();
    let name = if user.is_empty() { tr(en, "Conta", "Account").to_string() } else { user };
    let mut page = ctx.page;
    let mut more = use_signal(|| false);
    let in_more = matches!(page_now, Page::Approvals | Page::Projects | Page::Routines | Page::Nuvem | Page::Automelhoria | Page::Estudo | Page::Conhecimento | Page::Arquivadas | Page::Vida | Page::Web);
    let more_open = *more.read() || in_more;
    rsx! {
        aside { class: "side",
            nav { class: "nav",
                button { class: if page_now == Page::Home && active.is_none() { "item on" } else { "item" }, onclick: move |_| new_chat(ctx), {icon("plus")} span { {tr(en, "Nova conversa", "New chat")} } }
                button { class: if page_now == Page::Memory { "item on" } else { "item" }, onclick: move |_| page.set(Page::Memory), {icon("graph")} span { {tr(en, "Memória", "Memory")} } }
                button { class: if page_now == Page::Maestro { "item on" } else { "item" }, onclick: move |_| page.set(Page::Maestro), {icon("bolt")} span { "Maestro" } }
                // o resto fica em "Mais", que abre sozinho quando a página atual está lá dentro
                button { class: if more_open { "item more open" } else { "item more" }, aria_expanded: if more_open { "true" } else { "false" },
                    onclick: move |_| { let m = *more.peek(); more.set(!m); }, {icon("chevR")} span { {tr(en, "Mais", "More")} } }
                // sempre montada: abre e fecha deslizando; fechada, some do Tab (visibility no CSS)
                div { class: if more_open { "more-wrap open" } else { "more-wrap" }, aria_hidden: if more_open { "false" } else { "true" },
                    div { class: "more-list",
                        button { class: "item", onclick: move |_| layers::toggle_palette(ov), {icon("search")} span { {tr(en, "Buscar", "Search")} } kbd { class: "ov-kbd", "Ctrl K" } }
                        button { class: if page_now == Page::Approvals { "item on" } else { "item" }, onclick: move |_| page.set(Page::Approvals), {icon("shield")} span { {tr(en, "Aprovações", "Approvals")} } }
                        button { class: if page_now == Page::Projects { "item on" } else { "item" }, onclick: move |_| page.set(Page::Projects), {icon("folder")} span { {tr(en, "Projetos", "Projects")} } }
                        button { class: if page_now == Page::Routines { "item on" } else { "item" }, onclick: move |_| page.set(Page::Routines), {icon("clock")} span { {tr(en, "Rotinas", "Routines")} } }
                        button { class: if page_now == Page::Nuvem { "item on" } else { "item" }, onclick: move |_| page.set(Page::Nuvem), {icon("cloud")} span { {tr(en, "Segundo plano", "Background")} } }
                        button { class: if page_now == Page::Vida { "item on" } else { "item" }, onclick: move |_| page.set(Page::Vida), {icon("leaf")} span { {tr(en, "Vida", "Life")} } }
                        button { class: if page_now == Page::Web { "item on" } else { "item" }, onclick: move |_| page.set(Page::Web), {icon("globe")} span { "Web" } }
                        button { class: if page_now == Page::Automelhoria { "item on" } else { "item" }, onclick: move |_| page.set(Page::Automelhoria), {icon("spark")} span { {tr(en, "Automelhoria", "Self-improvement")} } }
                        button { class: if page_now == Page::Estudo { "item on" } else { "item" }, onclick: move |_| page.set(Page::Estudo), {icon("cards")} span { {tr(en, "Estudo", "Study")} } }
                        button { class: if page_now == Page::Conhecimento { "item on" } else { "item" }, onclick: move |_| page.set(Page::Conhecimento), {icon("book")} span { {tr(en, "Conhecimento", "Knowledge")} } }
                        button { class: if page_now == Page::Arquivadas { "item on" } else { "item" }, onclick: move |_| page.set(Page::Arquivadas), {icon("archive")} span { {tr(en, "Arquivadas", "Archived")} } }
                    }
                }
            }
            div { class: "lists",
                if !projects.is_empty() {
                    div { class: "head", {tr(en, "Projetos", "Projects")} }
                    for p in projects.iter() {
                        {
                            let name = p.clone();
                            let on = ctx.project.read().as_deref() == Some(p.as_str());
                            rsx! { button { class: if on { "item on" } else { "item" }, key: "{p}", title: tr(en, "Nova conversa neste projeto", "New chat in this project"),
                                onclick: move |_| open_project(ctx, name.clone()), {icon("folder")} span { "{p}" } } }
                        }
                    }
                }
                div { class: "head", {tr(en, "Recentes", "Recent")} }
                if convs.is_empty() {
                    p { class: "none", {tr(en, "Nenhuma conversa ainda. Comece uma nova.", "No chats yet. Start a new one.")} }
                }
                for (day, list) in groups {
                    div { class: "day", key: "{day}", {day_label(en, day)} }
                    for c in list {
                        {
                            let (id, title) = (c.id.clone(), c.title.clone());
                            let on = active.as_deref() == Some(c.id.as_str());
                            let pinned = c.pinned;
                            rsx! { button { class: if on { "item conv on" } else { "item conv" }, key: "{c.id}", onclick: move |_| open_conv(ctx, id.clone(), title.clone()),
                                span { {conv_title(en, &c.title)} }
                                if pinned { i { class: "pin-mark", title: tr(en, "Fixada", "Pinned"), {crate::lista::ic("pin")} } } } }
                        }
                    }
                }
            }
            div { class: "side-foot",
                button { class: "me", onclick: move |_| ctx.ex.toggle_menu(extras::Menu::Account), if avatar.is_empty() { span { class: "av", "{initial}" } } else { img { class: "av", src: "{avatar}", alt: "" } } span { class: "nm", "{name}" } }
                button { class: "icon-btn", aria_label: tr(en, "Configurações", "Settings"), title: tr(en, "Configurações (Ctrl ,)", "Settings (Ctrl ,)"),
                    onclick: move |_| open_settings(ctx, None), {icon("tune")} }
            }
        }
    }
}

/// Título da conversa no idioma da janela (sem título, o núcleo manda o aviso em português).
pub(crate) fn conv_title(en: bool, title: &str) -> String {
    match title {
        "" | "Sem título" | "Conversa sem título" => tr(en, "Conversa sem título", "Untitled chat").to_string(),
        t => t.to_string(),
    }
}

pub(crate) fn day_label(en: bool, day: &str) -> String {
    match (day, en) {
        ("Fixadas", true) => "Pinned",
        ("Hoje", true) => "Today",
        ("Ontem", true) => "Yesterday",
        ("7 dias", true) => "7 days",
        ("Mais antigos", true) => "Older",
        _ => day,
    }
    .to_string()
}

#[component]
fn Home(ctx: Ctx, ov: layers::Ov) -> Element {
    let hour = {
        use chrono::Timelike;
        chrono::Local::now().hour()
    };
    let mut page = ctx.page;
    let projects = ctx.projects.read().clone();
    let current = ctx.project.read().clone().unwrap_or_default();
    let anexos: Vec<String> = ctx.attachments.read().iter().map(|a| a.name.clone()).collect();
    let ditando = layers::listening(ov);
    // F15.09: briefing em áudio (estado lido do núcleo; gerar e ouvir esperam a resposta)
    let mut brief_rev = use_signal(|| 0u32);
    let mut brief_local = use_signal(String::new);
    let mut brief_erro = use_signal(String::new);
    let brief = use_resource(move || {
        let _ = brief_rev();
        let link = ctx.link();
        async move { link.call("briefing_audio", Value::Null).await.ok() }
    });
    let cartao = brief.read().clone().flatten().and_then(|v| cartao_briefing(ctx.en, &v, &brief_local.read(), &brief_erro.read()));
    let acao_briefing = move |a: String| {
        let link = ctx.link();
        brief_erro.set(String::new());
        match a.as_str() {
            "parar" => {
                spawn(async move {
                    let _ = link.call("briefing_audio_parar", Value::Null).await;
                });
            }
            "gerar" | "ouvir" => {
                brief_local.set(a.clone());
                spawn(async move {
                    let op = if a == "gerar" { "briefing_audio_gerar" } else { "briefing_audio_ouvir" };
                    if let Err(e) = link.call(op, Value::Null).await {
                        brief_erro.set(e);
                    }
                    brief_local.set(String::new());
                    let n = *brief_rev.peek() + 1;
                    brief_rev.set(n);
                });
            }
            _ => {}
        }
    };
    rsx! {
        Inicio {
            en: ctx.en,
            briefing_audio: cartao,
            on_briefing_audio: acao_briefing,
            nome: ctx.name.read().clone(),
            hora: hour,
            projetos: projects,
            projeto_atual: current,
            texto: Some(ctx.draft),
            anexos,
            ditando,
            // ocupado, o texto volta ao campo em vez de se perder
            on_enviar: move |t: String| { let mut d = ctx.draft; if free(ctx) { send_text(ctx, t) } else { d.set(t) } },
            on_atalho: move |t: String| send_text(ctx, t),
            on_abrir_projeto: move |p: String| open_project(ctx, p),
            on_projeto: move |p: String| { let mut sel = ctx.project; sel.set(Some(p).filter(|p| !p.is_empty())); },
            on_anexar: move |()| attach(ctx),
            on_ditar: move |()| layers::record(ctx, ov, !layers::listening(ov)),
            on_voz: move |()| layers::live_voice(ctx),
            on_memoria: move |_| page.set(Page::Memory),
            seletor_modelo: rsx! { ModelChip { ex: ctx.ex, en: ctx.en } },
        }
    }
}

/// F15.09: texto do cartão do briefing em áudio a partir de `/briefing/audio`. Some com o recurso
/// desligado e nada gerado; `local` é a ação em andamento nesta janela (`gerar` ou `ouvir`).
fn cartao_briefing(en: bool, v: &Value, local: &str, erro: &str) -> Option<CartaoBriefing> {
    let ultimo = v["ultimo"].as_object();
    if !v["ligado"].as_bool().unwrap_or(false) && ultimo.is_none() {
        return None;
    }
    let hoje = v["hoje"].as_bool().unwrap_or(false);
    let segundos = ultimo.and_then(|u| u["segundos"].as_f64()).unwrap_or(0.0);
    let dur = if segundos < 60.0 { format!("{} s", segundos.round().max(1.0)) } else { format!("{} min", (segundos / 60.0).round()) };
    let titulo = tr(en, "Briefing de hoje", "Today's briefing").to_string();
    let narrado = tr(en, "narrado no seu computador", "narrated on your computer");
    let mut c = CartaoBriefing { titulo, ..Default::default() };
    if local == "gerar" || v["gerando"].as_bool().unwrap_or(false) {
        c.detalhe = tr(en, "Gerando o episódio…", "Making the episode…").into();
        c.acao = "gerar".into();
        c.botao = tr(en, "Gerando", "Making").into();
        c.ocupado = true;
    } else if local == "ouvir" || v["tocando"].as_bool().unwrap_or(false) {
        c.detalhe = format!("{} · {dur}", tr(en, "Tocando", "Playing"));
        c.acao = "parar".into();
        c.botao = tr(en, "Parar", "Stop").into();
    } else if hoje {
        if v["ouvir_aqui"].as_bool().unwrap_or(false) {
            c.detalhe = format!("{dur} · {narrado}");
            c.acao = "ouvir".into();
            c.botao = tr(en, "Ouvir", "Listen").into();
        } else {
            c.detalhe = format!("{dur} · {}", tr(en, "arquivo na pasta briefings", "file in the briefings folder"));
        }
    } else {
        let antes = ultimo.and_then(|u| u["data"].as_str()).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        c.detalhe = match antes {
            Some(d) => format!("{} {}", tr(en, "Ainda não gerado. O último é de", "Not made yet. The last one is from"), d.format("%d/%m")),
            None => tr(en, "Ainda não gerado hoje", "Not made yet today").into(),
        };
        c.acao = "gerar".into();
        c.botao = tr(en, "Gerar agora", "Make it now").into();
    }
    if !erro.is_empty() {
        c.detalhe = erro.to_string();
    }
    Some(c)
}

/// Memória: o grafo do vault que o núcleo indexou (pasta escolhida nas Configurações). Só a prévia usa o
/// snapshot de exemplo embutido no `orion-inicio`.
#[component]
fn MemoryPage(ctx: Ctx) -> Element {
    let en = ctx.en;
    let link = ctx.link();
    let preview = link.is_preview();
    let data = use_resource(move || {
        let link = link.clone();
        async move {
            if link.is_preview() {
                return Ok(None);
            }
            link.call("grafo", Value::Null).await.map(|v| (v["n"].as_array().is_some_and(|n| !n.is_empty())).then(|| v.to_string()))
        }
    });
    let on_abrir = move |path: String| extras::open_note(ctx.ex, ctx.link(), path);
    let state = data.read().clone();
    match state {
        _ if preview => rsx! { Memoria { en, on_abrir_nota: on_abrir } },
        Some(Ok(Some(vault))) => rsx! { Memoria { en, vault: Some(vault), lidas: Vec::<String>::new(), on_abrir_nota: on_abrir } },
        Some(Ok(None)) => rsx! { div { class: "mem-wait", p { {tr(en, "Nenhuma nota indexada no vault ainda.", "No notes indexed in the vault yet.")} } small { {tr(en, "Confira a pasta do vault nas Configurações.", "Check the vault folder in Settings.")} } } },
        Some(Err(e)) => rsx! { div { class: "mem-wait", p { {tr(en, "Não consegui carregar o grafo do vault.", "I couldn't load the vault graph.")} } small { "{e}" } } },
        _ => rsx! { div { class: "mem-wait load", p { {tr(en, "Lendo o vault…", "Reading the vault…")} } } },
    }
}

/// Nome do botão do compositor: enviar, ou parar enquanto a resposta vem.
fn go_label(en: bool, busy: bool) -> &'static str {
    if busy {
        tr(en, "Parar a resposta", "Stop the reply")
    } else {
        tr(en, "Enviar", "Send")
    }
}

#[component]
fn Composer(ctx: Ctx, ov: layers::Ov) -> Element {
    let en = ctx.en;
    let mut draft = ctx.draft;
    let busy = busy_here(ctx);
    let empty = sendable(&draft.read()).is_none();
    let value = draft.read().clone();
    let files = ctx.attachments.read().clone();
    let attaching = *ctx.attaching.read();
    let ditando = layers::listening(ov);
    rsx! {
        if !files.is_empty() {
            div { class: "chips",
                for (i, f) in files.iter().enumerate() {
                    span { class: "chip", key: "{f.id}", title: "{f.kind}",
                        "{f.name}"
                        button { class: "chip-x", aria_label: tr(en, "Tirar anexo", "Remove attachment"), onclick: move |_| { let mut a = ctx.attachments; a.write().remove(i); }, {icon("x")} }
                    }
                }
            }
        }
        div { class: "cmp",
            // borda-luz enquanto o Orion responde (orion-ui/assets/stackyard.css)
            if busy { span { class: "sy-beam", aria_hidden: "true", i {} } }
            button { class: "att", disabled: busy || attaching || files.len() >= 8, aria_label: tr(en, "Anexar arquivo", "Attach file"), title: tr(en, "Anexar arquivo", "Attach file"),
                onclick: move |_| attach(ctx), {icon("plus")} }
            textarea { class: "ta", rows: "1", value: "{value}", placeholder: tr(en, "Pergunte ou peça algo ao Orion", "Ask Orion anything"),
                oninput: move |e| draft.set(e.value()),
                onkeydown: move |e| if e.key() == Key::Enter && !e.modifiers().shift() { e.prevent_default(); send(ctx); } }
            button { class: if ditando { "att on" } else { "att" }, disabled: layers::transcribing(ov), aria_label: layers::mic_title(en, ov), title: layers::mic_title(en, ov),
                onclick: move |_| layers::record(ctx, ov, !layers::listening(ov)), {icon("mic")} }
            button { class: "att", aria_label: tr(en, "Conversa por voz", "Voice chat"), title: tr(en, "Conversa por voz", "Voice chat"),
                onclick: move |_| layers::live_voice(ctx), {icon("wave")} }
            button { class: if busy { "go stop" } else { "go" }, disabled: empty && !busy, title: go_label(en, busy), aria_label: go_label(en, busy),
                onclick: move |_| if busy { stop(ctx) } else { send(ctx) }, {icon(if busy { "stop" } else { "send" })} }
        }
    }
}

#[component]
fn Chat(ctx: Ctx, ov: layers::Ov) -> Element {
    let en = ctx.en;
    let busy = busy_here(ctx);
    let msgs = ctx.msgs.read();
    rsx! {
        div { class: "chat",
            ChatHead { ex: ctx.ex, link: ctx.link(), en, convs: ctx.convs, active: ctx.active, title: ctx.title, on_home: move |()| new_chat(ctx) }
            div { class: "msgs", id: "msgs",
                div { class: "col",
                    for (i, m) in msgs.iter().enumerate() {
                        Bubble { key: "{i}", ctx, index: i, m: m.clone() }
                    }
                    if busy { LiveReply { ctx } }
                    if busy { div { class: "typing", i {} i {} i {} } }
                }
            }
            div { class: "dock",
                Composer { ctx, ov }
                ModelChip { ex: ctx.ex, en }
                div { class: "fine", {tr(en, "O Orion pode errar. Confira o que for importante.", "Orion can be wrong. Check anything important.")} }
            }
        }
    }
}

/// Resposta chegando em fluxo. Fica num componente à parte para que cada pedaço de texto redesenhe só ela,
/// não a conversa inteira.
#[component]
fn LiveReply(ctx: Ctx) -> Element {
    // movimento reduzido: sem texto em tempo real, só os pontos até a resposta chegar inteira
    if ctx.look.read().reduced() {
        return rsx! {};
    }
    let text = ctx.live.read().clone();
    let tools = ctx.live_tools.read().clone();
    if text.is_empty() && tools.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "mrow bot live",
            if !text.is_empty() { div { class: "txt md", crate::chatmd::ChatMd { text, en: ctx.en } } }
            if !tools.is_empty() {
                div { class: "tl",
                    for (id, name, detail) in tools {
                        div { class: "tool", key: "{id}",
                            i { class: "dot" }
                            span { class: "tn", "{name}" }
                            span { class: "td", "{detail}" }
                        }
                    }
                }
            }
        }
    }
}

/// Cor da linha no cartão do agente de código: só a edição tem linhas de diff.
fn diff_class(kind: &str, line: &str) -> &'static str {
    match line.as_bytes().first() {
        Some(b'+') if kind != "command" => "l add",
        Some(b'-') if kind != "command" => "l del",
        _ => "l",
    }
}

/// Refaz o turno a partir do pedido `index`: com texto novo é editar; com o mesmo texto é regenerar.
/// O núcleo guarda a versão antiga como substituída; aqui some tudo do pedido em diante.
fn resend(ctx: Ctx, index: usize, text: String) {
    let mut msgs = ctx.msgs;
    let text = text.trim().to_string();
    if text.is_empty() || !free(ctx) {
        return;
    }
    // o que o agente já mudou nos arquivos não volta ao refazer o pedido
    if crate::model::code_agent(&ctx.ex.model.peek()).is_some() {
        toast(tr(ctx.en, "Com um agente de código, mande um pedido novo em vez de refazer este.", "With a coding agent, send a new request instead of redoing this one.").to_string());
        return;
    }
    let (original, ordem) = {
        let list = msgs.peek();
        let Some(m) = list.get(index).filter(|m| m.role == Role::User) else { return };
        (m.text.clone(), list[..index].iter().filter(|m| m.role == Role::User).count())
    };
    let Some(conv) = ctx.active.peek().clone() else { return };
    msgs.write().truncate(index);
    msgs.write().push(Message::user(&text));
    begin_turn(ctx, &conv);
    scroll_end();
    let (link, en) = (ctx.link(), ctx.en);
    let mut arg = json!({"conv":conv,"original":original,"ordem":ordem,"text":text});
    if let Some(a) = crate::model::assinatura(&ctx.ex.model.peek(), *ctx.ex.effort.peek()) {
        arg["assinatura"] = a;
    }
    let picked = ctx.ex.model.peek().clone();
    dioxus::core::spawn_forever(async move {
        let reply = match link.call("editar", arg).await {
            Ok(v) => {
                let mut m = reply_message(en, &v, &text);
                if m.model.is_empty() && picked != "Auto" {
                    m.model = picked.clone();
                }
                m
            }
            Err(e) => Message::error(format!("{} {e}", tr(en, "Não consegui refazer:", "I couldn't redo it:"))),
        };
        finish_turn(ctx, None, Some(reply));
    });
}

#[component]
fn Bubble(ctx: Ctx, index: usize, m: Message) -> Element {
    let en = ctx.en;
    let mut editing = use_signal(|| None::<String>);
    let busy = *ctx.busy.read();
    if m.role == Role::User {
        if let Some(draft) = editing.read().clone() {
            let mut save = move || {
                let t = editing.peek().clone();
                if let Some(t) = t {
                    editing.set(None);
                    resend(ctx, index, t);
                }
            };
            return rsx! {
                div { class: "mrow user editing",
                    div { class: "bub-edit",
                        textarea { class: "ta", initial_value: "{draft}", autofocus: true, rows: "3",
                            oninput: move |e| editing.set(Some(e.value())),
                            onkeydown: move |e| match e.key() {
                                Key::Escape => { e.stop_propagation(); editing.set(None); }
                                Key::Enter if !e.modifiers().shift() => { e.prevent_default(); save(); }
                                _ => {}
                            } }
                        div { class: "be-acts",
                            button { class: "btn quiet", onclick: move |_| editing.set(None), {tr(en, "Cancelar", "Cancel")} }
                            button { class: "btn primary sm", disabled: busy || draft.trim().is_empty(), onclick: move |_| save(), {tr(en, "Enviar", "Send")} }
                        }
                    }
                }
            };
        }
        let texto = m.text.clone();
        return rsx! {
            div { class: "mrow user",
                if !busy {
                    button { class: "icon-btn mz-sm msg-edit", title: tr(en, "Editar pedido", "Edit request"), aria_label: tr(en, "Editar pedido", "Edit request"),
                        onclick: move |_| editing.set(Some(texto.clone())), {crate::lista::ic("edit")} }
                }
                div { class: "bub", "{m.text}" }
            }
        };
    }
    let copiar = m.text.clone();
    // regenerar: o pedido logo antes desta resposta, com o mesmo texto
    let pedido = ctx.msgs.read()[..index.min(ctx.msgs.read().len())].iter().rposition(|x| x.role == Role::User);
    rsx! {
        div { class: "mrow bot",
            if !m.model.is_empty() {
                div { class: "via", title: tr(en, "Modelo que respondeu", "Model that answered"), "{m.model}" }
            }
            div { class: "txt md",
                crate::chatmd::ChatMd { text: m.text.clone(), en }
            }
            div { class: "msg-acts",
                if !m.text.is_empty() {
                    button { class: "icon-btn mz-sm msg-copy", title: tr(en, "Copiar resposta", "Copy reply"), aria_label: tr(en, "Copiar resposta", "Copy reply"),
                        onclick: move |_| { let _ = document::eval(&format!("navigator.clipboard.writeText({})", serde_json::to_string(&copiar).unwrap_or_default())); },
                        {crate::lista::ic("copy")} }
                }
                if let (Some(j), false) = (pedido, busy) {
                    button { class: "icon-btn mz-sm msg-copy", title: tr(en, "Gerar outra resposta", "Regenerate reply"), aria_label: tr(en, "Gerar outra resposta", "Regenerate reply"),
                        onclick: move |_| { let t = ctx.msgs.peek().get(j).map(|x| x.text.clone()).unwrap_or_default(); resend(ctx, j, t); },
                        {crate::lista::ic("redo")} }
                }
            }
            if !m.tools.is_empty() {
                div { class: "tl",
                    // o mesmo passo pode se repetir (um agente lê o arquivo duas vezes): a chave é a posição
                    for (i, t) in m.tools.iter().enumerate() {
                        div { class: "tool", key: "{i}",
                            i { class: if t.done { "dot" } else { "dot run" } }
                            span { class: "tn", "{t.name}" }
                            span { class: "td", "{t.detail}" }
                        }
                    }
                }
            }
            for app in m.apps.iter() {
                crate::mcp_app::McpApp { key: "{app}", link: ctx.link, en, draft: ctx.draft, id: app.clone() }
            }
            if let Some(a) = m.approval.clone() {
                div { class: "appr",
                    if let Some(c) = a.code.as_ref() {
                        div { class: "at", b { "{c.title(en)}" } small { title: "{c.target}", "{c.target}" } }
                    } else {
                        div { class: "at", b { "{a.title}" } small { "{a.detail}" } }
                    }
                    match a.decision {
                        None => rsx! {
                            div { class: "ab",
                                button { class: "btn quiet", onclick: move |_| decide(ctx, index, false), {tr(en, "Negar", "Deny")} }
                                button { class: "btn primary sm", disabled: a.code.as_ref().is_some_and(|c| c.truncated), onclick: move |_| decide(ctx, index, true), {tr(en, "Aprovar", "Approve")} }
                            }
                        },
                        Some(true) => rsx! { span { class: "res ok", {icon("check")} {tr(en, "Aprovado", "Approved")} } },
                        Some(false) => rsx! { span { class: "res no", {icon("x")} {tr(en, "Negado", "Denied")} } },
                    }
                    if let Some(c) = a.code.clone() {
                        div { class: "code-ask",
                            for (i, l) in c.full.lines().enumerate() {
                                div { key: "{i}", class: diff_class(&c.kind, l), "{l}" }
                            }
                        }
                        if c.truncated {
                            div { class: "rev-more", {tr(en, "O texto não coube inteiro aqui, então só dá para negar.", "The text didn't fit here in full, so it can only be denied.")} }
                        }
                    }
                    if let Some(r) = a.review.clone() {
                        div { class: "rev {r.verdict}",
                            div { class: "rev-h",
                                span { class: "rev-t", {tr(en, "Revisão antes do commit", "Pre-commit review")} }
                                span { class: "rev-s", "{r.summary}" }
                            }
                            for (i, it) in r.items.iter().enumerate() {
                                div { class: "rev-i {it.severity}", key: "{i}",
                                    i { class: "sev" }
                                    span { class: "rev-p", "{it.place}" }
                                    span { class: "rev-x", "{it.text}" }
                                }
                            }
                            if r.more > 0 {
                                div { class: "rev-more", {if en { format!("and {} more", r.more) } else { format!("e mais {}", r.more) }} }
                            }
                        }
                    }
                }
            }
            if let Some(p) = m.private.clone() {
                div { class: "appr",
                    div { class: "at",
                        b { {tr(en, "Só há provedores que treinam com os dados.", "Only providers that train on your data are available.")} }
                        small { {tr(en, "Este conteúdo é privado. Enviar mesmo assim?", "This content is private. Send anyway?")} }
                    }
                    match p.decision {
                        None => rsx! {
                            div { class: "ab",
                                button { class: "btn quiet", onclick: move |_| decide_private(ctx, index, false), {tr(en, "Cancelar", "Cancel")} }
                                button { class: "btn primary sm", onclick: move |_| decide_private(ctx, index, true), {tr(en, "Enviar mesmo assim", "Send anyway")} }
                            }
                        },
                        Some(true) => rsx! { span { class: "res ok", {icon("check")} {tr(en, "Enviado", "Sent")} } },
                        Some(false) => rsx! { span { class: "res no", {icon("x")} {tr(en, "Cancelado", "Cancelled")} } },
                    }
                }
            }
        }
    }
}

/// Configurações dentro da janela: a mesma página da janela própria (`orion-settings`), com os
/// pedidos dela passando pelo principal (`cfg_set` e `cfg_action`).
#[component]
fn SettingsHost(ctx: Ctx) -> Element {
    let mut open = ctx.cfg_open;
    let link = ctx.link();
    // Valores reais do núcleo: o painel só abre depois que chegam (a prévia responde nulo e usa o padrão do desenho).
    let mut values = use_signal(|| None::<Value>);
    use_future({
        let link = link.clone();
        move || {
            let link = link.clone();
            async move {
                // sem os valores reais o painel mostraria os do desenho como se fossem seus: melhor não abrir
                match crate::lista::ask(&link, "cfg_values", Value::Null).await {
                    Some(v) => values.set(Some(v)),
                    None => open.set(false),
                }
            }
        }
    });
    // Ações que mudam a própria janela (sair da conta, abrir o grafo) chegam da thread do botão por um sinal sincronizado.
    let cmd = use_signal_sync(|| None::<String>);
    use_effect(move || {
        let Some(name) = cmd.read().clone() else { return };
        let mut page = ctx.page;
        open.set(false);
        match name.as_str() {
            "logout" => reset_to_login(ctx),
            "graph.open" => page.set(Page::Memory),
            _ => {}
        }
    });
    // Aparência nova (Configurações › Geral) vale na janela na hora.
    let aparencia = use_signal_sync(|| None::<(String, usize)>);
    use_effect(move || {
        if let Some((k, pick)) = aparencia.read().clone() {
            let mut look = ctx.look;
            let novo = look.peek().with(&k, pick);
            look.set(novo);
        }
    });
    // Foto nova (Configurações › Conta) vale na barra lateral sem reabrir.
    let foto = use_signal_sync(|| None::<String>);
    use_effect(move || {
        if let Some(a) = foto.read().clone() {
            let mut av = ctx.avatar;
            av.set(a);
        }
    });
    // Resposta de `cfg_set` com algo a mostrar (falha, aviso ou valor recusado): chega da tarefa por um sinal
    // sincronizado. Falha ou valor recusado relê os valores do núcleo e refaz o painel na mesma página, para o
    // interruptor voltar ao valor real.
    let resposta = use_signal_sync(|| None::<(String, Result<Value, String>)>);
    let mut rev = use_signal(|| 0u64);
    let mut pagina = use_signal(|| ctx.cfg_page.peek().as_ref().map(|p| p.to_string()));
    let mut aviso = use_signal(|| None::<String>);
    let l_reload = link.clone();
    use_effect(move || {
        let Some((key, r)) = resposta.read().clone() else { return };
        let msg = match &r {
            Err(e) => Some(e.clone()),
            Ok(v) => v["toast"].as_str().map(str::to_string),
        };
        if let Some(m) = msg {
            aviso.set(Some(m.clone()));
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(3200)).await;
                if aviso.peek().as_deref() == Some(m.as_str()) {
                    aviso.set(None);
                }
            });
        }
        if r.is_err() || r.as_ref().is_ok_and(|v| v["values"].is_object()) {
            let l = l_reload.clone();
            spawn(async move {
                if let Ok(v) = l.call("cfg_values", Value::Null).await {
                    if v.is_object() {
                        values.set(Some(v));
                        pagina.set(settings_page_of(&key).map(str::to_string));
                        let n = *rev.peek() + 1;
                        rev.set(n);
                    }
                }
            });
        }
    });
    // Nome novo (Configurações › Conta) vale na saudação sem reabrir.
    let apelido = use_signal_sync(|| None::<String>);
    use_effect(move || {
        if let Some(n) = apelido.read().clone() {
            let mut nome = ctx.name;
            nome.set(n);
        }
    });
    let (l_set, l_act) = (link.clone(), link);
    let cmd_w = cmd;
    let bridge = orion_settings::link::Bridge {
        set: std::sync::Arc::new(move |key, value| {
            if let (true, Some(pick)) = (matches!(key, "font" | "size" | "width" | "motion" | "fx" | "glow"), value.as_u64()) {
                let mut a = aparencia;
                a.set(Some((key.to_string(), pick as usize)));
            }
            if let Some(n) = value.as_str().filter(|_| key == "call").map(|n| n.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|n| !n.is_empty()) {
                let mut a = apelido;
                a.set(Some(n));
            }
            // a resposta volta: falha não fica calada com o interruptor no valor errado
            let (l, key) = (l_set.clone(), key.to_string());
            let mut r = resposta;
            dioxus::core::spawn_forever(async move {
                let out = l.call("cfg_set", json!({"key":key,"value":value})).await;
                if matches!(&out, Ok(v) if v.is_null()) {
                    return;
                }
                if let Ok(mut w) = r.try_write() {
                    *w = Some((key, out));
                }
            });
        }),
        action: std::sync::Arc::new(move |name, arg| {
            let r = tokio::runtime::Handle::current().block_on(l_act.call("cfg_action", json!({"name":name,"arg":arg})));
            if r.is_ok() && matches!(name, "logout" | "graph.open") {
                let mut c = cmd_w;
                c.set(Some(name.to_string()));
            }
            if let Some(a) = r.as_ref().ok().and_then(|v| v["values"]["avatar"].as_str()).filter(|a| a.starts_with("data:image/")) {
                let mut f = foto;
                f.set(Some(a.to_string()));
            }
            r.map(|v| if v.is_null() { json!("Pronto") } else { v })
        }),
    };
    let init = match values.read().as_ref() {
        Some(v) if v.is_object() => json!({"values": v}),
        Some(_) => json!({"values":{"call":ctx.name.read().clone(),"tools.0":true,"auto":false}}),
        None => return rsx! {},
    };
    let n = *rev.read();
    rsx! {
        div { class: "scrim", onclick: move |_| open.set(false),
            div { class: "setwrap", role: "dialog", aria_modal: "true", onclick: move |e| e.stop_propagation(),
                // fechar visível: além de Esc e do clique fora, um X no canto como nos outros modais
                button { class: "icon-btn set-x", aria_label: tr(ctx.en, "Fechar Configurações (Esc)", "Close Settings (Esc)"), title: tr(ctx.en, "Fechar (Esc)", "Close (Esc)"),
                    onclick: move |_| open.set(false), {icon("x")} }
                orion_settings::ui::SettingsPane { key: "{n}", init, link: orion_settings::link::Link::hosted(bridge), page: pagina.read().clone(), en: ctx.en, on_escape: move |()| open.set(false) }
            }
        }
        if let Some(t) = aviso.read().clone() { div { class: "ov-toast", role: "status", "{t}" } }
    }
}

/// Página das Configurações que tem a chave (o painel refeito volta nela).
fn settings_page_of(key: &str) -> Option<&'static str> {
    use orion_settings::model::{Ctl, Item};
    orion_settings::model::pages()
        .find(|p| {
            p.sections.iter().any(|s| {
                s.items.iter().any(|i| {
                    let i = match i {
                        Item::Adv(inner) => *inner,
                        i => i,
                    };
                    match i {
                        Item::Row { ctl: Ctl::Switch(k, _) | Ctl::Seg(k, _, _) | Ctl::Text(k, _, _), .. } => *k == key,
                        Item::Matrix(rows) => rows.iter().any(|r| r.1.iter().flatten().any(|k| *k == key)),
                        _ => false,
                    }
                })
            })
        })
        .map(|p| p.id)
}

#[cfg(test)]
mod tests {
    use super::Look;
    use serde_json::json;

    #[test]
    fn chave_das_configuracoes_acha_a_pagina() {
        let p = super::settings_page_of("voice.wake").expect("a palavra de ativação está numa página");
        assert!(orion_settings::model::page(p).is_some());
        assert!(super::settings_page_of("notif.1").is_some(), "chave da matriz de avisos");
        assert_eq!(super::settings_page_of("tg.2").is_some(), orion_ui::TELEGRAM_LIGADO, "a coluna do Telegram só existe com ele ligado");
        assert!(super::settings_page_of("sound.2").is_some(), "chave da matriz de avisos");
        assert_eq!(super::settings_page_of("nao-existe"), None);
    }

    #[test]
    fn aparencia_vira_classes_da_janela() {
        assert_eq!(Look::from_init(&serde_json::Value::Null).class(), "f-0 s-1 w-1", "sem escolha: Geist, médio, média");
        let l = Look::from_init(&json!({"font":1,"size":9,"width":0,"motion":1}));
        assert_eq!(l.class(), "f-1 s-2 w-0 m-red", "fora da faixa fica no maior");
        assert!(l.reduced());
        assert_eq!(l.with("size", 0).with("tone", 2).class(), "f-1 s-0 w-0 m-red");
    }
}
