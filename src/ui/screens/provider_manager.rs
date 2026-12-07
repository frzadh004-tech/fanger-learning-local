use crate::{ai::providers::ProviderStore, theme};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};

pub fn render(
    frame: &mut ratatui::Frame,
    area: Rect,
    store: &ProviderStore,
    selected: usize,
    status: &str,
) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);
    let list_block = Block::default()
        .title(" AI Providers ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let list_inner = list_block.inner(columns[0]);
    frame.render_widget(list_block, columns[0]);
    let mut items = Vec::new();
    for (i, provider) in store.providers.iter().enumerate() {
        let kind = if provider.kind == crate::ai::providers::ProviderKind::Local {
            "LOCAL"
        } else {
            "REMOTE"
        };
        let active = if provider.enabled {
            "ENABLED"
        } else {
            "DISABLED"
        };
        let default = if provider.is_default {
            " • DEFAULT"
        } else {
            ""
        };
        let style = if i == selected {
            Style::default()
                .fg(theme::CYAN)
                .bg(theme::PANEL_ALT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::TEXT)
        };
        items.push(ListItem::new(vec![
            Line::from(Span::styled(
                format!("{} — {}{}", provider.name, kind, default),
                style,
            )),
            Line::from(Span::styled(
                format!("{}  {}  {}", provider.model, provider.base_url, active),
                theme::muted(),
            )),
        ]));
    }
    if items.is_empty() {
        items.push(ListItem::new(Line::from(Span::styled(
            "No providers configured",
            theme::muted(),
        ))));
    }
    frame.render_widget(List::new(items).highlight_symbol("› "), list_inner);

    let detail = Block::default()
        .title(" Actions & Status ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let detail_inner = detail.inner(columns[1]);
    frame.render_widget(detail, columns[1]);
    let provider_info = store
        .providers
        .get(selected)
        .map(|p| {
            format!(
                "{}\n{}\nModel: {}\nEndpoint: {}\nLast test: {}\nLatency: {}\nHistory: {}",
                p.name,
                if p.enabled { "Enabled" } else { "Disabled" },
                p.model,
                p.base_url,
                p.last_test.as_deref().unwrap_or("Not tested"),
                p.latency_ms
                    .map(|v| format!("{} ms", v))
                    .unwrap_or_else(|| "Not measured".into()),
                p.test_history.len()
            )
        })
        .unwrap_or_else(|| "Select or add a provider.".into());
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(provider_info, theme::TEXT)),
            Line::from(""),
            Line::from(Span::styled(status, theme::accent())),
            Line::from(""),
            Line::from("A  Add provider"),
            Line::from("E  Edit provider"),
            Line::from("T  Test connection"),
            Line::from("D  Set as default"),
            Line::from("I  Enable / disable"),
            Line::from("R  Remove provider"),
            Line::from("Esc  Return"),
        ])
        .wrap(Wrap { trim: true }),
        detail_inner,
    );
}
