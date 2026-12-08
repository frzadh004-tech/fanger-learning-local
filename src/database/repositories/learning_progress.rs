use super::{DatabaseError, validate_required};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_ACTIVITY_ID: AtomicU64 = AtomicU64::new(0);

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
    pub last_section_position: i64,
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
            last_section_position: 0,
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
        if self.last_section_position < 0 {
            return Err(DatabaseError::InvalidData(
                "Last section position cannot be negative".into(),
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
                 completed_at, updated_at, last_section_position \
                 FROM learning_progress WHERE id = ?1",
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
                 completed_at, updated_at, last_section_position \
                 FROM learning_progress WHERE lesson_id = ?1",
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
             last_section_position = ?8, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![
                progress.id,
                progress.lesson_id,
                progress.status.as_str(),
                progress.mastery_score,
                progress.last_position,
                progress.started_at,
                progress.completed_at,
                progress.last_section_position
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn save_checkpoint(
        &self,
        lesson_id: &str,
        section_position: i64,
        reading_position: i64,
    ) -> Result<LearningProgress, DatabaseError> {
        validate_required(lesson_id, "Lesson ID")?;
        if section_position < 0 || reading_position < 0 {
            return Err(DatabaseError::InvalidData(
                "Reading position cannot be negative".into(),
            ));
        }
        let progress_id = format!("progress-{lesson_id}");
        self.connection.execute(
            "INSERT INTO learning_progress
             (id, lesson_id, status, last_position, last_section_position, started_at)
             VALUES (?1, ?2, 'in_progress', ?3, ?4, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
             ON CONFLICT(lesson_id) DO UPDATE SET
               status = 'in_progress',
               last_position = excluded.last_position,
               last_section_position = excluded.last_section_position,
               started_at = COALESCE(learning_progress.started_at, excluded.started_at),
               completed_at = NULL,
               updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![progress_id, lesson_id, reading_position, section_position],
        )?;
        self.record_activity(lesson_id, "section_read", Some(section_position))?;
        self.get_for_lesson(lesson_id)?.ok_or_else(|| {
            DatabaseError::InvalidData("Checkpoint could not be loaded after saving".into())
        })
    }

    pub fn start_or_reopen(&self, lesson_id: &str) -> Result<LearningProgress, DatabaseError> {
        validate_required(lesson_id, "Lesson ID")?;
        let progress_id = format!("progress-{lesson_id}");
        self.connection.execute(
            "INSERT INTO learning_progress (id, lesson_id, status, started_at)
             VALUES (?1, ?2, 'in_progress', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
             ON CONFLICT(lesson_id) DO UPDATE SET
               status = 'in_progress',
               completed_at = NULL,
               started_at = COALESCE(learning_progress.started_at, excluded.started_at),
               updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![progress_id, lesson_id],
        )?;
        self.record_activity(lesson_id, "opened", None)?;
        self.get_for_lesson(lesson_id)?.ok_or_else(|| {
            DatabaseError::InvalidData("Progress could not be loaded after opening".into())
        })
    }

    pub fn mark_completed(&self, lesson_id: &str) -> Result<LearningProgress, DatabaseError> {
        validate_required(lesson_id, "Lesson ID")?;
        let progress_id = format!("progress-{lesson_id}");
        self.connection.execute(
            "INSERT INTO learning_progress
             (id, lesson_id, status, started_at, completed_at)
             VALUES (?1, ?2, 'completed', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                     strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
             ON CONFLICT(lesson_id) DO UPDATE SET
               status = 'completed',
               started_at = COALESCE(learning_progress.started_at, excluded.started_at),
               completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
               updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![progress_id, lesson_id],
        )?;
        self.record_activity(lesson_id, "completed", None)?;
        self.get_for_lesson(lesson_id)?.ok_or_else(|| {
            DatabaseError::InvalidData("Progress could not be loaded after completion".into())
        })
    }

    pub fn most_recent_incomplete_lesson(&self) -> Result<Option<String>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT lesson_id FROM learning_progress
                 WHERE status = 'in_progress'
                 ORDER BY updated_at DESC, lesson_id
                 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn course_completion(&self, course_id: &str) -> Result<(u64, u64), DatabaseError> {
        self.connection
            .query_row(
                "SELECT COUNT(l.id),
                        SUM(CASE WHEN p.status = 'completed' THEN 1 ELSE 0 END)
                 FROM lessons l
                 JOIN chapters ch ON ch.id = l.chapter_id
                 JOIN modules m ON m.id = ch.module_id
                 LEFT JOIN learning_progress p ON p.lesson_id = l.id
                 WHERE m.course_id = ?1",
                [course_id],
                |row| {
                    let total: i64 = row.get(0)?;
                    let completed: Option<i64> = row.get(1)?;
                    Ok((total.max(0) as u64, completed.unwrap_or(0).max(0) as u64))
                },
            )
            .map_err(DatabaseError::from)
    }

    fn record_activity(
        &self,
        lesson_id: &str,
        event_type: &str,
        section_position: Option<i64>,
    ) -> Result<(), DatabaseError> {
        let id = activity_id();
        self.connection.execute(
            "INSERT INTO learning_activity (id, lesson_id, event_type, section_position)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, lesson_id, event_type, section_position],
        )?;
        Ok(())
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
        last_section_position: row.get(8)?,
    })
}

fn activity_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_ACTIVITY_ID.fetch_add(1, Ordering::Relaxed);
    format!("activity-{}-{timestamp}-{sequence}", std::process::id())
}
