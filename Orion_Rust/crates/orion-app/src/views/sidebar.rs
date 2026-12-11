//! Barra lateral (§9): marca, busca, navegação, lista de conversas por grupo e rodapé com a conta.

use crate::app::{App, Msg, Pop, View};
use crate::data::{ConvState, Origin};
use crate::icons::icon;
use crate::popover::Popover;
use crate::sky::spinner;
use crate::theme as t;
use crate::ui::*;
use crate::views::menus;
use iced::alignment::Vertical;
use iced::widget::{button, column, container, mouse_area, row, scrollable};
use iced::{Background, Border, Length};

const NAV: [(View, &str, &str); 3] = [(View::Home, "plus", "Nova conversa"), (View::Memoria, "graph", "Memória"), (View::Aprovacoes, "shield", "Aprovações")];
const MORE: [(View, &str, &str); 5] = [(View::Maestro, "bolt", "Maestro"), (View::Rotinas, "clock", "Rotinas"), (View::Nuvem, "cloud", "Segundo plano"), (View::Conhecimento, "book", "Conhecimento"), (View::Arquivadas, "archive", "Arquivadas")];

fn nav_style(cur: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, st| {
        let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if cur { Some(Background::Color(t::SEL)) } else if hov { Some(Background::Color(t::HOVER)) } else { None },
            text_color: if cur || hov { t::FG } else { t::FG2 },
            border: Border { radius: t::R_CTRL.into(), ..Default::default() },
            shadow: Default::default(),
            snap: true,
        }
    }
}

fn nav_item<'a>(app: &'a App, v: View, ic: &str, label: &'static str, idx: usize) -> El<'a> {
    let cur = app.view == v && v != View::Home;
    let fg = if cur || app.hover == Some((1, idx)) { t::FG } else { t::FG2 };
    let mut r = row![icon(ic, 16.0, fg), tx(crate::i18n::text(label), 13.5, fg)].spacing(t::SP_3).align_y(Vertical::Center);
    r = r.push(grow());
    match v {
        View::Aprovacoes if app.pend_count() > 0 => {
            r = r.push(container(tx(app.pend_count().to_string(), 11.0, t::SIGNAL)).width(Length::Fixed(18.0)).height(Length::Fixed(18.0)).center_x(Length::Fixed(18.0)).center_y(Length::Fixed(18.0)).style(surface(Some(t::SIGNAL_SOFT), None, 9.0)));
        }
        View::Rotinas if app.rots.iter().any(|x| x.news) => r = r.push(dot_el(t::ACCENT, 6.0)),
        View::Nuvem if app.cloud.iter().any(|c| c.running) => r = r.push(spinner(app.spin, 12.0)),
        View::Home if app.hover == Some((1, 0)) => r = r.push(kbd("Ctrl ⇧ O")),
        _ => {}
    }
    let b = button(container(r).center_y(Length::Fill)).width(Length::Fill).height(Length::Fixed(if app.p.compact { 26.0 } else { 32.0 })).padding(pad(0.0, t::SP_25, 0.0, t::SP_25)).on_press(if v == View::Home { Msg::NewChat } else { Msg::Go(v) }).style(nav_style(cur));
    mouse_area(b).on_enter(Msg::Hover(Some((1, idx)))).on_exit(Msg::Hover(None)).into()
}

fn more_item<'a>(app: &'a App) -> El<'a> {
    let r = row![container(icon("chevR", 16.0, t::FG2)).rotate_placeholder(), tx(crate::i18n::text("Mais"), 13.5, t::FG2)].spacing(t::SP_3).align_y(Vertical::Center);
    let _ = app;
    r.into()
}

trait Rot {
    fn rotate_placeholder(self) -> Self;
}
impl<T> Rot for T {
    fn rotate_placeholder(self) -> Self {
        self
    }
}

