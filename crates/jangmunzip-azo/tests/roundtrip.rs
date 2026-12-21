//! Round-trip tests using a test-only arithmetic encoder that mirrors the
//! decoder's probability models exactly (inverse of each decode step).
//! This validates the port's internal consistency; validation against the
//! upstream xunazo sample files is tracked separately (see README).

use jangmunzip_azo::{decompress, decompress_with_crc};

const MASK: u64 = (1 << 32) - 1;
const TOP: u64 = 1 << 31;
const SECOND: u64 = 1 << 30;
const PROB_BITS: u32 = 10;
const PROB_MOVE: u32 = 4;

// ---------- arithmetic encoder (Nayuki-style, inverse of the decoder) ----------

struct Enc {
    low: u64,
    high: u64,
    underflow: u32,
    bits: Vec<bool>,
}

impl Enc {
    fn new() -> Self {
        Enc {
            low: 0,
            high: MASK,
            underflow: 0,
            bits: Vec::new(),
        }
    }
    fn shift(&mut self) {
        let bit = (self.low >> 31) & 1 == 1;
        self.bits.push(bit);
        for _ in 0..self.underflow {
            self.bits.push(!bit);
        }
        self.underflow = 0;
    }
    fn update(&mut self) {
        while ((self.low ^ self.high) & TOP) == 0 {
            self.shift();
            self.low = (self.low << 1) & MASK;
            self.high = ((self.high << 1) & MASK) | 1;
        }
        while (self.low & !self.high & SECOND) != 0 {
            self.underflow += 1;
            self.low = (self.low << 1) & (MASK >> 1);
            self.high = ((self.high << 1) & (MASK >> 1)) | TOP | 1;
        }
    }
    fn bit(&mut self, prob: &mut u32, bit: u32, prob_bits: u32, move_bits: u32) {
        let range = (self.high - self.low + 1) >> prob_bits;
        if bit == 0 {
            self.high = self.low + range * *prob as u64 - 1;
            *prob += ((1 << prob_bits) - *prob) >> move_bits;
        } else {
            self.low += range * *prob as u64;
            *prob -= *prob >> move_bits;
        }
        self.update();
    }
    fn direct(&mut self, symbol: u32, bits_len: u32) {
        let range = (self.high - self.low + 1) >> bits_len;
        self.high = self.low + range * (symbol as u64 + 1) - 1;
        self.low += range * symbol as u64;
        self.update();
    }
    fn tree(&mut self, prob: &mut [u32], symbol: u32, bits_len: u32) {
        let mut node = 1usize;
        for i in (0..bits_len).rev() {
            let bit = (symbol >> i) & 1;
            self.bit(&mut prob[node], bit, PROB_BITS, PROB_MOVE);
            node = (node << 1) + bit as usize;
        }
    }
    fn finish(mut self) -> Vec<u8> {
        self.bits.push(true);
        for _ in 0..self.underflow {
            self.bits.push(false);
        }
        while !self.bits.len().is_multiple_of(8) {
            self.bits.push(false);
        }
        self.bits
            .chunks(8)
            .map(|c| c.iter().fold(0u8, |acc, &b| (acc << 1) | b as u8))
            .collect()
    }
}

fn update_prob(prob: &mut [u32], symbol: u32, bits_len: u32) {
    let mut node = 1usize;
    for i in (0..bits_len).rev() {
        let bit = (symbol >> i) & 1;
        if bit == 0 {
            prob[node] += ((1 << PROB_BITS) - prob[node]) >> PROB_MOVE;
        } else {
            prob[node] -= prob[node] >> PROB_MOVE;
        }
        node = (node << 1) + bit as usize;
    }
}

fn calc_prob_sum(p1: &[u32], p2: &[u32], symbol: u32, bits_len: u32) -> (u32, u32) {
    let mut prev = 1usize;
    let (mut t1, mut t2) = (1u32, 1u32);
    for i in (0..bits_len).rev() {
        let bit = (symbol >> i) & 1;
        if (t1 | t2) & 0xffc0_0000 != 0 {
            t1 >>= PROB_BITS;
            t2 >>= PROB_BITS;
        }
        t1 = t1.wrapping_mul(if bit == 1 {
            (1 << PROB_BITS) - p1[prev]
        } else {
            p1[prev]
        });
        t2 = t2.wrapping_mul(if bit == 1 {
            (1 << PROB_BITS) - p2[prev]
        } else {
            p2[prev]
        });
        prev = (prev << 1) + bit as usize;
    }
    (t1, t2)
}

