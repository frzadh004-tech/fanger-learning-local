use crate::{help, theme};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};

pub fn render(
    frame: &mut ratatui::Frame,
    area: Rect,
    query: &str,
    selected: usize,
    scroll: u16,
) -> Rect {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(34), Constraint::Percentage(66)])
        .split(area);
    let results = help::search(query);
    let left = Block::default()
        .title(" Help Topics ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::palette().border));
    let li = left.inner(columns[0]);
    frame.render_widget(left, columns[0]);
    let items: Vec<ListItem> = results
        .iter()
        .map(|a| {
            ListItem::new(vec![
                Line::from(Span::styled(a.category, theme::muted())),
                Line::from(Span::styled(a.title, theme::title())),
            ])
        })
        .collect();
    let mut list_state = ratatui::widgets::ListState::default();
    if !items.is_empty() {
        list_state.select(Some(selected.min(items.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(items)
            .highlight_style(
                Style::default()
                    .fg(theme::palette().accent)
                    .bg(theme::palette().surface_alt)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("› "),
        li,
        &mut list_state,
    );

    let right = Block::default()
        .title(" Article ".to_string())
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::palette().border));
    let ri = right.inner(columns[1]);
    frame.render_widget(right, columns[1]);
    if let Some(article) = results.get(selected) {
        let text = vec![
            Line::from(Span::styled(article.title, theme::title())),
            Line::from(Span::styled(article.category, theme::accent())),
            Line::from(""),
            Line::from(Span::raw(article.body)),
            Line::from(""),
            Line::from(Span::styled(
                "Mouse wheel  Scroll  |  PgUp/PgDn  Scroll  |  Esc  Return",
                theme::muted(),
            )),
        ];
        frame.render_widget(
            Paragraph::new(text)
                .wrap(Wrap { trim: true })
                .scroll((scroll, 0)),
            ri,
        );
    } else {
        frame.render_widget(Paragraph::new("No help topic matches your search."), ri);
    }
    li
}
