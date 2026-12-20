//! Real-data verification: decode the AZO streams inside the EggDotNet
//! test fixtures (MIT, Copyright (c) 2026 Andrew Kolman (akolman),
//! https://github.com/akolman/EggDotNet) with this crate's decoder.
//!
//! Fixtures are referenced by path, not copied or embedded: the three
//! files total ~1.27 MB, so embedding would bloat this crate and
//! redistribute fixture binaries for zero benefit in this workspace.
//! The test therefore only runs where the sibling jangmunzip-alz-egg fixtures exist
//! and panics with a clear message otherwise (no silent skip).
//!
//! Entry metadata (name/method/sizes/CRC) comes from the rust-port EGG
//! parser (`jangmunzip-alz-egg`, dev-dependency). That parser does not
//! expose raw block bytes, so the AZO stream is located by scanning for
//! EGG block headers and requiring an exact match with the parser's
//! method/compressed-size/CRC for each entry, in entry order.
//!
//! Expected size/CRC32/SHA-256 for the lorem-ipsum entries are from
//! EggDotNet.Tests/UnitTest1.cs `TestFileInfos` (MIT). Note its CRC
//! hex strings are compared against `BitConverter.GetBytes(entry.Crc32)`
//! (little-endian), so the numeric CRC32 is the byte-reverse of the
//! hex string in that table. `azoshort_txt.egg` / `azonumbers.egg`
//! entries are not in `TestFileInfos`; for them UnitTest1.cs only
//! asserts `ChecksumValid()`, so size + archive CRC32 are checked and
//! no SHA-256 expectation exists.

use jangmunzip_alz_egg::{Archive, Entry, Method};
use jangmunzip_azo::decompress_limited;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// EGG block header magic 0x02B50C13, little-endian on disk, followed by
/// an 18-byte header: method i16, uncompressed i32, compressed i32,
/// CRC32 u32, 4 unknown bytes. Block data follows immediately.
const BLOCK_MAGIC_LE: [u8; 4] = [0x13, 0x0C, 0xB5, 0x02];
const BLOCK_HEADER_LEN: usize = 4 + 18;

fn fixture(name: &str) -> Vec<u8> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let downloaded = manifest
        .join("../jangmunzip-alz-egg/tests/fixtures")
        .join(name);
    if let Ok(data) = std::fs::read(&downloaded) {
        return data;
    }
    let b64 = manifest
        .join("../../fixtures/small")
        .join(format!("{name}.b64"));
    if let Ok(text) = std::fs::read_to_string(&b64) {
        return base64_decode(&text);
    }
    panic!(
        "fixture {name} not found. Run fixtures/fetch-fixtures.sh \
         (or fetch-fixtures.ps1 on Windows) from the repository root first."
    );
}

fn base64_decode(text: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &c in text.as_bytes() {
        if c == b'=' {
            break;
        }
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// Expected (uncompressed size, numeric CRC32, SHA-256 hex) from
/// UnitTest1.cs TestFileInfos, keyed by the fixture entry name
/// (azomulti.egg stores them with `.sys` names).
fn expected(entry_name: &str) -> Option<(u64, u32, &'static str)> {
    Some(match entry_name {
        // lorem_ipsum_short.txt: 525, "3AAE00F7", ACFE59AF...
        "lorem_ipsum_short_txt.sys" => (
            525,
            0xF700_AE3A,
            "ACFE59AFCFFCBE68A4DEE454D11F5BF78DFDEE32C77A03C1A50CF384418FE38F",
        ),
        // lorem_ipsum_medium.txt: 3_950, "AE4BAE1D", 5DEA92AB...
        "lorem_ipsum_medium_txt.sys" => (
            3_950,
            0x1DAE_4BAE,
            "5DEA92AB15A3A73AF46B0AFBF793C109B576E35C62CE9DB703E7F4088F2E8A07",
        ),
        // lorem_ipsum_long.tif: 1_195_080, "90D70968", 162D8B99...
        "lorem_ipsum_long_tif.sys" => (
            1_195_080,
            0x6809_D790,
            "162D8B99FD7E695BD3E8C790493C93B649A76996F4E129C818A366614977EC67",
        ),
        _ => return None,
    })
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

/// Locate the raw AZO stream for `entry` at or after `scan_from`,
/// requiring the block header to match the parser's metadata exactly.
/// Returns (stream, offset just past the block data).
fn azo_stream<'a>(data: &'a [u8], scan_from: usize, entry: &Entry) -> (&'a [u8], usize) {
    let mut pos = scan_from;
    while pos + BLOCK_HEADER_LEN <= data.len() {
        if data[pos..pos + 4] == BLOCK_MAGIC_LE {
            let h = &data[pos + 4..pos + BLOCK_HEADER_LEN];
            let method = (i16::from_le_bytes(h[0..2].try_into().unwrap()) & 0xFF) as u8;
            let compressed = i32::from_le_bytes(h[6..10].try_into().unwrap());
            let crc = u32::from_le_bytes(h[10..14].try_into().unwrap());
            if method == 3
                && compressed >= 0
                && compressed as u64 == entry.compressed_size
                && crc == entry.crc32
            {
                let start = pos + BLOCK_HEADER_LEN;
                let end = start + compressed as usize;
                assert!(end <= data.len(), "{}: block overruns file", entry.name);
                return (&data[start..end], end);
            }
        }
        pos += 1;
    }
    panic!(
        "{}: no AZO block header matching parser metadata (comp={}, crc={:08X})",
        entry.name, entry.compressed_size, entry.crc32
    );
}

fn check_fixture(name: &str, want_entries: usize) {
    let data = fixture(name);
    let arc = Archive::parse_egg(&[&data]).unwrap_or_else(|e| panic!("parse {name}: {e}"));
    assert!(
        !arc.is_solid && !arc.is_split,
        "{name}: solid/split unexpected"
    );
    assert_eq!(arc.entries.len(), want_entries, "{name}: entry count");

    let mut scan_from = 0usize;
    for entry in &arc.entries {
        assert_eq!(entry.method, Method::Azo, "{name}/{}: method", entry.name);
        assert!(
            entry.encryption.is_none(),
            "{name}/{}: encrypted",
            entry.name
        );

        let (raw, next) = azo_stream(&data, scan_from, entry);
        scan_from = next;
        assert_eq!(raw.len() as u64, entry.compressed_size, "{}", entry.name);
        assert_eq!(raw.first(), Some(&b'1'), "{}: AZO version byte", entry.name);

        let (out, crc) = decompress_limited(raw, entry.uncompressed_size as usize)
            .unwrap_or_else(|e| panic!("{name}/{}: AZO decode: {e}", entry.name));
        assert_eq!(
            out.len() as u64,
            entry.uncompressed_size,
            "{name}/{}: size",
            entry.name
        );
        assert_eq!(crc, entry.crc32, "{name}/{}: crc32 vs archive", entry.name);

        if let Some((size, want_crc, want_sha)) = expected(&entry.name) {
            assert_eq!(
                out.len() as u64,
                size,
                "{name}/{}: expected size",
                entry.name
            );
            assert_eq!(crc, want_crc, "{name}/{}: expected crc32", entry.name);
            assert_eq!(
                sha256_hex(&out),
                want_sha,
                "{name}/{}: expected sha256",
                entry.name
            );
        }
    }
}

#[test]
fn azoshort_txt_egg() {
    check_fixture("azoshort_txt.egg", 1);
}

#[test]
fn azonumbers_egg() {
    check_fixture("azonumbers.egg", 1);
}

#[test]
fn azomulti_egg() {
    check_fixture("azomulti.egg", 3);
}
