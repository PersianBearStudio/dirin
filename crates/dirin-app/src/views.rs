use iced::widget::{
    button, checkbox, column, container, image, progress_bar, row, scrollable, space, text,
    text_editor, text_input, Row,
};
use iced::{Alignment, Color, ContentFit, Element, Font, Length, Padding};

use dirin_core::diagnose::{Check, PortInfo};
use dirin_core::engine;
use dirin_core::hostops::Probe;
use dirin_core::router;

use crate::i18n::{fmt_size, login_label, router_reason, t, tr_core, Lang};
use crate::icons::{self, IconKind};
use crate::theme::{self, BannerKind, ButtonKind, Palette, ThemeMode};
use crate::{
    App, BoolKey, CodeModal, ConfirmKind, GuideData, GuideModal, Message, Modal, Page, SettingKey,
    ToastKind,
};

const SIDEBAR_WIDTH: f32 = 236.0;

fn regular() -> Font {
    Font::with_name(theme::UI_FONT_FAMILY)
}

fn semibold() -> Font {
    Font {
        weight: iced::font::Weight::Semibold,
        ..regular()
    }
}

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..regular()
    }
}

fn mono() -> Font {
    Font::MONOSPACE
}

fn dot<'a>(color: Color, size: f32) -> Element<'a, Message> {
    container(space::horizontal())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn card<'a>(pal: Palette, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(20)
        .width(Length::Fill)
        .style(theme::card_style(pal))
        .into()
}

fn soft_card<'a>(pal: Palette, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(14)
        .width(Length::Fill)
        .style(theme::soft_card_style(pal))
        .into()
}

fn banner<'a>(pal: Palette, kind: BannerKind, title: String, body: String) -> Element<'a, Message> {
    let title_color = match kind {
        BannerKind::Good => pal.good,
        BannerKind::Warn => pal.warn,
        BannerKind::Bad => pal.bad,
        BannerKind::Info => pal.accent,
    };
    container(
        column![
            text(title).size(13).font(semibold()).color(title_color),
            text(body).size(12).color(pal.text),
        ]
        .spacing(4),
    )
    .padding([11, 14])
    .width(Length::Fill)
    .style(theme::banner_style(pal, kind))
    .into()
}

fn help_icon<'a>(pal: Palette, tip: impl Into<String>) -> Element<'a, Message> {
    let tip = tip.into();
    let mark = container(text("?").size(11).font(bold()).color(pal.muted))
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(pal.card_alt)),
            text_color: Some(pal.muted),
            border: iced::Border {
                color: pal.border_strong,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        });
    let tip_box = container(
        text(tip)
            .size(12)
            .color(pal.text)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .padding(10)
    .max_width(300);
    iced::widget::tooltip(mark, tip_box, iced::widget::tooltip::Position::Top)
        .gap(6)
        .padding(0)
        .delay(std::time::Duration::from_millis(120))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(pal.card)),
            text_color: Some(pal.text),
            border: iced::Border {
                color: pal.border_strong,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn section_header<'a>(
    pal: Palette,
    title: impl Into<String>,
    tip: impl Into<String>,
    size: u32,
) -> Element<'a, Message> {
    row![
        text(title.into())
            .size(size)
            .font(semibold())
            .color(pal.text),
        help_icon(pal, tip),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn section_header_row<'a>(
    pal: Palette,
    title: impl Into<String>,
    tip: impl Into<String>,
    size: u32,
) -> Row<'a, Message> {
    row![
        text(title.into())
            .size(size)
            .font(semibold())
            .color(pal.text),
        help_icon(pal, tip),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Length::Fill)
}

fn chip<'a>(pal: Palette, label: String, tone: BannerKind) -> Element<'a, Message> {
    let color = match tone {
        BannerKind::Good => pal.good,
        BannerKind::Warn => pal.warn,
        BannerKind::Bad => pal.bad,
        BannerKind::Info => pal.accent,
    };
    container(text(label).size(11).font(semibold()).color(color))
        .padding([3, 9])
        .style(theme::chip_style(pal, tone))
        .into()
}

fn btn<'a>(
    pal: Palette,
    label: String,
    kind: ButtonKind,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(text(label).size(13).font(semibold()))
        .padding([9, 15])
        .style(theme::button_style(pal, kind))
        .on_press_maybe(message)
        .into()
}

fn btn_icon<'a>(
    pal: Palette,
    kind_icon: IconKind,
    label: String,
    kind: ButtonKind,
    message: Option<Message>,
) -> Element<'a, Message> {
    let fg = match kind {
        ButtonKind::Primary => pal.on_accent,
        ButtonKind::Danger => pal.bad,
        ButtonKind::Ghost | ButtonKind::Subtle => pal.text,
        ButtonKind::Secondary => pal.text,
    };
    let content = row![
        icons::icon(kind_icon, fg, 15.0),
        text(label).size(13).font(semibold()).color(fg)
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    button(content)
        .padding([9, 14])
        .style(theme::button_style(pal, kind))
        .on_press_maybe(message)
        .into()
}

fn icon_btn<'a>(
    pal: Palette,
    kind_icon: IconKind,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(icons::icon(kind_icon, pal.text, 17.0))
        .padding(9)
        .style(theme::button_style(pal, ButtonKind::Ghost))
        .on_press_maybe(message)
        .into()
}

fn input<'a>(
    pal: Palette,
    placeholder: &str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_input)
        .padding([9, 11])
        .size(13)
        .width(Length::Fill)
        .style(theme::input_style(pal))
        .into()
}

fn label<'a>(pal: Palette, value: String) -> Element<'a, Message> {
    text(value).size(12).color(pal.muted).into()
}

fn kv<'a>(pal: Palette, key: String, value: String) -> Element<'a, Message> {
    row![
        text(key)
            .size(12)
            .color(pal.muted)
            .width(Length::FillPortion(2)),
        text(value)
            .size(12)
            .color(pal.text)
            .width(Length::FillPortion(3)),
    ]
    .spacing(10)
    .into()
}

fn code_box<'a>(pal: Palette, value: String) -> Element<'a, Message> {
    container(text(value).size(12).font(mono()).color(pal.text))
        .padding([10, 12])
        .width(Length::Fill)
        .style(theme::input_container_style(pal))
        .into()
}

fn display_code(value: &str) -> String {
    if value.chars().count() <= 48 {
        return value.to_string();
    }
    let chars: Vec<char> = value.chars().collect();
    chars
        .chunks(56)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn copyable_value<'a>(pal: Palette, value: String, label_text: String) -> Element<'a, Message> {
    let copy_message = Message::Copy(value.clone());
    let shown = display_code(&value);
    row![
        container(text(shown).size(12).font(mono()).color(pal.text))
            .padding([10, 12])
            .width(Length::Fill)
            .style(theme::input_container_style(pal)),
        btn_icon(
            pal,
            IconKind::Copy,
            label_text,
            ButtonKind::Secondary,
            Some(copy_message)
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn field<'a>(
    pal: Palette,
    label_text: String,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    column![label(pal, label_text), control.into()]
        .spacing(5)
        .width(Length::Fill)
        .into()
}

fn check_row<'a>(app: &'a App, pal: Palette, check: &Check) -> Element<'a, Message> {
    let (icon_kind, color, bg) = match check.level.as_str() {
        "ok" => (IconKind::Check, pal.good, pal.good_soft),
        "warn" => (IconKind::Warning, pal.warn, pal.warn_soft),
        "bad" => (IconKind::Close, pal.bad, pal.bad_soft),
        _ => (IconKind::Info, pal.muted, pal.muted_soft(pal)),
    };
    let badge = container(icons::icon(icon_kind, color, 14.0))
        .padding(6)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        });
    let mut body = column![
        text(tr_core(app.lang, &check.title))
            .size(13)
            .font(semibold())
            .color(pal.text),
        text(tr_core(app.lang, &check.detail))
            .size(12)
            .color(pal.muted),
    ]
    .spacing(2);
    if !check.hint.is_empty() {
        body = body.push(
            text(tr_core(app.lang, &check.hint))
                .size(11)
                .color(pal.accent),
        );
    }
    row![badge, body.width(Length::Fill)]
        .spacing(10)
        .align_y(Alignment::Start)
        .into()
}

trait MutedSoft {
    fn muted_soft(&self, pal: Palette) -> Color;
}

impl MutedSoft for Palette {
    fn muted_soft(&self, _pal: Palette) -> Color {
        Color::from_rgba(self.muted.r, self.muted.g, self.muted.b, 0.12)
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = theme::palette(app.theme_mode.is_dark());
    let sidebar = sidebar(app, &pal);
    let main = container(
        column![topbar(app, &pal), toast_bar(app, &pal), body(app, &pal),]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::app_bg(pal));
    let layout: Row<'_, Message> = if app.lang.is_fa() {
        row![main, sidebar]
    } else {
        row![sidebar, main]
    };
    container(layout)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::app_bg(pal))
        .into()
}

fn sidebar<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let brand = {
        let texts = column![
            text(t(app.lang, "Dirin", "دیرین"))
                .size(21)
                .font(bold())
                .color(pal.text),
            text(t(app.lang, "Your own network", "شبکهٔ خودت، از هر جا"))
                .size(11)
                .color(pal.muted),
        ]
        .spacing(1);
        if app.lang.is_fa() {
            row![texts, icons::logo(38.0)]
                .spacing(10)
                .align_y(Alignment::Center)
        } else {
            row![icons::logo(38.0), texts]
                .spacing(10)
                .align_y(Alignment::Center)
        }
    };

    let mut nav = column![].spacing(3);
    for page in Page::ALL {
        let active = app.page == page;
        let icon_kind = page_icon(page);
        let color = if active { pal.accent } else { pal.muted };
        let icon = icons::icon(icon_kind, color, 18.0);
        let mut title = page.title(app.lang);
        if page == Page::Messenger && app.unread > 0 {
            title = format!("{title}  ({})", app.unread);
        }
        let label = text(title)
            .size(13)
            .font(if active { semibold() } else { regular() })
            .color(if active { pal.accent } else { pal.text });
        let content: Row<'_, Message> = if app.lang.is_fa() {
            row![label.width(Length::Fill), icon]
        } else {
            row![icon, label.width(Length::Fill)]
        }
        .spacing(10)
        .align_y(Alignment::Center);
        nav = nav.push(
            button(content)
                .width(Length::Fill)
                .padding([9, 10])
                .style(theme::nav_button_style(pal, active))
                .on_press(Message::Navigate(page)),
        );
    }

    let tunnel_up = app.snap.tunnel_up;
    let guest_up = app.guest_tunnel.up;
    let tunnel_color = if tunnel_up || guest_up {
        pal.good
    } else {
        pal.faint
    };
    let tunnel_text = if tunnel_up {
        t(app.lang, "Hosting is on", "میزبانی روشن است")
    } else if guest_up {
        t(app.lang, "Connected to host", "وصل به میزبان")
    } else {
        t(app.lang, "Tunnel is off", "تونل خاموش است")
    };
    let messenger_text = if app.messenger_running {
        t(app.lang, "Messenger is on", "پیام‌رسان روشن است")
    } else {
        t(app.lang, "Messenger is off", "پیام‌رسان خاموش است")
    };
    let status = soft_card(
        pal,
        column![
            row![
                dot(tunnel_color, 8.0),
                text(tunnel_text).size(11).color(pal.text)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                dot(
                    if app.messenger_running {
                        pal.good
                    } else {
                        pal.faint
                    },
                    8.0
                ),
                text(messenger_text).size(11).color(pal.text)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(7),
    );

    let mut footer = column![text(format!("Dirin {}", app.info.version))
        .size(11)
        .color(pal.muted),]
    .spacing(5);
    if app.info.windows_beta {
        footer = footer.push(chip(
            pal,
            t(app.lang, "Windows Beta", "ویندوز بتا"),
            BannerKind::Warn,
        ));
    } else {
        footer = footer.push(text(app.platform_label()).size(11).color(pal.faint));
    }

    container(
        column![
            brand,
            space::vertical().height(16),
            nav,
            space::vertical(),
            status,
            footer
        ]
        .spacing(8)
        .height(Length::Fill),
    )
    .width(Length::Fixed(SIDEBAR_WIDTH))
    .height(Length::Fill)
    .padding([18, 14])
    .style(theme::sidebar_bg(pal))
    .into()
}

fn page_icon(page: Page) -> IconKind {
    match page {
        Page::Dashboard => IconKind::Dashboard,
        Page::Host => IconKind::Hosting,
        Page::Join => IconKind::Join,
        Page::People => IconKind::People,
        Page::Messenger => IconKind::Messenger,
        Page::Diagnostics => IconKind::Diagnostics,
        Page::Settings => IconKind::Settings,
        Page::About => IconKind::Info,
    }
}

fn topbar<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let title_block = column![
        text(app.page.title(app.lang))
            .size(23)
            .font(bold())
            .color(pal.text),
        text(app.page.subtitle(app.lang)).size(12).color(pal.muted),
    ]
    .spacing(3)
    .width(Length::Fill);
    let busy_text = app.busy.clone().map(|b| text(b).size(11).color(pal.warn));
    let lang_label = if app.lang.is_fa() {
        "English".to_string()
    } else {
        "فارسی".to_string()
    };
    let lang_btn = button(
        row![
            icons::icon(IconKind::Globe, pal.text, 15.0),
            text(lang_label).size(12).font(semibold()).color(pal.text)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([7, 11])
    .style(theme::button_style(pal, ButtonKind::Ghost))
    .on_press(Message::ToggleLang);
    let theme_icon = if app.theme_mode.is_dark() {
        IconKind::Sun
    } else {
        IconKind::Moon
    };
    let theme_btn = icon_btn(pal, theme_icon, Some(Message::ToggleTheme));
    let refresh_btn = btn_icon(
        pal,
        IconKind::Refresh,
        t(app.lang, "Refresh", "به‌روزرسانی"),
        ButtonKind::Secondary,
        Some(Message::RefreshAll),
    );
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    if let Some(text_busy) = busy_text {
        actions = actions.push(text_busy);
    }
    actions = actions.push(lang_btn).push(theme_btn).push(refresh_btn);
    let content: Row<'_, Message> = if app.lang.is_fa() {
        row![actions, title_block]
    } else {
        row![title_block, actions]
    }
    .spacing(16)
    .align_y(Alignment::Center);
    container(content)
        .padding([18, 24])
        .width(Length::Fill)
        .into()
}

fn toast_bar<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    if let Some(toast) = &app.toast {
        let kind = match toast.kind {
            ToastKind::Info => BannerKind::Info,
            ToastKind::Good => BannerKind::Good,
            ToastKind::Warn => BannerKind::Warn,
            ToastKind::Bad => BannerKind::Bad,
        };
        return container(
            container(
                text(toast.text.clone())
                    .size(12)
                    .font(semibold())
                    .color(pal.text),
            )
            .padding([8, 14])
            .width(Length::Fill)
            .style(theme::banner_style(pal, kind)),
        )
        .padding(Padding {
            top: 0.0,
            right: 24.0,
            bottom: 8.0,
            left: 24.0,
        })
        .into();
    }
    space::vertical().height(0).into()
}

