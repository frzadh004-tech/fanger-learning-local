use super::DatabaseError;
use rusqlite::{Connection, params};

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub entity_type: String,
    pub entity_id: String,
    pub lesson_id: Option<String>,
    pub title: String,
    pub snippet: String,
    pub rank: f64,
}

pub struct SearchRepository<'connection> {
    connection: &'connection Connection,
}

impl<'connection> SearchRepository<'connection> {
    pub(in crate::database) fn new(connection: &'connection Connection) -> Self {
        Self { connection }
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchResult>, DatabaseError> {
        let query = query
            .split_whitespace()
            .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        if query.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.connection.prepare(
            "SELECT entity_type, entity_id, NULLIF(lesson_id, ''), title,
                    snippet(catalog_fts, 4, '[', ']', ' … ', 12), bm25(catalog_fts)
             FROM catalog_fts
             WHERE catalog_fts MATCH ?1
             ORDER BY bm25(catalog_fts), entity_type, entity_id
             LIMIT ?2",
        )?;
        let rows = statement.query_map(params![query, limit], |row| {
            Ok(SearchResult {
                entity_type: row.get(0)?,
                entity_id: row.get(1)?,
                lesson_id: row.get(2)?,
                title: row.get(3)?,
                snippet: row.get(4)?,
                rank: row.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DatabaseError::from)
    }
}
