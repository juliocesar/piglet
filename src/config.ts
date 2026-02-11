import { homedir } from 'node:os'
import { join } from 'node:path'

const home = homedir()

export const BOOKMARKS_DIR = join(
  home,
  'Library',
  'Application Support',
  'Google',
  'Chrome',
  'Default',
)
export const BOOKMARKS_FILENAME = 'Bookmarks'
export const BOOKMARKS_PATH = join(BOOKMARKS_DIR, BOOKMARKS_FILENAME)

export const DATA_DIR = join(home, 'Library', 'Application Support', 'Piglet')
export const LOG_DIR = join(home, 'Library', 'Logs', 'Piglet')
export const LOG_FILE = join(LOG_DIR, 'changes.log')
export const DB_PATH = join(DATA_DIR, 'bookmarks.db')
export const DEBOUNCE_MS = 100
