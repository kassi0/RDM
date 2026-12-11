use crate::model::Protocol;
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_main: Color,
    pub bg_sidebar: Color,
    pub bg_surface: Color,
    pub bg_elevated: Color,
    pub border: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg_main: Color::from_rgb8(13, 17, 23),
            bg_sidebar: Color::from_rgb8(22, 27, 34),
            bg_surface: Color::from_rgb8(28, 33, 40),
            bg_elevated: Color::from_rgb8(38, 44, 54),
            border: Color::from_rgb8(48, 54, 61),
            text_primary: Color::from_rgb8(230, 237, 243),
            text_muted: Color::from_rgb8(139, 148, 158),
            accent: Color::from_rgb8(59, 130, 246),
            accent_hover: Color::from_rgb8(37, 99, 235),
            success: Color::from_rgb8(34, 197, 94),
            warning: Color::from_rgb8(245, 158, 11),
            danger: Color::from_rgb8(239, 68, 68),
        }
    } else {
        Palette {
            bg_main: Color::from_rgb8(246, 248, 250),
            bg_sidebar: Color::from_rgb8(255, 255, 255),
            bg_surface: Color::from_rgb8(255, 255, 255),
            bg_elevated: Color::from_rgb8(234, 238, 242),
            border: Color::from_rgb8(208, 215, 222),
            text_primary: Color::from_rgb8(31, 35, 40),
            text_muted: Color::from_rgb8(101, 109, 118),
            accent: Color::from_rgb8(37, 99, 235),
            accent_hover: Color::from_rgb8(29, 78, 216),
            success: Color::from_rgb8(22, 163, 74),
            warning: Color::from_rgb8(217, 119, 6),
            danger: Color::from_rgb8(220, 38, 38),
        }
    }
}

pub fn protocol_color(proto: Protocol) -> Color {
    match proto {
        Protocol::Rdp => Color::from_rgb8(59, 130, 246),
        Protocol::Ssh => Color::from_rgb8(16, 185, 129),
        Protocol::Sftp => Color::from_rgb8(245, 158, 11),
        Protocol::Vnc => Color::from_rgb8(168, 85, 247),
    }
}

pub fn main_bg(dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = palette(dark);
        container::Style {
            background: Some(Background::Color(p.bg_main)),
            text_color: Some(p.text_primary),
            ..Default::default()
        }
    }
}

pub fn sidebar_bg(dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = palette(dark);
        container::Style {
            background: Some(Background::Color(p.bg_sidebar)),
            text_color: Some(p.text_primary),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn card_style(dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = palette(dark);
        container::Style {
            background: Some(Background::Color(p.bg_surface)),
            text_color: Some(p.text_primary),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow::default(),
            ..Default::default()
        }
    }
}

pub fn badge_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color { a: 0.18, ..color })),
        text_color: Some(color),
        border: Border {
            color: Color { a: 0.45, ..color },
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_bar_style(dark: bool, is_error: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = palette(dark);
        let bg = if is_error {
            Color { a: 0.18, ..p.danger }
        } else {
            p.bg_sidebar
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(if is_error { p.danger } else { p.text_muted }),
            border: Border {
                color: if is_error { p.danger } else { p.border },
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn primary_button(dark: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = palette(dark);
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.accent_hover,
            button::Status::Disabled => Color { a: 0.45, ..p.accent },
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn secondary_button(dark: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = palette(dark);
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.bg_elevated,
            _ => p.bg_surface,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text_primary,
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn danger_button(dark: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = palette(dark);
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(185, 28, 28),
            _ => p.danger,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_button(dark: bool, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = palette(dark);
        let bg = if active {
            Some(Background::Color(p.bg_elevated))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(Color { a: 0.5, ..p.bg_elevated }))
                }
                _ => None,
            }
        };
        button::Style {
            background: bg,
            text_color: if active { p.text_primary } else { p.text_muted },
            border: Border {
                color: if active { p.accent } else { Color::TRANSPARENT },
                width: if active { 1.0 } else { 0.0 },
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(dark: bool) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let p = palette(dark);
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.text_muted,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(p.bg_main),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: Color { a: 0.35, ..p.accent },
        }
    }
}
