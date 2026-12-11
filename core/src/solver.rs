//! Heads-up postflop solver for turn and river spots.
//!
//! Discounted CFR (alpha 1.5, beta 0, gamma 2) with alternating updates,
//! vectorised over each player's hand combos. Showdown and fold values use
//! the O(n) card-removal sweep, so a turn tree with ~48 river runouts stays
//! fast enough for the browser.
//!
//! Utility convention: both players start having put `pot / 2` in. At a
//! terminal, the winner gains the loser's total contribution. The game is
//! zero-sum, so exploitability = (BR value of OOP + BR value of IP) / 2.

use crate::cards::{all_combos, combo_index, rank, NUM_COMBOS};
use crate::eval::evaluate;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Fold,
    Check,
    Call,
    /// Bet or raise: chips added by the acting player.
    Bet(f32),
    AllIn(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Action(u8),
    Chance,
    Fold(u8),
    Showdown(u16),
}

struct Node {
    kind: Kind,
    acts: Vec<Act>,
    children: Vec<u32>,
    /// card dealt to reach each child (chance nodes only)
    cards: Vec<u8>,
    contrib: [f32; 2],
    offset: usize,
}

#[derive(Clone, Debug)]
pub struct TreeConfig {
    pub pot: f32,
    pub stack: f32,
    /// pot fractions; index 0 = turn, 1 = river
    pub bets: [Vec<f32>; 2],
    pub raises: [Vec<f32>; 2],
    pub max_raises: u32,
    /// a bet that leaves less than this fraction of the pot behind becomes all-in
    pub allin_threshold: f32,
}

struct PlayerHands {
    cards: Vec<(u8, u8)>,
    weight: Vec<f32>,
    /// hand indices containing each card
    by_card: Vec<Vec<u32>>,
}

struct BoardEval {
    strength: [Vec<u32>; 2],
    order: [Vec<u32>; 2],
}

pub struct Solver {
    pub board: Vec<u8>,
    cfg: TreeConfig,
    hands: [PlayerHands; 2],
    /// for each hand of player p, index of the identical hand in the other player's list
    same: [Vec<i32>; 2],
    nodes: Vec<Node>,
    boards: Vec<BoardEval>,
    regret: Vec<f32>,
    strat_sum: Vec<f32>,
    pub iteration: u32,
    norm: f64,
    chance_div: f32,
}

pub struct TreeStats {
    pub nodes: usize,
    pub action_nodes: usize,
    pub floats: usize,
}

