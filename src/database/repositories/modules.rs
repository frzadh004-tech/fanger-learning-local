use super::{DatabaseError, validate_position, validate_required};
use rusqlite::{Connection, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearningModule {
    pub id: String,
    pub course_id: String,
    pub title: String,
    pub description: String,
    pub position: i64,
}

impl LearningModule {
    pub fn new(
        id: impl Into<String>,
        course_id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            course_id: course_id.into(),
            title: title.into(),
            description: String::new(),
            position: 0,
        }
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Module ID")?;
        validate_required(&self.course_id, "Course ID")?;
        validate_required(&self.title, "Module title")?;
        validate_position(self.position)
    }
}

pub struct ModulesRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> ModulesRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, module: &LearningModule) -> Result<(), DatabaseError> {
        module.validate()?;
        self.connection.execute(
            "INSERT INTO modules (id, course_id, title, description, position) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                module.id,
                module.course_id,
                module.title,
                module.description,
                module.position
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<LearningModule>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, course_id, title, description, position FROM modules WHERE id = ?1",
                [id],
                row_to_module,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_course(&self, course_id: &str) -> Result<Vec<LearningModule>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, course_id, title, description, position FROM modules \
             WHERE course_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map([course_id], row_to_module)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, module: &LearningModule) -> Result<bool, DatabaseError> {
        module.validate()?;
        let changed = self.connection.execute(
            "UPDATE modules SET course_id = ?2, title = ?3, description = ?4, position = ?5 \
             WHERE id = ?1",
            params![
                module.id,
                module.course_id,
                module.title,
                module.description,
                module.position
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM modules WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_module(row: &rusqlite::Row<'_>) -> rusqlite::Result<LearningModule> {
    Ok(LearningModule {
        id: row.get(0)?,
        course_id: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        position: row.get(4)?,
    })
}

use rusqlite::OptionalExtension;
