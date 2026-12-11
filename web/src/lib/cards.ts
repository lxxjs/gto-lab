// Card, combo and range helpers. Encoding matches the Rust core:
// card = rank * 4 + suit (rank 0 = deuce .. 12 = ace, suits c d h s),
// combo index = hi * (hi - 1) / 2 + lo.

export const RANKS = '23456789TJQKA'
export const SUITS = 'cdhs'
export const SUIT_SYMBOL: Record<string, string> = { c: '♣', d: '♦', h: '♥', s: '♠' }
export const NUM_COMBOS = 1326

export type Combo = [number, number]

export function cardIndex(s: string): number {
  const r = RANKS.indexOf(s[0]?.toUpperCase())
  const u = SUITS.indexOf(s[1]?.toLowerCase())
  if (s.length !== 2 || r < 0 || u < 0) return -1
  return r * 4 + u
}

export function cardStr(c: number): string {
  return RANKS[c >> 2] + SUITS[c & 3]
}

export function parseCards(s: string): number[] | null {
  const t = s.replace(/[\s,]/g, '')
  if (t.length % 2) return null
  const out: number[] = []
  for (let i = 0; i < t.length; i += 2) {
    const c = cardIndex(t.slice(i, i + 2))
    if (c < 0 || out.includes(c)) return null
    out.push(c)
  }
  return out
}

export function comboIndex(a: number, b: number): number {
  const [lo, hi] = a < b ? [a, b] : [b, a]
  return (hi * (hi - 1)) / 2 + lo
}

export const COMBOS: Combo[] = (() => {
  const v: Combo[] = new Array(NUM_COMBOS)
  for (let hi = 1; hi < 52; hi++) for (let lo = 0; lo < hi; lo++) v[comboIndex(lo, hi)] = [lo, hi]
  return v
})()

// Grid: row/col 0 = ace. Suited above the diagonal, offsuit below.
export const GRID_RANKS = 'AKQJT98765432'

export function classIndex(a: number, b: number): number {
  const ra = a >> 2
  const rb = b >> 2
  const hi = Math.max(ra, rb)
  const lo = Math.min(ra, rb)
  const gh = 12 - hi
  const gl = 12 - lo
  if (hi === lo) return gh * 13 + gh
  if ((a & 3) === (b & 3)) return gh * 13 + gl
  return gl * 13 + gh
}

export function classLabel(cls: number): string {
  const r = Math.floor(cls / 13)
  const c = cls % 13
  if (r === c) return GRID_RANKS[r] + GRID_RANKS[r]
  if (r < c) return GRID_RANKS[r] + GRID_RANKS[c] + 's'
  return GRID_RANKS[c] + GRID_RANKS[r] + 'o'
}

export function classComboCount(cls: number): number {
  const r = Math.floor(cls / 13)
  const c = cls % 13
  return r === c ? 6 : r < c ? 4 : 12
}

export const CLASS_OF_COMBO: number[] = COMBOS.map(([a, b]) => classIndex(a, b))

export const COMBOS_OF_CLASS: number[][] = (() => {
  const v: number[][] = Array.from({ length: 169 }, () => [])
  CLASS_OF_COMBO.forEach((cls, i) => v[cls].push(i))
  return v
})()

/** Expand per-class weights (169) to per-combo weights (1326). */
export function classToCombos(w: ArrayLike<number>): Float32Array {
  const out = new Float32Array(NUM_COMBOS)
  for (let i = 0; i < NUM_COMBOS; i++) out[i] = w[CLASS_OF_COMBO[i]]
  return out
}

/** Average combo weights per class. */
export function combosToClasses(w: ArrayLike<number>): Float32Array {
  const out = new Float32Array(169)
  for (let i = 0; i < NUM_COMBOS; i++) out[CLASS_OF_COMBO[i]] += w[i]
  for (let c = 0; c < 169; c++) out[c] /= classComboCount(c)
  return out
}

export function rangePercent(w: ArrayLike<number>): number {
  let s = 0
  for (let i = 0; i < w.length; i++) s += w[i]
  return (s / NUM_COMBOS) * 100
}

const rankOf = (ch: string) => RANKS.indexOf(ch.toUpperCase())

function setClass(out: Float32Array, hi: number, lo: number, kind: 's' | 'o' | '' | 'p', w: number) {
  const gh = 12 - hi
  const gl = 12 - lo
  const targets: number[] = []
  if (hi === lo) targets.push(gh * 13 + gh)
  else {
    if (kind !== 'o') targets.push(gh * 13 + gl)
    if (kind !== 's') targets.push(gl * 13 + gh)
  }
  for (const cls of targets) for (const i of COMBOS_OF_CLASS[cls]) out[i] = w
}

/**
 * Parse a range string into 1326 combo weights.
 * Supports: AA, AKs, AKo, AK, TT+, A2s+, KTo+, 22-55, A2s-A5s, AsKs,
 * and weights with ":" (e.g. AKs:0.5 or AKs:50%).
 */
