use crate::model::{AccentPalette, Protocol, ThemePreset};
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme};
use std::sync::{OnceLock, RwLock};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeAppearance {
    pub preset: ThemePreset,
    pub accent: AccentPalette,
    pub has_background_image: bool,
    pub background_opacity: u8,
}

impl Default for ThemeAppearance {
    fn default() -> Self {
        Self {
            preset: ThemePreset::Midnight,
            accent: AccentPalette::ThemeDefault,
            has_background_image: false,
            background_opacity: crate::model::default_bg_opacity(),
        }
    }
}

static ACTIVE_THEME: OnceLock<RwLock<ThemeAppearance>> = OnceLock::new();

fn active_theme_lock() -> &'static RwLock<ThemeAppearance> {
    ACTIVE_THEME.get_or_init(|| RwLock::new(ThemeAppearance::default()))
}

pub fn set_active_theme(appearance: ThemeAppearance) {
    if let Ok(mut guard) = active_theme_lock().write() {
        *guard = appearance;
    }
}

pub fn active_theme() -> ThemeAppearance {
    active_theme_lock()
        .read()
        .map(|g| *g)
        .unwrap_or_default()
}

pub fn preset_palette(preset: ThemePreset) -> Palette {
    match preset {
        ThemePreset::Midnight => Palette {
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
        },
        ThemePreset::CleanLight => Palette {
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
        },
        ThemePreset::Nord => Palette {
            bg_main: Color::from_rgb8(46, 52, 64),
            bg_sidebar: Color::from_rgb8(54, 61, 75),
            bg_surface: Color::from_rgb8(59, 66, 82),
            bg_elevated: Color::from_rgb8(67, 76, 94),
            border: Color::from_rgb8(76, 86, 106),
            text_primary: Color::from_rgb8(236, 239, 244),
            text_muted: Color::from_rgb8(178, 188, 206),
            accent: Color::from_rgb8(136, 192, 208),
            accent_hover: Color::from_rgb8(129, 161, 193),
            success: Color::from_rgb8(163, 190, 140),
            warning: Color::from_rgb8(235, 203, 139),
            danger: Color::from_rgb8(191, 97, 106),
        },
        ThemePreset::Dracula => Palette {
            bg_main: Color::from_rgb8(30, 31, 41),
            bg_sidebar: Color::from_rgb8(37, 39, 52),
            bg_surface: Color::from_rgb8(40, 42, 54),
            bg_elevated: Color::from_rgb8(68, 71, 90),
            border: Color::from_rgb8(82, 86, 112),
            text_primary: Color::from_rgb8(248, 248, 242),
            text_muted: Color::from_rgb8(159, 170, 205),
            accent: Color::from_rgb8(189, 147, 249),
            accent_hover: Color::from_rgb8(160, 114, 232),
            success: Color::from_rgb8(80, 250, 123),
            warning: Color::from_rgb8(255, 184, 108),
            danger: Color::from_rgb8(255, 85, 85),
        },
        ThemePreset::CatppuccinMocha => Palette {
            bg_main: Color::from_rgb8(24, 24, 37),
            bg_sidebar: Color::from_rgb8(30, 30, 46),
            bg_surface: Color::from_rgb8(38, 39, 58),
            bg_elevated: Color::from_rgb8(49, 50, 68),
            border: Color::from_rgb8(69, 71, 90),
            text_primary: Color::from_rgb8(205, 214, 244),
            text_muted: Color::from_rgb8(166, 173, 200),
            accent: Color::from_rgb8(137, 180, 250),
            accent_hover: Color::from_rgb8(116, 199, 236),
            success: Color::from_rgb8(166, 227, 161),
            warning: Color::from_rgb8(249, 226, 175),
            danger: Color::from_rgb8(243, 139, 168),
        },
        ThemePreset::TokyoNight => Palette {
            bg_main: Color::from_rgb8(22, 22, 30),
            bg_sidebar: Color::from_rgb8(26, 27, 38),
            bg_surface: Color::from_rgb8(32, 35, 50),
            bg_elevated: Color::from_rgb8(41, 46, 66),
            border: Color::from_rgb8(59, 66, 97),
            text_primary: Color::from_rgb8(192, 202, 245),
            text_muted: Color::from_rgb8(139, 149, 194),
            accent: Color::from_rgb8(122, 162, 247),
            accent_hover: Color::from_rgb8(96, 138, 228),
            success: Color::from_rgb8(158, 206, 106),
            warning: Color::from_rgb8(224, 175, 104),
            danger: Color::from_rgb8(247, 118, 142),
        },
        ThemePreset::EmeraldForest => Palette {
            bg_main: Color::from_rgb8(12, 23, 20),
            bg_sidebar: Color::from_rgb8(18, 33, 28),
            bg_surface: Color::from_rgb8(24, 42, 36),
            bg_elevated: Color::from_rgb8(32, 56, 48),
            border: Color::from_rgb8(45, 77, 66),
            text_primary: Color::from_rgb8(230, 244, 238),
            text_muted: Color::from_rgb8(146, 182, 168),
            accent: Color::from_rgb8(16, 185, 129),
            accent_hover: Color::from_rgb8(5, 150, 105),
            success: Color::from_rgb8(52, 211, 153),
            warning: Color::from_rgb8(251, 191, 36),
            danger: Color::from_rgb8(248, 113, 113),
        },
        ThemePreset::SunsetAmber => Palette {
            bg_main: Color::from_rgb8(26, 18, 22),
            bg_sidebar: Color::from_rgb8(36, 24, 29),
            bg_surface: Color::from_rgb8(46, 31, 37),
            bg_elevated: Color::from_rgb8(61, 41, 49),
            border: Color::from_rgb8(85, 56, 66),
            text_primary: Color::from_rgb8(247, 236, 230),
            text_muted: Color::from_rgb8(193, 162, 156),
            accent: Color::from_rgb8(245, 158, 11),
            accent_hover: Color::from_rgb8(217, 119, 6),
            success: Color::from_rgb8(74, 222, 128),
            warning: Color::from_rgb8(251, 191, 36),
            danger: Color::from_rgb8(251, 113, 133),
        },
        ThemePreset::OceanBreeze => Palette {
            bg_main: Color::from_rgb8(236, 244, 250),
            bg_sidebar: Color::from_rgb8(247, 251, 255),
            bg_surface: Color::from_rgb8(255, 255, 255),
            bg_elevated: Color::from_rgb8(222, 234, 246),
            border: Color::from_rgb8(187, 208, 228),
            text_primary: Color::from_rgb8(18, 41, 66),
            text_muted: Color::from_rgb8(84, 110, 138),
            accent: Color::from_rgb8(14, 116, 144),
            accent_hover: Color::from_rgb8(8, 145, 178),
            success: Color::from_rgb8(22, 163, 74),
            warning: Color::from_rgb8(217, 119, 6),
            danger: Color::from_rgb8(220, 38, 38),
        },
        ThemePreset::WarmSand => Palette {
            bg_main: Color::from_rgb8(247, 243, 236),
            bg_sidebar: Color::from_rgb8(253, 250, 245),
            bg_surface: Color::from_rgb8(255, 253, 249),
            bg_elevated: Color::from_rgb8(236, 228, 214),
            border: Color::from_rgb8(214, 201, 182),
            text_primary: Color::from_rgb8(46, 37, 30),
            text_muted: Color::from_rgb8(120, 103, 89),
            accent: Color::from_rgb8(194, 65, 12),
            accent_hover: Color::from_rgb8(154, 52, 18),
            success: Color::from_rgb8(21, 128, 61),
            warning: Color::from_rgb8(217, 119, 6),
            danger: Color::from_rgb8(220, 38, 38),
        },
    }
}

