use iced::widget::{
    button, checkbox, container, progress_bar, scrollable, text_editor, text_input,
};
use iced::{Background, Border, Color, Shadow, Theme};

pub const UI_FONT_FAMILY: &str = "Vazirmatn";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn from_setting(value: &str) -> Self {
        match value {
            "dark" => ThemeMode::Dark,
            "light" => ThemeMode::Light,
            _ => ThemeMode::System,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    pub fn is_dark(self) -> bool {
        match self {
            ThemeMode::Light => false,
            _ => true,
        }
    }

    pub fn iced_theme(self) -> Theme {
        if self.is_dark() {
            Theme::Dark
        } else {
            Theme::Light
        }
    }

    pub fn toggled(self) -> Self {
        if self.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub sidebar: Color,
    pub card: Color,
    pub card_alt: Color,
    pub border: Color,
    pub border_strong: Color,
    pub input_bg: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub good: Color,
    pub good_soft: Color,
    pub warn: Color,
    pub warn_soft: Color,
    pub bad: Color,
    pub bad_soft: Color,
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: rgb(9, 14, 20),
            sidebar: rgb(13, 20, 28),
            card: rgb(17, 26, 36),
            card_alt: rgb(21, 32, 44),
            border: rgb(31, 45, 61),
            border_strong: rgb(46, 66, 88),
            input_bg: rgb(11, 18, 26),
            text: rgb(232, 239, 247),
            muted: rgb(143, 161, 181),
            faint: rgb(96, 114, 134),
            accent: rgb(45, 212, 191),
            accent_soft: Color::from_rgba(45.0 / 255.0, 212.0 / 255.0, 191.0 / 255.0, 0.14),
            on_accent: rgb(4, 38, 35),
            good: rgb(52, 211, 153),
            good_soft: Color::from_rgba(52.0 / 255.0, 211.0 / 255.0, 153.0 / 255.0, 0.13),
            warn: rgb(251, 191, 36),
            warn_soft: Color::from_rgba(251.0 / 255.0, 191.0 / 255.0, 36.0 / 255.0, 0.13),
            bad: rgb(248, 113, 113),
            bad_soft: Color::from_rgba(248.0 / 255.0, 113.0 / 255.0, 113.0 / 255.0, 0.14),
        }
    } else {
        Palette {
            bg: rgb(243, 246, 250),
            sidebar: rgb(255, 255, 255),
            card: rgb(255, 255, 255),
            card_alt: rgb(247, 250, 253),
            border: rgb(224, 232, 241),
            border_strong: rgb(203, 215, 228),
            input_bg: rgb(248, 251, 254),
            text: rgb(15, 23, 42),
            muted: rgb(92, 111, 133),
            faint: rgb(133, 150, 168),
            accent: rgb(13, 148, 136),
            accent_soft: Color::from_rgba(13.0 / 255.0, 148.0 / 255.0, 136.0 / 255.0, 0.12),
            on_accent: rgb(255, 255, 255),
            good: rgb(5, 150, 105),
            good_soft: Color::from_rgba(5.0 / 255.0, 150.0 / 255.0, 105.0 / 255.0, 0.12),
            warn: rgb(180, 83, 9),
            warn_soft: Color::from_rgba(217.0 / 255.0, 119.0 / 255.0, 6.0 / 255.0, 0.12),
            bad: rgb(220, 38, 38),
            bad_soft: Color::from_rgba(220.0 / 255.0, 38.0 / 255.0, 38.0 / 255.0, 0.10),
        }
    }
}

fn alpha(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

pub fn app_bg(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.bg)),
        text_color: Some(pal.text),
        ..Default::default()
    }
}

