//! 5 to 7 card hand evaluator. Higher score = stronger hand.
//!
//! Score layout: category << 20 | five 4-bit rank slots (most significant first).
//! Categories: 0 high card, 1 pair, 2 two pair, 3 trips, 4 straight,
//! 5 flush, 6 full house, 7 quads, 8 straight flush.

use crate::cards::{rank, suit};

pub const CATEGORY_NAMES: [&str; 9] = [
    "하이카드", "원페어", "투페어", "트립스", "스트레이트", "플러시", "풀하우스", "포카드", "스트레이트 플러시",
];

#[inline]
fn straight_high(mask: u16) -> Option<u32> {
    // five consecutive bits ending at `hi`
    let mut m = mask as u32;
    m &= m << 1;
    m &= m << 1;
    m &= m << 1;
    m &= m << 1;
    if m != 0 {
        return Some(31 - m.leading_zeros());
    }
    // wheel: A,2,3,4,5
    if mask & 0b1_0000_0000_1111 == 0b1_0000_0000_1111 {
        return Some(3);
    }
    None
}

#[inline]
fn top_bits(mask: u16, n: usize) -> [u32; 5] {
    let mut out = [0u32; 5];
    let mut m = mask;
    for slot in out.iter_mut().take(n) {
        if m == 0 {
            break;
        }
        let r = 15 - m.leading_zeros();
        *slot = r;
        m &= !(1 << r);
    }
    out
}

#[inline]
fn pack(cat: u32, k: [u32; 5]) -> u32 {
    (cat << 20) | (k[0] << 16) | (k[1] << 12) | (k[2] << 8) | (k[3] << 4) | k[4]
}

/// Evaluate 5, 6 or 7 cards.
pub fn evaluate(cards: &[u8]) -> u32 {
    let mut suit_mask = [0u16; 4];
    let mut counts = [0u8; 13];
    for &c in cards {
        suit_mask[suit(c) as usize] |= 1 << rank(c);
        counts[rank(c) as usize] += 1;
    }
    let rank_mask = suit_mask[0] | suit_mask[1] | suit_mask[2] | suit_mask[3];

    for &sm in &suit_mask {
        if sm.count_ones() >= 5 {
            if let Some(h) = straight_high(sm) {
                return pack(8, [h, 0, 0, 0, 0]);
            }
            // With at most 7 cards, five suited cards have distinct ranks and
            // the two other cards cannot form quads or a full house, so the
            // flush is the best hand here.
            return pack(5, top_bits(sm, 5));
        }
    }
    evaluate_no_flush(&counts, rank_mask)
}

#[inline]
fn evaluate_no_flush(counts: &[u8; 13], rank_mask: u16) -> u32 {
    let mut quads = 0u16;
    let mut trips = 0u16;
    let mut pairs = 0u16;
    for r in 0..13 {
        match counts[r] {
            4 => quads |= 1 << r,
            3 => trips |= 1 << r,
            2 => pairs |= 1 << r,
            _ => {}
        }
    }
    if quads != 0 {
        let q = 15 - quads.leading_zeros();
        let kick = top_bits(rank_mask & !(1 << q), 1)[0];
        return pack(7, [q, kick, 0, 0, 0]);
    }
    if trips != 0 {
        let t = 15 - trips.leading_zeros();
        let rest = (trips & !(1 << t)) | pairs;
        if rest != 0 {
            let p = 15 - rest.leading_zeros();
            return pack(6, [t, p, 0, 0, 0]);
        }
    }
    if let Some(h) = straight_high(rank_mask) {
        return pack(4, [h, 0, 0, 0, 0]);
    }
    if trips != 0 {
        let t = 15 - trips.leading_zeros();
        let k = top_bits(rank_mask & !(1 << t), 2);
        return pack(3, [t, k[0], k[1], 0, 0]);
    }
    if pairs.count_ones() >= 2 {
        let p = top_bits(pairs, 2);
        let k = top_bits(rank_mask & !(1 << p[0]) & !(1 << p[1]), 1)[0];
        return pack(2, [p[0], p[1], k, 0, 0]);
    }
    if pairs != 0 {
        let p = 15 - pairs.leading_zeros();
        let k = top_bits(rank_mask & !(1 << p), 3);
        return pack(1, [p, k[0], k[1], k[2], 0]);
    }
    pack(0, top_bits(rank_mask, 5))
}

pub fn category(score: u32) -> usize {
    (score >> 20) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::parse_cards;

    fn ev(s: &str) -> u32 {
        evaluate(&parse_cards(s).unwrap())
    }

    #[test]
    fn categories() {
        assert_eq!(category(ev("AsKsQsJsTs2d3c")), 8);
        assert_eq!(category(ev("As2s3s4s5s9d9c")), 8);
        assert_eq!(category(ev("9s9d9h9cAs2d3c")), 7);
        assert_eq!(category(ev("9s9d9hKcKs2d3c")), 6);
        assert_eq!(category(ev("9s9d9hKcKsKd3c")), 6);
        assert_eq!(category(ev("2s7s9sJsKs2d3c")), 5);
        assert_eq!(category(ev("As2d3c4h5s9d9c")), 4);
        assert_eq!(category(ev("9s9d9hKcQs2d3c")), 3);
        assert_eq!(category(ev("9s9dKhKcQs2d3c")), 2);
        assert_eq!(category(ev("9s9dKhJcQs2d3c")), 1);
        assert_eq!(category(ev("9s7dKhJcQs2d3c")), 0);
    }

    #[test]
    fn ordering() {
        // wheel < six-high straight
        assert!(ev("As2d3c4h5s") < ev("2d3c4h5s6s"));
        // kicker matters
        assert!(ev("AsAdKc7h2s") > ev("AsAdQc7h2s"));
        // two pair: best two pairs chosen of three
        assert_eq!(ev("AsAdKcKh2s2dQc"), ev("AsAdKcKhQc"));
        // flush beats trips made with the off-suit cards
        assert_eq!(category(ev("2s5s7s9sJs2d2c")), 5);
        // straight flush beats quads in same 7
        assert!(ev("5s6s7s8s9s9d9c") > ev("9s9d9c9h2s"));
        // trips vs trips kicker
        assert!(ev("7s7d7cAh3s") > ev("7s7d7cKh3s"));
    }

    /// Brute-force check over all 2,598,960 five-card hands: category counts.
    #[test]
    fn five_card_category_counts() {
        let mut counts = [0u64; 9];
        let mut h = [0u8; 5];
        for a in 0..52u8 {
            h[0] = a;
            for b in a + 1..52 {
                h[1] = b;
                for c in b + 1..52 {
                    h[2] = c;
                    for d in c + 1..52 {
                        h[3] = d;
                        for e in d + 1..52 {
                            h[4] = e;
                            counts[category(evaluate(&h))] += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(counts, [1302540, 1098240, 123552, 54912, 10200, 5108, 3744, 624, 40]);
    }
}
