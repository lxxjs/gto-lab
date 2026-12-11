//! Preflop data for 8-max MTTs (SB 0.5, BB 1, BB ante 1).
//!
//! * `equity_matrix` estimates class-vs-class all-in equity (169 x 169).
//! * `push_fold` computes a chip-EV jam/fold equilibrium for one opener
//!   by fictitious play. Model: at most one caller, callers ignore players
//!   behind them, card removal handled at class level.
//! * `heuristic_*` builds deeper-stack ranges from a hand ranking and
//!   frequency tables. These are approximations, not solver output.

use crate::cards::{all_combos, class_combo_count, class_index, Rng};
use crate::eval::evaluate;

pub const POSITIONS: [&str; 8] = ["UTG", "UTG1", "LJ", "HJ", "CO", "BTN", "SB", "BB"];
pub const SB: usize = 6;
pub const BB: usize = 7;

/// Combos of each class grouped by class index.
fn class_combos() -> Vec<Vec<(u8, u8)>> {
    let mut v = vec![Vec::new(); 169];
    for (a, b) in all_combos() {
        v[class_index(a, b)].push((a, b));
    }
    v
}

/// `compat[h][c]`: combos of class c that share no card with one combo of class h.
pub fn compat_counts() -> Vec<Vec<f32>> {
    let cc = class_combos();
    let mut out = vec![vec![0f32; 169]; 169];
    for h in 0..169 {
        let (a, b) = cc[h][0];
        for c in 0..169 {
            out[h][c] = cc[c].iter().filter(|&&(x, y)| x != a && x != b && y != a && y != b).count() as f32;
        }
    }
    out
}

