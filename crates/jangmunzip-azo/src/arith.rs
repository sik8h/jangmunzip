//! Arithmetic (range) decoder, ported from xunazo `XAzoArith.cpp/.h`.
//! Original: Copyright(C) 2018 Bandisoft; adapted there from Project
//! Nayuki's reference arithmetic coding (MIT License). See lib.rs for the
//! full xunazo zlib-license notice. Altered source version (Rust port).

use crate::{Error, Result};

const STATE_SIZE: u32 = 32;
const MAX_RANGE: u64 = 1 << STATE_SIZE;
const MASK: u64 = MAX_RANGE - 1;
const TOP_MASK: u64 = MAX_RANGE >> 1;
const SECOND_MASK: u64 = TOP_MASK >> 1;

/// Probability that a bit is 0, scaled by `1 << prob_bits`
/// (original `XAzoProb`).
#[derive(Clone, Copy)]
pub struct Prob(pub u32);

impl Prob {
    pub fn new(prob_bits: u32) -> Self {
        Prob(1 << (prob_bits - 1))
    }
}

/// One-bit context model with an 8-bit rolling state
/// (original `SBoolProb`: 256 states, 12 prob bits, 6 shift bits).
pub struct BoolProb {
    pub prob: [Prob; 256],
    pub state: usize,
}

impl BoolProb {
    pub const PROB_BITS: u32 = 12;
    pub const PROB_SHIFT_BITS: u32 = 6;

    pub fn new() -> Self {
        BoolProb {
            prob: [Prob::new(Self::PROB_BITS); 256],
            state: 0,
        }
    }
}

impl Default for BoolProb {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Arith<'a> {
    code: u64,
    low: u64,
    high: u64,
    buf: &'a [u8],
    /// Index of the byte currently being read, or `None` before the first.
    cur: Option<usize>,
    remain: usize,
    inbyte_remain_bit: u32,
    read_error: bool,
}

