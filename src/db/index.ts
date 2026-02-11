import Database from 'better-sqlite3'
import { mkdirSync } from 'node:fs'
import { dirname } from 'node:path'
import { DB_PATH } from '../config.js'
import { initializeSchema } from './schema.js'
import type { ChangeEvent, FlatBookmark, SearchResult } from '../types.js'

export function openDb(path: string = DB_PATH): Database.Database {
  mkdirSync(dirname(path), { recursive: true })
  const db = new Database(path)
  db.pragma('journal_mode = WAL')
  db.pragma('foreign_keys = ON')
  initializeSchema(db)
  return db
}

export function syncAll(db: Database.Database, snapshot: Map<string, FlatBookmark>): number {
  const upsert = db.prepare(`
    INSERT OR REPLACE INTO bookmarks (guid, id, name, type, url, parent_guid, path, date_added, date_modified, date_last_used)
    VALUES (@guid, @id, @name, @type, @url, @parentGuid, @path, @dateAdded, @dateModified, @dateLastUsed)
  `)

  const deleteByGuid = db.prepare('DELETE FROM bookmarks WHERE guid = ?')
  const allGuids = db.prepare('SELECT guid FROM bookmarks').pluck()

  const sync = db.transaction(() => {
    const existing = new Set(allGuids.all() as string[])

    for (const [guid, bookmark] of snapshot) {
      upsert.run({
        guid: bookmark.guid,
        id: bookmark.id,
        name: bookmark.name,
        type: bookmark.type,
        url: bookmark.url ?? null,
        parentGuid: bookmark.parentGuid,
        path: bookmark.path,
        dateAdded: bookmark.dateAdded,
        dateModified: bookmark.dateModified ?? null,
        dateLastUsed: bookmark.dateLastUsed ?? null,
      })
      existing.delete(guid)
    }

    for (const guid of existing) {
      deleteByGuid.run(guid)
    }

    return snapshot.size
  })

  return sync()
}

export function applyEvents(db: Database.Database, events: ChangeEvent[]): void {
  const insert = db.prepare(`
    INSERT OR REPLACE INTO bookmarks (guid, id, name, type, url, parent_guid, path, date_added, date_modified, date_last_used)
    VALUES (@guid, @id, @name, @type, @url, @parentGuid, @path, @dateAdded, @dateModified, @dateLastUsed)
  `)

  const deleteByGuid = db.prepare('DELETE FROM bookmarks WHERE guid = ?')

  const apply = db.transaction(() => {
    for (const event of events) {
      const b = event.bookmark
      switch (event.operation) {
        case 'added':
        case 'updated':
          insert.run({
            guid: b.guid,
            id: b.id,
            name: b.name,
            type: b.type,
            url: b.url ?? null,
            parentGuid: b.parentGuid,
            path: b.path,
            dateAdded: b.dateAdded,
            dateModified: b.dateModified ?? null,
            dateLastUsed: b.dateLastUsed ?? null,
          })
          break
        case 'deleted':
          deleteByGuid.run(b.guid)
          break
      }
    }
  })

  apply()
}

export interface SearchOptions {
  limit?: number
  type?: 'url' | 'folder'
  path?: string
  orderBy?: 'relevance' | 'date'
}

export function search(
  db: Database.Database,
  query: string,
  opts: SearchOptions = {},
): SearchResult[] {
  const limit = opts.limit ?? 20
  const conditions: string[] = ['bookmarks_fts MATCH ?']
  const params: (string | number)[] = [query]

  if (opts.type) {
    conditions.push('b.type = ?')
    params.push(opts.type)
  }

  if (opts.path) {
    conditions.push("b.path LIKE ? || '%'")
    params.push(opts.path)
  }

  params.push(limit)

  const orderByDate = opts.orderBy === 'date'

  const sql = orderByDate
    ? `
    SELECT * FROM (
      SELECT b.guid, b.name, b.url, b.path, b.type,
             highlight(bookmarks_fts, 0, '[', ']') AS name_hl,
             highlight(bookmarks_fts, 1, '[', ']') AS url_hl,
             b.date_added
      FROM bookmarks_fts
      JOIN bookmarks b ON b.rowid = bookmarks_fts.rowid
      WHERE ${conditions.join(' AND ')}
      ORDER BY b.date_added DESC
      LIMIT ?
    ) ORDER BY date_added ASC`
    : `
    SELECT b.guid, b.name, b.url, b.path, b.type,
           highlight(bookmarks_fts, 0, '[', ']') AS name_hl,
           highlight(bookmarks_fts, 1, '[', ']') AS url_hl
    FROM bookmarks_fts
    JOIN bookmarks b ON b.rowid = bookmarks_fts.rowid
    WHERE ${conditions.join(' AND ')}
    ORDER BY rank
    LIMIT ?
  `

  return db.prepare(sql).all(...params) as SearchResult[]
}

export function rebuildFts(db: Database.Database): void {
  db.exec("INSERT INTO bookmarks_fts(bookmarks_fts) VALUES('rebuild')")
}

export function getStats(db: Database.Database): { total: number; urls: number; folders: number } {
  const row = db
    .prepare(
      `
    SELECT
      COUNT(*) AS total,
      SUM(CASE WHEN type = 'url' THEN 1 ELSE 0 END) AS urls,
      SUM(CASE WHEN type = 'folder' THEN 1 ELSE 0 END) AS folders
    FROM bookmarks
  `,
    )
    .get() as { total: number; urls: number; folders: number }

  return row
}