impl Solver {
    pub fn new(board: Vec<u8>, ranges: [Vec<f32>; 2], cfg: TreeConfig) -> Result<Solver, String> {
        if board.len() != 4 && board.len() != 5 {
            return Err("보드는 턴(4장) 또는 리버(5장)여야 합니다".into());
        }
        let mut mask = 0u64;
        for &c in &board {
            if mask & (1 << c) != 0 {
                return Err("보드에 중복 카드가 있습니다".into());
            }
            mask |= 1 << c;
        }
        if cfg.pot <= 0.0 || cfg.stack < 0.0 {
            return Err("팟과 스택을 확인하세요".into());
        }
        let combos = all_combos();
        let make = |w: &Vec<f32>| -> PlayerHands {
            let mut cards = Vec::new();
            let mut weight = Vec::new();
            for (i, &(a, b)) in combos.iter().enumerate() {
                if w[i] > 0.0 && mask & ((1 << a) | (1 << b)) == 0 {
                    cards.push((a, b));
                    weight.push(w[i].min(1.0));
                }
            }
            let mut by_card = vec![Vec::new(); 52];
            for (h, &(a, b)) in cards.iter().enumerate() {
                by_card[a as usize].push(h as u32);
                by_card[b as usize].push(h as u32);
            }
            PlayerHands { cards, weight, by_card }
        };
        if ranges[0].len() != NUM_COMBOS || ranges[1].len() != NUM_COMBOS {
            return Err("레인지 길이가 맞지 않습니다".into());
        }
        let hands = [make(&ranges[0]), make(&ranges[1])];
        if hands[0].cards.is_empty() || hands[1].cards.is_empty() {
            return Err("보드와 겹치지 않는 핸드가 레인지에 없습니다".into());
        }
        let mut same = [Vec::new(), Vec::new()];
        for p in 0..2 {
            let mut lookup = vec![-1i32; NUM_COMBOS];
            for (h, &(a, b)) in hands[1 - p].cards.iter().enumerate() {
                lookup[combo_index(a, b)] = h as i32;
            }
            same[p] = hands[p].cards.iter().map(|&(a, b)| lookup[combo_index(a, b)]).collect();
        }

        let mut s = Solver {
            board,
            cfg,
            hands,
            same,
            nodes: Vec::new(),
            boards: Vec::new(),
            regret: Vec::new(),
            strat_sum: Vec::new(),
            iteration: 0,
            norm: 0.0,
            chance_div: 44.0,
        };
        s.build_boards();
        let half = s.cfg.pot / 2.0;
        let street = if s.board.len() == 4 { 0 } else { 1 };
        s.build(street, 0, [half, half], 0, true, 0);
        let mut floats = 0usize;
        for i in 0..s.nodes.len() {
            if let Kind::Action(p) = s.nodes[i].kind {
                s.nodes[i].offset = floats;
                floats += s.nodes[i].acts.len() * s.hands[p as usize].cards.len();
            }
        }
        if floats > 120_000_000 {
            return Err(format!(
                "트리가 너무 큽니다 (약 {} MB). 벳 사이즈나 레인지를 줄이세요",
                floats * 8 / 1_000_000
            ));
        }
        s.regret = vec![0.0; floats];
        s.strat_sum = vec![0.0; floats];
        s.norm = s.pair_mass();
        if s.norm <= 0.0 {
            return Err("두 레인지에 서로 겹치지 않는 조합이 없습니다".into());
        }
        Ok(s)
    }

    pub fn stats(&self) -> TreeStats {
        TreeStats {
            nodes: self.nodes.len(),
            action_nodes: self.nodes.iter().filter(|n| matches!(n.kind, Kind::Action(_))).count(),
            floats: self.regret.len(),
        }
    }

    pub fn num_hands(&self, p: usize) -> usize {
        self.hands[p].cards.len()
    }

    pub fn hand_cards(&self, p: usize) -> &[(u8, u8)] {
        &self.hands[p].cards
    }

    fn build_boards(&mut self) {
        let mut runouts: Vec<Vec<u8>> = Vec::new();
        if self.board.len() == 5 {
            runouts.push(self.board.clone());
        } else {
            for c in 0..52u8 {
                if !self.board.contains(&c) {
                    let mut b = self.board.clone();
                    b.push(c);
                    runouts.push(b);
                }
            }
            // each (hero, villain) pair is compatible with 48 - 4 rivers
            self.chance_div = (runouts.len() - 4) as f32;
        }
        for b in runouts {
            let mut strength: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
            let mut order: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
            for p in 0..2 {
                let mut cards7 = [0u8; 7];
                cards7[2..].copy_from_slice(&b);
                strength[p] = self.hands[p]
                    .cards
                    .iter()
                    .map(|&(x, y)| {
                        if b.contains(&x) || b.contains(&y) {
                            0
                        } else {
                            cards7[0] = x;
                            cards7[1] = y;
                            evaluate(&cards7) + 1
                        }
                    })
                    .collect();
                let mut o: Vec<u32> = (0..strength[p].len() as u32).collect();
                o.sort_by_key(|&i| strength[p][i as usize]);
                order[p] = o;
            }
            self.boards.push(BoardEval { strength, order });
        }
    }

    fn push(&mut self, kind: Kind, contrib: [f32; 2]) -> usize {
        self.nodes.push(Node { kind, acts: Vec::new(), children: Vec::new(), cards: Vec::new(), contrib, offset: 0 });
        self.nodes.len() - 1
    }

    fn remaining(&self, contrib: &[f32; 2], p: usize) -> f32 {
        self.cfg.stack - (contrib[p] - self.cfg.pot / 2.0)
    }

