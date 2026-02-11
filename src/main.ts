import { watch, type FSWatcher } from 'node:fs'
import type Database from 'better-sqlite3'
import { BOOKMARKS_DIR, BOOKMARKS_FILENAME, BOOKMARKS_PATH, DEBOUNCE_MS } from './config.js'
import { readBookmarksFile, flattenBookmarks } from './bookmarks.js'
import { diffSnapshots } from './diff.js'
import { logEvent } from './logger.js'
import { openDb, syncAll, rebuildFts, applyEvents } from './db/index.js'
import type { ChangeEvent, FlatBookmark } from './types.js'

let previousChecksum: string | null = null
let previousSnapshot: Map<string, FlatBookmark> = new Map()
let watcher: FSWatcher | null = null
let debounceTimer: ReturnType<typeof setTimeout> | null = null
let db: Database.Database | null = null

function formatChange(event: ChangeEvent): string {
  const { operation, bookmark, changedFields } = event
  const tag = operation.toUpperCase()
  const url = bookmark.url ? ` (${bookmark.url})` : ''
  const fields = changedFields ? ` [${changedFields.join(', ')}]` : ''

  return `[${event.timestamp}] ${tag}: "${bookmark.name}"${url} in ${bookmark.path}${fields}`
}

async function handleChange(): Promise<void> {
  const file = await readBookmarksFile(BOOKMARKS_PATH)
  if (!file) return

  if (file.checksum === previousChecksum) return

  const current = flattenBookmarks(file)
  const events = diffSnapshots(previousSnapshot, current)

  if (db && events.length > 0) {
    applyEvents(db, events)
  }

  for (const event of events) {
    await logEvent(event)
    console.log(formatChange(event))
  }

  if (events.length === 0) {
    console.log(`[${new Date().toISOString()}] Checksum changed but no bookmark diff detected`)
  }

  previousChecksum = file.checksum
  previousSnapshot = current
}

function debouncedChange(): void {
  if (debounceTimer) clearTimeout(debounceTimer)
  debounceTimer = setTimeout(() => {
    handleChange().catch(err => console.error('Error handling change:', err))
  }, DEBOUNCE_MS)
}

export async function start(): Promise<void> {
  console.log(`Piglet daemon starting — watching ${BOOKMARKS_PATH}`)

  const file = await readBookmarksFile(BOOKMARKS_PATH)
  if (!file) {
    console.error('Could not read initial bookmarks file. Exiting.')
    process.exit(1)
  }

  previousChecksum = file.checksum
  previousSnapshot = flattenBookmarks(file)

  db = openDb()
  const synced = syncAll(db, previousSnapshot)
  rebuildFts(db)
  console.log(`Synced ${synced} bookmarks to index`)

  const count = previousSnapshot.size
  await logEvent({
    timestamp: new Date().toISOString(),
    operation: 'daemon_start' as const,
    bookmarkCount: count,
  })
  console.log(`Loaded ${count} bookmarks. Watching for changes...`)

  // Watch the parent directory, not the file itself. Chrome writes bookmarks
  // atomically (write tmp + rename), which replaces the inode and kills a
  // file-level watcher. Directory watching catches the rename reliably.
  watcher = watch(BOOKMARKS_DIR, (eventType, filename) => {
    if (filename === BOOKMARKS_FILENAME) {
      debouncedChange()
    }
  })

  watcher.on('error', err => {
    console.error('Watcher error:', err)
  })
}

function shutdown(): void {
  console.log('\nShutting down...')
  if (debounceTimer) clearTimeout(debounceTimer)
  if (watcher) watcher.close()
  if (db) db.close()

  logEvent({
    timestamp: new Date().toISOString(),
    operation: 'daemon_stop' as const,
    bookmarkCount: previousSnapshot.size,
  })
    .catch(err => console.error('Error logging shutdown:', err))
    .finally(() => process.exit(0))
}

process.on('SIGINT', shutdown)
process.on('SIGTERM', shutdown)
