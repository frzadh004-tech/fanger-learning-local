use crate::{ai::client::ChatMessage, ai::conversations::ConversationStore, theme};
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
    store: &ConversationStore,
    selected: usize,
    input: &str,
    status: &str,
    generating: bool,
    draft_messages: &[ChatMessage],
    conversation_search: &str,
    scroll: u16,
    provider_summary: &str,
) {
    let cols = if area.width < 90 || area.height < 20 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(4), Constraint::Min(3)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(24), Constraint::Percentage(76)])
            .split(area)
    };
    let left = Block::default()
        .title(if conversation_search.is_empty() {
            " Conversations "
        } else {
            conversation_search
        })
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let li = left.inner(cols[0]);
    frame.render_widget(left, cols[0]);
    let items: Vec<ListItem> = store
        .conversations
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            conversation_search.is_empty()
                || c.title
                    .to_lowercase()
                    .contains(&conversation_search.to_lowercase())
        })
        .map(|(i, c)| {
            ListItem::new(Line::from(Span::styled(
                &c.title,
                if i == selected {
                    Style::default()
                        .fg(theme::palette().accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    theme::muted()
                },
            )))
        })
        .collect();
    frame.render_widget(List::new(items).highlight_symbol("› "), li);

    let right = Block::default()
        .title(" AI Tutor ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let ri = right.inner(cols[1]);
    frame.render_widget(right, cols[1]);
    let compact = area.height < 14;
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if compact {
            [
                Constraint::Length(1),
                Constraint::Min(2),
                Constraint::Length(3),
            ]
        } else if area.height < 20 {
            [
                Constraint::Length(2),
                Constraint::Min(1),
                Constraint::Length(4),
            ]
        } else {
            [
                Constraint::Length(3),
                Constraint::Min(5),
                Constraint::Length(7),
            ]
        })
        .split(ri);
    let compact_input = vertical[2].height < 5;
    let header_lines = if compact {
        vec![Line::from(Span::styled(provider_summary, theme::accent()))]
    } else {
        vec![
            Line::from(Span::styled(provider_summary, theme::accent())),
            Line::from(Span::styled(status, theme::muted())),
            Line::from(
                "[Alt+H] Hint  [Alt+S] Simpler  [Alt+E] Example  [Alt+X] Exercise  [Alt+Down] Next",
            ),
            Line::from("[Alt+F] Solution  [Alt+V] Review  [Alt+I] Retry evaluation"),
        ]
    };
    frame.render_widget(
        Paragraph::new(header_lines).wrap(Wrap { trim: true }),
        vertical[0],
    );

    let mut lines = Vec::new();
    for message in draft_messages {
        let (prefix, color) = if message.role == "user" {
            ("YOU", theme::palette().accent)
        } else {
            ("ASSISTANT", theme::palette().secondary)
        };
        lines.push(Line::from(Span::styled(
            format!(
                "{prefix}{}",
                match message.status {
                    crate::ai::client::MessageStatus::Streaming => " · streaming",
                    crate::ai::client::MessageStatus::Complete => "",
                    crate::ai::client::MessageStatus::Stopped => " · stopped (partial)",
                    crate::ai::client::MessageStatus::Interrupted => " · interrupted (partial)",
                }
            ),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )));
        for line in message.content.lines() {
            lines.push(Line::from(line));
        }
        lines.push(Line::from(""));
    }
    if draft_messages.is_empty() && provider_summary.starts_with("No AI provider") {
        lines.push(Line::from(Span::styled(
            "AI is optional. Configure a provider to start a conversation.",
            theme::title(),
        )));
        lines.push(Line::from(
            "Press Alt+P or Ctrl+K, then open FANGER AI HUB.",
        ));
    } else if draft_messages.is_empty() {
        lines.push(Line::from(Span::styled(
            "Start a real conversation with the selected provider.",
            theme::muted(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        vertical[1],
    );

    let input_title = if generating {
        " Generating — Esc to stop "
    } else {
        " Message "
    };
    let input_block = Block::default()
        .title(input_title)
        .borders(Borders::TOP)
        .border_style(Style::default().fg(theme::palette().border));
    let ii = input_block.inner(vertical[2]);
    frame.render_widget(input_block, vertical[2]);
    let il = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if compact_input {
            [Constraint::Min(1), Constraint::Length(1)]
        } else {
            [Constraint::Min(2), Constraint::Length(2)]
        })
        .split(ii);
    frame.render_widget(
        Paragraph::new(format!("> {}", input)).wrap(Wrap { trim: false }),
        il[0],
    );
    let hints = if compact_input {
        vec![Line::from(Span::styled(
            "Enter Ask  Esc Stop  Alt+P Settings",
            theme::accent(),
        ))]
    } else {
        vec![
            Line::from(vec![
                Span::styled("[Alt+Y] Copy", theme::accent()),
                Span::raw("  •  "),
                Span::styled("[Alt+U] Retry response", theme::accent()),
                Span::raw("  •  "),
                Span::styled(
                    "[Alt+N] New  [Alt+R] Rename  [Alt+X] Delete",
                    theme::accent(),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    "[Enter] Ask  [Alt+Enter] Submit exercise answer",
                    theme::accent(),
                ),
                Span::raw("  [Esc] Stop / Back  [Alt+P] AI settings"),
            ]),
        ]
    };
    frame.render_widget(Paragraph::new(hints), il[1]);
}