    /// Build the subtree for `player` to act. `board_idx` selects the river
    /// runout for showdowns (0 for river games, runout index for turn games).
    fn build(&mut self, street: usize, player: usize, contrib: [f32; 2], raises: u32, first: bool, board_idx: usize) -> usize {
        let id = self.push(Kind::Action(player as u8), contrib);
        let opp = 1 - player;
        let to_call = contrib[opp] - contrib[player];
        let rem = self.remaining(&contrib, player);
        let opp_rem = self.remaining(&contrib, opp);
        let pot_now = contrib[0] + contrib[1];
        let mut acts: Vec<Act> = Vec::new();

        if to_call > 1e-6 {
            acts.push(Act::Fold);
            acts.push(Act::Call);
            // raise only if both players still have chips behind after calling
            if raises < self.cfg.max_raises && rem > to_call + 1e-6 && opp_rem > 1e-6 {
                let max_add = rem.min(to_call + opp_rem);
                let sizes = self.cfg.raises[street].clone();
                self.add_sizes(&mut acts, &sizes, to_call, pot_now + to_call, max_add);
            }
        } else {
            acts.push(Act::Check);
            if rem > 1e-6 && opp_rem > 1e-6 {
                let max_add = rem.min(opp_rem);
                let sizes = self.cfg.bets[street].clone();
                self.add_sizes(&mut acts, &sizes, 0.0, pot_now, max_add);
            }
        }

        let mut children = Vec::with_capacity(acts.len());
        for act in &acts {
            let child = match *act {
                Act::Fold => self.push(Kind::Fold(opp as u8), contrib),
                Act::Check => {
                    if player == 0 && first {
                        self.build(street, 1, contrib, raises, false, board_idx)
                    } else {
                        self.end_street(street, contrib, board_idx)
                    }
                }
                Act::Call => {
                    let mut c = contrib;
                    c[player] = c[opp];
                    self.end_street(street, c, board_idx)
                }
                Act::Bet(add) | Act::AllIn(add) => {
                    let mut c = contrib;
                    c[player] += add;
                    let r = if to_call > 1e-6 { raises + 1 } else { raises };
                    self.build(street, opp, c, r, false, board_idx)
                }
            };
            children.push(child as u32);
        }
        self.nodes[id].acts = acts;
        self.nodes[id].children = children;
        id
    }

    fn add_sizes(&self, acts: &mut Vec<Act>, sizes: &[f32], to_call: f32, pot_after_call: f32, max_add: f32) {
        let mut adds: Vec<f32> = Vec::new();
        for &f in sizes {
            let add = to_call + f * pot_after_call;
            // leave at least a meaningful stack behind, otherwise jam
            let behind = max_add - add;
            if add >= max_add - 1e-6 || behind < self.cfg.allin_threshold * (pot_after_call + 2.0 * (add - to_call)) {
                continue;
            }
            if adds.iter().all(|&x| (x - add).abs() > 1e-3) {
                adds.push(add);
            }
        }
        adds.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for a in adds {
            acts.push(Act::Bet(a));
        }
        acts.push(Act::AllIn(max_add));
    }

    fn end_street(&mut self, street: usize, contrib: [f32; 2], board_idx: usize) -> usize {
        if street == 1 {
            return self.push(Kind::Showdown(board_idx as u16), contrib);
        }
        let id = self.push(Kind::Chance, contrib);
        let all_in = self.remaining(&contrib, 0) <= 1e-6 || self.remaining(&contrib, 1) <= 1e-6;
        let mut children = Vec::new();
        let mut cards = Vec::new();
        let mut idx = 0usize;
        for c in 0..52u8 {
            if self.board.contains(&c) {
                continue;
            }
            let child = if all_in {
                self.push(Kind::Showdown(idx as u16), contrib)
            } else {
                self.build(1, 0, contrib, 0, true, idx)
            };
            children.push(child as u32);
            cards.push(c);
            idx += 1;
        }
        self.nodes[id].children = children;
        self.nodes[id].cards = cards;
        id
    }

