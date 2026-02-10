import { start } from './main.js'

start().catch(err => {
  console.error('Fatal error:', err)
  process.exit(1)
})
