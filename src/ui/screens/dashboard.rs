use crate::{database::Database, theme, ui::components};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

pub fn render(frame: &mut ratatui::Frame, area: Rect, database: &Database) {
    let summary = match database.dashboard().summary(8) {
        Ok(summary) => summary,
        Err(error) => {
            let block = components::panel("Dashboard unavailable", area);
            let inner = block.inner(area);
            frame.render_widget(block, area);
            frame.render_widget(
                Paragraph::new(format!("Could not load persisted learning data: {error}"))
                    .wrap(Wrap { trim: true }),
                inner,
            );
            return;
        }
    };

    if area.height < 16 || area.width < 48 {
        let block = components::panel("Learning Workspace", area);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let mut lines = Vec::new();
        if let Some(lesson) = summary.recent_lessons.first() {
            lines.push(Line::from(Span::styled("CONTINUE", theme::muted())));
            lines.push(Line::from(Span::styled(
                lesson.title.as_str(),
                theme::title(),
            )));
            lines.push(Line::from(format!("{} · {}", lesson.course, lesson.status)));
        } else {
            lines.push(Line::from(
                "No learning activity yet · [A] Browse academies",
            ));
        }
        lines.push(Line::from(format!(
            "{} completed · {} reviews due · {} assessments",
            summary.completed_lessons, summary.due_reviews, summary.completed_assessments
        )));
        if let Some(course) = summary.active_courses.first() {
            lines.push(Line::from(format!(
                "Active: {} · {}/{} lessons",
                course.title, course.completed_lessons, course.total_lessons
            )));
        }
        lines.push(Line::from(
            "[C] Continue  [A] Academies  [T] AI Professor  [Ctrl+K] More",
        ));
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
        return;
    }

    let mobile = area.width < 70;
    let sections = if mobile {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(7),
                Constraint::Length(5),
                Constraint::Min(3),
            ])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(8),
                Constraint::Length(5),
                Constraint::Min(3),
            ])
            .split(area)
    };
    let top = if mobile {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(sections[0])
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(66), Constraint::Percentage(34)])
            .split(sections[0])
    };
    let continue_panel = components::panel("Continue Learning", top[0]);
    let continue_inner = continue_panel.inner(top[0]);
    frame.render_widget(continue_panel, top[0]);
    let continue_lines = if let Some(lesson) = summary.recent_lessons.first() {
        vec![
            Line::from(Span::styled(lesson.title.as_str(), theme::title())),
            Line::from(format!("{} · {}", lesson.course, lesson.status)),
            Line::from(Span::styled(
                "[C] Resume latest active lesson",
                theme::accent(),
            )),
        ]
    } else {
        vec![
            Line::from("No learning activity recorded yet."),
            Line::from(Span::styled(
                "[A] Browse the academic catalog",
                theme::accent(),
            )),
        ]
    };
    frame.render_widget(
        Paragraph::new(continue_lines).wrap(Wrap { trim: true }),
        continue_inner,
    );

    let counts = components::panel("Learning Summary", top[1]);
    let counts_inner = counts.inner(top[1]);
    frame.render_widget(counts, top[1]);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(format!("Completed lessons: {}", summary.completed_lessons)),
            Line::from(format!("Due reviews: {}", summary.due_reviews)),
            Line::from(format!(
                "Completed assessments: {}",
                summary.completed_assessments
            )),
        ])
        .wrap(Wrap { trim: true }),
        counts_inner,
    );

    let active_courses = if mobile {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(sections[1])
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
            .split(sections[1])
    };
    let course_panel = components::panel("Active Courses", active_courses[0]);
    let course_inner = course_panel.inner(active_courses[0]);
    frame.render_widget(course_panel, active_courses[0]);
    let course_lines = if summary.active_courses.is_empty() {
        vec![Line::from("Courses appear here after you start a lesson.")]
    } else {
        summary
            .active_courses
            .iter()
            .map(|course| {
                Line::from(format!(
                    "{} / {} · {}/{} lessons",
                    course.academy, course.title, course.completed_lessons, course.total_lessons
                ))
            })
            .collect()
    };
    frame.render_widget(
        Paragraph::new(course_lines).wrap(Wrap { trim: true }),
        course_inner,
    );

    let reviews = components::panel("Review Queue", active_courses[1]);
    let reviews_inner = reviews.inner(active_courses[1]);
    frame.render_widget(reviews, active_courses[1]);
    frame.render_widget(
        Paragraph::new(if summary.due_reviews == 0 {
            "No reviews due".to_string()
        } else {
            format!("{} due · [R] Review now", summary.due_reviews)
        })
        .style(theme::accent()),
        reviews_inner,
    );

    let recent = components::panel("Recent Learning Activity", sections[2]);
    let recent_inner = recent.inner(sections[2]);
    frame.render_widget(recent, sections[2]);
    let recent_lines = if summary.recent_lessons.is_empty() {
        vec![
            Line::from("No lessons have been opened."),
            Line::from("Catalog content is local and can be created without an AI provider."),
        ]
    } else {
        summary
            .recent_lessons
            .iter()
            .map(|lesson| {
                Line::from(vec![
                    Span::styled(lesson.status.as_str(), theme::accent()),
                    Span::raw(format!("  {} · {}", lesson.title, lesson.course)),
                ])
            })
            .collect()
    };
    frame.render_widget(
        Paragraph::new(recent_lines).wrap(Wrap { trim: true }),
        recent_inner,
    );
}
