use super::{DatabaseError, validate_position, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lesson {
    pub id: String,
    pub chapter_id: String,
    pub title: String,
    pub content: String,
    pub objectives: Vec<String>,
    pub estimated_minutes: i64,
    pub position: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl Lesson {
    pub fn new(
        id: impl Into<String>,
        chapter_id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            chapter_id: chapter_id.into(),
            title: title.into(),
            content: String::new(),
            objectives: Vec::new(),
            estimated_minutes: 0,
            position: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Lesson ID")?;
        validate_required(&self.chapter_id, "Chapter ID")?;
        validate_required(&self.title, "Lesson title")?;
        if self.estimated_minutes < 0 {
            return Err(DatabaseError::InvalidData(
                "Estimated minutes cannot be negative".into(),
            ));
        }
        validate_position(self.position)
    }
}

pub struct LessonsRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> LessonsRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, lesson: &Lesson) -> Result<(), DatabaseError> {
        lesson.validate()?;
        let objectives = serde_json::to_string(&lesson.objectives)?;
        self.connection.execute(
            "INSERT INTO lessons \
             (id, chapter_id, title, content, objectives, estimated_minutes, position) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                lesson.id,
                lesson.chapter_id,
                lesson.title,
                lesson.content,
                objectives,
                lesson.estimated_minutes,
                lesson.position
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Lesson>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, chapter_id, title, content, objectives, estimated_minutes, \
                 position, created_at, updated_at FROM lessons WHERE id = ?1",
                [id],
                row_to_lesson,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_chapter(&self, chapter_id: &str) -> Result<Vec<Lesson>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, chapter_id, title, content, objectives, estimated_minutes, \
             position, created_at, updated_at FROM lessons WHERE chapter_id = ?1 \
             ORDER BY position, id",
        )?;
        let rows = statement.query_map([chapter_id], row_to_lesson)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, lesson: &Lesson) -> Result<bool, DatabaseError> {
        lesson.validate()?;
        let objectives = serde_json::to_string(&lesson.objectives)?;
        let changed = self.connection.execute(
            "UPDATE lessons SET chapter_id = ?2, title = ?3, content = ?4, objectives = ?5, \
             estimated_minutes = ?6, position = ?7, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![
                lesson.id,
                lesson.chapter_id,
                lesson.title,
                lesson.content,
                objectives,
                lesson.estimated_minutes,
                lesson.position
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM lessons WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_lesson(row: &rusqlite::Row<'_>) -> rusqlite::Result<Lesson> {
    let objectives: String = row.get(4)?;
    let objectives = serde_json::from_str(&objectives).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(Lesson {
        id: row.get(0)?,
        chapter_id: row.get(1)?,
        title: row.get(2)?,
        content: row.get(3)?,
        objectives,
        estimated_minutes: row.get(5)?,
        position: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}
