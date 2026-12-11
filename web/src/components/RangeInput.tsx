import { useEffect, useMemo, useState } from 'react'
import { COMBOS_OF_CLASS, combosToClasses, formatRange, parseRange, rangePercent } from '../lib/cards'
import { Grid, GridCell } from './Grid'

type Props = {
  label: string
  value: string
  onChange: (text: string) => void
  color?: string
}

/** Range text box with a paintable 13x13 grid. */
export function RangeInput({ label, value, onChange, color = '#34d399' }: Props) {
  const parsed = useMemo(() => parseRange(value), [value])
  const [open, setOpen] = useState(false)
  const [paintWeight, setPaintWeight] = useState(100)
  const [paintValue, setPaintValue] = useState(1)
  const [draft, setDraft] = useState(value)
  useEffect(() => setDraft(value), [value])

  const cells: GridCell[] = useMemo(() => {
    const cls = combosToClasses(parsed.weights)
    return Array.from(cls, (w) => ({ freqs: [w > 0 ? 1 : 0], weight: w }))
  }, [parsed])

  const paint = (cls: number, first: boolean) => {
    const w = new Float32Array(parsed.weights)
    let v = paintValue
    if (first) {
      const cur = combosToClasses(w)[cls]
      v = cur > 0.001 ? 0 : paintWeight / 100
      setPaintValue(v)
    }
    for (const i of COMBOS_OF_CLASS[cls]) w[i] = v
    onChange(formatRange(w))
  }

  return (
    <div className="field">
      <label className="row" style={{ justifyContent: 'space-between' }}>
        <span>{label}</span>
        <span className="subtle">{rangePercent(parsed.weights).toFixed(1)}% · {Math.round(rangePercent(parsed.weights) * 13.26)}콤보</span>
      </label>
      <textarea
        className={parsed.error ? 'invalid' : ''}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => onChange(draft)}
        spellCheck={false}
        placeholder="예: 22+,A2s+,KTo+,AsKs,QJs:0.5"
      />
      {parsed.error && <div className="error">{parsed.error}</div>}
      <div className="row" style={{ marginTop: 4 }}>
        <button className={`btn small${open ? ' on' : ''}`} onClick={() => setOpen(!open)}>
          {open ? '그리드 닫기' : '그리드로 편집'}
        </button>
        {open && (
          <>
            <span className="subtle">칠할 가중치</span>
            <input
              type="number"
              min={1}
              max={100}
              value={paintWeight}
              onChange={(e) => setPaintWeight(Math.max(1, Math.min(100, Number(e.target.value) || 100)))}
              style={{ width: 64 }}
            />
            <span className="subtle">%</span>
            <button className="btn small" onClick={() => onChange('')}>
              비우기
            </button>
          </>
        )}
      </div>
      {open && (
        <div style={{ marginTop: 8 }}>
          <Grid cells={cells} colors={[color]} onPaint={paint} />
          <div className="subtle" style={{ marginTop: 4 }}>
            칸을 누르거나 끌어서 넣고 뺍니다.
          </div>
        </div>
      )}
    </div>
  )
}
