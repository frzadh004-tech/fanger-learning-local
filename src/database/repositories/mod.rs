mod academies;
mod chapters;
mod courses;
mod learning_progress;
mod lessons;
mod modules;
mod notes;

pub use academies::{AcademiesRepository, Academy};
pub use chapters::{Chapter, ChaptersRepository};
pub use courses::{Course, CoursesRepository};
pub use learning_progress::{LearningProgress, LearningProgressRepository, ProgressStatus};
pub use lessons::{Lesson, LessonsRepository};
pub use modules::{LearningModule, ModulesRepository};
pub use notes::{Note, NotesRepository};

use super::DatabaseError;
use rusqlite::Connection;

pub struct Repositories<'connection> {
    connection: &'connection Connection,
}

impl<'connection> Repositories<'connection> {
    pub(super) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn academies(&self) -> AcademiesRepository<'_> {
        AcademiesRepository::new(self.connection)
    }

    pub fn courses(&self) -> CoursesRepository<'_> {
        CoursesRepository::new(self.connection)
    }

    pub fn modules(&self) -> ModulesRepository<'_> {
        ModulesRepository::new(self.connection)
    }

    pub fn chapters(&self) -> ChaptersRepository<'_> {
        ChaptersRepository::new(self.connection)
    }

    pub fn lessons(&self) -> LessonsRepository<'_> {
        LessonsRepository::new(self.connection)
    }

    pub fn progress(&self) -> LearningProgressRepository<'_> {
        LearningProgressRepository::new(self.connection)
    }

    pub fn notes(&self) -> NotesRepository<'_> {
        NotesRepository::new(self.connection)
    }
}

fn validate_required(value: &str, field: &str) -> Result<(), DatabaseError> {
    if value.trim().is_empty() {
        return Err(DatabaseError::InvalidData(format!(
            "{field} cannot be empty"
        )));
    }
    Ok(())
}

fn validate_position(position: i64) -> Result<(), DatabaseError> {
    if position < 0 {
        return Err(DatabaseError::InvalidData(
            "Position cannot be negative".into(),
        ));
    }
    Ok(())
}