impl<'a> Arith<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        let mut a = Arith {
            code: 0,
            low: 0,
            high: MASK,
            buf,
            cur: None,
            remain: buf.len(),
            inbyte_remain_bit: 0,
            read_error: false,
        };
        for _ in 0..STATE_SIZE {
            a.code = (a.code << 1) | a.read_code_bit() as u64;
        }
        a
    }

    fn read_code_bit(&mut self) -> u32 {
        if self.inbyte_remain_bit == 0 {
            if self.remain > 0 {
                self.inbyte_remain_bit = 8;
                self.cur = Some(match self.cur {
                    None => 0,
                    Some(i) => i + 1,
                });
                self.remain -= 1;
            } else {
                // Input exhausted; the original flags an error only when
                // the code register has also drained to zero.
                if self.code == 0 {
                    self.read_error = true;
                }
                return 0;
            }
        }
        self.inbyte_remain_bit -= 1;
        let byte = self.buf[self.cur.unwrap()];
        ((byte >> self.inbyte_remain_bit) & 1) as u32
    }

    fn shift(&mut self) {
        self.code = ((self.code << 1) & MASK) | self.read_code_bit() as u64;
    }

    fn underflow(&mut self) {
        self.code =
            (self.code & TOP_MASK) | ((self.code << 1) & (MASK >> 1)) | self.read_code_bit() as u64;
    }

    fn update(&mut self) {
        while ((self.low ^ self.high) & TOP_MASK) == 0 {
            self.shift();
            self.low = (self.low << 1) & MASK;
            self.high = ((self.high << 1) & MASK) | 1;
        }
        while (self.low & !self.high & SECOND_MASK) != 0 {
            self.underflow();
            self.low = (self.low << 1) & (MASK >> 1);
            self.high = ((self.high << 1) & (MASK >> 1)) | TOP_MASK | 1;
        }
    }

    /// Fixed-probability multi-bit decoding (original `DecodeDirect`).
    pub fn decode_direct(&mut self, bits_len: u32) -> Result<u32> {
        if bits_len == 0 || bits_len >= 32 {
            return Err(Error::CorruptBlock);
        }
        let range = (self.high - self.low + 1) >> bits_len;
        if range == 0 || self.code < self.low {
            return Err(Error::CorruptBlock);
        }
        let symbol = ((self.code - self.low) / range) as u32;
        if symbol >= (1u32 << bits_len) {
            return Err(Error::CorruptBlock);
        }
        self.high = self.low + range * (symbol as u64 + 1) - 1;
        self.low += range * symbol as u64;
        self.update();
        if self.read_error {
            return Err(Error::CorruptBlock);
        }
        Ok(symbol)
    }

    fn decode_bit(&mut self, prob: &mut Prob, prob_bits: u32, prob_move_bits: u32) -> Result<u32> {
        let range = (self.high - self.low + 1) >> prob_bits;
        if range == 0 || self.code < self.low {
            return Err(Error::CorruptBlock);
        }
        let bound = (self.code - self.low) / range;
        let bit;
        if bound < prob.0 as u64 {
            self.high = self.low + range * prob.0 as u64 - 1;
            bit = 0;
            prob.0 += ((1 << prob_bits) - prob.0) >> prob_move_bits;
        } else {
            self.low += range * prob.0 as u64;
            bit = 1;
            prob.0 -= prob.0 >> prob_move_bits;
        }
        self.update();
        if self.read_error {
            return Err(Error::CorruptBlock);
        }
        Ok(bit)
    }

    /// Decode one bit with the rolling-state context model
    /// (original `DecodeBoolState`).
    pub fn decode_bool_state(&mut self, prob: &mut BoolProb) -> Result<u32> {
        let bit = self.decode_bit(
            &mut prob.prob[prob.state],
            BoolProb::PROB_BITS,
            BoolProb::PROB_SHIFT_BITS,
        )?;
        prob.state = ((prob.state << 1) & 255) + bit as usize;
        Ok(bit)
    }

    /// Decode a `bits_len`-bit symbol through a probability tree whose
    /// nodes are indexed like the original (root at 1)
    /// (original `DecodeTree`).
    pub fn decode_tree(
        &mut self,
        prob: &mut [Prob],
        bits_len: u32,
        prob_bits: u32,
        prob_move_bits: u32,
    ) -> Result<u32> {
        let mut symbol: usize = 1;
        for _ in 0..bits_len {
            let p = prob.get_mut(symbol).ok_or(Error::CorruptBlock)?;
            let bit = self.decode_bit(p, prob_bits, prob_move_bits)?;
            symbol = (symbol << 1) + bit as usize;
        }
        Ok((symbol - (1usize << bits_len)) as u32)
    }

    /// Adapt a probability tree to a known symbol without decoding
    /// (original `UpdateProb`).
    pub fn update_prob(
        prob: &mut [Prob],
        symbol: u32,
        bits_len: u32,
        prob_bits: u32,
        prob_move_bits: u32,
    ) {
        let mut node: usize = 1;
        let mut sym = symbol;
        let msb = 1u32 << (bits_len - 1);
        for _ in 0..bits_len {
            let bit = if sym & msb != 0 { 1usize } else { 0 };
            sym <<= 1;
            if let Some(p) = prob.get_mut(node) {
                if bit == 0 {
                    p.0 += ((1 << prob_bits) - p.0) >> prob_move_bits;
                } else {
                    p.0 -= p.0 >> prob_move_bits;
                }
            }
            node = (node << 1) + bit;
        }
    }

    /// Relative likelihood of `symbol` under two probability trees
    /// (original `CalcProbSum`); used to pick which tree decodes next.
    pub fn calc_prob_sum(
        prob1: &[Prob],
        prob2: &[Prob],
        symbol: u32,
        bits_len: u32,
        prob_bits: u32,
    ) -> (u32, u32) {
        let mut prev: usize = 1;
        let mut sym = symbol;
        let msb = 1u32 << (bits_len - 1);
        let max_prob = 1u32 << prob_bits;
        let (mut tot1, mut tot2) = (1u32, 1u32);
        for _ in 0..bits_len {
            let cur1 = prob1[prev].0;
            let cur2 = prob2[prev].0;
            let bit = sym & msb != 0;
            sym <<= 1;
            if (tot1 | tot2) & 0xffc0_0000 != 0 {
                tot1 >>= prob_bits;
                tot2 >>= prob_bits;
            }
            tot1 = tot1.wrapping_mul(if bit { max_prob - cur1 } else { cur1 });
            tot2 = tot2.wrapping_mul(if bit { max_prob - cur2 } else { cur2 });
            prev = (prev << 1) + bit as usize;
        }
        (tot1, tot2)
    }
}
