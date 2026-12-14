"""Versioned local course, tutor-session, and learner-progress storage."""

from __future__ import annotations

import json
import os
import re
import sqlite3
import stat
import unicodedata
from dataclasses import dataclass
from datetime import date, datetime, timedelta, timezone
from pathlib import Path
from uuid import uuid4

from fanger.paths import data_dir

SCHEMA_VERSION = 5
PACKAGE_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,99}\Z")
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
    estimated_minutes: int = 20
    code_example: str = ""
    packages: tuple[str, ...] = ()


@dataclass(frozen=True)
class QuizDraft:
    question: str
    accepted_answers: tuple[str, ...]
    hint: str = ""


@dataclass(frozen=True)
class LessonDraft:
    title: str
    objectives: tuple[str, ...]
    content: str
    estimated_minutes: int
    code_example: str
    quiz: QuizDraft
    packages: tuple[str, ...] = ()


@dataclass(frozen=True)
class CourseDraft:
    title: str
    description: str
    language: str
    difficulty: str
    lessons: tuple[LessonDraft, ...]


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


@dataclass(frozen=True)
class StudySummary:
    today: str
    minutes_today: int
    daily_budget_minutes: int
    streak_days: int
    total_minutes: int


@dataclass(frozen=True)
class CourseEstimate:
    course_id: str
    total_lessons: int
    completed_lessons: int
    remaining_minutes: int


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
            version = 2
        if version == 2:
            try:
                self.connection.executescript(
                    """
                    BEGIN IMMEDIATE;
                    ALTER TABLE lessons ADD COLUMN estimated_minutes INTEGER NOT NULL
                        DEFAULT 20 CHECK (estimated_minutes BETWEEN 1 AND 1440);
                    CREATE TABLE study_days (
                        study_date TEXT PRIMARY KEY NOT NULL,
                        minutes INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 1440)
                    );
                    CREATE TABLE tutor_settings (
                        id INTEGER PRIMARY KEY CHECK (id = 1),
                        daily_budget_minutes INTEGER NOT NULL
                            CHECK (daily_budget_minutes BETWEEN 1 AND 1440)
                    );
                    INSERT INTO tutor_settings (id, daily_budget_minutes) VALUES (1, 30);
                    PRAGMA user_version = 3;
                    COMMIT;
                    """
                )
            except sqlite3.Error:
                if self.connection.in_transaction:
                    self.connection.rollback()
                raise
            version = 3
        if version == 3:
            try:
                self.connection.executescript(
                    """
                    BEGIN IMMEDIATE;
                    ALTER TABLE lessons ADD COLUMN code_example TEXT NOT NULL DEFAULT '';
                    PRAGMA user_version = 4;
                    COMMIT;
                    """
                )
            except sqlite3.Error:
                if self.connection.in_transaction:
                    self.connection.rollback()
                raise
            version = 4
        if version == 4:
            try:
                self.connection.executescript(
                    """
                    BEGIN IMMEDIATE;
                    ALTER TABLE lessons ADD COLUMN packages_json TEXT NOT NULL
                        DEFAULT '[]' CHECK (json_valid(packages_json));
                    PRAGMA user_version = 5;
                    COMMIT;
                    """
                )
            except sqlite3.Error:
                if self.connection.in_transaction:
                    self.connection.rollback()
                raise

    def create_course_curriculum(self, draft: CourseDraft) -> Course:
        """Validate and atomically save a generated course, lessons and quizzes."""
        title = _required(draft.title, "Course title")
        description = draft.description.strip()
        language = _required(draft.language, "Course language")
        if (
            "\x00" in title
            or "\x00" in description
            or "\x00" in language
            or len(title) > 200
            or len(description) > 2_000
        ):
            raise ValueError("Course title or description exceeds its size limit")
        if draft.difficulty not in DIFFICULTIES:
            raise ValueError(f"Unknown course difficulty: {draft.difficulty}")
        if not 4 <= len(draft.lessons) <= 12:
            raise ValueError("Generated course must contain between 4 and 12 lessons")
        normalized_titles: set[str] = set()
        for lesson in draft.lessons:
            lesson_title = _required(lesson.title, "Lesson title")
            normalized = _normalize_answer(lesson_title)
            if len(lesson_title) > 200 or normalized in normalized_titles:
                raise ValueError("Lesson titles must be unique and at most 200 characters")
            normalized_titles.add(normalized)
            if not 2 <= len(lesson.objectives) <= 5:
                raise ValueError("Each lesson must contain 2 to 5 objectives")
            for objective in lesson.objectives:
                clean_objective = _required(objective, "Lesson objective")
                if "\x00" in clean_objective or len(clean_objective) > 300:
                    raise ValueError("Lesson objective exceeds the 300 character limit")
            if not isinstance(lesson.content, str) or "\x00" in lesson.content:
                raise ValueError("Lesson content must be valid text")
            if len(lesson.content.encode("utf-8")) > 15_000 or not lesson.content.strip():
                raise ValueError("Lesson content must be non-empty and at most 15 KB")
            _validate_minutes(lesson.estimated_minutes, "Estimated lesson time")
            if not 5 <= lesson.estimated_minutes <= 15:
                raise ValueError("Generated lessons must take 5 to 15 minutes")
            if not isinstance(lesson.code_example, str) or "\x00" in lesson.code_example:
                raise ValueError("Code example must be valid text")
            if len(lesson.code_example.encode("utf-8")) > 10_000:
                raise ValueError("Code example exceeds the 10 KB limit")
            if (
                not isinstance(lesson.packages, (tuple, list))
                or len(lesson.packages) > 5
                or any(
                    not isinstance(package, str) or not PACKAGE_NAME.fullmatch(package)
                    for package in lesson.packages
                )
            ):
                raise ValueError("Lessons may specify up to 5 valid Python package names")
            question = _required(lesson.quiz.question, "Quiz question")
            if "\x00" in question or len(question) > 5_000:
                raise ValueError("Quiz question exceeds the 5 KB limit")
            if (
                not isinstance(lesson.quiz.accepted_answers, (tuple, list))
                or not 1 <= len(lesson.quiz.accepted_answers) <= 10
            ):
                raise ValueError("Every lesson quiz needs an accepted answer")
            answers = tuple(
                _required(answer, "Quiz answer")
                for answer in lesson.quiz.accepted_answers
            )
            if any("\x00" in answer or len(answer) > 300 for answer in answers):
                raise ValueError("Quiz answer exceeds the 300 character limit")
            if not isinstance(lesson.quiz.hint, str):
                raise ValueError("Quiz hint must be text")
            if "\x00" in lesson.quiz.hint or len(lesson.quiz.hint) > 1_000:
                raise ValueError("Quiz hint exceeds the 1 KB limit")
        course = Course(
            uuid4().hex,
            title,
            description,
            language,
            draft.difficulty,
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
            for position, lesson in enumerate(draft.lessons):
                lesson_id = uuid4().hex
                self.connection.execute(
                    """INSERT INTO lessons
                       (id, course_id, title, objectives_json, content, position,
                        created_at, estimated_minutes, code_example, packages_json)
                       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                    (
                        lesson_id,
                        course.id,
                        lesson.title.strip(),
                        json.dumps(lesson.objectives, ensure_ascii=False),
                        lesson.content.strip(),
                        position,
                        course.created_at,
                        lesson.estimated_minutes,
                        lesson.code_example,
                        json.dumps(lesson.packages),
                    ),
                )
                self.connection.execute(
                    """INSERT INTO lesson_quizzes
                       (lesson_id, question, accepted_answers_json, hint)
                       VALUES (?, ?, ?, ?)""",
                    (
                        lesson_id,
                        lesson.quiz.question.strip(),
                        json.dumps(
                            tuple(
                                dict.fromkeys(
                                    _normalize_answer(answer)
                                    for answer in lesson.quiz.accepted_answers
                                )
                            ),
                            ensure_ascii=False,
                        ),
                        lesson.quiz.hint.strip(),
                    ),
                )
        return course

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

    def create_course_outline(
        self,
        title: str,
        lesson_titles: tuple[str, ...] | list[str],
        *,
        description: str = "",
        language: str = "en",
        difficulty: str = "beginner",
    ) -> tuple[Course, tuple[Lesson, ...]]:
        title = _required(title, "Course title")
        if len(title) > 200:
            raise ValueError("Course title exceeds the 200 character limit")
        if not isinstance(lesson_titles, (tuple, list)) or not 1 <= len(lesson_titles) <= 50:
            raise ValueError("Course outline must contain between 1 and 50 lessons")
        normalized_titles = tuple(
            _required(lesson_title, "Lesson title") for lesson_title in lesson_titles
        )
        if any(len(lesson_title) > 200 for lesson_title in normalized_titles):
            raise ValueError("Lesson title exceeds the 200 character limit")
        if len({_normalize_answer(item) for item in normalized_titles}) != len(normalized_titles):
            raise ValueError("Course outline cannot contain duplicate lesson titles")
        language = _required(language, "Course language")
        if difficulty not in DIFFICULTIES:
            raise ValueError(f"Unknown course difficulty: {difficulty}")
        course = Course(uuid4().hex, title, description, language, difficulty, _now())
        lessons = tuple(
            Lesson(uuid4().hex, course.id, lesson_title, (), "", position, 20)
            for position, lesson_title in enumerate(normalized_titles)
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
            self.connection.executemany(
                """INSERT INTO lessons
                   (id, course_id, title, objectives_json, content, position,
                    created_at, estimated_minutes)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
                [
                    (
                        lesson.id,
                        lesson.course_id,
                        lesson.title,
                        "[]",
                        "",
                        lesson.position,
                        course.created_at,
                        lesson.estimated_minutes,
                    )
                    for lesson in lessons
                ],
            )
        return course, lessons

    def create_lesson(
        self,
        course_id: str,
        title: str,
        *,
        objectives: tuple[str, ...] | list[str] = (),
        content: str = "",
        estimated_minutes: int = 20,
    ) -> Lesson:
        title = _required(title, "Lesson title")
        if any(not isinstance(item, str) or not item.strip() for item in objectives):
            raise ValueError("Lesson objectives must be non-empty strings")
        _validate_minutes(estimated_minutes, "Estimated lesson time")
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
            estimated_minutes,
        )
        with self.connection:
            self.connection.execute(
                """INSERT INTO lessons
                   (id, course_id, title, objectives_json, content, position,
                    created_at, estimated_minutes)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
                (
                    lesson.id,
                    lesson.course_id,
                    lesson.title,
                    json.dumps(lesson.objectives, ensure_ascii=False),
                    lesson.content,
                    lesson.position,
                    _now(),
                    lesson.estimated_minutes,
                ),
            )
        return lesson

    def save_lesson_material(
        self,
        lesson_id: str,
        *,
        objectives: tuple[str, ...] | list[str],
        content: str,
        estimated_minutes: int | None = None,
    ) -> Lesson:
        lesson = self.get_lesson(lesson_id)
        if not isinstance(objectives, (tuple, list)) or not 1 <= len(objectives) <= 10:
            raise ValueError("Lesson material must contain between 1 and 10 objectives")
        clean_objectives = tuple(_required(item, "Lesson objective") for item in objectives)
        if any(len(item) > 300 for item in clean_objectives):
            raise ValueError("Lesson objectives cannot exceed 300 characters")
        if len({_normalize_answer(item) for item in clean_objectives}) != len(clean_objectives):
            raise ValueError("Lesson objectives cannot contain duplicates")
        if not isinstance(content, str) or not content.strip():
            raise ValueError("Lesson content must not be empty")
        try:
            content_size = len(content.encode("utf-8"))
        except UnicodeEncodeError as error:
            raise ValueError("Lesson content must be valid UTF-8") from error
        if content_size > 50_000 or "\x00" in content:
            raise ValueError("Lesson content is invalid or exceeds the 50 KB limit")
        minutes = lesson.estimated_minutes if estimated_minutes is None else estimated_minutes
        _validate_minutes(minutes, "Estimated lesson time")
        with self.connection:
            self.connection.execute(
                """UPDATE lessons SET objectives_json = ?, content = ?,
                          estimated_minutes = ? WHERE id = ?""",
                (
                    json.dumps(clean_objectives, ensure_ascii=False),
                    content.strip(),
                    minutes,
                    lesson_id,
                ),
            )
        return self.get_lesson(lesson_id)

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
            "SELECT id, course_id, title, objectives_json, content, position, estimated_minutes, "
            "code_example, packages_json "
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
                row["estimated_minutes"],
                row["code_example"],
                tuple(json.loads(row["packages_json"])),
            )
            for row in rows
        ]

    def get_lesson(self, lesson_id: str) -> Lesson:
        row = self.connection.execute(
            "SELECT id, course_id, title, objectives_json, content, position, estimated_minutes, "
            "code_example, packages_json "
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
            row["estimated_minutes"],
            row["code_example"],
            tuple(json.loads(row["packages_json"])),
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
                    current_concept = CASE
                        WHEN tutor_sessions.lesson_id != excluded.lesson_id THEN ''
                        ELSE tutor_sessions.current_concept END,
                    teaching_stage = CASE
                        WHEN tutor_sessions.lesson_id != excluded.lesson_id THEN 'explanation'
                        ELSE tutor_sessions.teaching_stage END,
                    current_exercise = CASE
                        WHEN tutor_sessions.lesson_id != excluded.lesson_id THEN ''
                        ELSE tutor_sessions.current_exercise END,
                    awaiting_evaluation = CASE
                        WHEN tutor_sessions.lesson_id != excluded.lesson_id THEN 0
                        ELSE tutor_sessions.awaiting_evaluation END,
                    status = CASE
                        WHEN tutor_sessions.lesson_id != excluded.lesson_id THEN 'active'
                        ELSE tutor_sessions.status END,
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
        status = "completed" if next_stage == "completed" else "active"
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

    def set_daily_budget(self, minutes: int) -> int:
        _validate_minutes(minutes, "Daily study budget")
        with self.connection:
            self.connection.execute(
                "UPDATE tutor_settings SET daily_budget_minutes = ? WHERE id = 1",
                (minutes,),
            )
        return minutes

    def daily_budget(self) -> int:
        row = self.connection.execute(
            "SELECT daily_budget_minutes FROM tutor_settings WHERE id = 1"
        ).fetchone()
        if row is None:
            raise RuntimeError("Tutor settings are missing")
        return row["daily_budget_minutes"]

    def record_study_minutes(
        self,
        minutes: int,
        *,
        study_date: date | None = None,
    ) -> StudySummary:
        _validate_minutes(minutes, "Study time")
        day = study_date or datetime.now(timezone.utc).date()
        if type(day) is not date:
            raise ValueError("Study date must be a calendar date")
        day_text = day.isoformat()
        with self.connection:
            inserted = self.connection.execute(
                """INSERT INTO study_days (study_date, minutes) VALUES (?, ?)
                   ON CONFLICT(study_date) DO UPDATE SET
                    minutes = study_days.minutes + excluded.minutes
                   WHERE study_days.minutes + excluded.minutes <= 1440""",
                (day_text, minutes),
            )
            if inserted.rowcount == 0:
                raise ValueError("Recorded study time cannot exceed 1440 minutes per day")
        return self.study_summary(today=day)

    def study_summary(self, *, today: date | None = None) -> StudySummary:
        current_day = today or datetime.now(timezone.utc).date()
        if type(current_day) is not date:
            raise ValueError("Study summary date must be a calendar date")
        rows = self.connection.execute(
            "SELECT study_date, minutes FROM study_days ORDER BY study_date DESC"
        ).fetchall()
        minutes_by_day = {date.fromisoformat(row["study_date"]): row["minutes"] for row in rows}
        streak_day = current_day if current_day in minutes_by_day else current_day - timedelta(days=1)
        streak = 0
        while streak_day in minutes_by_day:
            streak += 1
            streak_day -= timedelta(days=1)
        return StudySummary(
            current_day.isoformat(),
            minutes_by_day.get(current_day, 0),
            self.daily_budget(),
            streak,
            sum(minutes_by_day.values()),
        )

    def course_estimate(self, course_id: str) -> CourseEstimate:
        self.get_course(course_id)
        row = self.connection.execute(
            """SELECT COUNT(*) AS total_lessons,
                      COALESCE(SUM(CASE WHEN p.status = 'completed' THEN 1 ELSE 0 END), 0)
                          AS completed_lessons,
                      COALESCE(SUM(CASE WHEN p.status = 'completed' THEN 0
                                        ELSE l.estimated_minutes END), 0) AS remaining_minutes
               FROM lessons l LEFT JOIN learning_progress p ON p.lesson_id = l.id
               WHERE l.course_id = ?""",
            (course_id,),
        ).fetchone()
        return CourseEstimate(
            course_id,
            row["total_lessons"],
            row["completed_lessons"],
            row["remaining_minutes"],
        )

    def export_data(self) -> dict[str, object]:
        courses: list[dict[str, object]] = []
        for course in reversed(self.courses()):
            lesson_data: list[dict[str, object]] = []
            for lesson in self.lessons(course.id):
                progress = self.progress(lesson.id)
                quiz = self.connection.execute(
                    "SELECT question, hint FROM lesson_quizzes WHERE lesson_id = ?",
                    (lesson.id,),
                ).fetchone()
                attempts = self.connection.execute(
                    """SELECT score, created_at FROM assessment_attempts
                       WHERE lesson_id = ? ORDER BY created_at""",
                    (lesson.id,),
                ).fetchall()
                lesson_data.append(
                    {
                        "id": lesson.id,
                        "title": lesson.title,
                        "objectives": list(lesson.objectives),
                        "content": lesson.content,
                        "position": lesson.position,
                        "estimated_minutes": lesson.estimated_minutes,
                        "code_example": lesson.code_example,
                        "packages": list(lesson.packages),
                        "progress": {
                            "status": progress.status,
                            "mastery_score": progress.mastery_score,
                            "interval_days": progress.interval_days,
                            "repetitions": progress.repetitions,
                            "next_review_at": progress.next_review_at,
                            "last_assessment_at": progress.last_assessment_at,
                        },
                        "assessments": [dict(item) for item in attempts],
                        "quiz": (
                            {"question": quiz["question"], "hint": quiz["hint"]}
                            if quiz
                            else None
                        ),
                    }
                )
            courses.append(
                {
                    "id": course.id,
                    "title": course.title,
                    "description": course.description,
                    "language": course.language,
                    "difficulty": course.difficulty,
                    "created_at": course.created_at,
                    "lessons": lesson_data,
                }
            )
        days = self.connection.execute(
            "SELECT study_date, minutes FROM study_days ORDER BY study_date"
        ).fetchall()
        return {
            "schema_version": SCHEMA_VERSION,
            "exported_at": _now(),
            "daily_budget_minutes": self.daily_budget(),
            "study_days": [dict(row) for row in days],
            "courses": courses,
        }

    def write_export(self, path: Path) -> Path:
        destination = path.expanduser()
        destination.parent.mkdir(parents=True, exist_ok=True)
        payload = json.dumps(self.export_data(), ensure_ascii=False, indent=2) + "\n"
        descriptor = os.open(
            destination,
            os.O_WRONLY | os.O_CREAT | os.O_EXCL,
            stat.S_IRUSR | stat.S_IWUSR,
        )
        try:
            with os.fdopen(descriptor, "w", encoding="utf-8") as output:
                output.write(payload)
        except BaseException:
            destination.unlink(missing_ok=True)
            raise
        return destination

    def default_export_path(self) -> Path:
        stamp = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
        return data_dir() / "exports" / f"tutor-progress-{stamp}-{uuid4().hex[:8]}.json"


def _required(value: str, label: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"{label} must not be empty")
    return value.strip()


def _validate_minutes(value: int, label: str) -> None:
    if isinstance(value, bool) or not isinstance(value, int) or not 1 <= value <= 1440:
        raise ValueError(f"{label} must be a whole number between 1 and 1440")


def _normalize_answer(value: str) -> str:
    if not isinstance(value, str):
        raise ValueError("Quiz answer must be text")
    return " ".join(unicodedata.normalize("NFKC", value).casefold().split())


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()
