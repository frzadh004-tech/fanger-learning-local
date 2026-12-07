use super::{DatabaseError, validate_position, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chapter {
    pub id: String,
    pub module_id: String,
    pub title: String,
    pub description: String,
    pub position: i64,
}

impl Chapter {
    pub fn new(
        id: impl Into<String>,
        module_id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            module_id: module_id.into(),
            title: title.into(),
            description: String::new(),
            position: 0,
        }
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Chapter ID")?;
        validate_required(&self.module_id, "Module ID")?;
        validate_required(&self.title, "Chapter title")?;
        validate_position(self.position)
    }
}

pub struct ChaptersRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> ChaptersRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, chapter: &Chapter) -> Result<(), DatabaseError> {
        chapter.validate()?;
        self.connection.execute(
            "INSERT INTO chapters (id, module_id, title, description, position) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                chapter.id,
                chapter.module_id,
                chapter.title,
                chapter.description,
                chapter.position
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Chapter>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, module_id, title, description, position FROM chapters WHERE id = ?1",
                [id],
                row_to_chapter,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_module(&self, module_id: &str) -> Result<Vec<Chapter>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, module_id, title, description, position FROM chapters \
             WHERE module_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map([module_id], row_to_chapter)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, chapter: &Chapter) -> Result<bool, DatabaseError> {
        chapter.validate()?;
        let changed = self.connection.execute(
            "UPDATE chapters SET module_id = ?2, title = ?3, description = ?4, position = ?5 \
             WHERE id = ?1",
            params![
                chapter.id,
                chapter.module_id,
                chapter.title,
                chapter.description,
                chapter.position
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM chapters WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_chapter(row: &rusqlite::Row<'_>) -> rusqlite::Result<Chapter> {
    Ok(Chapter {
        id: row.get(0)?,
        module_id: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        position: row.get(4)?,
    })
}
