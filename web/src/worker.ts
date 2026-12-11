// Engine worker: loads the Rust/WASM core and runs heavy work off the UI thread.
import init, { equity, Solver } from './wasm/gto_core.js'

let ready: Promise<unknown> | null = null
let solver: Solver | null = null

type Req = { id: number; type: string; payload: any }

self.onmessage = async (e: MessageEvent<Req>) => {
  const { id, type, payload } = e.data
  try {
    ready ??= init()
    await ready
    let result: unknown
    switch (type) {
      case 'equity': {
        const { ranges, n, board, iters } = payload
        result = Array.from(equity(ranges, n, board, iters, Math.random() * 1e9))
        break
      }
      case 'solver:create': {
        solver?.free()
        solver = null
        const p = payload
        solver = new Solver(p.board, p.oop, p.ip, p.pot, p.stack, p.turnBets, p.turnRaises, p.riverBets, p.riverRaises, p.maxRaises)
        result = JSON.parse(solver.info())
        break
      }
      case 'solver:run': {
        if (!solver) throw new Error('솔버가 없습니다')
        const t0 = performance.now()
        solver.run(payload.iters)
        const ms = performance.now() - t0
        const expl = solver.exploitability()
        result = { iteration: solver.iteration(), exploitability: expl, ms }
        break
      }
      case 'solver:values': {
        if (!solver) throw new Error('솔버가 없습니다')
        result = Array.from(solver.game_values())
        break
      }
      case 'solver:node': {
        if (!solver) throw new Error('솔버가 없습니다')
        result = JSON.parse(solver.node(payload.path))
        break
      }
      default:
        throw new Error('unknown request ' + type)
    }
    ;(self as unknown as Worker).postMessage({ id, ok: true, result })
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    ;(self as unknown as Worker).postMessage({ id, ok: false, error: msg })
  }
}