    /// Sum over compatible (oop, ip) hand pairs of w_oop * w_ip.
    fn pair_mass(&self) -> f64 {
        let opp = &self.hands[1];
        let total: f64 = opp.weight.iter().map(|&w| w as f64).sum();
        let mut card = [0f64; 52];
        for (h, &(a, b)) in opp.cards.iter().enumerate() {
            card[a as usize] += opp.weight[h] as f64;
            card[b as usize] += opp.weight[h] as f64;
        }
        let mut z = 0f64;
        for (h, &(a, b)) in self.hands[0].cards.iter().enumerate() {
            let mut m = total - card[a as usize] - card[b as usize];
            let s = self.same[0][h];
            if s >= 0 {
                m += opp.weight[s as usize] as f64;
            }
            z += self.hands[0].weight[h] as f64 * m;
        }
        z
    }

    /// Opponent reach mass compatible with each of `p`'s hands.
    fn compatible_mass(&self, p: usize, opp_reach: &[f32]) -> Vec<f32> {
        let opp = &self.hands[1 - p];
        let total: f32 = opp_reach.iter().sum();
        let mut card = [0f32; 52];
        for (h, &(a, b)) in opp.cards.iter().enumerate() {
            card[a as usize] += opp_reach[h];
            card[b as usize] += opp_reach[h];
        }
        self.hands[p]
            .cards
            .iter()
            .enumerate()
            .map(|(h, &(a, b))| {
                let s = self.same[p][h];
                total - card[a as usize] - card[b as usize] + if s >= 0 { opp_reach[s as usize] } else { 0.0 }
            })
            .collect()
    }

    fn terminal_value(&self, node: &Node, p: usize, opp_reach: &[f32]) -> Vec<f32> {
        match node.kind {
            Kind::Fold(winner) => {
                let payoff = if winner as usize == p { node.contrib[1 - p] } else { -node.contrib[p] };
                let mut v = self.compatible_mass(p, opp_reach);
                for x in v.iter_mut() {
                    *x *= payoff;
                }
                v
            }
            Kind::Showdown(bi) => self.showdown_value(&self.boards[bi as usize], p, opp_reach, node.contrib[p]),
            _ => unreachable!(),
        }
    }

    fn showdown_value(&self, be: &BoardEval, p: usize, opp_reach: &[f32], amount: f32) -> Vec<f32> {
        let q = 1 - p;
        let my = &self.hands[p].cards;
        let opp = &self.hands[q].cards;
        let (ms, os) = (&be.strength[p], &be.strength[q]);
        let (mo, oo) = (&be.order[p], &be.order[q]);
        let n = my.len();
        let mut out = vec![0f32; n];

        // wins: opponents strictly weaker
        let mut total = 0f32;
        let mut card = [0f32; 52];
        let mut j = 0usize;
        for &i in mo.iter() {
            let i = i as usize;
            let s = ms[i];
            if s == 0 {
                continue;
            }
            while j < oo.len() && os[oo[j] as usize] < s {
                let o = oo[j] as usize;
                if os[o] != 0 {
                    let r = opp_reach[o];
                    total += r;
                    card[opp[o].0 as usize] += r;
                    card[opp[o].1 as usize] += r;
                }
                j += 1;
            }
            let (a, b) = my[i];
            out[i] = total - card[a as usize] - card[b as usize];
        }
        // losses: opponents strictly stronger
        let mut total = 0f32;
        let mut card = [0f32; 52];
        let mut j = oo.len();
        for &i in mo.iter().rev() {
            let i = i as usize;
            let s = ms[i];
            if s == 0 {
                continue;
            }
            while j > 0 && os[oo[j - 1] as usize] > s {
                let o = oo[j - 1] as usize;
                let r = opp_reach[o];
                total += r;
                card[opp[o].0 as usize] += r;
                card[opp[o].1 as usize] += r;
                j -= 1;
            }
            let (a, b) = my[i];
            out[i] = (out[i] - (total - card[a as usize] - card[b as usize])) * amount;
        }
        out
    }

    fn current_strategy(&self, node: &Node, p: usize, out: &mut Vec<f32>) {
        let n = self.hands[p].cards.len();
        let k = node.acts.len();
        out.clear();
        out.resize(k * n, 0.0);
        let r = &self.regret[node.offset..node.offset + k * n];
        for h in 0..n {
            let mut sum = 0f32;
            for a in 0..k {
                let x = r[a * n + h].max(0.0);
                out[a * n + h] = x;
                sum += x;
            }
            if sum > 0.0 {
                for a in 0..k {
                    out[a * n + h] /= sum;
                }
            } else {
                for a in 0..k {
                    out[a * n + h] = 1.0 / k as f32;
                }
            }
        }
    }

