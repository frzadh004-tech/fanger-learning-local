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
) -> Rect {
    let columns = if area.width < 90 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area)
    };
    let list_block = Block::default()
        .title(" FANGER AI HUB · My Providers / API Accounts ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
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
        let is_active = store
            .active_provider
            .as_deref()
            .map(|id| id == provider.id)
            .unwrap_or(provider.is_default);
        let default = if is_active { " • ACTIVE" } else { "" };
        let style = if i == selected {
            Style::default()
                .fg(theme::palette().accent)
                .bg(theme::palette().surface_alt)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::palette().text)
        };
        items.push(ListItem::new(vec![
            Line::from(Span::styled(
                format!("{} — {}{}", provider.name, kind, default),
                style,
            )),
            Line::from(Span::styled(
                format!(
                    "{}  {}  {}  {} model(s)",
                    provider.model,
                    provider.base_url,
                    active,
                    provider.available_models.len()
                ),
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
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let detail_inner = detail.inner(columns[1]);
    frame.render_widget(detail, columns[1]);
    let provider_info = store
        .providers
        .get(selected)
        .map(|p| {
            format!(
                "{}\n{}\nModel: {}\nEndpoint: {}\nConnection test: {}\nLatency: {}\nSaved API key: {}\nModels discovered: {}",
                p.name,
                if p.enabled { "Enabled" } else { "Disabled" },
                p.model,
                p.base_url,
                p.last_test.as_deref().unwrap_or("Not tested"),
                p.latency_ms
                    .map(|v| format!("{} ms", v))
                    .unwrap_or_else(|| "Not measured".into()),
                if p.api_key_stored { "Yes (keyring)" } else { "No" },
                p.available_models.len()
            )
        })
        .unwrap_or_else(|| "Select or add a provider.".into());
    let selected_provider = store.providers.get(selected);
    let warning = selected_provider
        .filter(|provider| crate::ai::providers::uses_unencrypted_remote_http(provider))
        .map(|_| {
            Line::from(Span::styled(
                "Warning: HTTP does not encrypt API keys or traffic.",
                Style::default().fg(theme::palette().warning),
            ))
        });
    let mut detail_lines = vec![
        Line::from(Span::styled(provider_info, theme::palette().text)),
        Line::from(""),
    ];
    if let Some(warning) = warning {
        detail_lines.push(warning);
    }
    detail_lines.extend([
        Line::from(Span::styled(status, theme::accent())),
        Line::from(""),
        Line::from("M Marketplace  A Add  E Edit  T Test connection"),
        Line::from("Ctrl+M in editor lists/selects models"),
        Line::from("D Activate  I Enable / disable"),
        Line::from("B Duplicate  R Delete  S Save"),
        Line::from("Esc Return"),
    ]);
    frame.render_widget(
        Paragraph::new(detail_lines).wrap(Wrap { trim: true }),
        detail_inner,
    );
    list_inner
}
