import type { ChangeEvent, FlatBookmark } from './types.js'

const COMPARED_FIELDS: (keyof FlatBookmark)[] = ['name', 'url', 'parentGuid', 'dateModified']

export function diffSnapshots(
  previous: Map<string, FlatBookmark>,
  current: Map<string, FlatBookmark>,
): ChangeEvent[] {
  const now = new Date().toISOString()
  const events: ChangeEvent[] = []

  // Detect additions and updates
  for (const [guid, bookmark] of current) {
    const prev = previous.get(guid)

    if (!prev) {
      events.push({ timestamp: now, operation: 'added', bookmark })
      continue
    }

    const changedFields: string[] = []

    for (const field of COMPARED_FIELDS) {
      if (prev[field] !== bookmark[field]) {
        changedFields.push(field)
      }
    }

    if (changedFields.length > 0) {
      events.push({
        timestamp: now,
        operation: 'updated',
        bookmark,
        previousBookmark: prev,
        changedFields,
      })
    }
  }

  // Detect deletions
  for (const [guid, bookmark] of previous) {
    if (!current.has(guid)) {
      events.push({ timestamp: now, operation: 'deleted', bookmark })
    }
  }

  return events
}
