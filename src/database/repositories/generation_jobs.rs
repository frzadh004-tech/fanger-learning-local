use super::{DatabaseError, validate_required};
use crate::generation::{
    GenerationCheckpoint, GenerationJob, GenerationJobStatus, GenerationJobType, GenerationStage,
};
use rusqlite::{Connection, OptionalExtension, params};

pub struct GenerationJobsRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> GenerationJobsRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create_lesson_content(
        &self,
        id: &str,
        lesson_id: &str,
        request_json: &str,
    ) -> Result<GenerationJob, DatabaseError> {
        validate_required(id, "Generation job ID")?;
        validate_required(lesson_id, "Lesson ID")?;
        validate_json(request_json, 65_536, "Generation request")?;
        let active_jobs: i64 = self.connection.query_row(
            "SELECT count(*) FROM generation_jobs WHERE status IN ('queued', 'running', 'retrying')",
            [],
            |row| row.get(0),
        )?;
        if active_jobs != 0 {
            return Err(DatabaseError::InvalidData(
                "Another generation job is already active".into(),
            ));
        }
        self.connection.execute(
            "INSERT INTO generation_jobs
             (id, lesson_id, job_type, current_stage, status, request_json)
             VALUES (?1, ?2, 'lesson_content', 'lesson_content_generation', 'queued', ?3)",
            params![id, lesson_id, request_json],
        )?;
        self.get(id)?.ok_or_else(|| {
            DatabaseError::InvalidData("Generation job disappeared after creation".into())
        })
    }

    pub fn get(&self, id: &str) -> Result<Option<GenerationJob>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, course_id, lesson_id, job_type, current_stage, status, progress,
                        total_items, current_item, request_json, last_error, retry_count,
                        cancel_requested, created_at, updated_at, completed_at
                 FROM generation_jobs WHERE id = ?1",
                [id],
                row_to_job,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn latest_for_lesson(
        &self,
        lesson_id: &str,
    ) -> Result<Option<GenerationJob>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, course_id, lesson_id, job_type, current_stage, status, progress,
                        total_items, current_item, request_json, last_error, retry_count,
                        cancel_requested, created_at, updated_at, completed_at
                 FROM generation_jobs WHERE lesson_id = ?1
                 ORDER BY updated_at DESC, id DESC LIMIT 1",
                [lesson_id],
                row_to_job,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_resumable(&self) -> Result<Vec<GenerationJob>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, course_id, lesson_id, job_type, current_stage, status, progress,
                    total_items, current_item, request_json, last_error, retry_count,
                    cancel_requested, created_at, updated_at, completed_at
             FROM generation_jobs
             WHERE status IN ('queued', 'paused', 'retrying', 'failed')
             ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = statement.query_map([], row_to_job)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn recover_interrupted(&self) -> Result<usize, DatabaseError> {
        self.connection
            .execute(
                "UPDATE generation_jobs SET status = CASE
                     WHEN cancel_requested = 1 THEN 'cancelled' ELSE 'paused' END,
                 last_error = CASE
                     WHEN cancel_requested = 1 THEN NULL
                     ELSE 'Generation was interrupted by application shutdown'
                 END,
                 completed_at = CASE
                     WHEN cancel_requested = 1 THEN strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                     ELSE completed_at END,
                 cancel_requested = 0,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE status = 'running'",
                [],
            )
            .map_err(DatabaseError::from)
    }

    pub fn start(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET status = 'running', last_error = NULL,
             cancel_requested = 0,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status IN ('queued', 'paused', 'retrying')
               AND cancel_requested = 0
               AND NOT EXISTS (
                   SELECT 1 FROM generation_jobs active
                   WHERE active.id != ?1 AND active.status IN ('queued', 'running', 'retrying')
               )",
            [id],
        )? != 0)
    }

    pub fn retry(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET status = 'retrying', retry_count = retry_count + 1,
             last_error = NULL, cancel_requested = 0,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status = 'failed'
               AND NOT EXISTS (
                   SELECT 1 FROM generation_jobs active
                   WHERE active.id != ?1 AND active.status IN ('queued', 'running', 'retrying')
               )",
            [id],
        )? != 0)
    }

    pub fn set_progress(
        &self,
        id: &str,
        stage: GenerationStage,
        progress: u32,
        total_items: u32,
        current_item: &str,
    ) -> Result<bool, DatabaseError> {
        if total_items > 0 && progress > total_items {
            return Err(DatabaseError::InvalidData(
                "Generation progress cannot exceed total items".into(),
            ));
        }
        if current_item.chars().count() > 500 {
            return Err(DatabaseError::InvalidData(
                "Generation current-item label is too long".into(),
            ));
        }
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET current_stage = ?2, progress = ?3, total_items = ?4,
             current_item = ?5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status = 'running' AND cancel_requested = 0",
            params![id, stage.as_str(), progress, total_items, current_item],
        )? != 0)
    }

    pub fn checkpoint(
        &self,
        id: &str,
        stage: GenerationStage,
        item_key: &str,
        payload_json: &str,
    ) -> Result<GenerationCheckpoint, DatabaseError> {
        validate_required(item_key, "Checkpoint item key")?;
        validate_json(payload_json, 262_144, "Checkpoint payload")?;
        self.connection.execute(
            "INSERT INTO generation_checkpoints (job_id, stage, item_key, payload_json)
             SELECT ?1, ?2, ?3, ?4
             WHERE EXISTS (
                 SELECT 1 FROM generation_jobs WHERE id = ?1 AND status = 'running'
             )
             ON CONFLICT(job_id, stage, item_key) DO NOTHING",
            params![id, stage.as_str(), item_key, payload_json],
        )?;
        let checkpoint = self.get_checkpoint(id, stage, item_key)?.ok_or_else(|| {
            DatabaseError::InvalidData(
                "Generation checkpoint was not saved because the job is not running".into(),
            )
        })?;
        if checkpoint.payload_json != payload_json {
            return Err(DatabaseError::InvalidData(
                "A checkpoint already exists with different content; saved output was preserved"
                    .into(),
            ));
        }
        Ok(checkpoint)
    }

    pub fn get_checkpoint(
        &self,
        id: &str,
        stage: GenerationStage,
        item_key: &str,
    ) -> Result<Option<GenerationCheckpoint>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT job_id, stage, item_key, payload_json, persisted, created_at
                 FROM generation_checkpoints WHERE job_id = ?1 AND stage = ?2 AND item_key = ?3",
                params![id, stage.as_str(), item_key],
                row_to_checkpoint,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn mark_checkpoint_persisted(
        &self,
        id: &str,
        stage: GenerationStage,
        item_key: &str,
    ) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE generation_checkpoints SET persisted = 1
             WHERE job_id = ?1 AND stage = ?2 AND item_key = ?3",
            params![id, stage.as_str(), item_key],
        )? != 0)
    }

    pub fn fail(&self, id: &str, error: &str) -> Result<bool, DatabaseError> {
        validate_required(error, "Generation error")?;
        if error.chars().count() > 4_000 {
            return Err(DatabaseError::InvalidData(
                "Generation error detail exceeds 4000 characters".into(),
            ));
        }
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET status = 'failed', last_error = ?2,
             cancel_requested = 0,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status IN ('running', 'retrying')",
            params![id, error],
        )? != 0)
    }

    pub fn request_cancel(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET cancel_requested = 1,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status IN ('queued', 'running', 'retrying')",
            [id],
        )? != 0)
    }

    pub fn cancel(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET status = 'cancelled', cancel_requested = 0,
             last_error = NULL,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status IN ('queued', 'running', 'retrying', 'paused')",
            [id],
        )? != 0)
    }

    pub fn complete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE generation_jobs SET status = 'completed', current_stage = 'finalization',
             current_item = '', progress = total_items, cancel_requested = 0,
             last_error = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status = 'running' AND cancel_requested = 0
               AND (
                   (job_type = 'lesson_content' AND EXISTS (
                       SELECT 1 FROM generation_checkpoints c
                       WHERE c.job_id = generation_jobs.id
                         AND c.stage = 'lesson_content_generation' AND c.persisted = 1
                   ))
                   OR
                   (job_type = 'course_blueprint' AND EXISTS (
                       SELECT 1 FROM generation_checkpoints c
                       WHERE c.job_id = generation_jobs.id
                         AND c.stage = 'course_blueprint' AND c.persisted = 1
                   ))
               )",
            [id],
        )? != 0)
    }
}

