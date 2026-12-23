//! AZO block bitstream decoder, ported from xunazo `XAzoDec.cpp/.h`.
//! Original: Copyright(C) 2018 Bandisoft. See lib.rs for the full xunazo
//! zlib-license notice. Altered source version (Rust port).

use crate::arith::{Arith, BoolProb, Prob};
use crate::history::History;
use crate::table::{Table, MIN_DIST, MIN_LEN};
use crate::{Error, Result};

const PROB_BITS: u32 = 10;
const PROB_MOVE_BITS: u32 = 4;

/// Literal model (original `XLiteralProb`): a full probability tree per
/// previous byte, plus a coarse tree per previous-byte top-3-bits, with a
/// per-context selector state choosing which tree decodes.
struct LiteralProb {
    prob1: Vec<Prob>, // [256 prev][256 node]
    prob2: Vec<Prob>, // [8 prev>>5][256 node]
    state: [i32; 256],
}

impl LiteralProb {
    fn new() -> Self {
        LiteralProb {
            prob1: vec![Prob::new(PROB_BITS); 256 * 256],
            prob2: vec![Prob::new(PROB_BITS); 8 * 256],
            state: [0; 256],
        }
    }
}

/// Length-index model (original `XLenProb`), same dual-tree scheme with
/// the distance index as context.
struct LenProb {
    prob1: Vec<Prob>, // [128 dist_index][128 node]
    prob2: Vec<Prob>, // [8 dist_index>>4][128 node]
    state: [i32; 128],
}

impl LenProb {
    fn new() -> Self {
        LenProb {
            prob1: vec![Prob::new(PROB_BITS); 128 * 128],
            prob2: vec![Prob::new(PROB_BITS); 8 * 128],
            state: [0; 128],
        }
    }
}

struct Decoder<'a> {
    arith: Arith<'a>,
    out: &'a mut Vec<u8>,
    /// Where this block starts in `out`; distances never reach before it.
    base: usize,
    /// Decoded size the block header declared.
    size: usize,
    write_pos: usize,
    literal: LiteralProb,
    prob_len: LenProb,
    prob_match: BoolProb,
    prob_history: BoolProb,
    prob_dist_short_history_bit: BoolProb,
    prob_len_pos_short_history_bit: BoolProb,
    prob_dist_short_history_index: [Prob; 2],
    prob_len_pos_short_history_index: [Prob; 2],
    prob_len_pos_long_history_index: Vec<Prob>, // 128
    prob_dist_index: Vec<Prob>,                 // 128
    history_short_dist: History,
    history_short_len: History,
    history_len: History,
    history_pos: History,
    table: Table,
}

/// Output reserved up front per block. Beyond this the buffer grows only
/// as bytes really decode, so a corrupt block that declares gigabytes
/// fails after little memory instead of allocating the declared size.
const MAX_INITIAL_RESERVE: usize = 1024 * 1024;

/// Decode one arithmetic-coded block, appending exactly `size` bytes (from
/// the block header) to `out`. On error `out` may hold a partial block.
/// Original: `XAzoDec::Init` + `Decode`.
pub fn decode_block(input: &[u8], out: &mut Vec<u8>, size: usize) -> Result<()> {
    let base = out.len();
    out.reserve(size.min(MAX_INITIAL_RESERVE));
    let mut history_short_dist = History::new(2);
    let mut history_short_len = History::new(2);
    let mut history_len = History::new(128);
    let mut history_pos = History::new(128);
    for i in 0..2 {
        history_short_dist.data[i] = i as u32 + MIN_DIST;
        history_short_len.data[i] = i as u32;
    }
    for i in 0..128 {
        history_len.data[i] = i as u32 + MIN_LEN;
        history_pos.data[i] = 0;
    }
    let mut dec = Decoder {
        arith: Arith::new(input),
        out,
        base,
        size,
        write_pos: 0,
        literal: LiteralProb::new(),
        prob_len: LenProb::new(),
        prob_match: BoolProb::new(),
        prob_history: BoolProb::new(),
        prob_dist_short_history_bit: BoolProb::new(),
        prob_len_pos_short_history_bit: BoolProb::new(),
        prob_dist_short_history_index: [Prob::new(PROB_BITS); 2],
        prob_len_pos_short_history_index: [Prob::new(PROB_BITS); 2],
        prob_len_pos_long_history_index: vec![Prob::new(PROB_BITS); 128],
        prob_dist_index: vec![Prob::new(PROB_BITS); 128],
        history_short_dist,
        history_short_len,
        history_len,
        history_pos,
        table: Table::new(),
    };
    dec.decode()
}

