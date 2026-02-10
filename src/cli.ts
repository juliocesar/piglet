import { run } from './search.js'

const query = process.argv.slice(2).join(' ')
run(query)
