use crate::app::{App, Msg};
use crate::theme as t;
use crate::ui::*;
use iced::alignment::Horizontal;
use iced::widget::{canvas, column, container, row, stack, text_input};
use iced::{Border, Length};

pub fn field_style(bg: iced::Color, line: iced::Color, focus: iced::Color, radius: f32) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, st| text_input::Style {
        background: bg.into(),
        border: Border { color: if matches!(st, text_input::Status::Focused { .. }) { focus } else { line }, width: 1.0, radius: radius.into() },
        icon: t::FG3,
        placeholder: t::FG3,
        value: t::FG,
        selection: t::ACCENT_SOFT,
    }
}

/// Brilhos suaves atrás da entrada (círculos concêntricos de alfa baixo imitam desfoque) e à deriva.
struct Brilho {
    t: f32,
    /// 0 = só o céu (esquerda); 1 = painel (direita).
    lado: u8,
    p: f32,
}

impl canvas::Program<Msg> for Brilho {
    type State = (canvas::Cache, std::cell::Cell<Option<(f32, u8, f32)>>);

    fn draw(&self, state: &Self::State, renderer: &iced::Renderer, _th: &iced::Theme, b: iced::Rectangle, _c: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let key = (self.t, self.lado, self.p);
        if state.1.replace(Some(key)) != Some(key) { state.0.clear(); }
        let geometry = state.0.draw(renderer, b.size(), |f| {
        let (w, h) = (b.width, b.height);
        let blobs: [(f32, f32, f32, iced::Color, f32); 3] = if self.lado == 0 {
            [(0.28, 0.24, 0.50, t::OBELYX, 0.055), (0.55, 0.88, 0.58, t::ACCENT, 0.07), (0.45, 0.52, 0.48, t::ACCENT, 0.05)]
        } else {
            [(0.92, 0.08, 0.70, t::ACCENT, 0.08), (0.10, 0.95, 0.55, t::OBELYX, 0.04), (0.55, 0.45, 0.50, t::ACCENT, 0.03)]
        };
        for (n, (x, y, r, c, a)) in blobs.into_iter().enumerate() {
            let k = n as f32 * 1.7;
            let cx = (x + 0.03 * (self.t * 0.21 + k).sin()) * w;
            let cy = (y + 0.03 * (self.t * 0.17 + k * 1.3).cos()) * h;
            let raio = r * w.max(h) * (1.0 + 0.04 * (self.t * 0.3 + k).sin());
            for s in 0..44 {
                let q = s as f32 / 44.0;
                f.fill(&canvas::Path::circle(iced::Point::new(cx, cy), raio * (1.0 - q * 0.92)), t::alpha(c, a * self.p * 1.1 / 44.0));
            }
        }
        });
        vec![geometry]
    }
}

fn degrade(de: iced::Color, ate: iced::Color, graus: f32) -> iced::Background {
    iced::gradient::Linear::new(iced::Radians(graus.to_radians())).add_stop(0.0, de).add_stop(1.0, ate).into()
}

/// Tarefa de fundo do Face ID: abre a leitura e consulta o núcleo a cada `INTERVAL` (100 ms).
/// O tique perdido é pulado (nunca acumula), cada passo analisa só o quadro mais novo num
/// `spawn_blocking` do núcleo e o fluxo termina no primeiro resultado. A thread da interface só
/// recebe mensagens.
pub fn face_scan(api: crate::net::Api, purpose: crate::island::Purpose, generation: u64) -> iced::Task<Msg> {
    use crate::island::FaceMsg;
    use crate::net::FaceEvent;
    let starting = api.face_id_start(purpose.key());
    let stream = async_stream::stream! {
        let session = match starting.await {
            Ok(id) => id,
            Err(f) => {
                yield FaceMsg::Started(generation, Err(f));
                return;
            }
        };
        yield FaceMsg::Started(generation, Ok(session.clone()));
        let mut ticker = tokio::time::interval(scan_interval());
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let ev = api.face_id_step(&session).await;
            let done = !matches!(ev, FaceEvent::Searching(_));
            yield FaceMsg::Event(generation, ev);
            if done {
                break;
            }
        }
    };
    iced::Task::run(stream, Msg::Face)
}

/// Mesmo ritmo do núcleo (`orion_core::faceid::INTERVAL`): 100 ms, sem acumular quadros.
const fn scan_interval() -> std::time::Duration {
    std::time::Duration::from_millis(100)
}

