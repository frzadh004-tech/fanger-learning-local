mod academies;
mod assessments;
mod bookmarks;
mod chapters;
mod courses;
mod dashboard;
mod generation_jobs;
mod learning_outcomes;
mod learning_progress;
mod learning_sessions;
mod lesson_sections;
mod lessons;
mod modules;
mod notes;
mod reviews;
mod search;

pub use academies::{AcademiesRepository, Academy};
pub use assessments::{
    Assessment, AssessmentEvaluation, AssessmentQuestion, AssessmentScope, AssessmentSubmission,
    AssessmentsRepository, EvaluationConfidence, EvaluationOutcome, EvaluationType, GradeResult,
    QuestionType,
};
pub use bookmarks::{Bookmark, BookmarksRepository};
pub use chapters::{Chapter, ChaptersRepository};
pub use courses::{Course, CoursesRepository};
pub use dashboard::{ActiveCourse, DashboardRepository, DashboardSummary, RecentLesson};
pub use generation_jobs::GenerationJobsRepository;
pub use learning_outcomes::{CourseLearningProfile, LearningOutcome, LearningOutcomesRepository};
pub use learning_progress::{LearningProgress, LearningProgressRepository, ProgressStatus};
pub use learning_sessions::{
    LearningSession, LearningSessionStatus, LearningSessionsRepository, TeachingStage,
};
pub use lesson_sections::{
    LessonSection, LessonSectionDraft, LessonSectionType, LessonSectionsRepository,
};
pub use lessons::{Lesson, LessonsRepository};
pub use modules::{LearningModule, ModulesRepository};
pub use notes::{Note, NotesRepository};
pub use reviews::{ReviewItem, ReviewsRepository};
pub use search::{SearchRepository, SearchResult};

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

    pub fn learning_sessions(&self) -> LearningSessionsRepository<'_> {
        LearningSessionsRepository::new(self.connection)
    }

    pub fn generation_jobs(&self) -> GenerationJobsRepository<'_> {
        GenerationJobsRepository::new(self.connection)
    }

    pub fn learning_outcomes(&self) -> LearningOutcomesRepository<'_> {
        LearningOutcomesRepository::new(self.connection)
    }

    pub fn progress(&self) -> LearningProgressRepository<'_> {
        LearningProgressRepository::new(self.connection)
    }

    pub fn notes(&self) -> NotesRepository<'_> {
        NotesRepository::new(self.connection)
    }

    pub fn lesson_sections(&self) -> LessonSectionsRepository<'_> {
        LessonSectionsRepository::new(self.connection)
    }

    pub fn bookmarks(&self) -> BookmarksRepository<'_> {
        BookmarksRepository::new(self.connection)
    }

    pub fn assessments(&self) -> AssessmentsRepository<'_> {
        AssessmentsRepository::new(self.connection)
    }

    pub fn reviews(&self) -> ReviewsRepository<'_> {
        ReviewsRepository::new(self.connection)
    }

    pub fn search(&self) -> SearchRepository<'_> {
        SearchRepository::new(self.connection)
    }

    pub fn dashboard(&self) -> DashboardRepository<'_> {
        DashboardRepository::new(self.connection)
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
