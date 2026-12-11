import { useEffect, useMemo, useRef, useState } from 'react'
import { cardIndex, cardStr, classIndex, classLabel, combosToClasses, parseCards, parseRange } from '../lib/cards'
import { ActionJson, NodeReport, SolverInfo, solverEngine } from '../lib/engine'
import { Cards, CardChip, Grid, GridCell } from './Grid'
import { RangeInput } from './RangeInput'

export type SolverPreset = { side: 0 | 1; range: string; note: string; nonce: number }

const PLAYER = ['OOP', 'IP']
const BET_COLORS = ['#fbbf24', '#f97316', '#ef4444', '#dc2626']

function actionColor(a: ActionJson, idx: number, acts: ActionJson[]) {
  if (a.type === 'fold') return '#5b7aa6'
  if (a.type === 'check' || a.type === 'call') return '#22c55e'
  if (a.type === 'allin') return '#991b1b'
  const bets = acts.filter((x) => x.type === 'bet')
  const k = acts.slice(0, idx).filter((x) => x.type === 'bet').length
  return BET_COLORS[Math.min(BET_COLORS.length - 1, bets.length === 1 ? 1 : k)]
}

function actionLabel(a: ActionJson, node: NodeReport) {
  const facing = Math.abs(node.contrib[0] - node.contrib[1]) > 1e-6
  const amt = a.amount ?? 0
  const pct = Math.round((amt / node.pot) * 100)
  switch (a.type) {
    case 'fold':
      return '폴드'
    case 'check':
      return '체크'
    case 'call':
      return '콜'
    case 'bet':
      return facing ? `레이즈 ${fmt(amt)}` : `벳 ${fmt(amt)} (${pct}%)`
    case 'allin':
      return `올인 ${fmt(amt)}`
  }
}

const fmt = (x: number) => (Math.round(x * 10) / 10).toString()

type Trail = { step: string; label: string }[]

const DEFAULTS = {
  board: 'Ks9d4c2h',
  oop: '22-99,A2s-AJs,K5s-KQs,Q8s+,J8s+,T8s+,97s+,86s+,75s+,64s+,54s,A8o-AJo,KTo-KQo,QTo+,JTo',
  ip: 'TT+,AQs+,AKo,K9s+,QTs+,JTs,ATo-AQo,KJo+,99-55,A5s-A2s,T9s,98s',
  pot: 10,
  stack: 40,
  turnBets: '50,100',
  turnRaises: '75',
  riverBets: '50,100',
  riverRaises: '75',
  maxRaises: 1,
  iters: 300,
  target: 0.5,
}

