use crate::theme;
use crate::ui::components;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

pub fn render(frame: &mut ratatui::Frame, area: Rect) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(9),
            Constraint::Length(8),
            Constraint::Min(8),
        ])
        .split(area);

    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(68), Constraint::Percentage(32)])
        .split(sections[0]);
    let catalog = components::panel("Academic Catalog", top[0]);
    let catalog_inner = catalog.inner(top[0]);
    frame.render_widget(catalog, top[0]);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled("Your local learning catalog", theme::title())),
            Line::from(""),
            Line::from("Browse SQLite-backed academies, courses, modules, chapters, and lessons."),
            Line::from(Span::styled("[A] Explore Academies", theme::accent())),
        ])
        .wrap(Wrap { trim: true }),
        catalog_inner,
    );

    let assistant = components::panel("AI Assistant", top[1]);
    let assistant_inner = assistant.inner(top[1]);
    frame.render_widget(assistant, top[1]);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from("●  Local runtime status is shown in the header."),
            Line::from(""),
            Line::from("Ask questions once a model is configured."),
            Line::from(Span::styled("[Ctrl+T] Open Tutor", theme::accent())),
        ])
        .wrap(Wrap { trim: true }),
        assistant_inner,
    );

    let overview = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Ratio(1, 3),
            Constraint::Ratio(1, 3),
            Constraint::Ratio(1, 3),
        ])
        .split(sections[1]);
    for (index, label) in ["Learning time", "Active courses", "Current streak"]
        .iter()
        .enumerate()
    {
        let block = components::panel(label, overview[index]);
        let inner = block.inner(overview[index]);
        frame.render_widget(block, overview[index]);
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled("Not displayed here", theme::muted())),
                Line::from("Progress summary unavailable"),
            ]),
            inner,
        );
    }

    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(sections[2]);
    let plan = components::panel("Learning Plan", bottom[0]);
    let plan_inner = plan.inner(bottom[0]);
    frame.render_widget(plan, bottom[0]);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from("Learning plans are not part of the catalog yet."),
            Line::from("Create course and lesson metadata in Academies."),
        ]),
        plan_inner,
    );

    let activity = components::panel("Recent Activity", bottom[1]);
    let activity_inner = activity.inner(bottom[1]);
    frame.render_widget(activity, bottom[1]);
    frame.render_widget(
        Paragraph::new("Activity summaries are not displayed here.").style(theme::muted()),
        activity_inner,
    );
}
