#![allow(unused_must_use)]

//! Cenários de captura (PNG por tela e estado), com os dados de exemplo da §28.1, renderizados sem janela.
//! Os mesmos cenários existem em `tools/cenas.js` para tirar a foto do protótipo HTML e comparar lado a lado.

use crate::app::{App, CtxTab, Msg, Pop, Sec, View};
use iced::widget::text_editor;
use iced::{Settings, Size};
use iced_test::simulator::Simulator;
use std::path::Path;

pub const SIZE: Size = Size::new(1440.0, 900.0);

pub fn logged() -> App {
    let mut a = App::new();
    a.logged = true;
    a.hour = Some(9);
    a
}

fn cena(f: impl FnOnce(&mut App)) -> App {
    let mut a = logged();
    f(&mut a);
    a.now = std::time::Instant::now() + std::time::Duration::from_secs(5); // animações já terminadas
    a
}

pub fn scenarios() -> Vec<(&'static str, Size, App)> {
    let mut v: Vec<(&'static str, Size, App)> = vec![("01-login", SIZE, { let mut a = App::new(); a.now = std::time::Instant::now(); a.login_at = a.now - std::time::Duration::from_secs(8); a })];
    for (i, name) in ["00-onboarding-1-conta", "00-onboarding-2-seguranca", "00-onboarding-3-notas", "00-onboarding-4-chaves", "00-onboarding-5-telegram-backup", "00-onboarding-6-importar", "00-onboarding-7-pronto"].into_iter().enumerate() {
        let mut a = App::new();
        let mut f = crate::onboarding::Form::new(serde_json::json!({"user":"antoniosalomao","encrypted_available":true,"hello_available":true,"vault":"C:\\Vault","backup":"D:\\Backups","detected":[{"source":"Claude","kind":"mcp","path":"C:\\Users\\a\\.claude.json"}]}));
        f.step = i;
        f.step_at = std::time::Instant::now() - std::time::Duration::from_secs(5);
        f.name = "Antônio".into();
        f.settle_sky(i, SIZE);
        if i == 6 {
            f.code = Some("K7QM-4XNA-9PD2-HW8T-R3VC-5ZEB".into());
        }
        if i == 3 {
            f.tests.insert("ORION_KEY_GEMINI".into(), "Conexão verificada".into());
            f.secrets.insert("ORION_KEY_GEMINI".into(), "chave".into());
        }
        a.onboarding = Some(f);
        a.now = std::time::Instant::now();
        v.push((name, SIZE, a));
    }
    let mut push = |n: &'static str, a: App| v.push((n, SIZE, a));
    push("01b-login-cifrado", { let mut a = App::new(); a.db_locked = true; a.now = std::time::Instant::now(); a.login_at = a.now - std::time::Duration::from_secs(8); a });
    {
        use crate::island::{Phase, Purpose};
        use crate::net::{FaceHint, FaceFailure};
        let island_scene = |phase: Phase, age_ms: u64, purpose: Purpose, logged_in: bool| {
            let mut a = App::new();
            a.user = "antonio".into();
            a.island.demo = true;
            if logged_in { a.logged = true; a.hour = Some(9); a.update(Msg::NewChat); }
            a.now = std::time::Instant::now() + std::time::Duration::from_secs(10);
            a.login_at = a.now - std::time::Duration::from_secs(8);
            a.island.phase = phase;
            a.island.purpose = purpose;
            a.island.since = a.now - std::time::Duration::from_millis(age_ms);
            a.island.from = crate::island::size(phase);
            a.island.hint = FaceHint::Reading;
            if phase == Phase::Error { a.island.failure = Some(FaceFailure::NotRecognized); }
            a
        };
        push("40-faceid-espera", island_scene(Phase::Standby, 4000, Purpose::Login, false));
        push("41-faceid-lendo", island_scene(Phase::Reading, 1300, Purpose::Login, false));
        push("42-faceid-sucesso", island_scene(Phase::Success, 620, Purpose::Login, false));
        push("43-faceid-erro", island_scene(Phase::Error, 900, Purpose::Login, false));
        // HUD da câmera com um retrato sintético (sem webcam na captura)
        let retrato = || {
            let (w, h) = (320u32, 240u32);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let (fx, fy) = ((x as f32 - 160.0) / 52.0, (y as f32 - 112.0) / 68.0);
                    let rosto = fx * fx + fy * fy < 1.0;
                    let ombros = y > 190 && ((x as f32 - 160.0).abs() < 120.0 - (240.0 - y as f32) * 0.9);
                    let olho = rosto && (y as i32 - 100).abs() < 5 && ((x as i32 - 140).abs() < 9 || (x as i32 - 180).abs() < 9);
                    let boca = rosto && (y as i32 - 145).abs() < 3 && (x as i32 - 160).abs() < 16;
                    let fundo = 26.0 + 18.0 * (x as f32 / 320.0) + 6.0 * ((x * 7 + y * 13) % 5) as f32;
                    let v = if olho || boca { 30.0 } else if rosto { 118.0 - 30.0 * (fx * fx + fy * fy) } else if ombros { 58.0 } else { fundo };
                    let g = (v * 0.9) as u8;
                    rgba.extend_from_slice(&[g, g.saturating_add(2), g.saturating_add(8), 255]);
                }
            }
            crate::net::FacePreview { w, h, rgba, face: Some([0.33, 0.17, 0.34, 0.6]), confidence: Some(0.624), cpu: Some(3.8), enrollment: None, landmarks: None, accel: None, infer_ms: None }
        };
        let com_hud = |mut a: App, confidence: Option<f32>| {
            let mut p = retrato();
            p.confidence = confidence;
            let handle = iced::widget::image::Handle::from_rgba(p.w, p.h, p.rgba.clone());
            a.island.preview = Some((p, handle));
            a
        };
        push("45-hud-lendo", com_hud(island_scene(Phase::Reading, 1300, Purpose::Login, false), Some(0.624)));
        push("46-hud-reconhecido", com_hud(island_scene(Phase::Success, 900, Purpose::Login, false), Some(0.998)));
        push("47-hud-falha", com_hud(island_scene(Phase::Error, 900, Purpose::Login, false), Some(0.41)));
        push("48-hud-cadastro", { let mut a = com_hud(island_scene(Phase::Enrolling, 1300, Purpose::Login, true), None); a.island.enrolled_last = true; a });
        // módulo de câmera com mão sintética (pontos do diagrama do MediaPipe) e gesto recém-reconhecido
        push("49-camera-gestos", {
            let mut a = cena(|a| { a.update(Msg::NewChat); });
            let p = retrato();
            let diagram: [[f32; 2]; 21] = [[300., 520.], [200., 460.], [148., 378.], [104., 312.], [40., 250.], [220., 246.], [198., 176.], [178., 112.], [157., 51.], [290., 240.], [290., 159.], [291., 82.], [294., 15.], [348., 258.], [366., 186.], [373., 118.], [378., 49.], [413., 300.], [456., 258.], [484., 224.], [518., 172.]];
            let hand: Vec<[f32; 2]> = diagram.iter().map(|q| [0.62 + q[0] / 560.0 * 0.32, 0.18 + q[1] / 540.0 * 0.62]).collect();
            let snap = crate::net::CameraSnapshot { seq: 7, w: p.w, h: p.h, rgba: p.rgba.clone(), face: Some([0.33, 0.17, 0.34, 0.6]), hand: Some(hand), gestures: vec![], cpu: Some(2.4), accel: Some("DirectML".into()), note: None, infer_ms: Some(4.0), awake: true, ..Default::default() };
            let handle = iced::widget::image::Handle::from_rgba(snap.w, snap.h, snap.rgba.clone());
            a.camera = Some(crate::camera_ui::CameraUi { opened_at: a.now - std::time::Duration::from_secs(3), opening: false, snapshot: Some((snap, handle)), error: None, last_gesture: Some(("OPEN PALM".into(), a.now - std::time::Duration::from_millis(300))) });
            a.island.gesture = Some(crate::camera_ui::describe("OPEN PALM", false));
            a.island.phase = Phase::Gesture;
            a.island.since = a.now - std::time::Duration::from_millis(250);
            a.island.from = crate::island::size(Phase::Gesture);
            a
        });
        push("44-faceid-autonomo", { let mut a = island_scene(Phase::Reading, 1300, Purpose::Autonomous, true); a.auto_senha = Some(String::new()); a });
    }
    push("02-inicio", cena(|a| {
        a.update(Msg::NewChat);
    }));
    // esfera de presença no meio da fala (nível de voz simulado, quadro avançado ~1,5 s)
    push("02b-inicio-falando", cena(|a| {
        a.update(Msg::NewChat);
        a.presence.state = crate::presence::PresenceState::Speaking;
        let t0 = std::time::Instant::now();
        for i in 0..90u64 {
            crate::presence::publish(Some([0.9, 0.7, 0.8, 0.5, 0.6, 0.4, 0.3, 0.2]));
            a.presence.advance(t0 + std::time::Duration::from_millis(16 * i), false);
        }
        crate::presence::publish(None);
    }));
    push("03-chat-ram", cena(|a| {
        a.update(Msg::OpenConv(0));
    }));
    push("04-chat-ram-ferramentas", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::ToggleTools(0, 1));
    }));
    push("05-chat-rust", cena(|a| {
        a.update(Msg::OpenConv(1));
    }));
    push("06-chat-plano", cena(|a| {
        a.update(Msg::OpenConv(2));
    }));
    push("07-ctx-arquivos", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::CtxTab(CtxTab::Arquivos));
    }));
    push("08-ctx-diff", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::CtxTab(CtxTab::Diff));
    }));
    push("09-ctx-terminal", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::CtxTab(CtxTab::Terminal));
    }));
    for (n, vw) in [("10-projetos", View::Projetos), ("11-aprovacoes", View::Aprovacoes), ("12-rotinas", View::Rotinas), ("14-nuvem", View::Nuvem), ("16-conhecimento", View::Conhecimento), ("19-arquivadas", View::Arquivadas), ("20-memoria", View::Memoria)] {
        push(n, cena(|a| {
            a.more = !matches!(vw, View::Projetos | View::Aprovacoes | View::Rotinas | View::Memoria);
            a.update(Msg::Go(vw));
        }));
    }
    // Maestro: uma missão aberta no meio da execução e outra esperando aprovação
    push("14b-maestro", cena(|a| {
        a.more = true;
        a.update(Msg::Go(View::Nuvem));
        a.maestro = vec![
            serde_json::json!({"id": "m1", "pedido": "Pesquisar caches de resposta para o gateway e propor a implementação em Rust", "estado": "rodando", "resumo": "Pesquisa, proposta de código e revisão",
                "subtarefas": [
                    {"id": "s1", "titulo": "Pesquisar estratégias de cache", "agente": "orion", "esforco": "baixo", "estado": "ok", "agente_usado": "orion"},
                    {"id": "s2", "titulo": "Propor o módulo de cache", "agente": "codex", "esforco": "alto", "estado": "rodando", "agente_usado": ""},
                    {"id": "s3", "titulo": "Revisar a proposta", "agente": "claude", "esforco": "medio", "estado": "pendente", "agente_usado": ""}]}),
            serde_json::json!({"id": "m2", "pedido": "Revisar a segurança das rotas novas do servidor", "estado": "aguarda_aprovacao", "resumo": "Duas revisões independentes e um resumo", "subtarefas": [{"estado": "pendente"}, {"estado": "pendente"}]}),
        ];
        a.maestro_open = Some("m1".into());
    }));
    // Canvas do Maestro: missão montada pelo Maestro (tarefas, nota, página) e um chat do Antônio; depois o mapa
    push("15-maestro-canvas", cena(|a| { a.update(Msg::Go(View::Maestro)); canvas_demo(a, 1.0); }));
    push("15b-maestro-mapa", cena(|a| { a.update(Msg::Go(View::Maestro)); canvas_demo(a, 0.5); }));
    push("15c-maestro-baixo", cena(|a| { a.update(Msg::Go(View::Maestro)); canvas_demo(a, 1.0); a.canvas.pan = (30.0, -430.0); a.canvas.sel = vec!["t2".into()]; a.canvas.sel_edge = None; }));
    push("15d-maestro-seta", cena(|a| { a.update(Msg::Go(View::Maestro)); canvas_demo(a, 1.0); a.canvas.sel_edge = Some("e1".into()); a.canvas.busy.insert("c2".into()); a.canvas.confirm = Some(vec!["c1".into()]); }));
    push("22-memoria-forcas", cena(|a| {
        a.update(Msg::Go(View::Memoria));
        a.mem.forces_open = true;
    }));
    push("21-memoria-selecao", cena(|a| {
        a.update(Msg::Go(View::Memoria));
        let hub = (0..a.mem.nodes.len()).filter(|&i| a.mem.nodes[i].tipo == 0).max_by_key(|&i| a.mem.nodes[i].deg).unwrap();
        a.mem.sel = Some(hub);
        a.mem.cam = (a.mem.cam.0.max(1.1), -a.mem.rotp(hub).0, -a.mem.rotp(hub).1);
    }));
    for (n, sec) in [
        ("30-cfg-geral", Sec::Geral),
        ("31-cfg-notificacoes", Sec::Notificacoes),
        ("32-cfg-conta", Sec::Conta),
        ("33-cfg-privacidade", Sec::Privacidade),
        ("34-cfg-uso", Sec::Uso),
        ("17-cfg-painel", Sec::Painel),
        ("35-cfg-modelos", Sec::Modelos),
        ("36-cfg-memoria", Sec::Memoria),
        ("37-cfg-fontes", Sec::Fontes),
        ("38-cfg-conectores", Sec::Conectores),
        ("39-cfg-sistema", Sec::Sistema),
        ("40-cfg-locais", Sec::Locais),
        ("41-cfg-voz", Sec::Voz),
        ("42-cfg-camera", Sec::Camera),
        ("43-cfg-atalhos", Sec::Atalhos),
    ] {
        push(n, cena(|a| {
            a.update(Msg::OpenConv(0));
            a.update(Msg::OpenSettings(Some(sec)));
            a.set_detail = false;
        }));
    }
    push("50-paleta", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::PalOpen);
    }));
    push("51-captura-rapida", cena(|a| {
        a.update(Msg::NewChat);
        a.update(Msg::QcapOpen);
    }));
    push("52-isso", cena(|a| {
        a.update(Msg::NewChat);
        a.update(Msg::IssoOpen);
    }));
    push("53-voz-ao-vivo", cena(|a| {
        a.update(Msg::NewChat);
        a.update(Msg::Live);
    }));
    push("54-editor", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::EditorOpen("03 Recursos/Orion/Memória/2026-10-15 - Orion RAM otimização.md".into()));
    }));
    push("55-menu-modelo", cena(|a| {
        a.update(Msg::NewChat);
        a.update(Msg::Pop(Pop::Model));
    }));
    push("56-menu-conta", cena(|a| {
        a.update(Msg::NewChat);
        a.update(Msg::Pop(Pop::Account));
    }));
    push("57-menu-conversa", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::Pop(Pop::ConvMenu));
    }));
    push("58-comandos", cena(|a| {
        a.update(Msg::NewChat);
        a.composer = text_editor::Content::with_text("/");
    }));
    push("59-aprovado", cena(|a| {
        a.update(Msg::OpenConv(0));
        a.update(Msg::Approve(0, 1));
    }));
    // Telas das pendências da v1 (diferentes das do protótipo: só existem aqui).
    push("80-pensando-ferramentas", cena(|a| {
        a.update(Msg::OpenConv(0));
        streaming_com(a, vec![("1", "Ler arquivo", "orion-core/src/agent.rs", "ok"), ("2", "Executar comando", "cargo test -p orion-core", "rodando")], "");
    }));
    push("81-pensando-vazio", cena(|a| {
        a.update(Msg::OpenConv(0));
        streaming_com(a, vec![], "");
    }));
    push("82-anexo-imagem", cena(|a| {
        a.update(Msg::OpenConv(0));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([(x * 4) as u8, (y * 4) as u8, 180, 255]))).write_to(&mut png, image::ImageFormat::Png).unwrap();
        a.attach = vec![("captura.png".into(), "imagem".into()), ("relatorio.pdf".into(), ".pdf".into())];
        a.attachment_ids = vec!["img1".into(), "doc1".into()];
        a.attach_thumbs.insert("img1".into(), iced::widget::image::Handle::from_bytes(png.into_inner()));
    }));
    push("83-conflito-vault", cena(|a| {
        let original = "---\ntype: conversa\ndate: 2026-10-27\nfonte: orion\n---\n\n# Conversa\n\nTexto que você editou no Obsidian.\n".to_string();
        let proposal = "---\ntype: conversa\ndate: 2026-10-27\nfonte: orion\n---\n\n# Conversa\n\n**Antônio:** oi\n\n**Orion:** olá, como posso ajudar?\n".to_string();
        a.conflito = Some(crate::app::ConflitoState { proposed_path: "03 Recursos/Orion/Memória/x - conflito Orion 0123456789abcdef0123.md".into(), original_path: "03 Recursos/Orion/Memória/x.md".into(), content: text_editor::Content::with_text(&original), original, proposal, sha: "0".into(), busy: false });
    }));
    push("84-projeto-novo", cena(|a| {
        a.update(Msg::Go(View::Projetos));
        a.project_form = Some(crate::app::ProjectForm::default());
        if let Some(p) = a.projects.first_mut() { p.vault = true; }
    }));
    push("85-config-memoria-conflitos", cena(|a| {
        a.conflitos = vec![("03 Recursos/Orion/Memória/2026-10-27 - orion - Conversa.md".into(), "x".into(), true)];
        a.update(Msg::OpenSettings(Some(Sec::Memoria)));
    }));
    v.push(("60-gaveta", Size::new(700.0, 900.0), cena(|a| {
        a.win = Size::new(700.0, 900.0);
        a.update(Msg::OpenConv(0));
        a.update(Msg::SideProj("Orion".into()));
        a.drawer = true;
    })));
    // transições no meio do caminho (marcas de tempo + 100 ms)
    for (n, f) in [("70-anim-configuracoes", 0usize), ("71-anim-gaveta", 1), ("72-anim-pagina", 2)] {
        let mut a = logged();
        let size = if f == 1 { Size::new(700.0, 900.0) } else { SIZE };
        match f {
            0 => {
                a.update(Msg::OpenConv(0));
                a.update(Msg::OpenSettings(None));
            }
            1 => {
                a.win = size;
                a.update(Msg::OpenConv(0));
                a.update(Msg::Drawer(true));
            }
            _ => {
                a.update(Msg::Go(View::Projetos));
            }
        }
        let m = [a.at.modal, a.at.drawer, a.at.page][f].unwrap();
        a.now = m + std::time::Duration::from_millis(90);
        v.push((n, size, a));
    }
    v.push(("61-barra-recolhida", SIZE, cena(|a| {
        a.update(Msg::OpenConv(0));
        a.collapsed = true;
    })));
    for (name, mode) in [
        ("70-ilha-desktop", crate::desktop_island::Mode::Desktop),
        ("71-ilha-compacta", crate::desktop_island::Mode::Compact),
        ("72-ilha-expandida", crate::desktop_island::Mode::Expanded),
    ] {
        let mut app = logged();
        app.mini = true;
        app.desktop_island.mode = mode;
        app.win = mode.size();
        if mode == crate::desktop_island::Mode::Expanded {
            app.composer = text_editor::Content::with_text("Orion, vamos organizar meu dia.");
        }
        v.push((name, mode.size(), app));
    }
    // as fotos saem em 2 px por ponto: o céu é composto nessa densidade, como numa tela de 200%
    for (_, _, a) in &mut v {
        a.dpi = 2.0;
        let (area, density) = (a.sky_area(), a.sky_density());
        a.sky_frame.settle(area, density);
        let win = a.win;
        if let Some(f) = a.onboarding.as_mut() {
            f.set_sky_density(density, win);
        }
    }
    v
}