pub fn accent_swatch_color(accent: AccentPalette, base: &Palette) -> (Color, Color) {
    match accent {
        AccentPalette::ThemeDefault => (base.accent, base.accent_hover),
        AccentPalette::Blue => (
            Color::from_rgb8(59, 130, 246),
            Color::from_rgb8(37, 99, 235),
        ),
        AccentPalette::Emerald => (
            Color::from_rgb8(16, 185, 129),
            Color::from_rgb8(5, 150, 105),
        ),
        AccentPalette::Violet => (
            Color::from_rgb8(139, 92, 246),
            Color::from_rgb8(124, 58, 237),
        ),
        AccentPalette::Rose => (
            Color::from_rgb8(244, 63, 94),
            Color::from_rgb8(225, 29, 72),
        ),
        AccentPalette::Amber => (
            Color::from_rgb8(245, 158, 11),
            Color::from_rgb8(217, 119, 6),
        ),
        AccentPalette::Cyan => (
            Color::from_rgb8(6, 182, 212),
            Color::from_rgb8(8, 145, 178),
        ),
        AccentPalette::Red => (
            Color::from_rgb8(239, 68, 68),
            Color::from_rgb8(220, 38, 38),
        ),
        AccentPalette::Teal => (
            Color::from_rgb8(20, 184, 166),
            Color::from_rgb8(13, 148, 136),
        ),
    }
}

