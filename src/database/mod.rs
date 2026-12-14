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
        assert!(database.table_exists("lesson_sections").unwrap());
        assert!(database.table_exists("assessments").unwrap());
        assert!(database.table_exists("lesson_bookmarks").unwrap());
        assert!(database.table_exists("catalog_fts").unwrap());
        assert!(database.table_exists("learning_sessions").unwrap());
        assert!(database.table_exists("assessment_evaluations").unwrap());
        assert!(database.table_exists("course_learning_outcomes").unwrap());
        assert!(
            database
                .table_exists("learning_outcome_prerequisites")
                .unwrap()
        );
        assert!(database.table_exists("lesson_learning_outcomes").unwrap());
        assert!(database.table_exists("generation_jobs").unwrap());
        assert!(database.table_exists("generation_checkpoints").unwrap());
    }

    #[test]
    fn version_five_migration_preserves_existing_content_and_persists_learning_outcomes() {
        let temporary = TemporaryDatabase::new();
        {
            let connection = rusqlite::Connection::open(&temporary.path).unwrap();
            connection
                .execute_batch(migrations::INITIAL_SCHEMA)
                .unwrap();
            connection
                .execute(
                    "INSERT INTO academies (id, code, title) VALUES ('a', 'A', 'Academy')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO courses (id, academy_id, title) VALUES ('c', 'a', 'Course')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO modules (id, course_id, title) VALUES ('m', 'c', 'Module')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO chapters (id, module_id, title) VALUES ('ch', 'm', 'Chapter')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO lessons (id, chapter_id, title, content)
                     VALUES ('l', 'ch', 'Lesson', 'Preserve this lesson')",
                    [],
                )
                .unwrap();
            connection.pragma_update(None, "user_version", 1).unwrap();
            connection
                .execute_batch(migrations::ACADEMIC_CORE_SCHEMA)
                .unwrap();
            connection.pragma_update(None, "user_version", 2).unwrap();
            connection
                .execute_batch(migrations::LESSON_DRAFT_SCHEMA)
                .unwrap();
            connection.pragma_update(None, "user_version", 3).unwrap();
            connection
                .execute_batch(migrations::LEARNING_SESSION_SCHEMA)
                .unwrap();
            connection.pragma_update(None, "user_version", 4).unwrap();
            connection
                .execute_batch(migrations::UNIVERSAL_LEARNING_SCHEMA)
                .unwrap();
            connection
                .execute(
                    "INSERT INTO course_learning_outcomes
                     (id, course_id, outcome_key, title, description, position)
                     VALUES ('legacy-o', 'c', 'legacy', 'Legacy outcome',
                             'Existing v5 outcome', 0)",
                    [],
                )
                .unwrap();
            connection.pragma_update(None, "user_version", 5).unwrap();
        }

        let database = Database::open(&temporary.path).unwrap();
        assert_eq!(
            database.schema_version().unwrap(),
            migrations::CURRENT_VERSION
        );
        assert_eq!(
            database.lessons().get("l").unwrap().unwrap().content,
            "Preserve this lesson"
        );
        assert_eq!(
            database.learning_outcomes().profile("c").unwrap(),
            Some(repositories::CourseLearningProfile {
                course_id: "c".into(),
                domain: crate::learning::LearningDomain::General,
                academic_level: crate::learning::AcademicLevel::Beginner,
            })
        );
        let legacy_outcome = database
            .learning_outcomes()
            .get("legacy-o")
            .unwrap()
            .unwrap();
        assert_eq!(
            legacy_outcome.cognitive_level,
            crate::learning::CognitiveLevel::Understand
        );
        assert!(legacy_outcome.success_criteria.is_empty());

        let outcomes = database.learning_outcomes();
        outcomes
            .set_profile(
                "c",
                crate::learning::LearningDomain::Programming,
                crate::learning::AcademicLevel::Intermediate,
            )
            .unwrap();
        outcomes
            .create(
                &repositories::LearningOutcome::new(
                    "o1",
                    "c",
                    "basics",
                    "Understand basics",
                    "Explain the foundations.",
                    1,
                )
                .with_assessment(
                    crate::learning::CognitiveLevel::Understand,
                    "Given a definition, accurately explain the key concept.",
                ),
            )
            .unwrap();
        outcomes
            .create(
                &repositories::LearningOutcome::new(
                    "o2",
                    "c",
                    "apply",
                    "Apply concepts",
                    "Use the foundations in practice.",
                    2,
                )
                .with_assessment(
                    crate::learning::CognitiveLevel::Apply,
                    "Solve a new practice problem using the concept.",
                ),
            )
            .unwrap();
        outcomes.add_prerequisite("o2", "o1").unwrap();
        assert!(outcomes.add_prerequisite("o1", "o2").is_err());
        assert!(outcomes.add_prerequisite("o1", "missing").is_err());
        outcomes.assign_to_lesson("l", "o1", 0).unwrap();
        let other_course = repositories::Course::new("other-c", "a", "Other Course");
        database.courses().create(&other_course).unwrap();
        database
            .modules()
            .create(&repositories::LearningModule::new(
                "other-m",
                "other-c",
                "Other Module",
            ))
            .unwrap();
        database
            .chapters()
            .create(&repositories::Chapter::new(
                "other-ch",
                "other-m",
                "Other Chapter",
            ))
            .unwrap();
        database
            .lessons()
            .create(&repositories::Lesson::new(
                "other-l",
                "other-ch",
                "Other Lesson",
            ))
            .unwrap();
        outcomes
            .create(
                &repositories::LearningOutcome::new(
                    "other-o",
                    "other-c",
                    "other",
                    "Other outcome",
                    "Describe another concept.",
                    0,
                )
                .with_assessment(
                    crate::learning::CognitiveLevel::Remember,
                    "Recall the other concept in a check.",
                ),
            )
            .unwrap();
        assert!(outcomes.add_prerequisite("o1", "other-o").is_err());
        assert!(outcomes.assign_to_lesson("other-l", "o1", 0).is_err());
        assert!(
            outcomes
                .create(
                    &repositories::LearningOutcome::new(
                        "invalid-o",
                        "c",
                        "invalid",
                        "Invalid outcome",
                        "Description",
                        2,
                    )
                    .with_assessment(crate::learning::CognitiveLevel::Understand, " ")
                )
                .is_err()
        );
        assert_eq!(outcomes.list_for_course("c").unwrap().len(), 3);
        assert_eq!(outcomes.prerequisites("o2").unwrap()[0].id, "o1");
        assert_eq!(outcomes.list_for_lesson("l").unwrap()[0].id, "o1");
        let persisted = outcomes.get("o2").unwrap().unwrap();
        assert_eq!(
            persisted.cognitive_level,
            crate::learning::CognitiveLevel::Apply
        );
        assert_eq!(
            persisted.success_criteria,
            "Solve a new practice problem using the concept."
        );
    }

    #[test]
    fn generation_jobs_persist_checkpoints_and_recover_with_idempotent_lifecycle() {
        let temporary = TemporaryDatabase::new();
        let mut database = Database::open(&temporary.path).unwrap();
        database
            .transaction(|repositories| {
                repositories
                    .academies()
                    .create(&repositories::Academy::new(
                        "job-a",
                        "JOB",
                        "Job Academy",
                        "",
                    ))?;
                repositories.courses().create(&repositories::Course::new(
                    "job-c",
                    "job-a",
                    "Job Course",
                ))?;
                repositories
                    .modules()
                    .create(&repositories::LearningModule::new(
                        "job-m",
                        "job-c",
                        "Job Module",
                    ))?;
                repositories.chapters().create(&repositories::Chapter::new(
                    "job-ch",
                    "job-m",
                    "Job Chapter",
                ))?;
                repositories.lessons().create(&repositories::Lesson::new(
                    "job-l",
                    "job-ch",
                    "Job Lesson",
                ))?;
                Ok(())
            })
            .unwrap();

        let jobs = database.generation_jobs();
        let request = r#"{"lesson_id":"job-l","prompt":"Generate lesson"}"#;
        jobs.create_lesson_content("job-1", "job-l", request)
            .unwrap();
        assert!(jobs.start("job-1").unwrap());
        assert!(
            jobs.create_lesson_content("job-concurrent", "job-l", request)
                .is_err()
        );
        assert!(
            jobs.set_progress(
                "job-1",
                crate::generation::GenerationStage::LessonContentGeneration,
                0,
                0,
                "Generating lesson sections",
            )
            .unwrap()
        );
        assert!(
            jobs.set_progress(
                "job-1",
                crate::generation::GenerationStage::LessonValidation,
                2,
                1,
                "Invalid progress",
            )
            .is_err()
        );
        let checkpoint = jobs
            .checkpoint(
                "job-1",
                crate::generation::GenerationStage::LessonContentGeneration,
                "lesson-response",
                r#"{"response":"saved output"}"#,
            )
            .unwrap();
        assert!(!checkpoint.persisted);
        assert!(
            jobs.checkpoint(
                "job-1",
                crate::generation::GenerationStage::LessonContentGeneration,
                "lesson-response",
                r#"{"response":"different output"}"#,
            )
            .is_err()
        );
        assert!(!jobs.complete("job-1").unwrap());
        assert!(
            jobs.mark_checkpoint_persisted(
                "job-1",
                crate::generation::GenerationStage::LessonContentGeneration,
                "lesson-response",
            )
            .unwrap()
        );
        assert_eq!(jobs.recover_interrupted().unwrap(), 1);
        assert_eq!(
            jobs.get("job-1").unwrap().unwrap().status,
            crate::generation::GenerationJobStatus::Paused
        );
        assert_eq!(
            jobs.latest_for_lesson("job-l").unwrap().unwrap().status,
            crate::generation::GenerationJobStatus::Paused
        );
        assert_eq!(
            jobs.get_checkpoint(
                "job-1",
                crate::generation::GenerationStage::LessonContentGeneration,
                "lesson-response",
            )
            .unwrap()
            .unwrap()
            .payload_json,
            r#"{"response":"saved output"}"#
        );
        assert!(jobs.start("job-1").unwrap());
        assert!(jobs.fail("job-1", "Temporary provider failure").unwrap());
        assert!(jobs.retry("job-1").unwrap());
        assert_eq!(jobs.get("job-1").unwrap().unwrap().retry_count, 1);
        assert!(jobs.start("job-1").unwrap());
        assert!(
            jobs.set_progress(
                "job-1",
                crate::generation::GenerationStage::LessonValidation,
                1,
                1,
                "Saved one validated draft",
            )
            .unwrap()
        );
        assert!(jobs.complete("job-1").unwrap());
        assert_eq!(
            jobs.get("job-1").unwrap().unwrap().status,
            crate::generation::GenerationJobStatus::Completed
        );

        jobs.create_lesson_content("job-2", "job-l", request)
            .unwrap();
        assert!(jobs.start("job-2").unwrap());
        assert!(jobs.request_cancel("job-2").unwrap());
        assert!(jobs.cancel("job-2").unwrap());
        assert_eq!(
            jobs.get("job-2").unwrap().unwrap().status,
            crate::generation::GenerationJobStatus::Cancelled
        );
        jobs.create_lesson_content("job-3", "job-l", request)
            .unwrap();
        jobs.start("job-3").unwrap();
        jobs.request_cancel("job-3").unwrap();
        assert_eq!(jobs.recover_interrupted().unwrap(), 1);
        assert_eq!(
            jobs.get("job-3").unwrap().unwrap().status,
            crate::generation::GenerationJobStatus::Cancelled
        );
        assert!(
            jobs.create_lesson_content("job-invalid", "job-l", "not json")
                .is_err()
        );
    }

    #[test]
    fn version_two_migration_adds_drafts_and_learning_tables_without_changing_content() {
        let temporary = TemporaryDatabase::new();
        {
            let connection = rusqlite::Connection::open(&temporary.path).unwrap();
            connection
                .execute_batch(migrations::INITIAL_SCHEMA)
                .unwrap();
            connection
                .execute(
                    "INSERT INTO academies (id, code, title) VALUES ('a', 'A', 'Academy')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO courses (id, academy_id, title) VALUES ('c', 'a', 'Course')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO modules (id, course_id, title) VALUES ('m', 'c', 'Module')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO chapters (id, module_id, title) VALUES ('ch', 'm', 'Chapter')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO lessons (id, chapter_id, title, content)
                     VALUES ('l', 'ch', 'Lesson', 'accepted legacy text')",
                    [],
                )
                .unwrap();
            connection.pragma_update(None, "user_version", 1).unwrap();
            connection
                .execute_batch(migrations::ACADEMIC_CORE_SCHEMA)
                .unwrap();
            connection
                .execute(
                    "INSERT INTO lesson_sections
                     (id, lesson_id, title, section_type, content, position)
                     VALUES ('s', 'l', 'Accepted', 'text', 'Keep this', 0)",
                    [],
                )
                .unwrap();
            connection.pragma_update(None, "user_version", 2).unwrap();
        }

        let database = Database::open(&temporary.path).unwrap();
        assert_eq!(
            database.schema_version().unwrap(),
            migrations::CURRENT_VERSION
        );
        assert!(database.table_exists("lesson_section_drafts").unwrap());
        assert!(database.table_exists("learning_sessions").unwrap());
        assert!(database.table_exists("assessment_evaluations").unwrap());
        assert_eq!(
            database.lessons().get("l").unwrap().unwrap().content,
            "accepted legacy text"
        );
        assert_eq!(
            database
                .lesson_sections()
                .get("s")
                .unwrap()
                .unwrap()
                .content,
            "Keep this"
        );
    }

    #[test]
    fn learning_sessions_persist_typed_stage_transitions_and_rollback() {
        let temporary = TemporaryDatabase::new();
        let mut database = Database::open(&temporary.path).unwrap();
        database
            .transaction(|repositories| {
                repositories
                    .academies()
                    .create(&repositories::Academy::new(
                        "session-a",
                        "SESSION",
                        "Session Academy",
                        "",
                    ))?;
                repositories.courses().create(&repositories::Course::new(
                    "session-c",
                    "session-a",
                    "Session Course",
                ))?;
                repositories
                    .modules()
                    .create(&repositories::LearningModule::new(
                        "session-m",
                        "session-c",
                        "Session Module",
                    ))?;
                repositories.chapters().create(&repositories::Chapter::new(
                    "session-ch",
                    "session-m",
                    "Session Chapter",
                ))?;
                repositories.lessons().create(&repositories::Lesson::new(
                    "session-l",
                    "session-ch",
                    "Session Lesson",
                ))?;
                repositories
                    .learning_sessions()
                    .create(&repositories::LearningSession {
                        id: "session-id".into(),
                        conversation_id: "conversation-id".into(),
                        academy_id: "session-a".into(),
                        course_id: "session-c".into(),
                        module_id: "session-m".into(),
                        chapter_id: "session-ch".into(),
                        lesson_id: "session-l".into(),
                        current_concept: "Borrowing".into(),
                        current_section_id: None,
                        teaching_stage: repositories::TeachingStage::Explanation,
                        current_exercise: String::new(),
                        awaiting_evaluation: false,
                        last_completed_step: String::new(),
                        status: repositories::LearningSessionStatus::Active,
                        created_at: String::new(),
                        updated_at: String::new(),
                    })?;
                Ok(())
            })
            .unwrap();

        let session = database
            .learning_sessions()
            .get_for_conversation("conversation-id")
            .unwrap()
            .unwrap();
        assert_eq!(
            session.teaching_stage,
            repositories::TeachingStage::Explanation
        );
        assert!(
            database
                .learning_sessions()
                .transition(
                    "session-id",
                    repositories::TeachingStage::UnderstandingCheck
                )
                .is_err()
        );
        database
            .learning_sessions()
            .mark_stage_completed("session-id")
            .unwrap();
        let mut session = database
            .learning_sessions()
            .transition("session-id", repositories::TeachingStage::Example)
            .unwrap();
        session.current_exercise = "Explain an immutable borrow".into();
        session.awaiting_evaluation = true;
        database.learning_sessions().update(&session).unwrap();
        drop(database);

        let mut database = Database::open(&temporary.path).unwrap();
        let resumed = database
            .learning_sessions()
            .get("session-id")
            .unwrap()
            .unwrap();
        assert_eq!(resumed.teaching_stage, repositories::TeachingStage::Example);
        assert!(resumed.awaiting_evaluation);
        assert_eq!(resumed.current_exercise, "Explain an immutable borrow");
        assert!(
            database
                .learning_sessions()
                .transition("session-id", repositories::TeachingStage::Exercise)
                .is_err()
        );
        database
            .learning_sessions()
            .mark_stage_completed("session-id")
            .unwrap();
        assert_eq!(
            database
                .learning_sessions()
                .transition(
                    "session-id",
                    repositories::TeachingStage::UnderstandingCheck
                )
                .unwrap()
                .teaching_stage,
            repositories::TeachingStage::UnderstandingCheck
        );

        let failed = database.transaction(|repositories| {
            repositories
                .learning_sessions()
                .create(&repositories::LearningSession {
                    id: "rollback-session".into(),
                    conversation_id: "rollback-conversation".into(),
                    academy_id: "session-a".into(),
                    course_id: "session-c".into(),
                    module_id: "session-m".into(),
                    chapter_id: "session-ch".into(),
                    lesson_id: "session-l".into(),
                    current_concept: String::new(),
                    current_section_id: None,
                    teaching_stage: repositories::TeachingStage::Explanation,
                    current_exercise: String::new(),
                    awaiting_evaluation: false,
                    last_completed_step: String::new(),
                    status: repositories::LearningSessionStatus::Active,
                    created_at: String::new(),
                    updated_at: String::new(),
                })?;
            Err::<(), _>(DatabaseError::InvalidData("rollback".into()))
        });
        assert!(failed.is_err());
        assert!(
            database
                .learning_sessions()
                .get_for_conversation("rollback-conversation")
                .unwrap()
                .is_none()
        );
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
    fn version_one_migration_preserves_existing_academic_and_learning_records() {
        let temporary = TemporaryDatabase::new();
        {
            let connection = rusqlite::Connection::open(&temporary.path).unwrap();
            connection
                .execute_batch(migrations::INITIAL_SCHEMA)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO academies (id, code, title) VALUES ('a', 'CSE', 'Existing');
                     INSERT INTO courses (id, academy_id, title) VALUES ('c', 'a', 'Course');
                     INSERT INTO modules (id, course_id, title) VALUES ('m', 'c', 'Module');
                     INSERT INTO chapters (id, module_id, title) VALUES ('ch', 'm', 'Chapter');
                     INSERT INTO lessons (id, chapter_id, title, content)
                         VALUES ('l', 'ch', 'Existing lesson', 'Existing body');
                     INSERT INTO learning_progress (id, lesson_id, status)
                         VALUES ('p', 'l', 'in_progress');
                     INSERT INTO notes (id, lesson_id, title, content)
                         VALUES ('n', 'l', 'Existing note', 'Keep this note');
                     INSERT INTO assessment_attempts
                         (id, lesson_id, assessment_type, score, max_score)
                         VALUES ('attempt', 'l', 'quiz', 1, 1);
                     INSERT INTO review_items (id, lesson_id, due_at)
                         VALUES ('review', 'l', '2099-01-01T00:00:00Z');",
                )
                .unwrap();
            connection.pragma_update(None, "user_version", 1).unwrap();
        }

        let database = Database::open(&temporary.path).unwrap();
        assert_eq!(
            database.schema_version().unwrap(),
            migrations::CURRENT_VERSION
        );
        assert_eq!(
            database.lessons().get("l").unwrap().unwrap().content,
            "Existing body"
        );
        assert_eq!(
            database.notes().get("n").unwrap().unwrap().content,
            "Keep this note"
        );
        assert_eq!(
            database
                .progress()
                .get_for_lesson("l")
                .unwrap()
                .unwrap()
                .status,
            repositories::ProgressStatus::InProgress
        );
        let attempts: i64 = database
            .connection
            .query_row("SELECT COUNT(*) FROM assessment_attempts", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(attempts, 1);
        assert!(
            database
                .search()
                .search("Existing", 10)
                .unwrap()
                .iter()
                .any(|result| result.entity_type == "lesson" && result.entity_id == "l")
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

    fn create_learning_hierarchy(database: &Database) {
        database
            .academies()
            .create(&repositories::Academy::new("a", "CSE", "CS", "Systems"))
            .unwrap();
        database
            .courses()
            .create(&repositories::Course::new("c", "a", "Rust"))
            .unwrap();
        database
            .modules()
            .create(&repositories::LearningModule::new("m", "c", "Ownership"))
            .unwrap();
        database
            .chapters()
            .create(&repositories::Chapter::new("ch", "m", "Borrowing"))
            .unwrap();
        database
            .lessons()
            .create(&repositories::Lesson::new("l", "ch", "References"))
            .unwrap();
    }

    #[test]
    fn structured_lesson_sections_progress_bookmarks_and_notes_persist_after_reopen() {
        let temporary = TemporaryDatabase::new();
        {
            let database = Database::open(&temporary.path).unwrap();
            create_learning_hierarchy(&database);
            let mut lesson = database.lessons().get("l").unwrap().unwrap();
            lesson.description = "Reference semantics".into();
            lesson.difficulty = "intermediate".into();
            lesson.prerequisites = vec!["ownership-intro".into()];
            lesson.objectives = vec!["Explain borrowing".into()];
            database.lessons().update(&lesson).unwrap();
            database
                .lesson_sections()
                .create(&repositories::LessonSection {
                    id: "s1".into(),
                    lesson_id: "l".into(),
                    title: "Borrowing explanation".into(),
                    section_type: repositories::LessonSectionType::Text,
                    content: "Borrowing uses references.".into(),
                    position: 0,
                })
                .unwrap();
            database
                .lesson_sections()
                .create(&repositories::LessonSection {
                    id: "s2".into(),
                    lesson_id: "l".into(),
                    title: "Code sample".into(),
                    section_type: repositories::LessonSectionType::Code,
                    content: "let value = &owner;".into(),
                    position: 1,
                })
                .unwrap();
            database.progress().save_checkpoint("l", 1, 120).unwrap();
            database
                .bookmarks()
                .create(&repositories::Bookmark {
                    id: "b1".into(),
                    lesson_id: "l".into(),
                    section_id: Some("s2".into()),
                    title: "Borrowing code".into(),
                    created_at: String::new(),
                })
                .unwrap();
            database
                .notes()
                .create(&repositories::Note::new(
                    "n1",
                    "l",
                    "My note",
                    "A saved local note",
                ))
                .unwrap();
        }

        let database = Database::open(&temporary.path).unwrap();
        let lesson = database.lessons().get("l").unwrap().unwrap();
        assert_eq!(lesson.description, "Reference semantics");
        assert_eq!(lesson.difficulty, "intermediate");
        assert_eq!(lesson.prerequisites, vec!["ownership-intro"]);
        assert_eq!(lesson.objectives, vec!["Explain borrowing"]);
        let sections = database.lesson_sections().list_for_lesson("l").unwrap();
        assert_eq!(sections.len(), 2);
        assert_eq!(
            sections[1].section_type,
            repositories::LessonSectionType::Code
        );
        let progress = database.progress().get_for_lesson("l").unwrap().unwrap();
        assert_eq!(progress.status, repositories::ProgressStatus::InProgress);
        assert_eq!(progress.last_section_position, 1);
        assert_eq!(progress.last_position, Some(120));
        assert_eq!(
            database.bookmarks().list_for_lesson("l").unwrap()[0].section_id,
            Some("s2".into())
        );
        assert!(
            database
                .bookmarks()
                .create(&repositories::Bookmark {
                    id: "duplicate-bookmark".into(),
                    lesson_id: "l".into(),
                    section_id: Some("s2".into()),
                    title: "Duplicate location".into(),
                    created_at: String::new(),
                })
                .is_err()
        );
        assert!(database.lesson_sections().delete("s2").is_err());
        assert!(database.lesson_sections().delete("s1").unwrap());
        assert!(database.lesson_sections().get("s1").unwrap().is_none());
        assert_eq!(database.notes().list_for_lesson("l").unwrap().len(), 1);
        assert_eq!(
            database.progress().most_recent_incomplete_lesson().unwrap(),
            Some("l".into())
        );
    }

    #[test]
    fn progress_completion_reopen_and_course_totals_use_persisted_evidence() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        create_learning_hierarchy(&database);
        database
            .lessons()
            .create(&repositories::Lesson::new("l2", "ch", "Lifetimes"))
            .unwrap();

        let completed = database.progress().mark_completed("l").unwrap();
        assert_eq!(completed.status, repositories::ProgressStatus::Completed);
        assert!(completed.completed_at.is_some());
        assert_eq!(database.progress().course_completion("c").unwrap(), (2, 1));
        assert_eq!(
            database.progress().most_recent_incomplete_lesson().unwrap(),
            None
        );
        let reopened = database.progress().start_or_reopen("l").unwrap();
        assert_eq!(reopened.status, repositories::ProgressStatus::InProgress);
        assert!(reopened.completed_at.is_none());
        assert_eq!(
            database.progress().most_recent_incomplete_lesson().unwrap(),
            Some("l".into())
        );
        assert_eq!(database.progress().course_completion("c").unwrap(), (2, 0));
    }

    #[test]
    fn assessment_grades_objective_answers_and_defers_subjective_questions() {
        use serde_json::json;
        use std::collections::HashMap;

        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        create_learning_hierarchy(&database);
        database
            .assessments()
            .create(&repositories::Assessment {
                id: "quiz".into(),
                title: "Reference check".into(),
                instructions: "Answer from lesson material.".into(),
                scope: repositories::AssessmentScope::Lesson("l".into()),
                difficulty: "beginner".into(),
                passing_score: 0.7,
                time_limit_minutes: None,
                final_mode: false,
            })
            .unwrap();
        database
            .assessments()
            .create_question(&repositories::AssessmentQuestion {
                id: "q1".into(),
                assessment_id: "quiz".into(),
                question_type: repositories::QuestionType::SingleChoice,
                prompt: "Correct answer?".into(),
                options: vec![json!("A"), json!("B")],
                correct_answer: Some(json!("B")),
                explanation: "B follows the lesson.".into(),
                points: 2.0,
                requires_manual_review: false,
                position: 0,
            })
            .unwrap();
        database
            .assessments()
            .create_question(&repositories::AssessmentQuestion {
                id: "q2".into(),
                assessment_id: "quiz".into(),
                question_type: repositories::QuestionType::ShortAnswer,
                prompt: "Explain why.".into(),
                options: Vec::new(),
                correct_answer: None,
                explanation: "Requires a human reviewer.".into(),
                points: 3.0,
                requires_manual_review: false,
                position: 1,
            })
            .unwrap();
        let attempt = database.assessments().start_submission("quiz").unwrap();
        database
            .assessments()
            .save_answer(&attempt.id, "q1", json!("B"))
            .unwrap();
        database
            .assessments()
            .save_answer(&attempt.id, "q2", json!("Detailed user answer"))
            .unwrap();
        let result = database.assessments().submit(&attempt.id).unwrap();
        assert_eq!(result.score, 2.0);
        assert_eq!(result.max_score, 5.0);
        assert!(result.pending_manual_review);
        assert_eq!(
            database
                .assessments()
                .get_submission(&attempt.id)
                .unwrap()
                .unwrap()
                .status,
            "pending_manual"
        );
        let mut manual_points = HashMap::new();
        manual_points.insert("q2".into(), 2.5);
        let graded = database
            .assessments()
            .complete_manual_review(&attempt.id, &manual_points)
            .unwrap();
        assert_eq!(graded.score, 4.5);
        assert!(!graded.pending_manual_review);
        assert_eq!(
            database.assessments().history("quiz").unwrap()[0]
                .score
                .unwrap(),
            4.5
        );
    }

    #[test]
    fn ai_evaluations_preserve_original_answers_and_reject_unjustified_scores() {
        use serde_json::json;

        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        create_learning_hierarchy(&database);
        database
            .assessments()
            .create(&repositories::Assessment {
                id: "evaluation-quiz".into(),
                title: "Short answer".into(),
                instructions: "Explain the concept.".into(),
                scope: repositories::AssessmentScope::Lesson("l".into()),
                difficulty: "beginner".into(),
                passing_score: 0.7,
                time_limit_minutes: None,
                final_mode: false,
            })
            .unwrap();
        database
            .assessments()
            .create_question(&repositories::AssessmentQuestion {
                id: "evaluation-q".into(),
                assessment_id: "evaluation-quiz".into(),
                question_type: repositories::QuestionType::ShortAnswer,
                prompt: "Why does borrowing preserve ownership?".into(),
                options: Vec::new(),
                correct_answer: None,
                explanation: "The owner remains responsible for the value.".into(),
                points: 1.0,
                requires_manual_review: false,
                position: 0,
            })
            .unwrap();
        let submission = database
            .assessments()
            .start_submission("evaluation-quiz")
            .unwrap();
        let answer = json!("The reference can read the value without taking ownership.");
        database
            .assessments()
            .save_answer(&submission.id, "evaluation-q", answer.clone())
            .unwrap();
        database.assessments().submit(&submission.id).unwrap();

        assert!(
            database
                .assessments()
                .save_evaluation(&repositories::AssessmentEvaluation {
                    id: "low-confidence-eval".into(),
                    submission_id: submission.id.clone(),
                    question_id: "evaluation-q".into(),
                    evaluation_type: repositories::EvaluationType::Ai,
                    outcome: repositories::EvaluationOutcome::Inconclusive,
                    confidence: repositories::EvaluationConfidence::Low,
                    score: Some(0.0),
                    feedback: "The response is ambiguous.".into(),
                    evaluated_at: String::new(),
                })
                .is_err()
        );
        database
            .assessments()
            .save_evaluation(&repositories::AssessmentEvaluation {
                id: "evaluation-1".into(),
                submission_id: submission.id.clone(),
                question_id: "evaluation-q".into(),
                evaluation_type: repositories::EvaluationType::Ai,
                outcome: repositories::EvaluationOutcome::Partial,
                confidence: repositories::EvaluationConfidence::Medium,
                score: None,
                feedback:
                    "The answer identifies reading without transfer, but should mention shared access."
                        .into(),
                evaluated_at: String::new(),
            })
            .unwrap();
        database
            .assessments()
            .save_evaluation(&repositories::AssessmentEvaluation {
                id: "evaluation-retry".into(),
                submission_id: submission.id.clone(),
                question_id: "evaluation-q".into(),
                evaluation_type: repositories::EvaluationType::Ai,
                outcome: repositories::EvaluationOutcome::Partial,
                confidence: repositories::EvaluationConfidence::High,
                score: Some(0.5),
                feedback: "A successful retry replaced the previous evaluation.".into(),
                evaluated_at: String::new(),
            })
            .unwrap();

        let history = database.assessments().history("evaluation-quiz").unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].answers["evaluation-q"], answer);
        let evaluations = database
            .assessments()
            .evaluations_for_submission(&submission.id)
            .unwrap();
        assert_eq!(evaluations.len(), 1);
        assert_eq!(evaluations[0].id, "evaluation-1");
        assert_eq!(
            evaluations[0].confidence,
            repositories::EvaluationConfidence::High
        );
    }

    #[test]
    fn review_scheduler_persists_quality_and_computed_due_dates() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        create_learning_hierarchy(&database);
        database
            .reviews()
            .create_for_lesson("review-l", "l", "Borrowing references")
            .unwrap();
        let due = database.reviews().due(10).unwrap();
        assert_eq!(due.len(), 1);
        let scheduled = database.reviews().record_quality("review-l", 5).unwrap();
        assert_eq!(scheduled.last_quality, Some(5));
        assert_eq!(scheduled.interval_days, 1);
        assert_eq!(database.reviews().history("review-l").unwrap().len(), 1);
        assert!(database.reviews().due(10).unwrap().is_empty());
        assert!(database.reviews().record_quality("review-l", 9).is_err());
    }

    #[test]
    fn full_text_search_indexes_curriculum_sections_and_notes() {
        let temporary = TemporaryDatabase::new();
        let database = Database::open(&temporary.path).unwrap();
        create_learning_hierarchy(&database);
        database
            .lesson_sections()
            .create(&repositories::LessonSection {
                id: "s".into(),
                lesson_id: "l".into(),
                title: "Borrowing section".into(),
                section_type: repositories::LessonSectionType::Text,
                content: "A unique queryphrase appears here.".into(),
                position: 0,
            })
            .unwrap();
        database
            .notes()
            .create(&repositories::Note::new(
                "note",
                "l",
                "Personal memo",
                "remember zebra-motif",
            ))
            .unwrap();
        let section_results = database.search().search("queryphrase", 10).unwrap();
        assert!(section_results.iter().any(|result| {
            result.entity_type == "section" && result.lesson_id.as_deref() == Some("l")
        }));
        let note_results = database.search().search("zebra-motif", 10).unwrap();
        assert_eq!(note_results[0].entity_type, "note");
    }
}
