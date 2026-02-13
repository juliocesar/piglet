import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync, rmSync, existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { LOG_DIR } from './config.js'
import { openDb, getStats } from './db/index.js'

const LABEL = 'com.juliocesar.piglet'
const LAUNCH_AGENTS_DIR = join(homedir(), 'Library', 'LaunchAgents')
const PLIST_PATH = join(LAUNCH_AGENTS_DIR, `${LABEL}.plist`)

const STDOUT_LOG = join(LOG_DIR, 'stdout.log')
const STDERR_LOG = join(LOG_DIR, 'stderr.log')

// Absolute path to this CLI's entry (dist/cli.js), resolved at runtime so the
// plist never hardcodes an install location.
function cliEntry(): string {
  return join(dirname(fileURLToPath(import.meta.url)), 'cli.js')
}

function escapeXml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
}

function buildPlist(): string {
  const programArgs = [process.execPath, cliEntry(), 'watch']
  const argEntries = programArgs
    .map((arg) => `\t\t<string>${escapeXml(arg)}</string>`)
    .join('\n')

  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>${LABEL}</string>

	<key>ProgramArguments</key>
	<array>
${argEntries}
	</array>

	<key>RunAtLoad</key>
	<true/>

	<key>KeepAlive</key>
	<true/>

	<key>StandardOutPath</key>
	<string>${escapeXml(STDOUT_LOG)}</string>

	<key>StandardErrorPath</key>
	<string>${escapeXml(STDERR_LOG)}</string>
</dict>
</plist>
`
}

function launchctl(args: string[]): boolean {
  try {
    execFileSync('launchctl', args, { stdio: 'ignore' })
    return true
  } catch {
    return false
  }
}

function isLoaded(): boolean {
  try {
    const out = execFileSync('launchctl', ['list'], { encoding: 'utf8' })
    return out.includes(LABEL)
  } catch {
    return false
  }
}

export function install(): void {
  mkdirSync(LAUNCH_AGENTS_DIR, { recursive: true })
  mkdirSync(LOG_DIR, { recursive: true })

  writeFileSync(PLIST_PATH, buildPlist())

  // Reload if already present so the new plist takes effect.
  if (isLoaded()) {
    launchctl(['unload', PLIST_PATH])
  }
  launchctl(['load', PLIST_PATH])

  console.log(`Piglet watcher installed.

  LaunchAgent: ${PLIST_PATH}
  Logs:        ${STDOUT_LOG}
               ${STDERR_LOG}
               ${join(LOG_DIR, 'changes.log')}

It runs now and at every login. Check it with:  piglet status

Tip: re-run "piglet install" after upgrading piglet so the agent points at the new version.`)
}

export function uninstall(): void {
  if (existsSync(PLIST_PATH)) {
    launchctl(['unload', PLIST_PATH])
    rmSync(PLIST_PATH, { force: true })
    console.log(`Piglet watcher removed (${PLIST_PATH}).`)
  } else {
    console.log('Piglet watcher is not installed. Nothing to do.')
  }
}

export function status(): void {
  if (isLoaded()) {
    let pid = ''
    try {
      const out = execFileSync('launchctl', ['list'], { encoding: 'utf8' })
      const line = out.split('\n').find((l) => l.includes(LABEL))
      if (line) {
        const first = line.trim().split(/\s+/)[0]
        if (first && first !== '-') pid = ` (PID ${first})`
      }
    } catch {
      // ignore — we already know it's loaded
    }
    console.log(`Watcher: running${pid}`)
  } else {
    console.log('Watcher: not running  (run "piglet install" to start it)')
  }

  const db = openDb()
  try {
    const stats = getStats(db)
    console.log(
      `Index:   ${stats.total} bookmarks (${stats.urls} urls, ${stats.folders} folders)`,
    )
  } finally {
    db.close()
  }
}
