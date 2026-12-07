use super::DatabaseError;
use rusqlite::Connection;

pub(super) const CURRENT_VERSION: u32 = 1;

const INITIAL_SCHEMA: &str = r#"
CREATE TABLE academies (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    code        TEXT NOT NULL UNIQUE CHECK (length(trim(code)) > 0),
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    description TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE courses (
    id              TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    academy_id      TEXT NOT NULL REFERENCES academies(id) ON DELETE CASCADE,
    title           TEXT NOT NULL CHECK (length(trim(title)) > 0),
    description     TEXT NOT NULL DEFAULT '',
    difficulty      TEXT NOT NULL DEFAULT 'beginner'
                    CHECK (difficulty IN ('beginner', 'intermediate', 'advanced')),
    language        TEXT NOT NULL DEFAULT 'en' CHECK (length(trim(language)) > 0),
    estimated_hours REAL NOT NULL DEFAULT 0 CHECK (estimated_hours >= 0),
    position        INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0),
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE modules (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    course_id   TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    description TEXT NOT NULL DEFAULT '',
    position    INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0)
);

CREATE TABLE chapters (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    module_id   TEXT NOT NULL REFERENCES modules(id) ON DELETE CASCADE,
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    description TEXT NOT NULL DEFAULT '',
    position    INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0)
);

CREATE TABLE lessons (
    id                TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    chapter_id        TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
    title             TEXT NOT NULL CHECK (length(trim(title)) > 0),
    content           TEXT NOT NULL DEFAULT '',
    objectives        TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(objectives)),
    estimated_minutes INTEGER NOT NULL DEFAULT 0 CHECK (estimated_minutes >= 0),
    position          INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0),
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE learning_progress (
    id             TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id      TEXT NOT NULL UNIQUE REFERENCES lessons(id) ON DELETE CASCADE,
    status         TEXT NOT NULL DEFAULT 'not_started'
                   CHECK (status IN ('not_started', 'in_progress', 'completed')),
    mastery_score  REAL CHECK (mastery_score IS NULL OR mastery_score BETWEEN 0 AND 1),
    last_position  INTEGER CHECK (last_position IS NULL OR last_position >= 0),
    started_at     TEXT,
    completed_at   TEXT,
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE notes (
    id         TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id  TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    title      TEXT NOT NULL CHECK (length(trim(title)) > 0),
    content    TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE assessment_attempts (
    id              TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id       TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    assessment_type TEXT NOT NULL CHECK (length(trim(assessment_type)) > 0),
    score           REAL NOT NULL CHECK (score >= 0),
    max_score       REAL NOT NULL CHECK (max_score > 0 AND score <= max_score),
    answers_json    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(answers_json)),
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE review_items (
    id            TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id     TEXT NOT NULL UNIQUE REFERENCES lessons(id) ON DELETE CASCADE,
    ease_factor   REAL NOT NULL DEFAULT 2.5 CHECK (ease_factor > 0),
    interval_days INTEGER NOT NULL DEFAULT 0 CHECK (interval_days >= 0),
    repetitions   INTEGER NOT NULL DEFAULT 0 CHECK (repetitions >= 0),
    due_at        TEXT NOT NULL,
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_courses_academy_position ON courses(academy_id, position, id);
CREATE INDEX idx_modules_course_position ON modules(course_id, position, id);
CREATE INDEX idx_chapters_module_position ON chapters(module_id, position, id);
CREATE INDEX idx_lessons_chapter_position ON lessons(chapter_id, position, id);
CREATE INDEX idx_progress_status_updated ON learning_progress(status, updated_at);
CREATE INDEX idx_notes_lesson_updated ON notes(lesson_id, updated_at);
CREATE INDEX idx_assessments_lesson_created ON assessment_attempts(lesson_id, created_at);
CREATE INDEX idx_review_items_due ON review_items(due_at);
"#;

pub(super) fn migrate(
    connection: &mut Connection,
    current_version: u32,
) -> Result<(), DatabaseError> {
    if current_version == 0 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(INITIAL_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 1)?;
        transaction.commit()?;
    }
    Ok(())
}
