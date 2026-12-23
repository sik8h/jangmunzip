# JangmunZip (장문집)

No ads, lightweight. A Windows archive manager that opens the archive
formats commonly received in Korea.

[한국어](README.md)

> **v0.1.3 released (2026-12-21).** Download: [GitHub Releases](https://github.com/sik8h/jangmunzip/releases/tag/v0.1.3) — `jangmunzip.exe`, about 8.2 MiB, single portable file. winget registration in progress.

[<img src="docs/made-with-slint.png" alt="Made with Slint" width="160">](https://slint.dev)

![JangmunZip main window](docs/screenshots/main.png)

## Principles

- No ads, no account, no tracking, no network calls
- Free for business and institutional use as well
- Single portable EXE (v0.1.3, about 8.2 MiB)
- Fully open source

## Supported formats

| Format | Create | Extract | Notes |
|---|---|---|---|
| ZIP | Yes | Yes | Fast / normal / maximum, AES-128/192/256 encrypted extraction |
| 7Z | Yes | Yes | LZMA2, fast / normal / maximum, header-encrypted (filename-hidden) extraction |
| ALZ | - | Yes | Extract only |
| EGG | - | Yes | store/deflate/bzip2/LZMA/AZO, split and solid archives, ZipCrypto/AES/LEA encryption |
| RAR | - | Yes | Extract only |
| TAR·GZ·BZ2·XZ·ZST | - | Yes | |
| ISO | - | Yes | Read only |

Creating ALZ, EGG, or RAR archives is intentionally not supported.

## Features

![Compression settings](docs/screenshots/compress.png)
![Archive contents preview](docs/screenshots/preview.png)

- Automatic recovery of broken Korean filenames (CP949 / UTF-8 / macOS decomposed Hangul)
- Split archives: ZIP and 7Z in 100 MB / 1 GB parts, volumes reassembled automatically from `.001`
- Password-protected creation: 7Z AES-256 (with password confirmation; creating password-protected ZIP archives and header-encrypted 7Z archives is not supported)
- Encrypted extraction: ZIP AES-128/192/256 and header-encrypted 7Z (filenames hidden) supported — enter the password to list, selectively extract, or extract smartly
- Drag and drop, context menu "Compress / Extract smartly", preview and selective extraction
- Integrity test: "무결성 검사" (Test integrity) button on the contents screen, or `--test <file>` on the command line — every entry is actually decoded into a temporary folder, verified, and deleted, leaving nothing in your folders (password-protected archives are tested after entering the password)
- Path-traversal blocking, zip-bomb warnings
- Overwrite confirmation: when a file already exists, choose cancel (default), skip, or overwrite
- Light/dark UI

## Current status (measured 2026-12-20)

- v0.1.3 released: [download](https://github.com/sik8h/jangmunzip/releases/tag/v0.1.3) (`jangmunzip.exe`, about 8.2 MiB)
- 174 tests passing (ZIP/7Z round-trip hashes, all ALZ/EGG methods and encryption, other formats, shell rules)
- winget registration PR submitted, awaiting review
- Korean IME and real-screen checks pending real Windows hardware

## Updating

JangmunZip itself makes no network calls and has no auto-update. Download new versions from [GitHub Releases](https://github.com/sik8h/jangmunzip/releases) and replace the existing `jangmunzip.exe`.

Once the winget registration PR is merged, you will be able to update with the command below. **It is not merged yet, so this does not work yet.**

```powershell
winget upgrade --id Jangmunin.JangmunZip
```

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
