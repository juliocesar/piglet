#!/usr/bin/env node

const COMMANDS = new Set([
  'search',
  'watch',
  'install',
  'uninstall',
  'status',
  'reindex',
])

async function printVersion(): Promise<void> {
  // Resolve version from the shipped package.json (dist/cli.js -> ../package.json).
  const { readFileSync } = await import('node:fs')
  const { fileURLToPath } = await import('node:url')
  const { join, dirname } = await import('node:path')
  const here = dirname(fileURLToPath(import.meta.url))
  const pkg = JSON.parse(readFileSync(join(here, '..', 'package.json'), 'utf8'))
  console.log(pkg.version)
}

function printHelp(): void {
  console.log(`piglet — search and watch your Chrome bookmarks (macOS)

Usage:
  piglet <query...>            Search bookmarks (default)
  piglet search <query...>     Explicit search (use when a query word is a command name)
  piglet watch                 Run the watcher in the foreground
  piglet install               Register the background watcher as a macOS LaunchAgent
  piglet uninstall             Remove the LaunchAgent
  piglet status                Show whether the watcher is running and index stats
  piglet reindex               Rebuild the index from the live Bookmarks file
  piglet --version, -v         Print version
  piglet --help, -h            Print this help

Search flags:
  --by-relevance               Order results by FTS relevance instead of date
  --by-date                    Order results chronologically (default)`)
}

async function search(args: string[]): Promise<void> {
  const { run } = await import('./search.js')
  const byDate = !args.includes('--by-relevance')
  const query = args
    .filter((a) => a !== '--by-date' && a !== '--by-relevance')
    .join(' ')
  run(query, { byDate })
}

async function main(): Promise<void> {
  const argv = process.argv.slice(2)
  const first = argv[0]

  if (first === '--version' || first === '-v') {
    await printVersion()
    return
  }

  if (first === '--help' || first === '-h') {
    printHelp()
    return
  }

  if (first && COMMANDS.has(first)) {
    const rest = argv.slice(1)
    switch (first) {
      case 'search':
        await search(rest)
        return
      case 'watch': {
        const { start } = await import('./main.js')
        await start()
        return
      }
      case 'install': {
        const { install } = await import('./launchagent.js')
        install()
        return
      }
      case 'uninstall': {
        const { uninstall } = await import('./launchagent.js')
        uninstall()
        return
      }
      case 'status': {
        const { status } = await import('./launchagent.js')
        status()
        return
      }
      case 'reindex': {
        const { reindex } = await import('./search.js')
        await reindex()
        return
      }
    }
  }

  // No known command: treat the whole arg list as a search query.
  await search(argv)
}

main().catch((err) => {
  console.error('Fatal error:', err)
  process.exit(1)
})