struct BoolProb {
    prob: [u32; 256],
    state: usize,
}
impl BoolProb {
    fn new() -> Self {
        BoolProb {
            prob: [1 << 11; 256],
            state: 0,
        }
    }
    fn encode(&mut self, enc: &mut Enc, bit: u32) {
        enc.bit(&mut self.prob[self.state], bit, 12, 6);
        self.state = ((self.state << 1) & 255) + bit as usize;
    }
}

// ---------- tables (same construction as decoder) ----------

fn tables() -> ([u32; 128], [u32; 128], [u32; 128], [u32; 128]) {
    let (mut lt, mut dt, mut le, mut de) = ([0; 128], [0; 128], [0; 128], [0; 128]);
    for (i, v) in lt.iter_mut().enumerate().take(40) {
        *v = i as u32 + 2;
    }
    for i in 40..128 {
        le[i] = ((i - 40) / 8 + 1) as u32;
        lt[i] = lt[i - 1] + (1 << le[i - 1]);
    }
    for (i, v) in dt.iter_mut().enumerate().take(20) {
        *v = i as u32 + 1;
    }
    for i in 20..128 {
        de[i] = ((i - 20) / 4 + 1) as u32;
        dt[i] = dt[i - 1] + (1 << de[i - 1]);
    }
    (lt, dt, le, de)
}

fn dist_context(dist: u32) -> usize {
    let d1 = dist - 1;
    if d1 <= 20 {
        return d1 as usize;
    }
    let mut shift = 0;
    let mut temp = ((dist - 17) / 4 + 1) >> 1;
    while temp != 0 {
        temp >>= 1;
        shift += 1;
    }
    (16 + shift * 4 + ((dist - 17) - ((1 << shift) - 1) * 4) / (1 << shift)) as usize
}

// ---------- mirror encoder ----------

struct Mirror {
    enc: Enc,
    out: Vec<u8>,
    lit1: Vec<u32>,
    lit2: Vec<u32>,
    lit_state: [i32; 256],
    len1: Vec<u32>,
    len2: Vec<u32>,
    len_state: [i32; 128],
    p_match: BoolProb,
    p_history: BoolProb,
    p_dist_short_bit: BoolProb,
    p_lenpos_short_bit: BoolProb,
    p_dist_short_idx: [u32; 2],
    p_lenpos_short_idx: [u32; 2],
    p_lenpos_long_idx: Vec<u32>,
    p_dist_idx: Vec<u32>,
    hist_short_dist: Vec<u32>,
    hist_short_len: Vec<u32>,
    hist_len: Vec<u32>,
    hist_pos: Vec<u32>,
}

fn mtf_get(h: &mut [u32], index: usize) -> u32 {
    let v = h[index];
    h.copy_within(0..index, 1);
    h[0] = v;
    v
}
fn mtf_add(h: &mut [u32], v: u32) {
    let n = h.len();
    h.copy_within(0..n - 1, 1);
    h[0] = v;
}

impl Mirror {
    fn new() -> Self {
        Mirror {
            enc: Enc::new(),
            out: Vec::new(),
            lit1: vec![1 << 9; 256 * 256],
            lit2: vec![1 << 9; 8 * 256],
            lit_state: [0; 256],
            len1: vec![1 << 9; 128 * 128],
            len2: vec![1 << 9; 8 * 128],
            len_state: [0; 128],
            p_match: BoolProb::new(),
            p_history: BoolProb::new(),
            p_dist_short_bit: BoolProb::new(),
            p_lenpos_short_bit: BoolProb::new(),
            p_dist_short_idx: [1 << 9; 2],
            p_lenpos_short_idx: [1 << 9; 2],
            p_lenpos_long_idx: vec![1 << 9; 128],
            p_dist_idx: vec![1 << 9; 128],
            hist_short_dist: vec![1, 2],
            hist_short_len: vec![0, 1],
            hist_len: (0..128).map(|i| i + 2).collect(),
            hist_pos: vec![0; 128],
        }
    }

