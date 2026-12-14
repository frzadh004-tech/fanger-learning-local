use super::{DatabaseError, migrations};
use rusqlite::Connection;
use std::{path::Path, path::PathBuf, time::Duration};

pub struct Database {
    pub(super) connection: Connection,
}

impl Database {
    pub fn open_default() -> Result<Self, DatabaseError> {
        let path = default_database_path()?;
        if let Some(parent) = path.parent() {
            ensure_private_data_directory(parent)?;
        }
        Self::open(path)
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, DatabaseError> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut connection = Connection::open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        connection.busy_timeout(Duration::from_secs(5))?;

        let current_version: u32 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if current_version > migrations::CURRENT_VERSION {
            return Err(DatabaseError::UnsupportedSchemaVersion {
                found: current_version,
                supported: migrations::CURRENT_VERSION,
            });
        }

        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        migrations::migrate(&mut connection, current_version)?;

        Ok(Self { connection })
    }

    pub fn schema_version(&self) -> Result<u32, DatabaseError> {
        self.connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(DatabaseError::from)
    }

    pub fn foreign_keys_enabled(&self) -> Result<bool, DatabaseError> {
        self.connection
            .pragma_query_value(None, "foreign_keys", |row| row.get::<_, u32>(0))
            .map(|enabled| enabled != 0)
            .map_err(DatabaseError::from)
    }

    pub fn academies(&self) -> super::repositories::AcademiesRepository<'_> {
        super::repositories::AcademiesRepository::new(&self.connection)
    }

    pub fn repositories(&self) -> super::repositories::Repositories<'_> {
        super::repositories::Repositories::new(&self.connection)
    }

    pub fn courses(&self) -> super::repositories::CoursesRepository<'_> {
        super::repositories::CoursesRepository::new(&self.connection)
    }

    pub fn modules(&self) -> super::repositories::ModulesRepository<'_> {
        super::repositories::ModulesRepository::new(&self.connection)
    }

    pub fn chapters(&self) -> super::repositories::ChaptersRepository<'_> {
        super::repositories::ChaptersRepository::new(&self.connection)
    }

    pub fn lessons(&self) -> super::repositories::LessonsRepository<'_> {
        super::repositories::LessonsRepository::new(&self.connection)
    }

    pub fn learning_sessions(&self) -> super::repositories::LearningSessionsRepository<'_> {
        super::repositories::LearningSessionsRepository::new(&self.connection)
    }

    pub fn generation_jobs(&self) -> super::repositories::GenerationJobsRepository<'_> {
        super::repositories::GenerationJobsRepository::new(&self.connection)
    }

    pub fn learning_outcomes(&self) -> super::repositories::LearningOutcomesRepository<'_> {
        super::repositories::LearningOutcomesRepository::new(&self.connection)
    }

    pub fn progress(&self) -> super::repositories::LearningProgressRepository<'_> {
        super::repositories::LearningProgressRepository::new(&self.connection)
    }

    pub fn notes(&self) -> super::repositories::NotesRepository<'_> {
        super::repositories::NotesRepository::new(&self.connection)
    }

    pub fn lesson_sections(&self) -> super::repositories::LessonSectionsRepository<'_> {
        super::repositories::LessonSectionsRepository::new(&self.connection)
    }

    pub fn bookmarks(&self) -> super::repositories::BookmarksRepository<'_> {
        super::repositories::BookmarksRepository::new(&self.connection)
    }

    pub fn assessments(&self) -> super::repositories::AssessmentsRepository<'_> {
        super::repositories::AssessmentsRepository::new(&self.connection)
    }

    pub fn reviews(&self) -> super::repositories::ReviewsRepository<'_> {
        super::repositories::ReviewsRepository::new(&self.connection)
    }

    pub fn search(&self) -> super::repositories::SearchRepository<'_> {
        super::repositories::SearchRepository::new(&self.connection)
    }

    pub fn dashboard(&self) -> super::repositories::DashboardRepository<'_> {
        super::repositories::DashboardRepository::new(&self.connection)
    }

    pub fn transaction<T>(
        &mut self,
        operation: impl FnOnce(&super::repositories::Repositories<'_>) -> Result<T, DatabaseError>,
    ) -> Result<T, DatabaseError> {
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let repositories = super::repositories::Repositories::new(&transaction);
        let result = operation(&repositories)?;
        transaction.commit()?;
        Ok(result)
    }

    pub fn table_exists(&self, table: &str) -> Result<bool, DatabaseError> {
        self.connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [table],
                |row| row.get(0),
            )
            .map_err(DatabaseError::from)
    }
}

pub(super) fn ensure_private_data_directory(path: &Path) -> Result<(), DatabaseError> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.file_type().is_dir() {
            return Err(DatabaseError::InvalidData(
                "Application data path must be a real directory".into(),
            ));
        }
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    {
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.file_type().is_dir() {
            return Err(DatabaseError::InvalidData(
                "Application data path must be a real directory".into(),
            ));
        }
    }
    Ok(())
}

pub fn default_database_path() -> Result<PathBuf, DatabaseError> {
    let data_dir = dirs::data_local_dir().ok_or_else(|| {
        DatabaseError::InvalidData("Could not resolve local data directory".into())
    })?;
    Ok(data_dir.join("fanger-academy").join("academy.db"))
}
