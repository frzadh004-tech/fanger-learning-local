use super::{DatabaseError, validate_position, validate_required};
use rusqlite::{Connection, params};

#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    pub id: String,
    pub academy_id: String,
    pub title: String,
    pub description: String,
    pub difficulty: String,
    pub language: String,
    pub estimated_hours: f64,
    pub position: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl Course {
    pub fn new(
        id: impl Into<String>,
        academy_id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            academy_id: academy_id.into(),
            title: title.into(),
            description: String::new(),
            difficulty: "beginner".into(),
            language: "en".into(),
            estimated_hours: 0.0,
            position: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Course ID")?;
        validate_required(&self.academy_id, "Academy ID")?;
        validate_required(&self.title, "Course title")?;
        validate_required(&self.language, "Course language")?;
        if !matches!(
            self.difficulty.as_str(),
            "beginner" | "intermediate" | "advanced"
        ) {
            return Err(DatabaseError::InvalidData(
                "Course difficulty must be beginner, intermediate, or advanced".into(),
            ));
        }
        if !self.estimated_hours.is_finite() || self.estimated_hours < 0.0 {
            return Err(DatabaseError::InvalidData(
                "Estimated hours must be a finite non-negative number".into(),
            ));
        }
        validate_position(self.position)
    }
}

pub struct CoursesRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> CoursesRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, course: &Course) -> Result<(), DatabaseError> {
        course.validate()?;
        self.connection.execute(
            "INSERT INTO courses \
             (id, academy_id, title, description, difficulty, language, estimated_hours, position) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                course.id,
                course.academy_id,
                course.title,
                course.description,
                course.difficulty,
                course.language,
                course.estimated_hours,
                course.position
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Course>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, academy_id, title, description, difficulty, language, \
                 estimated_hours, position, created_at, updated_at FROM courses WHERE id = ?1",
                [id],
                row_to_course,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_academy(&self, academy_id: &str) -> Result<Vec<Course>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, academy_id, title, description, difficulty, language, \
             estimated_hours, position, created_at, updated_at FROM courses \
             WHERE academy_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map([academy_id], row_to_course)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, course: &Course) -> Result<bool, DatabaseError> {
        course.validate()?;
        let changed = self.connection.execute(
            "UPDATE courses SET academy_id = ?2, title = ?3, description = ?4, \
             difficulty = ?5, language = ?6, estimated_hours = ?7, position = ?8, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![
                course.id,
                course.academy_id,
                course.title,
                course.description,
                course.difficulty,
                course.language,
                course.estimated_hours,
                course.position
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        Ok(self
            .connection
            .execute("DELETE FROM courses WHERE id = ?1", [id])?
            != 0)
    }
}

fn row_to_course(row: &rusqlite::Row<'_>) -> rusqlite::Result<Course> {
    Ok(Course {
        id: row.get(0)?,
        academy_id: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        difficulty: row.get(4)?,
        language: row.get(5)?,
        estimated_hours: row.get(6)?,
        position: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

use rusqlite::OptionalExtension;
