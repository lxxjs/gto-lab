import { useState } from 'react'
import { EquityView } from './components/EquityView'
import { PreflopView } from './components/PreflopView'
import { SolverPreset, SolverView } from './components/SolverView'

type Tab = 'preflop' | 'solver' | 'equity'

const TABS: { id: Tab; label: string }[] = [
  { id: 'preflop', label: '프리플랍 레인지' },
  { id: 'solver', label: '포스트플랍 솔버' },
  { id: 'equity', label: '에퀴티 계산기' },
]

export default function App() {
  const [tab, setTab] = useState<Tab>(() => {
    const h = location.hash.slice(1) as Tab
    return TABS.some((t) => t.id === h) ? h : 'preflop'
  })
  const [preset, setPreset] = useState<SolverPreset | null>(null)

  const go = (t: Tab) => {
    setTab(t)
    history.replaceState(null, '', '#' + t)
  }

  return (
    <div className="app">
      <header className="topbar">
        <div className="logo">
          GTO <span>Lab</span>
        </div>
        <nav className="tabs">
          {TABS.map((t) => (
            <button key={t.id} className={`tab${tab === t.id ? ' active' : ''}`} onClick={() => go(t.id)}>
              {t.label}
            </button>
          ))}
        </nav>
        <div className="spacer" />
        <span className="subtle">MTT 학습용 · 계산은 모두 브라우저에서 (Rust/WASM)</span>
      </header>
      {/* keep views mounted so solver results survive tab switches */}
      <div style={{ display: tab === 'preflop' ? 'block' : 'none' }}>
        <PreflopView
          onSend={(side, range, note) => {
            setPreset({ side, range, note, nonce: Date.now() })
            go('solver')
          }}
        />
      </div>
      <div style={{ display: tab === 'solver' ? 'block' : 'none' }}>
        <SolverView preset={preset} />
      </div>
      <div style={{ display: tab === 'equity' ? 'block' : 'none' }}>
        <EquityView />
      </div>
    </div>
  )
}
