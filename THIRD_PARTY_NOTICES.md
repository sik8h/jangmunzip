# Third-Party Notices

JangmunZip's own source code is licensed under the MIT License (see LICENSE).
The distributed application includes third-party components, each under its
own license. This file lists every external crate in the Windows build
(`jangmunzip-app`, target `x86_64-pc-windows-gnu`, normal + build edges)
resolved by `Cargo.lock`, plus ported/reference code and test fixtures.
Regenerate the crate table after any dependency change with:

```sh
cargo tree --locked -p jangmunzip-app --target x86_64-pc-windows-gnu \
  --edges normal,build --prefix none --format '{p}'
# license expressions: cargo metadata --format-version 1
```

Audit date: 2026-12-20. External crates in the Windows build: 258.
No crate is copyleft-only: the only GPL-bearing entries are the Slint
crates, used under the royalty-free option (below); everything else is
permissive (MIT / Apache-2.0 / BSD / Zlib / Unicode-3.0 / BSL-1.0 /
CC0 / Unlicense / 0BSD / bzip2-1.0.6 or a choice including one of those).

## Slint (royalty-free option)

This application uses Slint under the Slint Royalty-free Desktop, Mobile,
and Web Applications License 2.0.
https://github.com/slint-ui/slint

The Slint crates (`slint`, `slint-build`, `slint-macros`,
`i-slint-backend-selector`, `i-slint-backend-winit`, `i-slint-common`,
`i-slint-compiler`, `i-slint-core`, `i-slint-core-macros`,
`i-slint-renderer-software`, all 1.19.1) are licensed
GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR
LicenseRef-Slint-Software-3.0; JangmunZip uses the Royalty-free option.
Copyright (c) SixtyFPS GmbH / Slint Developers <info@slint.dev>.

Two Slint crates are vendored with size patches (unused image/SVG/path
features removed) under `vendor/`: `i-slint-backend-winit` 1.19.1 and
`i-slint-renderer-software` 1.19.1. Full license texts ship in each
vendored crate's `LICENSES/` directory; see `vendor/README.md`.

## Ported and reference code

### EggDotNet (reference; test fixtures)

The ALZ/EGG decoder is an original Rust re-implementation written against
the EggDotNet provider structure and its test fixtures; no EggDotNet
source code is copied verbatim (see `crates/jangmunzip-alz-egg/README.md`).
MIT License. Copyright (c) Andrew Kolman.
https://github.com/akolman/EggDotNet

Test fixtures: the small ALZ/EGG archives in `fixtures/small/` (base64)
are copies from the EggDotNet repository test files (MIT, Copyright (c)
2026 Andrew Kolman, pinned commit
78b64f54026a8687dac1cdd4c86eb5fe5abf04ae); the large fixtures are not
redistributed and are downloaded from upstream by
`fixtures/fetch-fixtures.sh` / `.ps1`. See `fixtures/README.md`.
The 7Z/RAR seeds in `fixtures/small/` were generated in this repository
(sevenz-rust2 / rars write APIs) and are MIT, same as this project.

### xunazo (AZO decoder port)

The AZO decoder in `crates/jangmunzip-azo` is ported from xunazo under
the zlib license. Copyright (c) 2018 kippler / Bandisoft.
https://github.com/kippler/xunazo

### LEA

`crates/jangmunzip-lea` is a clean-room implementation from the public
standard (KS X 3246 / ISO/IEC 29192-2); no third-party code.

## Direct dependencies (highlights)

- sevenz-rust2 0.28.0, lzma-rust2 0.26.1, rars 0.13.6 — Apache-2.0.
  rars is used extract-only; the RAR creation API is not exposed in the
  product (its write API is a dev-dependency used to generate test seeds).
- zip 9.10.1 — MIT. tar 0.4.47, flate2 1.1.11, bzip2 0.6.1,
  iso9660-joliet 0.1.1, aes, sha1, hmac, pbkdf2 (RustCrypto) —
  MIT OR Apache-2.0.
- libbz2-rs-sys 0.2.8 — bzip2-1.0.6 (BSD-style, pure-Rust bzip2 port).
- ruzstd 0.9.1 — MIT.
- winresource 0.1.34 (build-only) — MIT.

## Dev-only and fuzz-only dependencies (not in the distributed binary)

- zstd / zstd-safe / zstd-sys (BSD-3-Clause; zstd-sys also BSD-2-Clause)
  are dev-dependencies used by tests only. (sha2 is a direct
  dev-dependency and also a transitive normal dependency; it is in
  the table above.)
