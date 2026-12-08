use crate::database::repositories::LessonSectionType;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct LessonContent {
    pub sections: Vec<LessonContentSection>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct LessonContentSection {
    pub title: String,
    #[serde(rename = "type")]
    pub section_type: String,
    pub content: String,
}

pub fn parse_lesson_content(response: &str) -> Result<LessonContent, String> {
    let response = response.trim();
    let json = if response.starts_with("```") {
        let body = response
            .strip_prefix("```json")
            .or_else(|| response.strip_prefix("```JSON"))
            .or_else(|| response.strip_prefix("```"))
            .ok_or("Could not read the lesson JSON code block")?;
        body.strip_suffix("```")
            .ok_or("The AI response ended before the lesson JSON block was closed")?
            .trim()
    } else {
        response
    };
    let content: LessonContent = serde_json::from_str(json)
        .map_err(|error| format!("Invalid generated lesson JSON: {error}"))?;
    validate_lesson_content(&content)?;
    Ok(content)
}

pub fn validate_lesson_content(content: &LessonContent) -> Result<(), String> {
    if content.sections.len() < 3 || content.sections.len() > 16 {
        return Err("A lesson draft must contain between 3 and 16 structured sections".into());
    }
    for section in &content.sections {
        if section.title.trim().is_empty() || section.title.chars().count() > 160 {
            return Err("Lesson section titles must contain 1 to 160 characters".into());
        }
        if LessonSectionType::from_key(&section.section_type).is_none() {
            return Err(format!(
                "Unsupported lesson section type: {}",
                section.section_type
            ));
        }
        if section.content.trim().is_empty() || section.content.chars().count() > 8_000 {
            return Err("Lesson section content must contain 1 to 8000 characters".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_sections_for_each_supported_section_type() {
        let types = [
            "text",
            "code",
            "terminal_lab",
            "math",
            "formula",
            "table",
            "resource",
            "exercise",
            "quiz",
            "summary",
        ];
        let sections = types
            .iter()
            .map(|section_type| {
                format!(
                    "{{\"title\":\"{section_type}\",\"type\":\"{section_type}\",\"content\":\"Content for {section_type}\"}}"
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let response = format!("{{\"sections\":[{sections}]}}");
        let parsed = parse_lesson_content(&response).unwrap();
        assert_eq!(parsed.sections.len(), types.len());
        assert_eq!(parsed.sections[1].section_type, "code");
    }

    #[test]
    fn rejects_unknown_types_and_truncated_json() {
        let invalid_type = r#"{"sections":[
          {"title":"1","type":"unknown","content":"x"},
          {"title":"2","type":"text","content":"x"},
          {"title":"3","type":"text","content":"x"}
        ]}"#;
        assert!(parse_lesson_content(invalid_type).is_err());
        assert!(parse_lesson_content(r#"{"sections":["#).is_err());
    }
}
