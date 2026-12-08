use super::DatabaseError;
use rusqlite::{Connection, OptionalExtension};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveCourse {
    pub id: String,
    pub academy: String,
    pub title: String,
    pub total_lessons: u64,
    pub completed_lessons: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentLesson {
    pub id: String,
    pub title: String,
    pub course: String,
    pub status: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DashboardSummary {
    pub resume_lesson: Option<RecentLesson>,
    pub active_courses: Vec<ActiveCourse>,
    pub recent_lessons: Vec<RecentLesson>,
    pub completed_lessons: u64,
    pub due_reviews: u64,
    pub completed_assessments: u64,
}

pub struct DashboardRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> DashboardRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn summary(&self, limit: usize) -> Result<DashboardSummary, DatabaseError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut course_statement = self.connection.prepare(
            "SELECT c.id, a.title, c.title, COUNT(l.id),
                    SUM(CASE WHEN p.status = 'completed' THEN 1 ELSE 0 END)
             FROM courses c
             JOIN academies a ON a.id = c.academy_id
             JOIN modules m ON m.course_id = c.id
             JOIN chapters ch ON ch.module_id = m.id
             JOIN lessons l ON l.chapter_id = ch.id
             JOIN learning_progress p ON p.lesson_id = l.id
             WHERE p.status IN ('in_progress', 'completed')
             GROUP BY c.id, a.title, c.title
             ORDER BY MAX(p.updated_at) DESC, c.title
             LIMIT ?1",
        )?;
        let course_rows = course_statement.query_map([limit], |row| {
            let total: i64 = row.get(3)?;
            let completed: Option<i64> = row.get(4)?;
            Ok(ActiveCourse {
                id: row.get(0)?,
                academy: row.get(1)?,
                title: row.get(2)?,
                total_lessons: total.max(0) as u64,
                completed_lessons: completed.unwrap_or(0).max(0) as u64,
            })
        })?;
        let active_courses = course_rows.collect::<Result<Vec<_>, _>>()?;

        let resume_lesson = self
            .connection
            .query_row(
                "SELECT l.id, l.title, c.title, p.status, p.updated_at
             FROM learning_progress p
             JOIN lessons l ON l.id = p.lesson_id
             JOIN chapters ch ON ch.id = l.chapter_id
             JOIN modules m ON m.id = ch.module_id
             JOIN courses c ON c.id = m.course_id
             WHERE p.status = 'in_progress'
             ORDER BY p.updated_at DESC, l.id LIMIT 1",
                [],
                |row| {
                    Ok(RecentLesson {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        course: row.get(2)?,
                        status: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()?;

        let mut recent_statement = self.connection.prepare(
            "SELECT l.id, l.title, c.title, p.status, p.updated_at
             FROM learning_progress p
             JOIN lessons l ON l.id = p.lesson_id
             JOIN chapters ch ON ch.id = l.chapter_id
             JOIN modules m ON m.id = ch.module_id
             JOIN courses c ON c.id = m.course_id
             ORDER BY p.updated_at DESC, l.id
             LIMIT ?1",
        )?;
        let recent_rows = recent_statement.query_map([limit], |row| {
            Ok(RecentLesson {
                id: row.get(0)?,
                title: row.get(1)?,
                course: row.get(2)?,
                status: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?;
        let recent_lessons = recent_rows.collect::<Result<Vec<_>, _>>()?;

        let completed_lessons = self.connection.query_row(
            "SELECT COUNT(*) FROM learning_progress WHERE status = 'completed'",
            [],
            |row| row.get::<_, i64>(0),
        )?;
        let due_reviews = self.connection.query_row(
            "SELECT COUNT(*) FROM review_items
             WHERE due_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            [],
            |row| row.get::<_, i64>(0),
        )?;
        let completed_assessments = self.connection.query_row(
            "SELECT COUNT(*) FROM assessment_submissions WHERE status = 'completed'",
            [],
            |row| row.get::<_, i64>(0),
        )?;

        Ok(DashboardSummary {
            resume_lesson,
            active_courses,
            recent_lessons,
            completed_lessons: completed_lessons.max(0) as u64,
            due_reviews: due_reviews.max(0) as u64,
            completed_assessments: completed_assessments.max(0) as u64,
        })
    }
}
