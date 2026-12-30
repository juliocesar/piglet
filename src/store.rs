//! The SQLite index: schema, versioning, reads and writes. Knows nothing about Chrome.
//!
//! `bookmarks_fts` is an external content table that only the triggers keep in step with `bookmarks`. Never use
//! `INSERT OR REPLACE` on `bookmarks`: it deletes the old row without firing the delete trigger, which leaves stale
//! entries in the FTS index and corrupts it.

use crate::model::{Bookmark, Changes, Fingerprint, Kind, Stats};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

const VERSION: i64 = 1;

/// Tables, columns and triggers match the indexes made by piglet 0.1, which have `user_version` 0 and are adopted.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS bookmarks (
  guid          TEXT PRIMARY KEY,
  id            TEXT NOT NULL,
  name          TEXT NOT NULL,
  type          TEXT NOT NULL CHECK (type IN ('url', 'folder')),
  url           TEXT,
  parent_guid   TEXT NOT NULL,
  path          TEXT NOT NULL,
  date_added    TEXT NOT NULL,
  date_modified TEXT,
  date_last_used TEXT
);

CREATE INDEX IF NOT EXISTS idx_bookmarks_parent ON bookmarks(parent_guid);
CREATE INDEX IF NOT EXISTS idx_bookmarks_type ON bookmarks(type);

CREATE VIRTUAL TABLE IF NOT EXISTS bookmarks_fts USING fts5(
  name,
  url,
  path,
  content='bookmarks',
  content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS bookmarks_ai AFTER INSERT ON bookmarks BEGIN
  INSERT INTO bookmarks_fts(rowid, name, url, path)
  VALUES (new.rowid, new.name, new.url, new.path);
END;

CREATE TRIGGER IF NOT EXISTS bookmarks_ad AFTER DELETE ON bookmarks BEGIN
  INSERT INTO bookmarks_fts(bookmarks_fts, rowid, name, url, path)
  VALUES ('delete', old.rowid, old.name, old.url, old.path);
END;

CREATE TRIGGER IF NOT EXISTS bookmarks_au AFTER UPDATE ON bookmarks BEGIN
  INSERT INTO bookmarks_fts(bookmarks_fts, rowid, name, url, path)
  VALUES ('delete', old.rowid, old.name, old.url, old.path);
  INSERT INTO bookmarks_fts(rowid, name, url, path)
  VALUES (new.rowid, new.name, new.url, new.path);
END;

CREATE TABLE IF NOT EXISTS meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
";

const DROP: &str = "
DROP TABLE IF EXISTS bookmarks;
DROP TABLE IF EXISTS bookmarks_fts;
DROP TABLE IF EXISTS meta;
";

const REBUILD_FTS: &str = "INSERT INTO bookmarks_fts(bookmarks_fts) VALUES('rebuild')";

const UPSERT: &str = "
INSERT INTO bookmarks (guid, id, name, type, url, parent_guid, path, date_added, date_modified, date_last_used)
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
ON CONFLICT(guid) DO UPDATE SET
  id = excluded.id, name = excluded.name, type = excluded.type, url = excluded.url,
  parent_guid = excluded.parent_guid, path = excluded.path, date_added = excluded.date_added,
  date_modified = excluded.date_modified, date_last_used = excluded.date_last_used
";

#[derive(Debug)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    Io(io::Error),
    /// A database with someone else's tables in it, which piglet must not touch.
    NotAnIndex,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Sqlite(err) => err.fmt(f),
            StoreError::Io(err) => err.fmt(f),
            StoreError::NotAnIndex => write!(f, "this database was not made by piglet"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        StoreError::Sqlite(err)
    }
}

impl From<io::Error> for StoreError {
    fn from(err: io::Error) -> Self {
        StoreError::Io(err)
    }
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens the index at `path`, creating or upgrading it when needed. Writes nothing to a current one.
    pub fn open(path: &Path) -> Result<Store, StoreError> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        if user_version(&conn)? != VERSION {
            upgrade(&mut conn)?;
        }
        Ok(Store { conn })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn load(&self) -> Result<Vec<Bookmark>, StoreError> {
        load(&self.conn)
    }

