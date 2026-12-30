//! Exact matches through FTS5.

use crate::model::{Hit, MARK_END, MARK_START, Order};
use crate::store::{Store, StoreError};
use rusqlite::params;

/// An FTS5 query that needs every term to match. Quoting makes a term like `open-source` a phrase, and keeps FTS5
/// from reading punctuation as syntax. `None` when no term has a letter or digit.
pub fn fts_query(terms: &[&str]) -> Option<String> {
    let quoted: Vec<String> = terms
        .iter()
        .filter(|term| term.chars().any(char::is_alphanumeric))
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect();
    (!quoted.is_empty()).then(|| quoted.join(" "))
}

/// Newest or most relevant first.
pub fn find(store: &Store, fts_query: &str, order: Order, limit: usize) -> Result<Vec<Hit>, StoreError> {
    let order = match order {
        Order::Date => "b.date_added DESC, b.guid",
        Order::Relevance => "bookmarks_fts.rank, b.guid",
    };
    let sql = format!(
        "SELECT b.guid, b.name, b.path, b.date_added,
                highlight(bookmarks_fts, 0, ?2, ?3), highlight(bookmarks_fts, 1, ?2, ?3)
         FROM bookmarks_fts JOIN bookmarks b ON b.rowid = bookmarks_fts.rowid
         WHERE bookmarks_fts MATCH ?1
         ORDER BY {order} LIMIT ?4"
    );
    let mut statement = store.connection().prepare(&sql)?;
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = statement.query_map(
        params![fts_query, MARK_START.to_string(), MARK_END.to_string(), limit],
        |row| {
            Ok(Hit {
                guid: row.get(0)?,
                name: row.get(1)?,
                path: row.get(2)?,
                date_added: row.get(3)?,
                name_marked: row.get(4)?,
                url_marked: row.get(5)?,
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
