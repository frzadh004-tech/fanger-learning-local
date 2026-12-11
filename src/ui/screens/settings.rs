use crate::{
    ai::providers::ProviderStore, database::default_database_path, settings::Settings, theme,
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};

pub fn render(
    frame: &mut ratatui::Frame,
    area: Rect,
    settings: &Settings,
    providers: &ProviderStore,
    selected: usize,
) -> Rect {
    let cols = if area.width < 80 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(7), Constraint::Min(6)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(32), Constraint::Percentage(68)])
            .split(area)
    };
    let categories = [
        "General",
        "Appearance",
        "AI & Models",
        "Data & Storage",
        "Keyboard Shortcuts",
    ];
    let left = Block::default()
        .title(" Settings ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::palette().border));
    let li = left.inner(cols[0]);
    frame.render_widget(left, cols[0]);
    let items: Vec<ListItem> = categories
        .iter()
        .enumerate()
        .map(|(i, category)| {
            let style = if i == selected {
                Style::default()
                    .fg(theme::palette().accent)
                    .bg(theme::palette().surface_alt)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::palette().text)
            };
            ListItem::new(Line::from(Span::styled(*category, style)))
        })
        .collect();
    frame.render_widget(List::new(items).highlight_symbol("› "), li);

    let category = categories[selected.min(categories.len() - 1)];
    let right = Block::default()
        .title(format!(" {} ", category))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::palette().border));
    let ri = right.inner(cols[1]);
    frame.render_widget(right, cols[1]);
    let mut lines = Vec::new();
    match category {
        "General" => {
            lines.push(Line::from(format!("Display name: {}", settings.user_name)));
        }
        "Appearance" => {
            lines.push(Line::from(format!("Theme: {}", settings.theme)));
            lines.push(Line::from("A  Preview next built-in theme").style(theme::accent()));
            lines.push(Line::from(format!(
                "Compact layout: {}",
                if settings.compact_layout {
                    "Enabled"
                } else {
                    "Disabled"
                }
            )));
            lines.push(Line::from(format!(
                "Mouse support: {}",
                if settings.mouse_enabled {
                    "Enabled"
                } else {
                    "Disabled"
                }
            )));
            lines.push(Line::from(format!(
                "Bracketed paste: {}",
                if settings.bracketed_paste {
                    "Enabled"
                } else {
                    "Disabled"
                }
            )));
        }
        "AI & Models" => {
            if let Some(provider) = providers
                .active_provider
                .as_deref()
                .and_then(|id| {
                    providers
                        .providers
                        .iter()
                        .find(|provider| provider.id == id)
                })
                .or_else(|| {
                    providers
                        .providers
                        .iter()
                        .find(|provider| provider.is_default)
                })
            {
                lines.push(Line::from(format!("Active provider: {}", provider.name)));
                lines.push(Line::from(format!("Model: {}", provider.model)));
                lines.push(Line::from(format!(
                    "Connection: {}",
                    provider.last_test.as_deref().unwrap_or("Not tested")
                )));
            } else {
                lines.push(Line::from("No AI provider is configured."));
            }
            lines.push(Line::from("Enter  Open provider and model settings"));
        }
        "Data & Storage" => {
            lines.push(Line::from(format!(
                "Academic database: {}",
                default_database_path()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|_| "Path unavailable".into())
            )));
            lines.push(Line::from(format!(
                "Conversation history limit: {}",
                settings.max_history
            )));
            lines.push(Line::from(
                "Provider keys are stored in the system keyring.",
            ));
        }
        "Keyboard Shortcuts" => {
            lines.push(Line::from("Enter  Open the Help Center"));
            lines.push(Line::from("Ctrl+K  Command palette"));
            lines.push(Line::from("Ctrl+P  Quick navigation"));
            lines.push(Line::from("Ctrl+F  Search"));
        }
        _ => {}
    }
    lines.push(Line::from(""));
    let hint = match selected {
        0 => "N Edit name  S Save",
        1 => "A Next theme  T Compact  M Mouse  B Paste  S Save",
        2 => "Enter Open AI & Models  S Save",
        3 => "T Change history limit  S Save",
        _ => "Enter Open Help  S Save",
    };
    lines.push(Line::from(Span::styled(hint, theme::accent())));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), ri);
    li
}
