import { openDb, search, syncAll, rebuildFts, getStats } from './db/index.js'
import { readBookmarksFile, flattenBookmarks } from './bookmarks.js'
import { BOOKMARKS_PATH } from './config.js'
import type { SearchResult } from './types.js'

const YELLOW = '\x1b[33m'
const DIM = '\x1b[2m'
const RESET = '\x1b[0m'

// Chrome stores timestamps as microseconds since 1601-01-01 (WebKit epoch).
const WEBKIT_EPOCH_OFFSET_MS = 11644473600000

function highlight(text: string): string {
  return text.replaceAll('[', YELLOW).replaceAll(']', RESET)
}

function formatDate(dateAdded: string | undefined): string | null {
  if (!dateAdded || dateAdded === '0') return null

  const ms = Number(dateAdded) / 1000 - WEBKIT_EPOCH_OFFSET_MS
  if (!Number.isFinite(ms) || ms <= 0) return null

  const date = new Date(ms)
  const absolute = date.toLocaleString('en-US', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
    second: '2-digit',
    hour12: true,
  })

  return `added ${relativeTime(ms)} (${absolute})`
}

function relativeTime(ms: number): string {
  const seconds = Math.round((Date.now() - ms) / 1000)
  if (seconds < 60) return 'just now'

  const units: [number, string][] = [
    [60, 'minute'],
    [60, 'hour'],
    [24, 'day'],
    [30, 'month'],
    [12, 'year'],
  ]

  let value = seconds
  let unit = 'second'
  for (const [size, name] of units) {
    if (value < size) break
    value = Math.floor(value / size)
    unit = name
  }

  return `${value} ${unit}${value === 1 ? '' : 's'} ago`
}

function formatResult(result: SearchResult): string {
  const lines = [`  ${highlight(result.name_hl)}`]

  if (result.url_hl) {
    lines.push(`  ${highlight(result.url_hl)}`)
  }

  const parentPath = result.path.endsWith(result.name)
    ? result.path.slice(0, -(result.name.length + 1))
    : result.path

  const date = formatDate(result.date_added)
  const meta = [parentPath, date].filter(Boolean).join('  ·  ')
  if (meta) {
    lines.push(`  ${DIM}${meta}${RESET}`)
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
    console.error('Usage: piglet [--by-relevance] <query>')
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
