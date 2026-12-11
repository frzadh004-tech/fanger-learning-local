use crate::theme;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders},
};

pub fn panel(title: &str, _area: Rect) -> ratatui::widgets::Block<'static> {
    Block::default()
        .title(Line::from(Span::styled(
            format!(" {title} "),
            theme::accent(),
        )))
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border))
        .style(Style::default().bg(theme::palette().surface))
}
