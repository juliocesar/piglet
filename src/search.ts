import { openDb, search, syncAll, rebuildFts, getStats } from './db/index.js'
import { readBookmarksFile, flattenBookmarks } from './bookmarks.js'
import { BOOKMARKS_PATH } from './config.js'
import type { SearchResult } from './types.js'

const YELLOW = '\x1b[33m'
const RESET = '\x1b[0m'

function highlight(text: string): string {
  return text.replaceAll('[', YELLOW).replaceAll(']', RESET)
}

function formatResult(result: SearchResult): string {
  const lines = [`  ${highlight(result.name_hl)}`]

  if (result.url_hl) {
    lines.push(`  ${highlight(result.url_hl)}`)
  }

  const parentPath = result.path.endsWith(result.name)
    ? result.path.slice(0, -(result.name.length + 1))
    : result.path
  if (parentPath) {
    lines.push(`  ${parentPath}`)
  }

  return lines.join('\n')
}

export async function reindex(): Promise<void> {
  const file = await readBookmarksFile(BOOKMARKS_PATH)
  if (!file) {
    console.error('Could not read bookmarks file.')
    process.exit(1)
  }

  const snapshot = flattenBookmarks(file)
  const db = openDb()

  try {
    const count = syncAll(db, snapshot)
    rebuildFts(db)
    console.log(`Reindexed ${count} bookmarks.`)
  } finally {
    db.close()
  }
}

export interface RunOptions {
  byDate?: boolean
}

export function run(query: string, opts: RunOptions = {}): void {
  if (!query.trim()) {
    console.error('Usage: piglet [--by-date] <query>')
    process.exit(1)
  }

  const db = openDb()

  try {
    const results = search(db, query, {
      orderBy: opts.byDate ? 'date' : 'relevance',
    })

    if (results.length === 0) {
      console.log(`No bookmarks found for "${query}"`)
      return
    }

    for (const result of results) {
      console.log(formatResult(result))
      console.log()
    }

    const stats = getStats(db)
    console.log(`Found ${results.length} bookmarks (${stats.total} indexed)`)
  } finally {
    db.close()
  }
}