pub fn render(app: &App, size: Size, out: &Path) {
    render_scrolled(app, size, out, 0.0);
}

/// Captura também os trechos abaixo da dobra de uma tela rolável.
pub fn render_scrolled(app: &App, size: Size, out: &Path, offset: f32) {
    std::env::set_var("ICED_TEST_BACKEND", "tiny-skia");
    let settings = Settings { fonts: crate::theme::fonts(), default_font: crate::theme::UI, ..Settings::default() };
    let mut sim = Simulator::with_size(settings, size, app.view());
    sim.point_at(iced::Point::new(size.width / 2.0, size.height / 2.0));
    sim.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
        delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -offset },
    })]);
    let snap = sim.snapshot(&app.theme()).expect("snapshot");
    let _ = std::fs::remove_file(out);
    // iced_test acrescenta o backend ao nome; sem removê-lo, só compara com a captura antiga.
    let actual = out.with_file_name(format!("{}-tiny-skia.png", out.file_stem().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::remove_file(actual);
    let _ = snap.matches_image(out);
}

/// Conversa aberta respondendo: a última fala do Orion com as ferramentas dadas (id, nome, resumo, estado).
fn streaming_com(a: &mut App, tools: Vec<(&str, &str, &str, &str)>, body: &str) {
    use crate::data::{ChatMsg, ConvState, OrionMsg, Tool};
    let Some(ci) = a.conv else { return };
    a.convs[ci].msgs.push(ChatMsg::Orion(OrionMsg {
        time: "agora".into(), via: String::new(), out: String::new(), tools_label: String::new(),
        tools: tools.into_iter().map(|(id, kind, value, time)| Tool { id: id.into(), kind: kind.into(), value: value.into(), time: time.into() }).collect(),
        body: body.into(), saved: false, approval: None,
    }));
    a.convs[ci].state = ConvState::Running;
    a.streaming = Some(crate::app::Stream { conv: ci, words: 0, total: usize::MAX });
}

/// Canvas de exemplo: o Maestro montou as tarefas, uma nota e uma página; o Antônio tem um chat com resposta.
fn canvas_demo(a: &mut App, zoom: f32) {
    use crate::canvas_ui::{CEdge, CMission, CMsg, CNode};
    let n = |id: &str, kind: &str, x: f32, y: f32, w: f32, h: f32, title: &str| CNode { id: id.into(), kind: kind.into(), x, y, w, h, title: title.into(), ..Default::default() };
    let mut chat = n("c1", "chat", 0.0, 0.0, 440.0, 380.0, "Auditoria do site");
    chat.agent = "claude".into();
    chat.msgs = vec![
        CMsg { role: "user".into(), text: "Audite a página inicial: o que atrapalha a primeira leitura?".into(), ..Default::default() },
        CMsg { role: "ai".into(), text: "Três pontos que **atrapalham a primeira leitura**:\n\n1. **Texto de apoio some no céu claro.** O contraste fica abaixo do mínimo.\n2. **Menu com seis itens** e o contato só no rodapé.\n3. **Galeria carrega tudo de uma vez** e pesa no celular.".into(), model: "Claude Sonnet".into(), ..Default::default() },
    ];
    let mut chat2 = n("c2", "chat", 520.0, 0.0, 440.0, 380.0, "Acessibilidade");
    chat2.agent = "orion".into();
    chat2.msgs = vec![CMsg { role: "dado".into(), from: "Auditoria do site".into(), text: "Três pontos: texto de apoio some no céu claro, menu com seis itens, galeria pesada.".into(), ..Default::default() }];
    let task = |id: &str, x: f32, y: f32, title: &str, agent: &str, effort: &str, state: &str, out: &str| CNode { id: id.into(), kind: "tarefa".into(), x, y, w: 320.0, h: 210.0, title: title.into(), agent: agent.into(), effort: effort.into(), state: state.into(), out: out.into(), mission: "m1".into(), mission_state: "rodando".into(), by_maestro: true, ..Default::default() };
    let t1 = task("t1", 0.0, 520.0, "Pesquisar estratégias de cache", "orion", "baixo", "ok", "LRU com teto de 64 MB e invalidação por versão do modelo.");
    let t2 = task("t2", 390.0, 520.0, "Propor o módulo de cache", "codex", "alto", "rodando", "");
    let t3 = task("t3", 390.0, 770.0, "Revisar a proposta", "claude", "medio", "pendente", "");
    let mut note = n("n1", "nota", 780.0, 520.0, 260.0, 170.0, "Decisão");
    note.text = "Manter a estrutura atual e ajustar só o texto de apoio.".into();
    note.by_maestro = true;
    let mut page = n("p1", "pagina", 780.0, 740.0, 320.0, 150.0, "Guia de contraste");
    page.url = "https://www.w3.org/WAI/WCAG22/quickref/".into();
    page.by_maestro = true;
    let frame = n("f1", "moldura", -30.0, 490.0, 1180.0, 450.0, "Missão: cache do gateway");
    let c = &mut a.canvas;
    c.cur = "principal".into();
    c.spaces = vec![("principal".into(), "Maestro".into(), 8), ("outro".into(), "Portfólio".into(), 3)];
    c.nodes = vec![frame, chat, chat2, t1, t2, t3, note, page];
    c.edges = vec![CEdge { id: "e1".into(), a: "c1".into(), b: "c2".into() }, CEdge { id: "e2".into(), a: "t1".into(), b: "t2".into() }, CEdge { id: "e3".into(), a: "t1".into(), b: "t3".into() }];
    c.missions = vec![CMission { id: "m1".into(), request: "Pesquisar caches de resposta para o gateway e propor a implementação em Rust".into(), state: "rodando".into(), ..Default::default() }];
    c.notes.insert("n1".into(), iced::widget::text_editor::Content::with_text("Manter a estrutura atual e ajustar só o texto de apoio."));
    c.maestro = "claude".into();
    c.loaded = true;
    c.fitted = true;
    c.zoom = zoom;
    c.stage = (1167.0, 762.0);
    c.pan = if zoom >= 1.0 { (30.0, 20.0) } else { (40.0, 30.0) };
}
