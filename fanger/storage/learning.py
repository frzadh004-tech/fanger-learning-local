"""Versioned local course, tutor-session, and learner-progress storage."""

from __future__ import annotations

import json
import os
import sqlite3
import stat
import unicodedata
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path
from uuid import uuid4

from fanger.paths import data_dir

SCHEMA_VERSION = 2
TEACHING_STAGES = (
    "explanation",
    "example",
    "understanding_check",
    "exercise",
    "evaluation",
    "reinforcement",
    "completed",
)
STAGE_TRANSITIONS = {
    "explanation": {"example"},
    "example": {"understanding_check"},
    "understanding_check": {"exercise"},
    "exercise": {"evaluation"},
    "evaluation": {"reinforcement"},
    "reinforcement": {"exercise", "completed"},
    "completed": {"explanation"},
}
DIFFICULTIES = {"beginner", "intermediate", "advanced"}


@dataclass(frozen=True)
class Course:
    id: str
    title: str
    description: str
    language: str
    difficulty: str
    created_at: str


@dataclass(frozen=True)
class Lesson:
    id: str
    course_id: str
    title: str
    objectives: tuple[str, ...]
    content: str
    position: int


@dataclass(frozen=True)
class QuizPrompt:
    lesson_id: str
    question: str
    hint: str


@dataclass(frozen=True)
class QuizResult:
    correct: bool
    hint: str


@dataclass(frozen=True)
class LessonProgress:
    lesson_id: str
    status: str
    mastery_score: float | None
    interval_days: int
    repetitions: int
    ease_factor: float
    next_review_at: str | None
    last_assessment_at: str | None


@dataclass(frozen=True)
class TutorSession:
    conversation_id: str
    course_id: str
    lesson_id: str
    current_concept: str
    teaching_stage: str
    current_exercise: str
    awaiting_evaluation: bool
    status: str


