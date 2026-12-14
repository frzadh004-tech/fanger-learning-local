use super::{DatabaseError, validate_position, validate_required};
use crate::learning::{AcademicLevel, CognitiveLevel, LearningDomain};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CourseLearningProfile {
    pub course_id: String,
    pub domain: LearningDomain,
    pub academic_level: AcademicLevel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearningOutcome {
    pub id: String,
    pub course_id: String,
    pub key: String,
    pub title: String,
    pub description: String,
    pub cognitive_level: CognitiveLevel,
    pub success_criteria: String,
    pub position: i64,
}

impl LearningOutcome {
    pub fn new(
        id: impl Into<String>,
        course_id: impl Into<String>,
        key: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
        position: i64,
    ) -> Self {
        Self {
            id: id.into(),
            course_id: course_id.into(),
            key: key.into(),
            title: title.into(),
            description: description.into(),
            cognitive_level: CognitiveLevel::Understand,
            success_criteria: String::new(),
            position,
        }
    }

    pub fn with_assessment(
        mut self,
        cognitive_level: CognitiveLevel,
        success_criteria: impl Into<String>,
    ) -> Self {
        self.cognitive_level = cognitive_level;
        self.success_criteria = success_criteria.into();
        self
    }

    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Learning outcome ID")?;
        validate_required(&self.course_id, "Course ID")?;
        validate_required(&self.key, "Learning outcome key")?;
        validate_required(&self.title, "Learning outcome title")?;
        validate_required(&self.description, "Learning outcome description")?;
        validate_required(&self.success_criteria, "Learning outcome success criteria")?;
        if self.key.len() > 80
            || !self
                .key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        {
            return Err(DatabaseError::InvalidData(
                "Learning outcome key must be at most 80 ASCII letters, numbers, '.', '_' or '-'"
                    .into(),
            ));
        }
        if self.title.chars().count() > 200
            || self.description.chars().count() > 1_000
            || self.success_criteria.chars().count() > 1_000
        {
            return Err(DatabaseError::InvalidData(
                "Learning outcome title or description exceeds its size limit".into(),
            ));
        }
        validate_position(self.position)
    }
}

