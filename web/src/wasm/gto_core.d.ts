/* tslint:disable */
/* eslint-disable */

export class Solver {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Exploitability in chips.
     */
    exploitability(): number;
    /**
     * `[oop_ev, ip_ev]` in chips won from the pot.
     */
    game_values(): Float32Array;
    /**
     * Tree and range summary as JSON.
     */
    info(): string;
    iteration(): number;
    /**
     * Sizes are comma-separated pot percentages, e.g. "33,75".
     */
    constructor(board: string, oop: Float32Array | number[], ip: Float32Array | number[], pot: number, stack: number, turn_bets: string, turn_raises: string, river_bets: string, river_raises: string, max_raises: number);
    /**
     * Node report as JSON. `path` is a comma-separated list of action
     * indices and cards (e.g. "0,1,Ah,0").
     */
    node(path: string): string;
    run(iters: number): void;
}

/**
 * Monte Carlo equity. `ranges` = n * 1326 weights. Returns
 * `[equity_0..n, win_0..n, tie_0..n, samples]`.
 */
export function equity(ranges: Float32Array | number[], n: number, board: string, iters: number, seed: number): Float64Array;

/**
 * Evaluate a 5 to 7 card hand; returns the category name.
 */
export function hand_category(cards: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_solver_free: (a: number, b: number) => void;
    readonly equity: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly hand_category: (a: number, b: number) => [number, number, number, number];
    readonly solver_exploitability: (a: number) => number;
    readonly solver_game_values: (a: number) => [number, number];
    readonly solver_info: (a: number) => [number, number];
    readonly solver_iteration: (a: number) => number;
    readonly solver_new: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number) => [number, number, number];
    readonly solver_node: (a: number, b: number, c: number) => [number, number, number, number];
    readonly solver_run: (a: number, b: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
