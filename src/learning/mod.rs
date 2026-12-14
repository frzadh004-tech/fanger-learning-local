//! Subject-independent learning contracts and built-in domain adapters.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LearningDomain {
    General,
    Programming,
    Mathematics,
    Language,
    Science,
    Engineering,
    GameDevelopment,
    Cybersecurity,
    CreativeArts,
    Professional,
}

impl LearningDomain {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Programming => "programming",
            Self::Mathematics => "mathematics",
            Self::Language => "language",
            Self::Science => "science",
            Self::Engineering => "engineering",
            Self::GameDevelopment => "game_development",
            Self::Cybersecurity => "cybersecurity",
            Self::CreativeArts => "creative_arts",
            Self::Professional => "professional",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "general" => Some(Self::General),
            "programming" => Some(Self::Programming),
            "mathematics" => Some(Self::Mathematics),
            "language" => Some(Self::Language),
            "science" => Some(Self::Science),
            "engineering" => Some(Self::Engineering),
            "game_development" => Some(Self::GameDevelopment),
            "cybersecurity" => Some(Self::Cybersecurity),
            "creative_arts" => Some(Self::CreativeArts),
            "professional" => Some(Self::Professional),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AcademicLevel {
    Beginner,
    Intermediate,
    Advanced,
}

impl AcademicLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Beginner => "beginner",
            Self::Intermediate => "intermediate",
            Self::Advanced => "advanced",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "beginner" => Some(Self::Beginner),
            "intermediate" => Some(Self::Intermediate),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum CognitiveLevel {
    Remember,
    #[default]
    Understand,
    Apply,
    Analyze,
    Evaluate,
    Create,
}

impl CognitiveLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remember => "remember",
            Self::Understand => "understand",
            Self::Apply => "apply",
            Self::Analyze => "analyze",
            Self::Evaluate => "evaluate",
            Self::Create => "create",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "remember" => Some(Self::Remember),
            "understand" => Some(Self::Understand),
            "apply" => Some(Self::Apply),
            "analyze" => Some(Self::Analyze),
            "evaluate" => Some(Self::Evaluate),
            "create" => Some(Self::Create),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LessonBlockType {
    Text,
    Code,
    TerminalLab,
    Math,
    Formula,
    Table,
    Resource,
    Exercise,
    Quiz,
    Summary,
}

impl LessonBlockType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Code => "code",
            Self::TerminalLab => "terminal_lab",
            Self::Math => "math",
            Self::Formula => "formula",
            Self::Table => "table",
            Self::Resource => "resource",
            Self::Exercise => "exercise",
            Self::Quiz => "quiz",
            Self::Summary => "summary",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct LearningOutcomeDraft {
    pub key: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub cognitive_level: CognitiveLevel,
    pub success_criteria: String,
    #[serde(default)]
    pub prerequisites: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct CourseBlueprint {
    pub subject: String,
    pub domain: LearningDomain,
    pub academic_level: AcademicLevel,
    pub outcomes: Vec<LearningOutcomeDraft>,
}

impl CourseBlueprint {
    pub fn validate(&self) -> Result<(), String> {
        validate_text(&self.subject, "Subject", 200)?;
        if self.outcomes.is_empty() || self.outcomes.len() > 100 {
            return Err("A course blueprint must contain between 1 and 100 outcomes".into());
        }

        let mut keys = HashSet::new();
        for outcome in &self.outcomes {
            validate_key(&outcome.key)?;
            validate_text(&outcome.title, "Outcome title", 200)?;
            validate_text(&outcome.description, "Outcome description", 1_000)?;
            validate_text(&outcome.success_criteria, "Outcome success criteria", 1_000)?;
            if !keys.insert(outcome.key.as_str()) {
                return Err(format!("Duplicate learning outcome key: {}", outcome.key));
            }
            if outcome.prerequisites.len() > 100 {
                return Err("An outcome cannot have more than 100 prerequisites".into());
            }
        }

        let by_key = self
            .outcomes
            .iter()
            .map(|outcome| (outcome.key.as_str(), outcome))
            .collect::<HashMap<_, _>>();
        let mut edges = HashMap::<&str, Vec<&str>>::new();
        for outcome in &self.outcomes {
            let mut unique_prerequisites = HashSet::new();
            for prerequisite in &outcome.prerequisites {
                if prerequisite == &outcome.key {
                    return Err(format!("Outcome {} cannot require itself", outcome.key));
                }
                if !by_key.contains_key(prerequisite.as_str()) {
                    return Err(format!(
                        "Unknown prerequisite {prerequisite} for outcome {}",
                        outcome.key
                    ));
                }
                if !unique_prerequisites.insert(prerequisite.as_str()) {
                    return Err(format!(
                        "Duplicate prerequisite {prerequisite} for outcome {}",
                        outcome.key
                    ));
                }
                edges
                    .entry(outcome.key.as_str())
                    .or_default()
                    .push(prerequisite.as_str());
            }
        }
        if has_prerequisite_cycle(&edges, keys.iter().copied()) {
            return Err("Learning outcome prerequisites cannot contain a cycle".into());
        }
        Ok(())
    }
}

pub trait SubjectAdapter: Send + Sync {
    fn domain(&self) -> LearningDomain;
    fn supported_blocks(&self) -> &'static [LessonBlockType];
    fn teaching_guidance(&self) -> &'static str;

    fn validate_blocks(&self, blocks: &[LessonBlockType]) -> Result<(), String> {
        for block in blocks {
            if !self.supported_blocks().contains(block) {
                return Err(format!(
                    "The {} adapter does not support {} lesson blocks",
                    self.domain().as_str(),
                    block.as_str()
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BuiltinSubjectAdapter {
    domain: LearningDomain,
}

impl Default for BuiltinSubjectAdapter {
    fn default() -> Self {
        Self::new(LearningDomain::General)
    }
}

impl BuiltinSubjectAdapter {
    pub fn new(domain: LearningDomain) -> Self {
        Self { domain }
    }
}

impl SubjectAdapter for BuiltinSubjectAdapter {
    fn domain(&self) -> LearningDomain {
        self.domain
    }

    fn supported_blocks(&self) -> &'static [LessonBlockType] {
        use LessonBlockType::*;

        match self.domain {
            LearningDomain::Programming | LearningDomain::GameDevelopment => &[
                Text,
                Code,
                TerminalLab,
                Table,
                Resource,
                Exercise,
                Quiz,
                Summary,
            ],
            LearningDomain::Mathematics => &[
                Text, Math, Formula, Table, Resource, Exercise, Quiz, Summary,
            ],
            LearningDomain::Language => &[Text, Table, Resource, Exercise, Quiz, Summary],
            LearningDomain::Science | LearningDomain::Engineering => &[
                Text,
                Code,
                TerminalLab,
                Math,
                Formula,
                Table,
                Resource,
                Exercise,
                Quiz,
                Summary,
            ],
            LearningDomain::Cybersecurity => &[
                Text,
                Code,
                TerminalLab,
                Table,
                Resource,
                Exercise,
                Quiz,
                Summary,
            ],
            LearningDomain::General
            | LearningDomain::CreativeArts
            | LearningDomain::Professional => &[
                Text,
                Code,
                TerminalLab,
                Math,
                Formula,
                Table,
                Resource,
                Exercise,
                Quiz,
                Summary,
            ],
        }
    }

    fn teaching_guidance(&self) -> &'static str {
        match self.domain {
            LearningDomain::Programming | LearningDomain::GameDevelopment => {
                "Use small runnable examples and explain code behavior; execution requires a separately approved sandbox."
            }
            LearningDomain::Mathematics => {
                "Show definitions, derivations, assumptions, and intermediate steps."
            }
            LearningDomain::Language => {
                "Balance vocabulary, grammar, reading, and learner-produced language practice."
            }
            LearningDomain::Science | LearningDomain::Engineering => {
                "Connect models to assumptions, units, evidence, and worked quantitative examples."
            }
            LearningDomain::Cybersecurity => {
                "Teach defensive concepts and authorized practice; do not target real systems."
            }
            LearningDomain::General
            | LearningDomain::CreativeArts
            | LearningDomain::Professional => {
                "Adapt examples and assessment to the discipline and learner's stated goal."
            }
        }
    }
}

fn validate_key(key: &str) -> Result<(), String> {
    validate_text(key, "Outcome key", 80)?;
    if !key
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err("Outcome keys may contain only ASCII letters, numbers, '.', '_' or '-'".into());
    }
    Ok(())
}

fn validate_text(value: &str, field: &str, max_chars: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{field} cannot be empty"));
    }
    if value.chars().count() > max_chars {
        return Err(format!("{field} exceeds {max_chars} characters"));
    }
    Ok(())
}

fn has_prerequisite_cycle<'a>(
    edges: &HashMap<&'a str, Vec<&'a str>>,
    mut keys: impl Iterator<Item = &'a str>,
) -> bool {
    fn visit<'a>(
        node: &'a str,
        edges: &HashMap<&'a str, Vec<&'a str>>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> bool {
        if visited.contains(node) {
            return false;
        }
        if !visiting.insert(node) {
            return true;
        }
        if edges.get(node).is_some_and(|prerequisites| {
            prerequisites
                .iter()
                .any(|key| visit(key, edges, visiting, visited))
        }) {
            return true;
        }
        visiting.remove(node);
        visited.insert(node);
        false
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    keys.any(|key| visit(key, edges, &mut visiting, &mut visited))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blueprint() -> CourseBlueprint {
        CourseBlueprint {
            subject: "Mathematics for AI".into(),
            domain: LearningDomain::Mathematics,
            academic_level: AcademicLevel::Beginner,
            outcomes: vec![
                LearningOutcomeDraft {
                    key: "vectors".into(),
                    title: "Represent vectors".into(),
                    description: "Describe vectors using coordinates.".into(),
                    cognitive_level: CognitiveLevel::Understand,
                    success_criteria: "Given three coordinate pairs, identify each vector and explain its direction.".into(),
                    prerequisites: vec![],
                },
                LearningOutcomeDraft {
                    key: "dot-product".into(),
                    title: "Compute dot products".into(),
                    description: "Compute and interpret a dot product.".into(),
                    cognitive_level: CognitiveLevel::Apply,
                    success_criteria: "Calculate the dot product of two vectors and correctly interpret its sign in a supplied example.".into(),
                    prerequisites: vec!["vectors".into()],
                },
            ],
        }
    }

    #[test]
    fn validates_outcome_prerequisites_and_rejects_cycles() {
        let mut course = blueprint();
        assert!(course.validate().is_ok());
        course.outcomes[0].prerequisites = vec!["dot-product".into()];
        assert!(course.validate().unwrap_err().contains("cycle"));
    }

    #[test]
    fn rejects_missing_or_duplicate_outcome_prerequisites() {
        let mut course = blueprint();
        course.outcomes[1].prerequisites = vec!["missing".into()];
        assert!(
            course
                .validate()
                .unwrap_err()
                .contains("Unknown prerequisite")
        );
        course.outcomes[1].prerequisites = vec!["vectors".into(), "vectors".into()];
        assert!(
            course
                .validate()
                .unwrap_err()
                .contains("Duplicate prerequisite")
        );
        course.outcomes[1].prerequisites.clear();
        course.outcomes[1].key = course.outcomes[0].key.clone();
        assert!(
            course
                .validate()
                .unwrap_err()
                .contains("Duplicate learning")
        );
    }

    #[test]
    fn requires_measurable_success_criteria_and_supports_cognitive_levels() {
        let mut course = blueprint();
        course.outcomes[0].success_criteria.clear();
        assert!(
            course
                .validate()
                .unwrap_err()
                .contains("success criteria cannot be empty")
        );
        assert_eq!(
            CognitiveLevel::parse("analyze"),
            Some(CognitiveLevel::Analyze)
        );
        assert_eq!(CognitiveLevel::Create.as_str(), "create");
    }

    #[test]
    fn subject_adapters_use_discipline_specific_blocks_and_guidance() {
        let mathematics = BuiltinSubjectAdapter::new(LearningDomain::Mathematics);
        assert!(
            mathematics
                .validate_blocks(&[LessonBlockType::Formula, LessonBlockType::Exercise])
                .is_ok()
        );
        assert!(
            mathematics
                .validate_blocks(&[LessonBlockType::Code])
                .unwrap_err()
                .contains("does not support code")
        );
        assert!(mathematics.teaching_guidance().contains("derivations"));

        let cybersecurity = BuiltinSubjectAdapter::new(LearningDomain::Cybersecurity);
        assert!(cybersecurity.teaching_guidance().contains("authorized"));
    }
}
