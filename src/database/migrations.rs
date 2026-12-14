use super::DatabaseError;
use rusqlite::Connection;

pub(super) const CURRENT_VERSION: u32 = 7;

pub(super) const INITIAL_SCHEMA: &str = r#"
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

pub(super) const ACADEMIC_CORE_SCHEMA: &str = r#"
ALTER TABLE lessons ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE lessons ADD COLUMN prerequisites_json TEXT NOT NULL DEFAULT '[]'
    CHECK (json_valid(prerequisites_json));
ALTER TABLE lessons ADD COLUMN difficulty TEXT NOT NULL DEFAULT 'beginner'
    CHECK (difficulty IN ('beginner', 'intermediate', 'advanced'));

ALTER TABLE learning_progress ADD COLUMN last_section_position INTEGER NOT NULL DEFAULT 0
    CHECK (last_section_position >= 0);

CREATE TABLE lesson_sections (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id   TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    section_type TEXT NOT NULL CHECK (section_type IN
        ('text', 'code', 'terminal_lab', 'math', 'formula', 'table', 'resource',
         'exercise', 'quiz', 'summary')),
    content     TEXT NOT NULL DEFAULT '',
    position    INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE lesson_bookmarks (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id   TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    section_id  TEXT REFERENCES lesson_sections(id) ON DELETE CASCADE,
    title       TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (lesson_id, section_id)
);

CREATE TABLE assessments (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    instructions TEXT NOT NULL DEFAULT '',
    lesson_id   TEXT REFERENCES lessons(id) ON DELETE CASCADE,
    module_id   TEXT REFERENCES modules(id) ON DELETE CASCADE,
    course_id   TEXT REFERENCES courses(id) ON DELETE CASCADE,
    difficulty  TEXT NOT NULL DEFAULT 'beginner'
                CHECK (difficulty IN ('beginner', 'intermediate', 'advanced')),
    passing_score REAL NOT NULL DEFAULT 0.7
                CHECK (passing_score >= 0 AND passing_score <= 1),
    time_limit_minutes INTEGER CHECK (time_limit_minutes IS NULL OR time_limit_minutes > 0),
    assessment_mode TEXT NOT NULL DEFAULT 'practice'
                CHECK (assessment_mode IN ('practice', 'final')),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK ((lesson_id IS NOT NULL) + (module_id IS NOT NULL) + (course_id IS NOT NULL) = 1)
);

CREATE TABLE assessment_questions (
    id                  TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    assessment_id       TEXT NOT NULL REFERENCES assessments(id) ON DELETE CASCADE,
    question_type       TEXT NOT NULL CHECK (question_type IN
                        ('single_choice', 'multiple_choice', 'true_false',
                         'short_answer', 'code', 'fill_blank', 'mathematical')),
    prompt              TEXT NOT NULL CHECK (length(trim(prompt)) > 0),
    options_json        TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(options_json)),
    correct_answer_json TEXT NOT NULL DEFAULT 'null' CHECK (json_valid(correct_answer_json)),
    explanation         TEXT NOT NULL DEFAULT '',
    points              REAL NOT NULL DEFAULT 1 CHECK (points > 0),
    requires_manual_review INTEGER NOT NULL DEFAULT 0
                        CHECK (requires_manual_review IN (0, 1)),
    position            INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0)
);

CREATE TABLE assessment_submissions (
    id            TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    assessment_id TEXT NOT NULL REFERENCES assessments(id) ON DELETE CASCADE,
    status        TEXT NOT NULL DEFAULT 'in_progress'
                  CHECK (status IN ('in_progress', 'pending_manual', 'completed')),
    answers_json  TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(answers_json)),
    score         REAL CHECK (score IS NULL OR score >= 0),
    max_score     REAL CHECK (max_score IS NULL OR max_score > 0),
    started_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    submitted_at  TEXT,
    reviewed_at   TEXT,
    CHECK (score IS NULL OR max_score IS NULL OR score <= max_score)
);

