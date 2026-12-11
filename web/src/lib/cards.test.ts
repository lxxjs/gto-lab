// Run: npm test (node --experimental-strip-types)
import assert from 'node:assert/strict'
import { parseRange, formatRange, rangePercent, comboIndex, cardIndex, classIndex, classLabel, COMBOS } from './cards.ts'

const pct = (s: string) => rangePercent(parseRange(s).weights)
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-6, `${a} vs ${b}`)

near(pct('AA'), (6 / 1326) * 100)
near(pct('AKs'), (4 / 1326) * 100)
near(pct('AK'), (16 / 1326) * 100)
near(pct('22+'), (78 / 1326) * 100)
near(pct('A2s+'), (48 / 1326) * 100)
near(pct('KTo+'), (36 / 1326) * 100)
near(pct('22-55'), (24 / 1326) * 100)
near(pct('A2s-A5s'), (16 / 1326) * 100)
near(pct('AKs:0.5'), (2 / 1326) * 100)
near(pct('AsKs'), (1 / 1326) * 100)
assert.ok(parseRange('XX').error)
assert.ok(parseRange('AAs').error)

// round trip
for (const s of ['TT+,AQs+,AKo', '22-55,A2s-A5s,KTo+:0.5', 'AsKs,QQ', '66,ATs,K9o']) {
  const w = parseRange(s).weights
  const back = parseRange(formatRange(w)).weights
  assert.deepEqual(Array.from(back), Array.from(w), `round trip ${s} -> ${formatRange(w)}`)
}
assert.equal(formatRange(parseRange('TT+').weights), 'TT+')
assert.equal(formatRange(parseRange('AQs+').weights), 'AQs+')

// encoding matches Rust
assert.equal(comboIndex(cardIndex('As'), cardIndex('Ks')), comboIndex(cardIndex('Ks'), cardIndex('As')))
assert.equal(classLabel(classIndex(cardIndex('As'), cardIndex('Ks'))), 'AKs')
assert.equal(classLabel(classIndex(cardIndex('As'), cardIndex('Kd'))), 'AKo')
assert.equal(COMBOS.length, 1326)
console.log('cards tests passed')
