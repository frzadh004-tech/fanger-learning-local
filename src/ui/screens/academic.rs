use crate::{
    database::{
        Database,
        repositories::{Assessment, AssessmentSubmission, Note, ReviewItem},
    },
    theme,
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
};

pub fn render_reader(
    frame: &mut ratatui::Frame,
    area: Rect,
    database: &Database,
    lesson_id: Option<&str>,
    section_selected: usize,
    scroll: u16,
    message: &str,
) {
    let Some(lesson_id) = lesson_id else {
        render_empty(
            frame,
            area,
            "Continue Learning",
            "No active lesson. Open a lesson from Academies.",
        );
        return;
    };
    let lesson = match database.lessons().get(lesson_id) {
        Ok(Some(lesson)) => lesson,
        Ok(None) => {
            render_error(frame, area, "The selected lesson no longer exists.");
            return;
        }
        Err(error) => {
            render_error(frame, area, &format!("Lesson load failed: {error}"));
            return;
        }
    };
    let sections = match database.lesson_sections().list_for_lesson(lesson_id) {
        Ok(sections) => sections,
        Err(error) => {
            render_error(frame, area, &format!("Lesson content load failed: {error}"));
            return;
        }
    };
    let progress = match database.progress().get_for_lesson(lesson_id) {
        Ok(progress) => progress,
        Err(error) => {
            render_error(frame, area, &format!("Progress load failed: {error}"));
            return;
        }
    };
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);
    let contents = Block::default()
        .title(" Contents ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let contents_inner = contents.inner(panes[0]);
    frame.render_widget(contents, panes[0]);
    let section_items = sections
        .iter()
        .map(|section| {
            ListItem::new(vec![
                Line::from(section.title.as_str()),
                Line::from(Span::styled(section.section_type.label(), theme::muted())),
            ])
        })
        .collect::<Vec<_>>();
    let mut list_state = ListState::default();
    if !section_items.is_empty() {
        list_state.select(Some(section_selected.min(section_items.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(section_items)
            .highlight_symbol("› ")
            .highlight_style(
                Style::default()
                    .fg(theme::CYAN)
                    .bg(theme::PANEL_ALT)
                    .add_modifier(Modifier::BOLD),
            ),
        contents_inner,
        &mut list_state,
    );

    let body = Block::default()
        .title(format!(" {} ", lesson.title))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let body_inner = body.inner(panes[1]);
    frame.render_widget(body, panes[1]);
    let selected_section = sections.get(section_selected);
    let (heading, type_label) = if let Some(section) = selected_section {
        (section.title.as_str(), section.section_type.label())
    } else {
        ("Lesson description", "Lesson text")
    };
    let mut lines = vec![
        Line::from(Span::styled(heading, theme::title())),
        Line::from(Span::styled(type_label, theme::muted())),
        Line::from(""),
    ];
    if let Some(section) = selected_section
        && !section.content.trim().is_empty()
    {
        lines.extend(section.content.lines().map(Line::from));
    } else if selected_section.is_none() && !lesson.description.trim().is_empty() {
        lines.extend(lesson.description.lines().map(Line::from));
        if !lesson.content.trim().is_empty() {
            lines.push(Line::from(""));
            lines.extend(lesson.content.lines().map(Line::from));
        }
    } else if selected_section.is_none() {
        lines.push(Line::from("No lesson content has been added."));
    } else {
        lines.push(Line::from("This section has no content yet."));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(format!("Difficulty: {}", lesson.difficulty)));
    lines.push(Line::from(format!(
        "Estimated time: {} minutes",
        lesson.estimated_minutes
    )));
    if !lesson.objectives.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("Objectives", theme::title())));
        lines.extend(
            lesson
                .objectives
                .iter()
                .map(|objective| Line::from(format!("• {objective}"))),
        );
    }
    if !lesson.prerequisites.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Prerequisites: {}", lesson.prerequisites.join(", ")),
            theme::muted(),
        )));
    }
    if let Some(progress) = progress {
        lines.push(Line::from(""));
        lines.push(Line::from(format!("Progress: {:?}", progress.status)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "↑/↓ Section  PgUp/PgDn Scroll  B Bookmark  N Note  A Add section  U Edit section  M Complete  Esc Back",
        theme::accent(),
    )));
    if !message.is_empty() {
        lines.push(Line::from(Span::styled(message, theme::muted())));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        body_inner,
    );
}

