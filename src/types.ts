export interface ChromeBookmarkNode {
  id: string
  guid: string
  name: string
  type: 'url' | 'folder'
  url?: string
  children?: ChromeBookmarkNode[]
  date_added: string
  date_last_used?: string
  date_modified?: string
}

export interface ChromeBookmarksFile {
  checksum: string
  version: number
  roots: {
    bookmark_bar: ChromeBookmarkNode
    other: ChromeBookmarkNode
    synced: ChromeBookmarkNode
  }
}

export interface FlatBookmark {
  guid: string
  id: string
  name: string
  type: 'url' | 'folder'
  url?: string
  parentGuid: string
  path: string
  dateAdded: string
  dateLastUsed?: string
  dateModified?: string
}

export type ChangeOperation = 'added' | 'updated' | 'deleted'

export interface ChangeEvent {
  timestamp: string
  operation: ChangeOperation
  bookmark: FlatBookmark
  previousBookmark?: FlatBookmark
  changedFields?: string[]
}

export interface DaemonEvent {
  timestamp: string
  operation: 'daemon_start' | 'daemon_stop'
  bookmarkCount: number
}

export type LogEvent = ChangeEvent | DaemonEvent

export interface SearchResult {
  guid: string
  name: string
  url: string | null
  path: string
  type: 'url' | 'folder'
  name_hl: string
  url_hl: string | null
  date_added?: string
}
