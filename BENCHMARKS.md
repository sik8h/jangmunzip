# Benchmarks

Extraction speed comparison between JangmunZip and system tools.
Anyone can reproduce these numbers with the script in this repository:

```sh
cargo build --release --locked
python3 tools/bench.py --runs 5
```

## Method

- Script: [`tools/bench.py`](tools/bench.py), Python 3 standard library only.
- Datasets are generated deterministically (seed `20261220`) and packed as
  ZIP with Python `zipfile`, DEFLATE level 6:
  - `text50`: one 50 MiB text file (52,428,800 bytes raw, 6,421,897 bytes ZIP)
  - `random50`: one 50 MiB random file (52,428,800 bytes raw,
    52,444,917 bytes ZIP, effectively incompressible)
  - `many2000`: 2,000 small text files in 20 folders
    (8,192,000 bytes raw, 1,707,946 bytes ZIP)
- Commands timed (process start to exit, fresh output directory per run):
  - JangmunZip: `jangmunzip --smart-extract <archive>`
  - Info-ZIP: `unzip -q -o <archive> -d <dir>`
  - 7-Zip: `7z x -y -o<dir> <archive>` (only if `7z`/`7zz` is on PATH)
- One warm-up run per tool and dataset is discarded; the median of
  5 timed runs is reported. Extracted file count and total bytes are
  verified after every run.
- Only ZIP extraction is measured. Compression speed, other formats
  (7Z/RAR/ALZ/EGG/...), and GUI interaction are not covered.

## Recorded run (2026-12-20)

Conditions, stated plainly because they limit what the numbers mean:

- Shared Linux VM (AMD EPYC 9D25 host, 4 vCPUs visible), kernel
  7.0.0-58-generic, Python 3.12.3, Info-ZIP UnZip 6.00.
- **The machine was under heavy unrelated load during measurement**
  (load average 8.7–11.9 on 4 vCPUs). Absolute times are inflated and
  run-to-run variance is large; treat this as a relative comparison on
  a busy machine, not as a best-case figure.
- JangmunZip binary: Linux release build, 10,248,832 bytes,
  SHA-256 prefix `2ad27c515a85d80b`. This is not the Windows EXE.
- `7z` was not installed on the machine, so no 7-Zip numbers are claimed.

Two full sessions were run back to back; both are recorded, including
the one where JangmunZip lost a dataset.

### Session 1

| Dataset | JangmunZip median | unzip median |
| --- | ---: | ---: |
| text50 | 0.282s | 2.296s |
| random50 | 0.240s | 1.670s |
| many2000 | 0.599s | 1.080s |

Raw runs (seconds):

```text
text50   jangmunzip runs=[0.287, 0.282, 0.227, 0.24, 0.314]
text50   unzip      runs=[2.191, 2.135, 3.195, 4.59, 2.296]
random50 jangmunzip runs=[0.504, 0.5, 0.24, 0.192, 0.225]
random50 unzip      runs=[1.572, 1.833, 1.834, 1.67, 1.633]
many2000 jangmunzip runs=[0.599, 0.885, 0.545, 0.41, 1.235]
many2000 unzip      runs=[1.3, 0.961, 1.022, 1.207, 1.08]
```

### Session 2 (immediately after, same load)

| Dataset | JangmunZip median | unzip median |
| --- | ---: | ---: |
| text50 | 0.401s | 1.863s |
| random50 | 0.304s | 3.298s |
| many2000 | 1.096s | 1.039s |

Raw runs (seconds):

```text
text50   jangmunzip runs=[0.477, 0.362, 0.401, 0.474, 0.239]
text50   unzip      runs=[1.819, 2.511, 1.36, 1.863, 2.8]
random50 jangmunzip runs=[0.312, 0.138, 0.2, 0.304, 1.007]
random50 unzip      runs=[3.298, 3.302, 4.586, 3.296, 3.102]
many2000 jangmunzip runs=[0.883, 1.597, 1.009, 1.096, 1.291]
many2000 unzip      runs=[0.402, 1.039, 1.754, 1.027, 1.129]
```

## Reading these numbers

- On the two 50 MiB single-file datasets JangmunZip's median was lower
  than Info-ZIP unzip's in both sessions. On many-small-files the result
  flipped between sessions, so no claim is made there.
- Info-ZIP UnZip 6.00 (2009) is old, single-threaded software; beating
  it is not evidence of beating modern tools such as 7-Zip or Bandizip.
  No comparison against those is claimed until measured.
- A quiet-machine rerun, a Windows run, and a 7-Zip comparison are
  still TODO. If you run the script, please share the full output
  including the platform header.