fn validate_json(value: &str, max_bytes: usize, field: &str) -> Result<(), DatabaseError> {
    if value.len() > max_bytes {
        return Err(DatabaseError::InvalidData(format!(
            "{field} exceeds the {max_bytes}-byte limit"
        )));
    }
    serde_json::from_str::<serde_json::Value>(value).map_err(|error| {
        DatabaseError::InvalidData(format!("{field} is not valid JSON: {error}"))
    })?;
    Ok(())
}

fn row_to_job(row: &rusqlite::Row<'_>) -> rusqlite::Result<GenerationJob> {
    let job_type: String = row.get(3)?;
    let stage: String = row.get(4)?;
    let status: String = row.get(5)?;
    Ok(GenerationJob {
        id: row.get(0)?,
        course_id: row.get(1)?,
        lesson_id: row.get(2)?,
        job_type: parse_sql_enum(3, &job_type, GenerationJobType::parse)?,
        stage: parse_sql_enum(4, &stage, GenerationStage::parse)?,
        status: parse_sql_enum(5, &status, GenerationJobStatus::parse)?,
        progress: row.get(6)?,
        total_items: row.get(7)?,
        current_item: row.get(8)?,
        request_json: row.get(9)?,
        last_error: row.get(10)?,
        retry_count: row.get(11)?,
        cancel_requested: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        completed_at: row.get(15)?,
    })
}

fn row_to_checkpoint(row: &rusqlite::Row<'_>) -> rusqlite::Result<GenerationCheckpoint> {
    let stage: String = row.get(1)?;
    Ok(GenerationCheckpoint {
        job_id: row.get(0)?,
        stage: parse_sql_enum(1, &stage, GenerationStage::parse)?,
        item_key: row.get(2)?,
        payload_json: row.get(3)?,
        persisted: row.get(4)?,
        created_at: row.get(5)?,
    })
}

fn parse_sql_enum<T>(
    column: usize,
    value: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    parse(value).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            format!("Unknown stored enum value: {value}").into(),
        )
    })
}