    fn average_strategy(&self, node: &Node, p: usize) -> Vec<f32> {
        let n = self.hands[p].cards.len();
        let k = node.acts.len();
        let s = &self.strat_sum[node.offset..node.offset + k * n];
        let mut out = vec![0f32; k * n];
        for h in 0..n {
            let sum: f32 = (0..k).map(|a| s[a * n + h]).sum();
            for a in 0..k {
                out[a * n + h] = if sum > 0.0 { s[a * n + h] / sum } else { 1.0 / k as f32 };
            }
        }
        out
    }

    /// Run `iters` DCFR iterations.
    pub fn run(&mut self, iters: u32) {
        for _ in 0..iters {
            self.iteration += 1;
            let t = self.iteration as f32;
            let prev = t - 1.0;
            let pa = prev.powf(1.5);
            let disc = Discount {
                pos: pa / (pa + 1.0),
                neg: 0.5,
                strat: (prev / t).powi(2),
            };
            for p in 0..2 {
                let opp_reach = self.hands[1 - p].weight.clone();
                self.cfr(0, p, &opp_reach, &disc);
            }
        }
    }

    fn cfr(&mut self, id: usize, p: usize, opp_reach: &[f32], disc: &Discount) -> Vec<f32> {
        let kind = self.nodes[id].kind;
        match kind {
            Kind::Fold(_) | Kind::Showdown(_) => self.terminal_value(&self.nodes[id], p, opp_reach),
            Kind::Chance => self.chance(id, p, opp_reach, &mut |s, c, r| s.cfr(c, p, r, disc)),
            Kind::Action(actor) => {
                let actor = actor as usize;
                let k = self.nodes[id].acts.len();
                let off = self.nodes[id].offset;
                let mut sigma = Vec::new();
                self.current_strategy(&self.nodes[id], actor, &mut sigma);
                let n_me = self.hands[p].cards.len();
                if actor == p {
                    let mut vals = Vec::with_capacity(k);
                    let mut node_v = vec![0f32; n_me];
                    for a in 0..k {
                        let child = self.nodes[id].children[a] as usize;
                        let v = self.cfr(child, p, opp_reach, disc);
                        for h in 0..n_me {
                            node_v[h] += sigma[a * n_me + h] * v[h];
                        }
                        vals.push(v);
                    }
                    let r = &mut self.regret[off..off + k * n_me];
                    for a in 0..k {
                        for h in 0..n_me {
                            let x = &mut r[a * n_me + h];
                            *x *= if *x > 0.0 { disc.pos } else { disc.neg };
                            *x += vals[a][h] - node_v[h];
                        }
                    }
                    node_v
                } else {
                    let n_opp = self.hands[actor].cards.len();
                    {
                        let s = &mut self.strat_sum[off..off + k * n_opp];
                        for a in 0..k {
                            for h in 0..n_opp {
                                let x = &mut s[a * n_opp + h];
                                *x = *x * disc.strat + opp_reach[h] * sigma[a * n_opp + h];
                            }
                        }
                    }
                    let mut node_v = vec![0f32; n_me];
                    let mut reach = vec![0f32; n_opp];
                    for a in 0..k {
                        for h in 0..n_opp {
                            reach[h] = opp_reach[h] * sigma[a * n_opp + h];
                        }
                        let child = self.nodes[id].children[a] as usize;
                        let v = self.cfr(child, p, &reach, disc);
                        for h in 0..n_me {
                            node_v[h] += v[h];
                        }
                    }
                    node_v
                }
            }
        }
    }