    /// Applies the changes that `plan` works out from the indexed bookmarks, and records the file they came from.
    /// All in one write transaction, so two searches syncing at once cannot mix their changes.
    pub fn update(
        &mut self,
        source: &Fingerprint,
        now_ms: i64,
        plan: impl FnOnce(&[Bookmark]) -> Changes,
    ) -> Result<Changes, StoreError> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changes = plan(&load(&tx)?);
        write(&tx, &changes)?;
        for (key, value) in [
            ("source_path", source.path.clone()),
            ("source_mtime_ns", source.mtime_ns.to_string()),
            ("source_size", source.size.to_string()),
            ("synced_at", now_ms.to_string()),
        ] {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, &value],
            )?;
        }
        tx.commit()?;
        Ok(changes)
    }

    pub fn rebuild_fts(&self) -> Result<(), StoreError> {
        self.conn.execute_batch(REBUILD_FTS)?;
        Ok(())
    }

    /// The file version the index was last synced with.
    pub fn synced_source(&self) -> Result<Option<Fingerprint>, StoreError> {
        let path = self.meta("source_path")?;
        let mtime_ns = self.meta("source_mtime_ns")?.and_then(|v| v.parse().ok());
        let size = self.meta("source_size")?.and_then(|v| v.parse().ok());
        Ok(match (path, mtime_ns, size) {
            (Some(path), Some(mtime_ns), Some(size)) => Some(Fingerprint { path, mtime_ns, size }),
            _ => None,
        })
    }

    /// When the index was last synced, in Unix milliseconds. `None` for one adopted from piglet 0.1 and not synced yet.
    pub fn synced_at(&self) -> Result<Option<i64>, StoreError> {
        Ok(self.meta("synced_at")?.and_then(|v| v.parse().ok()))
    }

    pub fn stats(&self) -> Result<Stats, StoreError> {
        let stats = self.conn.query_row(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE type = 'url'), COUNT(*) FILTER (WHERE type = 'folder'),
                    MAX(date_added) FILTER (WHERE type = 'url')
             FROM bookmarks",
            [],
            |row| {
                Ok(Stats {
                    total: row.get(0)?,
                    urls: row.get(1)?,
                    folders: row.get(2)?,
                    newest: row.get(3)?,
                })
            },
        )?;
        Ok(stats)
    }

    fn meta(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0))
            .optional()?)
    }
}

fn user_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

fn upgrade(conn: &mut Connection) -> Result<(), StoreError> {
    if !is_ours(conn)? {
        return Err(StoreError::NotAnIndex);
    }
    // Lets a search read while another one syncs. The setting is stored in the file.
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = user_version(&tx)?;
    if version != VERSION {
        if version != 0 {
            tx.execute_batch(DROP)?;
        }
        tx.execute_batch(SCHEMA)?;
        // Clears the stale entries piglet 0.1 left behind by replacing rows.
        tx.execute_batch(REBUILD_FTS)?;
        tx.pragma_update(None, "user_version", VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

fn is_ours(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT COUNT(*) = 0 OR SUM(name = 'bookmarks_fts') = 1 FROM sqlite_schema WHERE type = 'table'",
        [],
        |row| row.get(0),
    )
}

fn load(conn: &Connection) -> Result<Vec<Bookmark>, StoreError> {
    let mut statement = conn.prepare(
        "SELECT guid, id, name, type, url, parent_guid, path, date_added, date_modified, date_last_used FROM bookmarks",
    )?;
    let rows = statement.query_map([], bookmark_of)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn bookmark_of(row: &Row) -> rusqlite::Result<Bookmark> {
    let kind: String = row.get(3)?;
    Ok(Bookmark {
        guid: row.get(0)?,
        id: row.get(1)?,
        name: row.get(2)?,
        kind: Kind::parse(&kind).ok_or_else(|| rusqlite::Error::InvalidColumnType(3, "type".to_owned(), Type::Text))?,
        url: row.get(4)?,
        parent_guid: row.get(5)?,
        path: row.get(6)?,
        date_added: row.get(7)?,
        date_modified: row.get(8)?,
        date_last_used: row.get(9)?,
    })
}

fn write(tx: &Transaction, changes: &Changes) -> Result<(), StoreError> {
    let mut remove = tx.prepare("DELETE FROM bookmarks WHERE guid = ?1")?;
    for guid in &changes.removed {
        remove.execute([guid])?;
    }
    let mut upsert = tx.prepare(UPSERT)?;
    for b in &changes.upserted {
        upsert.execute(params![
            b.guid,
            b.id,
            b.name,
            b.kind.as_str(),
            b.url,
            b.parent_guid,
            b.path,
            b.date_added,
            b.date_modified,
            b.date_last_used
        ])?;
    }
    Ok(())
}