impl Decoder<'_> {
    fn is_eos(&self) -> bool {
        self.write_pos >= self.size
    }

    fn decode(&mut self) -> Result<()> {
        // First symbol is always a literal.
        self.decode_literal()?;
        while !self.is_eos() {
            let bit0 = self.arith.decode_bool_state(&mut self.prob_match)?;
            if bit0 == 0 {
                self.decode_literal()?;
            } else {
                let bit1 = self.arith.decode_bool_state(&mut self.prob_history)?;
                if bit1 == 1 {
                    self.decode_len_pos_history()?;
                } else {
                    self.decode_match()?;
                }
            }
        }
        Ok(())
    }

    /// Byte `distance` positions before the last written byte
    /// (original `Peek`); the dictionary does not wrap.
    fn peek(&self, distance: usize) -> Result<u8> {
        if self.write_pos > distance {
            Ok(self.out[self.base + self.write_pos - distance - 1])
        } else if self.write_pos == 0 && distance == 0 {
            Ok(0)
        } else {
            Err(Error::CorruptBlock)
        }
    }

    fn write(&mut self, c: u8) -> Result<()> {
        if self.write_pos >= self.size {
            return Err(Error::CorruptBlock);
        }
        self.out.push(c);
        self.write_pos += 1;
        Ok(())
    }

    fn decode_literal(&mut self) -> Result<()> {
        let prev = self.peek(0)? as usize;
        let pos_state = prev >> 5;
        let state = self.literal.state[prev];
        let symbol;
        {
            let prob1 = &mut self.literal.prob1[prev * 256..(prev + 1) * 256];
            let prob2 = &mut self.literal.prob2[pos_state * 256..(pos_state + 1) * 256];
            if state >= 0 {
                symbol = self
                    .arith
                    .decode_tree(prob1, 8, PROB_BITS, PROB_MOVE_BITS)?;
                Arith::update_prob(prob2, symbol, 8, PROB_BITS, PROB_MOVE_BITS);
            } else {
                symbol = self
                    .arith
                    .decode_tree(prob2, 8, PROB_BITS, PROB_MOVE_BITS)?;
                Arith::update_prob(prob1, symbol, 8, PROB_BITS, PROB_MOVE_BITS);
            }
            let (tot1, tot2) = Arith::calc_prob_sum(prob1, prob2, symbol, 8, PROB_BITS);
            if tot1 > tot2 {
                self.literal.state[prev] += 1;
            } else if tot1 < tot2 {
                self.literal.state[prev] -= 1;
            }
        }
        self.write(symbol as u8)
    }

    fn copy_match(&mut self, dist: u32, len: u32) -> Result<()> {
        if dist == 0 || dist as usize > self.write_pos {
            return Err(Error::CorruptBlock);
        }
        for _ in 0..len {
            let c = self.peek((dist - 1) as usize)?;
            self.write(c)?;
        }
        Ok(())
    }

    fn decode_match(&mut self) -> Result<()> {
        let dist = self.decode_dist()?;
        let len = self.decode_len(dist)?;
        self.history_len.add_recent(len);
        self.history_pos.add_recent(self.write_pos as u32);
        self.copy_match(dist, len)
    }

    fn decode_dist(&mut self) -> Result<u32> {
        let short_bit = self
            .arith
            .decode_bool_state(&mut self.prob_dist_short_history_bit)?;
        if short_bit != 0 {
            let index = self.arith.decode_tree(
                &mut self.prob_dist_short_history_index,
                1,
                PROB_BITS,
                PROB_MOVE_BITS,
            )?;
            Ok(self.history_short_dist.get_and_update(index as usize))
        } else {
            let dist_index =
                self.arith
                    .decode_tree(&mut self.prob_dist_index, 7, PROB_BITS, PROB_MOVE_BITS)?;
            let (mut dist, extra_bits) = self.table.dist_index_to_dist(dist_index);
            if extra_bits > 0 {
                dist += self.arith.decode_direct(extra_bits)?;
            }
            self.history_short_dist.add_recent(dist);
            Ok(dist)
        }
    }

    fn decode_len(&mut self, dist: u32) -> Result<u32> {
        let dist_index = self.table.dist_index(dist).ok_or(Error::CorruptBlock)?;
        let len_index = self.decode_len_index(dist_index)?;
        let (mut len, extra_bits) = self.table.len_index_to_len(len_index);
        if extra_bits > 0 {
            len += self.arith.decode_direct(extra_bits)?;
        }
        Ok(len)
    }

    fn decode_len_index(&mut self, dist_index: u32) -> Result<u32> {
        let ctx = dist_index as usize;
        let pos_state = ctx >> 4;
        let state = self.prob_len.state[ctx];
        let len_index;
        {
            let prob1 = &mut self.prob_len.prob1[ctx * 128..(ctx + 1) * 128];
            let prob2 = &mut self.prob_len.prob2[pos_state * 128..(pos_state + 1) * 128];
            if state >= 0 {
                len_index = self
                    .arith
                    .decode_tree(prob1, 7, PROB_BITS, PROB_MOVE_BITS)?;
                Arith::update_prob(prob2, len_index, 7, PROB_BITS, PROB_MOVE_BITS);
            } else {
                len_index = self
                    .arith
                    .decode_tree(prob2, 7, PROB_BITS, PROB_MOVE_BITS)?;
                Arith::update_prob(prob1, len_index, 7, PROB_BITS, PROB_MOVE_BITS);
            }
            let (tot1, tot2) = Arith::calc_prob_sum(prob1, prob2, len_index, 7, PROB_BITS);
            if tot1 > tot2 {
                self.prob_len.state[ctx] += 1;
            } else if tot1 < tot2 {
                self.prob_len.state[ctx] -= 1;
            }
        }
        Ok(len_index)
    }

    fn decode_len_pos_history(&mut self) -> Result<()> {
        let short_bit = self
            .arith
            .decode_bool_state(&mut self.prob_len_pos_short_history_bit)?;
        let history_index = if short_bit != 0 {
            let len_short_index = self.arith.decode_tree(
                &mut self.prob_len_pos_short_history_index,
                1,
                PROB_BITS,
                PROB_MOVE_BITS,
            )?;
            self.history_short_len
                .get_and_update(len_short_index as usize)
        } else {
            let index = self.arith.decode_tree(
                &mut self.prob_len_pos_long_history_index,
                7,
                PROB_BITS,
                PROB_MOVE_BITS,
            )?;
            self.history_short_len.add_recent(index);
            index
        };
        if history_index >= 128 {
            return Err(Error::CorruptBlock);
        }
        let len = self.history_len.get_and_update(history_index as usize);
        let pos = self.history_pos.get_and_update(history_index as usize);
        let dist = (self.write_pos as u32)
            .checked_sub(pos)
            .ok_or(Error::CorruptBlock)?;
        self.copy_match(dist, len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_block_does_not_allocate_the_declared_size() {
        // 64 KiB of junk decodes for a while and then breaks, while the
        // header declares 60 MiB (inside the 1000x expansion cap).
        let declared = 60 * 1024 * 1024;
        for fill in [0xFFu8, 0xA5, 0x5A] {
            let mut out = Vec::new();
            let result = decode_block(&[fill; 64 * 1024], &mut out, declared);
            assert!(result.is_err(), "fill {fill:#04x}");
            assert!(
                out.capacity() < declared / 2,
                "fill {fill:#04x}: capacity {}",
                out.capacity()
            );
        }
    }
}