    fn literal_raw(&mut self, byte: u8) {
        let prev = *self.out.last().unwrap_or(&0) as usize;
        let pos_state = prev >> 5;
        let state = self.lit_state[prev];
        let p1 = &mut self.lit1[prev * 256..(prev + 1) * 256];
        let p2 = &mut self.lit2[pos_state * 256..(pos_state + 1) * 256];
        if state >= 0 {
            self.enc.tree(p1, byte as u32, 8);
            update_prob(p2, byte as u32, 8);
        } else {
            self.enc.tree(p2, byte as u32, 8);
            update_prob(p1, byte as u32, 8);
        }
        let (t1, t2) = calc_prob_sum(p1, p2, byte as u32, 8);
        if t1 > t2 {
            self.lit_state[prev] += 1;
        } else if t1 < t2 {
            self.lit_state[prev] -= 1;
        }
        self.out.push(byte);
    }

    fn literal(&mut self, byte: u8) {
        self.p_match.encode(&mut self.enc, 0);
        self.literal_raw(byte);
    }

    fn match_copy(&mut self, dist: u32, len: u32) {
        for _ in 0..len {
            let c = self.out[self.out.len() - dist as usize];
            self.out.push(c);
        }
    }

    /// Match with explicit distance (non-short-history dist path).
    fn match_dist(&mut self, dist: u32, len: u32) {
        self.p_match.encode(&mut self.enc, 1);
        self.p_history.encode(&mut self.enc, 0);
        // dist
        self.p_dist_short_bit.encode(&mut self.enc, 0);
        let (_, dt, _, de) = tables();
        let di = (0..128)
            .find(|&i| dist >= dt[i] && dist < dt[i] + (1 << de[i]))
            .unwrap();
        self.enc.tree(&mut self.p_dist_idx, di as u32, 7);
        if de[di] > 0 {
            self.enc.direct(dist - dt[di], de[di]);
        }
        mtf_add(&mut self.hist_short_dist, dist);
        self.encode_len(dist, len);
        mtf_add(&mut self.hist_len, len);
        mtf_add(&mut self.hist_pos, self.out.len() as u32);
        self.match_copy(dist, len);
    }

    /// Match reusing the front short-history distance.
    fn match_short_dist(&mut self, len: u32) {
        self.p_match.encode(&mut self.enc, 1);
        self.p_history.encode(&mut self.enc, 0);
        self.p_dist_short_bit.encode(&mut self.enc, 1);
        self.enc.tree(&mut self.p_dist_short_idx, 0, 1);
        let dist = mtf_get(&mut self.hist_short_dist, 0);
        self.encode_len(dist, len);
        mtf_add(&mut self.hist_len, len);
        mtf_add(&mut self.hist_pos, self.out.len() as u32);
        self.match_copy(dist, len);
    }

    fn encode_len(&mut self, dist: u32, len: u32) {
        let ctx = dist_context(dist);
        let (lt, _, le, _) = tables();
        let li = (0..128)
            .find(|&i| len >= lt[i] && len < lt[i] + (1 << le[i]))
            .unwrap();
        let pos_state = ctx >> 4;
        let state = self.len_state[ctx];
        let p1 = &mut self.len1[ctx * 128..(ctx + 1) * 128];
        let p2 = &mut self.len2[pos_state * 128..(pos_state + 1) * 128];
        if state >= 0 {
            self.enc.tree(p1, li as u32, 7);
            update_prob(p2, li as u32, 7);
        } else {
            self.enc.tree(p2, li as u32, 7);
            update_prob(p1, li as u32, 7);
        }
        let (t1, t2) = calc_prob_sum(p1, p2, li as u32, 7);
        if t1 > t2 {
            self.len_state[ctx] += 1;
        } else if t1 < t2 {
            self.len_state[ctx] -= 1;
        }
        if le[li] > 0 {
            self.enc.direct(len - lt[li], le[li]);
        }
    }

