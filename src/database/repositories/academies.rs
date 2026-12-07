use super::{DatabaseError, validate_required};
use rusqlite::{Connection, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Academy {
    pub id: String,
    pub code: String,
    pub title: String,
    pub description: String,
    pub created_at: String,
    pub updated_at: String,
}

impl Academy {
    pub fn new(
        id: impl Into<String>,
        code: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            code: code.into(),
            title: title.into(),
            description: description.into(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }
}

pub struct AcademiesRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> AcademiesRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, academy: &Academy) -> Result<(), DatabaseError> {
        validate_required(&academy.id, "Academy ID")?;
        validate_required(&academy.code, "Academy code")?;
        validate_required(&academy.title, "Academy title")?;
        self.connection.execute(
            "INSERT INTO academies (id, code, title, description) VALUES (?1, ?2, ?3, ?4)",
            params![academy.id, academy.code, academy.title, academy.description],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Academy>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, code, title, description, created_at, updated_at \
                 FROM academies WHERE id = ?1",
                [id],
                |row| {
                    Ok(Academy {
                        id: row.get(0)?,
                        code: row.get(1)?,
                        title: row.get(2)?,
                        description: row.get(3)?,
                        created_at: row.get(4)?,
                        updated_at: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list(&self) -> Result<Vec<Academy>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, code, title, description, created_at, updated_at \
             FROM academies ORDER BY title, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Academy {
                id: row.get(0)?,
                code: row.get(1)?,
                title: row.get(2)?,
                description: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, academy: &Academy) -> Result<bool, DatabaseError> {
        validate_required(&academy.id, "Academy ID")?;
        validate_required(&academy.code, "Academy code")?;
        validate_required(&academy.title, "Academy title")?;
        let changed = self.connection.execute(
            "UPDATE academies SET code = ?2, title = ?3, description = ?4, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![academy.id, academy.code, academy.title, academy.description],
        )?;
        Ok(changed != 0)
    }

    pub fn has_learning_records(&self, id: &str) -> Result<bool, DatabaseError> {
        self.connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1
                    FROM courses c
                    JOIN modules m ON m.course_id = c.id
                    JOIN chapters ch ON ch.module_id = m.id
                    JOIN lessons l ON l.chapter_id = ch.id
                    WHERE c.academy_id = ?1
                      AND (
                        EXISTS (SELECT 1 FROM learning_progress p WHERE p.lesson_id = l.id)
                        OR EXISTS (SELECT 1 FROM notes n WHERE n.lesson_id = l.id)
                        OR EXISTS (SELECT 1 FROM assessment_attempts a WHERE a.lesson_id = l.id)
                        OR EXISTS (SELECT 1 FROM review_items r WHERE r.lesson_id = l.id)
                      )
                )",
                [id],
                |row| row.get(0),
            )
            .map_err(DatabaseError::from)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "DELETE FROM academies
                 WHERE id = ?1
                   AND NOT EXISTS (
                    SELECT 1
                    FROM courses c
                    JOIN modules m ON m.course_id = c.id
                    JOIN chapters ch ON ch.module_id = m.id
                    JOIN lessons l ON l.chapter_id = ch.id
                    WHERE c.academy_id = academies.id
                      AND (
                        EXISTS (SELECT 1 FROM learning_progress p WHERE p.lesson_id = l.id)
                        OR EXISTS (SELECT 1 FROM notes n WHERE n.lesson_id = l.id)
                        OR EXISTS (SELECT 1 FROM assessment_attempts a WHERE a.lesson_id = l.id)
                        OR EXISTS (SELECT 1 FROM review_items r WHERE r.lesson_id = l.id)
                      )
                   )",
            [id],
        )? != 0)
    }
}

use rusqlite::OptionalExtension;
