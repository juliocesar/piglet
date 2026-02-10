import { readFile } from 'node:fs/promises'
import type { ChromeBookmarkNode, ChromeBookmarksFile, FlatBookmark } from './types.js'

export async function readBookmarksFile(path: string): Promise<ChromeBookmarksFile | null> {
  try {
    const raw = await readFile(path, 'utf-8')

    return JSON.parse(raw) as ChromeBookmarksFile
  } catch (err) {
    const code = (err as NodeJS.ErrnoException).code
    if (code === 'ENOENT') {
      console.error(`Bookmarks file not found: ${path}`)
    } else {
      console.error(`Failed to read bookmarks file:`, err)
    }

    return null
  }
}

export function flattenBookmarks(file: ChromeBookmarksFile): Map<string, FlatBookmark> {
  const map = new Map<string, FlatBookmark>()

  const roots: [string, ChromeBookmarkNode][] = [
    ['bookmark_bar', file.roots.bookmark_bar],
    ['other', file.roots.other],
    ['synced', file.roots.synced],
  ]

  for (const [rootName, rootNode] of roots) {
    walk(rootNode, rootName, rootNode.guid, map)
  }

  return map
}

function walk(
  node: ChromeBookmarkNode,
  path: string,
  parentGuid: string,
  map: Map<string, FlatBookmark>,
): void {
  const flat: FlatBookmark = {
    guid: node.guid,
    id: node.id,
    name: node.name,
    type: node.type,
    url: node.url,
    parentGuid,
    path,
    dateAdded: node.date_added,
    dateLastUsed: node.date_last_used,
    dateModified: node.date_modified,
  }

  map.set(node.guid, flat)

  if (node.children) {
    for (const child of node.children) {
      walk(child, `${path}/${child.name}`, node.guid, map)
    }
  }
}