pub fn sidebar_bg(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.sidebar)),
        text_color: Some(pal.text),
        border: Border {
            color: pal.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_style(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.card)),
        text_color: Some(pal.text),
        border: Border {
            color: pal.border,
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn soft_card_style(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.card_alt)),
        text_color: Some(pal.text),
        border: Border {
            color: pal.border,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn input_container_style(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.input_bg)),
        text_color: Some(pal.text),
        border: Border {
            color: pal.border_strong,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BannerKind {
    Info,
    Good,
    Warn,
    Bad,
}

pub fn banner_style(pal: Palette, kind: BannerKind) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (bg, border, text) = match kind {
            BannerKind::Info => (pal.accent_soft, alpha(pal.accent, 0.35), pal.text),
            BannerKind::Good => (pal.good_soft, alpha(pal.good, 0.35), pal.text),
            BannerKind::Warn => (pal.warn_soft, alpha(pal.warn, 0.40), pal.text),
            BannerKind::Bad => (pal.bad_soft, alpha(pal.bad, 0.40), pal.text),
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(text),
            border: Border {
                color: border,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn chip_style(pal: Palette, tone: BannerKind) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (bg, border, text) = match tone {
            BannerKind::Info => (alpha(pal.accent, 0.12), alpha(pal.accent, 0.35), pal.accent),
            BannerKind::Good => (pal.good_soft, alpha(pal.good, 0.35), pal.good),
            BannerKind::Warn => (pal.warn_soft, alpha(pal.warn, 0.35), pal.warn),
            BannerKind::Bad => (pal.bad_soft, alpha(pal.bad, 0.35), pal.bad),
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(text),
            border: Border {
                color: border,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    Subtle,
}

pub fn button_style(
    pal: Palette,
    kind: ButtonKind,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let (bg, fg, _border_color) = match kind {
            ButtonKind::Primary => (
                if pressed {
                    Color {
                        a: 0.85,
                        ..pal.accent
                    }
                } else if hovered {
                    pal.accent
                } else {
                    pal.accent
                },
                pal.on_accent,
                Color::TRANSPARENT,
            ),
            ButtonKind::Secondary => (
                if pressed {
                    pal.border_strong
                } else if hovered {
                    pal.border
                } else {
                    pal.card_alt
                },
                pal.text,
                pal.border_strong,
            ),
            ButtonKind::Ghost => (
                if hovered || pressed {
                    pal.accent_soft
                } else {
                    Color::TRANSPARENT
                },
                pal.text,
                pal.border,
            ),
            ButtonKind::Danger => (
                if hovered || pressed {
                    pal.bad_soft
                } else {
                    alpha(pal.bad, 0.08)
                },
                pal.bad,
                alpha(pal.bad, 0.35),
            ),
            ButtonKind::Subtle => (
                if hovered || pressed {
                    pal.accent_soft
                } else {
                    Color::TRANSPARENT
                },
                pal.muted,
                Color::TRANSPARENT,
            ),
        };
        let bg = if disabled { alpha(bg, 0.35) } else { bg };
        let fg = if disabled { pal.faint } else { fg };
        let (width, border_color) = match kind {
            ButtonKind::Primary => (0.0, Color::TRANSPARENT),
            ButtonKind::Secondary => (1.0, pal.border_strong),
            ButtonKind::Ghost => (1.0, pal.border),
            ButtonKind::Danger => (1.0, alpha(pal.bad, 0.35)),
            ButtonKind::Subtle => (0.0, Color::TRANSPARENT),
        };
        button::Style {
            background: if bg.a <= 0.001 {
                None
            } else {
                Some(Background::Color(bg))
            },
            text_color: fg,
            border: Border {
                color: if disabled { pal.border } else { border_color },
                width,
                radius: 10.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn nav_button_style(
    pal: Palette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            pal.accent_soft
        } else if hovered {
            alpha(pal.text, 0.05)
        } else {
            Color::TRANSPARENT
        };
        let fg = if active { pal.accent } else { pal.text };
        button::Style {
            background: if bg.a > 0.0 {
                Some(Background::Color(bg))
            } else {
                None
            },
            text_color: fg,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 11.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn input_style(pal: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(pal.input_bg),
            border: Border {
                color: if focused {
                    pal.accent
                } else {
                    pal.border_strong
                },
                width: if focused { 1.5 } else { 1.0 },
                radius: 10.0.into(),
            },
            icon: pal.muted,
            placeholder: pal.faint,
            value: pal.text,
            selection: alpha(pal.accent, 0.35),
        }
    }
}

pub fn editor_style(pal: Palette) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_theme, status| {
        let focused = matches!(status, text_editor::Status::Focused { .. });
        text_editor::Style {
            background: Background::Color(pal.input_bg),
            border: Border {
                color: if focused {
                    pal.accent
                } else {
                    pal.border_strong
                },
                width: if focused { 1.5 } else { 1.0 },
                radius: 10.0.into(),
            },
            placeholder: pal.faint,
            value: pal.text,
            selection: alpha(pal.accent, 0.35),
        }
    }
}

pub fn checkbox_style(pal: Palette) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    move |_theme, status| {
        let hovered = matches!(status, checkbox::Status::Hovered { .. });
        checkbox::Style {
            background: if matches!(status, checkbox::Status::Active { is_checked: true }) {
                Background::Color(pal.accent)
            } else {
                Background::Color(pal.input_bg)
            },
            icon_color: pal.on_accent,
            border: Border {
                color: if hovered {
                    pal.accent
                } else {
                    pal.border_strong
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            text_color: Some(pal.text),
        }
    }
}

pub fn scrollable_style(pal: Palette) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut style = scrollable::default(theme, status);
        style.container = container::Style::default();
        style.vertical_rail.background = None;
        style.vertical_rail.border = Border::default();
        style.vertical_rail.scroller.background = Background::Color(alpha(pal.muted, 0.35));
        style.vertical_rail.scroller.border = Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        };
        style.horizontal_rail.background = None;
        style.horizontal_rail.scroller.background = Background::Color(alpha(pal.muted, 0.35));
        style
    }
}

pub fn progress_style(pal: Palette) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(alpha(pal.muted, 0.20)),
        bar: Background::Color(pal.accent),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        },
    }
}
