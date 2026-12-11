import { useRef } from 'react'
import { classLabel } from '../lib/cards'

export type GridCell = {
  /** frequency of each action (same order as `colors`), 0..1 */
  freqs: number[]
  /** share of the class still in range, 0..1 (cells under 1 are drawn shorter) */
  weight: number
  /** optional small text at the bottom right */
  sub?: string
}

type Props = {
  cells: GridCell[]
  colors: string[]
  selected?: number | null
  onHover?: (cls: number | null) => void
  onSelect?: (cls: number) => void
  /** paint mode: called on mousedown and while dragging */
  onPaint?: (cls: number, first: boolean) => void
}

export function Grid({ cells, colors, selected, onHover, onSelect, onPaint }: Props) {
  const painting = useRef(false)
  return (
    <div
      className="grid"
      onMouseLeave={() => {
        painting.current = false
        onHover?.(null)
      }}
      onMouseUp={() => (painting.current = false)}
    >
      {cells.map((cell, cls) => {
        const present = cell.weight > 0.001
        const rest = Math.max(0, 1 - cell.freqs.reduce((a, b) => a + b, 0))
        return (
          <div
            key={cls}
            className={`cell${present ? '' : ' dim'}${selected === cls ? ' sel' : ''}`}
            onMouseEnter={() => {
              onHover?.(cls)
              if (painting.current) onPaint?.(cls, false)
            }}
            onMouseDown={(e) => {
              e.preventDefault()
              if (onPaint) {
                painting.current = true
                onPaint(cls, true)
              }
              onSelect?.(cls)
            }}
          >
            {present && (
              <div className="bars" style={{ top: `${(1 - Math.min(1, cell.weight)) * 100}%` }}>
                {cell.freqs.map((f, i) =>
                  f > 0.0005 ? <div key={i} style={{ width: `${f * 100}%`, background: colors[i] }} /> : null,
                )}
                {rest > 0.0005 && <div style={{ width: `${rest * 100}%`, background: 'var(--fold)' }} />}
              </div>
            )}
            <span className="lbl">{classLabel(cls)}</span>
            {cell.sub && <span className="sub">{cell.sub}</span>}
          </div>
        )
      })}
    </div>
  )
}

export function CardChip({ card, small }: { card: string; small?: boolean }) {
  const s = card[1]
  const sym = { c: '♣', d: '♦', h: '♥', s: '♠' }[s] ?? '?'
  const color = s === 'h' ? '#dc2626' : s === 'd' ? '#2563eb' : s === 'c' ? '#15803d' : '#111'
  return (
    <span className={`cardchip${small ? ' sm' : ''}`} style={{ color }}>
      {card[0]}
      <span className="s">{sym}</span>
    </span>
  )
}

export function Cards({ text, small }: { text: string; small?: boolean }) {
  const t = text.replace(/[\s,]/g, '')
  const out = []
  for (let i = 0; i + 1 < t.length; i += 2) out.push(<CardChip key={i} card={t.slice(i, i + 2)} small={small} />)
  return <span className="row" style={{ gap: 3, display: 'inline-flex' }}>{out}</span>
}
