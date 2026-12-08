use super::{DatabaseError, validate_position, validate_required};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonSectionType {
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

impl LessonSectionType {
    fn as_str(self) -> &'static str {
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

    fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "code" => Some(Self::Code),
            "terminal_lab" => Some(Self::TerminalLab),
            "math" => Some(Self::Math),
            "formula" => Some(Self::Formula),
            "table" => Some(Self::Table),
            "resource" => Some(Self::Resource),
            "exercise" => Some(Self::Exercise),
            "quiz" => Some(Self::Quiz),
            "summary" => Some(Self::Summary),
            _ => None,
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        Self::parse(value)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Explanation",
            Self::Code => "Code example",
            Self::TerminalLab => "Terminal lab instructions",
            Self::Math => "Mathematical explanation",
            Self::Formula => "Formula",
            Self::Table => "Table",
            Self::Resource => "Resource",
            Self::Exercise => "Exercise",
            Self::Quiz => "Quiz",
            Self::Summary => "Summary",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LessonSection {
    pub id: String,
    pub lesson_id: String,
    pub title: String,
    pub section_type: LessonSectionType,
    pub content: String,
    pub position: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LessonSectionDraft {
    pub id: String,
    pub lesson_id: String,
    pub title: String,
    pub section_type: LessonSectionType,
    pub content: String,
    pub position: i64,
}

impl LessonSectionDraft {
    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Draft section ID")?;
        validate_required(&self.lesson_id, "Lesson ID")?;
        validate_required(&self.title, "Draft section title")?;
        validate_position(self.position)
    }
}

impl LessonSection {
    fn validate(&self) -> Result<(), DatabaseError> {
        validate_required(&self.id, "Section ID")?;
        validate_required(&self.lesson_id, "Lesson ID")?;
        validate_required(&self.title, "Section title")?;
        validate_position(self.position)
    }
}

pub struct LessonSectionsRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> LessonSectionsRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn create(&self, section: &LessonSection) -> Result<(), DatabaseError> {
        section.validate()?;
        self.connection.execute(
            "INSERT INTO lesson_sections (id, lesson_id, title, section_type, content, position) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                section.id,
                section.lesson_id,
                section.title,
                section.section_type.as_str(),
                section.content,
                section.position
            ],
        )?;
        Ok(())
    }

    pub fn create_draft(&self, section: &LessonSectionDraft) -> Result<(), DatabaseError> {
        section.validate()?;
        self.connection.execute(
            "INSERT INTO lesson_section_drafts
             (id, lesson_id, title, section_type, content, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                section.id,
                section.lesson_id,
                section.title,
                section.section_type.as_str(),
                section.content,
                section.position
            ],
        )?;
        Ok(())
    }

    pub fn get_draft(&self, id: &str) -> Result<Option<LessonSectionDraft>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, title, section_type, content, position
                 FROM lesson_section_drafts WHERE id = ?1",
                [id],
                row_to_draft,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_drafts_for_lesson(
        &self,
        lesson_id: &str,
    ) -> Result<Vec<LessonSectionDraft>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, lesson_id, title, section_type, content, position
             FROM lesson_section_drafts WHERE lesson_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map([lesson_id], row_to_draft)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn delete_draft(&self, id: &str) -> Result<bool, DatabaseError> {
        let changed = self
            .connection
            .execute("DELETE FROM lesson_section_drafts WHERE id = ?1", [id])?;
        Ok(changed != 0)
    }

    pub fn get(&self, id: &str) -> Result<Option<LessonSection>, DatabaseError> {
        self.connection
            .query_row(
                "SELECT id, lesson_id, title, section_type, content, position \
                 FROM lesson_sections WHERE id = ?1",
                [id],
                row_to_section,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    pub fn list_for_lesson(&self, lesson_id: &str) -> Result<Vec<LessonSection>, DatabaseError> {
        let mut statement = self.connection.prepare(
            "SELECT id, lesson_id, title, section_type, content, position \
             FROM lesson_sections WHERE lesson_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map([lesson_id], row_to_section)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }

    pub fn update(&self, section: &LessonSection) -> Result<bool, DatabaseError> {
        section.validate()?;
        let changed = self.connection.execute(
            "UPDATE lesson_sections SET lesson_id = ?2, title = ?3, section_type = ?4, \
             content = ?5, position = ?6, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            params![
                section.id,
                section.lesson_id,
                section.title,
                section.section_type.as_str(),
                section.content,
                section.position
            ],
        )?;
        Ok(changed != 0)
    }

    pub fn delete(&self, id: &str) -> Result<bool, DatabaseError> {
        let changed = self.connection.execute(
            "DELETE FROM lesson_sections
             WHERE id = ?1
               AND NOT EXISTS (
                 SELECT 1 FROM lesson_bookmarks WHERE section_id = ?1
               )",
            [id],
        )?;
        if changed == 0 {
            let exists: bool = self.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM lesson_sections WHERE id = ?1)",
                [id],
                |row| row.get(0),
            )?;
            if exists {
                return Err(DatabaseError::InvalidData(
                    "Section has a bookmark. Remove the bookmark before deleting the section."
                        .into(),
                ));
            }
        }
        Ok(changed != 0)
    }
}

fn row_to_section(row: &rusqlite::Row<'_>) -> rusqlite::Result<LessonSection> {
    let raw_type: String = row.get(3)?;
    let section_type = LessonSectionType::parse(&raw_type).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(format!(
                "unknown lesson section type: {raw_type}"
            ))),
        )
    })?;
    Ok(LessonSection {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        title: row.get(2)?,
        section_type,
        content: row.get(4)?,
        position: row.get(5)?,
    })
}

fn row_to_draft(row: &rusqlite::Row<'_>) -> rusqlite::Result<LessonSectionDraft> {
    let section_type: String = row.get(3)?;
    Ok(LessonSectionDraft {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        title: row.get(2)?,
        section_type: LessonSectionType::parse(&section_type).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                3,
                rusqlite::types::Type::Text,
                "unknown lesson section type".into(),
            )
        })?,
        content: row.get(4)?,
        position: row.get(5)?,
    })
}
