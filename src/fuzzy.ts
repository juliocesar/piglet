/**
 * Optimal String Alignment distance (restricted Damerau-Levenshtein).
 * Counts insertions, deletions, substitutions, and adjacent transpositions.
 */
export function damerauLevenshtein(a: string, b: string): number {
  const la = a.length
  const lb = b.length

  if (la === 0) return lb
  if (lb === 0) return la

  const d: number[][] = Array.from({ length: la + 1 }, () => Array(lb + 1).fill(0))

  for (let i = 0; i <= la; i++) d[i][0] = i
  for (let j = 0; j <= lb; j++) d[0][j] = j

  for (let i = 1; i <= la; i++) {
    for (let j = 1; j <= lb; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1
      d[i][j] = Math.min(
        d[i - 1][j] + 1,
        d[i][j - 1] + 1,
        d[i - 1][j - 1] + cost,
      )
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
        d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1)
      }
    }
  }

  return d[la][lb]
}

export function maxEditDistance(termLength: number): number {
  if (termLength <= 2) return 0
  if (termLength <= 4) return 1
  if (termLength <= 8) return 2
  return 3
}

export function hasFuzzyMatch(text: string, term: string): boolean {
  const termLower = term.toLowerCase()
  const dist = maxEditDistance(termLower.length)
  if (dist === 0) return false
  const tokens = text.toLowerCase().match(/[a-z0-9]+/g) ?? []
  return tokens.some(token => damerauLevenshtein(token, termLower) <= dist)
}

export function fuzzyHighlight(text: string, terms: string[]): string {
  return text.replace(/[a-zA-Z0-9]+/g, word => {
    const w = word.toLowerCase()
    for (const term of terms) {
      const t = term.toLowerCase()
      if (damerauLevenshtein(w, t) <= maxEditDistance(t.length)) {
        return `[${word}]`
      }
    }
    return word
  })
}
