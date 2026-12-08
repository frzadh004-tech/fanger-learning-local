use crate::database::repositories::QuestionType;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AssessmentDraft {
    pub title: String,
    pub instructions: String,
    pub difficulty: String,
    pub questions: Vec<AssessmentDraftQuestion>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AssessmentDraftQuestion {
    pub question: String,
    #[serde(rename = "type")]
    pub question_type: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub correct_answer: Option<serde_json::Value>,
    pub rubric: String,
    pub explanation: String,
    pub difficulty: String,
    pub learning_objective: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationResult {
    Correct,
    PartiallyCorrect,
    Incorrect,
    Inconclusive,
}

impl EvaluationResult {
    pub fn label(self) -> &'static str {
        match self {
            Self::Correct => "Correct",
            Self::PartiallyCorrect => "Partially correct",
            Self::Incorrect => "Incorrect",
            Self::Inconclusive => "Inconclusive",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationConfidence {
    High,
    Medium,
    Low,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationStatus {
    Completed,
    Inconclusive,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SuggestedAction {
    Continue,
    Reinforce,
    Retry,
    Inconclusive,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct EvaluationResponse {
    pub status: EvaluationStatus,
    pub result: EvaluationResult,
    pub confidence: EvaluationConfidence,
    pub explanation: String,
    #[serde(default)]
    pub mistakes: Vec<String>,
    #[serde(default)]
    pub missing_concepts: Vec<String>,
    #[serde(default)]
    pub hints: Vec<String>,
    pub suggested_action: SuggestedAction,
    pub score: Option<f64>,
}

impl EvaluationResponse {
    pub fn validate(&self) -> Result<(), String> {
        let value = self.explanation.as_str();
        if value.trim().is_empty() || value.chars().count() > 5_000 {
            return Err("Explanation must contain 1 to 5000 characters".into());
        }
        for values in [&self.mistakes, &self.missing_concepts, &self.hints] {
            if values.len() > 12
                || values
                    .iter()
                    .any(|value| value.trim().is_empty() || value.chars().count() > 1_000)
            {
                return Err(
                    "Evaluation lists must contain at most 12 concise, non-empty items".into(),
                );
            }
        }
        if self
            .score
            .is_some_and(|score| !score.is_finite() || !(0.0..=1.0).contains(&score))
        {
            return Err("Evaluation score must be between 0 and 1".into());
        }
        if (self.result == EvaluationResult::Inconclusive
            || self.confidence == EvaluationConfidence::Low)
            && self.score.is_some()
        {
            return Err("Inconclusive or low-confidence evaluations cannot include a score".into());
        }
        if self.suggested_action == SuggestedAction::Inconclusive
            && self.result != EvaluationResult::Inconclusive
        {
            return Err("An inconclusive action requires an inconclusive result".into());
        }
        if (self.status == EvaluationStatus::Inconclusive)
            != (self.result == EvaluationResult::Inconclusive)
        {
            return Err("Evaluation status and result must agree on inconclusive outcomes".into());
        }
        Ok(())
    }

    pub fn normalized_score(&self) -> Option<f64> {
        self.score
    }

    pub fn feedback_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|error| error.to_string())
    }

    pub fn result_label(&self) -> &'static str {
        self.result.label()
    }
}

pub fn parse_assessment_draft(response: &str) -> Result<AssessmentDraft, String> {
    let response = strip_json_fence(response)?;
    let draft: AssessmentDraft = serde_json::from_str(response)
        .map_err(|error| format!("Invalid assessment JSON: {error}"))?;
    validate_assessment_draft(&draft)?;
    Ok(draft)
}

pub fn validate_assessment_draft(draft: &AssessmentDraft) -> Result<(), String> {
    if draft.title.trim().is_empty() || draft.title.chars().count() > 160 {
        return Err("Assessment title must contain 1 to 160 characters".into());
    }
    if draft.instructions.trim().is_empty() || draft.instructions.chars().count() > 2_000 {
        return Err("Assessment instructions must contain 1 to 2000 characters".into());
    }
    if !matches!(
        draft.difficulty.as_str(),
        "beginner" | "intermediate" | "advanced"
    ) {
        return Err("Assessment difficulty must be beginner, intermediate, or advanced".into());
    }
    if !(1..=20).contains(&draft.questions.len()) {
        return Err("An assessment draft must contain between 1 and 20 questions".into());
    }
    for question in &draft.questions {
        if question.question.trim().is_empty() || question.question.chars().count() > 2_000 {
            return Err("Question text must contain 1 to 2000 characters".into());
        }
        let question_type = parse_question_type(&question.question_type)?;
        if question.rubric.trim().is_empty() || question.rubric.chars().count() > 2_000 {
            return Err("Every question requires a concise grading rubric".into());
        }
        if question.explanation.trim().is_empty() || question.explanation.chars().count() > 2_000 {
            return Err("Every question requires an explanation".into());
        }
        if !matches!(
            question.difficulty.as_str(),
            "beginner" | "intermediate" | "advanced"
        ) {
            return Err("Question difficulty must be beginner, intermediate, or advanced".into());
        }
        if question.learning_objective.trim().is_empty()
            || question.learning_objective.chars().count() > 500
        {
            return Err("Every question must identify a learning objective".into());
        }
        if question_type == QuestionType::SingleChoice
            && (question.options.len() < 2 || question.options.len() > 8)
        {
            return Err("Single-choice questions require 2 to 8 options".into());
        }
        if question_type == QuestionType::TrueFalse
            && question.options != ["true".to_string(), "false".to_string()]
        {
            return Err("True/false questions must provide true and false options".into());
        }
        if matches!(question_type, QuestionType::ShortAnswer) && !question.options.is_empty() {
            return Err("Open-ended questions must not include options".into());
        }
        if question
            .options
            .iter()
            .any(|option| option.trim().is_empty() || option.chars().count() > 500)
        {
            return Err("Options must contain 1 to 500 characters".into());
        }
        let objective = question_type != QuestionType::ShortAnswer;
        if objective && question.correct_answer.is_none() {
            return Err("Objective questions require a deterministic correct answer".into());
        }
        if !objective && question.correct_answer.is_some() {
            return Err("Open-ended answers must be evaluated using their rubric".into());
        }
        if let Some(answer) = &question.correct_answer {
            match question_type {
                QuestionType::SingleChoice
                    if !question
                        .options
                        .iter()
                        .any(|option| answer.as_str().is_some_and(|answer| answer == option)) =>
                {
                    return Err("Single-choice correct answer must match one option".into());
                }
                QuestionType::TrueFalse if !answer.is_boolean() => {
                    return Err("True/false correct answer must be a boolean".into());
                }
                _ => {}
            }
        }
    }
    Ok(())
}

pub fn parse_evaluation(response: &str) -> Result<EvaluationResponse, String> {
    let response = strip_json_fence(response)?;
    let result: EvaluationResponse = serde_json::from_str(response)
        .map_err(|error| format!("Invalid structured evaluation: {error}"))?;
    result.validate()?;
    Ok(result)
}

fn strip_json_fence(response: &str) -> Result<&str, String> {
    let response = response.trim();
    if response.starts_with("```") {
        let body = response
            .strip_prefix("```json")
            .or_else(|| response.strip_prefix("```JSON"))
            .or_else(|| response.strip_prefix("```"))
            .ok_or("Could not read the JSON code block")?;
        Ok(body
            .strip_suffix("```")
            .ok_or("The JSON code block was not closed")?
            .trim())
    } else {
        Ok(response)
    }
}

pub fn parse_question_type(value: &str) -> Result<QuestionType, String> {
    match value {
        "multiple_choice" | "single_choice" => Ok(QuestionType::SingleChoice),
        "true_false" => Ok(QuestionType::TrueFalse),
        "short_answer" | "open_ended" => Ok(QuestionType::ShortAnswer),
        _ => Err(format!("Unsupported generated question type: {value}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_assessment() -> AssessmentDraft {
        AssessmentDraft {
            title: "Borrowing check".into(),
            instructions: "Answer from the lesson.".into(),
            difficulty: "beginner".into(),
            questions: vec![
                AssessmentDraftQuestion {
                    question: "Can a reference read the value?".into(),
                    question_type: "true_false".into(),
                    options: vec!["true".into(), "false".into()],
                    correct_answer: Some(serde_json::Value::Bool(true)),
                    rubric: "Choose true.".into(),
                    explanation: "Shared references can read.".into(),
                    difficulty: "beginner".into(),
                    learning_objective: "Explain shared borrowing.".into(),
                },
                AssessmentDraftQuestion {
                    question: "Explain the rule.".into(),
                    question_type: "open_ended".into(),
                    options: Vec::new(),
                    correct_answer: None,
                    rubric: "Mention ownership remains with the owner.".into(),
                    explanation: "Borrowing grants temporary access.".into(),
                    difficulty: "beginner".into(),
                    learning_objective: "Explain ownership.".into(),
                },
            ],
        }
    }

    #[test]
    fn validates_structured_quiz_and_rejects_missing_objective_answers() {
        validate_assessment_draft(&valid_assessment()).unwrap();
        let mut invalid = valid_assessment();
        invalid.questions[0].correct_answer = None;
        assert!(validate_assessment_draft(&invalid).is_err());
    }

    #[test]
    fn parses_and_validates_evaluation_scores_and_malformed_output() {
        let good = r#"{"status":"completed","result":"partially_correct","confidence":"high","explanation":"Good start.","mistakes":[],"missing_concepts":["shared access"],"hints":["Mention who owns the value."],"suggested_action":"reinforce","score":0.5}"#;
        let parsed = parse_evaluation(good).unwrap();
        assert_eq!(parsed.result, EvaluationResult::PartiallyCorrect);
        assert!(parse_evaluation("{bad").is_err());
        let invalid_score = good.replace("\"score\":0.5", "\"score\":1.2");
        assert!(parse_evaluation(&invalid_score).is_err());
    }
}
