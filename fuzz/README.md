# Fuzzing JangmunZip

Parser fuzzing with [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(libFuzzer). This directory is detached from the main workspace and is
**not** run in CI; run it locally before releases and after parser
changes. Nightly Rust is required.

## Targets

| Target | Surface |
| --- | --- |
| `alz_egg_parse` | Own ALZ/EGG parser: header parse, entry walk, bounded extraction (entries ≤ 64, each ≤ 1 MB declared) |
| `zip_list` | Core ZIP listing: duplicate scan, raw metadata, filename recovery |
| `sevenz_list` | Core 7Z listing |
| `rar_list_extract` | RAR listing + bounded extraction (≤1024 entries, ≤16 MiB) |

Seed corpora live in `corpus/<target>/` (EGG seeds decoded from
`fixtures/small/*.egg.b64`; ZIP seeds are tiny generated archives;
7Z seeds `korean-lzma2`/`aes256`/`many-files` are real archives
generated in-repo, see `fixtures/README.md` for provenance).
RAR seeds are decoded from `fixtures/small/*.rar.b64`.

## Run

```sh
rustup toolchain install nightly
cargo install cargo-fuzz

# From the repository root:
cargo +nightly fuzz run alz_egg_parse -- -max_total_time=60
cargo +nightly fuzz run zip_list -- -max_total_time=60
cargo +nightly fuzz run sevenz_list -- -max_total_time=60
cargo +nightly fuzz run rar_list_extract -- -max_total_time=60
```

Useful flags: `-max_len=1048576` (cap input size), `-rss_limit_mb=2048`,
`-timeout=10` (per-input seconds). Longer runs: raise `-max_total_time`
(e.g. `3600` for an hour per target).

## Crashes

A crash writes the input to `fuzz/artifacts/<target>/`. Reproduce with:

```sh
cargo +nightly fuzz run <target> fuzz/artifacts/<target>/<file>
```

Fix the parser, add the input (or a minimized version) to
`corpus/<target>/` as a regression seed, and add a unit test in the
owning crate. Do not commit `artifacts/` or generated corpus files
beyond curated seeds (see `fuzz/.gitignore`).
