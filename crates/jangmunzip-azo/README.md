# jangmunzip-azo

AZO decoder (extract-only) for JangmunZip, ported to Rust from
[xunazo](https://github.com/kippler/xunazo) (zlib license,
Copyright (C) 2018 kippler@gmail.com / Bandisoft). This is an altered
source version (Rust port), not the original software. The full license
notice is in `src/lib.rs`. EggDotNet's AZO code was not used or
referenced.

No dependencies. `#![forbid(unsafe_code)]`.

## API

```rust
let out: Vec<u8> = jangmunzip_azo::decompress(&azo_bytes)?;
let (out, crc32) = jangmunzip_azo::decompress_with_crc(&azo_bytes)?;
// When the expected size is known (e.g. from an EGG entry header):
let (out, crc32) = jangmunzip_azo::decompress_limited(&azo_bytes, expected_len)?;
```

Input is a complete AZO stream: `b'1'` version byte, filter byte
(0 = none, 1 = x86 E8/E9 filter), then big-endian block headers
(uncompressed size, compressed size, check) until an all-zero header.
Blocks with equal compressed/uncompressed size are stored verbatim.

## Verification status

- Unit tests: stored blocks, x86 filter, CRC-32 vectors, table/history,
  header/truncation errors, output limit, corrupt-input no-panic fuzz.
- Round-trip tests (`tests/roundtrip.rs`): a test-only arithmetic
  encoder mirroring the decoder's probability models encodes literals,
  matches (explicit / short-history distance, extra-bit distance and
  length), and len/pos history reuse (short and long); the decoder
  reproduces the exact bytes.
- Real AZO data (`tests/egg_azo_fixtures.rs`): the AZO streams inside
  EggDotNet's `azoshort_txt.egg`, `azonumbers.egg`, and `azomulti.egg`
  fixtures decode to the expected size and CRC32, and for the three
  lorem-ipsum entries in `azomulti.egg` also to the SHA-256 values in
  EggDotNet.Tests/UnitTest1.cs. Fixtures are referenced by path from
  the sibling spike checkout, not copied into this crate.
- Upstream sample files (`samples/*.azo` in xunazo: `aaa.txt..azo`,
  `gpl.txt.azo`, `bandizip32.exe.azo`): **not yet verified** — the
  cloned upstream tree was flagged by an execution-risk check in the
  build environment, so its files were read as text only and the sample
  binaries were not loaded. Re-run sample hash/size verification once
  that is approved/cleared.