/// Monte Carlo class-vs-class equity. `samples` per class pair. Uses threads natively.
pub fn equity_matrix(samples: u32) -> Vec<Vec<f32>> {
    let cc = class_combos();
    let pairs: Vec<(usize, usize)> = (0..169).flat_map(|i| (i..169).map(move |j| (i, j))).collect();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chunk = pairs.len().div_ceil(threads);
    let results: Vec<Vec<(usize, usize, f32)>> = std::thread::scope(|s| {
        let handles: Vec<_> = pairs
            .chunks(chunk)
            .enumerate()
            .map(|(t, part)| {
                let cc = &cc;
                s.spawn(move || {
                    let mut rng = Rng::new(1000 + t as u64);
                    part.iter()
                        .map(|&(i, j)| (i, j, pair_equity(&cc[i], &cc[j], samples, &mut rng)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut m = vec![vec![0.5f32; 169]; 169];
    for part in results {
        for (i, j, e) in part {
            m[i][j] = e;
            m[j][i] = 1.0 - e;
        }
    }
    m
}

fn pair_equity(a: &[(u8, u8)], b: &[(u8, u8)], samples: u32, rng: &mut Rng) -> f32 {
    let mut share = 0f64;
    let mut n = 0u32;
    let mut cards = [0u8; 7];
    let mut opp = [0u8; 7];
    while n < samples {
        let (x, y) = a[rng.below(a.len() as u32) as usize];
        let (u, v) = b[rng.below(b.len() as u32) as usize];
        if x == u || x == v || y == u || y == v {
            continue;
        }
        let mut used: u64 = (1 << x) | (1 << y) | (1 << u) | (1 << v);
        let mut k = 2;
        while k < 7 {
            let c = rng.below(52) as u8;
            if used & (1 << c) == 0 {
                used |= 1 << c;
                cards[k] = c;
                opp[k] = c;
                k += 1;
            }
        }
        cards[0] = x;
        cards[1] = y;
        opp[0] = u;
        opp[1] = v;
        let (s1, s2) = (evaluate(&cards), evaluate(&opp));
        share += if s1 > s2 {
            1.0
        } else if s1 == s2 {
            0.5
        } else {
            0.0
        };
        n += 1;
    }
    (share / samples as f64) as f32
}

pub struct Tables {
    pub eq: Vec<Vec<f32>>,
    pub compat: Vec<Vec<f32>>,
}

impl Tables {
    /// Equity of class h against a class-weighted range.
    fn eq_vs(&self, h: usize, range: &[f32]) -> f32 {
        let mut num = 0f32;
        let mut den = 0f32;
        for c in 0..169 {
            let w = range[c] * self.compat[h][c];
            num += w * self.eq[h][c];
            den += w;
        }
        if den > 0.0 {
            num / den
        } else {
            0.5
        }
    }

    /// Probability that a player holding a random hand is in `range`, given one combo of class h is dead.
    fn prob_in(&self, h: usize, range: &[f32]) -> f32 {
        let mut num = 0f32;
        let mut den = 0f32;
        for c in 0..169 {
            num += range[c] * self.compat[h][c];
            den += self.compat[h][c];
        }
        num / den
    }

    /// Equity versus a uniformly random hand.
    pub fn eq_vs_random(&self) -> Vec<f32> {
        let all = vec![1f32; 169];
        (0..169).map(|h| self.eq_vs(h, &all)).collect()
    }
}

fn posted(pos: usize) -> f32 {
    match pos {
        SB => 0.5,
        BB => 1.0,
        _ => 0.0,
    }
}

fn dead_money(i: usize, j: usize) -> f32 {
    let mut d = 1.0; // BB ante
    if i != SB && j != SB {
        d += 0.5;
    }
    if i != BB && j != BB {
        d += 1.0;
    }
    d
}

pub struct PushFold {
    pub jam: Vec<f32>,
    /// call ranges of players behind, indexed by position (empty for others)
    pub call: Vec<Vec<f32>>,
}

/// Jam/fold equilibrium for `opener` with everyone at `stack` bb.
pub fn push_fold(t: &Tables, opener: usize, stack: f32, iters: usize) -> PushFold {
    let s = stack;
    let pot0 = 2.5;
    let mut jam = vec![0f32; 169];
    let mut call = vec![Vec::new(); 8];
    for j in opener + 1..8 {
        call[j] = vec![0f32; 169];
    }
    let er = t.eq_vs_random();
    // start: jam top 30%, call top 10%
    let mut order: Vec<usize> = (0..169).collect();
    order.sort_by(|&a, &b| er[b].partial_cmp(&er[a]).unwrap());
    let mut acc = 0;
    for &c in &order {
        acc += class_combo_count(c);
        if acc <= 400 {
            jam[c] = 1.0;
        }
        if acc <= 130 {
            for j in opener + 1..8 {
                call[j][c] = 1.0;
            }
        }
    }

    for it in 1..=iters {
        let step = 1.0 / (it as f32 + 1.0);
        // callers best-respond to the current jam range
        let mut br_call = call.clone();
        for j in opener + 1..8 {
            let pot = 2.0 * s + dead_money(opener, j);
            for c in 0..169 {
                let ev_call = t.eq_vs(c, &jam) * pot - s;
                br_call[j][c] = if ev_call > -posted(j) { 1.0 } else { 0.0 };
            }
        }
        // jammer best-responds to the current call ranges
        let mut br_jam = vec![0f32; 169];
        for h in 0..169 {
            let mut reach = 1.0;
            let mut ev = 0.0;
            for j in opener + 1..8 {
                let pc = t.prob_in(h, &call[j]);
                if pc > 0.0 {
                    let pot = 2.0 * s + dead_money(opener, j);
                    ev += reach * pc * (t.eq_vs(h, &call[j]) * pot - s);
                }
                reach *= 1.0 - pc;
            }
            ev += reach * (pot0 - posted(opener));
            br_jam[h] = if ev > -posted(opener) { 1.0 } else { 0.0 };
        }
        for c in 0..169 {
            jam[c] += (br_jam[c] - jam[c]) * step;
            for j in opener + 1..8 {
                call[j][c] += (br_call[j][c] - call[j][c]) * step;
            }
        }
    }
    PushFold { jam, call }
}

/// Hand ranking for deeper stacks: raw equity plus playability bonuses that
/// grow with stack depth.
pub fn playability_score(t: &Tables, stack: f32) -> Vec<f32> {
    let er = t.eq_vs_random();
    let depth = (stack / 100.0).clamp(0.2, 1.0);
    (0..169)
        .map(|cls| {
            let (r, c) = (cls / 13, cls % 13);
            let mut s = er[cls];
            if r != c {
                let gap = (r as i32 - c as i32).unsigned_abs();
                let suited = r < c;
                if suited {
                    s += 0.03 * depth;
                    // suited wheel aces play well
                    if r.min(c) == 0 && r.max(c) >= 9 {
                        s += 0.012 * depth;
                    }
                }
                match gap {
                    1 => s += 0.02 * depth,
                    2 => s += 0.01 * depth,
                    3 => s += 0.004 * depth,
                    _ => {}
                }
                if !suited && gap > 3 && r.min(c) > 0 {
                    s -= 0.02 * depth;
                }
            }
            s
        })
        .collect()
}

/// Fill frequencies for the classes ranked by `order`, covering `from..to`
/// as a fraction of all 1326 combos, with a soft edge of `soft` on both sides.
pub fn band(order: &[usize], from: f32, to: f32, soft: f32, exclude: &[f32]) -> Vec<f32> {
    let mut out = vec![0f32; 169];
    let mut cum = 0f32;
    for &c in order {
        let avail = 1.0 - exclude[c];
        if avail <= 1e-4 {
            continue;
        }
        let size = class_combo_count(c) as f32 * avail / 1326.0;
        let mid = cum + size / 2.0;
        let lo = ((mid - (from - soft)) / (2.0 * soft.max(1e-6))).clamp(0.0, 1.0);
        let hi = (((to + soft) - mid) / (2.0 * soft.max(1e-6))).clamp(0.0, 1.0);
        let f = if from <= 0.0 { hi } else { lo.min(hi) };
        out[c] = f * avail;
        cum += size;
    }
    out
}

pub fn ranked(score: &[f32]) -> Vec<usize> {
    let mut o: Vec<usize> = (0..169).collect();
    o.sort_by(|&a, &b| score[b].partial_cmp(&score[a]).unwrap());
    o
}

fn interp(stacks: &[f32], values: &[f32], s: f32) -> f32 {
    if s <= stacks[0] {
        return values[0];
    }
    for k in 1..stacks.len() {
        if s <= stacks[k] {
            let t = (s - stacks[k - 1]) / (stacks[k] - stacks[k - 1]);
            return values[k - 1] + t * (values[k] - values[k - 1]);
        }
    }
    *values.last().unwrap()
}

/// Open-raise percentage by position (UTG..SB) and stack.
pub fn open_pct(pos: usize, stack: f32) -> f32 {
    let stacks = [20.0, 25.0, 30.0, 40.0, 60.0, 100.0];
    let table: [[f32; 6]; 7] = [
        [13.0, 14.0, 15.0, 16.0, 16.0, 15.0],
        [15.0, 16.0, 17.0, 18.0, 18.0, 17.0],
        [18.0, 19.0, 20.0, 21.0, 21.0, 20.0],
        [22.0, 24.0, 25.0, 26.0, 27.0, 26.0],
        [28.0, 30.0, 31.0, 33.0, 34.0, 33.0],
        [40.0, 44.0, 46.0, 48.0, 50.0, 48.0],
        [45.0, 48.0, 50.0, 52.0, 52.0, 50.0],
    ];
    interp(&stacks, &table[pos], stack) / 100.0
}

/// (3-bet %, call %) for `hero` facing an open from `opener`.
pub fn response_pct(opener: usize, hero: usize, stack: f32) -> (f32, f32) {
    let shallow = stack <= 30.0;
    if hero == BB {
        let call = if shallow {
            [24.0, 26.0, 28.0, 32.0, 37.0, 44.0, 46.0]
        } else {
            [22.0, 24.0, 26.0, 30.0, 35.0, 42.0, 45.0]
        };
        let three = if shallow {
            [4.0, 5.0, 6.0, 7.0, 9.0, 12.0, 16.0]
        } else {
            [5.0, 6.0, 7.0, 8.0, 10.0, 12.0, 15.0]
        };
        return (three[opener] / 100.0, call[opener] / 100.0);
    }
    let group = match opener {
        0..=2 => 0,
        3..=4 => 1,
        _ => 2,
    };
    let (mut three, mut call) = if shallow {
        [(4.0, 4.0), (7.0, 5.0), (11.0, 4.0)][group]
    } else {
        [(4.0, 6.0), (6.0, 7.0), (10.0, 6.0)][group]
    };
    if hero == SB {
        three *= 1.3;
        call *= 0.4;
    }
    (three / 100.0, call / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_matrix_sanity() {
        // AA (0) vs KK (14) ~ 82%
        let cc = class_combos();
        let mut rng = Rng::new(9);
        let e = pair_equity(&cc[0], &cc[14], 60_000, &mut rng);
        assert!((e - 0.82).abs() < 0.01, "{e}");
    }

    #[test]
    fn band_covers_target() {
        let score: Vec<f32> = (0..169).map(|i| -(i as f32)).collect();
        let order = ranked(&score);
        let none = vec![0f32; 169];
        let b = band(&order, 0.0, 0.2, 0.01, &none);
        let combos: f32 = (0..169).map(|c| b[c] * class_combo_count(c) as f32).sum();
        assert!((combos / 1326.0 - 0.2).abs() < 0.01, "{}", combos / 1326.0);
    }
}
