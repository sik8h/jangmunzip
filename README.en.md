# JangmunZip (장문집)

A lightweight, ad-free archive manager for Windows that opens the archive
formats commonly received in Korea, including ALZ and EGG.

[한국어](README.md)

> Under development. No release yet.

## Principles

- No ads, no account, no tracking, no network calls
- Free for personal, business, and institutional use
- Single portable EXE, target under 10 MB (prototype measured 9.36 MB on Linux)
- Fully open source

## Planned features (v1)

- Create: ZIP, 7Z (fast / normal / maximum, split archives)
- Extract: ZIP, 7Z, RAR, TAR, GZ, XZ, ISO, ALZ, EGG
- Automatic Korean filename recovery (CP949 / UTF-8 / macOS NFD)
- Drag and drop, Explorer context menu, preview and selective extraction
- Path-traversal blocking, zip-bomb warnings, overwrite confirmation

Creating ALZ, EGG, or RAR archives is intentionally not supported.
Those formats are extract-only.

## Build

```sh
cargo test --locked
cargo build --release --locked
```

## License

JangmunZip's own source code is licensed under the MIT License.
Third-party components are under their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

This application uses Slint. [Made with Slint](https://slint.dev)