export function parseRange(text: string): { weights: Float32Array; error: string | null } {
  const out = new Float32Array(NUM_COMBOS)
  const tokens = text.split(/[\s,]+/).filter(Boolean)
  for (const raw of tokens) {
    let tok = raw
    let w = 1
    const colon = tok.indexOf(':')
    if (colon >= 0) {
      const ws = tok.slice(colon + 1)
      tok = tok.slice(0, colon)
      w = ws.endsWith('%') ? parseFloat(ws) / 100 : parseFloat(ws)
      if (!(w >= 0 && w <= 1)) return { weights: out, error: `가중치를 읽을 수 없습니다: ${raw}` }
    }
    // specific combo, e.g. AsKs
    if (/^[2-9TJQKA][cdhs][2-9TJQKA][cdhs]$/i.test(tok)) {
      const a = cardIndex(tok.slice(0, 2))
      const b = cardIndex(tok.slice(2, 4))
      if (a === b) return { weights: out, error: `같은 카드가 두 번 있습니다: ${raw}` }
      out[comboIndex(a, b)] = w
      continue
    }
    const m = /^([2-9TJQKA])([2-9TJQKA])([so]?)(\+?)(?:-([2-9TJQKA])([2-9TJQKA])([so]?))?$/i.exec(tok)
    if (!m) return { weights: out, error: `읽을 수 없는 항목: ${raw}` }
    let r1 = rankOf(m[1])
    let r2 = rankOf(m[2])
    const kind = (m[3]?.toLowerCase() ?? '') as 's' | 'o' | ''
    const plus = m[4] === '+'
    if (r1 < r2) [r1, r2] = [r2, r1]
    if (r1 === r2 && kind) return { weights: out, error: `페어에는 s/o를 붙이지 않습니다: ${raw}` }
    if (m[5]) {
      let e1 = rankOf(m[5])
      let e2 = rankOf(m[6])
      if (e1 < e2) [e1, e2] = [e2, e1]
      if (r1 === r2) {
        if (e1 !== e2) return { weights: out, error: `범위 형식 오류: ${raw}` }
        for (let r = Math.min(r1, e1); r <= Math.max(r1, e1); r++) setClass(out, r, r, 'p', w)
      } else {
        if (e1 !== r1) return { weights: out, error: `범위의 높은 카드가 같아야 합니다: ${raw}` }
        for (let k = Math.min(r2, e2); k <= Math.max(r2, e2); k++) setClass(out, r1, k, kind, w)
      }
      continue
    }
    if (plus) {
      if (r1 === r2) for (let r = r1; r <= 12; r++) setClass(out, r, r, 'p', w)
      else for (let k = r2; k < r1; k++) setClass(out, r1, k, kind, w)
      continue
    }
    setClass(out, r1, r2, kind, w)
  }
  return { weights: out, error: null }
}

function fmtWeight(w: number): string {
  return w >= 0.995 ? '' : `:${Math.round(w * 100) / 100}`
}

/** Compact range string from 1326 combo weights (class-level, with + and - runs). */
export function formatRange(w: ArrayLike<number>): string {
  const cls = combosToClasses(w)
  // class weights must be uniform to use class notation; otherwise list combos
  const parts: string[] = []
  const uniform = (c: number) => {
    const ids = COMBOS_OF_CLASS[c]
    const v = w[ids[0]]
    return ids.every((i) => Math.abs(w[i] - v) < 1e-3)
  }
  const q = (x: number) => Math.round(x * 100) / 100
  // pairs
  {
    let run: number[] = []
    const flush = () => {
      if (!run.length) return
      const wt = q(cls[run[0] * 14])
      const hiR = 12 - run[0]
      const loR = 12 - run[run.length - 1]
      const p = (r: number) => RANKS[r] + RANKS[r]
      if (run.length === 1) parts.push(p(hiR) + fmtWeight(wt))
      else if (hiR === 12) parts.push(p(loR) + '+' + fmtWeight(wt))
      else parts.push(`${p(hiR)}-${p(loR)}${fmtWeight(wt)}`)
      run = []
    }
    for (let g = 0; g < 13; g++) {
      const c = g * 14
      if (cls[c] > 0.005 && uniform(c)) {
        if (run.length && q(cls[run[0] * 14]) !== q(cls[c])) flush()
        run.push(g)
      } else {
        flush()
        if (cls[c] > 0.005) for (const i of COMBOS_OF_CLASS[c]) if (w[i] > 0.005) parts.push(cardStr(COMBOS[i][1]) + cardStr(COMBOS[i][0]) + fmtWeight(w[i]))
      }
    }
    flush()
  }
  // suited and offsuit, per high card
  for (const suited of [true, false]) {
    for (let gh = 0; gh < 13; gh++) {
      let run: number[] = []
      const tag = suited ? 's' : 'o'
      const cellOf = (gl: number) => (suited ? gh * 13 + gl : gl * 13 + gh)
      const flush = () => {
        if (!run.length) return
        const wt = q(cls[cellOf(run[0])])
        const hi = GRID_RANKS[gh]
        const first = GRID_RANKS[run[0]]
        const last = GRID_RANKS[run[run.length - 1]]
        if (run.length === 1) parts.push(hi + first + tag + fmtWeight(wt))
        else if (run[0] === gh + 1) parts.push(hi + last + tag + '+' + fmtWeight(wt))
        else parts.push(`${hi}${first}${tag}-${hi}${last}${tag}${fmtWeight(wt)}`)
        run = []
      }
      for (let gl = gh + 1; gl < 13; gl++) {
        const c = cellOf(gl)
        if (cls[c] > 0.005 && uniform(c)) {
          if (run.length && q(cls[cellOf(run[0])]) !== q(cls[c])) flush()
          run.push(gl)
        } else {
          flush()
          if (cls[c] > 0.005)
            for (const i of COMBOS_OF_CLASS[c]) if (w[i] > 0.005) parts.push(cardStr(COMBOS[i][1]) + cardStr(COMBOS[i][0]) + fmtWeight(w[i]))
        }
      }
      flush()
    }
  }
  return parts.join(',')
}

export function prettyCard(c: string): { rank: string; suit: string; color: string } {
  const s = c[1]
  const color = s === 'h' ? 'var(--heart)' : s === 'd' ? 'var(--diamond)' : s === 'c' ? 'var(--club)' : 'var(--spade)'
  return { rank: c[0], suit: SUIT_SYMBOL[s], color }
}
