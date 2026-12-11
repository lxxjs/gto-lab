//! Card and combo encoding.
//!
//! A card is a `u8` in 0..52: `rank * 4 + suit`, rank 0 = deuce .. 12 = ace.
//! A two-card combo is an index in 0..1326 (`combo_index`).

pub const NUM_COMBOS: usize = 1326;
const RANKS: &[u8] = b"23456789TJQKA";
const SUITS: &[u8] = b"cdhs";

#[inline]
pub fn rank(c: u8) -> u8 {
    c >> 2
}

#[inline]
pub fn suit(c: u8) -> u8 {
    c & 3
}

/// Index of the combo {a, b} in 0..1326. Order of a and b does not matter.
#[inline]
pub fn combo_index(a: u8, b: u8) -> usize {
    let (lo, hi) = if a < b { (a as usize, b as usize) } else { (b as usize, a as usize) };
    hi * (hi - 1) / 2 + lo
}

/// All 1326 combos, indexed by `combo_index`.
pub fn all_combos() -> Vec<(u8, u8)> {
    let mut v = vec![(0u8, 0u8); NUM_COMBOS];
    for hi in 1..52u8 {
        for lo in 0..hi {
            v[combo_index(lo, hi)] = (lo, hi);
        }
    }
    v
}

/// Parse a card such as "As" or "td".
pub fn parse_card(s: &str) -> Option<u8> {
    let b = s.as_bytes();
    if b.len() != 2 {
        return None;
    }
    let r = RANKS.iter().position(|&x| x == b[0].to_ascii_uppercase())? as u8;
    let su = SUITS.iter().position(|&x| x == b[1].to_ascii_lowercase())? as u8;
    Some(r * 4 + su)
}

/// Parse a run of cards such as "AsKd7h".
pub fn parse_cards(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::new();
    for i in (0..s.len()).step_by(2) {
        out.push(parse_card(&s[i..i + 2])?);
    }
    Some(out)
}

pub fn card_str(c: u8) -> String {
    let mut s = String::new();
    s.push(RANKS[rank(c) as usize] as char);
    s.push(SUITS[suit(c) as usize] as char);
    s
}

/// Index of a starting-hand class in the 13x13 grid (0..169).
/// Row/column 0 is the ace. Suited hands are above the diagonal, offsuit below.
pub fn class_index(a: u8, b: u8) -> usize {
    let (ra, rb) = (rank(a) as usize, rank(b) as usize);
    let (hi, lo) = if ra >= rb { (ra, rb) } else { (rb, ra) };
    let (gh, gl) = (12 - hi, 12 - lo);
    if hi == lo {
        gh * 13 + gh
    } else if suit(a) == suit(b) {
        gh * 13 + gl
    } else {
        gl * 13 + gh
    }
}

/// Number of combos in each grid class: 6 for pairs, 4 suited, 12 offsuit.
pub fn class_combo_count(cls: usize) -> usize {
    let (r, c) = (cls / 13, cls % 13);
    if r == c {
        6
    } else if r < c {
        4
    } else {
        12
    }
}

/// Small, fast, deterministic RNG (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform integer in 0..n.
    #[inline]
    pub fn below(&mut self, n: u32) -> u32 {
        (((self.next_u64() >> 32) * n as u64) >> 32) as u32
    }
    #[inline]
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_index_is_bijective() {
        let combos = all_combos();
        let mut seen = vec![false; NUM_COMBOS];
        for (i, &(a, b)) in combos.iter().enumerate() {
            assert!(a < b);
            assert_eq!(combo_index(a, b), i);
            assert_eq!(combo_index(b, a), i);
            assert!(!seen[i]);
            seen[i] = true;
        }
    }

    #[test]
    fn class_counts_sum() {
        let mut counts = vec![0usize; 169];
        for (a, b) in all_combos() {
            counts[class_index(a, b)] += 1;
        }
        for (cls, &n) in counts.iter().enumerate() {
            assert_eq!(n, class_combo_count(cls), "class {cls}");
        }
        // AKs is row 0 col 1, AKo row 1 col 0
        let as_ = parse_card("As").unwrap();
        let ks = parse_card("Ks").unwrap();
        let kd = parse_card("Kd").unwrap();
        assert_eq!(class_index(as_, ks), 1);
        assert_eq!(class_index(as_, kd), 13);
    }
}