pub fn view(app: &App) -> El<'_> {
    let drawer = app.is_drawer_mode();
    // Topo mínimo: recolher e o cinturão da marca (voltar e avançar seguem nos atalhos).
    let top = row![
        if drawer { tip(ib("close", Some(Msg::Drawer(false)), false), crate::i18n::text("Fechar menu")) } else { tip(ib("panelL", Some(Msg::Collapse), false), crate::i18n::text("Recolher (Ctrl B)")) },
        container(belt_fg(false)).padding(pad(0.0, t::SP_2, 0.0, t::SP_2)),
    ]
    .spacing(t::SP_05)
    .align_y(Vertical::Center)
    .height(Length::Fixed(46.0));

    let mut nav = column![].spacing(t::SP_PX);
    for (i, (v, ic, l)) in NAV.iter().enumerate() {
        nav = nav.push(nav_item(app, *v, ic, l, i));
    }
    // "Mais" com a seta girando: no iced a seta troca entre chevR e chevD (90°)
    let ang = { let p = crate::anim::MORE.get(); 90.0 * if app.more { p } else { 1.0 - p } };
    let mh = app.hover == Some((1, 99));
    let more_fg = if mh { t::FG } else { t::FG2 };
    let more_btn = button(container(row![crate::icons::icon_rot("chevR", 16.0, more_fg, ang), tx(crate::i18n::text("Mais"), 13.5, more_fg)].spacing(t::SP_3).align_y(Vertical::Center)).center_y(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fixed(if app.p.compact { 26.0 } else { 32.0 }))
        .padding(pad(0.0, t::SP_25, 0.0, t::SP_25))
        .on_press(Msg::ToggleMore)
        .style(nav_style(false));
    nav = nav.push(mouse_area(more_btn).on_enter(Msg::Hover(Some((1, 99)))).on_exit(Msg::Hover(None)));
    if app.more {
        for (i, (v, ic, l)) in MORE.iter().enumerate() {
            nav = nav.push(nav_item(app, *v, ic, l, 10 + i));
        }
    }
    let _ = more_item;

    // Como no Claude: primeiro os projetos (cada um abre e mostra suas conversas), depois os recentes.
    let mut list = column![].spacing(0);
    let head = |label: &'static str, msg: Option<Msg>| -> El<'_> {
        let l = txf(crate::i18n::text(label).to_uppercase(), 11.0, t::FG3, t::UI_MED);
        match msg {
            Some(m) => button(l).padding(pad(t::SP_45, t::SP_25, t::SP_1, t::SP_25)).on_press(m).style(|_, _| button::Style { text_color: t::FG3, ..Default::default() }).into(),
            None => container(l).padding(pad(t::SP_45, t::SP_25, t::SP_1, t::SP_25)).into(),
        }
    };
    if !app.projects.is_empty() {
        list = list.push(head("Projetos", Some(Msg::Go(View::Projetos))));
        for p in &app.projects {
            let aberto = app.side_proj.contains(&p.n);
            let mine: Vec<usize> = app.convs.iter().enumerate().filter(|(_, c)| c.proj == p.n).map(|(i, _)| i).collect();
            let fg = if aberto { t::FG } else { t::FG2 };
            let linha = row![icon("folder", 16.0, fg), tx(ell(&p.n, 160.0, 13.5), 13.5, fg), grow(), icon(if aberto { "chevD" } else { "chevR" }, 14.0, t::FG3)].spacing(t::SP_3).align_y(Vertical::Center);
            list = list.push(
                button(container(linha).center_y(Length::Fill)).width(Length::Fill).height(Length::Fixed(if app.p.compact { 26.0 } else { 32.0 })).padding(pad(0.0, t::SP_25, 0.0, t::SP_25)).on_press(Msg::SideProj(p.n.clone())).style(nav_style(false)),
            );
            if aberto {
                for i in mine {
                    list = list.push(container(conv_item(app, i)).padding(pad(0.0, 0.0, 0.0, t::SP_5)));
                }
            }
        }
    }
    list = list.push(head("Recentes", None));
    let ordem: [fn(&crate::data::Conv) -> bool; 5] = [|c| c.pinned, |c| !c.pinned && c.day == "Hoje", |c| !c.pinned && c.day == "Ontem", |c| !c.pinned && c.day == "7 dias", |c| !c.pinned && c.day == "Mais antigos"];
    let mut any = false;
    for f in ordem {
        for (i, _) in app.convs.iter().enumerate().filter(|(_, c)| f(c)) {
            any = true;
            list = list.push(conv_item(app, i));
        }
    }
    if !any {
        list = list.push(container(tx(crate::i18n::text("Nenhuma conversa ainda. Comece uma nova."), 13.0, t::FG3)).padding(t::SP_25));
    }
    let scroll = scrollable(list.padding(pad(0.0, t::SP_2, t::SP_2, t::SP_2))).direction(scrollable::Direction::Vertical(thin_bar())).style(thin_scroll).height(Length::Fill);
    let scroll = container(scroll).padding(pad(0.0, 0.0, 0.0, 0.0)).width(Length::Fill).height(Length::Fill);

    let mica = app.mica_ativo;
    let sidebar_width = if drawer { 300.0f32.min(app.win.width * 0.86) } else { t::SIDE_W };
    let label_width = (sidebar_width - 144.0).max(24.0);
    let profile_name = if app.p.name.trim().is_empty() { app.p.call.trim() } else { app.p.name.trim() };
    let display_name = if app.p.call.trim().is_empty() { if profile_name.is_empty() { crate::i18n::text("Conta") } else { profile_name } } else { app.p.call.trim() };
    let mut initials: String = profile_name.split_whitespace().filter_map(|part| part.chars().next()).flat_map(char::to_uppercase).take(2).collect();
    if initials.is_empty() { initials.push('?'); }
    let account_open = app.pop == Some(Pop::Account);
    let identity = container(txf(ell(display_name, label_width, 13.5), 13.5, t::FG, t::UI_MED)).width(Length::Fill).clip(true);
    let me_btn = button(container(
        row![
            avatar_view(app.p.avatar.as_deref(), &initials, 32.0),
            identity,
        ]
        .spacing(t::SP_25)
        .align_y(Vertical::Center),
    ).center_y(Length::Fill))
    .width(Length::Fill)
    .height(Length::Fixed(48.0))
    .padding(pad(0.0, t::SP_2, 0.0, t::SP_2))
    .on_press(Msg::Pop(Pop::Account))
    .style(move |_, st| button::Style { background: if account_open { Some(Background::Color(t::SEL)) } else if matches!(st, button::Status::Hovered | button::Status::Pressed) { Some(Background::Color(t::HOVER)) } else { None }, text_color: t::FG, border: Border { radius: t::R_CTRL.into(), ..Default::default() }, shadow: Default::default(), snap: true });
    let me: El = Popover::new(tip(me_btn, profile_name), menus::account_menu(app), account_open).above(true).on_dismiss(Msg::ClosePop).into();
    let foot = column![hline(), sp_h(t::SP_2), row![container(me).width(Length::Fill), tip(ib_sz("gear", 40.0, 18.0, Some(Msg::OpenSettings(None)), false), crate::i18n::text("Configurações (Ctrl ,)"))].spacing(t::SP_15).align_y(Vertical::Center)];

    container(column![top, container(nav).padding(pad(0.0, t::SP_2, 0.0, t::SP_2)), scroll, container(foot).padding(pad(0.0, t::SP_2, t::SP_2, t::SP_2))].spacing(0))
        .width(Length::Fixed(sidebar_width))
        .height(Length::Fill)
        .padding(pad(0.0, 0.0, 0.0, 0.0))
        .style(move |_| container::Style { background: Some(if mica { t::alpha(t::SIDE, 0.78) } else { t::SIDE }.into()), ..Default::default() })
        .into()
}

