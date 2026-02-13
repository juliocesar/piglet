// Printed after `npm i -g piglet` / `pnpm add -g piglet`.
// Must never fail the install: always exit 0, swallow every error.
try {
  // Skip the banner in CI / non-interactive installs to avoid noise.
  if (!process.env.CI) {
    process.stdout.write(`
piglet installed.

  Search your bookmarks:   piglet react hooks
  Start the background watcher (keeps the index fresh, runs at login):
                           piglet install
  Check status:            piglet status

`)
  }
} catch {
  // ignore
}

process.exit(0)
