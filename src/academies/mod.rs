use crate::database::{
    Database, DatabaseError,
    repositories::{Academy, Chapter, Course, LearningModule, Lesson},
};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_CATALOG_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogLocation {
    Academies,
    Courses { academy_id: String },
    Modules { course_id: String },
    Chapters { module_id: String },
    Lessons { chapter_id: String },
    Lesson { lesson_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub details: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogView {
    pub heading: String,
    pub items: Vec<CatalogItem>,
    pub context_details: Vec<String>,
    pub selected_details: Vec<String>,
    pub empty_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogForm {
    kind: CatalogEntityKind,
    id: Option<String>,
    parent_id: Option<String>,
    pub fields: Vec<String>,
    pub active_field: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CatalogEntityKind {
    Academy,
    Course,
    Module,
    Chapter,
    Lesson,
}

impl CatalogEntityKind {
    fn title(self) -> &'static str {
        match self {
            Self::Academy => "Academy",
            Self::Course => "Course",
            Self::Module => "Module",
            Self::Chapter => "Chapter",
            Self::Lesson => "Lesson",
        }
    }

    fn field_labels(self) -> &'static [&'static str] {
        match self {
            Self::Academy => &["Code", "Title", "Description"],
            Self::Course => &[
                "Title",
                "Description",
                "Difficulty (beginner/intermediate/advanced)",
                "Language",
                "Estimated hours",
            ],
            Self::Module => &["Title", "Description"],
            Self::Chapter => &["Title", "Description"],
            Self::Lesson => &["Title", "Estimated minutes"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CatalogFrame {
    location: CatalogLocation,
    selected: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAcademyDelete {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogState {
    pub location: CatalogLocation,
    pub selected: usize,
    history: Vec<CatalogFrame>,
    pub form: Option<CatalogForm>,
    pub pending_delete: Option<PendingAcademyDelete>,
}

impl Default for CatalogState {
    fn default() -> Self {
        Self {
            location: CatalogLocation::Academies,
            selected: 0,
            history: Vec::new(),
            form: None,
            pending_delete: None,
        }
    }
}

impl CatalogState {
    pub fn reset_to(&mut self, location: CatalogLocation) {
        self.location = location;
        self.selected = 0;
        self.history.clear();
    }

    pub fn view(&self, database: &Database, search: &str) -> Result<CatalogView, DatabaseError> {
        let (heading, mut items, context_details): (String, Vec<CatalogItem>, Vec<String>) =
            match &self.location {
                CatalogLocation::Academies => {
                    let items = database
                        .academies()
                        .list()?
                        .into_iter()
                        .map(academy_item)
                        .collect();
                    ("Academies".to_string(), items, Vec::new())
                }
                CatalogLocation::Courses { academy_id } => {
                    let academy = required_academy(database, academy_id)?;
                    let heading = format!("Courses / {} · {}", academy.code, academy.title);
                    let context_details = non_empty_details(&academy.description);
                    let items = database
                        .courses()
                        .list_for_academy(academy_id)?
                        .into_iter()
                        .map(course_item)
                        .collect();
                    (heading, items, context_details)
                }
                CatalogLocation::Modules { course_id } => {
                    let course = required_course(database, course_id)?;
                    let heading = format!("Modules / {}", course.title);
                    let mut context_details = non_empty_details(&course.description);
                    context_details.push(format!("Difficulty: {}", course.difficulty));
                    context_details.push(format!("Language: {}", course.language));
                    context_details
                        .push(format!("Estimated time: {} hours", course.estimated_hours));
                    let items = database
                        .modules()
                        .list_for_course(course_id)?
                        .into_iter()
                        .map(module_item)
                        .collect();
                    (heading, items, context_details)
                }
                CatalogLocation::Chapters { module_id } => {
                    let module = required_module(database, module_id)?;
                    let heading = format!("Chapters / {}", module.title);
                    let context_details = non_empty_details(&module.description);
                    let items = database
                        .chapters()
                        .list_for_module(module_id)?
                        .into_iter()
                        .map(chapter_item)
                        .collect();
                    (heading, items, context_details)
                }
                CatalogLocation::Lessons { chapter_id } => {
                    let chapter = required_chapter(database, chapter_id)?;
                    let heading = format!("Lessons / {}", chapter.title);
                    let context_details = non_empty_details(&chapter.description);
                    let items = database
                        .lessons()
                        .list_for_chapter(chapter_id)?
                        .into_iter()
                        .map(lesson_item)
                        .collect();
                    (heading, items, context_details)
                }
                CatalogLocation::Lesson { lesson_id } => {
                    let lesson = required_lesson(database, lesson_id)?;
                    let mut details = vec![format!(
                        "Estimated time: {} minutes",
                        lesson.estimated_minutes
                    )];
                    if !lesson.objectives.is_empty() {
                        details.push("Objectives:".into());
                        details.extend(lesson.objectives);
                    }
                    if !lesson.content.trim().is_empty() {
                        details.push(String::new());
                        details.push(lesson.content);
                    } else {
                        details.push("No lesson content has been added.".into());
                    }
                    return Ok(CatalogView {
                        heading: format!("Lesson / {}", lesson.title),
                        items: Vec::new(),
                        context_details: Vec::new(),
                        selected_details: details,
                        empty_message: None,
                    });
                }
            };

        if !search.is_empty() {
            let query = search.to_lowercase();
            items.retain(|item| {
                item.title.to_lowercase().contains(&query)
                    || item.subtitle.to_lowercase().contains(&query)
                    || item
                        .details
                        .iter()
                        .any(|detail| detail.to_lowercase().contains(&query))
            });
        }
        let selected_details = items
            .get(self.selected.min(items.len().saturating_sub(1)))
            .map(|item| item.details.clone())
            .unwrap_or_default();
        let empty_message = items.is_empty().then(|| {
            if search.is_empty() {
                match &self.location {
                    CatalogLocation::Academies => {
                        "No academic content has been added yet. Press N to create your first academy."
                            .into()
                    }
                    _ => "No academic content has been added at this level. Press N to add an item."
                        .into(),
                }
            } else {
                "No catalog entries match your search.".into()
            }
        });
        Ok(CatalogView {
            heading,
            items,
            context_details,
            selected_details,
            empty_message,
        })
    }

    pub fn move_selection(
        &mut self,
        database: &Database,
        search: &str,
        delta: isize,
    ) -> Result<(), DatabaseError> {
        let length = self.view(database, search)?.items.len();
        self.selected = if delta < 0 {
            self.selected.saturating_sub(delta.unsigned_abs())
        } else {
            self.selected
                .saturating_add(delta as usize)
                .min(length.saturating_sub(1))
        };
        Ok(())
    }

    pub fn select_id(
        &mut self,
        database: &Database,
        search: &str,
        id: &str,
    ) -> Result<(), DatabaseError> {
        let view = self.view(database, search)?;
        if let Some(index) = view.items.iter().position(|item| item.id == id) {
            self.selected = index;
        }
        Ok(())
    }

    pub fn open_selected(
        &mut self,
        database: &Database,
        search: &str,
    ) -> Result<bool, DatabaseError> {
        let view = self.view(database, search)?;
        let Some(item) = view.items.get(self.selected).cloned() else {
            return Ok(false);
        };
        let next = match &self.location {
            CatalogLocation::Academies => CatalogLocation::Courses {
                academy_id: item.id,
            },
            CatalogLocation::Courses { .. } => CatalogLocation::Modules { course_id: item.id },
            CatalogLocation::Modules { .. } => CatalogLocation::Chapters { module_id: item.id },
            CatalogLocation::Chapters { .. } => CatalogLocation::Lessons {
                chapter_id: item.id,
            },
            CatalogLocation::Lessons { .. } => CatalogLocation::Lesson { lesson_id: item.id },
            CatalogLocation::Lesson { .. } => return Ok(false),
        };
        self.history.push(CatalogFrame {
            location: self.location.clone(),
            selected: self.selected,
        });
        self.location = next;
        self.selected = 0;
        Ok(true)
    }

    pub fn back(&mut self) -> bool {
        if let Some(frame) = self.history.pop() {
            self.location = frame.location;
            self.selected = frame.selected;
            true
        } else {
            false
        }
    }

    pub fn create_form(&mut self) {
        let (kind, parent_id) = match &self.location {
            CatalogLocation::Academies => (CatalogEntityKind::Academy, None),
            CatalogLocation::Courses { academy_id } => {
                (CatalogEntityKind::Course, Some(academy_id.clone()))
            }
            CatalogLocation::Modules { course_id } => {
                (CatalogEntityKind::Module, Some(course_id.clone()))
            }
            CatalogLocation::Chapters { module_id } => {
                (CatalogEntityKind::Chapter, Some(module_id.clone()))
            }
            CatalogLocation::Lessons { chapter_id } => {
                (CatalogEntityKind::Lesson, Some(chapter_id.clone()))
            }
            CatalogLocation::Lesson { .. } => return,
        };
        self.form = Some(CatalogForm {
            kind,
            id: None,
            parent_id,
            fields: match kind {
                CatalogEntityKind::Course => {
                    vec![
                        String::new(),
                        String::new(),
                        "beginner".into(),
                        "en".into(),
                        "0".into(),
                    ]
                }
                CatalogEntityKind::Lesson => vec![String::new(), "0".into()],
                _ => vec![String::new(); kind.field_labels().len()],
            },
            active_field: 0,
        });
    }

    pub fn edit_selected(
        &mut self,
        database: &Database,
        search: &str,
    ) -> Result<bool, DatabaseError> {
        let (kind, id) = match &self.location {
            CatalogLocation::Lesson { lesson_id } => (CatalogEntityKind::Lesson, lesson_id.clone()),
            CatalogLocation::Academies => {
                let Some(item) = self
                    .view(database, search)?
                    .items
                    .get(self.selected)
                    .cloned()
                else {
                    return Ok(false);
                };
                (CatalogEntityKind::Academy, item.id)
            }
            CatalogLocation::Courses { .. } => {
                let Some(item) = self
                    .view(database, search)?
                    .items
                    .get(self.selected)
                    .cloned()
                else {
                    return Ok(false);
                };
                (CatalogEntityKind::Course, item.id)
            }
            CatalogLocation::Modules { .. } => {
                let Some(item) = self
                    .view(database, search)?
                    .items
                    .get(self.selected)
                    .cloned()
                else {
                    return Ok(false);
                };
                (CatalogEntityKind::Module, item.id)
            }
            CatalogLocation::Chapters { .. } => {
                let Some(item) = self
                    .view(database, search)?
                    .items
                    .get(self.selected)
                    .cloned()
                else {
                    return Ok(false);
                };
                (CatalogEntityKind::Chapter, item.id)
            }
            CatalogLocation::Lessons { .. } => {
                let Some(item) = self
                    .view(database, search)?
                    .items
                    .get(self.selected)
                    .cloned()
                else {
                    return Ok(false);
                };
                (CatalogEntityKind::Lesson, item.id)
            }
        };
        let fields = match kind {
            CatalogEntityKind::Academy => {
                let Some(entity) = database.academies().get(&id)? else {
                    return Ok(false);
                };
                vec![entity.code, entity.title, entity.description]
            }
            CatalogEntityKind::Course => {
                let Some(entity) = database.courses().get(&id)? else {
                    return Ok(false);
                };
                vec![
                    entity.title,
                    entity.description,
                    entity.difficulty,
                    entity.language,
                    entity.estimated_hours.to_string(),
                ]
            }
            CatalogEntityKind::Module => {
                let Some(entity) = database.modules().get(&id)? else {
                    return Ok(false);
                };
                vec![entity.title, entity.description]
            }
            CatalogEntityKind::Chapter => {
                let Some(entity) = database.chapters().get(&id)? else {
                    return Ok(false);
                };
                vec![entity.title, entity.description]
            }
            CatalogEntityKind::Lesson => {
                let Some(entity) = database.lessons().get(&id)? else {
                    return Ok(false);
                };
                vec![entity.title, entity.estimated_minutes.to_string()]
            }
        };
        self.form = Some(CatalogForm {
            kind,
            id: Some(id),
            parent_id: None,
            fields,
            active_field: 0,
        });
        Ok(true)
    }

    pub fn request_academy_delete(
        &mut self,
        database: &Database,
        search: &str,
    ) -> Result<bool, DatabaseError> {
        if !matches!(&self.location, CatalogLocation::Academies) {
            return Ok(false);
        }
        let Some(item) = self
            .view(database, search)?
            .items
            .get(self.selected)
            .cloned()
        else {
            return Ok(false);
        };
        self.pending_delete = Some(PendingAcademyDelete {
            id: item.id,
            title: item.title,
        });
        Ok(true)
    }

    pub fn confirm_academy_delete(&mut self, database: &Database) -> Result<bool, DatabaseError> {
        let Some(pending) = self.pending_delete.take() else {
            return Ok(false);
        };
        if database.academies().has_learning_records(&pending.id)? {
            return Err(DatabaseError::InvalidData(
                "Academy contains learning progress, notes, assessment attempts, or review records and cannot be deleted."
                    .into(),
            ));
        }
        let deleted = database.academies().delete(&pending.id)?;
        self.selected = self
            .selected
            .min(database.academies().list()?.len().saturating_sub(1));
        Ok(deleted)
    }
}

impl CatalogForm {
    pub fn title(&self) -> String {
        let action = if self.id.is_some() { "Edit" } else { "Create" };
        format!("{action} {}", self.kind.title())
    }

    pub fn labels(&self) -> &'static [&'static str] {
        self.kind.field_labels()
    }

    pub fn save(&self, database: &mut Database) -> Result<String, DatabaseError> {
        let id = self.id.clone().unwrap_or_else(|| new_catalog_id(self.kind));
        match self.kind {
            CatalogEntityKind::Academy => {
                let mut entity = match self.id.as_deref() {
                    Some(existing) => database.academies().get(existing)?.ok_or_else(|| {
                        DatabaseError::InvalidData("Academy no longer exists".into())
                    })?,
                    None => Academy::new(&id, "", "", ""),
                };
                entity.code = self.fields[0].trim().to_string();
                entity.title = self.fields[1].trim().to_string();
                entity.description = self.fields[2].trim().to_string();
                if self.id.is_some() {
                    database.academies().update(&entity)?;
                } else {
                    database.academies().create(&entity)?;
                }
            }
            CatalogEntityKind::Course => {
                let academy_id = match (self.id.as_deref(), self.parent_id.as_deref()) {
                    (Some(existing), _) => {
                        database
                            .courses()
                            .get(existing)?
                            .ok_or_else(|| {
                                DatabaseError::InvalidData("Course no longer exists".into())
                            })?
                            .academy_id
                    }
                    (_, Some(parent)) => parent.to_string(),
                    _ => {
                        return Err(DatabaseError::InvalidData(
                            "Course academy is missing".into(),
                        ));
                    }
                };
                let mut entity = match self.id.as_deref() {
                    Some(existing) => database.courses().get(existing)?.ok_or_else(|| {
                        DatabaseError::InvalidData("Course no longer exists".into())
                    })?,
                    None => {
                        let mut course = Course::new(&id, &academy_id, "");
                        course.position =
                            database.courses().list_for_academy(&academy_id)?.len() as i64;
                        course
                    }
                };
                entity.title = self.fields[0].trim().to_string();
                entity.description = self.fields[1].trim().to_string();
                entity.difficulty = self.fields[2].trim().to_lowercase();
                entity.language = self.fields[3].trim().to_string();
                entity.estimated_hours = self.fields[4].trim().parse().map_err(|_| {
                    DatabaseError::InvalidData(
                        "Estimated hours must be a non-negative number".into(),
                    )
                })?;
                if self.id.is_some() {
                    database.courses().update(&entity)?;
                } else {
                    database.courses().create(&entity)?;
                }
            }
            CatalogEntityKind::Module => {
                let course_id = match (self.id.as_deref(), self.parent_id.as_deref()) {
                    (Some(existing), _) => {
                        database
                            .modules()
                            .get(existing)?
                            .ok_or_else(|| {
                                DatabaseError::InvalidData("Module no longer exists".into())
                            })?
                            .course_id
                    }
                    (_, Some(parent)) => parent.to_string(),
                    _ => {
                        return Err(DatabaseError::InvalidData(
                            "Module course is missing".into(),
                        ));
                    }
                };
                let mut entity = match self.id.as_deref() {
                    Some(existing) => database.modules().get(existing)?.ok_or_else(|| {
                        DatabaseError::InvalidData("Module no longer exists".into())
                    })?,
                    None => {
                        let mut module = LearningModule::new(&id, &course_id, "");
                        module.position =
                            database.modules().list_for_course(&course_id)?.len() as i64;
                        module
                    }
                };
                entity.title = self.fields[0].trim().to_string();
                entity.description = self.fields[1].trim().to_string();
                if self.id.is_some() {
                    database.modules().update(&entity)?;
                } else {
                    database.modules().create(&entity)?;
                }
            }
            CatalogEntityKind::Chapter => {
                let module_id = match (self.id.as_deref(), self.parent_id.as_deref()) {
                    (Some(existing), _) => {
                        database
                            .chapters()
                            .get(existing)?
                            .ok_or_else(|| {
                                DatabaseError::InvalidData("Chapter no longer exists".into())
                            })?
                            .module_id
                    }
                    (_, Some(parent)) => parent.to_string(),
                    _ => {
                        return Err(DatabaseError::InvalidData(
                            "Chapter module is missing".into(),
                        ));
                    }
                };
                let mut entity = match self.id.as_deref() {
                    Some(existing) => database.chapters().get(existing)?.ok_or_else(|| {
                        DatabaseError::InvalidData("Chapter no longer exists".into())
                    })?,
                    None => {
                        let mut chapter = Chapter::new(&id, &module_id, "");
                        chapter.position =
                            database.chapters().list_for_module(&module_id)?.len() as i64;
                        chapter
                    }
                };
                entity.title = self.fields[0].trim().to_string();
                entity.description = self.fields[1].trim().to_string();
                if self.id.is_some() {
                    database.chapters().update(&entity)?;
                } else {
                    database.chapters().create(&entity)?;
                }
            }
            CatalogEntityKind::Lesson => {
                let chapter_id = match (self.id.as_deref(), self.parent_id.as_deref()) {
                    (Some(existing), _) => {
                        database
                            .lessons()
                            .get(existing)?
                            .ok_or_else(|| {
                                DatabaseError::InvalidData("Lesson no longer exists".into())
                            })?
                            .chapter_id
                    }
                    (_, Some(parent)) => parent.to_string(),
                    _ => {
                        return Err(DatabaseError::InvalidData(
                            "Lesson chapter is missing".into(),
                        ));
                    }
                };
                let mut entity = match self.id.as_deref() {
                    Some(existing) => database.lessons().get(existing)?.ok_or_else(|| {
                        DatabaseError::InvalidData("Lesson no longer exists".into())
                    })?,
                    None => {
                        let mut lesson = Lesson::new(&id, &chapter_id, "");
                        lesson.position =
                            database.lessons().list_for_chapter(&chapter_id)?.len() as i64;
                        lesson
                    }
                };
                entity.title = self.fields[0].trim().to_string();
                entity.estimated_minutes = self.fields[1].trim().parse().map_err(|_| {
                    DatabaseError::InvalidData(
                        "Estimated minutes must be a non-negative whole number".into(),
                    )
                })?;
                if self.id.is_some() {
                    database.lessons().update(&entity)?;
                } else {
                    database.lessons().create(&entity)?;
                }
            }
        }
        Ok(id)
    }
}

fn new_catalog_id(kind: CatalogEntityKind) -> String {
    let prefix = match kind {
        CatalogEntityKind::Academy => "academy",
        CatalogEntityKind::Course => "course",
        CatalogEntityKind::Module => "module",
        CatalogEntityKind::Chapter => "chapter",
        CatalogEntityKind::Lesson => "lesson",
    };
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_CATALOG_ID.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{timestamp}-{sequence}", std::process::id())
}

fn required_academy(database: &Database, id: &str) -> Result<Academy, DatabaseError> {
    database
        .academies()
        .get(id)?
        .ok_or_else(|| DatabaseError::InvalidData("Academy no longer exists".into()))
}

fn required_course(database: &Database, id: &str) -> Result<Course, DatabaseError> {
    database
        .courses()
        .get(id)?
        .ok_or_else(|| DatabaseError::InvalidData("Course no longer exists".into()))
}

fn required_module(database: &Database, id: &str) -> Result<LearningModule, DatabaseError> {
    database
        .modules()
        .get(id)?
        .ok_or_else(|| DatabaseError::InvalidData("Module no longer exists".into()))
}

fn required_chapter(database: &Database, id: &str) -> Result<Chapter, DatabaseError> {
    database
        .chapters()
        .get(id)?
        .ok_or_else(|| DatabaseError::InvalidData("Chapter no longer exists".into()))
}

fn required_lesson(database: &Database, id: &str) -> Result<Lesson, DatabaseError> {
    database
        .lessons()
        .get(id)?
        .ok_or_else(|| DatabaseError::InvalidData("Lesson no longer exists".into()))
}

fn non_empty_details(description: &str) -> Vec<String> {
    if description.trim().is_empty() {
        Vec::new()
    } else {
        vec![description.to_string()]
    }
}

fn academy_item(academy: Academy) -> CatalogItem {
    CatalogItem {
        id: academy.id,
        title: format!("{} · {}", academy.code, academy.title),
        subtitle: academy.description.clone(),
        details: vec![academy.description, "Enter to open courses".into()],
    }
}

fn course_item(course: Course) -> CatalogItem {
    CatalogItem {
        id: course.id,
        title: course.title.clone(),
        subtitle: course.description.clone(),
        details: vec![
            course.description,
            format!("Difficulty: {}", course.difficulty),
            format!("Estimated time: {} hours", course.estimated_hours),
            "Enter to open modules".into(),
        ],
    }
}

fn module_item(module: LearningModule) -> CatalogItem {
    CatalogItem {
        id: module.id,
        title: module.title,
        subtitle: module.description.clone(),
        details: vec![module.description, "Enter to open chapters".into()],
    }
}

fn chapter_item(chapter: Chapter) -> CatalogItem {
    CatalogItem {
        id: chapter.id,
        title: chapter.title,
        subtitle: chapter.description.clone(),
        details: vec![chapter.description, "Enter to open lessons".into()],
    }
}

fn lesson_item(lesson: Lesson) -> CatalogItem {
    CatalogItem {
        id: lesson.id,
        title: lesson.title,
        subtitle: format!("{} min", lesson.estimated_minutes),
        details: vec![
            format!("Estimated time: {} minutes", lesson.estimated_minutes),
            if lesson.objectives.is_empty() {
                "No objectives have been added.".into()
            } else {
                format!("{} learning objective(s)", lesson.objectives.len())
            },
            "Enter to open lesson metadata".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_TEST_DATABASE: AtomicU64 = AtomicU64::new(0);

    struct TemporaryDatabase {
        path: PathBuf,
    }

    impl TemporaryDatabase {
        fn open() -> (Self, Database) {
            let id = NEXT_TEST_DATABASE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fanger-academy-catalog-test-{}-{id}.db",
                std::process::id()
            ));
            let database = Database::open(&path).unwrap();
            (Self { path }, database)
        }
    }

    impl Drop for TemporaryDatabase {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_file(self.path.with_extension("db-wal"));
            let _ = std::fs::remove_file(self.path.with_extension("db-shm"));
        }
    }

    fn save_form(state: &mut CatalogState, database: &mut Database, fields: &[&str]) -> String {
        state.create_form();
        let form = state.form.as_mut().unwrap();
        for (target, value) in form.fields.iter_mut().zip(fields) {
            *target = (*value).into();
        }
        state.form.take().unwrap().save(database).unwrap()
    }

    #[test]
    fn catalog_view_reports_empty_database_without_seed_content() {
        let (_temporary, database) = TemporaryDatabase::open();
        let state = CatalogState::default();
        let view = state.view(&database, "").unwrap();

        assert!(view.items.is_empty());
        assert!(
            view.empty_message
                .as_deref()
                .unwrap()
                .contains("No academic content has been added")
        );
    }

    #[test]
    fn catalog_navigation_loads_each_database_hierarchy_level() {
        let (_temporary, mut database) = TemporaryDatabase::open();
        let mut state = CatalogState::default();
        let academy_id = save_form(
            &mut state,
            &mut database,
            &["CSE", "Computer Science", "Systems"],
        );
        state.location = CatalogLocation::Courses {
            academy_id: academy_id.clone(),
        };
        let course_id = save_form(&mut state, &mut database, &["Rust", "Programming"]);
        state.location = CatalogLocation::Modules {
            course_id: course_id.clone(),
        };
        let module_id = save_form(&mut state, &mut database, &["Ownership", "Core concepts"]);
        state.location = CatalogLocation::Chapters {
            module_id: module_id.clone(),
        };
        let chapter_id = save_form(&mut state, &mut database, &["Borrowing", "References"]);
        state.location = CatalogLocation::Lessons {
            chapter_id: chapter_id.clone(),
        };
        let lesson_id = save_form(&mut state, &mut database, &["References", "12"]);

        state.location = CatalogLocation::Academies;
        assert_eq!(state.view(&database, "").unwrap().items[0].id, academy_id);
        assert!(state.open_selected(&database, "").unwrap());
        assert_eq!(state.view(&database, "").unwrap().items[0].id, course_id);
        assert!(state.open_selected(&database, "").unwrap());
        assert_eq!(state.view(&database, "").unwrap().items[0].id, module_id);
        assert!(state.open_selected(&database, "").unwrap());
        assert_eq!(state.view(&database, "").unwrap().items[0].id, chapter_id);
        assert!(state.open_selected(&database, "").unwrap());
        assert_eq!(state.view(&database, "").unwrap().items[0].id, lesson_id);
        assert!(state.open_selected(&database, "").unwrap());
        let lesson_view = state.view(&database, "").unwrap();
        assert!(lesson_view.heading.contains("References"));
        assert!(lesson_view.selected_details[0].contains("12 minutes"));
        assert!(
            lesson_view
                .selected_details
                .contains(&"No lesson content has been added.".to_string())
        );
        assert!(state.back());
        assert!(matches!(state.location, CatalogLocation::Lessons { .. }));
    }

    #[test]
    fn catalog_forms_create_and_edit_each_entity_without_overwriting_lesson_content() {
        let (_temporary, mut database) = TemporaryDatabase::open();
        let mut state = CatalogState::default();

        let academy_id = save_form(
            &mut state,
            &mut database,
            &["CSE", "Computer Science", "Systems"],
        );
        state.selected = 0;
        assert!(state.edit_selected(&database, "").unwrap());
        let academy_form = state.form.as_mut().unwrap();
        academy_form.fields[1] = "Computer Science and Engineering".into();
        state.form.take().unwrap().save(&mut database).unwrap();
        assert_eq!(
            database
                .academies()
                .get(&academy_id)
                .unwrap()
                .unwrap()
                .title,
            "Computer Science and Engineering"
        );

        state.location = CatalogLocation::Courses {
            academy_id: academy_id.clone(),
        };
        let course_id = save_form(
            &mut state,
            &mut database,
            &["Rust", "Language course", "intermediate", "de", "4.5"],
        );
        state.selected = 0;
        assert!(state.edit_selected(&database, "").unwrap());
        state.form.as_mut().unwrap().fields[0] = "Rust programming".into();
        state.form.take().unwrap().save(&mut database).unwrap();
        assert_eq!(
            database.courses().get(&course_id).unwrap().unwrap().title,
            "Rust programming"
        );
        let updated_course = database.courses().get(&course_id).unwrap().unwrap();
        assert_eq!(updated_course.difficulty, "intermediate");
        assert_eq!(updated_course.language, "de");
        assert_eq!(updated_course.estimated_hours, 4.5);

        state.location = CatalogLocation::Modules {
            course_id: course_id.clone(),
        };
        let module_id = save_form(&mut state, &mut database, &["Ownership", "Basics"]);
        state.selected = 0;
        assert!(state.edit_selected(&database, "").unwrap());
        state.form.as_mut().unwrap().fields[0] = "Ownership model".into();
        state.form.take().unwrap().save(&mut database).unwrap();
        assert_eq!(
            database.modules().get(&module_id).unwrap().unwrap().title,
            "Ownership model"
        );

        state.location = CatalogLocation::Chapters {
            module_id: module_id.clone(),
        };
        let chapter_id = save_form(&mut state, &mut database, &["Borrowing", "References"]);
        state.selected = 0;
        assert!(state.edit_selected(&database, "").unwrap());
        state.form.as_mut().unwrap().fields[0] = "Borrowing rules".into();
        state.form.take().unwrap().save(&mut database).unwrap();
        assert_eq!(
            database.chapters().get(&chapter_id).unwrap().unwrap().title,
            "Borrowing rules"
        );

        state.location = CatalogLocation::Lessons {
            chapter_id: chapter_id.clone(),
        };
        let lesson_id = save_form(&mut state, &mut database, &["References", "10"]);
        let mut lesson = database.lessons().get(&lesson_id).unwrap().unwrap();
        lesson.content = "Existing user-authored lesson text".into();
        lesson.objectives = vec!["Understand references".into()];
        database.lessons().update(&lesson).unwrap();

        state.selected = 0;
        assert!(state.edit_selected(&database, "").unwrap());
        let lesson_form = state.form.as_mut().unwrap();
        lesson_form.fields[0] = "References and borrowing".into();
        lesson_form.fields[1] = "15".into();
        state.form.take().unwrap().save(&mut database).unwrap();

        let updated_lesson = database.lessons().get(&lesson_id).unwrap().unwrap();
        assert_eq!(updated_lesson.title, "References and borrowing");
        assert_eq!(updated_lesson.estimated_minutes, 15);
        assert_eq!(updated_lesson.content, "Existing user-authored lesson text");
        assert_eq!(updated_lesson.objectives, vec!["Understand references"]);
    }
}