export function SolverView({ preset }: { preset: SolverPreset | null }) {
  const [board, setBoard] = useState(DEFAULTS.board)
  const [ranges, setRanges] = useState<[string, string]>([DEFAULTS.oop, DEFAULTS.ip])
  const [pot, setPot] = useState(DEFAULTS.pot)
  const [stack, setStack] = useState(DEFAULTS.stack)
  const [turnBets, setTurnBets] = useState(DEFAULTS.turnBets)
  const [turnRaises, setTurnRaises] = useState(DEFAULTS.turnRaises)
  const [riverBets, setRiverBets] = useState(DEFAULTS.riverBets)
  const [riverRaises, setRiverRaises] = useState(DEFAULTS.riverRaises)
  const [maxRaises, setMaxRaises] = useState(DEFAULTS.maxRaises)
  const [iters, setIters] = useState(DEFAULTS.iters)
  const [target, setTarget] = useState(DEFAULTS.target)
  const [notes, setNotes] = useState<[string, string]>(['', ''])

  const [status, setStatus] = useState<'idle' | 'building' | 'running' | 'done' | 'error'>('idle')
  const [error, setError] = useState('')
  const [info, setInfo] = useState<SolverInfo | null>(null)
  const [progress, setProgress] = useState({ iteration: 0, expl: NaN, seconds: 0 })
  const [values, setValues] = useState<number[] | null>(null)
  const stopRef = useRef(false)
  const [solvedPot, setSolvedPot] = useState(pot)

  const [trail, setTrail] = useState<Trail>([])
  const [node, setNode] = useState<NodeReport | null>(null)
  const [hover, setHover] = useState<number | null>(null)
  const [selected, setSelected] = useState<number | null>(null)

  useEffect(() => {
    if (!preset) return
    setRanges((r) => {
      const n: [string, string] = [...r]
      n[preset.side] = preset.range
      return n
    })
    setNotes((r) => {
      const n: [string, string] = [...r]
      n[preset.side] = preset.note
      return n
    })
  }, [preset])

  const boardCards = parseCards(board)
  const boardOk = boardCards !== null && (boardCards.length === 4 || boardCards.length === 5)
  const parsedRanges = useMemo(() => ranges.map((r) => parseRange(r)), [ranges])
  const inputsOk = boardOk && !parsedRanges[0].error && !parsedRanges[1].error

  async function solve() {
    if (!inputsOk) return
    stopRef.current = false
    setError('')
    setStatus('building')
    setNode(null)
    setTrail([])
    setValues(null)
    setSelected(null)
    try {
      solverEngine.reset()
      const inf = await solverEngine.call<SolverInfo>('solver:create', {
        board: boardCards!.map(cardStr).join(''),
        oop: parsedRanges[0].weights,
        ip: parsedRanges[1].weights,
        pot,
        stack,
        turnBets,
        turnRaises,
        riverBets,
        riverRaises,
        maxRaises,
      })
      setInfo(inf)
      setSolvedPot(pot)
      setStatus('running')
      const t0 = performance.now()
      let chunk = 2
      let it = 0
      let expl = NaN
      while (!stopRef.current && it < iters) {
        const n = Math.min(chunk, iters - it)
        const r = await solverEngine.call<{ iteration: number; exploitability: number; ms: number }>('solver:run', { iters: n })
        it = r.iteration
        expl = (r.exploitability / pot) * 100
        setProgress({ iteration: it, expl, seconds: (performance.now() - t0) / 1000 })
        // aim for roughly 400 ms per chunk so the UI stays responsive
        const perIter = r.ms / n
        chunk = Math.max(1, Math.min(200, Math.round(400 / Math.max(perIter, 0.01))))
        if (expl <= target) break
      }
      setValues(await solverEngine.call<number[]>('solver:values'))
      await goto([])
      setStatus('done')
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setStatus('error')
    }
  }

  async function goto(t: Trail) {
    const path = t.map((x) => x.step).join(',')
    const n = await solverEngine.call<NodeReport>('solver:node', { path })
    setTrail(t)
    setNode(n)
    setSelected(null)
  }

  const actor = node?.player ?? 0
  const handClasses = useMemo(
    () => (info ? info.hands.map((hs) => hs.map((h) => classIndex(cardIndex(h.slice(0, 2)), cardIndex(h.slice(2, 4))))) : [[], []]),
    [info],
  )

  const view = useMemo(() => {
    if (!node || node.kind !== 'action' || !info) return null
    const n = info.hands[actor].length
    const k = node.actions.length
    const reach = node.reach[actor]
    const colors = node.actions.map((a, i) => actionColor(a, i, node.actions))
    const sumW = new Float64Array(169)
    const sumA = Array.from({ length: k }, () => new Float64Array(169))
    const init = combosToClasses(parsedRanges[actor].weights)
    const totals = new Array(k).fill(0)
    let totalW = 0
    let evNum = 0
    let evDen = 0
    for (let h = 0; h < n; h++) {
      const w = reach[h]
      const cls = handClasses[actor][h]
      sumW[cls] += w
      totalW += w
      for (let a = 0; a < k; a++) {
        const x = w * node.strategy[a * n + h]
        sumA[a][cls] += x
        totals[a] += x
      }
      const ev = node.ev[h]
      if (ev !== null && w > 0) {
        evNum += w * ev
        evDen += w
      }
    }
    // class weight relative to the class's full combo count
    const counts = new Float64Array(169)
    for (let h = 0; h < n; h++) counts[handClasses[actor][h]] += 1
    const cells: GridCell[] = Array.from({ length: 169 }, (_, c) => ({
      freqs: sumW[c] > 1e-9 ? sumA.map((s) => s[c] / sumW[c]) : [],
      weight: init[c] > 0 && counts[c] > 0 ? Math.min(1, sumW[c] / counts[c]) : 0,
    }))
    return {
      cells,
      colors,
      totals: totals.map((t) => (totalW > 0 ? (t / totalW) * 100 : 0)),
      ev: evDen > 0 ? evNum / evDen : NaN,
      combos: totalW,
    }
  }, [node, info, actor, handClasses, parsedRanges])

  const focus = selected ?? hover
  const comboRows = useMemo(() => {
    if (!node || node.kind !== 'action' || !info || focus === null) return []
    const n = info.hands[actor].length
    const rows = []
    for (let h = 0; h < n; h++) {
      if (handClasses[actor][h] !== focus) continue
      rows.push({
        hand: info.hands[actor][h],
        w: node.reach[actor][h],
        strat: node.actions.map((_, a) => node.strategy[a * n + h]),
        ev: node.ev[h],
      })
    }
    return rows
  }, [node, info, actor, handClasses, focus])

  const running = status === 'building' || status === 'running'
  const pctDone = Math.min(100, (progress.iteration / iters) * 100)

  return (
    <div className="layout wide-left">
      <div>
        <div className="panel">
          <h3>보드 (턴 4장 또는 리버 5장)</h3>
          <input type="text" className={boardOk ? '' : 'invalid'} value={board} onChange={(e) => setBoard(e.target.value)} />
          <div style={{ marginTop: 6 }}>{boardOk && <Cards text={board} />}</div>
          {!boardOk && <div className="error">예: Ks9d4c2h (턴) 또는 Ks9d4c2h7s (리버)</div>}
        </div>
        <div className="panel">
          <RangeInput label={`OOP 레인지${notes[0] ? ` · ${notes[0]}` : ''}`} value={ranges[0]} onChange={(v) => setRanges([v, ranges[1]])} />
          <RangeInput
            label={`IP 레인지${notes[1] ? ` · ${notes[1]}` : ''}`}
            value={ranges[1]}
            onChange={(v) => setRanges([ranges[0], v])}
            color="#60a5fa"
          />
          <button
            className="btn small"
            onClick={() => {
              setRanges([ranges[1], ranges[0]])
              setNotes([notes[1], notes[0]])
            }}
          >
            OOP ↔ IP 바꾸기
          </button>
        </div>
        <div className="panel">
          <div className="row">
            <div className="field">
              <label>팟</label>
              <input type="number" min={0.1} step={0.5} value={pot} onChange={(e) => setPot(Number(e.target.value))} />
            </div>
            <div className="field">
              <label>유효 스택</label>
              <input type="number" min={0} step={1} value={stack} onChange={(e) => setStack(Number(e.target.value))} />
            </div>
          </div>
          <div className="subtle" style={{ marginBottom: 8 }}>
            스택/팟 비율(SPR) {(stack / Math.max(pot, 0.01)).toFixed(2)}
          </div>
          <div className="row">
            <div className="field">
              <label>턴 벳 (팟 %)</label>
              <input type="text" value={turnBets} onChange={(e) => setTurnBets(e.target.value)} />
            </div>
            <div className="field">
              <label>턴 레이즈 (%)</label>
              <input type="text" value={turnRaises} onChange={(e) => setTurnRaises(e.target.value)} />
            </div>
          </div>
          <div className="row">
            <div className="field">
              <label>리버 벳 (팟 %)</label>
              <input type="text" value={riverBets} onChange={(e) => setRiverBets(e.target.value)} />
            </div>
            <div className="field">
              <label>리버 레이즈 (%)</label>
              <input type="text" value={riverRaises} onChange={(e) => setRiverRaises(e.target.value)} />
            </div>
          </div>
          <div className="row">
            <div className="field">
              <label>스트리트당 최대 레이즈</label>
              <input type="number" min={0} max={4} value={maxRaises} onChange={(e) => setMaxRaises(Number(e.target.value))} />
            </div>
            <div className="field">
              <label>최대 반복</label>
              <input type="number" min={10} step={50} value={iters} onChange={(e) => setIters(Number(e.target.value))} />
            </div>
            <div className="field">
              <label>목표 (팟 %)</label>
              <input type="number" min={0.05} step={0.1} value={target} onChange={(e) => setTarget(Number(e.target.value))} />
            </div>
          </div>
          <p className="note" style={{ marginTop: 0 }}>
            올인은 항상 선택지에 들어갑니다. 벳 뒤에 남는 스택이 작으면 그 사이즈는 올인으로 합칩니다. 목표는 익스플로이터빌리티(최선의
            대응으로 더 따낼 수 있는 양)이고, 이 값에 닿으면 멈춥니다.
          </p>
          <div className="row">
            <button className="btn primary" disabled={!inputsOk || running} onClick={solve}>
              {running ? '계산 중…' : '풀기'}
            </button>
            {running && (
              <button
                className="btn"
                onClick={() => {
                  stopRef.current = true
                }}
              >
                멈추기
              </button>
            )}
          </div>
          {(running || status === 'done') && (
            <>
              <div className="progress">
                <div style={{ width: `${status === 'done' ? 100 : pctDone}%` }} />
              </div>
              <dl className="kv">
                <dt>반복</dt>
                <dd>{progress.iteration}</dd>
                <dt>익스플로이터빌리티</dt>
                <dd>{Number.isFinite(progress.expl) ? `${progress.expl.toFixed(2)}% 팟` : '-'}</dd>
                <dt>경과</dt>
                <dd>{progress.seconds.toFixed(1)}초</dd>
                {info && (
                  <>
                    <dt>트리</dt>
                    <dd>
                      노드 {info.nodes.toLocaleString()}개 · {info.memoryMB.toFixed(0)}MB
                    </dd>
                    <dt>콤보</dt>
                    <dd>
                      OOP {info.hands[0].length} · IP {info.hands[1].length}
                    </dd>
                  </>
                )}
                {values && (
                  <>
                    <dt>EV (팟 {fmt(solvedPot)})</dt>
                    <dd>
                      OOP {values[0].toFixed(2)} · IP {values[1].toFixed(2)}
                    </dd>
                  </>
                )}
              </dl>
            </>
          )}
          {error && <div className="error">{error}</div>}
        </div>
      </div>

      <div className="panel">
        {!node ? (
          <div className="note" style={{ padding: 20 }}>
            보드, 두 레인지, 팟과 스택을 넣고 풀기를 누르세요. 프리플랍 탭에서 레인지를 보낼 수도 있습니다. 턴 스팟은 리버 카드 48장을 모두
            풀기 때문에 레인지와 벳 사이즈가 많으면 시간이 걸립니다.
          </div>
        ) : (
          <>
            <div className="crumbs">
              <span className="crumb" onClick={() => goto([])}>
                <Cards text={board} small />
              </span>
              {trail.map((t, i) => (
                <span key={i} className={`crumb${i === trail.length - 1 ? ' cur' : ''}`} onClick={() => goto(trail.slice(0, i + 1))}>
                  {t.label}
                </span>
              ))}
            </div>
            <div className="row subtle" style={{ marginBottom: 10 }}>
              <span>
                팟 {fmt(node.pot)} · 남은 스택 OOP {fmt(node.stacks[0])} / IP {fmt(node.stacks[1])}
              </span>
            </div>

            {node.kind === 'chance' && (
              <div>
                <strong>리버 카드를 고르세요</strong>
                <div className="deck" style={{ marginTop: 10 }}>
                  {['s', 'h', 'd', 'c'].flatMap((s) =>
                    'AKQJT98765432'.split('').map((r) => {
                      const c = r + s
                      const ok = node.cards.includes(c)
                      const color = s === 'h' ? 'var(--heart)' : s === 'd' ? 'var(--diamond)' : s === 'c' ? 'var(--club)' : 'var(--spade)'
                      return (
                        <button key={c} disabled={!ok} style={{ color }} onClick={() => goto([...trail, { step: c, label: `리버 ${r}${{ s: '♠', h: '♥', d: '♦', c: '♣' }[s]}` }])}>
                          {r}
                          {{ s: '♠', h: '♥', d: '♦', c: '♣' }[s]}
                        </button>
                      )
                    }),
                  )}
                </div>
              </div>
            )}

            {(node.kind === 'fold' || node.kind === 'showdown') && (
              <div className="note">{node.kind === 'fold' ? '폴드로 핸드가 끝났습니다.' : '쇼다운입니다.'} 위 경로를 눌러 되돌아가세요.</div>
            )}

            {node.kind === 'action' && view && (
              <div className="result-wrap">
                <div>
                  <div className="row" style={{ marginBottom: 8 }}>
                    <strong style={{ fontSize: 16 }}>{PLAYER[actor]} 차례</strong>
                    <span className="subtle">
                      남은 콤보 {view.combos.toFixed(1)} · 평균 EV {Number.isFinite(view.ev) ? view.ev.toFixed(2) : '-'}
                    </span>
                  </div>
                  <div className="actions">
                    {node.actions.map((a, i) => (
                      <button
                        key={i}
                        className="action-btn"
                        style={{ borderLeftColor: view.colors[i] }}
                        onClick={() => goto([...trail, { step: String(i), label: `${PLAYER[actor]} ${actionLabel(a, node)}` }])}
                      >
                        {actionLabel(a, node)}
                        <span className="f">{view.totals[i].toFixed(1)}%</span>
                      </button>
                    ))}
                  </div>
                  <div className="freqbar">
                    {view.totals.map((t, i) => (
                      <div key={i} style={{ width: `${t}%`, background: view.colors[i] }} />
                    ))}
                  </div>
                  <Grid
                    cells={view.cells}
                    colors={view.colors}
                    selected={selected}
                    onHover={setHover}
                    onSelect={(c) => setSelected(selected === c ? null : c)}
                  />
                  <div className="subtle" style={{ marginTop: 6 }}>
                    칸의 높이는 이 노드까지 남은 비율, 색 폭은 액션 비율입니다. 칸을 누르면 고정됩니다.
                  </div>
                </div>
                <div>
                  <h3 style={{ margin: '0 0 8px', fontSize: 13, color: 'var(--muted)' }}>
                    {focus !== null ? `${classLabel(focus)} 콤보별 전략` : '핸드를 가리키면 콤보별 전략이 나옵니다'}
                  </h3>
                  {focus !== null && (
                    <div className="hand-list">
                      <table className="data">
                        <thead>
                          <tr>
                            <th>콤보</th>
                            <th>비중</th>
                            {node.actions.map((a, i) => (
                              <th key={i} style={{ color: view.colors[i] }}>
                                {a.type === 'bet' || a.type === 'allin' ? (a.type === 'allin' ? '올인' : fmt(a.amount!)) : actionLabel(a, node)}
                              </th>
                            ))}
                            <th>EV</th>
                          </tr>
                        </thead>
                        <tbody>
                          {comboRows.map((r) => (
                            <tr key={r.hand} style={{ opacity: r.w > 0.001 ? 1 : 0.35 }}>
                              <td>
                                <CardChip card={r.hand.slice(0, 2)} small /> <CardChip card={r.hand.slice(2)} small />
                              </td>
                              <td>{(r.w * 100).toFixed(0)}%</td>
                              {r.strat.map((s, i) => (
                                <td key={i}>{(s * 100).toFixed(0)}</td>
                              ))}
                              <td>{r.ev === null ? '-' : r.ev.toFixed(2)}</td>
                            </tr>
                          ))}
                          {comboRows.length === 0 && (
                            <tr>
                              <td colSpan={node.actions.length + 3} className="subtle">
                                이 핸드는 레인지에 없거나 보드와 겹칩니다.
                              </td>
                            </tr>
                          )}
                        </tbody>
                      </table>
                    </div>
                  )}
                  <p className="note">
                    EV는 이 노드에서 해당 콤보가 팟에서 가져갈 것으로 기대되는 칩입니다(이미 낸 돈은 매몰 비용으로 봄). 비중은 이 노드까지 그
                    콤보가 남아 있을 확률입니다.
                  </p>
                </div>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  )
}
