mod connection;
mod error;
mod migrations;
pub mod repositories;

pub use connection::{Database, default_database_path};
pub use error::DatabaseError;

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::OptionalExtension;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_DATABASE_ID: AtomicU64 = AtomicU64::new(0);

    struct TemporaryDatabase {
        path: PathBuf,
    }

    impl TemporaryDatabase {
        fn new() -> Self {
            let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fanger-academy-database-test-{}-{id}.db",
                std::process::id()
            ));
            Self { path }
        }
    }

    impl Drop for TemporaryDatabase {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_file(self.path.with_extension("db-wal"));
            let _ = std::fs::remove_file(self.path.with_extension("db-shm"));
        }
    }

    #[test]
    fn creates_initial_schema_with_foreign_keys_and_version() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        assert_eq!(
            database.schema_version().unwrap(),
            migrations::CURRENT_VERSION
        );
        assert!(database.foreign_keys_enabled().unwrap());
        assert!(database.table_exists("academies").unwrap());
        assert!(database.table_exists("assessment_attempts").unwrap());
        assert!(database.table_exists("review_items").unwrap());
    }

    #[test]
    fn reopening_initialized_database_preserves_schema_and_data() {
        let temporary = TemporaryDatabase::new();
        {
            let database = Database::open(&temporary.path).unwrap();
            database
                .academies()
                .create(&repositories::Academy::new(
                    "academy-cse",
                    "CSE",
                    "Computer Science",
                    "Foundations and systems",
                ))
                .unwrap();
        }
        let database = Database::open(&temporary.path).unwrap();
        assert_eq!(
            database.schema_version().unwrap(),
            migrations::CURRENT_VERSION
        );
        assert_eq!(
            database
                .academies()
                .get("academy-cse")
                .unwrap()
                .unwrap()
                .title,
            "Computer Science"
        );
    }

    #[test]
    fn rejects_unsupported_future_schema_without_changing_version() {
        let temporary = TemporaryDatabase::new();
        {
            let connection = rusqlite::Connection::open(&temporary.path).unwrap();
            connection
                .pragma_update(None, "user_version", migrations::CURRENT_VERSION + 1)
                .unwrap();
        }
        let error = match Database::open(&temporary.path) {
            Ok(_) => panic!("future schema version should not open"),
            Err(error) => error,
        };
        assert!(matches!(
            error,
            DatabaseError::UnsupportedSchemaVersion { .. }
        ));
        let connection = rusqlite::Connection::open(&temporary.path).unwrap();
        let version: u32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, migrations::CURRENT_VERSION + 1);
    }

    #[test]
    fn repositories_reject_foreign_keys_and_unique_duplicates() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        let academy = repositories::Academy::new("a1", "CSE", "CS", "");
        database.academies().create(&academy).unwrap();
        assert!(
            database
                .academies()
                .create(&repositories::Academy::new("a2", "CSE", "Duplicate", ""))
                .is_err()
        );
        assert!(
            database
                .courses()
                .create(&repositories::Course::new("orphan", "missing", "Orphan"))
                .is_err()
        );
    }

    #[test]
    fn invalid_values_are_rejected_by_repository_and_schema() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        let error = database
            .academies()
            .create(&repositories::Academy::new(" ", "CSE", "Title", ""))
            .unwrap_err();
        assert!(matches!(error, DatabaseError::InvalidData(_)));

        database
            .academies()
            .create(&repositories::Academy::new("a", "CSE", "CS", ""))
            .unwrap();
        database
            .courses()
            .create(&repositories::Course::new("c", "a", "Rust"))
            .unwrap();
        database
            .modules()
            .create(&repositories::LearningModule::new("m", "c", "Basics"))
            .unwrap();
        database
            .chapters()
            .create(&repositories::Chapter::new("ch", "m", "Intro"))
            .unwrap();
        database
            .lessons()
            .create(&repositories::Lesson::new("l", "ch", "Start"))
            .unwrap();
        let mut invalid_progress = repositories::LearningProgress::new("invalid", "l");
        invalid_progress.mastery_score = Some(1.5);
        let error = database.progress().create(&invalid_progress);
        assert!(error.is_err());
    }

    #[test]
    fn failed_transaction_rolls_back_all_changes() {
        let temporary = TemporaryDatabase::new();
        let mut database = Database::open(&temporary.path).unwrap();
        let result = database.transaction(|repositories| {
            repositories
                .academies()
                .create(&repositories::Academy::new(
                    "temporary",
                    "TMP",
                    "Temporary",
                    "",
                ))?;
            repositories
                .academies()
                .create(&repositories::Academy::new(
                    "duplicate",
                    "TMP",
                    "Duplicate",
                    "",
                ))?;
            Ok(())
        });
        assert!(result.is_err());
        assert!(database.academies().list().unwrap().is_empty());
        database
            .academies()
            .create(&repositories::Academy::new(
                "after",
                "AFTER",
                "Still usable",
                "",
            ))
            .unwrap();
        assert!(database.academies().get("after").unwrap().is_some());
    }

    #[test]
    fn transaction_commits_multiple_repository_operations() {
        let temporary = TemporaryDatabase::new();
        let mut database = Database::open(&temporary.path).unwrap();
        database
            .transaction(|repositories| {
                repositories
                    .academies()
                    .create(&repositories::Academy::new(
                        "academy",
                        "CSE",
                        "Computer Science",
                        "",
                    ))?;
                repositories
                    .courses()
                    .create(&repositories::Course::new("course", "academy", "Rust"))?;
                repositories
                    .modules()
                    .create(&repositories::LearningModule::new(
                        "module",
                        "course",
                        "Ownership",
                    ))?;
                repositories
                    .modules()
                    .create(&repositories::LearningModule::new(
                        "module-2",
                        "course",
                        "Borrowing",
                    ))?;
                Ok(())
            })
            .unwrap();

        assert_eq!(database.academies().list().unwrap().len(), 1);
        assert_eq!(
            database
                .courses()
                .list_for_academy("academy")
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            database.modules().list_for_course("course").unwrap().len(),
            2
        );
    }

    #[test]
    fn later_repository_failure_rolls_back_and_database_remains_usable() {
        let temporary = TemporaryDatabase::new();
        let mut database = Database::open(&temporary.path).unwrap();
        let result = database.transaction(|repositories| {
            repositories
                .academies()
                .create(&repositories::Academy::new(
                    "rolled-back",
                    "CSE",
                    "Temporary Academy",
                    "",
                ))?;
            repositories.courses().create(&repositories::Course::new(
                "invalid-course",
                "missing-academy",
                "Foreign key should fail",
            ))?;
            Ok(())
        });

        assert!(result.is_err());
        assert!(database.academies().get("rolled-back").unwrap().is_none());
        database
            .academies()
            .create(&repositories::Academy::new(
                "usable",
                "AI",
                "AI Academy",
                "",
            ))
            .unwrap();
        assert!(database.academies().get("usable").unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn private_data_directory_is_created_with_restrictive_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let temporary = TemporaryDatabase::new();
        let data_directory = temporary.path.with_extension("data");
        super::connection::ensure_private_data_directory(&data_directory).unwrap();
        let mode = std::fs::metadata(&data_directory)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
        std::fs::remove_dir(&data_directory).unwrap();
    }

    #[test]
    fn crud_repositories_work_for_all_learning_entities() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();

        let mut academy =
            repositories::Academy::new("a1", "CSE", "Computer Science", "Description");
        database.academies().create(&academy).unwrap();
        academy.title = "Updated Computer Science".into();
        assert!(database.academies().update(&academy).unwrap());
        assert_eq!(
            database.academies().get("a1").unwrap().unwrap().title,
            academy.title
        );

        let mut course = repositories::Course::new("c1", "a1", "Rust");
        database.courses().create(&course).unwrap();
        course.title = "Rust Programming".into();
        assert!(database.courses().update(&course).unwrap());
        assert_eq!(database.courses().list_for_academy("a1").unwrap().len(), 1);

        let mut module = repositories::LearningModule::new("m1", "c1", "Ownership");
        database.modules().create(&module).unwrap();
        module.description = "Ownership fundamentals".into();
        assert!(database.modules().update(&module).unwrap());
        assert_eq!(database.modules().get("m1").unwrap().unwrap(), module);

        let mut chapter = repositories::Chapter::new("ch1", "m1", "Borrowing");
        database.chapters().create(&chapter).unwrap();
        chapter.position = 2;
        assert!(database.chapters().update(&chapter).unwrap());
        assert_eq!(
            database.chapters().list_for_module("m1").unwrap(),
            vec![chapter.clone()]
        );

        let mut lesson = repositories::Lesson::new("l1", "ch1", "References");
        database.lessons().create(&lesson).unwrap();
        lesson.content = "Lesson content".into();
        lesson.objectives = vec!["Understand references".into()];
        assert!(database.lessons().update(&lesson).unwrap());
        let stored_lesson = database.lessons().get("l1").unwrap().unwrap();
        assert_eq!(stored_lesson.content, lesson.content);
        assert_eq!(stored_lesson.objectives, lesson.objectives);

        let mut progress = repositories::LearningProgress::new("p1", "l1");
        progress.status = repositories::ProgressStatus::InProgress;
        progress.mastery_score = Some(0.75);
        database.progress().create(&progress).unwrap();
        progress.status = repositories::ProgressStatus::Completed;
        progress.mastery_score = Some(1.0);
        assert!(database.progress().update(&progress).unwrap());
        let stored_progress = database.progress().get_for_lesson("l1").unwrap().unwrap();
        assert_eq!(
            stored_progress.status,
            repositories::ProgressStatus::Completed
        );
        assert_eq!(stored_progress.mastery_score, Some(1.0));

        let mut note = repositories::Note::new("n1", "l1", "Review", "Borrowing notes");
        database.notes().create(&note).unwrap();
        note.content = "Updated notes".into();
        assert!(database.notes().update(&note).unwrap());
        let stored_notes = database.notes().list_for_lesson("l1").unwrap();
        let stored_note = &stored_notes[0];
        assert_eq!(stored_note.id, note.id);
        assert_eq!(stored_note.content, note.content);

        assert!(database.notes().delete("n1").unwrap());
        assert!(database.progress().delete("p1").unwrap());
        assert!(database.lessons().delete("l1").unwrap());
        assert!(database.chapters().delete("ch1").unwrap());
        assert!(database.modules().delete("m1").unwrap());
        assert!(database.courses().delete("c1").unwrap());
        assert!(database.academies().delete("a1").unwrap());
        assert!(database.academies().get("a1").unwrap().is_none());
    }

    #[test]
    fn academy_delete_preserves_learning_records_and_cascades_afterward() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        database
            .academies()
            .create(&repositories::Academy::new("a", "CSE", "CS", ""))
            .unwrap();
        database
            .courses()
            .create(&repositories::Course::new("c", "a", "Rust"))
            .unwrap();
        database
            .modules()
            .create(&repositories::LearningModule::new("m", "c", "Basics"))
            .unwrap();
        database
            .chapters()
            .create(&repositories::Chapter::new("ch", "m", "Intro"))
            .unwrap();
        database
            .lessons()
            .create(&repositories::Lesson::new("l", "ch", "Start"))
            .unwrap();
        database
            .progress()
            .create(&repositories::LearningProgress::new("p", "l"))
            .unwrap();
        assert!(database.academies().has_learning_records("a").unwrap());
        assert!(!database.academies().delete("a").unwrap());
        assert!(database.progress().get_for_lesson("l").unwrap().is_some());

        assert!(database.progress().delete("p").unwrap());
        database.academies().delete("a").unwrap();
        assert!(database.lessons().get("l").unwrap().is_none());

        let orphan_count: Option<i64> = database
            .connection
            .query_row("SELECT id FROM learning_progress LIMIT 1", [], |row| {
                row.get(0)
            })
            .optional()
            .unwrap();
        assert!(orphan_count.is_none());
    }

    #[test]
    fn catalog_repositories_list_empty_and_filter_every_hierarchy_level() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        assert!(database.academies().list().unwrap().is_empty());
        assert!(
            database
                .courses()
                .list_for_academy("missing")
                .unwrap()
                .is_empty()
        );
        assert!(
            database
                .modules()
                .list_for_course("missing")
                .unwrap()
                .is_empty()
        );
        assert!(
            database
                .chapters()
                .list_for_module("missing")
                .unwrap()
                .is_empty()
        );
        assert!(
            database
                .lessons()
                .list_for_chapter("missing")
                .unwrap()
                .is_empty()
        );

        database
            .academies()
            .create(&repositories::Academy::new("a1", "CSE", "CS", ""))
            .unwrap();
        database
            .academies()
            .create(&repositories::Academy::new("a2", "AI", "AI", ""))
            .unwrap();
        database
            .courses()
            .create(&repositories::Course::new("c1", "a1", "Rust"))
            .unwrap();
        database
            .courses()
            .create(&repositories::Course::new("c2", "a2", "ML"))
            .unwrap();
        database
            .modules()
            .create(&repositories::LearningModule::new("m1", "c1", "Basics"))
            .unwrap();
        database
            .modules()
            .create(&repositories::LearningModule::new("m2", "c2", "Models"))
            .unwrap();
        database
            .chapters()
            .create(&repositories::Chapter::new("ch1", "m1", "Ownership"))
            .unwrap();
        database
            .chapters()
            .create(&repositories::Chapter::new("ch2", "m2", "Training"))
            .unwrap();
        database
            .lessons()
            .create(&repositories::Lesson::new("l1", "ch1", "Borrowing"))
            .unwrap();
        database
            .lessons()
            .create(&repositories::Lesson::new("l2", "ch2", "Gradient descent"))
            .unwrap();

        assert_eq!(
            database
                .academies()
                .list()
                .unwrap()
                .into_iter()
                .map(|academy| academy.id)
                .collect::<Vec<_>>(),
            vec!["a2", "a1"]
        );
        assert_eq!(
            database.courses().list_for_academy("a1").unwrap()[0].id,
            "c1"
        );
        assert_eq!(
            database.modules().list_for_course("c1").unwrap()[0].id,
            "m1"
        );
        assert_eq!(
            database.chapters().list_for_module("m1").unwrap()[0].id,
            "ch1"
        );
        assert_eq!(
            database.lessons().list_for_chapter("ch1").unwrap()[0].id,
            "l1"
        );
    }
}
