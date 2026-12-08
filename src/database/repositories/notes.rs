use super::{DatabaseError, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub lesson_id: String,
    pub title: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

impl Note {
    pub fn new(
        id: impl Into<String>,
        lesson_id: impl Into<String>,
        title: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            lesson_id: lesson_id.into(),
            title: title.into(),
            content: content.into(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Note ID")?;
        validate_required(&self.lesson_id, "Lesson ID")?;
        validate_required(&self.title, "Note title")
    }
}

pub struct NotesRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> NotesRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, note: &Note) -> Result<(), DatabaseError> {
        note.validate()?;
        self.connection.execute(
            "INSERT INTO notes (id, lesson_id, title, content) VALUES (?1, ?2, ?3, ?4)",
            params![note.id, note.lesson_id, note.title, note.content],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Note>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, title, content, created_at, updated_at \
                 FROM notes WHERE id = ?1",
                [id],
                row_to_note,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_lesson(&self, lesson_id: &str) -> Result<Vec<Note>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, lesson_id, title, content, created_at, updated_at FROM notes \
             WHERE lesson_id = ?1 ORDER BY updated_at DESC, id",
        )?;
        let rows = statement.query_map([lesson_id], row_to_note)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<Note>, DatabaseError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.connection.prepare(
            "SELECT id, lesson_id, title, content, created_at, updated_at
             FROM notes ORDER BY updated_at DESC, id LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], row_to_note)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, note: &Note) -> Result<bool, DatabaseError> {
        note.validate()?;
        let changed = self.connection.execute(
            "UPDATE notes SET lesson_id = ?2, title = ?3, content = ?4, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![note.id, note.lesson_id, note.title, note.content],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM notes WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        title: row.get(2)?,
        content: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}
