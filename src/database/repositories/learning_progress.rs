use super::{DatabaseError, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressStatus {
    NotStarted,
    InProgress,
    Completed,
}

impl ProgressStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::NotStarted => "not_started",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "not_started" => Some(Self::NotStarted),
            "in_progress" => Some(Self::InProgress),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LearningProgress {
    pub id: String,
    pub lesson_id: String,
    pub status: ProgressStatus,
    pub mastery_score: Option<f64>,
    pub last_position: Option<i64>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub updated_at: String,
}

impl LearningProgress {
    pub fn new(id: impl Into<String>, lesson_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            lesson_id: lesson_id.into(),
            status: ProgressStatus::NotStarted,
            mastery_score: None,
            last_position: None,
            started_at: None,
            completed_at: None,
            updated_at: String::new(),
        }
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Progress ID")?;
        validate_required(&self.lesson_id, "Lesson ID")?;
        if self
            .mastery_score
            .is_some_and(|score| !score.is_finite() || !(0.0..=1.0).contains(&score))
        {
            return Err(DatabaseError::InvalidData(
                "Mastery score must be between 0 and 1".into(),
            ));
        }
        if self.last_position.is_some_and(|position| position < 0) {
            return Err(DatabaseError::InvalidData(
                "Last position cannot be negative".into(),
            ));
        }
        Ok(())
    }
}

pub struct LearningProgressRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> LearningProgressRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, progress: &LearningProgress) -> Result<(), DatabaseError> {
        progress.validate()?;
        self.connection.execute(
            "INSERT INTO learning_progress \
             (id, lesson_id, status, mastery_score, last_position, started_at, completed_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                progress.id,
                progress.lesson_id,
                progress.status.as_str(),
                progress.mastery_score,
                progress.last_position,
                progress.started_at,
                progress.completed_at
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<LearningProgress>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, status, mastery_score, last_position, started_at, \
                 completed_at, updated_at FROM learning_progress WHERE id = ?1",
                [id],
                row_to_progress,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn get_for_lesson(
        &self,
        lesson_id: &str,
    ) -> Result<Option<LearningProgress>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, status, mastery_score, last_position, started_at, \
                 completed_at, updated_at FROM learning_progress WHERE lesson_id = ?1",
                [lesson_id],
                row_to_progress,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, progress: &LearningProgress) -> Result<bool, DatabaseError> {
        progress.validate()?;
        let changed = self.connection.execute(
            "UPDATE learning_progress SET lesson_id = ?2, status = ?3, mastery_score = ?4, \
             last_position = ?5, started_at = ?6, completed_at = ?7, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![
                progress.id,
                progress.lesson_id,
                progress.status.as_str(),
                progress.mastery_score,
                progress.last_position,
                progress.started_at,
                progress.completed_at
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM learning_progress WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_progress(row: &rusqlite::Row<'_>) -> rusqlite::Result<LearningProgress> {
    let status_text: String = row.get(2)?;
    let status = ProgressStatus::parse(&status_text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(format!(
                "unknown learning progress status: {status_text}"
            ))),
        )
    })?;
    Ok(LearningProgress {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        status,
        mastery_score: row.get(3)?,
        last_position: row.get(4)?,
        started_at: row.get(5)?,
        completed_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}
