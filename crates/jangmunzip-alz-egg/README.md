# jangmunzip-alz-egg (stages 1-3)

ALZ/EGG extraction-only Rust crate for JangmunZip. It cannot create
ALZ/EGG archives.

- Supported: ALZ store/deflate; EGG store/deflate/bzip2/LZMA/AZO, split
  volumes, solid blocks, locale codepage filenames (CP949/Shift-JIS/...),
  ZipCrypto, AES-128/256 and LEA-128/256 entry decryption via
  `extract_with_password` / `extract_all_with_password`
  (no password: `Error::PasswordRequired`; bad password:
  `Error::WrongPassword`). AZO decoding uses the `jangmunzip-azo` crate
  (ported from xunazo, zlib license; EggDotNet's unattributed AZO code
  was not used), with output capped at the entry's declared size.
- Parsed but refused with `Error::Unsupported`: solid + encryption,
  encrypted filenames.
- LEA parameters (salt/PV sizes, PBKDF2-HMAC-SHA1 1000 iterations,
  big-endian CTR counter from 0, HMAC-SHA1 truncated to 10 bytes) were
  confirmed from the EggDotNet provider structure and its fixtures;
  EggDotNet's LEA code itself is not copied (no attribution there).
  The block cipher is the own clean-room `jangmunzip-lea` crate.
- Extraction verifies uncompressed size and CRC32 when present, and
  caps decoder output at the declared size + 1 byte.

## Attribution

Format layout (magic values, header field order/sizes) follows the
EggDotNet reference implementation:
https://github.com/akolman/EggDotNet
(commit 78b64f54026a8687dac1cdd4c86eb5fe5abf04ae),
MIT License, Copyright (c) 2026 Andrew Kolman (akolman).
This crate is an original Rust re-implementation; no EggDotNet source
code is copied verbatim. Test fixtures are the EggDotNet repository
test archives (MIT) in `../EggDotNet/src/EggDotNet.Tests/test_files/`.
No ESTsoft module/specification file is used.

## Dependencies (licenses)

| Crate | Use | License |
|---|---|---|
| flate2 | raw deflate | MIT OR Apache-2.0 |
| bzip2 (+libbz2-rs-sys, pure-Rust bzip2 port) | bzip2 | MIT OR Apache-2.0 (libbz2-rs-sys: bzip2-1.0.6, BSD-style) |
| lzma-rust2 | LZMA1 decode (decoder features only) | Apache-2.0 |
| encoding_rs | CP949/Shift-JIS/... filename decode | (MIT OR Apache-2.0) AND BSD-3-Clause |
| aes | AES-128/256 block cipher (WinZip AES CTR) | MIT OR Apache-2.0 |
| sha1 | SHA-1 for PBKDF2/HMAC | MIT OR Apache-2.0 |
| hmac | HMAC-SHA1 authentication | MIT OR Apache-2.0 |
| pbkdf2 | PBKDF2-HMAC-SHA1 key derivation | MIT OR Apache-2.0 |
| sha2 (dev only) | test SHA-256 checks | MIT OR Apache-2.0 |
| jangmunzip-lea (path) | LEA block cipher, clean-room | MIT |
| jangmunzip-azo (path) | AZO decoder, ported from xunazo | MIT crate; original xunazo zlib |

This crate itself is MIT.
