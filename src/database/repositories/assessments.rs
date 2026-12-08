use super::{DatabaseError, validate_position, validate_required};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_SUBMISSION_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssessmentScope {
    Lesson(String),
    Module(String),
    Course(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    pub id: String,
    pub title: String,
    pub instructions: String,
    pub scope: AssessmentScope,
    pub difficulty: String,
    pub passing_score: f64,
    pub time_limit_minutes: Option<i64>,
    pub final_mode: bool,
}

impl Assessment {
    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Assessment ID")?;
        validate_required(&self.title, "Assessment title")?;
        let scope_id = match &self.scope {
            AssessmentScope::Lesson(id)
            | AssessmentScope::Module(id)
            | AssessmentScope::Course(id) => id,
        };
        validate_required(scope_id, "Assessment scope ID")?;
        if !self.passing_score.is_finite() || !(0.0..=1.0).contains(&self.passing_score) {
            return Err(DatabaseError::InvalidData(
                "Passing score must be between 0 and 1".into(),
            ));
        }
        if self.time_limit_minutes.is_some_and(|minutes| minutes <= 0) {
            return Err(DatabaseError::InvalidData(
                "Time limit must be greater than zero".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionType {
    SingleChoice,
    MultipleChoice,
    TrueFalse,
    ShortAnswer,
    Code,
    FillBlank,
    Mathematical,
}

impl QuestionType {
    fn as_str(self) -> &'static str {
        match self {
            Self::SingleChoice => "single_choice",
            Self::MultipleChoice => "multiple_choice",
            Self::TrueFalse => "true_false",
            Self::ShortAnswer => "short_answer",
            Self::Code => "code",
            Self::FillBlank => "fill_blank",
            Self::Mathematical => "mathematical",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "single_choice" => Some(Self::SingleChoice),
            "multiple_choice" => Some(Self::MultipleChoice),
            "true_false" => Some(Self::TrueFalse),
            "short_answer" => Some(Self::ShortAnswer),
            "code" => Some(Self::Code),
            "fill_blank" => Some(Self::FillBlank),
            "mathematical" => Some(Self::Mathematical),
            _ => None,
        }
    }

    fn inherently_manual(self) -> bool {
        matches!(self, Self::ShortAnswer | Self::Code | Self::Mathematical)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssessmentQuestion {
    pub id: String,
    pub assessment_id: String,
    pub question_type: QuestionType,
    pub prompt: String,
    pub options: Vec<Value>,
    pub correct_answer: Option<Value>,
    pub explanation: String,
    pub points: f64,
    pub requires_manual_review: bool,
    pub position: i64,
}

impl AssessmentQuestion {
    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Question ID")?;
        validate_required(&self.assessment_id, "Assessment ID")?;
        validate_required(&self.prompt, "Question prompt")?;
        if !self.points.is_finite() || self.points <= 0.0 {
            return Err(DatabaseError::InvalidData(
                "Question points must be finite and greater than zero".into(),
            ));
        }
        validate_position(self.position)?;
        if !self.question_type.inherently_manual()
            && !self.requires_manual_review
            && self.correct_answer.is_none()
        {
            return Err(DatabaseError::InvalidData(
                "Automatically graded questions require a correct answer".into(),
            ));
        }
        Ok(())
    }

    pub fn is_manual(&self) -> bool {
        self.requires_manual_review || self.question_type.inherently_manual()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssessmentSubmission {
    pub id: String,
    pub assessment_id: String,
    pub status: String,
    pub answers: HashMap<String, Value>,
    pub score: Option<f64>,
    pub max_score: Option<f64>,
    pub started_at: String,
    pub submitted_at: Option<String>,
    pub reviewed_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradeResult {
    pub score: f64,
    pub max_score: f64,
    pub pending_manual_review: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationType {
    Deterministic,
    Ai,
}

impl EvaluationType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Deterministic => "deterministic",
            Self::Ai => "ai",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationOutcome {
    Correct,
    Incorrect,
    Partial,
    Inconclusive,
}

impl EvaluationOutcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Correct => "correct",
            Self::Incorrect => "incorrect",
            Self::Partial => "partial",
            Self::Inconclusive => "inconclusive",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationConfidence {
    High,
    Medium,
    Low,
}

impl EvaluationConfidence {
    fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

impl EvaluationType {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "deterministic" => Some(Self::Deterministic),
            "ai" => Some(Self::Ai),
            _ => None,
        }
    }
}

impl EvaluationOutcome {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "correct" => Some(Self::Correct),
            "incorrect" => Some(Self::Incorrect),
            "partial" => Some(Self::Partial),
            "inconclusive" => Some(Self::Inconclusive),
            _ => None,
        }
    }
}

impl EvaluationConfidence {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "high" => Some(Self::High),
            "medium" => Some(Self::Medium),
            "low" => Some(Self::Low),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssessmentEvaluation {
    pub id: String,
    pub submission_id: String,
    pub question_id: String,
    pub evaluation_type: EvaluationType,
    pub outcome: EvaluationOutcome,
    pub confidence: EvaluationConfidence,
    pub score: Option<f64>,
    pub feedback: String,
    pub evaluated_at: String,
}

pub struct AssessmentsRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> AssessmentsRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, assessment: &Assessment) -> Result<(), DatabaseError> {
        assessment.validate()?;
        let (lesson_id, module_id, course_id) = scope_columns(&assessment.scope);
        self.connection.execute(
            "INSERT INTO assessments
             (id, title, instructions, lesson_id, module_id, course_id, difficulty,
              passing_score, time_limit_minutes, assessment_mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                assessment.id,
                assessment.title,
                assessment.instructions,
                lesson_id,
                module_id,
                course_id,
                assessment.difficulty,
                assessment.passing_score,
                assessment.time_limit_minutes,
                if assessment.final_mode {
                    "final"
                } else {
                    "practice"
                }
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Assessment>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, title, instructions, lesson_id, module_id, course_id,
                        difficulty, passing_score, time_limit_minutes, assessment_mode
                 FROM assessments WHERE id = ?1",
                [id],
                row_to_assessment,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_lesson(&self, lesson_id: &str) -> Result<Vec<Assessment>, DatabaseError> {
        self.list_where("lesson_id", lesson_id)
    }

    pub fn list_for_module(&self, module_id: &str) -> Result<Vec<Assessment>, DatabaseError> {
        self.list_where("module_id", module_id)
    }

    pub fn list_for_course(&self, course_id: &str) -> Result<Vec<Assessment>, DatabaseError> {
        self.list_where("course_id", course_id)
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<Assessment>, DatabaseError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.connection.prepare(
            "SELECT id, title, instructions, lesson_id, module_id, course_id,
                    difficulty, passing_score, time_limit_minutes, assessment_mode
             FROM assessments ORDER BY updated_at DESC, title LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], row_to_assessment)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    fn list_where(&self, column: &str, id: &str) -> Result<Vec<Assessment>, DatabaseError> {
        let query = format!(
            "SELECT id, title, instructions, lesson_id, module_id, course_id,
                    difficulty, passing_score, time_limit_minutes, assessment_mode
             FROM assessments WHERE {column} = ?1 ORDER BY title, id"
        );
        let mut statement = self.connection.prepare(&query)?;
        let rows = statement.query_map([id], row_to_assessment)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn create_question(&self, question: &AssessmentQuestion) -> Result<(), DatabaseError> {
        question.validate()?;
        let options = serde_json::to_string(&question.options)?;
        let correct = serde_json::to_string(&question.correct_answer)?;
        self.connection.execute(
            "INSERT INTO assessment_questions
             (id, assessment_id, question_type, prompt, options_json, correct_answer_json,
              explanation, points, requires_manual_review, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                question.id,
                question.assessment_id,
                question.question_type.as_str(),
                question.prompt,
                options,
                correct,
                question.explanation,
                question.points,
                question.is_manual(),
                question.position
            ],
        )?;
        Ok(())
    }

    pub fn questions(&self, assessment_id: &str) -> Result<Vec<AssessmentQuestion>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, assessment_id, question_type, prompt, options_json,
                    correct_answer_json, explanation, points, requires_manual_review, position
             FROM assessment_questions WHERE assessment_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map([assessment_id], row_to_question)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn start_submission(
        &self,
        assessment_id: &str,
    ) -> Result<AssessmentSubmission, DatabaseError> {
        if self.get(assessment_id)?.is_none() {
            return Err(DatabaseError::InvalidData(
                "Assessment does not exist".into(),
            ));
        }
        let id = next_id("submission");
        self.connection.execute(
            "INSERT INTO assessment_submissions (id, assessment_id) VALUES (?1, ?2)",
            params![id, assessment_id],
        )?;
        self.get_submission(&id)?.ok_or_else(|| {
            DatabaseError::InvalidData("Assessment attempt could not be reloaded".into())
        })
    }

    pub fn get_submission(&self, id: &str) -> Result<Option<AssessmentSubmission>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, assessment_id, status, answers_json, score, max_score,
                        started_at, submitted_at, reviewed_at
                 FROM assessment_submissions WHERE id = ?1",
                [id],
                row_to_submission,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn all_submissions(
        &self,
        limit: usize,
    ) -> Result<Vec<AssessmentSubmission>, DatabaseError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.connection.prepare(
            "SELECT id, assessment_id, status, answers_json, score, max_score,
                    started_at, submitted_at, reviewed_at
             FROM assessment_submissions ORDER BY started_at DESC, id LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], row_to_submission)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn save_answer(
        &self,
        submission_id: &str,
        question_id: &str,
        answer: Value,
    ) -> Result<bool, DatabaseError> {
        let Some(mut submission) = self.get_submission(submission_id)? else {
            return Ok(false);
        };
        if submission.status != "in_progress" {
            return Err(DatabaseError::InvalidData(
                "Only an in-progress assessment can be answered".into(),
            ));
        }
        let belongs: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM assessment_questions
             WHERE id = ?1 AND assessment_id = ?2)",
            params![question_id, submission.assessment_id],
            |row| row.get(0),
        )?;
        if !belongs {
            return Err(DatabaseError::InvalidData(
                "Question does not belong to this assessment".into(),
            ));
        }
        submission.answers.insert(question_id.to_string(), answer);
        let answers = serde_json::to_string(&submission.answers)?;
        self.connection.execute(
            "UPDATE assessment_submissions SET answers_json = ?2
             WHERE id = ?1 AND status = 'in_progress'",
            params![submission_id, answers],
        )?;
        Ok(true)
    }

    pub fn submit(&self, submission_id: &str) -> Result<GradeResult, DatabaseError> {
        let submission = self
            .get_submission(submission_id)?
            .ok_or_else(|| DatabaseError::InvalidData("Assessment attempt not found".into()))?;
        if submission.status != "in_progress" {
            return Err(DatabaseError::InvalidData(
                "Assessment attempt has already been submitted".into(),
            ));
        }
        let questions = self.questions(&submission.assessment_id)?;
        let mut score = 0.0;
        let mut max_score = 0.0;
        let mut pending_manual_review = false;
        for question in &questions {
            max_score += question.points;
            if question.is_manual() {
                pending_manual_review = true;
                continue;
            }
            if let (Some(answer), Some(expected)) = (
                submission.answers.get(&question.id),
                question.correct_answer.as_ref(),
            ) && answers_match(question.question_type, answer, expected)
            {
                score += question.points;
            }
        }
        if max_score == 0.0 {
            return Err(DatabaseError::InvalidData(
                "Assessment has no questions".into(),
            ));
        }
        let status = if pending_manual_review {
            "pending_manual"
        } else {
            "completed"
        };
        self.connection.execute(
            "UPDATE assessment_submissions
             SET status = ?2, score = ?3, max_score = ?4,
                 submitted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status = 'in_progress'",
            params![submission_id, status, score, max_score],
        )?;
        Ok(GradeResult {
            score,
            max_score,
            pending_manual_review,
        })
    }

    pub fn complete_manual_review(
        &self,
        submission_id: &str,
        manual_points: &HashMap<String, f64>,
    ) -> Result<GradeResult, DatabaseError> {
        let submission = self
            .get_submission(submission_id)?
            .ok_or_else(|| DatabaseError::InvalidData("Assessment attempt not found".into()))?;
        if submission.status != "pending_manual" {
            return Err(DatabaseError::InvalidData(
                "Attempt is not awaiting manual review".into(),
            ));
        }
        let questions = self.questions(&submission.assessment_id)?;
        let mut score = 0.0;
        let mut max_score = 0.0;
        for question in &questions {
            max_score += question.points;
            if question.is_manual() {
                let points = manual_points.get(&question.id).ok_or_else(|| {
                    DatabaseError::InvalidData(format!(
                        "Manual score missing for question {}",
                        question.id
                    ))
                })?;
                if !points.is_finite() || *points < 0.0 || *points > question.points {
                    return Err(DatabaseError::InvalidData(format!(
                        "Manual score for {} must be between 0 and {}",
                        question.id, question.points
                    )));
                }
                score += points;
            } else if let (Some(answer), Some(expected)) = (
                submission.answers.get(&question.id),
                question.correct_answer.as_ref(),
            ) && answers_match(question.question_type, answer, expected)
            {
                score += question.points;
            }
        }
        self.connection.execute(
            "UPDATE assessment_submissions
             SET status = 'completed', score = ?2, max_score = ?3,
                 reviewed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?1 AND status = 'pending_manual'",
            params![submission_id, score, max_score],
        )?;
        Ok(GradeResult {
            score,
            max_score,
            pending_manual_review: false,
        })
    }

    pub fn history(&self, assessment_id: &str) -> Result<Vec<AssessmentSubmission>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, assessment_id, status, answers_json, score, max_score,
                    started_at, submitted_at, reviewed_at
             FROM assessment_submissions WHERE assessment_id = ?1
             ORDER BY started_at DESC, id",
        )?;
        let rows = statement.query_map([assessment_id], row_to_submission)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn save_evaluation(&self, evaluation: &AssessmentEvaluation) -> Result<(), DatabaseError> {
        validate_required(&evaluation.id, "Evaluation ID")?;
        validate_required(&evaluation.submission_id, "Submission ID")?;
        validate_required(&evaluation.question_id, "Question ID")?;
        validate_required(&evaluation.feedback, "Evaluation feedback")?;
        if evaluation
            .score
            .is_some_and(|score| !score.is_finite() || !(0.0..=1.0).contains(&score))
        {
            return Err(DatabaseError::InvalidData(
                "Evaluation score must be between 0 and 1".into(),
            ));
        }
        if (evaluation.outcome == EvaluationOutcome::Inconclusive
            || evaluation.confidence == EvaluationConfidence::Low)
            && evaluation.score.is_some()
        {
            return Err(DatabaseError::InvalidData(
                "Inconclusive or low-confidence evaluations cannot include a score".into(),
            ));
        }
        let belongs_to_submission: bool = self.connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM assessment_submissions s
                JOIN assessment_questions q ON q.assessment_id = s.assessment_id
                WHERE s.id = ?1 AND q.id = ?2
            )",
            params![evaluation.submission_id, evaluation.question_id],
            |row| row.get(0),
        )?;
        if !belongs_to_submission {
            return Err(DatabaseError::InvalidData(
                "The evaluated question does not belong to this submission".into(),
            ));
        }
        self.connection.execute(
            "INSERT INTO assessment_evaluations
             (id, submission_id, question_id, evaluation_type, outcome, confidence, score, feedback)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(submission_id, question_id) DO UPDATE SET
                evaluation_type = excluded.evaluation_type,
                outcome = excluded.outcome,
                confidence = excluded.confidence,
                score = excluded.score,
                feedback = excluded.feedback,
                evaluated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![
                evaluation.id,
                evaluation.submission_id,
                evaluation.question_id,
                evaluation.evaluation_type.as_str(),
                evaluation.outcome.as_str(),
                evaluation.confidence.as_str(),
                evaluation.score,
                evaluation.feedback
            ],
        )?;
        Ok(())
    }

    pub fn evaluation_for_question(
        &self,
        submission_id: &str,
        question_id: &str,
    ) -> Result<Option<AssessmentEvaluation>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, submission_id, question_id, evaluation_type, outcome, confidence,
                        score, feedback, evaluated_at
                 FROM assessment_evaluations
                 WHERE submission_id = ?1 AND question_id = ?2",
                params![submission_id, question_id],
                row_to_evaluation,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn evaluations_for_submission(
        &self,
        submission_id: &str,
    ) -> Result<Vec<AssessmentEvaluation>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, submission_id, question_id, evaluation_type, outcome, confidence,
                    score, feedback, evaluated_at
             FROM assessment_evaluations WHERE submission_id = ?1
             ORDER BY evaluated_at, id",
        )?;
        let rows = statement.query_map([submission_id], row_to_evaluation)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn resume_submission(
        &self,
        assessment_id: &str,
    ) -> Result<Option<AssessmentSubmission>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, assessment_id, status, answers_json, score, max_score,
                        started_at, submitted_at, reviewed_at
                 FROM assessment_submissions
                 WHERE assessment_id = ?1 AND status = 'in_progress'
                 ORDER BY started_at DESC, id LIMIT 1",
                [assessment_id],
                row_to_submission,
            )
            .optional()
            .map_err(DatabaseError::from)
    }
}