pub fn render_learning_plan(frame: &mut ratatui::Frame, area: Rect, topic: &str, status: &str) {
    let block = Block::default()
        .title(" What do you need to learn? ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = vec![
        Line::from(Span::styled(
            "Describe a subject, goal, or skill.",
            theme::title(),
        )),
        Line::from(""),
        Line::from("Examples: Mathematics for AI · CPU architecture and computer math"),
        Line::from("Programming from zero · Server administration · defensive security"),
        Line::from(""),
        Line::from(Span::styled(
            "The AI will create a beginner-to-advanced course outline and save it in My Academies.",
            theme::muted(),
        )),
        Line::from("Lessons can then be studied with the AI Assistant, one step at a time."),
        Line::from(""),
        Line::from(format!("Subject: {topic}_")),
        Line::from(""),
        Line::from(Span::styled(status, theme::accent())),
        Line::from(""),
        Line::from("Type your subject  Enter Create plan  Esc Back"),
    ];
    if topic.is_empty() {
        lines.insert(
            8,
            Line::from(Span::styled("Enter a subject to begin.", theme::muted())),
        );
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

pub fn render_notes(
    frame: &mut ratatui::Frame,
    area: Rect,
    notes: &[Note],
    selected: usize,
    message: &str,
) -> Rect {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(area);
    let list_block = Block::default()
        .title(" Notes ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let list_inner = list_block.inner(panes[0]);
    frame.render_widget(list_block, panes[0]);
    let items = notes
        .iter()
        .map(|note| {
            ListItem::new(vec![
                Line::from(note.title.as_str()),
                Line::from(Span::styled(note.updated_at.as_str(), theme::muted())),
            ])
        })
        .collect::<Vec<_>>();
    let mut state = ListState::default();
    if !items.is_empty() {
        state.select(Some(selected.min(items.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(items)
            .highlight_symbol("› ")
            .highlight_style(Style::default().fg(theme::CYAN).bg(theme::PANEL_ALT)),
        list_inner,
        &mut state,
    );

    let detail = Block::default()
        .title(" Note detail ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = detail.inner(panes[1]);
    frame.render_widget(detail, panes[1]);
    let mut lines = if let Some(note) = notes.get(selected) {
        vec![
            Line::from(Span::styled(note.title.as_str(), theme::title())),
            Line::from(format!("Lesson: {}", note.lesson_id)),
            Line::from(""),
        ]
    } else {
        vec![Line::from("No notes have been saved yet.")]
    };
    if let Some(note) = notes.get(selected) {
        lines.extend(note.content.lines().map(Line::from));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "N New (from a lesson)  U Edit  X Delete  Enter Open lesson  Esc Back",
        theme::accent(),
    )));
    lines.push(Line::from(Span::styled(message, theme::muted())));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
    list_inner
}

pub fn render_search(
    frame: &mut ratatui::Frame,
    area: Rect,
    query: &str,
    results: &[crate::database::repositories::SearchResult],
    selected: usize,
    message: &str,
) -> Rect {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(6)])
        .split(area);
    let query_block = Block::default()
        .title(" Search all local learning content · Ctrl+F ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    frame.render_widget(
        Paragraph::new(format!("> {query}")).block(query_block),
        chunks[0],
    );
    let list_block = Block::default()
        .title(" Results ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = list_block.inner(chunks[1]);
    frame.render_widget(list_block, chunks[1]);
    let items = if results.is_empty() {
        vec![ListItem::new(if query.is_empty() {
            "Type to search academies, courses, lessons, notes, questions, and reviews."
        } else {
            "No matching local content."
        })]
    } else {
        results
            .iter()
            .map(|result| {
                ListItem::new(vec![
                    Line::from(vec![
                        Span::styled(result.entity_type.as_str(), theme::accent()),
                        Span::raw("  "),
                        Span::styled(result.title.as_str(), theme::title()),
                    ]),
                    Line::from(result.snippet.as_str()),
                ])
            })
            .collect()
    };
    let mut state = ListState::default();
    if !results.is_empty() {
        state.select(Some(selected.min(results.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(items)
            .highlight_symbol("› ")
            .highlight_style(Style::default().fg(theme::CYAN).bg(theme::PANEL_ALT)),
        inner,
        &mut state,
    );
    frame.render_widget(
        Paragraph::new(format!("{message}  ↑/↓ Select  Enter Open  Esc Back")),
        Rect::new(
            area.x,
            area.y + area.height.saturating_sub(1),
            area.width,
            1,
        ),
    );
    inner
}

pub fn render_reviews(
    frame: &mut ratatui::Frame,
    area: Rect,
    reviews: &[ReviewItem],
    selected: usize,
    message: &str,
) -> Rect {
    let items = reviews
        .iter()
        .map(|review| {
            ListItem::new(vec![
                Line::from(Span::styled(review.concept.as_str(), theme::title())),
                Line::from(format!(
                    "{} · due {} · interval {} day(s)",
                    review.source_type, review.due_at, review.interval_days
                )),
            ])
        })
        .collect::<Vec<_>>();
    let block = Block::default()
        .title(" Due Review Items ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if reviews.is_empty() {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from("No review items are due."),
                Line::from("Add a review from a lesson after saving meaningful content."),
                Line::from(""),
                Line::from("Again 0 · Hard 3 · Good 4 · Easy 5"),
            ]),
            inner,
        );
    } else {
        let mut state = ListState::default();
        state.select(Some(selected.min(items.len() - 1)));
        frame.render_stateful_widget(
            List::new(items)
                .highlight_symbol("› ")
                .highlight_style(Style::default().fg(theme::CYAN).bg(theme::PANEL_ALT)),
            inner,
            &mut state,
        );
    }
    if !message.is_empty() {
        frame.render_widget(
            Paragraph::new(message),
            Rect::new(
                area.x + 2,
                area.y + area.height.saturating_sub(2),
                area.width.saturating_sub(4),
                1,
            ),
        );
    }
    inner
}

pub struct AssessmentView<'a> {
    pub assessments: &'a [Assessment],
    pub selected: usize,
    pub attempt: Option<&'a AssessmentSubmission>,
    pub question: Option<&'a crate::database::repositories::AssessmentQuestion>,
    pub answer_text: &'a str,
    pub message: &'a str,
}

pub fn render_assessments(
    frame: &mut ratatui::Frame,
    area: Rect,
    view: AssessmentView<'_>,
) -> Rect {
    let block = Block::default()
        .title(" Assessments ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = Vec::new();
    if let Some(attempt) = view.attempt {
        lines.push(Line::from(Span::styled(
            "Assessment attempt",
            theme::title(),
        )));
        lines.push(Line::from(format!("Status: {}", attempt.status)));
        if let Some(question) = view.question {
            lines.push(Line::from(""));
            lines.push(Line::from(format!("Q. {}", question.prompt)));
            if !question.options.is_empty() {
                lines.extend(
                    question
                        .options
                        .iter()
                        .enumerate()
                        .map(|(index, option)| Line::from(format!("{}. {}", index + 1, option))),
                );
            }
            lines.push(Line::from(format!("Answer: {}_", view.answer_text)));
            lines.push(Line::from(
                "Enter Save answer  → Next question  S Submit  Esc Exit attempt",
            ));
        } else {
            lines.push(Line::from("Attempt saved. No questions are available."));
        }
    } else if view.assessments.is_empty() {
        lines.push(Line::from("No assessments have been created."));
        lines.push(Line::from(
            "Create an assessment from a lesson with Q. Manual-review UI is unavailable.",
        ));
    } else {
        lines.extend(
            view.assessments
                .iter()
                .enumerate()
                .map(|(index, assessment)| {
                    let prefix = if index == view.selected { "› " } else { "  " };
                    Line::from(vec![
                        Span::styled(prefix, theme::accent()),
                        Span::styled(assessment.title.as_str(), theme::title()),
                        Span::raw(format!(
                            " · {} · {}",
                            assessment.difficulty,
                            assessment.scope_label()
                        )),
                    ])
                }),
        );
        lines.push(Line::from(""));
        lines.push(Line::from("↑/↓ Select  Enter Start/Resume"));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(view.message, theme::muted())));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
    inner
}

fn render_empty(frame: &mut ratatui::Frame, area: Rect, title: &str, message: &str) {
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: true }), inner);
}

fn render_error(frame: &mut ratatui::Frame, area: Rect, error: &str) {
    let block = Block::default()
        .title(" Academic data unavailable ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::AMBER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(error).wrap(Wrap { trim: true }), inner);
}

impl Assessment {
    fn scope_label(&self) -> String {
        match &self.scope {
            crate::database::repositories::AssessmentScope::Lesson(id) => {
                format!("lesson {id}")
            }
            crate::database::repositories::AssessmentScope::Module(id) => {
                format!("module {id}")
            }
            crate::database::repositories::AssessmentScope::Course(id) => {
                format!("course {id}")
            }
        }
    }
}