fn body<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let content: Element<'a, Message> = if app.modal.is_some() {
        modal_view(app, &pal)
    } else {
        match app.page {
            Page::Dashboard => dashboard(app, &pal),
            Page::Host => host_page(app, &pal),
            Page::Join => join_page(app, &pal),
            Page::People => people_page(app, &pal),
            Page::Messenger => messenger_page(app, &pal),
            Page::Diagnostics => diagnostics_page(app, &pal),
            Page::Settings => settings_page(app, &pal),
            Page::About => about_page(app, &pal),
        }
    };
    container(content)
        .padding(Padding {
            top: 0.0,
            right: 24.0,
            bottom: 24.0,
            left: 24.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn dashboard<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    if app.loading && !app.dash_loaded {
        return centered_loading(app, &pal);
    }
    let up = app.snap.tunnel_up;
    let guest_up = app.guest_tunnel.up;
    let active = up || guest_up;
    let checks = app.current_checks();
    let (headline, detail) = dirin_core::diagnose::headline(&checks);
    let online = app.snap.peers.iter().filter(|p| p.online).count();
    let total = app.snap.peers.len();

    let (title, sub) = if up {
        (
            t(app.lang, "Hosting is active", "میزبانی فعال است"),
            t(
                app.lang,
                &format!(
                    "{online} of {total} devices online{}",
                    if app.snap.public.ip.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", app.snap.public.ip)
                    }
                ),
                &format!(
                    "{} از {} دستگاه آنلاین{}",
                    online,
                    total,
                    if app.snap.public.ip.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", app.snap.public.ip)
                    }
                ),
            ),
        )
    } else if guest_up {
        (
            t(app.lang, "Connected to the host", "به میزبان وصل هستی"),
            format!(
                "{}:{} · {}",
                app.guest_profile.endpoint,
                app.guest_profile.port,
                if app.guest_tunnel.online {
                    t(app.lang, "link is up", "ارتباط برقرار است")
                } else {
                    t(app.lang, "waiting for handshake", "در انتظار هندشیک")
                }
            ),
        )
    } else {
        (
            t(app.lang, "Your network is off", "شبکه‌ات هنوز روشن نیست"),
            t(
                app.lang,
                "Start hosting on this computer, or connect to a host with a code.",
                "روی این کامپیوتر میزبانی را شروع کن یا با یک کد به میزبان وصل شو.",
            ),
        )
    };

    let primary_action = if up {
        btn_icon(
            pal,
            IconKind::Stop,
            t(app.lang, "Stop hosting", "توقف میزبانی"),
            ButtonKind::Danger,
            Some(Message::HostStop),
        )
    } else {
        btn_icon(
            pal,
            IconKind::Play,
            t(app.lang, "Start hosting", "شروع میزبانی"),
            ButtonKind::Primary,
            Some(Message::HostStart),
        )
    };
    let mut hero_actions = column![primary_action].spacing(8);
    if !guest_up {
        hero_actions = hero_actions.push(btn_icon(
            pal,
            IconKind::Join,
            t(app.lang, "Connect to a host", "اتصال به میزبان"),
            ButtonKind::Secondary,
            Some(Message::Navigate(Page::Join)),
        ));
    }
    hero_actions = hero_actions.push(btn_icon(
        pal,
        IconKind::Messenger,
        t(app.lang, "Open messenger", "بازکردن پیام‌رسان"),
        ButtonKind::Ghost,
        Some(Message::Navigate(Page::Messenger)),
    ));

    let hero_info = column![
        text(title).size(24).font(bold()).color(pal.text),
        text(sub).size(13).color(pal.muted),
        row![
            chip(
                pal,
                if up {
                    t(app.lang, "Host", "میزبان")
                } else if guest_up {
                    t(app.lang, "Guest", "مهمان")
                } else {
                    t(app.lang, "Offline", "خاموش")
                },
                if active {
                    BannerKind::Good
                } else {
                    BannerKind::Info
                }
            ),
            chip(
                pal,
                if app.messenger_running {
                    t(app.lang, "Messenger on", "پیام‌رسان روشن")
                } else {
                    t(app.lang, "Messenger off", "پیام‌رسان خاموش")
                },
                if app.messenger_running {
                    BannerKind::Good
                } else {
                    BannerKind::Info
                }
            ),
            if app.snap.cgnat {
                chip(pal, "CGNAT".into(), BannerKind::Warn)
            } else {
                space::horizontal().width(0).into()
            },
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    ]
    .spacing(9)
    .width(Length::Fill);
    let hero_row: Row<'_, Message> = if app.lang.is_fa() {
        row![hero_actions, hero_info]
    } else {
        row![hero_info, hero_actions]
    }
    .spacing(20)
    .align_y(Alignment::Center);

    let mut col = column![card(pal, hero_row)].spacing(14);

    let vpn_names = if app.snap.vpn.interfaces.is_empty() {
        String::new()
    } else {
        format!(" ({})", app.snap.vpn.interfaces.join(", "))
    };
    let vpn_route = if app.snap.vpn.default_via_vpn && !app.snap.vpn.default_iface.is_empty() {
        format!(" · default route: {}", app.snap.vpn.default_iface)
    } else {
        String::new()
    };
    let (vpn_title, vpn_body) = if app.snap.vpn.active {
        (
            t(app.lang, "VPN detected", "VPN شناسایی شد"),
            t(
                app.lang,
                &format!(
                    "Dirin noticed VPN/TUN-like interface{vpn_names}{vpn_route}. This is only what Dirin sees, not proof. If you use a VPN, you can turn it off yourself before hosting or refreshing the IP so your real public IP is used."
                ),
                &format!(
                    "دیرین رابط شبیه VPN/تونل{vpn_names}{vpn_route} دید. این فقط چیزی است که دیرین می‌بیند و قطعی نیست. اگر VPN داری، می‌توانی خودت قبل از میزبانی یا بررسی IP خاموشش کنی تا IP واقعی استفاده شود."
                ),
            ),
        )
    } else {
        (
            t(app.lang, "VPN detection", "تشخیص VPN"),
            t(
                app.lang,
                "No VPN/TUN-like interface was detected. This is only a hint and can miss a VPN or proxy; if you use a VPN, turn it off yourself before hosting or refreshing the IP so your real public IP is used.",
                "هیچ رابط شبیه VPN/تونل شناسایی نشد. این فقط یک نشانه است و ممکن است VPN یا پروکسی را از دست بدهد؛ اگر VPN داری، خودت قبل از میزبانی یا بررسی IP خاموشش کن تا IP واقعی استفاده شود.",
            ),
        )
    };
    col = col.push(banner(pal, BannerKind::Info, vpn_title, vpn_body));

    let public_ip = if app.snap.public.ip.is_empty() {
        "—".to_string()
    } else {
        app.snap.public.ip.clone()
    };
    let public_hint = if !app.snap.public.error.is_empty() {
        tr_core(app.lang, &app.snap.public.error)
    } else if app.snap.cgnat {
        t(
            app.lang,
            "This address is behind CGNAT; port forwarding alone will not work.",
            "این آدرس پشت CGNAT است؛ فوروارد پورت به‌تنهایی کافی نیست.",
        )
    } else {
        t(
            app.lang,
            "Your home internet IP. If a VPN is on, this may be the VPN address.",
            "IP اینترنت خانهٔ تو. اگر VPN روشن باشد، ممکن است این آدرس VPN باشد.",
        )
    };
    let ip_card = stat_card(
        app,
        pal,
        t(app.lang, "Public IP", "IP عمومی"),
        public_ip,
        public_hint,
        Some(t(
            app.lang,
            "Your home internet IP. If a VPN is on, refreshing may show the VPN address instead. If this address is behind CGNAT, incoming connections need more than port forwarding.",
            "IP اینترنت خانهٔ تو. اگر VPN روشن باشد، بررسی دوباره ممکن است آدرس VPN را نشان دهد. اگر این آدرس پشت CGNAT باشد، اتصال ورودی به فوروارد پورت تنها کافی نیست.",
        )),
        Some((
            t(app.lang, "Refresh IP", "بررسی دوبارهٔ IP"),
            if app.busy.is_none() {
                Some(Message::RefreshIp)
            } else {
                None
            },
        )),
        true,
    );
    let tunnel_card = stat_card(
        app,
        pal,
        t(app.lang, "Tunnel", "تونل"),
        if active {
            t(app.lang, "Active", "فعال")
        } else {
            t(app.lang, "Off", "خاموش")
        },
        format!(
            "{} · {} {}",
            app.snap.local.iface,
            t(app.lang, "port", "پورت"),
            app.settings.port
        ),
        Some(t(
            app.lang,
            "The WireGuard tunnel Dirin runs for hosting. It carries private network and messenger traffic.",
            "تونل WireGuard که دیرین برای میزبانی اجرا می‌کند. ترافیک شبکهٔ خصوصی و پیام‌رسان از آن عبور می‌کند.",
        )),
        None,
        false,
    );
    let peers_card = stat_card(
        app,
        pal,
        t(app.lang, "Devices", "دستگاه‌ها"),
        format!("{online} / {total}"),
        format!(
            "{} · {}",
            app.snap.lan_cidr,
            if online > 0 {
                t(app.lang, "online now", "آنلاین")
            } else {
                t(app.lang, "none online", "کسی آنلاین نیست")
            }
        ),
        Some(t(
            app.lang,
            "People and devices you added to your private network, and whether they are online right now.",
            "افراد و دستگاه‌هایی که به شبکهٔ خصوصی اضافه کردی، و اینکه الان آنلاین هستند یا نه.",
        )),
        None,
        false,
    );
    let messenger_card = stat_card(
        app,
        pal,
        t(app.lang, "Messenger", "پیام‌رسان"),
        if app.messenger_running {
            t(app.lang, "On", "روشن")
        } else {
            t(app.lang, "Off", "خاموش")
        },
        if app.messenger_running {
            t(
                app.lang,
                &format!("{} contacts", app.contacts.len()),
                &format!("{} مخاطب", app.contacts.len()),
            )
        } else if app.settings.messenger_enabled {
            t(app.lang, "Starts with the tunnel", "با تونل روشن می‌شود")
        } else {
            t(app.lang, "Turned off in Settings", "در تنظیمات خاموش است")
        },
        Some(t(
            app.lang,
            "Chat, files, calls and screen sharing over the tunnel. It starts with the tunnel when enabled.",
            "گفتگو، فایل، تماس و اشتراک صفحه روی تونل. اگر فعال باشد با تونل روشن می‌شود.",
        )),
        None,
        false,
    );
    col = col.push(
        row![ip_card, tunnel_card, peers_card, messenger_card]
            .spacing(12)
            .height(Length::Shrink),
    );

    let mut left = column![].spacing(14);
    let quick = if up {
        column![
            section_header(
                pal,
                t(app.lang, "Share with people", "با دیگران به اشتراک بگذار"),
                t(
                    app.lang,
                    "D1 is a short address-only code for an existing guest; D2 is the full per-person code with keys and settings. Share codes only with the device owner.",
                    "D1 یک کد کوتاه فقط شامل آدرس برای مهمان موجود است؛ D2 کد کامل هر فرد با کلیدها و تنظیمات است. کد را فقط با صاحب دستگاه به اشتراک بگذار.",
                ),
                15,
            ),
            label(
                pal,
                t(
                    app.lang,
                    "Send this address code (D1) to someone you trust, or create a full D2 code in People.",
                    "این کد آدرس (D1) را برای فرد مطمئن بفرست یا در «افراد» کد کامل D2 بساز."
                )
            ),
            if app.host_state.endpoint.is_empty() && app.snap.code.is_empty() {
                banner(
                    pal,
                    BannerKind::Warn,
                    t(app.lang, "Public IP is not available yet", "هنوز IP عمومی آماده نیست"),
                    t(
                        app.lang,
                        "Check your internet, then press Refresh IP.",
                        "اینترنت را بررسی کن و بعد «بررسی دوبارهٔ IP» را بزن."
                    ),
                )
            } else {
                copyable_value(
                    pal,
                    if app.snap.code.is_empty() {
                        app.host_state.endpoint.clone()
                    } else {
                        app.snap.code.clone()
                    },
                    t(app.lang, "Copy", "کپی"),
                )
            },
            row![
                btn_icon(
                    pal,
                    IconKind::People,
                    t(app.lang, "Create D2 codes", "ساخت کد D2"),
                    ButtonKind::Secondary,
                    Some(Message::Navigate(Page::People)),
                ),
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Open client bundle", "ساخت بستهٔ کلاینت"),
                    ButtonKind::Ghost,
                    Some(Message::OpenBundle),
                ),
            ]
            .spacing(8),
        ]
        .spacing(10)
    } else {
        let mut steps = column![
            section_header(
                pal,
                t(app.lang, "Get started in 3 steps", "در ۳ مرحله شروع کن"),
                t(
                    app.lang,
                    "1) Add a person, 2) Start hosting, 3) Open the tunnel port on the router. Dirin guides each step.",
                    "۱) یک نفر اضافه کن، ۲) میزبانی را روشن کن، ۳) پورت تونل را روی روتر باز کن. دیرین در هر مرحله راهنمایی می‌کند.",
                ),
                15,
            ),
        ]
        .spacing(10);
        steps = steps.push(step_row(
            app,
            pal,
            "1",
            t(app.lang, "Add a person", "یک نفر اضافه کن"),
            t(
                app.lang,
                "Each person gets their own connection code.",
                "هر نفر کد اتصال مخصوص خودش را می‌گیرد.",
            ),
            Some((
                t(app.lang, "Open People", "رفتن به افراد"),
                Message::Navigate(Page::People),
            )),
        ));
        steps = steps.push(step_row(
            app,
            pal,
            "2",
            t(app.lang, "Start hosting", "میزبانی را روشن کن"),
            t(
                app.lang,
                "This opens the tunnel and asks for administrator approval once.",
                "تونل را بالا می‌آورد و یک بار دسترسی مدیر می‌خواهد.",
            ),
            Some((
                t(app.lang, "Start hosting", "شروع میزبانی"),
                Message::HostStart,
            )),
        ));
        steps = steps.push(step_row(
            app,
            pal,
            "3",
            t(app.lang, "Open the port", "پورت را باز کن"),
            t(
                app.lang,
                "Dirin tries UPnP/NAT-PMP automatically and gives a real guide if the router refuses.",
                "دیرین UPnP/NAT-PMP را خودکار امتحان می‌کند و اگر روتر قبول نکرد راهنمای واقعی می‌دهد.",
            ),
            Some((
                t(app.lang, "Hosting", "میزبانی"),
                Message::Navigate(Page::Host),
            )),
        ));
        steps.into()
    };
    left = left.push(card(pal, quick));

    let mut right = column![].spacing(14);
    let check_items: Vec<Element<'_, Message>> = checks
        .iter()
        .take(4)
        .map(|c| check_row(app, pal, c))
        .collect();
    let mut checks_col = column![
        row![
            section_header_row(
                pal,
                t(app.lang, "Connection status", "وضعیت اتصال"),
                t(
                    app.lang,
                    "A quick summary of tunnel, public IP, port and firewall checks. Open Diagnostics to see every check.",
                    "خلاصهٔ وضعیت تونل، IP عمومی، پورت و فایروال. برای دیدن همهٔ بررسی‌ها به «عیب‌یابی» برو.",
                ),
                15,
            ),
            chip(
                pal,
                tr_core(app.lang, &headline),
                if checks.iter().any(|c| c.level == "bad") {
                    BannerKind::Bad
                } else if checks
                    .iter()
                    .any(|c| c.level == "warn" || c.level == "unknown")
                {
                    BannerKind::Warn
                } else {
                    BannerKind::Good
                }
            ),
        ]
        .align_y(Alignment::Center),
        text(tr_core(app.lang, &detail)).size(12).color(pal.muted),
    ]
    .spacing(9);
    for item in check_items {
        checks_col = checks_col.push(item);
    }
    checks_col = checks_col.push(btn(
        pal,
        t(app.lang, "See all checks", "مشاهدهٔ همهٔ بررسی‌ها"),
        ButtonKind::Ghost,
        Some(Message::Navigate(Page::Diagnostics)),
    ));
    right = right.push(card(pal, checks_col));

    let dashboard_cards: Row<'_, Message> = if app.lang.is_fa() {
        row![right, left]
    } else {
        row![left, right]
    }
    .spacing(14);
    col = col.push(dashboard_cards);

    let peers_list: Element<'_, Message> = if app.snap.peers.is_empty() {
        container(
            column![
                text(t(app.lang, "No one added yet", "هنوز کسی اضافه نشده"))
                    .size(14)
                    .font(semibold())
                    .color(pal.text),
                text(t(
                    app.lang,
                    "Add a person to create their private connection code.",
                    "یک نفر اضافه کن تا کد اتصال خصوصی‌اش ساخته شود."
                ))
                .size(12)
                .color(pal.muted),
                btn_icon(
                    pal,
                    IconKind::Plus,
                    t(app.lang, "Add a person", "افزودن فرد"),
                    ButtonKind::Primary,
                    Some(Message::Navigate(Page::People)),
                ),
            ]
            .spacing(8),
        )
        .padding(8)
        .into()
    } else {
        let mut list = column![].spacing(8);
        for peer in &app.snap.peers {
            let status_chip = if peer.online {
                chip(pal, t(app.lang, "Online", "آنلاین"), BannerKind::Good)
            } else if peer.enabled {
                chip(pal, t(app.lang, "Offline", "آفلاین"), BannerKind::Info)
            } else {
                chip(pal, t(app.lang, "Disabled", "غیرفعال"), BannerKind::Bad)
            };
            let row_content = row![
                dot(
                    if peer.online {
                        pal.good
                    } else if peer.enabled {
                        pal.faint
                    } else {
                        pal.bad
                    },
                    9.0
                ),
                column![
                    text(peer.name.clone())
                        .size(13)
                        .font(semibold())
                        .color(pal.text),
                    text(format!("{} · {}", peer.ip, peer.state()))
                        .size(11)
                        .font(mono())
                        .color(pal.muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                status_chip,
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            list = list.push(row_content);
        }
        list.into()
    };
    col = col.push(card(
        pal,
        column![
            row![
                section_header_row(
                    pal,
                    t(app.lang, "Devices on your network", "دستگاه‌های شبکهٔ تو"),
                    t(
                        app.lang,
                        "Each person or device gets its own WireGuard key and tunnel address. You can disable or remove access at any time.",
                        "هر فرد یا دستگاه کلید WireGuard و آدرس تونل مخصوص خودش را دارد. هر وقت بخواهی می‌توانی دسترسی‌اش را غیرفعال یا حذف کنی.",
                    ),
                    15,
                ),
                btn(
                    pal,
                    t(app.lang, "Manage people", "مدیریت افراد"),
                    ButtonKind::Ghost,
                    Some(Message::Navigate(Page::People)),
                ),
            ]
            .align_y(Alignment::Center),
            peers_list,
        ]
        .spacing(10),
    ));

    scrollable(col)
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn stat_card<'a>(
    _app: &'a App,
    pal: Palette,
    label_text: String,
    value: String,
    hint: String,
    tip: Option<String>,
    action: Option<(String, Option<Message>)>,
    mono_value: bool,
) -> Element<'a, Message> {
    let mut label_row = row![text(label_text).size(11).color(pal.muted)]
        .spacing(5)
        .align_y(Alignment::Center);
    if let Some(tip) = tip {
        label_row = label_row.push(help_icon(pal, tip));
    }
    let mut content = column![
        label_row,
        text(value)
            .size(if mono_value { 16 } else { 20 })
            .font(if mono_value { mono() } else { bold() })
            .color(pal.text),
        text(hint).size(11).color(pal.muted),
    ]
    .spacing(4);
    if let Some((action_label, message)) = action {
        content = content.push(btn_icon(
            pal,
            IconKind::Refresh,
            action_label,
            ButtonKind::Secondary,
            message,
        ));
    }
    container(content)
        .padding(16)
        .width(Length::FillPortion(1))
        .style(theme::card_style(pal))
        .into()
}

fn step_row<'a>(
    _app: &'a App,
    pal: Palette,
    number: &'static str,
    title: String,
    body: String,
    action: Option<(String, Message)>,
) -> Element<'a, Message> {
    let num = container(text(number).size(12).font(bold()).color(pal.accent))
        .padding([4, 9])
        .style(theme::chip_style(pal, BannerKind::Info));
    let mut info = column![
        text(title).size(13).font(semibold()).color(pal.text),
        text(body).size(11).color(pal.muted),
    ]
    .spacing(2)
    .width(Length::Fill);
    if let Some((label_text, msg)) = action {
        info = info.push(btn(pal, label_text, ButtonKind::Secondary, Some(msg)));
    }
    row![num, info].spacing(10).align_y(Alignment::Start).into()
}

