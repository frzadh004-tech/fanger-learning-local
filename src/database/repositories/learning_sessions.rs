use super::{DatabaseError, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeachingStage {
    Explanation,
    Example,
    UnderstandingCheck,
    Exercise,
    Evaluation,
    Reinforcement,
    Completed,
}

impl TeachingStage {
    fn as_str(self) -> &'static str {
        match self {
            Self::Explanation => "explanation",
            Self::Example => "example",
            Self::UnderstandingCheck => "understanding_check",
            Self::Exercise => "exercise",
            Self::Evaluation => "evaluation",
            Self::Reinforcement => "reinforcement",
            Self::Completed => "completed",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "explanation" => Some(Self::Explanation),
            "example" => Some(Self::Example),
            "understanding_check" => Some(Self::UnderstandingCheck),
            "exercise" => Some(Self::Exercise),
            "evaluation" => Some(Self::Evaluation),
            "reinforcement" => Some(Self::Reinforcement),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Explanation => "Explanation",
            Self::Example => "Example",
            Self::UnderstandingCheck => "Understanding check",
            Self::Exercise => "Exercise",
            Self::Evaluation => "Evaluation",
            Self::Reinforcement => "Reinforcement",
            Self::Completed => "Completed",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Explanation => Self::Example,
            Self::Example => Self::UnderstandingCheck,
            Self::UnderstandingCheck => Self::Exercise,
            Self::Exercise => Self::Evaluation,
            Self::Evaluation => Self::Reinforcement,
            Self::Reinforcement | Self::Completed => Self::Completed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LearningSessionStatus {
    Active,
    Paused,
    Completed,
}

impl LearningSessionStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Completed => "completed",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearningSession {
    pub id: String,
    pub conversation_id: String,
    pub academy_id: String,
    pub course_id: String,
    pub module_id: String,
    pub chapter_id: String,
    pub lesson_id: String,
    pub current_concept: String,
    pub current_section_id: Option<String>,
    pub teaching_stage: TeachingStage,
    pub current_exercise: String,
    pub awaiting_evaluation: bool,
    pub last_completed_step: String,
    pub status: LearningSessionStatus,
    pub created_at: String,
    pub updated_at: String,
}

pub struct LearningSessionsRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> LearningSessionsRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, session: &LearningSession) -> Result<(), DatabaseError> {
        validate_required(&session.id, "Learning session ID")?;
        validate_required(&session.conversation_id, "Conversation ID")?;
        validate_required(&session.academy_id, "Academy ID")?;
        validate_required(&session.course_id, "Course ID")?;
        validate_required(&session.module_id, "Module ID")?;
        validate_required(&session.chapter_id, "Chapter ID")?;
        validate_required(&session.lesson_id, "Lesson ID")?;
        self.connection.execute(
            "INSERT INTO learning_sessions
             (id, conversation_id, academy_id, course_id, module_id, chapter_id, lesson_id,
              current_concept, current_section_id, teaching_stage, current_exercise,
              awaiting_evaluation, last_completed_step, session_status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                session.id,
                session.conversation_id,
                session.academy_id,
                session.course_id,
                session.module_id,
                session.chapter_id,
                session.lesson_id,
                session.current_concept,
                session.current_section_id,
                session.teaching_stage.as_str(),
                session.current_exercise,
                session.awaiting_evaluation,
                session.last_completed_step,
                session.status.as_str(),
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<LearningSession>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, conversation_id, academy_id, course_id, module_id, chapter_id,
                        lesson_id, current_concept, current_section_id, teaching_stage,
                        current_exercise, awaiting_evaluation, last_completed_step,
                        session_status, created_at, updated_at
                 FROM learning_sessions WHERE id = ?1",
                [id],
                row_to_session,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn get_for_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<Option<LearningSession>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, conversation_id, academy_id, course_id, module_id, chapter_id,
                        lesson_id, current_concept, current_section_id, teaching_stage,
                        current_exercise, awaiting_evaluation, last_completed_step,
                        session_status, created_at, updated_at
                 FROM learning_sessions WHERE conversation_id = ?1",
                [conversation_id],
                row_to_session,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_lesson(&self, lesson_id: &str) -> Result<Vec<LearningSession>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, conversation_id, academy_id, course_id, module_id, chapter_id,
                    lesson_id, current_concept, current_section_id, teaching_stage,
                    current_exercise, awaiting_evaluation, last_completed_step,
                    session_status, created_at, updated_at
             FROM learning_sessions WHERE lesson_id = ?1
             ORDER BY updated_at DESC, id",
        )?;
        let rows = statement.query_map([lesson_id], row_to_session)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, session: &LearningSession) -> Result<bool, DatabaseError> {
        let changed = self.connection.execute(
            "UPDATE learning_sessions SET current_concept = ?2, current_section_id = ?3,
                    teaching_stage = ?4, current_exercise = ?5, awaiting_evaluation = ?6,
                    last_completed_step = ?7, session_status = ?8,
                    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1",
            params![
                session.id,
                session.current_concept,
                session.current_section_id,
                session.teaching_stage.as_str(),
                session.current_exercise,
                session.awaiting_evaluation,
                session.last_completed_step,
                session.status.as_str(),
            ],
        )?;
        Ok(changed != 0)
    }
}

fn row_to_session(row: &rusqlite::Row<'_>) -> rusqlite::Result<LearningSession> {
    let stage: String = row.get(9)?;
    let status: String = row.get(13)?;
    Ok(LearningSession {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        academy_id: row.get(2)?,
        course_id: row.get(3)?,
        module_id: row.get(4)?,
        chapter_id: row.get(5)?,
        lesson_id: row.get(6)?,
        current_concept: row.get(7)?,
        current_section_id: row.get(8)?,
        teaching_stage: TeachingStage::parse(&stage).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                9,
                rusqlite::types::Type::Text,
                "unknown teaching stage".into(),
            )
        })?,
        current_exercise: row.get(10)?,
        awaiting_evaluation: row.get(11)?,
        last_completed_step: row.get(12)?,
        status: LearningSessionStatus::parse(&status).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                13,
                rusqlite::types::Type::Text,
                "unknown learning session status".into(),
            )
        })?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}