- libfuzzer-sys 0.4 (MIT OR Apache-2.0, `fuzz/Cargo.lock`) is used only
  by the detached fuzz harness and never ships.

## Full crate list (Windows build)

| Crate | Version | License |
|---|---|---|

| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| aes | 0.8.4 | MIT OR Apache-2.0 |
| aes | 0.9.4 | MIT OR Apache-2.0 |
| aho-corasick | 1.1.5 | Unlicense OR MIT |
| allocator-api2 | 0.2.22 | MIT OR Apache-2.0 |
| annotate-snippets | 0.12.18 | MIT OR Apache-2.0 |
| anstyle | 1.0.15 | MIT OR Apache-2.0 |
| arboard | 3.7.0 | MIT OR Apache-2.0 |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| blake2s_simd | 1.0.5 | MIT |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| block-buffer | 0.12.3 | MIT OR Apache-2.0 |
| block-padding | 0.4.2 | MIT OR Apache-2.0 |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 |
| by_address | 1.2.1 | MIT OR Apache-2.0 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| bytemuck_derive | 1.12.1 | Zlib OR Apache-2.0 OR MIT |
| bzip2 | 0.6.1 | MIT OR Apache-2.0 |
| cbc | 0.2.1 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| chardetng | 1.0.0 | Apache-2.0 OR MIT |
| chrono | 0.4.46 | MIT OR Apache-2.0 |
| cipher | 0.4.4 | MIT OR Apache-2.0 |
| cipher | 0.5.3 | MIT OR Apache-2.0 |
| clipboard-win | 5.5.0 | BSL-1.0 |
| clru | 0.6.3 | MIT |
| cmov | 0.5.4 | Apache-2.0 OR MIT |
| const-field-offset | 0.2.1 | MIT OR Apache-2.0 |
| const-field-offset-macro | 0.2.1 | MIT OR Apache-2.0 |
| const-oid | 0.10.3 | Apache-2.0 OR MIT |
| constant_time_eq | 0.4.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| constant_time_eq | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| convert_case | 0.10.0 | MIT |
| core_detect | 1.0.0 | MIT/Apache-2.0 |
| countme | 3.0.1 | MIT OR Apache-2.0 |
| cpubits | 0.1.1 | MIT OR Apache-2.0 |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 |
| cpufeatures | 0.3.2 | MIT OR Apache-2.0 |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| critical-section | 1.2.0 | MIT OR Apache-2.0 |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 |
| ctutils | 0.4.9 | Apache-2.0 OR MIT |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib |
| data-url | 0.3.2 | MIT OR Apache-2.0 |
| derive_more | 2.1.1 | MIT |
| derive_more-impl | 2.1.1 | MIT |
| digest | 0.10.7 | MIT OR Apache-2.0 |
| digest | 0.11.3 | MIT OR Apache-2.0 |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| dpi | 0.1.2 | Apache-2.0 AND MIT |
| either | 1.19.0 | MIT OR Apache-2.0 |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| error-code | 3.4.0 | BSL-1.0 |
| euclid | 0.22.14 | MIT OR Apache-2.0 |
| field-offset | 0.3.7 | MIT OR Apache-2.0 |
| filetime | 0.2.30 | MIT/Apache-2.0 |
| fixed_decimal | 0.7.3 | Unicode-3.0 |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| foldhash | 0.2.0 | Zlib |
| font-types | 0.12.7 | MIT OR Apache-2.0 |
| fontique | 0.12.0 | Apache-2.0 OR MIT |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| generic-array | 0.14.7 | MIT |
| getrandom | 0.4.4 | MIT OR Apache-2.0 |
| harfrust | 0.12.0 | MIT |
| hashbrown | 0.14.5 | MIT OR Apache-2.0 |
| hashbrown | 0.16.1 | MIT OR Apache-2.0 |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| heck | 0.5.0 | MIT OR Apache-2.0 |
| hmac | 0.12.1 | MIT OR Apache-2.0 |
| hmac | 0.13.0 | MIT OR Apache-2.0 |
| htmlparser | 0.2.1 | MIT OR Apache-2.0 |
| hybrid-array | 0.4.16 | MIT OR Apache-2.0 |
| i-slint-backend-selector | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| i-slint-backend-winit | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| i-slint-common | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| i-slint-compiler | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| i-slint-core | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| i-slint-core-macros | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| i-slint-renderer-software | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| icu_collections | 2.4.0 | Unicode-3.0 |
| icu_decimal | 2.4.0 | Unicode-3.0 |
| icu_decimal_data | 2.4.0 | Unicode-3.0 |
| icu_locale_core | 2.4.0 | Unicode-3.0 |
| icu_locale_fallback | 2.4.0 | Unicode-3.0 |
| icu_locale_fallback_data | 2.4.0 | Unicode-3.0 |
| icu_normalizer | 2.4.0 | Unicode-3.0 |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 |
| icu_properties | 2.4.0 | Unicode-3.0 |
| icu_properties_data | 2.4.0 | Unicode-3.0 |
| icu_provider | 2.4.0 | Unicode-3.0 |
| icu_segmenter | 2.4.0 | Unicode-3.0 |
| icu_segmenter_data | 2.4.0 | Unicode-3.0 |
| idna | 1.1.0 | MIT OR Apache-2.0 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| imgref | 1.12.3 | CC0-1.0 OR Apache-2.0 |
| indexmap | 2.15.0 | Apache-2.0 OR MIT |
| inout | 0.1.4 | MIT OR Apache-2.0 |
| inout | 0.2.6 | MIT OR Apache-2.0 |
| iso9660-joliet | 0.1.1 | MIT OR Apache-2.0 |
| itertools | 0.15.0 | MIT OR Apache-2.0 |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| keyboard-types | 0.8.3 | MIT OR Apache-2.0 |
| lazy_static | 1.5.1 | MIT OR Apache-2.0 |
| libbz2-rs-sys | 0.2.8 | bzip2-1.0.6 |
| libm | 0.2.16 | MIT |
| linebender_resource_handle | 0.1.1 | Apache-2.0 OR MIT |
| litemap | 0.8.3 | Unicode-3.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| lyon_algorithms | 1.0.22 | MIT OR Apache-2.0 |
| lyon_extra | 1.1.0 | MIT OR Apache-2.0 |
| lyon_geom | 1.0.20 | MIT OR Apache-2.0 |
| lyon_path | 1.0.19 | MIT OR Apache-2.0 |
| lzma-rust2 | 0.26.1 | Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 |
| memoffset | 0.9.1 | MIT |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| muda | 0.21.2 | Apache-2.0 OR MIT |
| multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| natord | 1.0.9 | MIT |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| num_enum | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| num_enum_derive | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| parlance | 0.1.2 | Apache-2.0 OR MIT |
| parley | 0.12.0 | Apache-2.0 OR MIT |
| parley_data | 0.12.0 | Apache-2.0 OR MIT |
| parley_emoji | 0.12.0 | MIT |
| parley_engine | 0.12.0 | Apache-2.0 OR MIT |
| pbkdf2 | 0.12.2 | MIT OR Apache-2.0 |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| pin-project | 1.2.0 | Apache-2.0 OR MIT |
| pin-project-internal | 1.2.0 | Apache-2.0 OR MIT |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| pin-utils | 0.1.1 | MIT OR Apache-2.0 |
| pin-weak | 1.1.0 | MIT |
| portable-atomic | 1.15.0 | Apache-2.0 OR MIT |
| potential_utf | 0.1.6 | Unicode-3.0 |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| pulldown-cmark | 0.13.6 | MIT |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| rars | 0.13.6 | Apache-2.0 |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| read-fonts | 0.41.0 | MIT OR Apache-2.0 |
| read-fonts | 0.47.0 | MIT OR Apache-2.0 |
| rgb | 0.8.53 | MIT |
| rowan | 0.17.0 | MIT OR Apache-2.0 |
| rspolib | 0.1.2 | MIT |
| rustc-hash | 1.1.0 | Apache-2.0/MIT |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |
| ruzstd | 0.9.1 | MIT |
| scoped-tls-hkt | 0.1.5 | MIT/Apache-2.0 |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| sevenz-rust2 | 0.28.0 | Apache-2.0 |
| sha1 | 0.10.7 | MIT OR Apache-2.0 |
| sha1 | 0.11.0 | MIT OR Apache-2.0 |
| sha2 | 0.11.3 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| simdutf8 | 0.1.5 | MIT OR Apache-2.0 |
| skrifa | 0.44.0 | MIT OR Apache-2.0 |
| skrifa | 0.50.0 | MIT OR Apache-2.0 |
| slab | 0.4.12 | MIT |
| slint | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| slint-build | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| slint-macros | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 |
| slotmap | 1.1.1 | Zlib |
| smallvec | 1.16.7 | MIT OR Apache-2.0 |
| smol_str | 0.2.2 | MIT OR Apache-2.0 |
| smol_str | 0.3.7 | MIT OR Apache-2.0 |
| snafu | 0.8.9 | MIT OR Apache-2.0 |
| snafu-derive | 0.8.9 | MIT OR Apache-2.0 |
| softbuffer | 0.4.8 | MIT OR Apache-2.0 |
| spin_on | 0.1.1 | Apache-2.0 OR MIT |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| strum | 0.28.0 | MIT |
| strum_macros | 0.28.0 | MIT |
| subtle | 2.6.1 | BSD-3-Clause |
| swash | 0.2.11 | Apache-2.0 OR MIT |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| synstructure | 0.14.0 | MIT |
| sys-locale | 0.3.2 | MIT OR Apache-2.0 |
| taffy | 0.15.1 | MIT |
| tar | 0.4.47 | MIT OR Apache-2.0 |
| text-size | 1.1.1 | MIT OR Apache-2.0 |
| thiserror | 2.0.23 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.23 | MIT OR Apache-2.0 |
| tinystr | 0.8.5 | Unicode-3.0 |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_edit | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| tracing | 0.1.45 | MIT |
| tracing-core | 0.1.37 | MIT |
| twox-hash | 2.1.5 | MIT |
| typed-index-collections | 3.5.0 | MIT OR Apache-2.0 |
| typed-path | 0.13.0 | MIT OR Apache-2.0 |
| typenum | 1.20.1 | MIT OR Apache-2.0 |
| unicase | 2.10.0 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-linebreak | 0.1.5 | Apache-2.0 |
| unicode-script | 0.5.9 | MIT OR Apache-2.0 |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 |
| unicode-xid | 0.2.6 | MIT OR Apache-2.0 |
| url | 2.5.9 | MIT OR Apache-2.0 |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT |
| utf_types | 1.0.0 | Apache-2.0 OR MIT |
| vtable | 0.5.1 | MIT OR Apache-2.0 |
| vtable-macro | 0.5.1 | MIT OR Apache-2.0 |
| webbrowser | 1.2.8 | MIT OR Apache-2.0 |
| windows | 0.62.2 | MIT OR Apache-2.0 |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 |
| windows-core | 0.62.2 | MIT OR Apache-2.0 |
| windows-future | 0.3.2 | MIT OR Apache-2.0 |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 |
| windows-link | 0.101.0 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 |
| windows-result | 0.4.1 | MIT OR Apache-2.0 |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 |
| winit | 0.30.13 | Apache-2.0 |
| winnow | 1.0.5 | MIT |
| winresource | 0.1.34 | MIT |
| writeable | 0.6.4 | Unicode-3.0 |
| yazi | 0.2.2 | Apache-2.0 OR MIT |
| yoke | 0.8.4 | Unicode-3.0 |
| yoke-derive | 0.8.4 | Unicode-3.0 |
| zeno | 0.3.3 | Apache-2.0 OR MIT |
| zerofrom | 0.1.8 | Unicode-3.0 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 |
| zeroize | 1.9.2 | Apache-2.0 OR MIT |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT |
| zerotrie | 0.2.5 | Unicode-3.0 |
| zerovec | 0.11.9 | Unicode-3.0 |
| zerovec-derive | 0.11.7 | Unicode-3.0 |
| zip | 9.10.1 | MIT |
| zlib-rs | 0.6.10 | Zlib |
| zmij | 1.0.23 | MIT |
| zopfli | 0.8.4 | Apache-2.0 |

