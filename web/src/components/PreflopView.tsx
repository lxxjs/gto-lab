import { useMemo, useState } from 'react'
import data from '../data/preflop.json'
import { classComboCount, classLabel, classToCombos, formatRange } from '../lib/cards'
import { Grid, GridCell } from './Grid'

type Spot = { kind: 'rfi' | 'vs_open' | 'vs_jam'; hero: string; villain: string | null; actions: string[]; freqs: number[][] }
type StackData = { bb: number; method: 'nash' | 'heuristic'; spots: Spot[] }

const STACKS = data.stacks as StackData[]
const POSITIONS = data.positions as string[]

export const ACTION_COLORS: Record<string, string> = {
  jam: '#b91c1c',
  raise: '#ef4444',
  '3bet': '#f97316',
  call: '#22c55e',
}
export const ACTION_NAMES: Record<string, string> = {
  jam: '올인',
  raise: '오픈 레이즈',
  '3bet': '3벳',
  call: '콜',
  fold: '폴드',
}

type Props = { onSend: (side: 0 | 1, range: string, note: string) => void }

export function PreflopView({ onSend }: Props) {
  const [stackIdx, setStackIdx] = useState(STACKS.findIndex((s) => s.bb === 20))
  const [mode, setMode] = useState<'rfi' | 'resp'>('rfi')
  const [hero, setHero] = useState('BTN')
  const [villain, setVillain] = useState('CO')
  const [hover, setHover] = useState<number | null>(null)

  const stack = STACKS[stackIdx]
  const respKind = stack.method === 'nash' ? 'vs_jam' : 'vs_open'

  const heroes = mode === 'rfi' ? POSITIONS.slice(0, 7) : POSITIONS.slice(1)
  const heroOk = heroes.includes(hero) ? hero : heroes[heroes.length - 1]
  const villains = POSITIONS.slice(0, POSITIONS.indexOf(heroOk))
  const villainOk = villains.includes(villain) ? villain : villains[villains.length - 1]

  const spot = useMemo(
    () =>
      stack.spots.find((s) =>
        mode === 'rfi' ? s.kind === 'rfi' && s.hero === heroOk : s.kind === respKind && s.hero === heroOk && s.villain === villainOk,
      ),
    [stack, mode, heroOk, villainOk, respKind],
  )

  const colors = spot?.actions.map((a) => ACTION_COLORS[a] ?? '#a855f7') ?? []
  const cells: GridCell[] = useMemo(
    () =>
      Array.from({ length: 169 }, (_, cls) => ({
        freqs: spot ? spot.freqs.map((f) => f[cls] / 100) : [],
        weight: 1,
      })),
    [spot],
  )
  const totals = useMemo(() => {
    if (!spot) return []
    return spot.actions.map((_, ai) => {
      let s = 0
      for (let c = 0; c < 169; c++) s += (spot.freqs[ai][c] / 100) * classComboCount(c)
      return (s / 1326) * 100
    })
  }, [spot])
  const foldPct = 100 - totals.reduce((a, b) => a + b, 0)

  const actionRange = (ai: number) => formatRange(classToCombos(spot!.freqs[ai].map((x) => x / 100)))

  const title =
    mode === 'rfi'
      ? `${heroOk} 퍼스트 인`
      : `${heroOk} vs ${villainOk} ${stack.method === 'nash' ? '올인' : '오픈'}`

  return (
    <div className="layout">
      <div>
        <div className="panel">
          <h3>스택 (bb)</h3>
          <div className="chips">
            {STACKS.map((s, i) => (
              <button key={s.bb} className={`chip${i === stackIdx ? ' on' : ''}`} onClick={() => setStackIdx(i)}>
                {s.bb}
              </button>
            ))}
          </div>
          <h3 style={{ marginTop: 14 }}>상황</h3>
          <div className="chips">
            <button className={`chip${mode === 'rfi' ? ' on' : ''}`} onClick={() => setMode('rfi')}>
              {stack.method === 'nash' ? '퍼스트 인 (올인/폴드)' : '오픈 (RFI)'}
            </button>
            <button className={`chip${mode === 'resp' ? ' on' : ''}`} onClick={() => setMode('resp')}>
              {stack.method === 'nash' ? '올인에 대응' : '오픈에 대응'}
            </button>
          </div>
          <h3 style={{ marginTop: 14 }}>내 포지션</h3>
          <div className="chips">
            {heroes.map((p) => (
              <button key={p} className={`chip${p === heroOk ? ' on' : ''}`} onClick={() => setHero(p)}>
                {p}
              </button>
            ))}
          </div>
          {mode === 'resp' && (
            <>
              <h3 style={{ marginTop: 14 }}>{stack.method === 'nash' ? '올인한 사람' : '오픈한 사람'}</h3>
              <div className="chips">
                {villains.map((p) => (
                  <button key={p} className={`chip${p === villainOk ? ' on' : ''}`} onClick={() => setVillain(p)}>
                    {p}
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
        <div className="panel">
          <h3>데이터 출처</h3>
          {stack.method === 'nash' ? (
            <p className="note">
              <b>계산값 (칩EV 내시 균형).</b> 8인 테이블, SB 0.5bb · BB 1bb · BB 앤티 1bb, 모두 같은 스택이라고 가정합니다. 오픈한
              사람 뒤에서는 한 명만 콜한다고 보고, 169개 핸드 클래스 단위 에퀴티(몬테카를로)와 카드 제거를 반영해 가상 플레이로 풀었습니다.
              ICM은 반영하지 않습니다.
            </p>
          ) : (
            <p className="note">
              <b>근사 레인지 (솔버 결과 아님).</b> 핸드 순위(랜덤 핸드 대비 에퀴티 + 스택에 따른 수딧·커넥터 보정)에 포지션별 빈도표를
              적용해 만든 참고용 차트입니다. 30bb 이하는 3벳을 올인으로 처리합니다. 정확한 전략이 필요하면 푸시폴드 구간(8~15bb)을
              쓰거나 포스트플랍은 솔버 탭에서 직접 계산하세요.
            </p>
          )}
        </div>
      </div>

      <div className="panel">
        <div className="result-wrap">
          <div>
            <div className="row" style={{ marginBottom: 10 }}>
              <strong style={{ fontSize: 16 }}>{title}</strong>
              <span className="subtle">
                {stack.bb}bb · {data.format}
              </span>
            </div>
            {spot ? (
              <Grid cells={cells} colors={colors} onHover={setHover} selected={hover} />
            ) : (
              <div className="note">이 조합의 데이터가 없습니다.</div>
            )}
          </div>
          {spot && (
            <div>
              <h3 style={{ margin: '0 0 8px', fontSize: 13, color: 'var(--muted)' }}>액션 비율</h3>
              <div className="freqbar">
                {totals.map((t, i) => (
                  <div key={i} style={{ width: `${t}%`, background: colors[i] }} />
                ))}
                <div style={{ width: `${foldPct}%`, background: 'var(--fold)' }} />
              </div>
              <div className="legend">
                {spot.actions.map((a, i) => (
                  <div key={a}>
                    <div className="legend-item">
                      <span className="sw" style={{ background: colors[i] }} />
                      {ACTION_NAMES[a] ?? a}
                      <span className="pct">{totals[i].toFixed(1)}%</span>
                    </div>
                    <div className="row" style={{ margin: '4px 0 6px 20px', gap: 4 }}>
                      <button className="btn small" onClick={() => navigator.clipboard?.writeText(actionRange(i))}>
                        레인지 복사
                      </button>
                      <button className="btn small" onClick={() => onSend(0, actionRange(i), `${title} ${ACTION_NAMES[a]}`)}>
                        솔버 OOP로
                      </button>
                      <button className="btn small" onClick={() => onSend(1, actionRange(i), `${title} ${ACTION_NAMES[a]}`)}>
                        솔버 IP로
                      </button>
                    </div>
                  </div>
                ))}
                <div className="legend-item">
                  <span className="sw" style={{ background: 'var(--fold)' }} />
                  폴드
                  <span className="pct">{foldPct.toFixed(1)}%</span>
                </div>
              </div>
              <div style={{ marginTop: 16, minHeight: 60 }}>
                {hover !== null ? (
                  <div>
                    <strong>{classLabel(hover)}</strong>
                    <span className="subtle"> · {classComboCount(hover)}콤보</span>
                    {spot.actions.map((a, i) => (
                      <div key={a} className="legend-item" style={{ marginTop: 4 }}>
                        <span className="sw" style={{ background: colors[i] }} />
                        {ACTION_NAMES[a] ?? a}
                        <span className="pct">{spot.freqs[i][hover]}%</span>
                      </div>
                    ))}
                    <div className="legend-item" style={{ marginTop: 4 }}>
                      <span className="sw" style={{ background: 'var(--fold)' }} />
                      폴드
                      <span className="pct">{Math.max(0, 100 - spot.freqs.reduce((s, f) => s + f[hover], 0))}%</span>
                    </div>
                  </div>
                ) : (
                  <div className="subtle">핸드 위에 마우스를 올리면 빈도가 나옵니다.</div>
                )}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
