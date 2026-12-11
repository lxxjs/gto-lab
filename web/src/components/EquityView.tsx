import { useMemo, useState } from 'react'
import { parseCards, parseRange, rangePercent } from '../lib/cards'
import { computeEquity } from '../lib/engine'
import { Cards } from './Grid'

const COLORS = ['#34d399', '#60a5fa', '#f59e0b', '#f472b6', '#a78bfa', '#f87171']

type Result = Awaited<ReturnType<typeof computeEquity>>

export function EquityView() {
  const [players, setPlayers] = useState<string[]>(['AsKs', 'QQ+,AKo,AJs+'])
  const [board, setBoard] = useState('')
  const [iters, setIters] = useState(300000)
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<Result | null>(null)
  const [error, setError] = useState('')
  const [ms, setMs] = useState(0)

  const parsed = useMemo(() => players.map((p) => parseRange(p)), [players])
  const boardCards = parseCards(board)
  const boardOk = boardCards !== null && boardCards.length <= 5 && boardCards.length !== 1 && boardCards.length !== 2
  const ok = boardOk && parsed.every((p) => !p.error && rangePercent(p.weights) > 0)

  async function run() {
    setBusy(true)
    setError('')
    const t0 = performance.now()
    try {
      const r = await computeEquity(
        parsed.map((p) => p.weights),
        board.replace(/[\s,]/g, ''),
        iters,
      )
      setResult(r)
      setMs(performance.now() - t0)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setResult(null)
    }
    setBusy(false)
  }

  return (
    <div className="layout wide-left">
      <div className="panel">
        <h3>플레이어별 핸드 또는 레인지</h3>
        {players.map((p, i) => (
          <div className="field" key={i}>
            <label className="row" style={{ justifyContent: 'space-between' }}>
              <span style={{ color: COLORS[i] }}>플레이어 {i + 1}</span>
              <span className="subtle">
                {parsed[i].error ? '' : `${rangePercent(parsed[i].weights).toFixed(1)}%`}
                {players.length > 2 && (
                  <button className="btn small" style={{ marginLeft: 8 }} onClick={() => setPlayers(players.filter((_, k) => k !== i))}>
                    빼기
                  </button>
                )}
              </span>
            </label>
            <input
              type="text"
              className={parsed[i].error ? 'invalid' : ''}
              value={p}
              spellCheck={false}
              onChange={(e) => setPlayers(players.map((x, k) => (k === i ? e.target.value : x)))}
              placeholder="AsKs 또는 TT+,AQs+"
            />
            {parsed[i].error && <div className="error">{parsed[i].error}</div>}
          </div>
        ))}
        {players.length < 6 && (
          <button className="btn small" onClick={() => setPlayers([...players, ''])}>
            플레이어 추가
          </button>
        )}
        <div className="field" style={{ marginTop: 14 }}>
          <label>보드 (비우면 프리플랍, 3~5장)</label>
          <input type="text" className={boardOk ? '' : 'invalid'} value={board} onChange={(e) => setBoard(e.target.value)} placeholder="예: Kd7c2h" />
          {board && boardOk && (
            <div style={{ marginTop: 6 }}>
              <Cards text={board} />
            </div>
          )}
        </div>
        <div className="field">
          <label>샘플 수</label>
          <select value={iters} onChange={(e) => setIters(Number(e.target.value))}>
            <option value={50000}>5만 (빠름, 오차 약 ±0.4%)</option>
            <option value={300000}>30만 (오차 약 ±0.2%)</option>
            <option value={2000000}>200만 (정밀, 오차 약 ±0.07%)</option>
          </select>
        </div>
        <button className="btn primary" disabled={!ok || busy} onClick={run}>
          {busy ? '계산 중…' : '에퀴티 계산'}
        </button>
        {error && <div className="error">{error}</div>}
      </div>

      <div className="panel">
        {!result ? (
          <div className="note" style={{ padding: 20 }}>
            핸드(AsKs)나 레인지(TT+,AQs+,KQo:0.5)를 넣고 계산하세요. 몬테카를로로 보드를 뽑아 승률을 계산하고, 레인지끼리 겹치는 카드는 자동으로
            제외합니다.
          </div>
        ) : (
          <>
            <div className="eqbar">
              {result.equity.map((e, i) => (
                <div key={i} style={{ width: `${e * 100}%`, background: COLORS[i] }}>
                  {e > 0.06 ? `${(e * 100).toFixed(1)}%` : ''}
                </div>
              ))}
            </div>
            <table className="data" style={{ marginTop: 14 }}>
              <thead>
                <tr>
                  <th>플레이어</th>
                  <th>에퀴티</th>
                  <th>승</th>
                  <th>무</th>
                </tr>
              </thead>
              <tbody>
                {result.equity.map((e, i) => (
                  <tr key={i}>
                    <td style={{ color: COLORS[i] }}>
                      {i + 1}. {players[i].length > 40 ? players[i].slice(0, 40) + '…' : players[i]}
                    </td>
                    <td>{(e * 100).toFixed(2)}%</td>
                    <td>{(result.win[i] * 100).toFixed(2)}%</td>
                    <td>{(result.tie[i] * 100).toFixed(2)}%</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <p className="subtle">
              샘플 {result.samples.toLocaleString()}개 · {(ms / 1000).toFixed(2)}초
            </p>
          </>
        )}
      </div>
    </div>
  )
}
