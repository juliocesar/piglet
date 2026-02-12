import { run, reindex } from './search.js'

const args = process.argv.slice(2)

if (args.includes('--reindex')) {
  reindex()
} else {
  const byDate = !args.includes('--by-relevance')
  const query = args
    .filter((a) => a !== '--by-date' && a !== '--by-relevance')
    .join(' ')
  run(query, { byDate })
}
