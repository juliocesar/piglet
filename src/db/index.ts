import Database from 'better-sqlite3'
import { mkdirSync } from 'node:fs'
import { dirname } from 'node:path'
import { DB_PATH } from '../config.js'
import { initializeSchema } from './schema.js'
import { hasFuzzyMatch, maxEditDistance, fuzzyHighlight } from '../fuzzy.js'
import type { ChangeEvent, FlatBookmark, SearchResult } from '../types.js'

export function openDb(path: string = DB_PATH): Database.Database {
  mkdirSync(dirname(path), { recursive: true })
  const db = new Database(path)
  db.pragma('journal_mode = WAL')
  db.pragma('foreign_keys = ON')
  initializeSchema(db)

  db.function('fuzzy_match', { deterministic: true }, (text: unknown, term: unknown) => {
    if (typeof text !== 'string' || typeof term !== 'string') return 0
    return hasFuzzyMatch(text, term) ? 1 : 0
  })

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
  const orderByDate = opts.orderBy === 'date'
  const terms = query.trim().split(/\s+/).map(t => t.replace(/[*"+\-()^{}:#]/g, '')).filter(Boolean)
  const needsFuzzy = terms.some(t => maxEditDistance(t.length) > 0)

  if (terms.length === 0) return []

  const ftsQuery = terms.map(t => `"${t}"`).join(' ')

  // --- Phase 1: FTS exact match ---
  const ftsConditions: string[] = ['bookmarks_fts MATCH ?']
  const ftsParams: (string | number)[] = [ftsQuery]

  if (opts.type) {
    ftsConditions.push('b.type = ?')
    ftsParams.push(opts.type)
  }

  if (opts.path) {
    ftsConditions.push("b.path LIKE ? || '%'")
    ftsParams.push(opts.path)
  }

  ftsParams.push(limit)

  const ftsSql = `
    SELECT b.guid, b.name, b.url, b.path, b.type,
           highlight(bookmarks_fts, 0, '[', ']') AS name_hl,
           highlight(bookmarks_fts, 1, '[', ']') AS url_hl,
           b.date_added
    FROM bookmarks_fts
    JOIN bookmarks b ON b.rowid = bookmarks_fts.rowid
    WHERE ${ftsConditions.join(' AND ')}
    ORDER BY ${orderByDate ? 'b.date_added DESC' : 'rank'}
    LIMIT ?
  `

  const ftsResults = db.prepare(ftsSql).all(...ftsParams) as SearchResult[]

  if (!needsFuzzy) {
    if (orderByDate) ftsResults.reverse()
    return ftsResults
  }

  if (!orderByDate && ftsResults.length >= limit) return ftsResults

  // --- Phase 2: Fuzzy supplement ---
  const ftsGuids = new Set(ftsResults.map(r => r.guid))
  const textExpr = "b.name || ' ' || COALESCE(b.url, '') || ' ' || b.path"
  const fuzzyConditions: string[] = []
  const fuzzyParams: (string | number)[] = []

  for (const term of terms) {
    if (maxEditDistance(term.length) > 0) {
      fuzzyConditions.push(`fuzzy_match(${textExpr}, ?) = 1`)
      fuzzyParams.push(term)
    } else {
      fuzzyConditions.push(`INSTR(LOWER(${textExpr}), LOWER(?)) > 0`)
      fuzzyParams.push(term)
    }
  }

  if (ftsGuids.size > 0) {
    fuzzyConditions.push(`b.guid NOT IN (${[...ftsGuids].map(() => '?').join(',')})`)
    fuzzyParams.push(...ftsGuids)
  }

  if (opts.type) {
    fuzzyConditions.push('b.type = ?')
    fuzzyParams.push(opts.type)
  }

  if (opts.path) {
    fuzzyConditions.push("b.path LIKE ? || '%'")
    fuzzyParams.push(opts.path)
  }

  const fuzzyLimit = orderByDate ? limit : limit - ftsResults.length
  fuzzyParams.push(fuzzyLimit)

  const fuzzySql = `
    SELECT b.guid, b.name, b.url, b.path, b.type,
           b.name AS name_hl, b.url AS url_hl, b.date_added
    FROM bookmarks b
    WHERE ${fuzzyConditions.join(' AND ')}
    ORDER BY b.date_added DESC
    LIMIT ?
  `

  const fuzzyResults = db.prepare(fuzzySql).all(...fuzzyParams) as SearchResult[]

  if (fuzzyResults.length === 0) {
    if (orderByDate) ftsResults.reverse()
    return ftsResults
  }

  for (const r of fuzzyResults) {
    r.name_hl = fuzzyHighlight(r.name, terms)
    if (r.url) r.url_hl = fuzzyHighlight(r.url, terms)
  }

  if (orderByDate) {
    const all = [...ftsResults, ...fuzzyResults]
    all.sort((a, b) => {
      const da = a.date_added ?? ''
      const db2 = b.date_added ?? ''
      return da > db2 ? -1 : da < db2 ? 1 : 0
    })
    return all.slice(0, limit).reverse()
  }

  return [...ftsResults, ...fuzzyResults.slice(0, limit - ftsResults.length)]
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