fn scope_columns(scope: &AssessmentScope) -> (Option<&str>, Option<&str>, Option<&str>) {
    match scope {
        AssessmentScope::Lesson(id) => (Some(id), None, None),
        AssessmentScope::Module(id) => (None, Some(id), None),
        AssessmentScope::Course(id) => (None, None, Some(id)),
    }
}

fn row_to_assessment(row: &rusqlite::Row<'_>) -> rusqlite::Result<Assessment> {
    let lesson_id: Option<String> = row.get(3)?;
    let module_id: Option<String> = row.get(4)?;
    let course_id: Option<String> = row.get(5)?;
    let scope = match (lesson_id, module_id, course_id) {
        (Some(id), None, None) => AssessmentScope::Lesson(id),
        (None, Some(id), None) => AssessmentScope::Module(id),
        (None, None, Some(id)) => AssessmentScope::Course(id),
        _ => {
            return Err(rusqlite::Error::FromSqlConversionFailure(
                3,
                rusqlite::types::Type::Null,
                Box::new(std::io::Error::other("invalid assessment scope")),
            ));
        }
    };
    let mode: String = row.get(9)?;
    Ok(Assessment {
        id: row.get(0)?,
        title: row.get(1)?,
        instructions: row.get(2)?,
        scope,
        difficulty: row.get(6)?,
        passing_score: row.get(7)?,
        time_limit_minutes: row.get(8)?,
        final_mode: mode == "final",
    })
}