fn centered_loading<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    container(
        column![
            icons::logo(46.0),
            text(t(app.lang, "Checking your network…", "در حال بررسی شبکه…"))
                .size(15)
                .color(pal.text),
            text(t(
                app.lang,
                "Looking up the public IP and tunnel status.",
                "IP عمومی و وضعیت تونل بررسی می‌شود."
            ))
            .size(12)
            .color(pal.muted),
        ]
        .spacing(12)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

fn host_d2_card<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let endpoint = if !app.host_state.endpoint.is_empty() {
        app.host_state.endpoint.clone()
    } else if !app.snap.public.ip.is_empty() {
        app.snap.public.ip.clone()
    } else {
        String::new()
    };
    let peers = app.host_state.enabled_peers();
    let mut content = column![
        section_header(
            pal,
            t(
                app.lang,
                "Guest connection codes (D2)",
                "کدهای اتصال مهمان (D2)",
            ),
            t(
                app.lang,
                "Each D2 code contains one person's private key, tunnel address and settings. Send it privately; anyone with the code can connect as that person.",
                "هر کد D2 کلید خصوصی، آدرس تونل و تنظیمات یک نفر را دارد. آن را خصوصی بفرست؛ هر کسی که کد را داشته باشد می‌تواند به‌جای همان فرد وصل شود.",
            ),
            15,
        ),
        label(
            pal,
            t(
                app.lang,
                "Each person has their own D2 code because it contains that device's private key and tunnel address. Copy it here and send it privately — you do not need to open People.",
                "هر نفر کد D2 مخصوص خودش را دارد چون کلید خصوصی و آدرس تونل همان دستگاه داخلش است. همین‌جا کپی کن و خصوصی بفرست — لازم نیست به «افراد» بروی.",
            ),
        ),
        column![
            label(pal, t(app.lang, "Add a person (name)", "افزودن فرد (نام)")),
            row![
                input(
                    pal,
                    t(app.lang, "e.g. Sara's laptop", "مثلاً لپ‌تاپ سارا").as_str(),
                    app.peer_name_input.as_str(),
                    Message::PeerNameChanged,
                ),
                btn_icon(
                    pal,
                    IconKind::Plus,
                    t(app.lang, "Add person", "افزودن فرد"),
                    ButtonKind::Primary,
                    Some(Message::PeerAdd),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(5),
    ]
    .spacing(9);
    if peers.is_empty() {
        content = content.push(label(
            pal,
            t(
                app.lang,
                "No people yet. Add a name above and their private D2 code is created here immediately.",
                "هنوز کسی اضافه نشده. نام را بالا وارد کن تا کد D2 اختصاصی‌اش همین‌جا ساخته شود.",
            ),
        ));
    } else if endpoint.is_empty() {
        content = content.push(banner(
            pal,
            BannerKind::Info,
            t(
                app.lang,
                "Set the host address first",
                "اول آدرس میزبان را تنظیم کن",
            ),
            t(
                app.lang,
                "Start hosting or refresh the public IP, or set the host address above; then every person's D2 code appears here.",
                "میزبانی را شروع کن یا IP عمومی را بررسی کن، یا آدرس میزبان را بالا تنظیم کن؛ بعد کد D2 هر نفر اینجا نمایش داده می‌شود.",
            ),
        ));
    } else {
        let mut list = column![].spacing(8);
        for peer in peers {
            let mut item = row![
                dot(pal.accent, 8.0),
                column![
                    text(peer.name.clone())
                        .size(13)
                        .font(semibold())
                        .color(pal.text),
                    text(format!(
                        "{} · {}…",
                        peer.ip,
                        peer.id.chars().take(12).collect::<String>()
                    ))
                    .size(11)
                    .font(mono())
                    .color(pal.muted),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            match engine::profile_code(&app.settings, &app.host_state, peer, &endpoint) {
                Ok(code) => {
                    item = item
                        .push(btn_icon(
                            pal,
                            IconKind::External,
                            t(app.lang, "Show", "نمایش"),
                            ButtonKind::Ghost,
                            Some(Message::PeerCode {
                                id: peer.id.clone(),
                            }),
                        ))
                        .push(btn_icon(
                            pal,
                            IconKind::Copy,
                            t(app.lang, "Copy D2", "کپی D2"),
                            ButtonKind::Primary,
                            Some(Message::Copy(code)),
                        ));
                }
                Err(error) => {
                    item = item.push(label(pal, tr_core(app.lang, &error)));
                }
            }
            list = list.push(item);
        }
        content = content.push(list);
    }
    card(pal, content)
}

fn host_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    if app.loading && !app.dash_loaded {
        return centered_loading(app, &pal);
    }
    let up = app.snap.tunnel_up;
    let mut col = column![].spacing(14);

    let control = column![
        row![
            section_header_row(
                pal,
                t(app.lang, "Host tunnel", "تونل میزبان"),
                t(
                    app.lang,
                    "Hosting turns on the WireGuard tunnel, forwarding and firewall rules. Starting or applying may ask for administrator approval.",
                    "میزبانی تونل WireGuard، فوروارد و قوانین فایروال را روشن می‌کند. شروع یا اعمال ممکن است دسترسی مدیر بخواهد.",
                ),
                16,
            ),
            chip(
                pal,
                if up {
                    t(app.lang, "Active", "فعال")
                } else {
                    t(app.lang, "Off", "خاموش")
                },
                if up { BannerKind::Good } else { BannerKind::Info }
            ),
        ]
        .align_y(Alignment::Center),
        banner(
            pal,
            if up { BannerKind::Good } else { BannerKind::Info },
            if up {
                t(app.lang, "Hosting is on", "میزبانی روشن است")
            } else {
                t(app.lang, "Hosting is off", "میزبانی خاموش است")
            },
            if up {
                t(
                    app.lang,
                    "The WireGuard tunnel is up and enabled people can connect.",
                    "تونل WireGuard بالاست و افراد فعال می‌توانند وصل شوند.",
                )
            } else if app.host_state.enabled_peers().is_empty() {
                t(
                    app.lang,
                    "Add at least one person first. Starting hosting may ask for administrator approval to configure WireGuard and the firewall.",
                    "اول حداقل یک نفر اضافه کن. شروع میزبانی ممکن است برای تنظیم WireGuard و فایروال دسترسی مدیر بخواهد.",
                )
            } else {
                t(
                    app.lang,
                    "The WireGuard tunnel is off. Start hosting to turn it on; it may ask for administrator approval.",
                    "تونل WireGuard خاموش است. برای روشن کردنش «شروع میزبانی» را بزن؛ ممکن است دسترسی مدیر بخواهد.",
                )
            },
        ),
        row![
            if up {
                btn_icon(
                    pal,
                    IconKind::Stop,
                    t(app.lang, "Stop hosting", "توقف میزبانی"),
                    ButtonKind::Danger,
                    Some(Message::HostStop),
                )
            } else {
                btn_icon(
                    pal,
                    IconKind::Play,
                    t(app.lang, "Start hosting", "شروع میزبانی"),
                    ButtonKind::Primary,
                    Some(Message::HostStart),
                )
            },
            btn_icon(
                pal,
                IconKind::Refresh,
                t(app.lang, "Re-apply / repair firewall", "اعمال دوباره / تعمیر فایروال"),
                ButtonKind::Secondary,
                if app.busy.is_none() {
                    Some(Message::HostStart)
                } else {
                    None
                },
            ),
            btn_icon(
                pal,
                IconKind::External,
                t(app.lang, "Client bundle", "بستهٔ کلاینت"),
                ButtonKind::Ghost,
                Some(Message::OpenBundle),
            ),
        ]
        .spacing(8),
        label(
            pal,
            t(
                app.lang,
                &format!(
                    "Dirin only opens UDP {} for the tunnel and TCP {} on the tunnel interface; ports 80 and 443 stay closed.",
                    app.settings.port, app.settings.messenger_port
                ),
                &format!(
                    "دیرین فقط UDP {} برای تونل و TCP {} را روی رابط تونل باز می‌کند؛ پورت‌های ۸۰ و ۴۴۳ بسته می‌مانند.",
                    app.settings.port, app.settings.messenger_port
                ),
            ),
        ),
    ]
    .spacing(11);
    col = col.push(card(pal, control));

    let tunnel_info = column![
        section_header(
            pal,
            t(app.lang, "Tunnel details", "اطلاعات تونل"),
            t(
                app.lang,
                "The interface, port, subnet, host address and public endpoint guests use to connect.",
                "رابط، پورت، شبکه، آدرس میزبان و Endpoint عمومی که مهمان‌ها برای اتصال استفاده می‌کنند.",
            ),
            15,
        ),
        kv(pal, t(app.lang, "Interface", "رابط"), app.settings.interface.clone()),
        kv(pal, t(app.lang, "UDP port", "پورت UDP"), app.settings.port.to_string()),
        kv(pal, t(app.lang, "Subnet", "شبکه"), app.settings.subnet.clone()),
        kv(pal, t(app.lang, "Host address", "آدرس میزبان"), app.settings.host_ip.clone()),
        kv(pal, t(app.lang, "Public IP", "IP عمومی"), if app.snap.public.ip.is_empty() { "—".into() } else { app.snap.public.ip.clone() }),
        kv(pal, t(app.lang, "Endpoint", "Endpoint"), if app.host_state.endpoint.is_empty() { "—".into() } else { app.host_state.endpoint.clone() }),
        kv(pal, t(app.lang, "Local IP", "IP محلی"), if app.snap.local.ip.is_empty() { "—".into() } else { app.snap.local.ip.clone() }),
        kv(pal, t(app.lang, "Gateway", "درگاه"), if app.snap.local.gateway.is_empty() { "—".into() } else { app.snap.local.gateway.clone() }),
        kv(
            pal,
            t(app.lang, "Status", "وضعیت"),
            if up {
                t(app.lang, "Tunnel is up", "تونل فعال است")
            } else {
                t(app.lang, "Tunnel is off", "تونل خاموش است")
            },
        ),
        if app.snap.cgnat {
            banner(
                pal,
                BannerKind::Warn,
                "CGNAT".into(),
                t(
                    app.lang,
                    "Your public IP is in the CGNAT range. Home router port forwarding is not enough; ask your ISP for a public IP or use a relay.",
                    "IP عمومی در محدودهٔ CGNAT است. فوروارد پورت روتر خانه کافی نیست؛ از ISP IP عمومی بخواه یا از رله استفاده کن.",
                ),
            )
        } else {
            space::vertical().height(0).into()
        },
        if app.snap.endpoint_changed {
            banner(
                pal,
                BannerKind::Warn,
                t(app.lang, "Public IP changed", "IP عمومی تغییر کرد"),
                t(
                    app.lang,
                    "Configs and codes were updated with the new address; send the new code to your guest.",
                    "کانفیگ‌ها و کدها با آدرس جدید به‌روز شدند؛ کد جدید را برای مهمانت بفرست.",
                ),
            )
        } else {
            space::vertical().height(0).into()
        },
    ]
    .spacing(9);

    let router_card = host_router_card(app, &pal);
    let info_row: Row<'_, Message> = if app.lang.is_fa() {
        row![card(pal, router_card), card(pal, tunnel_info)]
    } else {
        row![card(pal, tunnel_info), card(pal, router_card)]
    }
    .spacing(14);
    col = col.push(info_row);

    let host_code = if app.snap.code.is_empty() {
        String::new()
    } else {
        app.snap.code.clone()
    };
    let mut address_card = column![
        section_header(
            pal,
            t(app.lang, "Host address and codes", "آدرس میزبان و کدها"),
            t(
                app.lang,
                "The host address is your public IP or a DDNS hostname. Update it here and Dirin rebuilds D1/D2 codes and configs with the new address.",
                "آدرس میزبان IP عمومی یا یک نام DDNS است. اینجا به‌روزش کن تا دیرین کدهای D1/D2 و کانفیگ‌ها را با آدرس جدید بسازد.",
            ),
            15,
        ),
        label(
            pal,
            t(
                app.lang,
                "The IP is not permanent. Edit the host address here (or use DDNS) and the D1/D2 codes and configs are rebuilt with the new address.",
                "IP ثابت نیست. آدرس میزبان را اینجا عوض کن (یا از DDNS استفاده کن) تا کدهای D1/D2 و کانفیگ‌ها با آدرس جدید ساخته شوند.",
            ),
        ),
        row![
            input(
                pal,
                t(app.lang, "Host IPv4 or hostname", "IPv4 یا نام میزبان").as_str(),
                app.endpoint_input.as_str(),
                Message::EndpointInputChanged,
            ),
            btn_icon(
                pal,
                IconKind::Check,
                t(app.lang, "Update address", "به‌روزرسانی آدرس"),
                ButtonKind::Primary,
                if app.busy.is_none() {
                    Some(Message::EndpointApply)
                } else {
                    None
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(9);
    if !host_code.is_empty() {
        address_card = address_card.push(
            column![
                label(pal, t(app.lang, "Address code (D1)", "کد آدرس (D1)")),
                copyable_value(pal, host_code, t(app.lang, "Copy D1", "کپی D1")),
                label(
                    pal,
                    t(
                        app.lang,
                        "D1 only carries the IPv4 address and port for updating an existing guest; it has no keys or other settings. For a new person send their D2 code from the Guest connection codes card below.",
                        "کد D1 فقط آدرس IPv4 و پورت را برای به‌روز کردن مهمان موجود دارد؛ کلید یا تنظیمات دیگری ندارد. برای فرد جدید کد D2 او را از کارت «کدهای اتصال مهمان» پایین‌تر بفرست.",
                    ),
                ),
            ]
            .spacing(5),
        );
    } else if !app.endpoint_input.trim().is_empty()
        && app
            .endpoint_input
            .trim()
            .parse::<std::net::Ipv4Addr>()
            .is_err()
    {
        address_card = address_card.push(banner(
            pal,
            BannerKind::Info,
            t(app.lang, "D1 needs an IPv4 address", "کد D1 به آدرس IPv4 نیاز دارد"),
            t(
                app.lang,
                "D1 is IPv4-only. With a hostname/DDNS, send the D2 code from People — D2 supports hostnames and carries every setting.",
                "کد D1 فقط IPv4 را پشتیبانی می‌کند. با نام میزبان/DDNS کد D2 را از «افراد» بفرست — D2 نام میزبان را پشتیبانی می‌کند و همهٔ تنظیمات را دارد.",
            ),
        ));
    } else {
        address_card = address_card.push(banner(
            pal,
            BannerKind::Info,
            t(app.lang, "No address code yet", "هنوز کد آدرس آماده نیست"),
            t(
                app.lang,
                "Start hosting or refresh the public IP; the code appears as soon as an address is known.",
                "میزبانی را شروع کن یا IP عمومی را بررسی کن؛ به‌محض مشخص شدن آدرس، کد ساخته می‌شود.",
            ),
        ));
    }
    if !app.host_state.host_public.is_empty() {
        address_card = address_card.push(
            column![
                label(pal, t(app.lang, "Host public key", "کلید عمومی میزبان")),
                copyable_value(
                    pal,
                    app.host_state.host_public.clone(),
                    t(app.lang, "Copy key", "کپی کلید"),
                ),
            ]
            .spacing(5),
        );
    }
    address_card = address_card.push(
        row![
            btn_icon(
                pal,
                IconKind::People,
                t(app.lang, "Manage people", "مدیریت افراد"),
                ButtonKind::Secondary,
                Some(Message::Navigate(Page::People)),
            ),
            btn_icon(
                pal,
                IconKind::External,
                t(
                    app.lang,
                    "Build Dirin-Client folder",
                    "ساخت پوشهٔ Dirin-Client"
                ),
                ButtonKind::Ghost,
                Some(Message::OpenBundle),
            ),
        ]
        .spacing(8),
    );
    col = col.push(card(pal, address_card));
    col = col.push(card(pal, host_d2_card(app, &pal)));
    col = col.push(card(pal, firewall_card(app, &pal)));

    scrollable(col)
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn host_router_card<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let port_info = &app.port_info;
    let router_addr = if app.snap.local.gateway.is_empty() {
        app.settings.router_address.clone()
    } else {
        app.snap.local.gateway.clone()
    };
    let mut content = column![
        row![
            section_header_row(
                pal,
                t(app.lang, "Router and port", "روتر و پورت"),
                t(
                    app.lang,
                    "Dirin tries UPnP/NAT-PMP to open the tunnel UDP port on your router. If the router refuses, use the manual guide for exact values and vendor steps.",
                    "دیرین با UPnP/NAT-PMP پورت UDP تونل را روی روتر باز می‌کند. اگر روتر قبول نکند، راهنمای دستی مقادیر دقیق و مراحل برند را نشان می‌دهد.",
                ),
                15,
            ),
            chip(
                pal,
                if app.settings.manage_router {
                    t(app.lang, "Automatic on", "مدیریت خودکار روشن")
                } else {
                    t(app.lang, "Manual", "دستی")
                },
                if app.settings.manage_router {
                    BannerKind::Good
                } else {
                    BannerKind::Info
                }
            ),
        ]
        .align_y(Alignment::Center),
        kv(pal, t(app.lang, "Router", "آدرس روتر"), router_addr),
        kv(
            pal,
            t(app.lang, "This computer", "این کامپیوتر"),
            if app.snap.local.ip.is_empty() {
                "—".into()
            } else {
                app.snap.local.ip.clone()
            }
        ),
        kv(
            pal,
            t(app.lang, "Tunnel port", "پورت تونل"),
            format!("{} / UDP", app.settings.port)
        ),
    ]
    .spacing(8);
    if port_info.tried && port_info.opened {
        content = content.push(banner(
            pal,
            BannerKind::Good,
            t(app.lang, "Port is open", "پورت باز است"),
            format!(
                "{} {}",
                t(app.lang, "Opened with", "باز شد با"),
                if port_info.method.is_empty() {
                    "automatic".into()
                } else {
                    port_info.method.clone()
                }
            ),
        ));
    } else if port_info.tried {
        let reason = router_reason(app.lang, &port_info.reason);
        content = content.push(banner(
            pal,
            BannerKind::Warn,
            t(
                app.lang,
                "Automatic opening failed",
                "بازکردن خودکار جواب نداد",
            ),
            format!(
                "{}{}",
                reason,
                if port_info.router.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", port_info.router)
                }
            ),
        ));
    }
    content = content
        .push(
            row![
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Open port automatically", "بازکردن خودکار پورت"),
                    ButtonKind::Primary,
                    if app.busy.is_none() {
                        Some(Message::RouterOpen)
                    } else {
                        None
                    },
                ),
                btn_icon(
                    pal,
                    IconKind::Info,
                    t(app.lang, "Manual guide", "راهنمای دستی"),
                    ButtonKind::Secondary,
                    Some(Message::RouterGuide),
                ),
            ]
            .spacing(8),
        )
        .push(
            row![btn_icon(
                pal,
                IconKind::Shield,
                if app.router_check_busy {
                    t(app.lang, "Checking router…", "در حال بررسی روتر…")
                } else {
                    t(app.lang, "Check router settings", "بررسی تنظیمات روتر")
                },
                ButtonKind::Ghost,
                if app.router_check_busy {
                    None
                } else {
                    Some(Message::RouterCheck)
                },
            ),]
            .spacing(8),
        );
    if let Some(check) = &app.router_check {
        let text_check = router_check_text(app.lang, check);
        let tone = if check.mapped == Some(true) {
            BannerKind::Good
        } else if check.double_nat || check.mapped == Some(false) {
            BannerKind::Warn
        } else {
            BannerKind::Info
        };
        content = content.push(banner(
            pal,
            tone,
            t(app.lang, "Router check result", "نتیجهٔ بررسی روتر"),
            text_check,
        ));
    }
    content.push(label(
        pal,
        t(
            app.lang,
            "If the router has no UPnP/NAT-PMP or refuses, the guide shows exact values and verified vendor steps.",
            "اگر روتر UPnP/NAT-PMP نداشته باشد یا قبول نکند، راهنما مقادیر دقیق و مراحل مستند برند را نشان می‌دهد.",
        ),
    ))
    .into()
}

fn firewall_card<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let mut content = column![
        section_header_row(
            pal,
            t(app.lang, "Firewall and forwarding", "فایروال و فوروارد"),
            t(
                app.lang,
                "Check whether Dirin's firewall rules are really open, or apply them. Apply runs the admin repair: WireGuard config, IP forwarding, firewall rules and tunnel. If it fails, Dirin shows exact commands to run manually.",
                "بررسی کن قوانین فایروال دیرین واقعاً باز هستند یا نه، یا آن‌ها را اعمال کن. اعمال، تعمیر مدیر را اجرا می‌کند: کانفیگ WireGuard، فوروارد IP، قوانین فایروال و تونل. اگر ناموفق بود، دیرین دستورهای دقیق دستی را نشان می‌دهد.",
            ),
            15,
        ),
        row![
            btn_icon(
                pal,
                IconKind::Shield,
                if app.busy.is_some() {
                    t(app.lang, "Checking…", "در حال بررسی…")
                } else {
                    t(app.lang, "Check firewall (admin)", "بررسی فایروال (مدیر)")
                },
                ButtonKind::Secondary,
                if app.busy.is_none() {
                    Some(Message::FirewallProbe)
                } else {
                    None
                },
            ),
            btn_icon(
                pal,
                IconKind::Check,
                if app.busy.is_some() {
                    t(app.lang, "Applying…", "در حال اعمال…")
                } else {
                    t(app.lang, "Apply rules (admin)", "اعمال قوانین (مدیر)")
                },
                ButtonKind::Primary,
                if app.busy.is_none() {
                    Some(Message::FirewallApply)
                } else {
                    None
                },
            ),
        ]
        .spacing(8),
        kv(
            pal,
            t(app.lang, "Firewall manager", "مدیر فایروال"),
            if app.firewall_manager.is_empty() {
                "—".into()
            } else {
                app.firewall_manager.clone()
            },
        ),
    ]
    .spacing(9);
    if let Some(result) = &app.firewall_apply {
        if result.ok {
            content = content.push(banner(
                pal,
                BannerKind::Good,
                t(app.lang, "Firewall rules applied", "قوانین فایروال اعمال شد"),
                t(
                    app.lang,
                    "The admin helper finished. The results below show the current firewall, forwarding and tunnel state.",
                    "هلپر مدیر کار را تمام کرد. نتیجه‌های پایین وضعیت فعلی فایروال، فوروارد و تونل را نشان می‌دهند.",
                ),
            ));
        } else {
            let mut body = tr_core(app.lang, &result.error);
            let failed: Vec<String> = result
                .steps
                .iter()
                .filter(|s| !s.ok)
                .map(|s| {
                    let msg = tr_core(app.lang, &s.message);
                    if msg.is_empty() {
                        s.name.clone()
                    } else {
                        format!("{}: {msg}", s.name)
                    }
                })
                .collect();
            if !failed.is_empty() {
                body = format!("{body} · {}", failed.join(" · "));
            }
            content = content.push(banner(
                pal,
                BannerKind::Bad,
                t(
                    app.lang,
                    "Could not apply firewall rules",
                    "اعمال قوانین فایروال ممکن نشد",
                ),
                body,
            ));
        }
    }
    if let Some(probe) = &app.root_probe {
        content = content.push(probe_view(app, &pal, probe));
    } else if !app.root_error.is_empty() && app.firewall_apply.is_none() {
        let error = tr_core(app.lang, &app.root_error);
        content = content.push(banner(
            pal,
            BannerKind::Warn,
            t(
                app.lang,
                "Firewall check did not complete",
                "بررسی فایروال کامل نشد",
            ),
            error,
        ));
        content = content.push(firewall_help(app, &pal));
    } else if app.firewall_apply.is_none() {
        content = content.push(label(
            pal,
            t(
                app.lang,
                "Press Check firewall to see whether the rules Dirin needs are really open, or Apply rules to configure WireGuard, forwarding and the firewall. Both may ask for administrator approval.",
                "دکمهٔ «بررسی فایروال» را بزن تا ببینی قوانین لازم واقعاً باز هستند یا نه، یا «اعمال قوانین» را بزن تا WireGuard، فوروارد و فایروال تنظیم شوند. هر دو ممکن است دسترسی مدیر بخواهند.",
            ),
        ));
    }
    let show_manual = app
        .firewall_apply
        .as_ref()
        .map(|result| !result.ok)
        .unwrap_or(false)
        || (app.firewall_apply.is_none() && !app.root_error.is_empty());
    if show_manual {
        content = content.push(firewall_manual_guide(app, &pal));
    }
    if !app.planned_rules.is_empty() {
        content = content.push(label(
            pal,
            t(
                app.lang,
                "Rules Dirin manages",
                "قوانینی که دیرین مدیریت می‌کند",
            ),
        ));
        content = content.push(code_box(pal, app.planned_rules.join("\n")));
    }
    content.into()
}

fn probe_view<'a>(app: &'a App, pal: &Palette, probe: &Probe) -> Element<'a, Message> {
    let pal = *pal;
    let mut col = column![].spacing(7);
    let bool_text = |v: bool, lang: Lang| {
        if v {
            t(lang, "Yes", "بله")
        } else {
            t(lang, "No", "خیر")
        }
    };
    col = col
        .push(kv(
            pal,
            "IP forwarding".into(),
            bool_text(probe.ip_forward, app.lang),
        ))
        .push(kv(
            pal,
            t(app.lang, "Firewall", "فایروال"),
            if probe.firewall.is_empty() {
                "—".into()
            } else {
                probe.firewall.clone()
            },
        ))
        .push(kv(
            pal,
            t(app.lang, "Tunnel UDP port open", "پورت UDP تونل باز"),
            bool_text(probe.firewall_ttl, app.lang),
        ))
        .push(kv(
            pal,
            t(app.lang, "LAN forwarding", "فوروارد LAN"),
            bool_text(probe.firewall_forwarded, app.lang),
        ))
        .push(kv(
            pal,
            t(app.lang, "WireGuard service", "سرویس WireGuard"),
            format!(
                "{} · {}",
                if probe.service_active {
                    t(app.lang, "active", "فعال")
                } else {
                    t(app.lang, "inactive", "غیرفعال")
                },
                if probe.service_enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            ),
        ))
        .push(kv(
            pal,
            t(app.lang, "Tunnel interface", "رابط تونل"),
            if probe.interface_running {
                t(app.lang, "Up", "بالا")
            } else {
                t(app.lang, "Down", "پایین")
            },
        ))
        .push(kv(
            pal,
            t(app.lang, "Config matches", "تنظیمات یکسان"),
            bool_text(probe.config_matches, app.lang),
        ));
    if !probe.errors.is_empty() {
        col = col.push(banner(
            pal,
            BannerKind::Bad,
            t(app.lang, "Firewall errors", "خطاهای فایروال"),
            probe
                .errors
                .iter()
                .map(|e| tr_core(app.lang, e))
                .collect::<Vec<_>>()
                .join(" · "),
        ));
    }
    col.into()
}

fn firewall_help<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let text_help = t(
        app.lang,
        "How to make the check work: approve the polkit password prompt when it appears. On Linux the helper uses pkexec; if no prompt appears, install polkit (for example polkit-gnome or the KDE polkit agent) and try again. On Windows approve the UAC prompt.",
        "برای درست کار کردن بررسی: پنجرهٔ رمز polkit را که ظاهر می‌شود تأیید کن. در لینوکس هلپر از pkexec استفاده می‌کند؛ اگر پنجره‌ای نیامد، polkit را نصب کن (مثلاً polkit-gnome یا عامل polkit در KDE) و دوباره امتحان کن. در ویندوز پنجرهٔ UAC را تأیید کن.",
    );
    banner(
        pal,
        BannerKind::Info,
        t(
            app.lang,
            "Why it failed and what to do",
            "چرا ناموفق بود و چه کار کنی",
        ),
        text_help,
    )
}

fn firewall_manual_guide<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let manager = if !app.firewall_manager.is_empty() {
        app.firewall_manager.as_str()
    } else {
        app.root_probe
            .as_ref()
            .map(|probe| probe.firewall.as_str())
            .unwrap_or("")
    };
    let plan = engine::plan_for(&app.settings, &app.host_state, &app.snap.lan_cidr);
    let commands = dirin_core::hostops::manual_firewall_commands(&plan, manager);
    let body = if cfg!(windows) {
        t(
            app.lang,
            "Open PowerShell or Command Prompt as Administrator and run these commands. If a rule already exists, skip that line. Then press Check firewall again.",
            "PowerShell یا Command Prompt را به‌عنوان مدیر باز کن و این دستورها را اجرا کن. اگر قانونی از قبل وجود داشت، از آن خط بگذر. بعد دوباره «بررسی فایروال» را بزن.",
        )
    } else {
        t(
            app.lang,
            "Open a terminal and run these commands one by one (sudo asks for your password). If a line says a rule already exists, skip it. Then press Check firewall again.",
            "ترمینال را باز کن و این دستورها را خط به خط اجرا کن (sudo رمز می‌خواهد). اگر خطی گفت قانون از قبل وجود دارد، از آن بگذر. بعد دوباره «بررسی فایروال» را بزن.",
        )
    };
    let manager_note = if manager.is_empty() {
        t(
            app.lang,
            "No firewall manager was detected; use the commands for the firewall you have.",
            "مدیر فایروالی شناسایی نشد؛ دستورهای فایروالی را که داری استفاده کن.",
        )
    } else {
        t(
            app.lang,
            &format!("Detected firewall: {manager}."),
            &format!("فایروال شناسایی‌شده: {manager}."),
        )
    };
    column![
        banner(
            pal,
            BannerKind::Info,
            t(
                app.lang,
                "How to apply the firewall rules manually",
                "چطور قوانین فایروال را دستی اعمال کنی",
            ),
            format!("{body} {manager_note}"),
        ),
        code_box(pal, commands.join("\n")),
        row![btn_icon(
            pal,
            IconKind::Copy,
            t(app.lang, "Copy commands", "کپی دستورها"),
            ButtonKind::Secondary,
            Some(Message::Copy(commands.join("\n"))),
        )]
        .spacing(8),
    ]
    .spacing(8)
    .into()
}