    /// Len/pos history reuse; `short` selects the short-index path,
    /// otherwise the long-index path with index 0 (most recent match).
    fn history_match(&mut self, short: bool) {
        self.p_match.encode(&mut self.enc, 1);
        self.p_history.encode(&mut self.enc, 1);
        let history_index = if short {
            self.p_lenpos_short_bit.encode(&mut self.enc, 1);
            self.enc.tree(&mut self.p_lenpos_short_idx, 0, 1);
            mtf_get(&mut self.hist_short_len, 0)
        } else {
            self.p_lenpos_short_bit.encode(&mut self.enc, 0);
            self.enc.tree(&mut self.p_lenpos_long_idx, 0, 7);
            mtf_add(&mut self.hist_short_len, 0);
            0
        };
        let len = mtf_get(&mut self.hist_len, history_index as usize);
        let pos = mtf_get(&mut self.hist_pos, history_index as usize);
        let dist = self.out.len() as u32 - pos;
        self.match_copy(dist, len);
    }

    fn finish(self) -> (Vec<u8>, Vec<u8>) {
        (self.enc.finish(), self.out)
    }
}

fn wrap_stream(comp_block: &[u8], uncomp_len: usize) -> Vec<u8> {
    assert_ne!(
        comp_block.len(),
        uncomp_len,
        "would be read as stored block"
    );
    let mut s = vec![b'1', 0];
    s.extend_from_slice(&(uncomp_len as u32).to_be_bytes());
    s.extend_from_slice(&(comp_block.len() as u32).to_be_bytes());
    s.extend_from_slice(&((uncomp_len ^ comp_block.len()) as u32).to_be_bytes());
    s.extend_from_slice(comp_block);
    s.extend_from_slice(&[0u8; 12]);
    s
}

#[test]
fn literals_only_roundtrip() {
    let text = b"The quick brown fox jumps over the lazy dog. 0123456789";
    let mut m = Mirror::new();
    m.literal_raw(text[0]);
    for &b in &text[1..] {
        m.literal(b);
    }
    let (comp, expected) = m.finish();
    assert_eq!(expected, text);
    let (out, _crc) = decompress_with_crc(&wrap_stream(&comp, expected.len())).unwrap();
    assert_eq!(out, expected);
}

#[test]
fn match_and_history_roundtrip() {
    let mut m = Mirror::new();
    m.literal_raw(b'a');
    for &b in b"bcabcab" {
        m.literal(b);
    }
    m.match_dist(3, 6); // abcabc
    m.history_match(true); // repeat via short len/pos history
    m.history_match(false); // repeat via long len/pos history
    for &b in b"XYZ" {
        m.literal(b);
    }
    m.match_short_dist(4); // reuse front short-history distance (3)
    let (comp, expected) = m.finish();
    let out = decompress(&wrap_stream(&comp, expected.len())).unwrap();
    assert_eq!(out, expected);
}

#[test]
fn large_distance_and_length_extra_bits() {
    // 300 distinct-ish literals, then a far match with extra-bit length.
    let mut m = Mirror::new();
    let seed: Vec<u8> = (0..300u32).map(|i| ((i * 37 + 11) % 251) as u8).collect();
    m.literal_raw(seed[0]);
    for &b in &seed[1..] {
        m.literal(b);
    }
    m.match_dist(300, 100); // dist extra bits + len extra bits
    m.match_dist(25, 50);
    for &b in b"end!" {
        m.literal(b);
    }
    let (comp, expected) = m.finish();
    assert!(comp.len() < expected.len());
    let out = decompress(&wrap_stream(&comp, expected.len())).unwrap();
    assert_eq!(out, expected);
}

#[test]
fn repetitive_text_compresses_and_roundtrips() {
    let mut m = Mirror::new();
    m.literal_raw(b'a');
    for &b in b"aaa" {
        m.literal(b);
    }
    m.match_dist(1, 500);
    let (comp, expected) = m.finish();
    assert_eq!(expected.len(), 504);
    assert!(comp.len() < 100, "comp {} bytes", comp.len());
    let out = decompress(&wrap_stream(&comp, expected.len())).unwrap();
    assert_eq!(out, expected);
}
