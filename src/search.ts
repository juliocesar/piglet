import { openDb, search, getStats } from './db/index.js'
import type { SearchResult } from './types.js'

function formatResult(result: SearchResult): string {
  const lines = [`  ${result.name_hl}`]

  if (result.url_hl) {
    lines.push(`  ${result.url_hl}`)
  }

  lines.push(`  ${result.path}`)

  return lines.join('\n')
}

export function run(query: string): void {
  if (!query.trim()) {
    console.error('Usage: piglet <query>')
    process.exit(1)
  }

  const db = openDb()

  try {
    const results = search(db, query)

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
