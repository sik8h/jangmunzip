//! AZO decoder (extract-only) for JangmunZip.
//!
//! Ported to Rust from xunazo, the AZO decompression source for the EGG
//! format published at <https://github.com/kippler/xunazo>.
//! Altered source version: this is a Rust port, not the original software.
//!
//! Original copyright and license (zlib license):
//!
//! Copyright (C) 2018 kippler@gmail.com
//! Copyright(C) 2018 Bandisoft, All rights reserved.
//!
//! This software is provided 'as-is', without any express or implied
//! warranty. In no event will the authors be held liable for any damages
//! arising from the use of this software.
//!
//! Permission is granted to anyone to use this software for any purpose,
//! including commercial applications, and to alter it and redistribute it
//! freely, subject to the following restrictions:
//!
//! 1. The origin of this software must not be misrepresented; you must not
//!    claim that you wrote the original software. If you use this software
//!    in a product, an acknowledgment in the product documentation would be
//!    appreciated but is not required.
//! 2. Altered source versions must be plainly marked as such, and must not be
//!    misrepresented as being the original software.
//! 3. This notice may not be removed or altered from any source distribution.
//!
//! The arithmetic decoder in the original is adapted from Project Nayuki's
//! reference arithmetic coding (MIT License, Copyright (c) 2018 Project
//! Nayuki), as noted in the original `XAzoArith.h`.
//!
//! EggDotNet's AZO code was NOT used or referenced for this port (it carries
//! no attribution notice); the only source is xunazo above.
//!
//! Stream format (as in the original `XAzo.cpp`):
//! - main header: version byte `b'1'`, filter byte (0 = none, 1 = x86 filter)
//! - repeated blocks: big-endian u32 uncompressed size, u32 compressed
//!   size, u32 check value; all-zero header ends the stream
//! - a block whose compressed size equals its uncompressed size is stored
//!   verbatim; otherwise it is an arithmetic-coded LZ block
//! - CRC-32 (IEEE) of the decoded output is accumulated across blocks

#![forbid(unsafe_code)]

mod arith;
mod crc32;
mod dec;
mod history;
mod table;

use std::fmt;

