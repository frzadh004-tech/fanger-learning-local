use crate::{settings::Settings, theme};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};

pub fn render(frame: &mut ratatui::Frame, area: Rect, settings: &Settings, selected: usize) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(32), Constraint::Percentage(68)])
        .split(area);
    let categories = [
        "General",
        "Appearance",
        "Interface",
        "Mouse & Keyboard",
        "AI Providers",
        "AI Models",
        "Learning Preferences",
        "Storage",
        "Performance",
        "Backup",
        "About",
    ];
    let left = Block::default()
        .title(" Settings ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let li = left.inner(cols[0]);
    frame.render_widget(left, cols[0]);
    let items: Vec<ListItem> = categories
        .iter()
        .enumerate()
        .map(|(i, category)| {
            let style = if i == selected {
                Style::default()
                    .fg(theme::CYAN)
                    .bg(theme::PANEL_ALT)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::TEXT)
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
        .border_style(Style::default().fg(theme::BORDER));
    let ri = right.inner(cols[1]);
    frame.render_widget(right, cols[1]);
    let mut lines = Vec::new();
    match category {
        "General" => {
            lines.push(Line::from(format!("Display name: {}", settings.user_name)));
            lines.push(Line::from(format!(
                "Notifications: {}",
                if settings.notifications {
                    "Enabled"
                } else {
                    "Disabled"
                }
            )));
        }
        "Appearance" => lines.push(Line::from(format!("Theme: {}", settings.theme))),
        "Interface" => lines.push(Line::from(format!(
            "Compact layout: {}",
            if settings.compact_layout {
                "Enabled"
            } else {
                "Disabled"
            }
        ))),
        "Mouse & Keyboard" => {
            lines.push(Line::from(format!(
                "Mouse enabled: {}",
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
        "AI Providers" => lines.push(Line::from(
            "Open the AI Providers screen to configure endpoints.",
        )),
        "AI Models" => lines.push(Line::from("Model selection is controlled per provider.")),
        "Storage" => lines.push(Line::from(format!(
            "Conversation history limit: {}",
            settings.max_history
        ))),
        "Performance" => lines.push(Line::from(format!(
            "AI startup status display: {}",
            if settings.ai_startup_status {
                "Enabled"
            } else {
                "Disabled"
            }
        ))),
        "Backup" => lines.push(Line::from(
            "Provider and settings files are stored in the configuration directory.",
        )),
        "About" => {
            lines.push(Line::from("Fanger Academy 0.1.0"));
            lines.push(Line::from(
                "Terminal-native local-first learning environment.",
            ));
        }
        _ => {}
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "T  Toggle setting  •  N  Edit name  •  S  Save",
        theme::accent(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), ri);
}
