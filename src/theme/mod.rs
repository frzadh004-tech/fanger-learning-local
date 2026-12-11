use ratatui::style::{Color, Modifier, Style};
use std::sync::RwLock;

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct ThemePalette {
    pub background: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub primary: Color,
    pub secondary: Color,
    pub accent: Color,
    pub text: Color,
    pub muted: Color,
    pub border: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub selection: Color,
    pub code_background: Color,
}

pub const FANGER_PRO: ThemePalette = ThemePalette {
    background: Color::Rgb(10, 12, 18),
    surface: Color::Rgb(17, 20, 29),
    surface_alt: Color::Rgb(22, 26, 38),
    primary: Color::Rgb(87, 210, 226),
    secondary: Color::Rgb(159, 134, 255),
    accent: Color::Rgb(87, 210, 226),
    text: Color::Rgb(226, 230, 239),
    muted: Color::Rgb(145, 153, 174),
    border: Color::Rgb(49, 55, 72),
    success: Color::Rgb(96, 210, 157),
    warning: Color::Rgb(232, 183, 95),
    error: Color::Rgb(255, 120, 138),
    selection: Color::Rgb(22, 26, 38),
    code_background: Color::Rgb(14, 16, 24),
};

pub const MIDNIGHT: ThemePalette = ThemePalette {
    background: Color::Rgb(7, 11, 20),
    surface: Color::Rgb(13, 18, 31),
    surface_alt: Color::Rgb(19, 25, 42),
    primary: Color::Rgb(88, 166, 255),
    secondary: Color::Rgb(180, 142, 255),
    accent: Color::Rgb(88, 166, 255),
    text: Color::Rgb(230, 237, 243),
    muted: Color::Rgb(139, 148, 158),
    border: Color::Rgb(48, 54, 61),
    success: Color::Rgb(63, 185, 80),
    warning: Color::Rgb(210, 153, 34),
    error: Color::Rgb(248, 81, 73),
    selection: Color::Rgb(33, 38, 45),
    code_background: Color::Rgb(1, 4, 9),
};

pub const NORD: ThemePalette = ThemePalette {
    background: Color::Rgb(46, 52, 64),
    surface: Color::Rgb(59, 66, 82),
    surface_alt: Color::Rgb(67, 76, 94),
    primary: Color::Rgb(136, 192, 208),
    secondary: Color::Rgb(180, 142, 173),
    accent: Color::Rgb(143, 188, 187),
    text: Color::Rgb(236, 239, 244),
    muted: Color::Rgb(216, 222, 233),
    border: Color::Rgb(76, 86, 106),
    success: Color::Rgb(163, 190, 140),
    warning: Color::Rgb(235, 203, 139),
    error: Color::Rgb(191, 97, 106),
    selection: Color::Rgb(76, 86, 106),
    code_background: Color::Rgb(36, 41, 51),
};

pub const FANGER_AURORA: ThemePalette = ThemePalette {
    background: Color::Rgb(12, 16, 28),
    surface: Color::Rgb(20, 24, 42),
    surface_alt: Color::Rgb(28, 33, 54),
    primary: Color::Rgb(124, 214, 192),
    secondary: Color::Rgb(165, 142, 255),
    accent: Color::Rgb(238, 164, 128),
    text: Color::Rgb(235, 239, 248),
    muted: Color::Rgb(151, 160, 188),
    border: Color::Rgb(58, 67, 104),
    success: Color::Rgb(124, 214, 192),
    warning: Color::Rgb(238, 164, 128),
    error: Color::Rgb(238, 126, 151),
    selection: Color::Rgb(39, 45, 76),
    code_background: Color::Rgb(9, 12, 22),
};

pub const FANGER_LIGHT: ThemePalette = ThemePalette {
    background: Color::Rgb(247, 248, 252),
    surface: Color::Rgb(255, 255, 255),
    surface_alt: Color::Rgb(238, 241, 248),
    primary: Color::Rgb(31, 122, 140),
    secondary: Color::Rgb(112, 73, 177),
    accent: Color::Rgb(20, 112, 130),
    text: Color::Rgb(35, 41, 56),
    muted: Color::Rgb(103, 112, 132),
    border: Color::Rgb(195, 202, 216),
    success: Color::Rgb(41, 126, 82),
    warning: Color::Rgb(159, 103, 26),
    error: Color::Rgb(184, 56, 73),
    selection: Color::Rgb(225, 232, 244),
    code_background: Color::Rgb(241, 243, 248),
};

static ACTIVE: RwLock<ThemePalette> = RwLock::new(FANGER_PRO);

pub fn palette() -> ThemePalette {
    *ACTIVE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn built_in_names() -> &'static [&'static str] {
    &[
        "Fanger Pro",
        "Midnight",
        "Nord",
        "Fanger Aurora",
        "Fanger Light",
    ]
}

pub fn set_theme(name: &str) {
    let palette = match name {
        "Midnight" => MIDNIGHT,
        "Nord" => NORD,
        "Fanger Aurora" => FANGER_AURORA,
        "Fanger Light" => FANGER_LIGHT,
        "Fanger Dark" | "Fanger Pro" => FANGER_PRO,
        _ => FANGER_PRO,
    };
    let mut active = ACTIVE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *active = palette;
}

pub fn title() -> Style {
    let p = palette();
    Style::default().fg(p.text).add_modifier(Modifier::BOLD)
}
pub fn muted() -> Style {
    Style::default().fg(palette().muted)
}
pub fn accent() -> Style {
    let p = palette();
    Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
}
