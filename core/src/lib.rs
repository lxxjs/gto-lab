//! GTO Lab engine. Native Rust API plus `wasm_bindgen` exports for the web UI.

pub mod cards;
pub mod equity;
pub mod eval;
pub mod preflop;
pub mod solver;

use cards::{card_str, parse_cards, NUM_COMBOS};
use solver::{Act, Solver as CoreSolver, Step, TreeConfig};
use wasm_bindgen::prelude::*;

fn parse_sizes(s: &str) -> Result<Vec<f32>, JsError> {
    s.split(|c| c == ',' || c == ' ')
        .filter(|x| !x.trim().is_empty())
        .map(|x| {
            x.trim()
                .trim_end_matches('%')
                .parse::<f32>()
                .map(|v| v / 100.0)
                .map_err(|_| JsError::new(&format!("벳 사이즈 '{x}'를 읽을 수 없습니다")))
        })
        .collect()
}

fn json_f32s(v: &[f32]) -> String {
    let mut s = String::with_capacity(v.len() * 7 + 2);
    s.push('[');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        if x.is_finite() {
            s.push_str(&format!("{:.4}", x));
        } else {
            s.push_str("null");
        }
    }
    s.push(']');
    s
}

fn act_json(a: &Act) -> String {
    match a {
        Act::Fold => r#"{"type":"fold"}"#.into(),
        Act::Check => r#"{"type":"check"}"#.into(),
        Act::Call => r#"{"type":"call"}"#.into(),
        Act::Bet(x) => format!(r#"{{"type":"bet","amount":{:.3}}}"#, x),
        Act::AllIn(x) => format!(r#"{{"type":"allin","amount":{:.3}}}"#, x),
    }
}

/// Monte Carlo equity. `ranges` = n * 1326 weights. Returns
/// `[equity_0..n, win_0..n, tie_0..n, samples]`.
#[wasm_bindgen]
pub fn equity(ranges: &[f32], n: usize, board: &str, iters: u32, seed: f64) -> Result<Vec<f64>, JsError> {
    let board = parse_cards(board).ok_or_else(|| JsError::new("보드 카드를 읽을 수 없습니다"))?;
    let r = equity::range_equity(ranges, n, &board, iters, seed.to_bits()).map_err(|e| JsError::new(&e))?;
    let mut out = r.equity;
    out.extend(r.win);
    out.extend(r.tie);
    out.push(r.samples as f64);
    Ok(out)
}

/// Evaluate a 5 to 7 card hand; returns the category name.
#[wasm_bindgen]
pub fn hand_category(cards: &str) -> Result<String, JsError> {
    let c = parse_cards(cards).ok_or_else(|| JsError::new("카드를 읽을 수 없습니다"))?;
    if !(5..=7).contains(&c.len()) {
        return Err(JsError::new("5~7장이 필요합니다"));
    }
    Ok(eval::CATEGORY_NAMES[eval::category(eval::evaluate(&c))].to_string())
}

#[wasm_bindgen]
pub struct Solver {
    inner: CoreSolver,
}

#[wasm_bindgen]
impl Solver {
    /// Sizes are comma-separated pot percentages, e.g. "33,75".
    #[wasm_bindgen(constructor)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        board: &str,
        oop: &[f32],
        ip: &[f32],
        pot: f32,
        stack: f32,
        turn_bets: &str,
        turn_raises: &str,
        river_bets: &str,
        river_raises: &str,
        max_raises: u32,
    ) -> Result<Solver, JsError> {
        let board = parse_cards(board).ok_or_else(|| JsError::new("보드 카드를 읽을 수 없습니다"))?;
        if oop.len() != NUM_COMBOS || ip.len() != NUM_COMBOS {
            return Err(JsError::new("레인지 길이가 맞지 않습니다"));
        }
        let cfg = TreeConfig {
            pot,
            stack,
            bets: [parse_sizes(turn_bets)?, parse_sizes(river_bets)?],
            raises: [parse_sizes(turn_raises)?, parse_sizes(river_raises)?],
            max_raises,
            allin_threshold: 0.12,
        };
        let inner = CoreSolver::new(board, [oop.to_vec(), ip.to_vec()], cfg).map_err(|e| JsError::new(&e))?;
        Ok(Solver { inner })
    }

    /// Tree and range summary as JSON.
    pub fn info(&self) -> String {
        let st = self.inner.stats();
        let hands = |p: usize| -> String {
            let v: Vec<String> = self
                .inner
                .hand_cards(p)
                .iter()
                .map(|&(a, b)| format!("\"{}{}\"", card_str(b), card_str(a)))
                .collect();
            format!("[{}]", v.join(","))
        };
        format!(
            r#"{{"nodes":{},"actionNodes":{},"memoryMB":{:.1},"hands":[{},{}]}}"#,
            st.nodes,
            st.action_nodes,
            st.floats as f64 * 8.0 / 1e6,
            hands(0),
            hands(1)
        )
    }

    pub fn run(&mut self, iters: u32) {
        self.inner.run(iters);
    }

    pub fn iteration(&self) -> u32 {
        self.inner.iteration
    }

    /// Exploitability in chips.
    pub fn exploitability(&mut self) -> f32 {
        self.inner.exploitability()
    }

    /// `[oop_ev, ip_ev]` in chips won from the pot.
    pub fn game_values(&mut self) -> Vec<f32> {
        self.inner.game_values().to_vec()
    }

    /// Node report as JSON. `path` is a comma-separated list of action
    /// indices and cards (e.g. "0,1,Ah,0").
    pub fn node(&mut self, path: &str) -> Result<String, JsError> {
        let mut steps = Vec::new();
        for tok in path.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if let Ok(a) = tok.parse::<usize>() {
                steps.push(Step::Action(a));
            } else {
                let c = parse_cards(tok)
                    .filter(|c| c.len() == 1)
                    .ok_or_else(|| JsError::new(&format!("경로 항목 '{tok}'를 읽을 수 없습니다")))?;
                steps.push(Step::Card(c[0]));
            }
        }
        let r = self.inner.query(&steps).map_err(|e| JsError::new(&e))?;
        let acts: Vec<String> = r.acts.iter().map(act_json).collect();
        let cards: Vec<String> = r.cards.iter().map(|&c| format!("\"{}\"", card_str(c))).collect();
        Ok(format!(
            r#"{{"kind":"{}","player":{},"pot":{:.3},"contrib":[{:.3},{:.3}],"stacks":[{:.3},{:.3}],"actions":[{}],"cards":[{}],"strategy":{},"ev":{},"reach":[{},{}]}}"#,
            r.kind,
            r.player,
            r.pot,
            r.contrib[0],
            r.contrib[1],
            r.stacks[0],
            r.stacks[1],
            acts.join(","),
            cards.join(","),
            json_f32s(&r.strategy),
            json_f32s(&r.ev),
            json_f32s(&r.reach[0]),
            json_f32s(&r.reach[1]),
        ))
    }
}
