use super::{DatabaseError, validate_required};
use chrono::{Duration, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_REVIEW_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq)]
pub struct ReviewItem {
    pub id: String,
    pub lesson_id: String,
    pub concept: String,
    pub source_type: String,
    pub source_id: String,
    pub ease_factor: f64,
    pub interval_days: i64,
    pub repetitions: i64,
    pub due_at: String,
    pub last_quality: Option<i64>,
    pub updated_at: String,
}

pub struct ReviewsRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> ReviewsRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create_for_lesson(
        &self,
        id: &str,
        lesson_id: &str,
        concept: &str,
    ) -> Result<(), DatabaseError> {
        validate_required(id, "Review ID")?;
        validate_required(lesson_id, "Lesson ID")?;
        validate_required(concept, "Review concept")?;
        self.connection.execute(
            "INSERT INTO review_items
             (id, lesson_id, concept, source_type, source_id, due_at)
             VALUES (?1, ?2, ?3, 'lesson', ?2,
                     strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
            params![id, lesson_id, concept.trim()],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<ReviewItem>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, concept, source_type, source_id, ease_factor,
                        interval_days, repetitions, due_at, last_quality, updated_at
                 FROM review_items WHERE id = ?1",
                [id],
                row_to_review_item,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn get_for_lesson(&self, lesson_id: &str) -> Result<Option<ReviewItem>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, concept, source_type, source_id, ease_factor,
                        interval_days, repetitions, due_at, last_quality, updated_at
                 FROM review_items WHERE lesson_id = ?1",
                [lesson_id],
                row_to_review_item,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn due(&self, limit: usize) -> Result<Vec<ReviewItem>, DatabaseError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.connection.prepare(
            "SELECT id, lesson_id, concept, source_type, source_id, ease_factor,
                    interval_days, repetitions, due_at, last_quality, updated_at
             FROM review_items
             WHERE due_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             ORDER BY due_at, id LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], row_to_review_item)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn record_quality(&self, id: &str, quality: i64) -> Result<ReviewItem, DatabaseError> {
        if !(0..=5).contains(&quality) {
            return Err(DatabaseError::InvalidData(
                "Recall quality must be between 0 and 5".into(),
            ));
        }
        let mut item = self
            .get(id)?
            .ok_or_else(|| DatabaseError::InvalidData("Review item not found".into()))?;
        if quality < 3 {
            item.repetitions = 0;
            item.interval_days = 1;
        } else {
            item.interval_days = match item.repetitions {
                0 => 1,
                1 => 6,
                _ => (item.interval_days as f64 * item.ease_factor).round() as i64,
            }
            .max(1);
            item.repetitions += 1;
        }
        let quality_delta = 0.1 - (5 - quality) as f64 * (0.08 + (5 - quality) as f64 * 0.02);
        item.ease_factor = (item.ease_factor + quality_delta).max(1.3);
        item.last_quality = Some(quality);
        item.due_at = (Utc::now() + Duration::days(item.interval_days))
            .to_rfc3339_opts(SecondsFormat::Millis, true);

        self.connection.execute(
            "UPDATE review_items SET ease_factor = ?2, interval_days = ?3,
                    repetitions = ?4, due_at = ?5, last_quality = ?6,
                    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1",
            params![
                item.id,
                item.ease_factor,
                item.interval_days,
                item.repetitions,
                item.due_at,
                quality
            ],
        )?;
        let history_id = next_id();
        self.connection.execute(
            "INSERT INTO review_history (id, review_item_id, quality, interval_days, due_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                history_id,
                item.id,
                quality,
                item.interval_days,
                item.due_at
            ],
        )?;
        self.get(id)?
            .ok_or_else(|| DatabaseError::InvalidData("Review item could not be reloaded".into()))
    }

    pub fn history(&self, id: &str) -> Result<Vec<(i64, String, i64, String)>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT quality, reviewed_at, interval_days, due_at
             FROM review_history WHERE review_item_id = ?1
             ORDER BY reviewed_at DESC, id",
        )?;
        let rows = statement.query_map([id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }
}

fn row_to_review_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReviewItem> {
    Ok(ReviewItem {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        concept: row.get(2)?,
        source_type: row.get(3)?,
        source_id: row.get(4)?,
        ease_factor: row.get(5)?,
        interval_days: row.get(6)?,
        repetitions: row.get(7)?,
        due_at: row.get(8)?,
        last_quality: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn next_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_REVIEW_ID.fetch_add(1, Ordering::Relaxed);
    format!("review-{timestamp}-{sequence}")
}
