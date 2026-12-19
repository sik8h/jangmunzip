# JangmunZip (장문집)

No ads, lightweight. A Windows archive manager that opens the archive
formats commonly received in Korea.

[한국어](README.md)

> Under development. No release yet.

## Principles

- No ads, no account, no tracking, no network calls
- Free for business and institutional use as well
- Single portable EXE, target 10 MB or less
- Fully open source

## Supported formats

| Format | Create | Extract | Notes |
|---|---|---|---|
| ZIP | Yes | Yes | Fast / normal / maximum |
| 7Z | Yes | Yes | LZMA2, fast / normal / maximum |
| ALZ | - | Yes | Extract only |
| EGG | - | Yes | store/deflate/bzip2/LZMA/AZO, split and solid archives, ZipCrypto/AES/LEA encryption |
| RAR | - | Yes | Extract only |
| TAR·GZ·BZ2·XZ·ZST | - | Yes | |
| ISO | - | Yes | Read only |

Creating ALZ, EGG, or RAR archives is intentionally not supported.

## Features

- Automatic recovery of broken Korean filenames (CP949 / UTF-8 / macOS decomposed Hangul)
- Drag and drop, context menu "Compress / Extract smartly", preview and selective extraction
- Path-traversal blocking, zip-bomb warnings, overwrite confirmation
- Light/dark UI

## Current status (measured 2026-12-19)

- 113 tests passing (ZIP/7Z round-trip hashes, all ALZ/EGG methods and encryption, other formats, shell rules)
- Executable size 10.25 MB (measured on Linux, size patches applied). Windows EXE size to be measured in CI
- Windows EXE size, Korean IME, and real-screen checks pending CI / real hardware

## Build

```sh
# Fetch ALZ/EGG test fixtures (once, about 24 MB, hash-verified)
bash fixtures/fetch-fixtures.sh        # Windows: fixtures/fetch-fixtures.ps1

cargo test --locked
cargo build --release --locked
```

Fixtures are test files from EggDotNet (MIT), fetched from a pinned commit
and verified with SHA-256. Small fixtures are included as base64 text in
`fixtures/small/`.

## License

JangmunZip's own source code is licensed under the MIT License.
Third-party components are under their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

This application uses Slint. [Made with Slint](https://slint.dev)
