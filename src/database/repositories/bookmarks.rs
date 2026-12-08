use super::{DatabaseError, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub id: String,
    pub lesson_id: String,
    pub section_id: Option<String>,
    pub title: String,
    pub created_at: String,
}

pub struct BookmarksRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> BookmarksRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, bookmark: &Bookmark) -> Result<(), DatabaseError> {
        validate_required(&bookmark.id, "Bookmark ID")?;
        validate_required(&bookmark.lesson_id, "Lesson ID")?;
        self.connection.execute(
            "INSERT INTO lesson_bookmarks (id, lesson_id, section_id, title)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                bookmark.id,
                bookmark.lesson_id,
                bookmark.section_id,
                bookmark.title
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Bookmark>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, section_id, title, created_at
                 FROM lesson_bookmarks WHERE id = ?1",
                [id],
                row_to_bookmark,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_lesson(&self, lesson_id: &str) -> Result<Vec<Bookmark>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, lesson_id, section_id, title, created_at FROM lesson_bookmarks
             WHERE lesson_id = ?1 ORDER BY created_at, id",
        )?;
        let rows = statement.query_map([lesson_id], row_to_bookmark)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM lesson_bookmarks WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_bookmark(row: &rusqlite::Row<'_>) -> rusqlite::Result<Bookmark> {
    Ok(Bookmark {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        section_id: row.get(2)?,
        title: row.get(3)?,
        created_at: row.get(4)?,
    })
}