pub fn resolved_palette(appearance: ThemeAppearance) -> Palette {
    let mut p = preset_palette(appearance.preset);
    let (accent, accent_hover) = accent_swatch_color(appearance.accent, &p);
    p.accent = accent;
    p.accent_hover = accent_hover;
    p
}

pub fn palette(_dark: bool) -> Palette {
    resolved_palette(active_theme())
}

pub fn iced_theme() -> Theme {
    let p = resolved_palette(active_theme());
    Theme::custom(
        "Remote Access Manager",
        iced::theme::Palette {
            background: p.bg_main,
            text: p.text_primary,
            primary: p.accent,
            success: p.success,
            warning: p.warning,
            danger: p.danger,
        },
    )
}

fn surface_alpha(appearance: ThemeAppearance, base_alpha: f32) -> f32 {
    if !appearance.has_background_image {
        return 1.0;
    }
    let boost = (appearance.background_opacity.clamp(20, 95) as f32 - 50.0) * 0.0018;
    (base_alpha + boost).clamp(0.74, 0.94)
}

pub fn protocol_color(proto: Protocol) -> Color {
    match proto {
        Protocol::Rdp => Color::from_rgb8(59, 130, 246),
        Protocol::Ssh => Color::from_rgb8(16, 185, 129),
        Protocol::Sftp => Color::from_rgb8(245, 158, 11),
        Protocol::Vnc => Color::from_rgb8(168, 85, 247),
    }
}

pub fn main_bg(_dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let app = active_theme();
        let p = resolved_palette(app);
        let bg = if app.has_background_image {
            Color::TRANSPARENT
        } else {
            p.bg_main
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(p.text_primary),
            ..Default::default()
        }
    }
}

pub fn opaque_main_bg(_dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = resolved_palette(active_theme());
        container::Style {
            background: Some(Background::Color(p.bg_main)),
            text_color: Some(p.text_primary),
            ..Default::default()
        }
    }
}

pub fn overlay_scrim_style(appearance: ThemeAppearance) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = resolved_palette(appearance);
        let alpha = appearance.background_opacity.clamp(20, 95) as f32 / 100.0;
        container::Style {
            background: Some(Background::Color(Color {
                a: alpha,
                ..p.bg_main
            })),
            text_color: Some(p.text_primary),
            ..Default::default()
        }
    }
}