fn router_check_text(lang: Lang, check: &router::RouterCheck) -> String {
    if !lang.is_fa() {
        return check.message.clone();
    }
    let mut text = if check.upnp {
        match check.mapped {
            Some(true) => "UPnP می‌گوید این پورت UDP به این کامپیوتر فوروارد شده است.".to_string(),
            Some(false) if !check.mapped_to.is_empty() => format!(
                "UPnP می‌گوید این پورت به {} وصل شده، نه این کامپیوتر.",
                check.mapped_to
            ),
            Some(false) => "UPnP می‌گوید هنوز قانونی برای این پورت ساخته نشده است.".into(),
            None => "UPnP جواب داد اما خواندن قانون ممکن نشد.".into(),
        }
    } else if check.natpmp {
        "NAT-PMP در دسترس است اما وجود قانون را نمی‌تواند بخواند؛ با اتصال یک مهمان تست کن.".into()
    } else {
        "این روتر UPnP یا NAT-PMP ندارد، پس دیرین نمی‌تواند قانون را خودکار تأیید کند. از صفحهٔ وضعیت روتر و اتصال آزمایشی مهمان استفاده کن.".into()
    };
    if check.double_nat {
        text.push_str(&format!(
            " همچنین آدرس خارجی روتر ({}) با IP عمومی ({}) فرق دارد؛ یعنی دو NAT/CGNAT و فوروارد روی این روتر به‌تنهایی ممکن است کافی نباشد.",
            check.external_ip, check.public_ip
        ));
    }
    text
}

