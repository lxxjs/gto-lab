// Promise wrapper around the engine worker. Equity and solver each get their
// own worker so a long solve does not block equity calculations.

export type ActionJson = { type: 'fold' | 'check' | 'call' | 'bet' | 'allin'; amount?: number }

export type NodeReport = {
  kind: 'action' | 'chance' | 'fold' | 'showdown'
  player: number
  pot: number
  contrib: [number, number]
  stacks: [number, number]
  actions: ActionJson[]
  cards: string[]
  strategy: number[]
  ev: (number | null)[]
  reach: [number[], number[]]
}

export type SolverInfo = { nodes: number; actionNodes: number; memoryMB: number; hands: [string[], string[]] }

export type SolverParams = {
  board: string
  oop: Float32Array
  ip: Float32Array
  pot: number
  stack: number
  turnBets: string
  turnRaises: string
  riverBets: string
  riverRaises: string
  maxRaises: number
}

class EngineWorker {
  private worker: Worker | null = null
  private seq = 0
  private pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void }>()

  private get w(): Worker {
    if (!this.worker) {
      this.worker = new Worker(new URL('../worker.ts', import.meta.url), { type: 'module' })
      this.worker.onmessage = (e) => {
        const { id, ok, result, error } = e.data
        const p = this.pending.get(id)
        if (!p) return
        this.pending.delete(id)
        if (ok) p.resolve(result)
        else p.reject(new Error(error))
      }
      this.worker.onerror = (e) => {
        for (const p of this.pending.values()) p.reject(new Error(e.message || '워커 오류'))
        this.pending.clear()
      }
    }
    return this.worker
  }

  call<T>(type: string, payload?: unknown): Promise<T> {
    const id = ++this.seq
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve, reject })
      this.w.postMessage({ id, type, payload })
    })
  }

  /** Kill the worker (e.g. to abort a long job). */
  reset() {
    this.worker?.terminate()
    this.worker = null
    for (const p of this.pending.values()) p.reject(new Error('중단됨'))
    this.pending.clear()
  }
}

export const equityEngine = new EngineWorker()
export const solverEngine = new EngineWorker()

export async function computeEquity(ranges: Float32Array[], board: string, iters: number) {
  const n = ranges.length
  const flat = new Float32Array(n * 1326)
  ranges.forEach((r, i) => flat.set(r, i * 1326))
  const out = await equityEngine.call<number[]>('equity', { ranges: flat, n, board, iters })
  return {
    equity: out.slice(0, n),
    win: out.slice(n, 2 * n),
    tie: out.slice(2 * n, 3 * n),
    samples: out[3 * n],
  }
}
