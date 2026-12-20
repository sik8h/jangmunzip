# Benchmarks

Canonical document: [`../BENCHMARKS.md`](../BENCHMARKS.md) — method,
datasets, and all recorded runs live there. This page only mirrors
the latest rerun summary so the numbers are findable from `docs/`.

## Latest rerun (2026-12-20 14:39–14:41 KST)

`python3 tools/bench.py --runs 5`, twice back to back. Shared Linux
VM, 4 vCPUs, **heavy CPU contention** (load average 11.83–12.99 on
4 vCPUs from unrelated work): absolute times are inflated, treat as
relative comparison on a busy machine only. JangmunZip binary:
Linux release build, 10,252,032 bytes, SHA-256 prefix
`7eae9a83b14cf8fe` (not the Windows EXE). `7z` not installed, so no
7-Zip numbers are claimed.

| Dataset | Session 1 JangmunZip / unzip median | Session 2 JangmunZip / unzip median |
| --- | ---: | ---: |
| text50 | 0.488s / 1.377s | 0.202s / 1.526s |
| random50 | 0.079s / 0.586s | 0.220s / 1.308s |
| many2000 | 0.324s / 0.551s | 0.823s / 0.817s |

Raw runs and the earlier recorded run: see
[`../BENCHMARKS.md`](../BENCHMARKS.md).

Machine-readable results: [`benchmarks.json`](benchmarks.json),
generated with
`python3 tools/bench.py --runs 5 --json docs/benchmarks.json`.
Schema and generation notes: [`benchmarks-json.md`](benchmarks-json.md).