    /// Shared chance-node logic: deal each river card, remove blocked hands,
    /// and average the children's values.
    fn chance<F>(&mut self, id: usize, p: usize, opp_reach: &[f32], f: &mut F) -> Vec<f32>
    where
        F: FnMut(&mut Solver, usize, &[f32]) -> Vec<f32>,
    {
        let n_me = self.hands[p].cards.len();
        let mut out = vec![0f32; n_me];
        let children = self.nodes[id].children.clone();
        let cards = self.nodes[id].cards.clone();
        let mut reach = opp_reach.to_vec();
        for (ci, &child) in children.iter().enumerate() {
            let c = cards[ci] as usize;
            reach.copy_from_slice(opp_reach);
            for &h in &self.hands[1 - p].by_card[c] {
                reach[h as usize] = 0.0;
            }
            let v = f(self, child as usize, &reach);
            for h in 0..n_me {
                out[h] += v[h];
            }
            for &h in &self.hands[p].by_card[c] {
                out[h as usize] -= v[h as usize];
            }
        }
        let inv = 1.0 / self.chance_div;
        for x in out.iter_mut() {
            *x *= inv;
        }
        out
    }

    /// Value of each of `p`'s hands. `best_response` = true lets `p` maximise
    /// against the opponent's average strategy; false uses both averages.
    fn evaluate_node(&mut self, id: usize, p: usize, opp_reach: &[f32], best_response: bool) -> Vec<f32> {
        let kind = self.nodes[id].kind;
        match kind {
            Kind::Fold(_) | Kind::Showdown(_) => self.terminal_value(&self.nodes[id], p, opp_reach),
            Kind::Chance => self.chance(id, p, opp_reach, &mut |s, c, r| s.evaluate_node(c, p, r, best_response)),
            Kind::Action(actor) => {
                let actor = actor as usize;
                let k = self.nodes[id].acts.len();
                let sigma = self.average_strategy(&self.nodes[id], actor);
                let n_me = self.hands[p].cards.len();
                let mut node_v = vec![if actor == p && best_response { f32::NEG_INFINITY } else { 0.0 }; n_me];
                if actor == p {
                    for a in 0..k {
                        let child = self.nodes[id].children[a] as usize;
                        let v = self.evaluate_node(child, p, opp_reach, best_response);
                        for h in 0..n_me {
                            if best_response {
                                node_v[h] = node_v[h].max(v[h]);
                            } else {
                                node_v[h] += sigma[a * n_me + h] * v[h];
                            }
                        }
                    }
                } else {
                    let n_opp = self.hands[actor].cards.len();
                    let mut reach = vec![0f32; n_opp];
                    for a in 0..k {
                        for h in 0..n_opp {
                            reach[h] = opp_reach[h] * sigma[a * n_opp + h];
                        }
                        let child = self.nodes[id].children[a] as usize;
                        let v = self.evaluate_node(child, p, &reach, best_response);
                        for h in 0..n_me {
                            node_v[h] += v[h];
                        }
                    }
                }
                node_v
            }
        }
    }

    /// Exploitability of the average strategy, in chips.
    pub fn exploitability(&mut self) -> f32 {
        let mut total = 0f64;
        for p in 0..2 {
            let opp_reach = self.hands[1 - p].weight.clone();
            let v = self.evaluate_node(0, p, &opp_reach, true);
            let ev: f64 = v.iter().zip(&self.hands[p].weight).map(|(&x, &w)| x as f64 * w as f64).sum();
            total += ev / self.norm;
        }
        (total / 2.0) as f32
    }

    /// Expected value of each player under the average strategies, in chips
    /// won from the pot (sums to the starting pot).
    pub fn game_values(&mut self) -> [f32; 2] {
        let mut out = [0f32; 2];
        for p in 0..2 {
            let opp_reach = self.hands[1 - p].weight.clone();
            let v = self.evaluate_node(0, p, &opp_reach, false);
            let ev: f64 = v.iter().zip(&self.hands[p].weight).map(|(&x, &w)| x as f64 * w as f64).sum();
            out[p] = (ev / self.norm) as f32 + self.cfg.pot / 2.0;
        }
        out
    }

