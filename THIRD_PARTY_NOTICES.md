# Third-Party Notices

JangmunZip's own source code is licensed under the MIT License (see LICENSE).
The distributed application includes third-party components listed below,
each under its own license.

## Slint

This application uses Slint under the Slint Royalty-free Desktop, Mobile,
and Web Applications License 2.0.
https://github.com/slint-ui/slint

Two Slint crates are vendored with size patches (unused image/SVG/path
features removed) under `vendor/`: `i-slint-backend-winit` 1.19.1 and
`i-slint-renderer-software` 1.19.1, Copyright (c) SixtyFPS GmbH /
Slint Developers <info@slint.dev>, licensed GPL-3.0-only OR
LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0
(we use the Royalty-free option). Full license texts ship in each
vendored crate's `LICENSES/` directory; see `vendor/README.md`.

## sevenz-rust2

Licensed under the Apache License, Version 2.0.
https://github.com/hasenbanck/sevenz-rust2

## zip

MIT License. Copyright (c) Mathijs van de Nes and contributors.
https://github.com/zip-rs/zip2

## EggDotNet (ported code, planned)

Portions of the ALZ/EGG decoder are ported from EggDotNet.
MIT License. Copyright (c) Andrew Kolman.
https://github.com/akolman/EggDotNet

## xunazo (AZO decoder reference, planned)

The AZO decoder is ported from xunazo under the zlib license.
Copyright (c) 2018 kippler / Bandisoft.
https://github.com/kippler/xunazo

## rars

Licensed under the Apache License, Version 2.0. Used extract-only;
the RAR creation API is not exposed.
https://crates.io/crates/rars

## tar

Licensed under MIT OR Apache-2.0.
https://github.com/alexcrichton/tar-rs

## flate2

Licensed under MIT OR Apache-2.0.
https://github.com/rust-lang/flate2-rs

## bzip2 / libbz2-rs-sys

bzip2 is licensed under MIT OR Apache-2.0; libbz2-rs-sys (pure-Rust
bzip2 port) is under the bzip2-1.0.6 license (BSD-style).
https://github.com/trifectatechfoundation/libbzip2-rs

## lzma-rust2

Licensed under the Apache License, Version 2.0.
https://github.com/hasenbanck/lzma-rust2

## ruzstd

MIT License.
https://github.com/KillingSpark/zstd-rust

## iso9660-joliet

Licensed under MIT OR Apache-2.0.
https://crates.io/crates/iso9660-joliet

## EggDotNet test fixtures

The ALZ/EGG test archives under
`crates/jangmunzip-alz-egg/tests/fixtures/` are from the EggDotNet
repository (MIT License, Copyright (c) 2026 Andrew Kolman).
https://github.com/akolman/EggDotNet