/// Errors returned by the AZO decoder. The original C++ returns `bool`;
/// every `false` path maps to one of these variants, plus bounds checks the
/// original relied on asserts/undefined behaviour for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Input ended before a complete header or block was read.
    Truncated,
    /// Main header version byte was not `b'1'`.
    BadVersion(u8),
    /// Main header filter byte was not 0 or 1.
    BadFilter(u8),
    /// A block declared sizes that cannot be valid (e.g. compressed size
    /// beyond the remaining input, or zero compressed size for non-empty
    /// output).
    BadBlockSize,
    /// Decoded output would exceed the caller-provided limit.
    OutputTooLarge,
    /// The arithmetic-coded block is corrupt (invalid distance, length,
    /// probability state, or the input ran out mid-symbol).
    CorruptBlock,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated => write!(f, "truncated AZO stream"),
            Error::BadVersion(v) => write!(f, "unsupported AZO version byte {v:#04x}"),
            Error::BadFilter(v) => write!(f, "unsupported AZO filter byte {v}"),
            Error::BadBlockSize => write!(f, "invalid AZO block size"),
            Error::OutputTooLarge => write!(f, "AZO output exceeds limit"),
            Error::CorruptBlock => write!(f, "corrupt AZO compressed block"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Default cap on decoded output (1 GiB) when the caller does not know the
/// expected size. Callers that know it (e.g. from an EGG entry header)
/// should use [`decompress_limited`] with the exact expected size.
pub const DEFAULT_MAX_OUTPUT: usize = 1 << 30;

/// Decode a complete AZO stream, returning the output bytes.
pub fn decompress(input: &[u8]) -> Result<Vec<u8>> {
    Ok(decompress_with_crc(input)?.0)
}

/// Decode a complete AZO stream, returning the output bytes and the
/// CRC-32 (IEEE) of the output, as accumulated by the original decoder.
pub fn decompress_with_crc(input: &[u8]) -> Result<(Vec<u8>, u32)> {
    decompress_limited(input, DEFAULT_MAX_OUTPUT)
}

/// Decode a complete AZO stream, failing with [`Error::OutputTooLarge`]
/// if the decoded output would exceed `max_output` bytes.
pub fn decompress_limited(input: &[u8], max_output: usize) -> Result<(Vec<u8>, u32)> {
    let mut pos = 0usize;
    let version = *input.get(pos).ok_or(Error::Truncated)?;
    pos += 1;
    let filter = *input.get(pos).ok_or(Error::Truncated)?;
    pos += 1;
    if version != b'1' {
        return Err(Error::BadVersion(version));
    }
    if filter > 1 {
        return Err(Error::BadFilter(filter));
    }
    let x86_filter = filter == 1;

    let mut out: Vec<u8> = Vec::new();
    let mut crc: u32 = 0;

    loop {
        let uncomp = read_u32_be(input, &mut pos)? as usize;
        let comp = read_u32_be(input, &mut pos)? as usize;
        let check = read_u32_be(input, &mut pos)?;
        if uncomp == 0 && comp == 0 && check == 0 {
            break; // end-of-stream block
        }
        if comp > input.len() - pos {
            return Err(Error::Truncated);
        }
        if uncomp > max_output.saturating_sub(out.len()) {
            return Err(Error::OutputTooLarge);
        }
        // The decode buffer below is sized from the claimed block size
        // before any byte is validated, so a tiny corrupt block claiming
        // gigabytes would force that allocation (fuzz OOM 2026-12-21).
        // Cap claimed expansion at 1000x the compressed block, with a
        // 1 MiB floor so small highly-compressible blocks still pass.
        if uncomp > 1024 * 1024 && uncomp > comp.saturating_mul(1000) {
            return Err(Error::OutputTooLarge);
        }
        let block = &input[pos..pos + comp];
        pos += comp;

        let start = out.len();
        if comp == uncomp {
            out.extend_from_slice(block);
        } else {
            if comp == 0 || uncomp == 0 {
                return Err(Error::BadBlockSize);
            }
            out.resize(start + uncomp, 0);
            dec::decode_block(block, &mut out[start..])?;
        }
        if x86_filter {
            x86_filter_decode(&mut out[start..]);
        }
        crc = crc32::crc32(crc, &out[start..]);
    }

    Ok((out, crc))
}

fn read_u32_be(input: &[u8], pos: &mut usize) -> Result<u32> {
    let bytes = input.get(*pos..*pos + 4).ok_or(Error::Truncated)?;
    *pos += 4;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// x86 filter (E8/E9 relative-address fixup), ported from
/// `XAzo::Azox86FilterDecoder`. Applied per block, as in the original.
fn x86_filter_decode(buf: &mut [u8]) {
    if buf.len() < 5 {
        return;
    }
    let mut i = 0usize;
    while i < buf.len() - 4 {
        if buf[i] == 0xe8 || buf[i] == 0xe9 {
            if buf[i + 4] == 0 || buf[i + 4] == 0xff {
                let val = u32::from_le_bytes([buf[i + 1], buf[i + 2], buf[i + 3], buf[i + 4]])
                    .wrapping_sub(i as u32);
                let val = if val & 0xff00_0000 != 0xff00_0000 {
                    val & 0x00ff_ffff
                } else {
                    val
                };
                buf[i + 1..i + 5].copy_from_slice(&val.to_le_bytes());
            }
            i += 4;
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored_stream(filter: u8, data: &[u8]) -> Vec<u8> {
        let mut s = vec![b'1', filter];
        s.extend_from_slice(&(data.len() as u32).to_be_bytes());
        s.extend_from_slice(&(data.len() as u32).to_be_bytes());
        s.extend_from_slice(&0u32.to_be_bytes());
        s.extend_from_slice(data);
        s.extend_from_slice(&[0u8; 12]);
        s
    }

    #[test]
    fn stored_block_roundtrip() {
        let (out, crc) = decompress_with_crc(&stored_stream(0, b"hello azo")).unwrap();
        assert_eq!(out, b"hello azo");
        assert_eq!(crc, crc32::crc32(0, b"hello azo"));
    }

    #[test]
    fn empty_stream() {
        let mut s = vec![b'1', 0];
        s.extend_from_slice(&[0u8; 12]);
        assert_eq!(decompress(&s).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn x86_filter_stored_block() {
        // E8 <absolute-ish address> with top byte 0x00 at offset 0:
        // val = 0x00000105 - 0 = 0x105, top byte cleared already.
        let data = [0xe8, 0x05, 0x01, 0x00, 0x00, 0x90];
        let out = decompress(&stored_stream(1, &data)).unwrap();
        assert_eq!(out, data);
        // At offset 2 the address is reduced by 2.
        let data2 = [0x90, 0x90, 0xe9, 0x05, 0x01, 0x00, 0x00];
        let out2 = decompress(&stored_stream(1, &data2)).unwrap();
        assert_eq!(out2, [0x90, 0x90, 0xe9, 0x03, 0x01, 0x00, 0x00]);
    }

    #[test]
    fn bad_headers_and_truncation() {
        assert_eq!(decompress(&[]), Err(Error::Truncated));
        assert_eq!(decompress(&[b'2', 0]), Err(Error::BadVersion(b'2')));
        assert_eq!(decompress(&[b'1', 7]), Err(Error::BadFilter(7)));
        assert_eq!(decompress(&[b'1', 0, 0, 0]), Err(Error::Truncated));
        // Block claims more compressed data than remains.
        let mut s = vec![b'1', 0];
        s.extend_from_slice(&10u32.to_be_bytes());
        s.extend_from_slice(&10u32.to_be_bytes());
        s.extend_from_slice(&0u32.to_be_bytes());
        s.extend_from_slice(b"short");
        assert_eq!(decompress(&s), Err(Error::Truncated));
    }

    #[test]
    fn output_limit_enforced() {
        let s = stored_stream(0, b"0123456789");
        assert_eq!(decompress_limited(&s, 5), Err(Error::OutputTooLarge));
        assert!(decompress_limited(&s, 10).is_ok());
    }

    #[test]
    fn claimed_block_expansion_capped_before_allocation() {
        // Fuzz OOM 2026-12-21: a block claiming 256 MiB from 1 compressed
        // byte must be rejected from the header, not after resizing the
        // output buffer to the claimed size.
        let mut s = vec![b'1', 0];
        s.extend_from_slice(&(256u32 * 1024 * 1024).to_be_bytes());
        s.extend_from_slice(&1u32.to_be_bytes());
        s.extend_from_slice(&0u32.to_be_bytes());
        s.push(0);
        assert_eq!(
            decompress_limited(&s, usize::MAX),
            Err(Error::OutputTooLarge)
        );
    }

    #[test]
    fn corrupt_inputs_do_not_panic() {
        // Deterministic pseudo-random blocks with plausible headers.
        let mut state: u32 = 0x1234_5678;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        for _ in 0..200 {
            let comp = (next() % 64) as usize;
            let uncomp = (next() % 256) as usize;
            let mut s = vec![b'1', (next() % 2) as u8];
            s.extend_from_slice(&(uncomp as u32).to_be_bytes());
            s.extend_from_slice(&(comp as u32).to_be_bytes());
            s.extend_from_slice(&next().to_be_bytes());
            for _ in 0..comp {
                s.push(next() as u8);
            }
            s.extend_from_slice(&[0u8; 12]);
            let _ = decompress_limited(&s, 4096); // must not panic or hang
        }
    }
}
