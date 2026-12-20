# Benchmark JSON

Machine-readable form of the extraction benchmark. Method and recorded
runs stay in [`../BENCHMARKS.md`](../BENCHMARKS.md); this page only
defines how the JSON document is generated and what it contains.

## Generate `docs/benchmarks.json`

From the repository root, after building the release binary:

```sh
cargo build --release --locked
python3 tools/bench.py --runs 5 --json docs/benchmarks.json
```

- `--json PATH` writes the document to `PATH` (parent directories are
  created) and the same document is printed to stdout. Without
  `--json`, the document is only printed.
- Relative paths resolve against the current directory, so run it from
  the repository root to land the file in `docs/`.
- Each generation overwrites the file with a fresh measurement.
  `generated_at`, environment, and load average inside the document
  say when and under what conditions it was measured; do not compare
  numbers across documents without checking those fields.
- Datasets are generated in the system temp directory
  (about 115 MB of archives). If temp space is small, point `TMPDIR`
  at a roomier disk first.

## Schema (version 1)

Top-level fields:

| Field | Meaning |
| --- | --- |
| `schema_version` | `1`. Bump on breaking changes. |
| `kind` | Always `jangmunzip-extraction-benchmark`. |
| `generated_at` | UTC timestamp of the measurement. |
| `method` | Script, dataset seed, timed runs, discarded warm-ups, statistic (`median`), archive format, verification, and scope. |
| `environment` | Platform, OS release, machine, Python version, CPU count, and 1/5/15-minute load average at finish (`null` where unsupported). |
| `tools` | Per tool (`jangmunzip`, `unzip`, `7z`): `available`/`measured` flags and file name. JangmunZip also records `size_bytes` and full `sha256` of the measured binary. Absolute paths are never recorded. |
| `datasets` | Per dataset: `files`, `raw_bytes`, `zip_bytes`. |
| `results` | `results[dataset][tool]` with `median_s`, `min_s`, `max_s`, `mean_s`, and raw `runs_s`. |
| `notes` | Reading caveats, including that a tool with `measured: false` was not on PATH and no numbers are claimed for it. |

Scope is ZIP extraction only, same as `BENCHMARKS.md`: compression
speed, other formats, and GUI interaction are not measured.

## Tests

```sh
python3 tools/test_bench_json.py
```

Covers the summary statistics and the document shape, including that
no absolute local paths leak into the published JSON.
