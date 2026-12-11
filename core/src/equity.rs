//! Monte Carlo equity for 2 to 6 ranges on a partial or full board.

use crate::cards::{all_combos, Rng, NUM_COMBOS};
use crate::eval::evaluate;

pub struct EquityResult {
    /// Pot share per player (wins + split shares), 0..1.
    pub equity: Vec<f64>,
    pub win: Vec<f64>,
    pub tie: Vec<f64>,
    pub samples: u64,
}

/// `ranges` holds `n * 1326` weights (player-major). `board` has 0..=5 cards.
pub fn range_equity(ranges: &[f32], n: usize, board: &[u8], iters: u32, seed: u64) -> Result<EquityResult, String> {
    if !(2..=6).contains(&n) {
        return Err("플레이어는 2~6명이어야 합니다".into());
    }
    if ranges.len() != n * NUM_COMBOS {
        return Err("레인지 길이가 맞지 않습니다".into());
    }
    if board.len() > 5 {
        return Err("보드는 최대 5장입니다".into());
    }
    let combos = all_combos();
    let mut board_mask = 0u64;
    for &c in board {
        if board_mask & (1 << c) != 0 {
            return Err("보드에 중복 카드가 있습니다".into());
        }
        board_mask |= 1 << c;
    }

    // Cumulative weight tables per player, excluding board conflicts.
    let mut lists: Vec<Vec<(u16, f64)>> = Vec::with_capacity(n);
    for p in 0..n {
        let mut acc = 0.0;
        let mut list = Vec::new();
        for (i, &(a, b)) in combos.iter().enumerate() {
            let w = ranges[p * NUM_COMBOS + i] as f64;
            if w <= 0.0 || board_mask & ((1 << a) | (1 << b)) != 0 {
                continue;
            }
            acc += w;
            list.push((i as u16, acc));
        }
        if list.is_empty() {
            return Err(format!("{}번 플레이어 레인지가 비어 있습니다", p + 1));
        }
        lists.push(list);
    }

    let mut rng = Rng::new(seed);
    let mut wins = vec![0f64; n];
    let mut ties = vec![0f64; n];
    let mut share = vec![0f64; n];
    let mut samples = 0u64;
    let mut hands = vec![(0u8, 0u8); n];
    let mut scores = vec![0u32; n];
    let mut cards7 = [0u8; 7];
    let mut failures = 0u32;

    while samples < iters as u64 {
        // sample hands with rejection on collisions
        let mut used = board_mask;
        let mut ok = true;
        // random player order reduces bias for heavily overlapping ranges
        let start = rng.below(n as u32) as usize;
        for k in 0..n {
            let p = (start + k) % n;
            let list = &lists[p];
            let total = list.last().unwrap().1;
            let mut found = false;
            for _ in 0..64 {
                let x = rng.unit() * total;
                let idx = list.partition_point(|e| e.1 <= x).min(list.len() - 1);
                let (a, b) = combos[list[idx].0 as usize];
                if used & ((1 << a) | (1 << b)) == 0 {
                    used |= (1 << a) | (1 << b);
                    hands[p] = (a, b);
                    found = true;
                    break;
                }
            }
            if !found {
                ok = false;
                break;
            }
        }
        if !ok {
            failures += 1;
            if failures > 10_000 && samples == 0 {
                return Err("레인지가 서로 겹쳐서 핸드를 나눠 줄 수 없습니다".into());
            }
            continue;
        }
        // complete the board
        let mut full = [0u8; 5];
        full[..board.len()].copy_from_slice(board);
        let mut filled = board.len();
        while filled < 5 {
            let c = rng.below(52) as u8;
            if used & (1 << c) == 0 {
                used |= 1 << c;
                full[filled] = c;
                filled += 1;
            }
        }
        cards7[2..].copy_from_slice(&full);
        let mut best = 0u32;
        for p in 0..n {
            cards7[0] = hands[p].0;
            cards7[1] = hands[p].1;
            scores[p] = evaluate(&cards7);
            best = best.max(scores[p]);
        }
        let winners = scores.iter().filter(|&&s| s == best).count();
        for p in 0..n {
            if scores[p] == best {
                if winners == 1 {
                    wins[p] += 1.0;
                } else {
                    ties[p] += 1.0;
                }
                share[p] += 1.0 / winners as f64;
            }
        }
        samples += 1;
    }
    let s = samples as f64;
    Ok(EquityResult {
        equity: share.iter().map(|x| x / s).collect(),
        win: wins.iter().map(|x| x / s).collect(),
        tie: ties.iter().map(|x| x / s).collect(),
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{combo_index, parse_cards};

    fn hand_range(h: &str) -> Vec<f32> {
        let c = parse_cards(h).unwrap();
        let mut w = vec![0f32; NUM_COMBOS];
        w[combo_index(c[0], c[1])] = 1.0;
        w
    }

    #[test]
    fn aa_vs_kk() {
        let mut r = hand_range("AsAh");
        r.extend(hand_range("KsKh"));
        let res = range_equity(&r, 2, &[], 400_000, 7).unwrap();
        // exact value by enumerating all 1,712,304 boards
        let h1 = parse_cards("AsAh").unwrap();
        let h2 = parse_cards("KsKh").unwrap();
        let deck: Vec<u8> = (0..52u8).filter(|c| !h1.contains(c) && !h2.contains(c)).collect();
        let (mut share, mut total) = (0f64, 0f64);
        let n = deck.len();
        let mut a7 = [h1[0], h1[1], 0, 0, 0, 0, 0];
        let mut b7 = [h2[0], h2[1], 0, 0, 0, 0, 0];
        for i in 0..n {
            for j in i + 1..n {
                for k in j + 1..n {
                    for l in k + 1..n {
                        for m in l + 1..n {
                            let b = [deck[i], deck[j], deck[k], deck[l], deck[m]];
                            a7[2..].copy_from_slice(&b);
                            b7[2..].copy_from_slice(&b);
                            let (x, y) = (evaluate(&a7), evaluate(&b7));
                            share += if x > y { 1.0 } else if x == y { 0.5 } else { 0.0 };
                            total += 1.0;
                        }
                    }
                }
            }
        }
        let exact = share / total;
        assert!(exact > 0.81 && exact < 0.84, "exact {exact}");
        assert!((res.equity[0] - exact).abs() < 0.004, "{:?} vs {exact}", res.equity);
    }

    #[test]
    fn river_is_deterministic() {
        let mut r = hand_range("AsAh");
        r.extend(hand_range("KsKh"));
        let board = parse_cards("Kd7c2h3s9d").unwrap();
        let res = range_equity(&r, 2, &board, 1000, 1).unwrap();
        assert_eq!(res.equity[1], 1.0);
    }
}
