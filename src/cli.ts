import { run } from './search.js'

const args = process.argv.slice(2)
const byDate = args.includes('--by-date')
const query = args.filter((a) => a !== '--by-date').join(' ')
run(query, { byDate })