class LearningStore:
    """Persist independent Python tutor data in a versioned SQLite database."""

    def __init__(self, path: Path | None = None) -> None:
        self.path = path or data_dir() / "learning.sqlite3"
        if str(self.path) != ":memory:":
            self.path.parent.mkdir(parents=True, exist_ok=True)
        self.connection = sqlite3.connect(self.path)
        self.connection.row_factory = sqlite3.Row
        self.connection.execute("PRAGMA foreign_keys = ON")
        self.connection.execute("PRAGMA busy_timeout = 5000")
        self._migrate()
        if str(self.path) != ":memory:" and os.name == "posix":
            os.chmod(self.path, stat.S_IRUSR | stat.S_IWUSR)

    def close(self) -> None:
        self.connection.close()

    def _migrate(self) -> None:
        version = self.connection.execute("PRAGMA user_version").fetchone()[0]
        if version > SCHEMA_VERSION:
            raise RuntimeError(
                f"Learning database version {version} is newer than supported version {SCHEMA_VERSION}"
            )
        if version == 0:
            try:
                self.connection.executescript(
                    """
                    BEGIN IMMEDIATE;
                    CREATE TABLE courses (
                        id TEXT PRIMARY KEY NOT NULL,
                        title TEXT NOT NULL CHECK (length(trim(title)) > 0),
                        description TEXT NOT NULL DEFAULT '',
                        language TEXT NOT NULL DEFAULT 'en',
                        difficulty TEXT NOT NULL CHECK (difficulty IN
                            ('beginner', 'intermediate', 'advanced')),
                        created_at TEXT NOT NULL
                    );
                    CREATE TABLE lessons (
                        id TEXT PRIMARY KEY NOT NULL,
                        course_id TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
                        title TEXT NOT NULL CHECK (length(trim(title)) > 0),
                        objectives_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(objectives_json)),
                        content TEXT NOT NULL DEFAULT '',
                        position INTEGER NOT NULL CHECK (position >= 0),
                        created_at TEXT NOT NULL,
                        UNIQUE(course_id, position)
                    );
                    CREATE TABLE learning_progress (
                        lesson_id TEXT PRIMARY KEY NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
                        status TEXT NOT NULL CHECK (status IN
                            ('not_started', 'in_progress', 'completed')),
                        mastery_score REAL CHECK
                            (mastery_score IS NULL OR mastery_score BETWEEN 0 AND 1),
                        interval_days INTEGER NOT NULL DEFAULT 0 CHECK (interval_days >= 0),
                        repetitions INTEGER NOT NULL DEFAULT 0 CHECK (repetitions >= 0),
                        ease_factor REAL NOT NULL DEFAULT 2.5 CHECK (ease_factor >= 1.3),
                        next_review_at TEXT,
                        last_assessment_at TEXT
                    );
                    CREATE TABLE assessment_attempts (
                        id TEXT PRIMARY KEY NOT NULL,
                        lesson_id TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
                        score REAL NOT NULL CHECK (score BETWEEN 0 AND 1),
                        created_at TEXT NOT NULL
                    );
                    CREATE INDEX idx_learning_due
                        ON learning_progress(status, next_review_at);
                    CREATE INDEX idx_assessment_lesson_date
                        ON assessment_attempts(lesson_id, created_at);
                    CREATE TABLE tutor_sessions (
                        conversation_id TEXT PRIMARY KEY NOT NULL,
                        course_id TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
                        lesson_id TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
                        current_concept TEXT NOT NULL DEFAULT '',
                        teaching_stage TEXT NOT NULL DEFAULT 'explanation'
                            CHECK (teaching_stage IN
                                ('explanation', 'example', 'understanding_check', 'exercise',
                                 'evaluation', 'reinforcement', 'completed')),
                        current_exercise TEXT NOT NULL DEFAULT '',
                        awaiting_evaluation INTEGER NOT NULL DEFAULT 0 CHECK
                            (awaiting_evaluation IN (0, 1)),
                        status TEXT NOT NULL DEFAULT 'active' CHECK
                            (status IN ('active', 'paused', 'completed')),
                        updated_at TEXT NOT NULL
                    );
                    PRAGMA user_version = 1;
                    COMMIT;
                    """
                )
            except sqlite3.Error:
                if self.connection.in_transaction:
                    self.connection.rollback()
                raise
            version = 1
        if version == 1:
            try:
                self.connection.executescript(
                    """
                    BEGIN IMMEDIATE;
                    CREATE TABLE lesson_quizzes (
                        lesson_id TEXT PRIMARY KEY NOT NULL
                            REFERENCES lessons(id) ON DELETE CASCADE,
                        question TEXT NOT NULL CHECK (length(trim(question)) > 0),
                        accepted_answers_json TEXT NOT NULL
                            CHECK (json_valid(accepted_answers_json)),
                        hint TEXT NOT NULL DEFAULT ''
                    );
                    CREATE TABLE quiz_attempts (
                        id TEXT PRIMARY KEY NOT NULL,
                        conversation_id TEXT NOT NULL
                            REFERENCES tutor_sessions(conversation_id) ON DELETE CASCADE,
                        lesson_id TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
                        correct INTEGER NOT NULL CHECK (correct IN (0, 1)),
                        created_at TEXT NOT NULL
                    );
                    CREATE INDEX idx_quiz_attempts_lesson_date
                        ON quiz_attempts(lesson_id, created_at);
                    PRAGMA user_version = 2;
                    COMMIT;
                    """
                )
            except sqlite3.Error:
                if self.connection.in_transaction:
                    self.connection.rollback()
                raise

    def create_course(
        self,
        title: str,
        *,
        description: str = "",
        language: str = "en",
        difficulty: str = "beginner",
    ) -> Course:
        title = _required(title, "Course title")
        language = _required(language, "Course language")
        if difficulty not in DIFFICULTIES:
            raise ValueError(f"Unknown course difficulty: {difficulty}")
        course = Course(
            uuid4().hex,
            title,
            description,
            language,
            difficulty,
            _now(),
        )
        with self.connection:
            self.connection.execute(
                "INSERT INTO courses VALUES (?, ?, ?, ?, ?, ?)",
                (
                    course.id,
                    course.title,
                    course.description,
                    course.language,
                    course.difficulty,
                    course.created_at,
                ),
            )
        return course

    def create_lesson(
        self,
        course_id: str,
        title: str,
        *,
        objectives: tuple[str, ...] | list[str] = (),
        content: str = "",
    ) -> Lesson:
        title = _required(title, "Lesson title")
        if any(not isinstance(item, str) or not item.strip() for item in objectives):
            raise ValueError("Lesson objectives must be non-empty strings")
        position = self.connection.execute(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM lessons WHERE course_id = ?",
            (course_id,),
        ).fetchone()[0]
        lesson = Lesson(
            uuid4().hex,
            course_id,
            title,
            tuple(objectives),
            content,
            position,
        )
        with self.connection:
            self.connection.execute(
                "INSERT INTO lessons VALUES (?, ?, ?, ?, ?, ?, ?)",
                (
                    lesson.id,
                    lesson.course_id,
                    lesson.title,
                    json.dumps(lesson.objectives, ensure_ascii=False),
                    lesson.content,
                    lesson.position,
                    _now(),
                ),
            )
        return lesson

    def courses(self) -> list[Course]:
        rows = self.connection.execute(
            "SELECT id, title, description, language, difficulty, created_at "
            "FROM courses ORDER BY created_at DESC, title COLLATE NOCASE"
        ).fetchall()
        return [Course(**dict(row)) for row in rows]

    def get_course(self, course_id: str) -> Course:
        row = self.connection.execute(
            "SELECT id, title, description, language, difficulty, created_at "
            "FROM courses WHERE id = ?",
            (course_id,),
        ).fetchone()
        if row is None:
            raise KeyError(f"Course not found: {course_id}")
        return Course(**dict(row))

    def lessons(self, course_id: str) -> list[Lesson]:
        rows = self.connection.execute(
            "SELECT id, course_id, title, objectives_json, content, position "
            "FROM lessons WHERE course_id = ? ORDER BY position, id",
            (course_id,),
        ).fetchall()
        return [
            Lesson(
                row["id"],
                row["course_id"],
                row["title"],
                tuple(json.loads(row["objectives_json"])),
                row["content"],
                row["position"],
            )
            for row in rows
        ]

    def get_lesson(self, lesson_id: str) -> Lesson:
        row = self.connection.execute(
            "SELECT id, course_id, title, objectives_json, content, position "
            "FROM lessons WHERE id = ?",
            (lesson_id,),
        ).fetchone()
        if row is None:
            raise KeyError(f"Lesson not found: {lesson_id}")
        return Lesson(
            row["id"],
            row["course_id"],
            row["title"],
            tuple(json.loads(row["objectives_json"])),
            row["content"],
            row["position"],
        )

    def save_quiz(
        self,
        lesson_id: str,
        question: str,
        accepted_answers: list[str] | tuple[str, ...],
        *,
        hint: str = "",
    ) -> QuizPrompt:
        """Store a tutor-authored prompt separately from its private answer key."""
        question = _required(question, "Quiz question")
        if len(question) > 5000:
            raise ValueError("Quiz question exceeds the 5 KB limit")
        if any(not isinstance(item, str) or not item.strip() for item in accepted_answers):
            raise ValueError("Quiz answers must be non-empty strings")
        answers = tuple(dict.fromkeys(_normalize_answer(item) for item in accepted_answers))
        if not answers:
            raise ValueError("At least one accepted answer is required")
        if len(answers) > 20 or any(len(answer) > 500 for answer in answers):
            raise ValueError("Quiz answers exceed the size limit")
        if len(hint) > 1000:
            raise ValueError("Quiz hint exceeds the 1 KB limit")
        self.get_lesson(lesson_id)
        with self.connection:
            self.connection.execute(
                """INSERT INTO lesson_quizzes
                   (lesson_id, question, accepted_answers_json, hint)
                   VALUES (?, ?, ?, ?)
                   ON CONFLICT(lesson_id) DO UPDATE SET
                    question = excluded.question,
                    accepted_answers_json = excluded.accepted_answers_json,
                    hint = excluded.hint""",
                (
                    lesson_id,
                    question,
                    json.dumps(answers, ensure_ascii=False),
                    hint.strip(),
                ),
            )
        return QuizPrompt(lesson_id, question, hint.strip())

    def quiz_prompt(self, lesson_id: str) -> QuizPrompt:
        """Return only the public question and hint, never accepted answers."""
        row = self.connection.execute(
            "SELECT lesson_id, question, hint FROM lesson_quizzes WHERE lesson_id = ?",
            (lesson_id,),
        ).fetchone()
        if row is None:
            raise KeyError(f"No quiz is defined for lesson: {lesson_id}")
        return QuizPrompt(row["lesson_id"], row["question"], row["hint"])

    def grade_quiz(self, conversation_id: str, answer: str) -> QuizResult:
        """Grade an answer in storage without exposing the private answer key."""
        session = self.tutor_session(conversation_id)
        row = self.connection.execute(
            "SELECT accepted_answers_json, hint FROM lesson_quizzes WHERE lesson_id = ?",
            (session.lesson_id,),
        ).fetchone()
        if row is None:
            raise KeyError(f"No quiz is defined for lesson: {session.lesson_id}")
        accepted = json.loads(row["accepted_answers_json"])
        if not isinstance(accepted, list) or any(not isinstance(item, str) for item in accepted):
            raise RuntimeError("Stored quiz answer key is invalid")
        correct = _normalize_answer(answer) in accepted
        with self.connection:
            self.connection.execute(
                "INSERT INTO quiz_attempts VALUES (?, ?, ?, ?, ?)",
                (
                    uuid4().hex,
                    conversation_id,
                    session.lesson_id,
                    int(correct),
                    _now(),
                ),
            )
        return QuizResult(correct, "" if correct else row["hint"])

    def progress(self, lesson_id: str) -> LessonProgress:
        row = self.connection.execute(
            "SELECT lesson_id, status, mastery_score, interval_days, repetitions, "
            "ease_factor, next_review_at, last_assessment_at "
            "FROM learning_progress WHERE lesson_id = ?",
            (lesson_id,),
        ).fetchone()
        if row is None:
            return LessonProgress(lesson_id, "not_started", None, 0, 0, 2.5, None, None)
        return LessonProgress(**dict(row))

    def record_assessment(self, lesson_id: str, score: float) -> LessonProgress:
        if isinstance(score, bool) or not isinstance(score, (int, float)) or not 0 <= score <= 1:
            raise ValueError("Assessment score must be between 0 and 1")
        current = self.progress(lesson_id)
        quality = round(score * 5)
        ease = max(
            1.3,
            current.ease_factor
            + 0.1
            - (5 - quality) * (0.08 + (5 - quality) * 0.02),
        )
        if quality < 3:
            repetitions = 0
            interval = 1
        else:
            repetitions = current.repetitions + 1
            interval = 1 if repetitions == 1 else 6 if repetitions == 2 else max(
                1, round(current.interval_days * ease)
            )
        mastery = (
            float(score)
            if current.mastery_score is None
            else current.mastery_score * 0.7 + float(score) * 0.3
        )
        status = "completed" if score >= 0.8 else "in_progress"
        assessed_at = _now()
        next_review = (
            datetime.now(timezone.utc) + timedelta(days=interval)
        ).isoformat()
        with self.connection:
            self.connection.execute(
                "INSERT INTO assessment_attempts VALUES (?, ?, ?, ?)",
                (uuid4().hex, lesson_id, float(score), assessed_at),
            )
            self.connection.execute(
                """INSERT INTO learning_progress
                   (lesson_id, status, mastery_score, interval_days, repetitions,
                    ease_factor, next_review_at, last_assessment_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(lesson_id) DO UPDATE SET
                    status = excluded.status,
                    mastery_score = excluded.mastery_score,
                    interval_days = excluded.interval_days,
                    repetitions = excluded.repetitions,
                    ease_factor = excluded.ease_factor,
                    next_review_at = excluded.next_review_at,
                    last_assessment_at = excluded.last_assessment_at""",
                (
                    lesson_id,
                    status,
                    mastery,
                    interval,
                    repetitions,
                    ease,
                    next_review,
                    assessed_at,
                ),
            )
        return self.progress(lesson_id)

    def start_tutor_session(
        self,
        conversation_id: str,
        course_id: str,
        lesson_id: str,
    ) -> TutorSession:
        lesson = self.get_lesson(lesson_id)
        if lesson.course_id != course_id:
            raise ValueError("Lesson does not belong to the selected course")
        with self.connection:
            self.connection.execute(
                """INSERT INTO tutor_sessions
                   (conversation_id, course_id, lesson_id, updated_at)
                   VALUES (?, ?, ?, ?)
                   ON CONFLICT(conversation_id) DO UPDATE SET
                    course_id = excluded.course_id, lesson_id = excluded.lesson_id,
                    updated_at = excluded.updated_at""",
                (conversation_id, course_id, lesson_id, _now()),
            )
            self.connection.execute(
                "INSERT OR IGNORE INTO learning_progress (lesson_id, status) "
                "VALUES (?, 'in_progress')",
                (lesson_id,),
            )
        return self.tutor_session(conversation_id)

    def tutor_session(self, conversation_id: str) -> TutorSession:
        row = self.connection.execute(
            "SELECT conversation_id, course_id, lesson_id, current_concept, "
            "teaching_stage, current_exercise, awaiting_evaluation, status "
            "FROM tutor_sessions WHERE conversation_id = ?",
            (conversation_id,),
        ).fetchone()
        if row is None:
            raise KeyError(f"Tutor session not found: {conversation_id}")
        return TutorSession(
            row["conversation_id"],
            row["course_id"],
            row["lesson_id"],
            row["current_concept"],
            row["teaching_stage"],
            row["current_exercise"],
            bool(row["awaiting_evaluation"]),
            row["status"],
        )

    def advance_tutor_stage(self, conversation_id: str, next_stage: str) -> TutorSession:
        if next_stage not in TEACHING_STAGES:
            raise ValueError(f"Unknown teaching stage: {next_stage}")
        current = self.tutor_session(conversation_id)
        if next_stage not in STAGE_TRANSITIONS[current.teaching_stage]:
            raise ValueError(
                f"Invalid teaching-stage transition: {current.teaching_stage} -> {next_stage}"
            )
        status = "completed" if next_stage == "completed" else current.status
        with self.connection:
            self.connection.execute(
                "UPDATE tutor_sessions SET teaching_stage = ?, status = ?, updated_at = ? "
                "WHERE conversation_id = ?",
                (next_stage, status, _now(), conversation_id),
            )
        return self.tutor_session(conversation_id)

    def review_queue(self, *, now: datetime | None = None) -> list[tuple[Lesson, LessonProgress]]:
        timestamp = (now or datetime.now(timezone.utc)).isoformat()
        rows = self.connection.execute(
            """SELECT l.id AS lesson_id
               FROM lessons l JOIN learning_progress p ON p.lesson_id = l.id
               WHERE p.next_review_at IS NOT NULL AND p.next_review_at <= ?
               ORDER BY p.next_review_at, l.position""",
            (timestamp,),
        ).fetchall()
        return [
            (self.get_lesson(row["lesson_id"]), self.progress(row["lesson_id"]))
            for row in rows
        ]


def _required(value: str, label: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"{label} must not be empty")
    return value.strip()


def _normalize_answer(value: str) -> str:
    if not isinstance(value, str):
        raise ValueError("Quiz answer must be text")
    return " ".join(unicodedata.normalize("NFKC", value).casefold().split())


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()
