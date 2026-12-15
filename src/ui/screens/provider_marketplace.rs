use crate::{
    ai::hub::{MarketplaceFilter, ProviderListing, filtered_catalog},
    theme,
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};

#[allow(clippy::too_many_arguments)]
pub fn render(
    frame: &mut ratatui::Frame,
    area: Rect,
    selected: usize,
    filter: MarketplaceFilter,
    search: &str,
    search_active: bool,
    detail_open: bool,
    status: &str,
) -> Rect {
    let columns = if area.width < 90 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(46), Constraint::Percentage(54)])
            .split(area)
    };
    let entries = filtered_catalog(search, filter);
    let selected = selected.min(entries.len().saturating_sub(1));
    let list_block = Block::default()
        .title(" FANGER AI HUB · Marketplace ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::palette().border));
    let list_inner = list_block.inner(columns[0]);
    frame.render_widget(list_block, columns[0]);
    let mut items = entries
        .iter()
        .enumerate()
        .map(|(index, provider)| {
            let style = if index == selected {
                Style::default()
                    .fg(theme::palette().accent)
                    .bg(theme::palette().surface_alt)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::palette().text)
            };
            ListItem::new(vec![
                Line::from(Span::styled(provider.name, style)),
                Line::from(Span::styled(
                    format!(
                        "{} · {}",
                        provider.access.label(),
                        if provider.current_adapter_support {
                            provider.protocol
                        } else {
                            "Adapter not available yet"
                        }
                    ),
                    theme::muted(),
                )),
            ])
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        items.push(ListItem::new(Line::from(Span::styled(
            "No providers match this search/filter.",
            theme::muted(),
        ))));
    }
    frame.render_widget(List::new(items).highlight_symbol("› "), list_inner);

    let detail_block = Block::default()
        .title(" Provider details ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::palette().border));
    let detail_inner = detail_block.inner(columns[1]);
    frame.render_widget(detail_block, columns[1]);
    let provider = entries.get(selected).copied();
    let lines = if let Some(provider) = provider {
        details(provider, detail_open, status, filter, search, search_active)
    } else {
        vec![
            Line::from(Span::styled(
                "Search across the built-in provider catalog.",
                theme::palette().text,
            )),
            Line::from(""),
            Line::from("Use / to search and F to cycle access filters."),
            Line::from("Enter opens provider details."),
            Line::from("M switches to My Providers."),
            Line::from(""),
            Line::from(Span::styled(status, theme::accent())),
        ]
    };
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: true }),
        detail_inner,
    );
    list_inner
}

fn details<'a>(
    provider: &'static ProviderListing,
    detail_open: bool,
    status: &'a str,
    filter: MarketplaceFilter,
    search: &'a str,
    search_active: bool,
) -> Vec<Line<'a>> {
    let mut lines = vec![
        Line::from(Span::styled(
            provider.name,
            theme::title().add_modifier(Modifier::BOLD),
        )),
        Line::from(provider.description),
        Line::from(""),
        Line::from(format!("Access: {}", provider.access.label())),
        Line::from(provider.access_notes),
        Line::from(format!("Protocol: {}", provider.protocol)),
        Line::from(format!("Model discovery: {}", provider.discovery)),
        Line::from(format!(
            "Current adapter: {}",
            if provider.current_adapter_support {
                "Available"
            } else {
                "Not available yet"
            }
        )),
        Line::from(format!("Default API base: {}", provider.base_url)),
        Line::from(""),
        Line::from(format!(
            "Website: {}",
            if provider.website_url.is_empty() {
                "Not verified"
            } else {
                provider.website_url
            }
        )),
        Line::from(format!(
            "Registration: {}",
            provider.registration_url.unwrap_or("Not listed")
        )),
        Line::from(format!(
            "API key page: {}",
            provider.api_key_url.unwrap_or("Not listed")
        )),
        Line::from(format!(
            "Documentation: {}",
            provider.docs_url.unwrap_or("Not listed")
        )),
        Line::from(""),
    ];
    if detail_open {
        lines.push(Line::from(
            "[A] Add account  [W] Website  [R] Register  [K] API key  [D] Docs",
        ));
        lines.push(Line::from("[Esc] Back to catalog"));
    } else {
        lines.push(Line::from("[Enter] Details  [A] Add account"));
        lines.push(Line::from(
            "[W] Website  [R] Register  [K] API key  [D] Docs",
        ));
    }
    lines.push(Line::from("[M] My Providers  [F] Filter  [/] Search"));
    lines.push(Line::from(format!(
        "Filter: {} · Search{}: {}",
        filter.label(),
        if search_active { " (editing)" } else { "" },
        if search.is_empty() { "none" } else { search }
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(status, theme::accent())));
    lines
}