fn row_to_question(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssessmentQuestion> {
    let kind: String = row.get(2)?;
    let question_type = QuestionType::parse(&kind).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(format!(
                "unknown assessment question type: {kind}"
            ))),
        )
    })?;
    let options: String = row.get(4)?;
    let options = serde_json::from_str(&options).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(error))
    })?;
    let correct: String = row.get(5)?;
    let correct_answer = serde_json::from_str(&correct).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(AssessmentQuestion {
        id: row.get(0)?,
        assessment_id: row.get(1)?,
        question_type,
        prompt: row.get(3)?,
        options,
        correct_answer,
        explanation: row.get(6)?,
        points: row.get(7)?,
        requires_manual_review: row.get(8)?,
        position: row.get(9)?,
    })
}

fn row_to_submission(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssessmentSubmission> {
    let raw_answers: String = row.get(3)?;
    let answers = serde_json::from_str(&raw_answers).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(AssessmentSubmission {
        id: row.get(0)?,
        assessment_id: row.get(1)?,
        status: row.get(2)?,
        answers,
        score: row.get(4)?,
        max_score: row.get(5)?,
        started_at: row.get(6)?,
        submitted_at: row.get(7)?,
        reviewed_at: row.get(8)?,
    })
}

fn row_to_evaluation(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssessmentEvaluation> {
    let evaluation_type_raw: String = row.get(3)?;
    let outcome_raw: String = row.get(4)?;
    let confidence_raw: String = row.get(5)?;
    let parse_error = |index, raw: &str| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(format!(
                "unknown assessment evaluation value: {raw}"
            ))),
        )
    };
    Ok(AssessmentEvaluation {
        id: row.get(0)?,
        submission_id: row.get(1)?,
        question_id: row.get(2)?,
        evaluation_type: EvaluationType::parse(&evaluation_type_raw)
            .ok_or_else(|| parse_error(3, &evaluation_type_raw))?,
        outcome: EvaluationOutcome::parse(&outcome_raw)
            .ok_or_else(|| parse_error(4, &outcome_raw))?,
        confidence: EvaluationConfidence::parse(&confidence_raw)
            .ok_or_else(|| parse_error(5, &confidence_raw))?,
        score: row.get(6)?,
        feedback: row.get(7)?,
        evaluated_at: row.get(8)?,
    })
}

fn answers_match(question_type: QuestionType, answer: &Value, expected: &Value) -> bool {
    if question_type == QuestionType::MultipleChoice {
        let (Some(answer), Some(expected)) = (answer.as_array(), expected.as_array()) else {
            return false;
        };
        let mut answer = answer.iter().map(Value::to_string).collect::<Vec<_>>();
        let mut expected = expected.iter().map(Value::to_string).collect::<Vec<_>>();
        answer.sort();
        expected.sort();
        answer == expected
    } else if matches!(
        question_type,
        QuestionType::ShortAnswer | QuestionType::Code | QuestionType::Mathematical
    ) {
        false
    } else if let (Some(answer), Some(expected)) = (answer.as_str(), expected.as_str()) {
        answer.trim().eq_ignore_ascii_case(expected.trim())
    } else {
        answer == expected
    }
}

fn next_id(prefix: &str) -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_SUBMISSION_ID.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{timestamp}-{sequence}", std::process::id())
}
