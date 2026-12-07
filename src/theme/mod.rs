use ratatui::style::{Color, Modifier, Style};

pub const BG: Color = Color::Rgb(10, 12, 18);
pub const PANEL: Color = Color::Rgb(17, 20, 29);
pub const PANEL_ALT: Color = Color::Rgb(22, 26, 38);
pub const BORDER: Color = Color::Rgb(49, 55, 72);
pub const CYAN: Color = Color::Rgb(87, 210, 226);
pub const VIOLET: Color = Color::Rgb(159, 134, 255);
pub const PURPLE: Color = Color::Rgb(192, 132, 252);
pub const GREEN: Color = Color::Rgb(96, 210, 157);
pub const AMBER: Color = Color::Rgb(232, 183, 95);
pub const TEXT: Color = Color::Rgb(226, 230, 239);
pub const MUTED: Color = Color::Rgb(145, 153, 174);

pub fn title() -> Style {
    Style::default().fg(TEXT).add_modifier(Modifier::BOLD)
}
pub fn muted() -> Style {
    Style::default().fg(MUTED)
}
pub fn accent() -> Style {
    Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
}
