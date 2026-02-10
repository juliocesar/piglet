import { appendFile, mkdir } from 'node:fs/promises'
import { LOG_DIR, LOG_FILE } from './config.js'
import type { LogEvent } from './types.js'

let initialized = false

async function ensureLogDir(): Promise<void> {
  if (initialized) return
  await mkdir(LOG_DIR, { recursive: true })
  initialized = true
}

export async function logEvent(event: LogEvent): Promise<void> {
  await ensureLogDir()
  const line = JSON.stringify(event) + '\n'
  await appendFile(LOG_FILE, line, 'utf-8')
}
