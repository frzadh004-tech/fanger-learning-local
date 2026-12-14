use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GenerationJobType {
    CourseBlueprint,
    LessonContent,
}

impl GenerationJobType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CourseBlueprint => "course_blueprint",
            Self::LessonContent => "lesson_content",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "course_blueprint" => Some(Self::CourseBlueprint),
            "lesson_content" => Some(Self::LessonContent),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GenerationStage {
    SubjectAnalysis,
    AcademicLevelDetection,
    PrerequisiteMapping,
    CourseBlueprint,
    BlueprintValidation,
    LearningOutcomeMapping,
    LessonPlanning,
    LessonContentGeneration,
    LessonValidation,
    Finalization,
}

impl GenerationStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SubjectAnalysis => "subject_analysis",
            Self::AcademicLevelDetection => "academic_level_detection",
            Self::PrerequisiteMapping => "prerequisite_mapping",
            Self::CourseBlueprint => "course_blueprint",
            Self::BlueprintValidation => "blueprint_validation",
            Self::LearningOutcomeMapping => "learning_outcome_mapping",
            Self::LessonPlanning => "lesson_planning",
            Self::LessonContentGeneration => "lesson_content_generation",
            Self::LessonValidation => "lesson_validation",
            Self::Finalization => "finalization",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "subject_analysis" => Some(Self::SubjectAnalysis),
            "academic_level_detection" => Some(Self::AcademicLevelDetection),
            "prerequisite_mapping" => Some(Self::PrerequisiteMapping),
            "course_blueprint" => Some(Self::CourseBlueprint),
            "blueprint_validation" => Some(Self::BlueprintValidation),
            "learning_outcome_mapping" => Some(Self::LearningOutcomeMapping),
            "lesson_planning" => Some(Self::LessonPlanning),
            "lesson_content_generation" => Some(Self::LessonContentGeneration),
            "lesson_validation" => Some(Self::LessonValidation),
            "finalization" => Some(Self::Finalization),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GenerationJobStatus {
    Queued,
    Running,
    Paused,
    Retrying,
    Failed,
    Completed,
    Cancelled,
}

impl GenerationJobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Retrying => "retrying",
            Self::Failed => "failed",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            "retrying" => Some(Self::Retrying),
            "failed" => Some(Self::Failed),
            "completed" => Some(Self::Completed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    pub fn can_resume(self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Paused | Self::Retrying | Self::Failed
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerationJob {
    pub id: String,
    pub course_id: Option<String>,
    pub lesson_id: Option<String>,
    pub job_type: GenerationJobType,
    pub stage: GenerationStage,
    pub status: GenerationJobStatus,
    pub progress: u32,
    pub total_items: u32,
    pub current_item: String,
    pub request_json: String,
    pub last_error: Option<String>,
    pub retry_count: u32,
    pub cancel_requested: bool,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerationCheckpoint {
    pub job_id: String,
    pub stage: GenerationStage,
    pub item_key: String,
    pub payload_json: String,
    pub persisted: bool,
    pub created_at: String,
}