ALTER TABLE review_items ADD COLUMN concept TEXT NOT NULL DEFAULT '';
ALTER TABLE review_items ADD COLUMN source_type TEXT NOT NULL DEFAULT 'lesson'
    CHECK (source_type IN ('lesson', 'note', 'question'));
ALTER TABLE review_items ADD COLUMN source_id TEXT NOT NULL DEFAULT '';
ALTER TABLE review_items ADD COLUMN last_quality INTEGER
    CHECK (last_quality IS NULL OR last_quality BETWEEN 0 AND 5);

CREATE TABLE review_history (
    id             TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    review_item_id TEXT NOT NULL REFERENCES review_items(id) ON DELETE CASCADE,
    quality        INTEGER NOT NULL CHECK (quality BETWEEN 0 AND 5),
    interval_days  INTEGER NOT NULL CHECK (interval_days >= 0),
    reviewed_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    due_at         TEXT NOT NULL
);

CREATE TABLE learning_activity (
    id         TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id  TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    event_type TEXT NOT NULL CHECK (event_type IN
               ('opened', 'section_read', 'completed', 'reopened')),
    section_position INTEGER CHECK (section_position IS NULL OR section_position >= 0),
    occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_sections_lesson_position ON lesson_sections(lesson_id, position, id);
CREATE INDEX idx_bookmarks_lesson_created ON lesson_bookmarks(lesson_id, created_at);
CREATE UNIQUE INDEX idx_bookmarks_unique_location
    ON lesson_bookmarks(lesson_id, COALESCE(section_id, ''));
CREATE INDEX idx_assessments_lesson ON assessments(lesson_id);
CREATE INDEX idx_assessments_module ON assessments(module_id);
CREATE INDEX idx_assessments_course ON assessments(course_id);
CREATE INDEX idx_questions_assessment_position ON assessment_questions(assessment_id, position, id);
CREATE INDEX idx_submissions_assessment_started ON assessment_submissions(assessment_id, started_at DESC);
CREATE INDEX idx_review_history_item_time ON review_history(review_item_id, reviewed_at DESC);
CREATE INDEX idx_learning_activity_lesson_time ON learning_activity(lesson_id, occurred_at DESC);
CREATE INDEX idx_learning_activity_recent ON learning_activity(occurred_at DESC);

CREATE VIRTUAL TABLE catalog_fts USING fts5(
    entity_type UNINDEXED,
    entity_id UNINDEXED,
    lesson_id UNINDEXED,
    title,
    content,
    tokenize = 'unicode61'
);

INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'academy', id, '', title, description FROM academies;
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'course', id, '', title, description FROM courses;
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'module', id, '', title, description FROM modules;
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'chapter', id, '', title, description FROM chapters;
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'lesson', id, id, title, description || ' ' || content FROM lessons;
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'bookmark', id, lesson_id, title, '' FROM lesson_bookmarks WHERE title != '';
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'review', id, lesson_id, concept, source_type || ' ' || source_id
FROM review_items WHERE concept != '';
INSERT INTO catalog_fts(entity_type, entity_id, lesson_id, title, content)
SELECT 'assessment', a.id, COALESCE(a.lesson_id, ''), a.title, a.instructions
FROM assessments a;

CREATE TRIGGER academies_fts_insert AFTER INSERT ON academies BEGIN
    INSERT INTO catalog_fts VALUES ('academy', new.id, '', new.title, new.description);
END;
CREATE TRIGGER academies_fts_update AFTER UPDATE ON academies BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'academy' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES ('academy', new.id, '', new.title, new.description);
END;
CREATE TRIGGER academies_fts_delete AFTER DELETE ON academies BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'academy' AND entity_id = old.id;
END;

CREATE TRIGGER courses_fts_insert AFTER INSERT ON courses BEGIN
    INSERT INTO catalog_fts VALUES ('course', new.id, '', new.title, new.description);
END;
CREATE TRIGGER courses_fts_update AFTER UPDATE ON courses BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'course' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES ('course', new.id, '', new.title, new.description);
END;
CREATE TRIGGER courses_fts_delete AFTER DELETE ON courses BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'course' AND entity_id = old.id;
END;

CREATE TRIGGER modules_fts_insert AFTER INSERT ON modules BEGIN
    INSERT INTO catalog_fts VALUES ('module', new.id, '', new.title, new.description);
END;
CREATE TRIGGER modules_fts_update AFTER UPDATE ON modules BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'module' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES ('module', new.id, '', new.title, new.description);
END;
CREATE TRIGGER modules_fts_delete AFTER DELETE ON modules BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'module' AND entity_id = old.id;
END;

CREATE TRIGGER chapters_fts_insert AFTER INSERT ON chapters BEGIN
    INSERT INTO catalog_fts VALUES ('chapter', new.id, '', new.title, new.description);
END;
CREATE TRIGGER chapters_fts_update AFTER UPDATE ON chapters BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'chapter' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES ('chapter', new.id, '', new.title, new.description);
END;
CREATE TRIGGER chapters_fts_delete AFTER DELETE ON chapters BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'chapter' AND entity_id = old.id;
END;

CREATE TRIGGER lessons_fts_insert AFTER INSERT ON lessons BEGIN
    INSERT INTO catalog_fts VALUES
        ('lesson', new.id, new.id, new.title, new.description || ' ' || new.content);
END;
CREATE TRIGGER lessons_fts_update AFTER UPDATE ON lessons BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'lesson' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES
        ('lesson', new.id, new.id, new.title, new.description || ' ' || new.content);
END;
CREATE TRIGGER lessons_fts_delete AFTER DELETE ON lessons BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'lesson' AND entity_id = old.id;
END;

CREATE TRIGGER sections_fts_insert AFTER INSERT ON lesson_sections BEGIN
    INSERT INTO catalog_fts VALUES
        ('section', new.id, new.lesson_id, new.title, new.content);
END;
CREATE TRIGGER sections_fts_update AFTER UPDATE ON lesson_sections BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'section' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES
        ('section', new.id, new.lesson_id, new.title, new.content);
END;
CREATE TRIGGER sections_fts_delete AFTER DELETE ON lesson_sections BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'section' AND entity_id = old.id;
END;

CREATE TRIGGER notes_fts_insert AFTER INSERT ON notes BEGIN
    INSERT INTO catalog_fts VALUES ('note', new.id, new.lesson_id, new.title, new.content);
END;
CREATE TRIGGER notes_fts_update AFTER UPDATE ON notes BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'note' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES ('note', new.id, new.lesson_id, new.title, new.content);
END;
CREATE TRIGGER notes_fts_delete AFTER DELETE ON notes BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'note' AND entity_id = old.id;
END;

CREATE TRIGGER questions_fts_insert AFTER INSERT ON assessment_questions BEGIN
    INSERT INTO catalog_fts
    SELECT 'question', new.id, a.lesson_id, new.prompt, new.explanation
    FROM assessments a WHERE a.id = new.assessment_id;
END;
CREATE TRIGGER questions_fts_update AFTER UPDATE ON assessment_questions BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'question' AND entity_id = old.id;
    INSERT INTO catalog_fts
    SELECT 'question', new.id, a.lesson_id, new.prompt, new.explanation
    FROM assessments a WHERE a.id = new.assessment_id;
END;
CREATE TRIGGER questions_fts_delete AFTER DELETE ON assessment_questions BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'question' AND entity_id = old.id;
END;

CREATE TRIGGER bookmarks_fts_insert AFTER INSERT ON lesson_bookmarks
WHEN new.title != '' BEGIN
    INSERT INTO catalog_fts VALUES ('bookmark', new.id, new.lesson_id, new.title, '');
END;
CREATE TRIGGER bookmarks_fts_update AFTER UPDATE ON lesson_bookmarks BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'bookmark' AND entity_id = old.id;
    INSERT INTO catalog_fts
    SELECT 'bookmark', new.id, new.lesson_id, new.title, '' WHERE new.title != '';
END;
CREATE TRIGGER bookmarks_fts_delete AFTER DELETE ON lesson_bookmarks BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'bookmark' AND entity_id = old.id;
END;

CREATE TRIGGER reviews_fts_insert AFTER INSERT ON review_items
WHEN new.concept != '' BEGIN
    INSERT INTO catalog_fts
    VALUES ('review', new.id, new.lesson_id, new.concept, new.source_type || ' ' || new.source_id);
END;
CREATE TRIGGER reviews_fts_update AFTER UPDATE ON review_items BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'review' AND entity_id = old.id;
    INSERT INTO catalog_fts
    SELECT 'review', new.id, new.lesson_id, new.concept,
           new.source_type || ' ' || new.source_id WHERE new.concept != '';
END;
CREATE TRIGGER reviews_fts_delete AFTER DELETE ON review_items BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'review' AND entity_id = old.id;
END;

CREATE TRIGGER assessments_fts_insert AFTER INSERT ON assessments BEGIN
    INSERT INTO catalog_fts VALUES
        ('assessment', new.id, COALESCE(new.lesson_id, ''), new.title, new.instructions);
END;
CREATE TRIGGER assessments_fts_update AFTER UPDATE ON assessments BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'assessment' AND entity_id = old.id;
    INSERT INTO catalog_fts VALUES
        ('assessment', new.id, COALESCE(new.lesson_id, ''), new.title, new.instructions);
END;
CREATE TRIGGER assessments_fts_delete AFTER DELETE ON assessments BEGIN
    DELETE FROM catalog_fts WHERE entity_type = 'assessment' AND entity_id = old.id;
END;
"#;

pub(super) const LESSON_DRAFT_SCHEMA: &str = r#"
CREATE TABLE lesson_section_drafts (
    id           TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    lesson_id    TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    title        TEXT NOT NULL CHECK (length(trim(title)) > 0),
    section_type TEXT NOT NULL CHECK (section_type IN
        ('text', 'code', 'terminal_lab', 'math', 'formula', 'table', 'resource',
         'exercise', 'quiz', 'summary')),
    content      TEXT NOT NULL DEFAULT '',
    position     INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_lesson_section_drafts_lesson
    ON lesson_section_drafts(lesson_id, position, id);
"#;

pub(super) const LEARNING_SESSION_SCHEMA: &str = r#"
CREATE TABLE learning_sessions (
    id                    TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    conversation_id       TEXT NOT NULL UNIQUE CHECK (length(trim(conversation_id)) > 0),
    academy_id            TEXT NOT NULL REFERENCES academies(id) ON DELETE CASCADE,
    course_id             TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
    module_id             TEXT NOT NULL REFERENCES modules(id) ON DELETE CASCADE,
    chapter_id            TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
    lesson_id             TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    current_concept       TEXT NOT NULL DEFAULT '',
    current_section_id    TEXT REFERENCES lesson_sections(id) ON DELETE SET NULL,
    teaching_stage        TEXT NOT NULL DEFAULT 'explanation'
                          CHECK (teaching_stage IN
                            ('explanation', 'example', 'understanding_check', 'exercise',
                             'evaluation', 'reinforcement', 'completed')),
    current_exercise      TEXT NOT NULL DEFAULT '',
    awaiting_evaluation   INTEGER NOT NULL DEFAULT 0
                          CHECK (awaiting_evaluation IN (0, 1)),
    last_completed_step   TEXT NOT NULL DEFAULT '',
    session_status        TEXT NOT NULL DEFAULT 'active'
                          CHECK (session_status IN ('active', 'paused', 'completed')),
    created_at            TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at            TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_learning_sessions_lesson_status
    ON learning_sessions(lesson_id, session_status, updated_at DESC);

CREATE TABLE assessment_evaluations (
    id              TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    submission_id   TEXT NOT NULL REFERENCES assessment_submissions(id) ON DELETE CASCADE,
    question_id     TEXT NOT NULL REFERENCES assessment_questions(id) ON DELETE CASCADE,
    evaluation_type TEXT NOT NULL CHECK (evaluation_type IN ('deterministic', 'ai')),
    outcome         TEXT NOT NULL CHECK (outcome IN
                    ('correct', 'incorrect', 'partial', 'inconclusive')),
    confidence      TEXT NOT NULL CHECK (confidence IN ('high', 'medium', 'low')),
    score           REAL CHECK (score IS NULL OR score BETWEEN 0 AND 1),
    feedback        TEXT NOT NULL CHECK (length(trim(feedback)) > 0),
    evaluated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (submission_id, question_id),
    CHECK (score IS NULL OR (outcome != 'inconclusive' AND confidence != 'low'))
);

CREATE INDEX idx_assessment_evaluations_attempt
    ON assessment_evaluations(submission_id, evaluated_at);
"#;

pub(super) const UNIVERSAL_LEARNING_SCHEMA: &str = r#"
ALTER TABLE courses ADD COLUMN subject_domain TEXT NOT NULL DEFAULT 'general'
    CHECK (subject_domain IN
        ('general', 'programming', 'mathematics', 'language', 'science',
         'engineering', 'game_development', 'cybersecurity', 'creative_arts',
         'professional'));
ALTER TABLE courses ADD COLUMN academic_level TEXT NOT NULL DEFAULT 'beginner'
    CHECK (academic_level IN ('beginner', 'intermediate', 'advanced'));

CREATE TABLE course_learning_outcomes (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    course_id   TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
    outcome_key TEXT NOT NULL CHECK (length(trim(outcome_key)) > 0),
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    description TEXT NOT NULL CHECK (length(trim(description)) > 0),
    position    INTEGER NOT NULL CHECK (position >= 0),
    UNIQUE (course_id, outcome_key),
    UNIQUE (course_id, position),
    UNIQUE (id, course_id)
);

CREATE TABLE learning_outcome_prerequisites (
    outcome_id       TEXT NOT NULL REFERENCES course_learning_outcomes(id) ON DELETE CASCADE,
    prerequisite_id  TEXT NOT NULL REFERENCES course_learning_outcomes(id) ON DELETE CASCADE,
    PRIMARY KEY (outcome_id, prerequisite_id),
    CHECK (outcome_id != prerequisite_id)
);

CREATE TABLE lesson_learning_outcomes (
    lesson_id  TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    outcome_id TEXT NOT NULL REFERENCES course_learning_outcomes(id) ON DELETE CASCADE,
    position   INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (lesson_id, outcome_id),
    UNIQUE (lesson_id, position)
);

CREATE INDEX idx_course_learning_outcomes_course_position
    ON course_learning_outcomes(course_id, position, id);
CREATE INDEX idx_outcome_prerequisites_prerequisite
    ON learning_outcome_prerequisites(prerequisite_id, outcome_id);
CREATE INDEX idx_lesson_learning_outcomes_outcome
    ON lesson_learning_outcomes(outcome_id, lesson_id);

CREATE TRIGGER validate_outcome_prerequisite_course
BEFORE INSERT ON learning_outcome_prerequisites
WHEN (SELECT course_id FROM course_learning_outcomes WHERE id = NEW.outcome_id)
     != (SELECT course_id FROM course_learning_outcomes WHERE id = NEW.prerequisite_id)
BEGIN
    SELECT RAISE(ABORT, 'Learning outcome prerequisites must belong to the same course');
END;

CREATE TRIGGER validate_lesson_outcome_course
BEFORE INSERT ON lesson_learning_outcomes
WHEN (SELECT course_id
      FROM chapters ch
      JOIN modules m ON m.id = ch.module_id
      JOIN lessons l ON l.chapter_id = ch.id
      WHERE l.id = NEW.lesson_id)
     != (SELECT course_id FROM course_learning_outcomes WHERE id = NEW.outcome_id)
BEGIN
    SELECT RAISE(ABORT, 'Lesson and learning outcome must belong to the same course');
END;
"#;

const OUTCOME_MASTERY_SCHEMA: &str = r#"
ALTER TABLE course_learning_outcomes ADD COLUMN cognitive_level TEXT NOT NULL
    DEFAULT 'understand'
    CHECK (cognitive_level IN ('remember', 'understand', 'apply', 'analyze', 'evaluate', 'create'));
ALTER TABLE course_learning_outcomes ADD COLUMN success_criteria TEXT NOT NULL DEFAULT ''
    CHECK (length(success_criteria) <= 1000);
"#;

const GENERATION_JOB_SCHEMA: &str = r#"
CREATE TABLE generation_jobs (
    id              TEXT PRIMARY KEY NOT NULL CHECK (length(trim(id)) > 0),
    course_id       TEXT REFERENCES courses(id) ON DELETE SET NULL,
    lesson_id       TEXT REFERENCES lessons(id) ON DELETE SET NULL,
    job_type        TEXT NOT NULL CHECK (job_type IN ('course_blueprint', 'lesson_content')),
    current_stage   TEXT NOT NULL CHECK (current_stage IN
                    ('subject_analysis', 'academic_level_detection', 'prerequisite_mapping',
                     'course_blueprint', 'blueprint_validation', 'learning_outcome_mapping',
                     'lesson_planning', 'lesson_content_generation', 'lesson_validation',
                     'finalization')),
    status          TEXT NOT NULL CHECK (status IN
                    ('queued', 'running', 'paused', 'retrying', 'failed', 'completed', 'cancelled')),
    progress        INTEGER NOT NULL DEFAULT 0 CHECK (progress >= 0),
    total_items     INTEGER NOT NULL DEFAULT 0 CHECK (total_items >= 0),
    current_item    TEXT NOT NULL DEFAULT '',
    request_json    TEXT NOT NULL CHECK (json_valid(request_json) AND length(request_json) <= 65536),
    last_error      TEXT CHECK (last_error IS NULL OR length(last_error) <= 4000),
    retry_count     INTEGER NOT NULL DEFAULT 0 CHECK (retry_count >= 0),
    cancel_requested INTEGER NOT NULL DEFAULT 0 CHECK (cancel_requested IN (0, 1)),
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    completed_at    TEXT,
    CHECK (total_items = 0 OR progress <= total_items)
);

CREATE INDEX idx_generation_jobs_status_updated
    ON generation_jobs(status, updated_at DESC);
CREATE INDEX idx_generation_jobs_lesson_updated
    ON generation_jobs(lesson_id, updated_at DESC);
CREATE UNIQUE INDEX idx_generation_jobs_single_active
    ON generation_jobs((1))
    WHERE status IN ('queued', 'running', 'retrying');

CREATE TABLE generation_checkpoints (
    job_id       TEXT NOT NULL REFERENCES generation_jobs(id) ON DELETE CASCADE,
    stage        TEXT NOT NULL CHECK (stage IN
                 ('subject_analysis', 'academic_level_detection', 'prerequisite_mapping',
                  'course_blueprint', 'blueprint_validation', 'learning_outcome_mapping',
                  'lesson_planning', 'lesson_content_generation', 'lesson_validation',
                  'finalization')),
    item_key     TEXT NOT NULL CHECK (length(trim(item_key)) > 0),
    payload_json TEXT NOT NULL CHECK (json_valid(payload_json) AND length(payload_json) <= 262144),
    persisted    INTEGER NOT NULL DEFAULT 0 CHECK (persisted IN (0, 1)),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (job_id, stage, item_key)
);

CREATE INDEX idx_generation_checkpoints_job_stage
    ON generation_checkpoints(job_id, stage, created_at);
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
    if current_version < 2 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(ACADEMIC_CORE_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 2)?;
        transaction.commit()?;
    }
    if current_version < 3 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(LESSON_DRAFT_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 3)?;
        transaction.commit()?;
    }
    if current_version < 4 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(LEARNING_SESSION_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 4)?;
        transaction.commit()?;
    }
    if current_version < 5 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(UNIVERSAL_LEARNING_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 5)?;
        transaction.commit()?;
    }
    if current_version < 6 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(OUTCOME_MASTERY_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 6)?;
        transaction.commit()?;
    }
    if current_version < 7 {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(GENERATION_JOB_SCHEMA)?;
        transaction.pragma_update(None, "user_version", 7)?;
        transaction.commit()?;
    }
    Ok(())
}
