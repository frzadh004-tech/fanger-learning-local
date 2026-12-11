use crate::{
    academies::CatalogState,
    database::{Database, DatabaseError},
    theme,
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
};

pub fn render(
    frame: &mut ratatui::Frame,
    area: Rect,
    database: &Database,
    catalog: &mut CatalogState,
    search: &str,
) -> Result<(Rect, usize), DatabaseError> {
    let columns = if area.width < 60 || area.height < 18 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(area)
    };
    let left = Block::default()
        .title(" Catalog ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::palette().border))
        .border_type(ratatui::widgets::BorderType::Plain);
    let list_area = left.inner(columns[0]);
    frame.render_widget(left, columns[0]);
    let view = catalog.view(database, search)?;
    catalog.selected = catalog.selected.min(view.items.len().saturating_sub(1));
    let view = catalog.view(database, search)?;

    let items = view
        .items
        .iter()
        .map(|item| {
            ListItem::new(vec![
                Line::from(Span::styled(item.title.as_str(), theme::title())),
                Line::from(Span::styled(item.subtitle.as_str(), theme::muted())),
            ])
        })
        .collect::<Vec<_>>();
    let mut list_state = ListState::default();
    if !items.is_empty() {
        list_state.select(Some(catalog.selected));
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
        list_area,
        &mut list_state,
    );

    let details = Block::default()
        .title(format!(" {} ", view.heading))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::palette().border))
        .border_type(ratatui::widgets::BorderType::Plain);
    let details_area = details.inner(columns[1]);
    frame.render_widget(details, columns[1]);
    let is_lesson = matches!(
        &catalog.location,
        crate::academies::CatalogLocation::Lesson { .. }
    );
    let mut lines = view
        .context_details
        .iter()
        .map(|detail| Line::from(detail.as_str()))
        .collect::<Vec<_>>();
    if !lines.is_empty() {
        lines.push(Line::from(""));
    }
    if let Some(message) = &view.empty_message {
        lines.push(Line::from(message.as_str()));
    } else {
        lines.extend(
            view.selected_details
                .iter()
                .map(|detail| Line::from(detail.as_str())),
        );
    }
    if view.empty_message.is_some() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "N  Create   Esc  Back",
            theme::accent(),
        )));
    } else if !lines.is_empty() {
        lines.push(Line::from(""));
    }
    if is_lesson {
        lines.push(Line::from(Span::styled(
            "U  Update   Esc  Back",
            theme::accent(),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            "Enter  Open   N  New   U  Update   Ctrl+F  Search",
            theme::accent(),
        )));
    }
    if matches!(
        catalog.location,
        crate::academies::CatalogLocation::Academies
    ) {
        lines.push(Line::from(Span::styled(
            "X  Delete academy (confirmation required)",
            theme::muted(),
        )));
    }
    if !search.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("Search: {search}"),
            theme::muted(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: true }),
        details_area,
    );
    Ok((list_area, list_state.offset()))
}