    /// Walk `path` from the root. Steps are action indices, or `c<card>` at
    /// chance nodes. Returns the node id and both players' reach.
    fn walk(&self, path: &[Step]) -> Result<(usize, [Vec<f32>; 2]), String> {
        let mut id = 0usize;
        let mut reach = [self.hands[0].weight.clone(), self.hands[1].weight.clone()];
        for step in path {
            let node = &self.nodes[id];
            match (node.kind, step) {
                (Kind::Action(actor), Step::Action(a)) => {
                    let a = *a;
                    if a >= node.acts.len() {
                        return Err("잘못된 액션 경로".into());
                    }
                    let actor = actor as usize;
                    let sigma = self.average_strategy(node, actor);
                    let n = self.hands[actor].cards.len();
                    for h in 0..n {
                        reach[actor][h] *= sigma[a * n + h];
                    }
                    id = node.children[a] as usize;
                }
                (Kind::Chance, Step::Card(c)) => {
                    let pos = node.cards.iter().position(|x| x == c).ok_or("이 카드는 나올 수 없습니다")?;
                    for p in 0..2 {
                        for &h in &self.hands[p].by_card[*c as usize] {
                            reach[p][h as usize] = 0.0;
                        }
                    }
                    id = node.children[pos] as usize;
                }
                _ => return Err("경로가 트리와 맞지 않습니다".into()),
            }
        }
        Ok((id, reach))
    }

    pub fn query(&mut self, path: &[Step]) -> Result<NodeReport, String> {
        let (id, reach) = self.walk(path)?;
        let node = &self.nodes[id];
        let contrib = node.contrib;
        let kind = node.kind;
        let mut rep = NodeReport {
            kind: match kind {
                Kind::Action(_) => "action",
                Kind::Chance => "chance",
                Kind::Fold(_) => "fold",
                Kind::Showdown(_) => "showdown",
            },
            player: 0,
            pot: contrib[0] + contrib[1],
            contrib,
            stacks: [self.remaining(&contrib, 0), self.remaining(&contrib, 1)],
            acts: node.acts.clone(),
            cards: node.cards.clone(),
            strategy: Vec::new(),
            ev: Vec::new(),
            reach: reach.clone(),
        };
        if let Kind::Action(actor) = kind {
            let actor = actor as usize;
            rep.player = actor;
            rep.strategy = self.average_strategy(&self.nodes[id], actor);
            let opp_reach = reach[1 - actor].clone();
            let v = self.evaluate_node(id, actor, &opp_reach, false);
            let mass = self.compatible_mass(actor, &opp_reach);
            rep.ev = v
                .iter()
                .zip(&mass)
                .map(|(&x, &m)| if m > 1e-9 { x / m + contrib[actor] } else { f32::NAN })
                .collect();
        }
        Ok(rep)
    }
}

struct Discount {
    pos: f32,
    neg: f32,
    strat: f32,
}

#[derive(Clone, Debug)]
pub enum Step {
    Action(usize),
    Card(u8),
}

pub struct NodeReport {
    pub kind: &'static str,
    pub player: usize,
    pub pot: f32,
    pub contrib: [f32; 2],
    pub stacks: [f32; 2],
    pub acts: Vec<Act>,
    pub cards: Vec<u8>,
    /// [action][hand] for the acting player
    pub strategy: Vec<f32>,
    /// EV per hand of the acting player, in chips won from the pot
    pub ev: Vec<f32>,
    pub reach: [Vec<f32>; 2],
}

