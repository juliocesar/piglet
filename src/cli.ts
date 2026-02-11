import { run, reindex } from './search.js'

const args = process.argv.slice(2)

if (args.includes('--reindex')) {
  reindex()
} else {
  const byDate = args.includes('--by-date')
  const query = args.filter((a) => a !== '--by-date').join(' ')
  run(query, { byDate })
}