/// Entrada: céu à esquerda, vidro fosco com os campos à direita, tudo entrando em sequência.
pub fn view(app: &App) -> El<'_> {
    let code = app.challenge.is_some();
    let seg = |ms: u64| crate::anim::progress(Some(app.login_at + std::time::Duration::from_millis(ms)), app.now, 900, app.p.reduced);
    let tempo = app.now.saturating_duration_since(app.login_at).as_secs_f32();
    let (p_ceu, p_card, p_user, p_senha, p_btn) = (seg(0), seg(150), seg(300), seg(420), seg(540));

    let campo = |rotulo: &'static str, v: &str, f: fn(String) -> Msg, secure: bool| {
        let entrada = text_input("", v)
            .id(if secure { crate::island::password_field(crate::island::Purpose::Login) } else { "login-user" })
            .on_input(f)
            .on_submit(Msg::Login)
            .secure(secure)
            .size(14)
            .font(t::UI)
            .padding(pad(t::SP_3, t::SP_3, t::SP_3, t::SP_3))
            .style(field_style(t::alpha(t::BG, 0.55), t::FIELD_LINE, t::ACCENT, 10.0));
        column![tx(crate::i18n::text(rotulo), 12.0, t::FG2), entrada].spacing(t::SP_15)
    };
    let neutro = app.gate_err.is_empty() || app.gate_err.starts_with("Conectando") || app.gate_err.starts_with("Entrando") || app.gate_err.starts_with("Abrindo") || app.gate_err.starts_with("Digite a senha");
    let aviso = container(tx(if app.gate_err.starts_with("Digite a senha") { String::new() } else { crate::i18n::status(&app.gate_err) }, 12.0, if neutro { t::FG3 } else { t::DANGER })).height(Length::Fixed(16.0));

    let mut cab = column![belt_fg(false), txf(if code { crate::i18n::text("Confirme sua identidade") } else { crate::i18n::text("Bem-vindo de volta") }, 26.0, t::FG, t::UI_MED)].spacing(t::SP_25).align_x(Horizontal::Center);
    // M8: diz por que a senha voltou a ser pedida. A chave do banco cifrado só vive na memória: abrir o
    // Orion de novo (inclusive depois de encerrado à força) ou bloquear o Windows apaga e pede de novo.
    if !code && app.db_locked {
        cab = cab.push(tx(crate::i18n::text("Seu banco é cifrado: a senha é pedida sempre que o Orion abre de novo ou o Windows é bloqueado"), 12.0, t::FG3));
    }

    let mut campos = column![].spacing(t::SP_25).width(Length::Fill);
    let bg = t::SIDE;
    if !code {
        campos = campos.push(rise(fade(campo(crate::i18n::text("Usuário"), &app.user, Msg::UserChanged, false), p_user, bg), p_user, 10.0));
    }
    campos = campos.push(rise(fade(campo(if code { crate::i18n::text("Código do Telegram") } else { crate::i18n::text("Senha") }, &app.pw, |s| Msg::PwChanged(s.into()), !code), p_senha, bg), p_senha, 10.0));

    let entrar = iced::widget::button(container(row![txf(crate::i18n::text("Entrar"), 14.0, t::PRIMARY_INK, t::UI_MED), crate::icons::icon("chevR", 14.0, t::PRIMARY_INK)].spacing(t::SP_2).align_y(iced::alignment::Vertical::Center)).width(Length::Fill).center_x(Length::Fill).center_y(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fixed(44.0))
        .padding(0)
        .on_press(Msg::Login)
        .style(move |_, st| {
            let hov = matches!(st, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
            let k = if hov { 1.06 } else { 1.0 };
            let a = t::lighten(t::PRIMARY, k);
            iced::widget::button::Style {
                background: Some(degrade(a, t::mix(t::ACCENT, 0.9), 100.0)),
                text_color: t::PRIMARY_INK,
                border: Border { radius: t::R_CARD.into(), ..Default::default() },
                shadow: iced::Shadow { color: t::alpha(t::ACCENT, if hov { 0.22 } else { 0.10 }), offset: iced::Vector::new(0.0, 4.0), blur_radius: 16.0 },
                snap: true,
            }
        });

    let face: El = if !code && app.face_id_enabled() && !app.island.busy() {
        btn(crate::i18n::text("Entrar com Face ID"), Kind::Ghost, false, None, Some(Msg::Face(crate::island::FaceMsg::Start(crate::island::Purpose::Login))))
    } else {
        sp_h(0.0)
    };
    let hello=if app.api.as_ref().is_some_and(|api|api.hello_ativo()) {
        btn(crate::i18n::text("Entrar com o Windows Hello"),Kind::Normal,false,None,Some(Msg::Hello))
    }else{sp_h(0.0)};
    let esqueci: El = if !code && app.api.is_some() { btn(crate::i18n::text("Esqueci a senha"), Kind::Ghost, true, None, Some(Msg::Recov(crate::recovery::Event::Open))) } else { sp_h(0.0) };
    let interior: El = if let Some(f) = &app.recov {
        crate::recovery::view(f, cab.into())
    } else {
        column![cab, sp_h(t::SP_35), campos, aviso, rise(fade(entrar, p_btn, bg), p_btn, 10.0),face,hello,if code{btn(crate::i18n::text("Voltar à senha"),Kind::Ghost,true,None,Some(Msg::LoginCancel))}else{esqueci}].spacing(t::SP_2).align_x(Horizontal::Center).width(Length::Fill).into()
    };
    let cartao = container(interior)
        .padding(pad(t::SP_8, t::SP_7, t::SP_6, t::SP_7))
        .width(Length::Fixed(380.0))
        .style(|_| container::Style {
            background: Some(degrade(t::alpha(iced::Color::WHITE, 0.035), t::alpha(iced::Color::WHITE, 0.012), 160.0)),
            border: Border { color: t::alpha(iced::Color::WHITE, 0.05), width: 1.0, radius: t::R_PANEL.into() },
            shadow: iced::Shadow { color: t::alpha(iced::Color::BLACK, 0.25), offset: iced::Vector::new(0.0, 16.0), blur_radius: 40.0 },
            ..Default::default()
        });
    let rodape = txf(if app.db_locked { crate::i18n::text("Sua senha protege o Orion e suas cópias de segurança") } else { crate::i18n::text("Tudo fica neste computador") }, 12.0, t::FG2, t::UI);

    let glow_dir = canvas(Brilho { t: tempo, lado: 1, p: p_ceu }).width(Length::Fill).height(Length::Fill);
    let conteudo = container(column![rise(fade(cartao, p_card, bg), p_card, 18.0), sp_h(t::SP_45), fade(rodape, p_card, bg)].align_x(Horizontal::Center)).width(Length::Fill).height(Length::Fill).center_x(Length::Fill).center_y(Length::Fill);
    let painel = container(stack![glow_dir, conteudo]).width(Length::FillPortion(105)).height(Length::Fill).clip(true).style(|_| container::Style { background: Some(degrade(t::mix(t::SIDE, 1.0), t::LOGIN_PANEL, 160.0)), ..Default::default() });

    let sky: El<'_> = app.sky_frame.frame.view(crate::sky_frame::Slot::App);
    let glow_esq = canvas(Brilho { t: tempo, lado: 0, p: p_ceu }).width(Length::Fill).height(Length::Fill);
    let marca = container(row![column![belt_fg(false), txf("Orion", 24.0, t::FG, t::UI_MED)].spacing(t::SP_1), grow(), txf(concat!("v", env!("CARGO_PKG_VERSION")), 12.0, t::FG2, t::UI)].align_y(iced::alignment::Vertical::Bottom)).width(Length::Fill).height(Length::Fill).align_bottom(Length::Fill).padding(pad(0.0, t::SP_6, t::SP_6, t::SP_7));
    let esq = container(fade(stack![sky, glow_esq, marca], p_ceu, t::BG)).width(Length::FillPortion(100)).height(Length::Fill).clip(true).style(|_| container::Style { background: Some(t::BG.into()), ..Default::default() });
    let divisor = container(sp_w(t::SP_PX)).width(Length::Fixed(1.0)).height(Length::Fill).style(|_| container::Style { background: Some(degrade(t::alpha(iced::Color::WHITE, 0.0), t::alpha(iced::Color::WHITE, 0.10), 0.0)), ..Default::default() });

    let largo = app.win.width >= 760.0;
    let mut r = row![].width(Length::Fill).height(Length::Fill);
    if largo {
        r = r.push(esq).push(divisor);
    }
    r.push(painel).into()
}