pub struct LearningOutcomesRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> LearningOutcomesRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn profile(&self, course_id: &str) -> Result<Option<CourseLearningProfile>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT subject_domain, academic_level FROM courses WHERE id = ?1",
                [course_id],
                |row| {
                    let domain: String = row.get(0)?;
                    let level: String = row.get(1)?;
                    Ok((domain, level))
                },
            )
            .optional()?
            .map(|(domain, level)| {
                let domain = LearningDomain::parse(&domain).ok_or_else(|| {
                    DatabaseError::InvalidData(format!("Unknown stored subject domain: {domain}"))
                })?;
                let academic_level = AcademicLevel::parse(&level).ok_or_else(|| {
                    DatabaseError::InvalidData(format!("Unknown stored academic level: {level}"))
                })?;
                Ok(CourseLearningProfile {
                    course_id: course_id.to_string(),
                    domain,
                    academic_level,
                })
            })
            .transpose()
    }

    pub fn set_profile(
        &self,
        course_id: &str,
        domain: LearningDomain,
        academic_level: AcademicLevel,
    ) -> Result<bool, DatabaseError> {
        Ok(self.connection.execute(
            "UPDATE courses SET subject_domain = ?2, academic_level = ?3,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![course_id, domain.as_str(), academic_level.as_str()],
        )? != 0)
    }

    pub fn create(&self, outcome: &LearningOutcome) -> Result<(), DatabaseError> {
        outcome.validate()?;
        self.connection.execute(
            "INSERT INTO course_learning_outcomes
             (id, course_id, outcome_key, title, description, position,
              cognitive_level, success_criteria)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                outcome.id,
                outcome.course_id,
                outcome.key,
                outcome.title,
                outcome.description,
                outcome.position,
                outcome.cognitive_level.as_str(),
                outcome.success_criteria
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<LearningOutcome>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, course_id, outcome_key, title, description, position,
                        cognitive_level, success_criteria
                 FROM course_learning_outcomes WHERE id = ?1",
                [id],
                row_to_outcome,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_course(&self, course_id: &str) -> Result<Vec<LearningOutcome>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, course_id, outcome_key, title, description, position,
                    cognitive_level, success_criteria
             FROM course_learning_outcomes WHERE course_id = ?1
             ORDER BY position, id",
        )?;
        let rows = statement.query_map([course_id], row_to_outcome)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn prerequisites(&self, outcome_id: &str) -> Result<Vec<LearningOutcome>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT o.id, o.course_id, o.outcome_key, o.title, o.description, o.position,
                    o.cognitive_level, o.success_criteria
             FROM learning_outcome_prerequisites p
             JOIN course_learning_outcomes o ON o.id = p.prerequisite_id
             WHERE p.outcome_id = ?1 ORDER BY o.position, o.id",
        )?;
        let rows = statement.query_map([outcome_id], row_to_outcome)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn add_prerequisite(
        &self,
        outcome_id: &str,
        prerequisite_id: &str,
    ) -> Result<(), DatabaseError> {
        let outcome = self.get(outcome_id)?.ok_or_else(|| {
            DatabaseError::InvalidData(format!("Learning outcome not found: {outcome_id}"))
        })?;
        let prerequisite = self.get(prerequisite_id)?.ok_or_else(|| {
            DatabaseError::InvalidData(format!("Prerequisite outcome not found: {prerequisite_id}"))
        })?;
        if outcome.course_id != prerequisite.course_id {
            return Err(DatabaseError::InvalidData(
                "Learning outcome prerequisites must belong to the same course".into(),
            ));
        }
        let would_create_cycle: bool = self.connection.query_row(
            "WITH RECURSIVE ancestors(id) AS (
                 SELECT prerequisite_id FROM learning_outcome_prerequisites WHERE outcome_id = ?1
                 UNION
                 SELECT p.prerequisite_id FROM learning_outcome_prerequisites p
                 JOIN ancestors a ON p.outcome_id = a.id
             )
             SELECT EXISTS(SELECT 1 FROM ancestors WHERE id = ?2)",
            params![prerequisite_id, outcome_id],
            |row| row.get(0),
        )?;
        if would_create_cycle {
            return Err(DatabaseError::InvalidData(
                "Learning outcome prerequisites cannot contain a cycle".into(),
            ));
        }
        self.connection.execute(
            "INSERT INTO learning_outcome_prerequisites (outcome_id, prerequisite_id)
             VALUES (?1, ?2)",
            params![outcome_id, prerequisite_id],
        )?;
        Ok(())
    }

    pub fn assign_to_lesson(
        &self,
        lesson_id: &str,
        outcome_id: &str,
        position: i64,
    ) -> Result<(), DatabaseError> {
        validate_position(position)?;
        let matches_course: bool = self.connection.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM lessons l
                 JOIN chapters ch ON ch.id = l.chapter_id
                 JOIN modules m ON m.id = ch.module_id
                 JOIN course_learning_outcomes o ON o.course_id = m.course_id
                 WHERE l.id = ?1 AND o.id = ?2
             )",
            params![lesson_id, outcome_id],
            |row| row.get(0),
        )?;
        if !matches_course {
            return Err(DatabaseError::InvalidData(
                "Lesson and learning outcome must belong to the same course".into(),
            ));
        }
        self.connection.execute(
            "INSERT INTO lesson_learning_outcomes (lesson_id, outcome_id, position)
             VALUES (?1, ?2, ?3)",
            params![lesson_id, outcome_id, position],
        )?;
        Ok(())
    }

    pub fn list_for_lesson(&self, lesson_id: &str) -> Result<Vec<LearningOutcome>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT o.id, o.course_id, o.outcome_key, o.title, o.description, o.position,
                    o.cognitive_level, o.success_criteria
             FROM lesson_learning_outcomes lo
             JOIN course_learning_outcomes o ON o.id = lo.outcome_id
             WHERE lo.lesson_id = ?1 ORDER BY lo.position, o.id",
        )?;
        let rows = statement.query_map([lesson_id], row_to_outcome)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }
}

fn row_to_outcome(row: &rusqlite::Row<'_>) -> rusqlite::Result<LearningOutcome> {
    Ok(LearningOutcome {
        id: row.get(0)?,
        course_id: row.get(1)?,
        key: row.get(2)?,
        title: row.get(3)?,
        description: row.get(4)?,
        position: row.get(5)?,
        cognitive_level: CognitiveLevel::parse(&row.get::<_, String>(6)?).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                6,
                rusqlite::types::Type::Text,
                "Unknown cognitive level".into(),
            )
        })?,
        success_criteria: row.get(7)?,
    })
}