fn join_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    if app.loading && !app.dash_loaded {
        return centered_loading(app, &pal);
    }
    let g = &app.guest_profile;
    let up = app.guest_tunnel.up;
    let saved = dirin_core::guest::load_saved_config();
    let has_saved = !saved.trim().is_empty();

    let mut connect = column![
        section_header(
            pal,
            t(app.lang, "Connect to a host", "اتصال به میزبان"),
            t(
                app.lang,
                "Paste the D2 code from the host (recommended) or a dirin.conf file. Connecting asks for administrator approval and starts the messenger and LAN sharing.",
                "کد D2 میزبان (پیشنهادی) یا فایل dirin.conf را بچسبان. اتصال دسترسی مدیر می‌خواهد و پیام‌رسان و اشتراک LAN را شروع می‌کند.",
            ),
            16,
        ),
        label(
            pal,
            t(
                app.lang,
                "Paste a D2 code (everything is imported automatically) or the contents of dirin.conf.",
                "کد D2 (همهٔ تنظیمات خودکار وارد می‌شوند) یا متن کامل فایل dirin.conf را اینجا بچسبان.",
            ),
        ),
        text_editor(&app.join_content)
            .placeholder(t(
                app.lang,
                "D2… (complete profile) or dirin.conf",
                "D2… (پروفایل کامل) یا dirin.conf",
            ))
            .on_action(Message::JoinAction)
            .height(Length::Fixed(150.0))
            .padding(12)
            .style(theme::editor_style(pal)),
        row![
            btn_icon(
                pal,
                IconKind::External,
                t(app.lang, "Choose dirin.conf", "انتخاب فایل dirin.conf"),
                ButtonKind::Secondary,
                Some(Message::JoinPickFile),
            ),
            btn_icon(
                pal,
                IconKind::Join,
                t(app.lang, "Connect", "اتصال"),
                ButtonKind::Primary,
                if app.busy.is_none() {
                    Some(Message::JoinSubmit)
                } else {
                    None
                },
            ),
            if has_saved {
                btn_icon(
                    pal,
                    IconKind::Refresh,
                    t(app.lang, "Reconnect saved", "اتصال با تنظیمات ذخیره‌شده"),
                    ButtonKind::Ghost,
                    if app.busy.is_none() {
                        Some(Message::GuestReconnect)
                    } else {
                        None
                    },
                )
            } else {
                space::horizontal().width(0).into()
            },
        ]
        .spacing(8),
        banner(
            pal,
            BannerKind::Info,
            t(app.lang, "Administrator approval", "دسترسی مدیر"),
            t(
                app.lang,
                "Connecting needs administrator access (pkexec/sudo on Linux, UAC on Windows). After connecting, the messenger and LAN sharing start automatically.",
                "اتصال به دسترسی مدیر نیاز دارد (pkexec/sudo در لینوکس، UAC در ویندوز). بعد از اتصال، پیام‌رسان و اشتراک LAN خودکار شروع می‌شوند.",
            ),
        ),
    ]
    .spacing(10);

    if app.busy.is_some() {
        connect = connect.push(label(pal, app.busy.clone().unwrap_or_default()));
    }

    let mut status = column![row![
        section_header_row(
            pal,
            t(app.lang, "Guest status", "وضعیت مهمان"),
            t(
                app.lang,
                "Shows whether this computer is connected to the host, the tunnel interface and the latest handshake.",
                "نشان می‌دهد این کامپیوتر به میزبان وصل است یا نه، رابط تونل و آخرین تبادل کلید.",
            ),
            16,
        ),
        chip(
            pal,
            if up {
                t(app.lang, "Connected", "متصل")
            } else if g.ready() {
                t(app.lang, "Saved", "ذخیره‌شده")
            } else {
                t(app.lang, "Not set up", "تنظیم نشده")
            },
            if up {
                BannerKind::Good
            } else if g.ready() {
                BannerKind::Warn
            } else {
                BannerKind::Info
            }
        ),
    ]
    .align_y(Alignment::Center),]
    .spacing(9);
    if g.ready() {
        status = status.push(kv(
            pal,
            t(app.lang, "Host", "میزبان"),
            format!("{}:{}", g.endpoint, g.port),
        ));
        if !g.host_name.is_empty() {
            status = status.push(kv(
                pal,
                t(app.lang, "Host name", "نام میزبان"),
                g.host_name.clone(),
            ));
        }
        status = status.push(kv(
            pal,
            t(app.lang, "Tunnel address", "نشانی تونل"),
            if g.allowed.is_empty() {
                g.subnet.clone()
            } else {
                g.allowed.clone()
            },
        ));
        if !g.dns.is_empty() {
            status = status.push(kv(pal, t(app.lang, "DNS", "DNS"), g.dns.clone()));
        }
        status = status
            .push(kv(
                pal,
                t(app.lang, "Host public key", "کلید عمومی میزبان"),
                format!("{}…", g.host_public.chars().take(12).collect::<String>()),
            ))
            .push(kv(
                pal,
                t(app.lang, "Messenger", "پیام‌رسان"),
                if g.messenger_enabled {
                    format!("{} · {}", t(app.lang, "On", "روشن"), g.messenger_port)
                } else {
                    t(app.lang, "Off", "خاموش").to_string()
                },
            ))
            .push(kv(
                pal,
                t(app.lang, "Tunnel", "تونل"),
                if up {
                    t(app.lang, "Up", "بالا")
                } else {
                    t(app.lang, "Down", "پایین")
                },
            ))
            .push(
                row![
                    btn_icon(
                        pal,
                        IconKind::Refresh,
                        t(app.lang, "Reconnect", "اتصال مجدد"),
                        ButtonKind::Secondary,
                        if app.busy.is_none() && has_saved {
                            Some(Message::GuestReconnect)
                        } else {
                            None
                        },
                    ),
                    btn_icon(
                        pal,
                        IconKind::Stop,
                        t(app.lang, "Disconnect", "قطع اتصال"),
                        ButtonKind::Danger,
                        if up { Some(Message::GuestLeave) } else { None },
                    ),
                ]
                .spacing(8),
            );
    } else {
        status = status.push(label(
            pal,
            t(
                app.lang,
                "You have not joined a host yet. Get a D2 code from the host and paste it here.",
                "هنوز به میزبانی وصل نشده‌ای. کد D2 را از میزبان بگیر و اینجا بچسبان.",
            ),
        ));
    }

    let top_row: Row<'_, Message> = if app.lang.is_fa() {
        row![card(pal, status), card(pal, connect)]
    } else {
        row![card(pal, connect), card(pal, status)]
    }
    .spacing(14);

    let change = column![
        section_header(
            pal,
            t(
                app.lang,
                "Change host address without changing keys",
                "تغییر آدرس میزبان بدون تغییر کلیدها",
            ),
            t(
                app.lang,
                "Use D1 or IP:port to change only the host address and keep your keys. Paste a new D2 to refresh the whole profile, including DNS, messenger and other settings.",
                "با D1 یا IP:port فقط آدرس میزبان را عوض کن تا کلیدها بمانند. کد D2 جدید را بچسبان تا کل پروفایل، شامل DNS، پیام‌رسان و بقیهٔ تنظیمات، به‌روز شود.",
            ),
            15,
        ),
        label(
            pal,
            t(
                app.lang,
                "If the host's IP changed, enter the new D1 code or IP:port to change only the address, or paste a new D2 code to update the whole profile. D1/IP keep the keys; a D2 for the same person has the same keys and also refreshes DNS, messenger and other settings.",
                "اگر IP میزبان عوض شده، کد D1 جدید یا IP:port را وارد کن تا فقط آدرس عوض شود، یا کد D2 جدید را بچسبان تا کل پروفایل به‌روز شود. در حالت D1/IP کلیدها می‌مانند؛ کد D2 همان فرد همان کلیدها را دارد و DNS، پیام‌رسان و بقیهٔ تنظیمات را هم به‌روز می‌کند.",
            ),
        ),
        row![
            input(
                pal,
                t(app.lang, "D1…, D2… or 203.0.113.5:51820", "D1…، D2… یا 203.0.113.5:51820").as_str(),
                app.guest_change_input.as_str(),
                Message::GuestChangeInput,
            ),
            btn_icon(
                pal,
                IconKind::Check,
                t(app.lang, "Update and reconnect", "تغییر آدرس و اتصال مجدد"),
                ButtonKind::Secondary,
                if has_saved && app.busy.is_none() {
                    Some(Message::GuestChange)
                } else {
                    None
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(9);

    scrollable(column![top_row, card(pal, change)].spacing(14))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn people_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    if app.loading && !app.dash_loaded {
        return centered_loading(app, &pal);
    }
    let add_card =
        card(
            pal,
            column![
            section_header(
                pal,
                t(app.lang, "Add a person or device", "افزودن فرد یا دستگاه"),
                t(
                    app.lang,
                    "Each person gets a separate key and tunnel address. Add a name, then send that person their private D2 code from Hosting or People.",
                    "هر فرد کلید و آدرس تونل جداگانه می‌گیرد. یک نام اضافه کن، بعد کد D2 خصوصی‌اش را از «میزبانی» یا «افراد» بفرست.",
                ),
                16,
            ),
            row![
                field(
                    pal,
                    t(app.lang, "Name", "نام"),
                    input(
                        pal,
                        t(app.lang, "e.g. Sara's laptop", "مثلاً لپ‌تاپ سارا").as_str(),
                        app.peer_name_input.as_str(),
                        Message::PeerNameChanged,
                    ),
                ),
                field(
                    pal,
                    t(app.lang, "Tunnel address (optional)", "آدرس تونل (اختیاری)"),
                    input(
                        pal,
                        &format!("auto from {}", app.settings.subnet),
                        app.peer_ip_input.as_str(),
                        Message::PeerIpChanged,
                    ),
                ),
            ]
            .spacing(10),
            row![btn_icon(
                pal,
                IconKind::Plus,
                t(app.lang, "Add person", "افزودن فرد"),
                ButtonKind::Primary,
                Some(Message::PeerAdd),
            )],
            label(
                pal,
                t(
                    app.lang,
                    "After adding, press D2 code and send the full code privately to that person.",
                    "بعد از افزودن، دکمهٔ «کد D2» را بزن و کد کامل را خصوصی برای همان فرد بفرست.",
                ),
            ),
        ]
            .spacing(10),
        );

    let mut list = column![].spacing(8);
    if app.snap.peers.is_empty() {
        list = list.push(
            container(
                column![
                    text(t(app.lang, "No one added yet", "هنوز کسی اضافه نشده"))
                        .size(14)
                        .font(semibold())
                        .color(pal.text),
                    text(t(
                        app.lang,
                        "Add a device name above and share its D2 code.",
                        "نام دستگاه را بالا وارد کن و کد D2 آن را بفرست.",
                    ))
                    .size(12)
                    .color(pal.muted),
                ]
                .spacing(4),
            )
            .padding(10),
        );
    } else {
        for peer in &app.snap.peers {
            let status_chip = if peer.online {
                chip(pal, t(app.lang, "Online", "آنلاین"), BannerKind::Good)
            } else if peer.enabled {
                chip(pal, t(app.lang, "Offline", "آفلاین"), BannerKind::Info)
            } else {
                chip(pal, t(app.lang, "Disabled", "غیرفعال"), BannerKind::Bad)
            };
            let controls = row![
                btn_icon(
                    pal,
                    IconKind::Copy,
                    t(app.lang, "D2 code", "کد D2"),
                    ButtonKind::Primary,
                    Some(Message::PeerCode {
                        id: peer.id.clone()
                    }),
                ),
                btn(
                    pal,
                    if peer.enabled {
                        t(app.lang, "Disable", "غیرفعال کردن")
                    } else {
                        t(app.lang, "Enable", "فعال کردن")
                    },
                    ButtonKind::Secondary,
                    Some(Message::PeerToggle {
                        id: peer.id.clone(),
                        enabled: !peer.enabled,
                    }),
                ),
                btn_icon(
                    pal,
                    IconKind::Trash,
                    t(app.lang, "Remove", "حذف"),
                    ButtonKind::Danger,
                    Some(Message::PeerRemove {
                        id: peer.id.clone(),
                        name: peer.name.clone(),
                    }),
                ),
            ]
            .spacing(6);
            let main = row![
                dot(
                    if peer.online {
                        pal.good
                    } else if peer.enabled {
                        pal.faint
                    } else {
                        pal.bad
                    },
                    9.0
                ),
                column![
                    row![
                        text(peer.name.clone())
                            .size(13)
                            .font(semibold())
                            .color(pal.text),
                        status_chip
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(format!(
                        "{} · {}…",
                        peer.ip,
                        peer.id.chars().take(12).collect::<String>()
                    ))
                    .size(11)
                    .font(mono())
                    .color(pal.muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                controls,
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            list = list.push(main);
        }
    }
    let list_card = card(
        pal,
        column![
            row![
                text(t(
                    app.lang,
                    &format!("People ({})", app.snap.peers.len()),
                    &format!("افراد ({})", app.snap.peers.len())
                ))
                .size(16)
                .font(semibold())
                .color(pal.text)
                .width(Length::Fill),
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Client bundle", "بستهٔ کلاینت"),
                    ButtonKind::Ghost,
                    Some(Message::OpenBundle),
                ),
            ]
            .align_y(Alignment::Center),
            list,
        ]
        .spacing(10),
    );

    let explain = card(
        pal,
        column![
            text(t(app.lang, "What is a D2 code?", "کد D2 چیست؟"))
                .size(15)
                .font(semibold())
                .color(pal.text),
            text(t(
                app.lang,
                "A D2 code contains everything one person needs: host address (IPv4 or hostname), tunnel port, host key, their private key, tunnel address, MTU, LAN/Route All, DNS, keepalive, host name and the messenger port/state. They paste it in Connect and press Connect — no other manual setup. Share it only with the owner of that device.",
                "کد D2 همهٔ اطلاعات لازم یک نفر را دارد: آدرس میزبان (IPv4 یا نام میزبان)، پورت تونل، کلید میزبان، کلید خصوصی خودش، آدرس تونل، MTU، تنظیمات LAN/Route All، DNS، keepalive، نام میزبان و پورت/وضعیت پیام‌رسان. فرد آن را در «اتصال» می‌چسباند و «اتصال» را می‌زند — هیچ تنظیم دستی دیگری لازم نیست. آن را فقط با صاحب همان دستگاه به اشتراک بگذار.",
            ))
            .size(12)
            .color(pal.muted),
            text(t(
                app.lang,
                "D1 is only a short address-only code (IPv4 + port) for updating an existing guest when the host IP changes; it carries no keys or settings and cannot replace D2. D2 can replace D1 for updates too, but it is longer and contains the private key.",
                "کد D1 فقط یک کد کوتاه آدرس (IPv4 + پورت) برای به‌روز کردن مهمان موجود هنگام عوض شدن IP میزبان است؛ کلید یا تنظیمی ندارد و نمی‌تواند جایگزین D2 شود. D2 برای به‌روزرسانی هم می‌تواند جای D1 را بگیرد، اما طولانی‌تر است و کلید خصوصی دارد.",
            ))
            .size(12)
            .color(pal.muted),
        ]
        .spacing(7),
    );

    scrollable(column![add_card, list_card, explain].spacing(14))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn diagnostics_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    if app.loading && !app.dash_loaded {
        return centered_loading(app, &pal);
    }
    let checks = app.current_checks();
    let (headline, detail) = dirin_core::diagnose::headline(&checks);
    let up = app.snap.tunnel_up;
    let guest_up = app.guest_tunnel.up;

    let head = card(
        pal,
        column![
            row![
                column![
                    text(tr_core(app.lang, &headline))
                        .size(18)
                        .font(semibold())
                        .color(pal.text),
                    text(tr_core(app.lang, &detail)).size(12).color(pal.muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                row![
                    chip(
                        pal,
                        if up {
                            t(app.lang, "Host active", "میزبان فعال")
                        } else if guest_up {
                            t(app.lang, "Guest connected", "مهمان متصل")
                        } else {
                            t(app.lang, "Tunnel off", "تونل خاموش")
                        },
                        if up || guest_up { BannerKind::Good } else { BannerKind::Info }
                    ),
                    btn_icon(
                        pal,
                        IconKind::Refresh,
                        t(app.lang, "Re-check", "بررسی مجدد"),
                        ButtonKind::Secondary,
                        Some(Message::RefreshAll),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                kv(pal, t(app.lang, "Public IP", "IP عمومی"), if app.snap.public.ip.is_empty() { "—".into() } else { app.snap.public.ip.clone() }),
                kv(pal, t(app.lang, "Local IP", "IP محلی"), if app.snap.local.ip.is_empty() { "—".into() } else { app.snap.local.ip.clone() }),
                kv(pal, t(app.lang, "Gateway", "درگاه"), if app.snap.local.gateway.is_empty() { "—".into() } else { app.snap.local.gateway.clone() }),
            ]
            .spacing(16),
            row![
                kv(pal, "CGNAT".into(), if app.snap.cgnat { t(app.lang, "Yes — direct connections are harder", "بله — اتصال مستقیم سخت‌تر است") } else { t(app.lang, "No", "خیر") }),
                kv(
                    pal,
                    "VPN".into(),
                    if app.snap.vpn.active {
                        let mut seen = app.snap.vpn.interfaces.join(", ");
                        if app.snap.vpn.default_via_vpn && !app.snap.vpn.default_iface.is_empty() {
                            seen = format!("{seen} · default route: {}", app.snap.vpn.default_iface);
                        }
                        format!("{} ({seen})", t(app.lang, "Detected", "شناسایی شد"))
                    } else {
                        t(app.lang, "None detected", "شناسایی نشد")
                    },
                ),
            ]
            .spacing(16),
            {
                let vpn_names = if app.snap.vpn.interfaces.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", app.snap.vpn.interfaces.join(", "))
                };
                let vpn_route = if app.snap.vpn.default_via_vpn
                    && !app.snap.vpn.default_iface.is_empty()
                {
                    format!(" · default route: {}", app.snap.vpn.default_iface)
                } else {
                    String::new()
                };
                let (vpn_title, vpn_body) = if app.snap.vpn.active {
                    (
                        t(app.lang, "VPN detected", "VPN شناسایی شد"),
                        t(
                            app.lang,
                            &format!(
                                "Dirin saw a VPN-like interface{vpn_names}{vpn_route}. This is only a hint, not proof. If a VPN is on, you can turn it off yourself before hosting or refreshing the IP so your real public IP is used."
                            ),
                            &format!(
                                "دیرین یک رابط شبیه VPN{vpn_names}{vpn_route} دید. این فقط یک نشانه است، نه قطعی. اگر VPN روشن است، می‌توانی خودت قبل از میزبانی یا بررسی IP خاموشش کنی تا IP واقعی استفاده شود."
                            ),
                        ),
                    )
                } else {
                    (
                        t(app.lang, "VPN detection", "تشخیص VPN"),
                        t(
                            app.lang,
                            "No VPN-like interface was detected. Detection is only a hint and can miss a VPN or proxy; if you use a VPN, turn it off yourself before hosting or refreshing the IP so your real public IP is used.",
                            "هیچ رابط شبیه VPN شناسایی نشد. تشخیص فقط یک نشانه است و ممکن است VPN یا پروکسی را از دست بدهد؛ اگر VPN داری، خودت قبل از میزبانی یا بررسی IP خاموشش کن تا IP واقعی استفاده شود.",
                        ),
                    )
                };
                banner(pal, BannerKind::Info, vpn_title, vpn_body)
            },
        ]
        .spacing(11),
    );

    let checks_card = card(
        pal,
        column![
            section_header(
                pal,
                t(app.lang, "Checks", "بررسی‌ها"),
                t(
                    app.lang,
                    "Every check explains what is wrong and how to fix it. Firewall checks need administrator approval; VPN detection is only a hint, not proof.",
                    "هر بررسی توضیح می‌دهد چه مشکلی هست و چطور حل شود. بررسی فایروال دسترسی مدیر می‌خواهد؛ تشخیص VPN فقط یک نشانه است، نه قطعی.",
                ),
                15,
            ),
            column(
                checks
                    .iter()
                    .map(|c| check_row(app, pal, c))
                    .collect::<Vec<_>>()
            )
            .spacing(10),
        ]
        .spacing(10),
    );

    let fw_card = card(pal, firewall_card(app, &pal));
    let top_cards: Row<'_, Message> = if app.lang.is_fa() {
        row![fw_card, checks_card]
    } else {
        row![checks_card, fw_card]
    }
    .spacing(14);

    let router_addr = if app.snap.local.gateway.is_empty() {
        app.settings.router_address.clone()
    } else {
        app.snap.local.gateway.clone()
    };
    let local_ip = if app.snap.local.ip.is_empty() {
        "—".to_string()
    } else {
        app.snap.local.ip.clone()
    };
    let port_info: &PortInfo = &app.port_info;
    let mut router_content = column![
        row![
            section_header_row(
                pal,
                t(app.lang, "Router and port", "روتر و پورت"),
                t(
                    app.lang,
                    "Dirin tries UPnP/NAT-PMP to open the tunnel UDP port on your router. If the router refuses, use the manual guide for exact values and vendor steps.",
                    "دیرین با UPnP/NAT-PMP پورت UDP تونل را روی روتر باز می‌کند. اگر روتر قبول نکند، راهنمای دستی مقادیر دقیق و مراحل برند را نشان می‌دهد.",
                ),
                15,
            ),
            row![
                btn_icon(
                    pal,
                    IconKind::External,
                    t(
                        app.lang,
                        "Try automatic (UPnP/NAT-PMP)",
                        "تلاش خودکار (UPnP/NAT-PMP)"
                    ),
                    ButtonKind::Primary,
                    if app.busy.is_none() {
                        Some(Message::RouterOpen)
                    } else {
                        None
                    },
                ),
                btn_icon(
                    pal,
                    IconKind::Info,
                    t(app.lang, "Manual guide", "راهنمای دستی"),
                    ButtonKind::Secondary,
                    Some(Message::RouterGuide),
                ),
                btn_icon(
                    pal,
                    IconKind::Shield,
                    if app.router_check_busy {
                        t(app.lang, "Checking…", "در حال بررسی…")
                    } else {
                        t(app.lang, "Check router settings", "بررسی تنظیمات روتر")
                    },
                    ButtonKind::Ghost,
                    if app.router_check_busy {
                        None
                    } else {
                        Some(Message::RouterCheck)
                    },
                ),
            ]
            .spacing(8),
        ]
        .align_y(Alignment::Center),
        row![
            kv(
                pal,
                t(app.lang, "Router address", "آدرس روتر"),
                router_addr.clone()
            ),
            kv(
                pal,
                t(app.lang, "This computer", "این کامپیوتر"),
                local_ip.clone()
            ),
            kv(
                pal,
                t(app.lang, "Tunnel port", "پورت تونل"),
                format!("{} / UDP", app.settings.port)
            ),
        ]
        .spacing(16),
    ]
    .spacing(10);
    if !port_info.router.is_empty() {
        router_content = router_content.push(kv(
            pal,
            t(app.lang, "Detected router", "روتر شناسایی‌شده"),
            port_info.router.clone(),
        ));
    }
    if port_info.tried && port_info.opened {
        router_content = router_content.push(banner(
            pal,
            BannerKind::Good,
            t(app.lang, "Port is open", "پورت باز است"),
            format!(
                "{} {}",
                t(app.lang, "Opened with", "باز شد با"),
                if port_info.method.is_empty() {
                    "automatic".into()
                } else {
                    port_info.method.clone()
                }
            ),
        ));
    } else if port_info.tried {
        let reason = router_reason(app.lang, &port_info.reason);
        router_content = router_content.push(banner(
            pal,
            BannerKind::Warn,
            t(app.lang, "Automatic opening failed", "بازکردن خودکار جواب نداد"),
            format!(
                "{} — {}",
                reason,
                t(
                    app.lang,
                    "use the manual guide below; it contains exact values and verified vendor steps.",
                    "از راهنمای دستی استفاده کن؛ مقادیر دقیق و مراحل مستند برند را دارد."
                )
            ),
        ));
        router_content = router_content.push(row![btn_icon(
            pal,
            IconKind::Info,
            t(
                app.lang,
                "Open manual guide",
                "آموزش گام‌به‌گام بازکردن دستی پورت"
            ),
            ButtonKind::Primary,
            Some(Message::RouterGuide),
        )]);
    }
    if let Some(check) = &app.router_check {
        let tone = if check.mapped == Some(true) {
            BannerKind::Good
        } else if check.double_nat || check.mapped == Some(false) {
            BannerKind::Warn
        } else {
            BannerKind::Info
        };
        router_content = router_content.push(banner(
            pal,
            tone,
            t(app.lang, "Router check result", "نتیجهٔ بررسی روتر"),
            router_check_text(app.lang, check),
        ));
    }
    if port_info.tried && !port_info.opened {
        let guide_values = format!(
            "UDP {} → {} ({})",
            app.settings.port,
            if app.snap.local.ip.is_empty() {
                "—"
            } else {
                &app.snap.local.ip
            },
            t(app.lang, "rule name Dirin", "نام قانون Dirin")
        );
        router_content = router_content.push(label(
            pal,
            t(
                app.lang,
                &format!("Values to enter: {guide_values}"),
                &format!("مقادیری که باید وارد کنی: {guide_values}"),
            ),
        ));
    }
    let router_card = card(pal, router_content);

    scrollable(column![head, top_cards, router_card].spacing(14))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn settings_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let d = &app.settings_draft;
    let mut form = column![].spacing(14);

    let theme_buttons = row![
        theme_button(app, pal, ThemeMode::System),
        theme_button(app, pal, ThemeMode::Dark),
        theme_button(app, pal, ThemeMode::Light),
    ]
    .spacing(8);
    let language_buttons = row![
        language_button(app, pal, Lang::En),
        language_button(app, pal, Lang::Fa),
    ]
    .spacing(8);
    form = form.push(card(
        pal,
        column![
            text(t(app.lang, "Appearance and language", "ظاهر و زبان"))
                .size(16)
                .font(semibold())
                .color(pal.text),
            label(
                pal,
                t(
                    app.lang,
                    "Language — you can also switch it from the top bar at any time.",
                    "زبان — از نوار بالا هم همیشه می‌توانی عوض کنی."
                )
            ),
            language_buttons,
            label(pal, t(app.lang, "Theme", "پوسته")),
            theme_buttons,
        ]
        .spacing(10),
    ));

    let tunnel = column![
        section_header(
            pal,
            t(app.lang, "Tunnel", "تونل"),
            t(
                app.lang,
                "Changing tunnel settings restarts the tunnel and messenger after saving. Dirin only touches its own interface and never wg0.",
                "تغییر تنظیمات تونل بعد از ذخیره، تونل و پیام‌رسان را دوباره راه می‌اندازد. دیرین فقط رابط خودش را تغییر می‌دهد و هرگز سراغ wg0 نمی‌رود.",
            ),
            16,
        ),
        row![
            field(
                pal,
                t(app.lang, "Interface", "رابط"),
                input(pal, "dirin0", d.interface.as_str(), |v| {
                    Message::SettingsField {
                        key: SettingKey::Interface,
                        value: v,
                    }
                })
            ),
            field(
                pal,
                t(app.lang, "UDP port", "پورت UDP"),
                input(pal, "51820", d.port.as_str(), |v| Message::SettingsField {
                    key: SettingKey::Port,
                    value: v
                })
            ),
            field(
                pal,
                t(app.lang, "Subnet (CIDR)", "شبکه (CIDR)"),
                input(pal, "10.8.0.0/24", d.subnet.as_str(), |v| {
                    Message::SettingsField {
                        key: SettingKey::Subnet,
                        value: v,
                    }
                })
            ),
        ]
        .spacing(10),
        row![
            field(
                pal,
                t(app.lang, "Host address", "آدرس میزبان"),
                input(pal, "10.8.0.1", d.host_ip.as_str(), |v| {
                    Message::SettingsField {
                        key: SettingKey::HostIp,
                        value: v,
                    }
                })
            ),
            field(
                pal,
                t(app.lang, "MTU", "MTU"),
                input(pal, "1380", d.mtu.as_str(), |v| Message::SettingsField {
                    key: SettingKey::Mtu,
                    value: v
                })
            ),
            field(
                pal,
                t(app.lang, "Keepalive (seconds)", "Keepalive (ثانیه)"),
                input(pal, "25", d.keepalive.as_str(), |v| {
                    Message::SettingsField {
                        key: SettingKey::Keepalive,
                        value: v,
                    }
                })
            ),
        ]
        .spacing(10),
        row![field(
            pal,
            t(app.lang, "DNS (optional)", "DNS (اختیاری)"),
            input(pal, "1.1.1.1", d.dns.as_str(), |v| Message::SettingsField {
                key: SettingKey::Dns,
                value: v
            })
        ),],
        row![
            checkbox(d.share_lan)
                .label(t(
                    app.lang,
                    "Share my home network (Share LAN)",
                    "اشتراک شبکهٔ خانه (Share LAN)"
                ))
                .on_toggle(|v| Message::SettingsToggle {
                    key: BoolKey::ShareLan,
                    value: v
                })
                .size(17)
                .text_size(12)
                .style(theme::checkbox_style(pal)),
            checkbox(d.route_all)
                .label(t(
                    app.lang,
                    "Send all internet traffic through the tunnel (Route All)",
                    "عبور همهٔ ترافیک اینترنت از تونل (Route All)"
                ))
                .on_toggle(|v| Message::SettingsToggle {
                    key: BoolKey::RouteAll,
                    value: v
                })
                .size(17)
                .text_size(12)
                .style(theme::checkbox_style(pal)),
        ]
        .spacing(16),
        label(
            pal,
            t(
                app.lang,
                "Changing tunnel settings restarts the tunnel and messenger after saving.",
                "تغییر تنظیمات تونل بعد از ذخیره، تونل و پیام‌رسان را دوباره راه می‌اندازد."
            )
        ),
    ]
    .spacing(10);
    form = form.push(card(pal, tunnel));

    let messenger = column![
        section_header(
            pal,
            t(app.lang, "Messenger", "پیام‌رسان"),
            t(
                app.lang,
                "The messenger listens only inside the tunnel. Both sides need the same messenger port (default 51821).",
                "پیام‌رسان فقط داخل تونل گوش می‌دهد. هر دو طرف باید پورت پیام‌رسان یکسان داشته باشند (پیش‌فرض ۵۱۸۲۱).",
            ),
            16,
        ),
        row![
            field(pal, t(app.lang, "Display name", "نام نمایشی"), input(pal, t(app.lang, "Defaults to device name", "پیش‌فرض: نام دستگاه").as_str(), d.peer_name.as_str(), |v| Message::SettingsField { key: SettingKey::PeerName, value: v })),
            field(pal, t(app.lang, "Messenger port", "پورت پیام‌رسان"), input(pal, "51821", d.messenger_port.as_str(), |v| Message::SettingsField { key: SettingKey::MessengerPort, value: v })),
        ]
        .spacing(10),
        row![
            checkbox(d.messenger_enabled)
                .label(t(app.lang, "Messenger enabled", "پیام‌رسان فعال باشد"))
                .on_toggle(|v| Message::SettingsToggle { key: BoolKey::MessengerEnabled, value: v })
                .size(17)
                .text_size(12)
                .style(theme::checkbox_style(pal)),
            checkbox(d.messenger_notify)
                .label(t(app.lang, "Desktop notifications", "اعلان پیام‌های جدید"))
                .on_toggle(|v| Message::SettingsToggle { key: BoolKey::MessengerNotify, value: v })
                .size(17)
                .text_size(12)
                .style(theme::checkbox_style(pal)),
        ]
        .spacing(16),
        label(pal, t(app.lang, "Both sides need the same messenger port (default 51821). It listens only inside the tunnel.", "هر دو طرف باید یک پورت پیام‌رسان داشته باشند (پیش‌فرض ۵۱۸۲۱). این پورت فقط داخل تونل گوش می‌دهد.")),
    ]
    .spacing(10);
    form = form.push(card(pal, messenger));

    let router = column![
        section_header(
            pal,
            t(app.lang, "Router and modem", "روتر و مودم"),
            t(
                app.lang,
                "Automatic port opening uses UPnP/NAT-PMP. The router password stays on this computer in a 0600 file; Dirin never uploads it.",
                "بازکردن خودکار پورت از UPnP/NAT-PMP استفاده می‌کند. رمز روتر در فایلی با مجوز ۰۶۰۰ روی همین کامپیوتر می‌ماند و دیرین آن را جایی نمی‌فرستد.",
            ),
            16,
        ),
        row![
            field(pal, t(app.lang, "Router address", "آدرس روتر"), input(pal, "192.168.1.1", d.router_address.as_str(), |v| Message::SettingsField { key: SettingKey::RouterAddress, value: v })),
            field(pal, t(app.lang, "Username", "نام کاربری"), input(pal, "admin", d.router_username.as_str(), |v| Message::SettingsField { key: SettingKey::RouterUsername, value: v })),
            field(
                pal,
                if app.settings.router_password.is_empty() {
                    t(app.lang, "Password (optional)", "رمز (اختیاری)")
                } else {
                    t(app.lang, "Password (saved — type to change)", "رمز (ذخیره شده — برای تغییر بنویس)")
                },
                text_input("", d.router_password.as_str())
                    .secure(true)
                    .on_input(|v| Message::SettingsField { key: SettingKey::RouterPassword, value: v })
                    .padding([9, 11])
                    .size(13)
                    .style(theme::input_style(pal)),
            ),
        ]
        .spacing(10),
        {
            let mut router_boxes = column![checkbox(d.manage_router)
                .label(t(app.lang, "Automatic router management (UPnP/NAT-PMP)", "مدیریت خودکار روتر (UPnP/NAT-PMP)"))
                .on_toggle(|v| Message::SettingsToggle { key: BoolKey::ManageRouter, value: v })
                .size(17)
                .text_size(12)
                .style(theme::checkbox_style(pal))]
            .spacing(8);
            if !app.settings.router_password.is_empty() {
                router_boxes = router_boxes.push(
                    checkbox(d.clear_router_password)
                        .label(t(app.lang, "Clear saved router password", "پاک‌کردن رمز ذخیره‌شدهٔ روتر"))
                        .on_toggle(|v| Message::SettingsToggle { key: BoolKey::ClearRouterPassword, value: v })
                        .size(17)
                        .text_size(12)
                        .style(theme::checkbox_style(pal)),
                );
            }
            row![
                field(pal, t(app.lang, "WAN interface", "رابط WAN"), input(pal, "auto", d.router_wan_interface.as_str(), |v| Message::SettingsField { key: SettingKey::RouterWanInterface, value: v })),
                router_boxes,
            ]
            .spacing(10)
        },
        label(pal, t(app.lang, "The password stays on this computer in a 0600 file. Port opening uses UPnP/NAT-PMP; when the router does not support it, Dirin shows a verified manual guide instead of guessing.", "رمز فقط روی همین کامپیوتر در فایلی با مجوز ۰۶۰۰ می‌ماند. بازکردن پورت از طریق UPnP/NAT-PMP انجام می‌شود؛ اگر روتر پشتیبانی نکند، دیرین به‌جای حدس زدن راهنمای دستی مستند نشان می‌دهد.")),
    ]
    .spacing(10);
    form = form.push(card(pal, router));

    form = form.push(card(
        pal,
        column![
            section_header(
                pal,
                t(app.lang, "Background checks", "بررسی‌های پس‌زمینه"),
                t(
                    app.lang,
                    "How often Dirin refreshes tunnel, public IP and status in the background (minimum 15 seconds).",
                    "هر چند وقت یک بار دیرین تونل، IP عمومی و وضعیت را در پس‌زمینه به‌روز کند (حداقل ۱۵ ثانیه).",
                ),
                16,
            ),
            row![field(
                pal,
                t(
                    app.lang,
                    "Check interval (seconds, minimum 15)",
                    "فاصلهٔ بررسی خودکار (ثانیه، حداقل ۱۵)"
                ),
                input(pal, "60", d.interval.as_str(), |v| Message::SettingsField {
                    key: SettingKey::Interval,
                    value: v
                }),
            )],
        ]
        .spacing(10),
    ));

    let save_bar = container(
        row![
            text(if app.settings_dirty {
                t(
                    app.lang,
                    "You have unsaved changes",
                    "تغییرات ذخیره‌نشده داری",
                )
            } else {
                t(app.lang, "All changes are saved", "همهٔ تغییرات ذخیره شده")
            })
            .size(12)
            .color(if app.settings_dirty {
                pal.warn
            } else {
                pal.muted
            })
            .width(Length::Fill),
            btn(
                pal,
                t(app.lang, "Reset", "بازنشانی"),
                ButtonKind::Ghost,
                Some(Message::SettingsReset),
            ),
            btn_icon(
                pal,
                IconKind::Check,
                t(app.lang, "Save settings", "ذخیرهٔ تنظیمات"),
                ButtonKind::Primary,
                Some(Message::SettingsSave),
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(theme::card_style(pal));

    column![
        scrollable(container(form).padding(Padding {
            top: 0.0,
            right: 2.0,
            bottom: 14.0,
            left: 2.0
        }))
        .height(Length::Fill)
        .width(Length::Fill),
        container(save_bar).padding(Padding {
            top: 8.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0
        }),
    ]
    .height(Length::Fill)
    .width(Length::Fill)
    .into()
}

fn theme_button<'a>(app: &'a App, pal: Palette, mode: ThemeMode) -> Element<'a, Message> {
    let selected = app.settings_draft.theme == mode;
    let label_text = match mode {
        ThemeMode::System => t(app.lang, "System", "هماهنگ با سیستم"),
        ThemeMode::Dark => t(app.lang, "Dark", "تیره"),
        ThemeMode::Light => t(app.lang, "Light", "روشن"),
    };
    btn(
        pal,
        label_text,
        if selected {
            ButtonKind::Primary
        } else {
            ButtonKind::Secondary
        },
        Some(Message::SettingsTheme(mode)),
    )
}

fn language_button<'a>(app: &'a App, pal: Palette, lang: Lang) -> Element<'a, Message> {
    let selected = app.settings_draft.language == lang;
    let label_text = if lang.is_fa() {
        "فارسی".to_string()
    } else {
        "English".to_string()
    };
    btn(
        pal,
        label_text,
        if selected {
            ButtonKind::Primary
        } else {
            ButtonKind::Secondary
        },
        Some(Message::SettingsLanguage(lang)),
    )
}

fn about_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let info = &app.info;
    let mut chips = row![
        chip(
            pal,
            format!("{} {}", t(app.lang, "Version", "نسخه"), info.version),
            BannerKind::Info
        ),
        chip(
            pal,
            format!("{}: {}", t(app.lang, "Maker", "سازنده"), info.maker),
            BannerKind::Info
        ),
    ]
    .spacing(7);
    if info.windows_beta {
        chips = chips.push(chip(
            pal,
            t(app.lang, "Windows Beta", "ویندوز بتا"),
            BannerKind::Warn,
        ));
    } else {
        chips = chips.push(chip(pal, app.platform_label(), BannerKind::Info));
    }
    let hero_texts = column![
        text(t(app.lang, "Dirin", "دیرین"))
            .size(26)
            .font(bold())
            .color(pal.text),
        text(t(
            app.lang,
            "Your own network, from anywhere",
            "شبکهٔ خودت، از هر جا"
        ))
        .size(14)
        .color(pal.muted),
        chips,
    ]
    .spacing(8);
    let hero: Row<'_, Message> = if app.lang.is_fa() {
        row![hero_texts, icons::logo(58.0)]
    } else {
        row![icons::logo(58.0), hero_texts]
    }
    .spacing(16)
    .align_y(Alignment::Center);

    let description = t(
        app.lang,
        "Dirin is a private WireGuard network and full messenger: hosting on Linux or Windows, several devices, group chat, file transfer, voice calls, screen sharing, router/firewall management and an MCP server for AI agents. The core is written in Rust, and this window is a native Rust UI that talks to the core directly — no WebView, no browser engine, and no separate web page that can drift from the core.",
        "دیرین یک شبکهٔ خصوصی WireGuard و پیام‌رسان کامل است: میزبانی روی لینوکس یا ویندوز، چند دستگاه، گفتگوی گروهی، ارسال فایل، تماس صوتی، اشتراک صفحه، مدیریت روتر/فایروال و سرور MCP برای هوش‌های مصنوعی. هسته با Rust نوشته شده و این پنجره یک رابط بومی Rust است که مستقیم با هسته حرف می‌زند — بدون WebView، بدون موتور مرورگر و بدون صفحهٔ وب جداگانه که از هسته فاصله بگیرد.",
    );

    let maker_card = card(
        pal,
        column![
            text(t(app.lang, "Maker", "سازنده"))
                .size(15)
                .font(semibold())
                .color(pal.text),
            text("PersianBearStudio")
                .size(15)
                .font(bold())
                .color(pal.text),
            label(
                pal,
                t(
                    app.lang,
                    "Dirin is built and maintained by PersianBearStudio.",
                    "ساخت و نگهداری دیرین توسط PersianBearStudio انجام می‌شود.",
                ),
            ),
            row![
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Repository", "مخزن"),
                    ButtonKind::Secondary,
                    Some(Message::OpenUrl(info.repository.clone()))
                ),
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Organization", "سازمان"),
                    ButtonKind::Secondary,
                    Some(Message::OpenUrl(info.organization_github.clone()))
                ),
                btn_icon(
                    pal,
                    IconKind::Globe,
                    t(app.lang, "Website", "وب‌سایت"),
                    ButtonKind::Secondary,
                    Some(Message::OpenUrl(info.website.clone()))
                ),
            ]
            .spacing(8),
            label(
                pal,
                t(
                    app.lang,
                    "Links open in your default browser.",
                    "لینک‌ها در مرورگر پیش‌فرض باز می‌شوند."
                )
            ),
        ]
        .spacing(8),
    );

    let tech_card = card(
        pal,
        column![
            text(t(app.lang, "Technology", "فناوری"))
                .size(15)
                .font(semibold())
                .color(pal.text),
            kv(
                pal,
                t(app.lang, "Core", "هسته"),
                "Rust (dirin-core) + WireGuard".into()
            ),
            kv(
                pal,
                t(app.lang, "UI", "رابط"),
                t(
                    app.lang,
                    "Native Rust (iced) — no WebView, no browser engine",
                    "بومی Rust (iced) — بدون WebView و موتور مرورگر",
                ),
            ),
            kv(
                pal,
                t(app.lang, "This build", "این نسخه"),
                if info.windows_beta {
                    t(
                        app.lang,
                        "Windows (Beta) — not yet tested on real Windows",
                        "ویندوز (بتا) — هنوز روی ویندوز واقعی آزمایش نشده",
                    )
                } else {
                    t(app.lang, "Linux", "لینوکس")
                },
            ),
            kv(
                pal,
                t(app.lang, "Messenger", "پیام‌رسان"),
                t(
                    app.lang,
                    "TCP inside the tunnel, HMAC auth, host relay, files/voice/screen",
                    "TCP داخل تونل، احراز هویت HMAC، رلهٔ میزبان، فایل/صدا/صفحه"
                )
            ),
            kv(
                pal,
                t(app.lang, "MCP", "MCP"),
                t(
                    app.lang,
                    "stdio server with dirin_*, messenger_* and lan_* tools",
                    "سرور stdio با ابزارهای dirin_*، messenger_* و lan_*"
                )
            ),
        ]
        .spacing(7),
    );

    let license_card = card(
        pal,
        column![
            row![
                text(t(app.lang, "License", "لایسنس"))
                    .size(15)
                    .font(semibold())
                    .color(pal.text)
                    .width(Length::Fill),
                chip(pal, info.license.clone(), BannerKind::Info),
            ]
            .align_y(Alignment::Center),
            text(t(
                app.lang,
                "Dirin is free software under the GNU GPL v3 or later. You may use, study, modify and redistribute it. If you distribute a modified version, you must make its source available under the same license. It is provided as-is with no warranty.",
                "دیرین نرم‌افزار آزاد تحت لایسنس GNU GPL v3 یا نسخه‌های بعدتر است. می‌توانی آزادانه استفاده، بررسی، تغییر و بازتوزیع کنی. اگر نسخهٔ تغییریافته را پخش کنی، باید کد منبع آن را تحت همین لایسنس در دسترس بگذاری. این برنامه «همان‌گونه که هست» بدون ضمانت ارائه می‌شود.",
            ))
            .size(12)
            .color(pal.muted),
        ]
        .spacing(8),
    );

    let footer = card(
        pal,
        column![
            text(format!(
                "Dirin · {}",
                t(
                    app.lang,
                    "Your own network, from anywhere",
                    "شبکهٔ خودت، از هر جا"
                )
            ))
            .size(13)
            .font(semibold())
            .color(pal.text),
            text(t(
                app.lang,
                &format!("Built by {} · {}", info.maker, info.license),
                &format!("ساخته‌شده توسط {} · {}", info.maker, info.license),
            ))
            .size(11)
            .color(pal.muted),
        ]
        .spacing(3)
        .align_x(Alignment::Center),
    );

    scrollable(
        column![
            card(
                pal,
                column![hero, text(description).size(13).color(pal.muted)].spacing(12)
            ),
            maker_card,
            tech_card,
            license_card,
            footer,
        ]
        .spacing(14),
    )
    .height(Length::Fill)
    .width(Length::Fill)
    .into()
}

fn messenger_page<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let contacts_pane = contacts_pane(app, &pal);
    let chat_pane = chat_pane(app, &pal);
    let content: Row<'_, Message> = if app.lang.is_fa() {
        row![chat_pane, contacts_pane]
    } else {
        row![contacts_pane, chat_pane]
    };
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn contacts_pane<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let mut col = column![row![
        column![
            text(t(app.lang, "Messenger", "پیام‌رسان"))
                .size(16)
                .font(semibold())
                .color(pal.text),
            text(if app.messenger_running {
                if app.messenger_role == "host" {
                    t(
                        app.lang,
                        "Host messenger is running",
                        "پیام‌رسان میزبان فعال است",
                    )
                } else {
                    t(
                        app.lang,
                        "Guest messenger is running",
                        "پیام‌رسان مهمان فعال است",
                    )
                }
            } else {
                t(
                    app.lang,
                    "Off — start the tunnel first",
                    "خاموش — اول تونل را روشن کن",
                )
            })
            .size(11)
            .color(pal.muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        if app.messenger_running {
            btn(
                pal,
                t(app.lang, "Stop", "توقف"),
                ButtonKind::Ghost,
                Some(Message::MessengerStop),
            )
        } else {
            btn(
                pal,
                t(app.lang, "Start", "شروع"),
                ButtonKind::Primary,
                if app.messenger_starting {
                    None
                } else {
                    Some(Message::MessengerStart)
                },
            )
        },
    ]
    .align_y(Alignment::Center),]
    .spacing(10);

    if app.messenger_running {
        col = col.push(soft_card(
            pal,
            column![
                label(pal, t(app.lang, "My ID", "شناسهٔ من")),
                text(format!(
                    "{}…",
                    app.self_public.chars().take(12).collect::<String>()
                ))
                .size(11)
                .font(mono())
                .color(pal.text),
            ]
            .spacing(2),
        ));
    }

    col = col.push(label(pal, t(app.lang, "Contacts", "مخاطبان")));
    if !app.messenger_running {
        col = col.push(label(
            pal,
            t(app.lang, "Messenger is off", "پیام‌رسان خاموش است"),
        ));
    } else if app.contacts.is_empty() {
        col = col.push(label(
            pal,
            t(
                app.lang,
                "No contacts yet. Add people and wait for them to connect.",
                "هنوز مخاطبی نیست. افراد را اضافه کن و منتظر اتصالشان بمان.",
            ),
        ));
    } else {
        let mut list = column![].spacing(4);
        for contact in &app.contacts {
            let selected = app.selected_target == contact.public;
            let content = row![
                dot(if contact.online { pal.good } else { pal.faint }, 8.0),
                column![
                    text(format!(
                        "{}{}",
                        contact.name,
                        if contact.is_host {
                            format!(" · {}", t(app.lang, "host", "میزبان"))
                        } else {
                            String::new()
                        }
                    ))
                    .size(12)
                    .font(if selected { semibold() } else { regular() })
                    .color(if selected { pal.accent } else { pal.text }),
                    text(format!(
                        "{} · {}",
                        contact.ip,
                        if contact.online {
                            t(app.lang, "online", "آنلاین")
                        } else {
                            t(app.lang, "offline", "آفلاین")
                        }
                    ))
                    .size(10)
                    .color(pal.muted),
                ]
                .spacing(1)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            list = list.push(
                button(content)
                    .width(Length::Fill)
                    .padding([7, 9])
                    .style(theme::nav_button_style(pal, selected))
                    .on_press(Message::SelectTarget(contact.public.clone())),
            );
        }
        col = col.push(list);
    }

    col = col.push(space::vertical());
    col = col.push(btn_icon(
        pal,
        IconKind::External,
        t(app.lang, "Received files folder", "پوشهٔ دریافتی‌ها"),
        ButtonKind::Ghost,
        Some(Message::OpenReceived),
    ));

    container(col)
        .padding(14)
        .width(Length::Fixed(252.0))
        .height(Length::Fill)
        .style(theme::card_style(pal))
        .into()
}

fn chat_pane<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    let target_name = if app.selected_target == "all" {
        t(app.lang, "Everyone", "همه")
    } else {
        app.contacts
            .iter()
            .find(|c| c.public == app.selected_target)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| t(app.lang, "Everyone", "همه"))
    };
    let mut header = column![row![
        column![
            text(t(app.lang, "Group chat", "گفتگوی گروهی"))
                .size(16)
                .font(semibold())
                .color(pal.text),
            text(t(
                app.lang,
                &format!("Messages are group-wide · call/file target: {target_name}"),
                &format!("پیام‌ها گروهی هستند · هدف تماس/فایل: {target_name}"),
            ))
            .size(11)
            .color(pal.muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        btn_icon(
            pal,
            IconKind::Play,
            t(app.lang, "Voice call", "تماس صوتی"),
            ButtonKind::Secondary,
            if app.messenger_running && app.selected_target != "all" {
                Some(Message::StartCall)
            } else {
                None
            },
        ),
        btn_icon(
            pal,
            IconKind::External,
            t(app.lang, "Share screen", "اشتراک صفحه"),
            ButtonKind::Secondary,
            if app.messenger_running && app.selected_target != "all" {
                Some(Message::StartScreen)
            } else {
                None
            },
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center),]
    .spacing(8);

    let mut targets = row![btn(
        pal,
        t(app.lang, "Everyone", "همه"),
        if app.selected_target == "all" {
            ButtonKind::Primary
        } else {
            ButtonKind::Secondary
        },
        Some(Message::SelectTarget("all".into())),
    )]
    .spacing(6);
    for contact in &app.contacts {
        let selected = app.selected_target == contact.public;
        targets = targets.push(btn(
            pal,
            contact.name.clone(),
            if selected {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            Some(Message::SelectTarget(contact.public.clone())),
        ));
    }
    header = header.push(targets);

    if let Some(call) = &app.call {
        let name = call.peer_name.clone();
        let elapsed = call
            .started_at
            .map(|at| at.elapsed().as_secs())
            .unwrap_or(0);
        let timer = format!("{:02}:{:02}", elapsed / 60, elapsed % 60);
        let bar_content = if call.state == "ringing" {
            row![
                text(if call.outgoing {
                    t(
                        app.lang,
                        &format!("Calling {name}…"),
                        &format!("در حال زنگ‌زدن به {name}…"),
                    )
                } else {
                    t(
                        app.lang,
                        &format!("Incoming call from {name}"),
                        &format!("تماس صوتی از {name}"),
                    )
                })
                .size(12)
                .color(pal.text)
                .width(Length::Fill),
                if !call.outgoing {
                    btn(
                        pal,
                        t(app.lang, "Answer", "پاسخ"),
                        ButtonKind::Primary,
                        Some(Message::AcceptCall(call.id.clone())),
                    )
                } else {
                    space::horizontal().width(0).into()
                },
                btn(
                    pal,
                    t(app.lang, "Decline", "رد کردن"),
                    ButtonKind::Danger,
                    Some(Message::DeclineCall(call.id.clone())),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        } else {
            row![
                text(format!(
                    "{} · {} {}",
                    t(app.lang, "Voice call connected with", "تماس صوتی برقرار با"),
                    name,
                    timer
                ))
                .size(12)
                .color(pal.text)
                .width(Length::Fill),
                btn(
                    pal,
                    t(app.lang, "End call", "پایان تماس"),
                    ButtonKind::Danger,
                    Some(Message::EndCall(call.id.clone())),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        };
        header = header.push(
            container(bar_content)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_style(pal, BannerKind::Info)),
        );
    }

    if let Some(screen) = &app.screen {
        let name = screen.peer_name.clone();
        let bar_content = if screen.state == "ringing" {
            row![
                text(if screen.outgoing {
                    t(
                        app.lang,
                        &format!("Offering screen share to {name}…"),
                        &format!("در حال پیشنهاد اشتراک صفحه به {name}…"),
                    )
                } else {
                    t(
                        app.lang,
                        &format!("{name} wants to share their screen"),
                        &format!("{name} می‌خواهد صفحه‌اش را به اشتراک بگذارد"),
                    )
                })
                .size(12)
                .color(pal.text)
                .width(Length::Fill),
                if !screen.outgoing {
                    btn(
                        pal,
                        t(app.lang, "View screen", "نمایش صفحه"),
                        ButtonKind::Primary,
                        Some(Message::AcceptScreen(screen.id.clone())),
                    )
                } else {
                    space::horizontal().width(0).into()
                },
                btn(
                    pal,
                    t(app.lang, "Decline", "رد کردن"),
                    ButtonKind::Danger,
                    Some(Message::DeclineScreen(screen.id.clone())),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        } else {
            row![
                text(t(
                    app.lang,
                    &format!("Screen sharing with {name}"),
                    &format!("اشتراک صفحه با {name} فعال است"),
                ))
                .size(12)
                .color(pal.text)
                .width(Length::Fill),
                btn(
                    pal,
                    t(app.lang, "End share", "پایان اشتراک"),
                    ButtonKind::Danger,
                    Some(Message::StopScreen(screen.id.clone())),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        };
        header = header.push(
            container(bar_content)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_style(pal, BannerKind::Info)),
        );
        if screen.state == "active" {
            if let Some(handle) = &app.screen_frame {
                header = header.push(
                    container(
                        image(handle.clone())
                            .width(Length::Fill)
                            .height(Length::Fixed(300.0))
                            .content_fit(ContentFit::Contain),
                    )
                    .padding(8)
                    .width(Length::Fill)
                    .style(theme::input_container_style(pal)),
                );
            } else {
                header = header.push(label(
                    pal,
                    t(
                        app.lang,
                        &format!("Waiting for the screen image from {name}…"),
                        &format!("در انتظار تصویر از {name}…"),
                    ),
                ));
            }
        }
    }

    let mut messages = column![].spacing(10);
    if app.history.is_empty() {
        messages = messages.push(
            text(if app.messenger_running {
                t(
                    app.lang,
                    "No messages yet. Send the first one!",
                    "هنوز پیامی نیست. اولین پیام را بفرست!",
                )
            } else {
                t(
                    app.lang,
                    "The messenger is off. Start hosting or connect to a host first.",
                    "پیام‌رسان خاموش است. اول میزبانی را روشن کن یا به میزبان وصل شو.",
                )
            })
            .size(12)
            .color(pal.muted),
        );
    } else {
        for message in &app.history {
            let mine = message.mine;
            let name = if mine {
                t(app.lang, "You", "تو")
            } else if message.from_name.is_empty() {
                app.contact_name(&message.from)
            } else {
                message.from_name.clone()
            };
            let bubble_content: Element<'_, Message> = if message.kind == "file" {
                let file_name = message
                    .file_name
                    .clone()
                    .unwrap_or_else(|| message.text.clone());
                let status = if let Some(path) = &message.file_path {
                    path.clone()
                } else if message.file_sent {
                    t(app.lang, "Sent ✓", "ارسال شد ✓")
                } else {
                    t(app.lang, "Transferring…", "در حال انتقال…")
                };
                column![
                    text(format!("📄 {file_name}"))
                        .size(13)
                        .font(semibold())
                        .color(pal.text),
                    text(status).size(11).color(pal.muted),
                ]
                .spacing(2)
                .into()
            } else {
                text(message.text.clone()).size(13).color(pal.text).into()
            };
            let bubble = container(bubble_content)
                .padding([8, 11])
                .max_width(520)
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(if mine {
                        pal.accent_soft
                    } else {
                        pal.card_alt
                    })),
                    text_color: Some(pal.text),
                    border: iced::Border {
                        color: if mine {
                            Color::from_rgba(pal.accent.r, pal.accent.g, pal.accent.b, 0.30)
                        } else {
                            pal.border
                        },
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                });
            let meta = text(name).size(10).color(pal.muted);
            let line = column![meta, bubble].spacing(3);
            let row_content = if mine {
                row![space::horizontal(), line]
            } else {
                row![line, space::horizontal()]
            };
            messages = messages.push(row_content);
        }
    }

    let mut progress = column![].spacing(6);
    for prog in app.file_progress.values() {
        let pct = if prog.total > 0 {
            ((prog.sent as f32 / prog.total as f32) * 100.0).min(100.0)
        } else {
            0.0
        };
        let name = if prog.name.is_empty() {
            t(app.lang, "File", "فایل")
        } else {
            prog.name.clone()
        };
        progress = progress.push(
            column![
                row![
                    text(name).size(11).color(pal.text).width(Length::Fill),
                    text(format!(
                        "{:.0}% · {} / {}",
                        pct,
                        fmt_size(app.lang, prog.sent),
                        fmt_size(app.lang, prog.total)
                    ))
                    .size(10)
                    .color(pal.muted),
                ],
                progress_bar(0.0..=100.0, pct)
                    .girth(6)
                    .style(theme::progress_style(pal)),
            ]
            .spacing(4),
        );
    }

    let composer = row![
        btn_icon(
            pal,
            IconKind::Plus,
            String::new(),
            ButtonKind::Secondary,
            if app.messenger_running {
                Some(Message::PickFile)
            } else {
                None
            },
        ),
        text_input(
            t(app.lang, "Write a message…", "پیامت را بنویس…").as_str(),
            app.chat_input.as_str(),
        )
        .on_input(Message::ChatInputChanged)
        .on_submit(Message::ChatSend)
        .padding([10, 12])
        .size(13)
        .width(Length::Fill)
        .style(theme::input_style(pal)),
        btn_icon(
            pal,
            IconKind::Check,
            t(app.lang, "Send", "ارسال"),
            ButtonKind::Primary,
            if app.messenger_running {
                Some(Message::ChatSend)
            } else {
                None
            },
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(
        column![
            header,
            container(
                scrollable(messages)
                    .height(Length::Fill)
                    .width(Length::Fill)
                    .anchor_bottom()
                    .style(theme::scrollable_style(pal))
            )
            .height(Length::Fill)
            .width(Length::Fill)
            .padding([8, 4]),
            progress,
            composer,
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::card_style(pal))
    .into()
}

fn modal_view<'a>(app: &'a App, pal: &Palette) -> Element<'a, Message> {
    let pal = *pal;
    match app.modal.as_ref() {
        Some(Modal::Code(modal)) => code_modal(app, &pal, modal),
        Some(Modal::Guide(modal)) => guide_modal(app, &pal, modal),
        Some(Modal::Confirm(confirm)) => confirm_modal(app, &pal, confirm.kind, &confirm.peer_name),
        None => space::vertical().height(0).into(),
    }
}

fn modal_shell<'a>(
    pal: Palette,
    title: String,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    container(
        column![
            row![
                text(title)
                    .size(19)
                    .font(bold())
                    .color(pal.text)
                    .width(Length::Fill),
                icon_btn(pal, IconKind::Close, Some(Message::CloseModal)),
            ]
            .align_y(Alignment::Center),
            content,
        ]
        .spacing(12)
        .height(Length::Fill),
    )
    .padding(22)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::card_style(pal))
    .into()
}

fn code_modal<'a>(app: &'a App, pal: &Palette, modal: &'a CodeModal) -> Element<'a, Message> {
    let pal = *pal;
    let mut content = column![
        label(
            pal,
            t(
                app.lang,
                &format!(
                    "This D2 code is for {}. It contains that device's private key — send it only to them.",
                    modal.peer_name
                ),
                &format!(
                    "این کد D2 برای {} است و کلید خصوصی آن دستگاه را دارد — فقط برای خودش بفرست.",
                    modal.peer_name
                ),
            ),
        ),
        label(
            pal,
            t(
                app.lang,
                "The code includes the host address and port, both keys, tunnel address, MTU, LAN/Route All, DNS, keepalive, host name and messenger settings — the guest needs no other manual setup.",
                "این کد آدرس و پورت میزبان، هر دو کلید، آدرس تونل، MTU، تنظیمات LAN/Route All، DNS، keepalive، نام میزبان و تنظیمات پیام‌رسان را دارد — مهمان به تنظیم دستی دیگری نیاز ندارد.",
            ),
        ),
        field(
            pal,
            t(app.lang, "Host address in the code (editable)", "آدرس میزبان داخل کد (قابل تغییر)"),
            input(
                pal,
                t(app.lang, "IPv4 or hostname", "IPv4 یا نام میزبان").as_str(),
                modal.endpoint.as_str(),
                Message::CodeEndpointChanged,
            ),
        ),
    ]
    .spacing(10);
    if !modal.error.is_empty() {
        content = content.push(banner(
            pal,
            BannerKind::Warn,
            t(app.lang, "Address problem", "مشکل آدرس"),
            modal.error.clone(),
        ));
    }
    if modal.code.is_empty() {
        content = content.push(banner(
            pal,
            BannerKind::Info,
            t(app.lang, "No code yet", "هنوز کدی ساخته نشده"),
            t(
                app.lang,
                "Enter the host address above to build the code.",
                "برای ساخت کد، آدرس میزبان را بالا وارد کن.",
            ),
        ));
    } else {
        content = content.push(label(pal, t(app.lang, "D2 connection code", "کد اتصال D2")));
        content = content.push(copyable_value(
            pal,
            modal.code.clone(),
            t(app.lang, "Copy D2 code", "کپی کد D2"),
        ));
    }
    content = content.push(
        row![btn(
            pal,
            t(app.lang, "Close", "بستن"),
            ButtonKind::Ghost,
            Some(Message::CloseModal),
        ),]
        .spacing(8),
    );
    modal_shell(
        pal,
        t(
            app.lang,
            &format!("Connection code for {}", modal.peer_name),
            &format!("کد اتصال {}", modal.peer_name),
        ),
        content.into(),
    )
}

fn confirm_modal<'a>(
    app: &'a App,
    pal: &Palette,
    kind: ConfirmKind,
    peer_name: &str,
) -> Element<'a, Message> {
    let pal = *pal;
    let (title, body) = match kind {
        ConfirmKind::HostStop => (
            t(app.lang, "Stop hosting?", "میزبانی متوقف شود؟"),
            t(
                app.lang,
                "The tunnel and messenger will stop. People connected to you will be disconnected.",
                "تونل و پیام‌رسان متوقف می‌شوند و افراد متصل قطع خواهند شد.",
            ),
        ),
        ConfirmKind::PeerRemove => (
            t(app.lang, "Remove this person?", "این فرد حذف شود؟"),
            t(
                app.lang,
                &format!(
                    "Remove {peer_name}? Their config stops working; the others are not touched."
                ),
                &format!(
                    "{} حذف شود؟ کانفیگ این فرد از کار می‌افتد؛ بقیه دست نمی‌خورند.",
                    peer_name
                ),
            ),
        ),
        ConfirmKind::GuestLeave => (
            t(
                app.lang,
                "Disconnect from the host?",
                "اتصال مهمان قطع شود؟",
            ),
            t(
                app.lang,
                "The guest tunnel and messenger will stop.",
                "تونل مهمان و پیام‌رسان قطع می‌شوند.",
            ),
        ),
    };
    modal_shell(
        pal,
        title,
        column![
            text(body).size(13).color(pal.muted),
            row![
                btn(
                    pal,
                    t(app.lang, "Cancel", "لغو"),
                    ButtonKind::Ghost,
                    Some(Message::CloseModal),
                ),
                btn(
                    pal,
                    t(app.lang, "Yes, continue", "بله، ادامه بده"),
                    ButtonKind::Danger,
                    Some(Message::ConfirmAccept),
                ),
            ]
            .spacing(8),
        ]
        .spacing(14)
        .into(),
    )
}

fn guide_modal<'a>(app: &'a App, pal: &Palette, modal: &'a GuideModal) -> Element<'a, Message> {
    let pal = *pal;
    let mut content = column![].spacing(12);
    if modal.loading {
        content = content.push(label(
            pal,
            t(
                app.lang,
                "Identifying the router and preparing the guide…",
                "در حال شناسایی روتر و آماده‌سازی راهنما…",
            ),
        ));
    } else if let Some(guide) = &modal.data {
        if !modal.failed_reason.is_empty() {
            let reason = router_reason(app.lang, &modal.failed_reason);
            content = content.push(banner(
                pal,
                BannerKind::Warn,
                t(
                    app.lang,
                    "Automatic opening failed",
                    "بازکردن خودکار جواب نداد",
                ),
                t(
                    app.lang,
                    &format!("{reason}. Follow the steps below to open the port yourself."),
                    &format!("{reason}. با مراحل زیر خودت پورت را باز کن."),
                ),
            ));
        }
        content = content.push(guide_content(app, pal, guide));
        if let Some(check) = &app.router_check {
            let tone = if check.mapped == Some(true) {
                BannerKind::Good
            } else if check.double_nat || check.mapped == Some(false) {
                BannerKind::Warn
            } else {
                BannerKind::Info
            };
            content = content.push(banner(
                pal,
                tone,
                t(app.lang, "Router check result", "نتیجهٔ بررسی روتر"),
                router_check_text(app.lang, check),
            ));
        }
        content = content.push(
            row![
                btn_icon(
                    pal,
                    IconKind::Shield,
                    if app.router_check_busy {
                        t(app.lang, "Checking…", "در حال بررسی…")
                    } else {
                        t(app.lang, "Check router settings", "بررسی تنظیمات روتر")
                    },
                    ButtonKind::Secondary,
                    if app.router_check_busy {
                        None
                    } else {
                        Some(Message::RouterCheck)
                    },
                ),
                btn_icon(
                    pal,
                    IconKind::Refresh,
                    t(app.lang, "Refresh router info", "به‌روزرسانی اطلاعات روتر"),
                    ButtonKind::Ghost,
                    Some(Message::RouterGuide),
                ),
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Try automatic again", "تلاش دوبارهٔ خودکار"),
                    ButtonKind::Ghost,
                    if app.busy.is_none() {
                        Some(Message::RouterOpen)
                    } else {
                        None
                    },
                ),
                btn(
                    pal,
                    t(app.lang, "Done", "فهمیدم"),
                    ButtonKind::Primary,
                    Some(Message::CloseModal),
                ),
            ]
            .spacing(8),
        );
    } else {
        content = content.push(label(
            pal,
            t(
                app.lang,
                "Router information is not available yet.",
                "اطلاعات روتر هنوز آماده نیست.",
            ),
        ));
    }
    modal_shell(
        pal,
        t(
            app.lang,
            "Manual port forwarding guide",
            "راهنمای بازکردن دستی پورت روی روتر",
        ),
        scrollable(content)
            .height(Length::Fill)
            .width(Length::Fill)
            .into(),
    )
}

fn guide_content<'a>(app: &'a App, pal: Palette, guide: &'a GuideData) -> Element<'a, Message> {
    let router_name = if !guide.model.is_empty() {
        guide.model.clone()
    } else if !guide.brand.is_empty() {
        guide.brand.clone()
    } else {
        guide.address.clone()
    };
    let login = login_label(app.lang, &guide.login);
    let copy_specs = format!(
        "{}\n{}\n{}: {}\n{}: {}\n{}: {}\n{}: {}",
        t(app.lang, "Rule name: Dirin", "نام قانون: Dirin"),
        t(app.lang, "Protocol: UDP", "پروتکل: UDP"),
        t(app.lang, "External (WAN) port", "پورت خارجی (WAN)"),
        guide.port,
        t(app.lang, "Internal (LAN) port", "پورت داخلی (LAN)"),
        guide.port,
        t(app.lang, "Internal IP", "IP داخلی"),
        guide.local_ip,
        "MAC",
        guide.mac,
    );

    let mut chips = row![
        chip(
            pal,
            format!("{}: {}", t(app.lang, "Router", "روتر"), router_name),
            BannerKind::Info
        ),
        chip(
            pal,
            format!("{}: {}", t(app.lang, "Panel", "پنل"), guide.address),
            BannerKind::Info
        ),
        chip(
            pal,
            format!(
                "{}: {}",
                t(app.lang, "This computer", "این کامپیوتر"),
                guide.local_ip
            ),
            BannerKind::Info
        ),
        chip(
            pal,
            format!("{} {}", t(app.lang, "UDP", "UDP"), guide.port),
            BannerKind::Info
        ),
    ]
    .spacing(6);
    if !login.is_empty() {
        chips = chips.push(chip(pal, login.clone(), BannerKind::Info));
    }

    let mut col = column![chips].spacing(12);
    let mut values = column![
        row![
            value_box(pal, t(app.lang, "Rule name", "نام قانون"), "Dirin".into()),
            value_box(pal, t(app.lang, "Protocol", "پروتکل"), "UDP".into()),
        ]
        .spacing(8),
        row![
            value_box(
                pal,
                t(app.lang, "External port (WAN)", "پورت خارجی (WAN)"),
                guide.port.to_string()
            ),
            value_box(
                pal,
                t(app.lang, "Internal port (LAN)", "پورت داخلی (LAN)"),
                guide.port.to_string()
            ),
        ]
        .spacing(8),
        value_box(
            pal,
            t(
                app.lang,
                "Internal IP (this computer)",
                "IP داخلی (همین کامپیوتر)"
            ),
            guide.local_ip.clone()
        ),
    ]
    .spacing(8);
    if !guide.mac.is_empty() {
        values = values.push(value_box(
            pal,
            t(
                app.lang,
                "MAC address (for DHCP reservation)",
                "MAC این کامپیوتر (برای رزرو IP)",
            ),
            guide.mac.clone(),
        ));
    }
    col = col.push(card(
        pal,
        column![
            text(t(
                app.lang,
                "Enter these values in the router panel",
                "این مقادیر را در پنل روتر وارد کن"
            ))
            .size(14)
            .font(semibold())
            .color(pal.text),
            values,
            row![
                btn_icon(
                    pal,
                    IconKind::Copy,
                    t(app.lang, "Copy specs", "کپی مشخصات"),
                    ButtonKind::Primary,
                    Some(Message::Copy(copy_specs)),
                ),
                btn_icon(
                    pal,
                    IconKind::External,
                    t(app.lang, "Open router page", "باز کردن صفحهٔ روتر"),
                    ButtonKind::Secondary,
                    Some(Message::OpenUrl(guide.page_url.clone())),
                ),
            ]
            .spacing(8),
        ]
        .spacing(10),
    ));

    let login_hint = match guide.login.as_str() {
        "basic" => t(
            app.lang,
            "This router uses Basic login: the browser shows a username/password box. Enter the router admin password (usually printed on the label under the router).",
            "این روتر از ورود Basic استفاده می‌کند؛ مرورگر پنجرهٔ نام کاربری/رمز نشان می‌دهد. رمز مدیریت روتر را وارد کن (معمولاً پشت یا زیر روتر نوشته شده).",
        ),
        "form" => t(
            app.lang,
            "The router shows a web login form. Enter the admin username and password (usually on the label under the router).",
            "روتر فرم ورود وب نشان می‌دهد. نام کاربری و رمز مدیریت را وارد کن (معمولاً روی برچسب زیر روتر).",
        ),
        "openwrt" => t(
            app.lang,
            "This is an OpenWrt/LuCI panel; log in as root with the router admin password.",
            "این پنل OpenWrt/LuCI است؛ با نام کاربری root و رمز مدیریت وارد شو.",
        ),
        _ => t(
            app.lang,
            "Enter the router admin username and password. If you do not know them, check the label under the router.",
            "نام کاربری و رمز مدیریت روتر را وارد کن. اگر نمی‌دانی، برچسب زیر روتر را ببین.",
        ),
    };

    let steps = column![
        guide_step(
            app,
            pal,
            "1",
            t(app.lang, "Open the router panel", "وارد پنل مدیریت روتر شو"),
            t(
                app.lang,
                &format!(
                    "Open {} in a browser (the Open router page button does the same). {} If the page does not open, type {} in the address bar.",
                    guide.page_url, login_hint, guide.address
                ),
                &format!(
                    "آدرس {} را در مرورگر باز کن (دکمهٔ «باز کردن صفحهٔ روتر» همین کار را می‌کند). {} اگر صفحه باز نشد، خودت {} را در نوار آدرس بنویس.",
                    guide.page_url, login_hint, guide.address
                ),
            ),
        ),
        guide_step(
            app,
            pal,
            "2",
            t(app.lang, "Find the port forwarding page", "بخش فوروارد پورت را پیدا کن"),
            brand_menu_hint(app.lang, &guide.brand, guide.port, &guide.local_ip),
        ),
        guide_step(
            app,
            pal,
            "3",
            t(app.lang, "Create a new rule", "یک قانون فوروارد جدید بساز"),
            t(
                app.lang,
                &format!(
                    "Press Add / Add New / New Rule and enter: name Dirin (optional), Protocol UDP (important — not TCP), External/WAN port {}, Internal/LAN port {}, Internal IP {}. Leave Remote Host/Source empty or Any, enable it, then Save/Apply. If the router asks for a Port Range, use {} for both.",
                    guide.port, guide.port, guide.local_ip, guide.port
                ),
                &format!(
                    "روی Add / Add New / New Rule بزن و وارد کن: نام Dirin (اختیاری)، پروتکل UDP (مهم — نه TCP)، پورت خارجی/WAN {}، پورت داخلی/LAN {}، IP داخلی {}. Remote Host/Source را خالی یا Any بگذار، فعالش کن و Save/Apply را بزن. اگر روتر Port Range خواست، هر دو عدد را {} بگذار.",
                    guide.port, guide.port, guide.local_ip, guide.port
                ),
            ),
        ),
        guide_step(
            app,
            pal,
            "4",
            t(app.lang, "Keep this computer's IP fixed (recommended)", "IP کامپیوتر را ثابت نگه دار (پیشنهادی)"),
            t(
                app.lang,
                &format!(
                    "In DHCP Reservation / Static DHCP / Address Reservation, reserve {} for MAC {}. Otherwise the rule breaks when the router restarts or the IP changes.",
                    guide.local_ip, guide.mac
                ),
                &format!(
                    "در بخش DHCP Reservation / Static DHCP / Address Reservation، آدرس {} را برای MAC {} رزرو کن. وگرنه بعد از ری‌استارت روتر یا عوض شدن IP، قانون از کار می‌افتد.",
                    guide.local_ip, guide.mac
                ),
            ),
        ),
        guide_step(
            app,
            pal,
            "5",
            t(app.lang, "Test the port", "پورت را تست کن"),
            t(
                app.lang,
                &format!(
                    "{} After saving, connect from another network (for example mobile internet) with a D2 code, or ask your guest to connect. If the tunnel handshake succeeds and Diagnostics shows the device online, the port is open correctly.",
                    if app.snap.tunnel_up {
                        "Hosting is on right now."
                    } else {
                        "Hosting is off right now; press Start hosting on the Hosting page first so the computer firewall opens UDP too."
                    }
                ),
                &format!(
                    "{} بعد از ذخیره، از یک شبکهٔ دیگر (مثلاً اینترنت گوشی) با کد D2 وصل شو یا از مهمانت بخواه وصل شود. اگر هندشیک تونل برقرار شد و در عیب‌یابی دستگاه آنلاین دیده شد، پورت درست باز شده است.",
                    if app.snap.tunnel_up {
                        "میزبانی الان روشن است."
                    } else {
                        "الان میزبانی روشن نیست؛ اول در صفحهٔ «میزبانی» دکمهٔ «شروع میزبانی» را بزن تا فایروال کامپیوتر هم UDP را باز کند."
                    }
                ),
            ),
        ),
    ]
    .spacing(10);
    col = col.push(card(
        pal,
        column![
            text(t(app.lang, "Step by step", "مرحله به مرحله"))
                .size(14)
                .font(semibold())
                .color(pal.text),
            steps,
        ]
        .spacing(10),
    ));

    let sources = router::guide_sources(&guide.brand);
    if !sources.is_empty() {
        let mut source_col = column![
            text(t(app.lang, "Verified references", "منابع تأییدشده"))
                .size(14)
                .font(semibold())
                .color(pal.text),
            label(
                pal,
                t(
                    app.lang,
                    "These vendor pages were checked for the menu names above. Menu names can still differ slightly by firmware version.",
                    "این صفحه‌های رسمی برای نام منوهای بالا بررسی شده‌اند. نام منوها ممکن است بین نسخه‌های فریم‌ور کمی فرق کند.",
                ),
            ),
        ]
        .spacing(7);
        for (label_text, url) in sources {
            source_col = source_col.push(btn_icon(
                pal,
                IconKind::External,
                label_text.to_string(),
                ButtonKind::Ghost,
                Some(Message::OpenUrl(url.to_string())),
            ));
        }
        col = col.push(card(pal, source_col));
    }

    let mut checks = column![text(t(
        app.lang,
        "If it still does not work",
        "اگر باز هم وصل نشد"
    ))
    .size(14)
    .font(semibold())
    .color(pal.text),]
    .spacing(5);
    let bullets = [
        t(app.lang, "The protocol must be UDP and both external and internal ports must match.", "پروتکل باید UDP باشد و پورت خارجی و داخلی هر دو یکی باشند."),
        t(app.lang, "The internal IP must be this computer, not the router address.", "IP داخلی باید همین کامپیوتر باشد، نه آدرس روتر."),
        t(app.lang, "If the computer firewall is not firewalld/ufw, allow the UDP port manually; Dirin's firewall check shows the rules it manages.", "اگر فایروال کامپیوتر firewalld/ufw نیست، پورت UDP را دستی اجازه بده؛ بررسی فایروال دیرین قوانین مدیریت‌شده را نشان می‌دهد."),
        t(app.lang, "CGNAT or double NAT: if the WAN address on the router status page is private (10.x, 192.168.x, 172.16–31.x, 100.64–100.127) or differs from the public IP, this router alone is not enough. Ask your ISP for a public IP, bridge the modem, or forward on the second router too.", "CGNAT یا دو NAT: اگر آدرس WAN در صفحهٔ وضعیت روتر خصوصی است (10.x، 192.168.x، 172.16–31.x، 100.64–100.127) یا با IP عمومی فرق دارد، این روتر به‌تنهایی کافی نیست. از ISP IP عمومی بخواه، مودم را Bridge کن یا روی روتر دوم هم فوروارد کن."),
        t(app.lang, "If you have a separate modem and router, create the rule on both or put the modem in bridge mode.", "اگر مودم و روتر جدا داری، قانون را روی هر دو بساز یا مودم را Bridge کن."),
        t(app.lang, "After Save, reboot/apply the router if it has that option.", "بعد از Save، اگر روتر گزینهٔ Reboot/Apply دارد اعمالش کن."),
    ];
    for b in bullets {
        checks = checks.push(text(format!("• {b}")).size(12).color(pal.muted));
    }
    col = col.push(card(pal, checks));
    col = col.push(banner(
        pal,
        BannerKind::Info,
        t(app.lang, "How Dirin handles the router", "دیرین با روتر چه کار می‌کند"),
        t(
            app.lang,
            "Dirin tries UPnP IGD and NAT-PMP automatically and never logs into the router panel. The router password in Settings is stored locally only and is not used by this guide.",
            "دیرین فقط UPnP IGD و NAT-PMP را خودکار امتحان می‌کند و هرگز وارد پنل روتر نمی‌شود. رمز روتر در تنظیمات فقط محلی ذخیره می‌شود و این راهنما از آن استفاده نمی‌کند.",
        ),
    ));
    col.into()
}

fn value_box<'a>(pal: Palette, label_text: String, value: String) -> Element<'a, Message> {
    container(
        column![
            text(label_text).size(11).color(pal.muted),
            text(value).size(14).font(semibold()).color(pal.text),
        ]
        .spacing(3),
    )
    .padding([9, 11])
    .width(Length::FillPortion(1))
    .style(theme::input_container_style(pal))
    .into()
}

fn guide_step<'a>(
    app: &'a App,
    pal: Palette,
    number: &'static str,
    title: String,
    body: String,
) -> Element<'a, Message> {
    let _ = app;
    let num = container(text(number).size(12).font(bold()).color(pal.accent))
        .padding([4, 9])
        .style(theme::chip_style(pal, BannerKind::Info));
    row![
        num,
        column![
            text(title).size(13).font(semibold()).color(pal.text),
            text(body).size(12).color(pal.muted),
        ]
        .spacing(3)
        .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Start)
    .into()
}

fn brand_menu_hint(lang: Lang, brand: &str, port: u16, ip: &str) -> String {
    let brand = brand.to_lowercase();
    if lang.is_fa() {
        match brand.as_str() {
            "tplink" => "TP-Link: در منوی Advanced → NAT Forwarding → Virtual Servers (یا Port Forwarding) قانون اضافه کن.".into(),
            "asus" => "ASUS: منوی WAN → Virtual Server / Port Forwarding؛ گزینهٔ Enable Port Forwarding را روشن کن و Add profile بزن.".into(),
            "huawei" => "Huawei: More Functions → Security Settings → NAT Services → Port Forwarding.".into(),
            "netgear" => "NETGEAR: ADVANCED → Advanced Setup → Port Forwarding/Port Triggering → Add Custom Service.".into(),
            "dlink" => "D-Link: Advanced → Port Forwarding (Virtual Server).".into(),
            "mikrotik" => format!("MikroTik (RouterOS): IP → Firewall → NAT؛ یک قانون dstnat با Protocol=udp، Dst. Port={port} و To Addresses={ip}:{port} بساز."),
            "fritz" => "FRITZ!Box: Internet → Permit Access (Freigaben) → Port Sharing → Add device → Static port sharing.".into(),
            _ => "برای این فریم‌ور راهنمای رسمی پیدا نشد. در روترهای مبتنی بر Realtek WebServer (از جمله Realtron WebServer 1.1) نام منوها فرق دارد؛ زیر Advanced، NAT، Firewall یا Network دنبال Port Forwarding / Virtual Server / Port Mapping بگرد.".into(),
        }
    } else {
        match brand.as_str() {
            "tplink" => "TP-Link: go to Advanced → NAT Forwarding → Virtual Servers (or Port Forwarding) and add a rule.".into(),
            "asus" => "ASUS: go to WAN → Virtual Server / Port Forwarding, turn Enable Port Forwarding ON and press Add profile.".into(),
            "huawei" => "Huawei: go to More Functions → Security Settings → NAT Services → Port Forwarding.".into(),
            "netgear" => "NETGEAR: go to ADVANCED → Advanced Setup → Port Forwarding/Port Triggering → Add Custom Service.".into(),
            "dlink" => "D-Link: go to Advanced → Port Forwarding (Virtual Server).".into(),
            "mikrotik" => format!("MikroTik (RouterOS): IP → Firewall → NAT; add a dstnat rule with Protocol=udp, Dst. Port={port} and To Addresses={ip}:{port}."),
            "fritz" => "FRITZ!Box: Internet → Permit Access (Freigaben) → Port Sharing → Add device → Static port sharing.".into(),
            _ => "No official manual was found for this firmware. Realtek-based router interfaces (including Realtron WebServer 1.1) use different menu names; look under Advanced, NAT, Firewall or Network for Port Forwarding / Virtual Server / Port Mapping.".into(),
        }
    }
}