## License summary

| License expression | Crates |
|---|---:|

| MIT OR Apache-2.0 | 134 |
| MIT | 29 |
| Apache-2.0 OR MIT | 27 |
| Unicode-3.0 | 25 |
| GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | 10 |
| Apache-2.0 | 6 |
| MIT/Apache-2.0 | 3 |
| Zlib | 3 |
| Unlicense OR MIT | 2 |
| Zlib OR Apache-2.0 OR MIT | 2 |
| BSL-1.0 | 2 |
| CC0-1.0 OR MIT-0 OR Apache-2.0 | 2 |
| MIT OR Apache-2.0 OR Zlib | 2 |
| BSD-3-Clause OR MIT OR Apache-2.0 | 2 |
| 0BSD OR MIT OR Apache-2.0 | 1 |
| Apache-2.0 AND MIT | 1 |
| (Apache-2.0 OR MIT) AND BSD-3-Clause | 1 |
| CC0-1.0 OR Apache-2.0 | 1 |
| bzip2-1.0.6 | 1 |
| MIT OR Zlib OR Apache-2.0 | 1 |
| Apache-2.0/MIT | 1 |
| BSD-3-Clause | 1 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 1 |

Full license texts for each crate are available from its crates.io page
and source repository. Where a license is a choice (`OR`), JangmunZip
relies on the permissive option; for Slint that is the Royalty-free
License 2.0 option noted above.