fn conv_item(app: &App, i: usize) -> El<'_> {
    let c = &app.convs[i];
    let cur = app.view == View::Chat && app.conv == Some(i);
    let mut title = row![].spacing(t::SP_15).align_y(Vertical::Center);
    match c.origin {
        Some(Origin::Rotina) => title = title.push(icon("clock", 12.0, t::FG3)),
        Some(Origin::Telegram) => title = title.push(icon("send2", 12.0, t::FG3)),
        None => {}
    }
    title = title.push(tx(ell(&c.title, 190.0, 13.5), 13.5, t::FG));
    let ind: El = match c.state {
        ConvState::Pending => dot_halo(t::SIGNAL, t::SIGNAL_SOFT),
        ConvState::Running => spinner(app.spin, 12.0),
        ConvState::Unread => dot_el(t::ACCENT, 6.0),
        ConvState::Normal => sp_w(0.0),
    };
    let pad_v = if app.p.compact { 4.0 } else { 7.0 };
    let body = row![column![title].width(Length::Fill), container(ind).center_y(Length::Shrink)].spacing(t::SP_2).align_y(Vertical::Center);
    button(body)
        .width(Length::Fill)
        .padding(pad(pad_v, t::SP_25, pad_v, t::SP_25))
        .on_press(Msg::OpenConv(i))
        .style(move |_, st| button::Style {
            background: if cur { Some(Background::Color(t::SEL)) } else if matches!(st, button::Status::Hovered) { Some(Background::Color(t::HOVER)) } else { None },
            text_color: t::FG,
            border: Border { radius: t::R_CTRL.into(), ..Default::default() },
            shadow: Default::default(),
            snap: true,
        })
        .into()
}
