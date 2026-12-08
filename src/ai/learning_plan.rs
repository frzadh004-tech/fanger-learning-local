use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LearningPlan {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "beginner")]
    pub difficulty: String,
    #[serde(default = "persian")]
    pub language: String,
    #[serde(default)]
    pub estimated_hours: f64,
    pub modules: Vec<PlanModule>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PlanModule {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub chapters: Vec<PlanChapter>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PlanChapter {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub lessons: Vec<PlanLesson>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PlanLesson {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub objectives: Vec<String>,
    #[serde(default)]
    pub prerequisites: Vec<String>,
    #[serde(default = "default_minutes")]
    pub estimated_minutes: i64,
    #[serde(default)]
    pub content: String,
}

pub fn parse_learning_plan(response: &str) -> Result<LearningPlan, String> {
    let response = response.trim();
    let json = if response.starts_with("```") {
        let body = response
            .strip_prefix("```json")
            .or_else(|| response.strip_prefix("```JSON"))
            .or_else(|| response.strip_prefix("```"))
            .ok_or("Could not read the JSON code block")?;
        body.strip_suffix("```")
            .ok_or("The AI response ended before the JSON code block was closed")?
            .trim()
    } else {
        response
    };
    let plan: LearningPlan =
        serde_json::from_str(json).map_err(|error| format!("Invalid course plan JSON: {error}"))?;
    validate_learning_plan(&plan)?;
    Ok(plan)
}

pub fn validate_learning_plan(plan: &LearningPlan) -> Result<(), String> {
    validate_text(&plan.title, "Course title", 160)?;
    if plan.description.chars().count() > 2_000 {
        return Err("Course description is too long".into());
    }
    if !matches!(
        plan.difficulty.as_str(),
        "beginner" | "intermediate" | "advanced"
    ) {
        return Err("Course difficulty must be beginner, intermediate, or advanced".into());
    }
    if !matches!(plan.language.as_str(), "fa" | "en") {
        return Err("Course language must be fa or en".into());
    }
    if !plan.estimated_hours.is_finite() || !(0.0..=10_000.0).contains(&plan.estimated_hours) {
        return Err("Estimated course hours must be between 0 and 10000".into());
    }
    if plan.modules.is_empty() || plan.modules.len() > 12 {
        return Err("A course plan must contain between 1 and 12 modules".into());
    }
    let mut total_lessons = 0usize;
    for module in &plan.modules {
        validate_text(&module.title, "Module title", 160)?;
        if module.description.chars().count() > 2_000 {
            return Err("Module description is too long".into());
        }
        if module.chapters.is_empty() || module.chapters.len() > 12 {
            return Err("Each module must contain between 1 and 12 chapters".into());
        }
        for chapter in &module.chapters {
            validate_text(&chapter.title, "Chapter title", 160)?;
            if chapter.description.chars().count() > 2_000 {
                return Err("Chapter description is too long".into());
            }
            if chapter.lessons.is_empty() || chapter.lessons.len() > 16 {
                return Err("Each chapter must contain between 1 and 16 lessons".into());
            }
            total_lessons += chapter.lessons.len();
            for lesson in &chapter.lessons {
                validate_text(&lesson.title, "Lesson title", 160)?;
                if lesson.description.chars().count() > 2_000
                    || lesson.content.chars().count() > 8_000
                {
                    return Err("Lesson text is too long".into());
                }
                if !(1..=600).contains(&lesson.estimated_minutes) {
                    return Err("Lesson duration must be between 1 and 600 minutes".into());
                }
                if lesson.objectives.len() > 12 || lesson.prerequisites.len() > 24 {
                    return Err(
                        "Lesson objectives or prerequisites exceed the supported limit".into(),
                    );
                }
                for objective in &lesson.objectives {
                    validate_text(objective, "Lesson objective", 400)?;
                }
            }
        }
    }
    if total_lessons > 240 {
        return Err("A course plan cannot contain more than 240 lessons".into());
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

fn beginner() -> String {
    "beginner".into()
}

fn persian() -> String {
    "fa".into()
}

fn default_minutes() -> i64 {
    20
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_plan() -> &'static str {
        r#"{
          "title": "Mathematics for AI",
          "description": "A progressive course.",
          "difficulty": "beginner",
          "language": "en",
          "estimated_hours": 20,
          "modules": [{
            "title": "Foundations",
            "chapters": [{
              "title": "Numbers",
              "lessons": [{
                "title": "Vectors",
                "objectives": ["Represent a vector"],
                "estimated_minutes": 20
              }]
            }]
          }]
        }"#
    }

    #[test]
    fn parses_json_and_fenced_json_course_plans() {
        let parsed = parse_learning_plan(valid_plan()).unwrap();
        assert_eq!(parsed.title, "Mathematics for AI");
        assert_eq!(parsed.modules[0].chapters[0].lessons[0].title, "Vectors");

        let fenced = format!("```json\n{}\n```", valid_plan());
        assert_eq!(
            parse_learning_plan(&fenced).unwrap().title,
            "Mathematics for AI"
        );
    }

    #[test]
    fn rejects_empty_or_unbounded_curricula() {
        let mut invalid = parse_learning_plan(valid_plan()).unwrap();
        invalid.modules.clear();
        assert!(
            validate_learning_plan(&invalid)
                .unwrap_err()
                .contains("between 1 and 12 modules")
        );
        assert!(parse_learning_plan("not JSON").is_err());
    }

    #[test]
    fn defaults_legacy_plan_language_to_persian_and_accepts_english() {
        let persian = valid_plan().replace("\"language\": \"en\",", "");
        assert_eq!(parse_learning_plan(&persian).unwrap().language, "fa");
        assert_eq!(parse_learning_plan(valid_plan()).unwrap().language, "en");

        let unsupported = valid_plan().replace("\"en\"", "\"fr\"");
        assert!(
            validate_learning_plan(&serde_json::from_str::<LearningPlan>(&unsupported).unwrap())
                .is_err()
        );
    }
}
