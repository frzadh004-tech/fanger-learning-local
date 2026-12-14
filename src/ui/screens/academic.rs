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
    let drafts = match database.lesson_sections().list_drafts_for_lesson(lesson_id) {
        Ok(drafts) => drafts,
        Err(error) => {
            render_error(frame, area, &format!("Lesson draft load failed: {error}"));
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
    let panes = if area.width < 60 || area.height < 18 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(5), Constraint::Min(1)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
            .split(area)
    };
    let contents = Block::default()
        .title(" Contents ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let contents_inner = contents.inner(panes[0]);
    frame.render_widget(contents, panes[0]);
    let mut section_items = sections
        .iter()
        .map(|section| {
            ListItem::new(vec![
                Line::from(format!("ACCEPTED · {}", section.title)),
                Line::from(Span::styled(section.section_type.label(), theme::muted())),
            ])
        })
        .collect::<Vec<_>>();
    section_items.extend(drafts.iter().map(|draft| {
        ListItem::new(vec![
            Line::from(Span::styled(
                format!("DRAFT · {}", draft.title),
                theme::accent(),
            )),
            Line::from(Span::styled(draft.section_type.label(), theme::muted())),
        ])
    }));
    let mut list_state = ListState::default();
    if !section_items.is_empty() {
        list_state.select(Some(section_selected.min(section_items.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(section_items)
            .highlight_symbol("› ")
            .highlight_style(
                Style::default()
                    .fg(theme::palette().accent)
                    .bg(theme::palette().surface_alt)
                    .add_modifier(Modifier::BOLD),
            ),
        contents_inner,
        &mut list_state,
    );

    let body = Block::default()
        .title(format!(" {} ", lesson.title))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let body_inner = body.inner(panes[1]);
    frame.render_widget(body, panes[1]);
    let selected_section = sections.get(section_selected);
    let selected_draft = section_selected
        .checked_sub(sections.len())
        .and_then(|index| drafts.get(index));
    let (heading, type_label) = if let Some(section) = selected_section {
        (section.title.as_str(), section.section_type.label())
    } else if let Some(draft) = selected_draft {
        (draft.title.as_str(), "Draft · not accepted")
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
        append_section_content(&mut lines, section.section_type, &section.content);
    } else if let Some(draft) = selected_draft
        && !draft.content.trim().is_empty()
    {
        append_section_content(&mut lines, draft.section_type, &draft.content);
    } else if selected_section.is_none() && !lesson.description.trim().is_empty() {
        lines.extend(lesson.description.lines().map(Line::from));
        if !lesson.content.trim().is_empty() {
            lines.push(Line::from(""));
            lines.extend(lesson.content.lines().map(Line::from));
        }
    } else if selected_section.is_none() {
        lines.push(Line::from(
            "No accepted lesson content. Press G to generate a draft.",
        ));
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
    match database.generation_jobs().latest_for_lesson(lesson_id) {
        Ok(Some(job)) if job.status.can_resume() => {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!(
                    "Generation: {:?} · stage {:?} · {}/{} persisted items",
                    job.status, job.stage, job.progress, job.total_items
                ),
                theme::accent(),
            )));
            if let Some(error) = job.last_error {
                lines.push(Line::from(Span::styled(
                    format!("Last error: {error}"),
                    theme::muted(),
                )));
            }
        }
        Ok(_) => {}
        Err(error) => {
            lines.push(Line::from(Span::styled(
                format!("Generation job status unavailable: {error}"),
                theme::muted(),
            )));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "↑/↓ Section  PgUp/PgDn Scroll  Enter Accept draft  g Generate/resume  Shift+R New draft  X Delete  T Tutor",
        theme::accent(),
    )));
    lines.push(Line::from(Span::styled(
        "G Quiz draft  B Bookmark  N Note  A Add section  U Edit section  M Complete  Esc Back",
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

fn append_section_content<'a>(
    lines: &mut Vec<Line<'a>>,
    section_type: crate::database::repositories::LessonSectionType,
    content: &'a str,
) {
    use crate::database::repositories::LessonSectionType;

    match section_type {
        LessonSectionType::Code => {
            lines.extend(content.lines().map(|line| {
                Line::from(Span::styled(
                    line.to_string(),
                    Style::default().fg(theme::palette().success),
                ))
            }));
        }
        LessonSectionType::TerminalLab => {
            lines.push(Line::from(Span::styled(
                "Instructions only — commands are not executed by Fanger Academy.",
                theme::accent(),
            )));
            lines.extend(content.lines().map(Line::from));
        }
        LessonSectionType::Math | LessonSectionType::Formula => {
            lines.extend(content.lines().map(|line| {
                Line::from(Span::styled(
                    line.to_string(),
                    Style::default().fg(theme::palette().accent),
                ))
            }));
        }
        LessonSectionType::Exercise | LessonSectionType::Quiz => {
            lines.push(Line::from(Span::styled(
                if section_type == LessonSectionType::Quiz {
                    "Knowledge check"
                } else {
                    "Practice exercise"
                },
                theme::accent(),
            )));
            lines.extend(content.lines().map(Line::from));
        }
        _ => lines.extend(content.lines().map(Line::from)),
    }
}

pub struct LearningPlanView<'a> {
    pub topic: &'a str,
    pub language: &'a str,
    pub difficulty: &'a str,
    pub selected_field: usize,
    pub plan: Option<&'a crate::ai::learning_plan::LearningPlan>,
    pub scroll: u16,
    pub status: &'a str,
}

pub fn render_learning_plan(frame: &mut ratatui::Frame, area: Rect, view: LearningPlanView<'_>) {
    let LearningPlanView {
        topic,
        language,
        difficulty,
        selected_field,
        plan,
        scroll,
        status,
    } = view;
    let block = Block::default()
        .title(if plan.is_some() {
            " Review Course Plan "
        } else {
            " What do you need to learn? "
        })
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if let Some(plan) = plan {
        let mut lines = vec![
            Line::from(Span::styled(
                format!("Academy: Learning plan: {}", plan.title),
                theme::title(),
            )),
            Line::from(format!("Course: {}", plan.title)),
            Line::from(plan.description.as_str()),
            Line::from(format!(
                "Difficulty: {}  Language: {}  Estimated time: {:.1} hours",
                plan.difficulty,
                if plan.language == "fa" {
                    "Persian (fa)"
                } else {
                    "English (en)"
                },
                plan.estimated_hours
            )),
            Line::from(""),
        ];
        for (module_index, module) in plan.modules.iter().enumerate() {
            lines.push(Line::from(Span::styled(
                format!("Module {}: {}", module_index + 1, module.title),
                theme::title(),
            )));
            if !module.description.is_empty() {
                lines.push(Line::from(module.description.as_str()));
            }
            for (chapter_index, chapter) in module.chapters.iter().enumerate() {
                lines.push(Line::from(Span::styled(
                    format!("  Chapter {}: {}", chapter_index + 1, chapter.title),
                    theme::accent(),
                )));
                if !chapter.description.is_empty() {
                    lines.push(Line::from(format!("  {}", chapter.description)));
                }
                for (lesson_index, lesson) in chapter.lessons.iter().enumerate() {
                    lines.push(Line::from(format!(
                        "    Lesson {}: {} ({} min)",
                        lesson_index + 1,
                        lesson.title,
                        lesson.estimated_minutes
                    )));
                    if !lesson.description.is_empty() {
                        lines.push(Line::from(format!("      {}", lesson.description)));
                    }
                    for objective in &lesson.objectives {
                        lines.push(Line::from(format!("      Objective: {objective}")));
                    }
                    for prerequisite in &lesson.prerequisites {
                        lines.push(Line::from(format!("      Prerequisite: {prerequisite}")));
                    }
                }
            }
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(status, theme::accent())));
        lines.push(Line::from(
            "A/Enter Approve and save  R Regenerate  D/Esc Discard  ↑/↓ Scroll",
        ));
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: true })
                .scroll((scroll, 0)),
            inner,
        );
        return;
    }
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
            "The AI creates a course outline for your review; it is saved only after approval.",
            theme::muted(),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                if selected_field == 0 { "› " } else { "  " },
                if selected_field == 0 {
                    theme::accent()
                } else {
                    theme::muted()
                },
            ),
            Span::raw(format!("Subject: {topic}_")),
        ]),
        Line::from(vec![
            Span::styled(
                if selected_field == 1 { "› " } else { "  " },
                if selected_field == 1 {
                    theme::accent()
                } else {
                    theme::muted()
                },
            ),
            Span::raw(format!(
                "Language: {}  (Tab to select, Space/←/→ to change)",
                if language == "fa" {
                    "Persian (fa)"
                } else {
                    "English (en)"
                }
            )),
        ]),
        Line::from(vec![
            Span::styled(
                if selected_field == 2 { "› " } else { "  " },
                if selected_field == 2 {
                    theme::accent()
                } else {
                    theme::muted()
                },
            ),
            Span::raw(format!(
                "Difficulty: {difficulty}  (Tab to select, Space/←/→ to change)"
            )),
        ]),
        Line::from(""),
        Line::from(Span::styled(status, theme::accent())),
        Line::from(""),
        Line::from("Tab Select field  Enter Generate plan  Esc Back"),
    ];
    if topic.is_empty() {
        lines.insert(
            7,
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
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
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
        List::new(items).highlight_symbol("› ").highlight_style(
            Style::default()
                .fg(theme::palette().accent)
                .bg(theme::palette().surface_alt),
        ),
        list_inner,
        &mut state,
    );

    let detail = Block::default()
        .title(" Note detail ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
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
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    frame.render_widget(
        Paragraph::new(format!("> {query}")).block(query_block),
        chunks[0],
    );
    let list_block = Block::default()
        .title(" Results ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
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
        List::new(items).highlight_symbol("› ").highlight_style(
            Style::default()
                .fg(theme::palette().accent)
                .bg(theme::palette().surface_alt),
        ),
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
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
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
            List::new(items).highlight_symbol("› ").highlight_style(
                Style::default()
                    .fg(theme::palette().accent)
                    .bg(theme::palette().surface_alt),
            ),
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
    pub history: &'a [AssessmentSubmission],
    pub history_mode: bool,
    pub history_selected: usize,
    pub history_detail: Option<&'a AssessmentSubmission>,
    pub evaluations: &'a [crate::database::repositories::AssessmentEvaluation],
    pub scroll: u16,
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
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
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
    } else if let Some(submission) = view.history_detail {
        lines.push(Line::from(Span::styled(
            format!("Attempt {} · {}", submission.id, submission.status),
            theme::title(),
        )));
        lines.push(Line::from(format!(
            "Started: {} · Submitted: {}",
            submission.started_at,
            submission
                .submitted_at
                .as_deref()
                .unwrap_or("not submitted")
        )));
        if let (Some(score), Some(max_score)) = (submission.score, submission.max_score) {
            lines.push(Line::from(format!("Objective score: {score}/{max_score}")));
        }
        lines.push(Line::from(""));
        if submission.answers.is_empty() {
            lines.push(Line::from("No answers were saved for this attempt."));
        } else {
            for (question_id, answer) in &submission.answers {
                lines.push(Line::from(format!(
                    "Question {question_id} · Your answer: {answer}"
                )));
                if let Some(evaluation) = view
                    .evaluations
                    .iter()
                    .find(|evaluation| evaluation.question_id == *question_id)
                {
                    lines.push(Line::from(format!(
                        "{} evaluation · {} · confidence {}",
                        match evaluation.evaluation_type {
                            crate::database::repositories::EvaluationType::Ai => "AI",
                            crate::database::repositories::EvaluationType::Deterministic => {
                                "Deterministic"
                            }
                        },
                        match evaluation.outcome {
                            crate::database::repositories::EvaluationOutcome::Correct => "Correct",
                            crate::database::repositories::EvaluationOutcome::Incorrect => {
                                "Incorrect"
                            }
                            crate::database::repositories::EvaluationOutcome::Partial => {
                                "Partially correct"
                            }
                            crate::database::repositories::EvaluationOutcome::Inconclusive => {
                                "Inconclusive"
                            }
                        },
                        match evaluation.confidence {
                            crate::database::repositories::EvaluationConfidence::High => "high",
                            crate::database::repositories::EvaluationConfidence::Medium => {
                                "medium"
                            }
                            crate::database::repositories::EvaluationConfidence::Low => "low",
                        }
                    )));
                    if let Some(score) = evaluation.score {
                        lines.push(Line::from(format!("Score: {:.0}%", score * 100.0)));
                    }
                    if let Ok(parsed) = serde_json::from_str::<
                        crate::ai::assessment::EvaluationResponse,
                    >(&evaluation.feedback)
                    {
                        lines.push(Line::from(format!(
                            "Evaluation status: {:?}",
                            parsed.status
                        )));
                        lines.push(Line::from(parsed.explanation));
                        for item in parsed.mistakes {
                            lines.push(Line::from(format!("Mistake: {item}")));
                        }
                        for item in parsed.missing_concepts {
                            lines.push(Line::from(format!("Missing concept: {item}")));
                        }
                        for item in parsed.hints {
                            lines.push(Line::from(format!("Hint: {item}")));
                        }
                    } else {
                        lines.push(Line::from(evaluation.feedback.as_str()));
                    }
                } else {
                    lines.push(Line::from("No evaluation is saved for this answer."));
                }
                lines.push(Line::from(""));
            }
        }
        lines.push(Line::from(
            "[E] Retry missing AI evaluation  [R] New attempt  Esc Back",
        ));
    } else if view.history_mode {
        lines.push(Line::from(Span::styled(
            "Saved attempt history",
            theme::title(),
        )));
        if view.history.is_empty() {
            lines.push(Line::from("No previous attempts are saved."));
        } else {
            lines.extend(view.history.iter().enumerate().map(|(index, attempt)| {
                let prefix = if index == view.history_selected {
                    "› "
                } else {
                    "  "
                };
                Line::from(format!(
                    "{prefix}{} · {} · {} · {}",
                    attempt.assessment_id,
                    attempt.status,
                    attempt
                        .submitted_at
                        .as_deref()
                        .unwrap_or(&attempt.started_at),
                    match (attempt.score, attempt.max_score) {
                        (Some(score), Some(max)) => format!("{score}/{max}"),
                        _ => "no total score".into(),
                    }
                ))
            }));
            lines.push(Line::from(""));
            lines.push(Line::from(
                "↑/↓ Select  Enter View answer and feedback  Esc Back",
            ));
        }
    } else if view.assessments.is_empty() {
        lines.push(Line::from("No assessments have been created."));
        lines.push(Line::from(
            "Open a lesson and press G to generate a quiz draft, or Q to create one manually.",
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
        lines.push(Line::from(
            "↑/↓ Select  Enter Start/Resume  H History  G Generate quiz",
        ));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(view.message, theme::muted())));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((view.scroll, 0)),
        inner,
    );
    inner
}

pub fn render_assessment_draft(
    frame: &mut ratatui::Frame,
    area: Rect,
    draft: &crate::ai::assessment::AssessmentDraft,
    message: &str,
    scroll: u16,
) -> Rect {
    let block = Block::default()
        .title(" Assessment Draft · Not Saved ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = vec![
        Line::from(Span::styled(draft.title.as_str(), theme::title())),
        Line::from(format!(
            "{} · {} question(s)",
            draft.difficulty,
            draft.questions.len()
        )),
        Line::from(draft.instructions.as_str()),
        Line::from(""),
    ];
    for (index, question) in draft.questions.iter().enumerate() {
        lines.push(Line::from(Span::styled(
            format!(
                "{}. {} · {}",
                index + 1,
                question.question,
                question.question_type
            ),
            theme::accent(),
        )));
        lines.extend(
            question
                .options
                .iter()
                .enumerate()
                .map(|(option_index, option)| {
                    Line::from(format!("  {}. {option}", option_index + 1))
                }),
        );
        if let Some(answer) = &question.correct_answer {
            lines.push(Line::from(format!("Correct answer: {answer}")));
        }
        lines.push(Line::from(format!(
            "Objective: {}",
            question.learning_objective
        )));
        lines.push(Line::from(format!("Rubric: {}", question.rubric)));
        lines.push(Line::from(format!("Explanation: {}", question.explanation)));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(
        "[A] Approve and save  [R] Regenerate  [D] Discard  [Esc] Keep draft",
    ));
    lines.push(Line::from(message));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        inner,
    );
    inner
}

fn render_empty(frame: &mut ratatui::Frame, area: Rect, title: &str, message: &str) {
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: true }), inner);
}

fn render_error(frame: &mut ratatui::Frame, area: Rect, error: &str) {
    let block = Block::default()
        .title(" Academic data unavailable ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Plain)
        .border_style(Style::default().fg(theme::palette().warning));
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
