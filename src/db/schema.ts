import type Database from 'better-sqlite3'

const SCHEMA_SQL = `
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
`

export function initializeSchema(db: Database.Database): void {
  db.exec(SCHEMA_SQL)
}