pub fn sidebar_bg(_dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let app = active_theme();
        let p = resolved_palette(app);
        let alpha = surface_alpha(app, 0.84);
        container::Style {
            background: Some(Background::Color(Color {
                a: alpha,
                ..p.bg_sidebar
            })),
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

pub fn card_style(_dark: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let app = active_theme();
        let p = resolved_palette(app);
        let alpha = surface_alpha(app, 0.86);
        container::Style {
            background: Some(Background::Color(Color {
                a: alpha,
                ..p.bg_surface
            })),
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

pub fn status_bar_style(_dark: bool, is_error: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let app = active_theme();
        let p = resolved_palette(app);
        let bg = if is_error {
            Color {
                a: if app.has_background_image { 0.82 } else { 0.18 },
                ..p.danger
            }
        } else {
            Color {
                a: surface_alpha(app, 0.86),
                ..p.bg_sidebar
            }
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(if is_error {
                if app.has_background_image {
                    Color::WHITE
                } else {
                    p.danger
                }
            } else {
                p.text_muted
            }),
            border: Border {
                color: if is_error { p.danger } else { p.border },
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn primary_button(_dark: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = resolved_palette(active_theme());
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

pub fn secondary_button(_dark: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let app = active_theme();
        let p = resolved_palette(app);
        let alpha = surface_alpha(app, 0.88);
        let raw_bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.bg_elevated,
            _ => p.bg_surface,
        };
        button::Style {
            background: Some(Background::Color(Color { a: alpha, ..raw_bg })),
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

pub fn danger_button(_dark: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = resolved_palette(active_theme());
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

pub fn ghost_button(_dark: bool, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = resolved_palette(active_theme());
        let bg = if active {
            Some(Background::Color(p.bg_elevated))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(Color {
                        a: 0.5,
                        ..p.bg_elevated
                    }))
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

pub fn input_style(_dark: bool) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let app = active_theme();
        let p = resolved_palette(app);
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.text_muted,
            _ => p.border,
        };
        let alpha = surface_alpha(app, 0.90);
        text_input::Style {
            background: Background::Color(Color {
                a: alpha,
                ..p.bg_main
            }),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: Color {
                a: 0.35,
                ..p.accent
            },
        }
    }
}

pub fn theme_preset_card_button(
    preset: ThemePreset,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let active = resolved_palette(active_theme());
        let card_p = preset_palette(preset);
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => card_p.bg_elevated,
            _ => card_p.bg_surface,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: card_p.text_primary,
            border: Border {
                color: if selected {
                    active.accent
                } else {
                    card_p.border
                },
                width: if selected { 2.0 } else { 1.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn accent_swatch_button(
    swatch: Color,
    selected: bool,
    border_idle: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let active = resolved_palette(active_theme());
        let bg = if selected {
            Color { a: 0.24, ..swatch }
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => Color { a: 0.14, ..swatch },
                _ => active.bg_elevated,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: active.text_primary,
            border: Border {
                color: if selected { swatch } else { border_idle },
                width: if selected { 2.0 } else { 1.0 },
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn swatch_dot_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: Color { a: 0.55, ..Color::WHITE },
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_theme_presets_and_accents_resolve_cleanly() {
        for preset in ThemePreset::ALL {
            let base = preset_palette(preset);
            assert_ne!(base.bg_main, base.text_primary);
            for accent in AccentPalette::ALL {
                let appearance = ThemeAppearance {
                    preset,
                    accent,
                    has_background_image: false,
                    background_opacity: 78,
                };
                let resolved = resolved_palette(appearance);
                if accent == AccentPalette::ThemeDefault {
                    assert_eq!(resolved.accent, base.accent);
                } else {
                    let (expected, _) = accent_swatch_color(accent, &base);
                    assert_eq!(resolved.accent, expected);
                }
            }
        }
    }

    #[test]
    fn set_active_theme_updates_palette_and_iced_theme() {
        let prev = active_theme();
        set_active_theme(ThemeAppearance {
            preset: ThemePreset::Dracula,
            accent: AccentPalette::Emerald,
            has_background_image: true,
            background_opacity: 65,
        });

        let p = palette(true);
        assert_eq!(p.bg_main, preset_palette(ThemePreset::Dracula).bg_main);
        assert_eq!(p.accent, Color::from_rgb8(16, 185, 129));
        let theme = iced_theme();
        assert_eq!(theme.palette().primary, Color::from_rgb8(16, 185, 129));

        set_active_theme(prev);
    }
}