/// Rank character helper used in reports.
pub fn rank_char(c: u8) -> char {
    b"23456789TJQKA"[rank(c) as usize] as char
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::parse_cards;

    fn range_of(hands: &[&str]) -> Vec<f32> {
        let mut w = vec![0f32; NUM_COMBOS];
        for h in hands {
            let c = parse_cards(h).unwrap();
            w[combo_index(c[0], c[1])] = 1.0;
        }
        w
    }

    fn cfg(pot: f32, stack: f32) -> TreeConfig {
        TreeConfig {
            pot,
            stack,
            bets: [vec![0.75], vec![0.75]],
            raises: [vec![1.0], vec![1.0]],
            max_raises: 2,
            allin_threshold: 0.15,
        }
    }

    /// Classic river toy game: IP has nuts or air, OOP has a bluff catcher.
    /// With pot 1 and a pot-size jam, IP bluffs 1/3 as often as value bets
    /// (bluff:value = 1:2) and OOP calls 50%.
    #[test]
    fn polarized_river_converges() {
        let board = parse_cards("2c7dTh3sKs").unwrap();
        // OOP: one bluff catcher (QQ beats air, loses to sets)
        let oop = range_of(&["QcQd"]);
        // IP: value (TT) and air (54s variations)
        let ip = range_of(&["TcTd", "TsTd", "5d4d", "6c5c", "9c8c", "8d6d"]);
        let config = TreeConfig {
            pot: 1.0,
            stack: 1.0,
            bets: [vec![], vec![]],
            raises: [vec![], vec![]],
            max_raises: 0,
            allin_threshold: 0.0,
        };
        let mut s = Solver::new(board, [oop, ip], config).unwrap();
        s.run(3000);
        let expl = s.exploitability();
        assert!(expl < 0.005, "exploitability {expl}");
        // OOP checks; IP after check: value bets always, bluffs so that air:value = 1:2
        let rep = s.query(&[Step::Action(0)]).unwrap();
        assert_eq!(rep.kind, "action");
        assert_eq!(rep.player, 1);
        let n = s.num_hands(1);
        let mut value_bet = 0.0;
        let mut bluff = 0.0;
        for h in 0..n {
            let (a, b) = s.hand_cards(1)[h];
            let is_value = rank(a) == 8 && rank(b) == 8;
            let bet = rep.strategy[n + h]; // action 1 = all-in
            if is_value {
                value_bet += bet;
            } else {
                bluff += bet;
            }
        }
        assert!((value_bet - 2.0).abs() < 0.05, "value {value_bet}");
        assert!((bluff - 1.0).abs() < 0.08, "bluff {bluff}");
        // OOP facing the jam calls half the time
        let rep = s.query(&[Step::Action(0), Step::Action(1)]).unwrap();
        let call = rep.strategy[1];
        assert!((call - 0.5).abs() < 0.05, "call {call}");
    }

    #[test]
    fn turn_tree_runs_and_converges() {
        let board = parse_cards("Ks9d4c2h").unwrap();
        let oop = range_of(&["AhKh", "QsQh", "JcJd", "9s8s", "7c7d", "AdQd", "5s5c"]);
        let ip = range_of(&["KdQd", "TsTh", "AcJc", "6s6h", "8h7h", "Ac5c", "QcJc"]);
        let mut s = Solver::new(board, [oop, ip], cfg(10.0, 30.0)).unwrap();
        let first = {
            s.run(1);
            s.exploitability()
        };
        s.run(400);
        let expl = s.exploitability();
        assert!(expl < first, "{expl} vs {first}");
        assert!(expl / 10.0 < 0.01, "exploitability {:.4} of pot", expl / 10.0);
        let v = s.game_values();
        assert!((v[0] + v[1] - 10.0).abs() < 1e-2, "{v:?}");
    }

    /// Showdown sweep must match a brute-force pairwise computation.
    #[test]
    fn showdown_matches_bruteforce() {
        let board = parse_cards("Ah8d5c5s2d").unwrap();
        let mut w = vec![0f32; NUM_COMBOS];
        let mut rng = crate::cards::Rng::new(3);
        for x in w.iter_mut() {
            if rng.unit() < 0.3 {
                *x = rng.unit() as f32;
            }
        }
        let s = Solver::new(board.clone(), [w.clone(), w.clone()], cfg(2.0, 0.0)).unwrap();
        let be = &s.boards[0];
        let opp_reach = s.hands[1].weight.clone();
        let fast = s.showdown_value(be, 0, &opp_reach, 1.0);
        for (h, &(a, b)) in s.hands[0].cards.iter().enumerate() {
            let mut slow = 0f32;
            for (o, &(c, d)) in s.hands[1].cards.iter().enumerate() {
                if a == c || a == d || b == c || b == d {
                    continue;
                }
                let (x, y) = (be.strength[0][h], be.strength[1][o]);
                if x > y {
                    slow += opp_reach[o];
                } else if x < y {
                    slow -= opp_reach[o];
                }
            }
            assert!((slow - fast[h]).abs() < 1e-3, "hand {h}: {slow} vs {}", fast[h]);
        }
    }
}
