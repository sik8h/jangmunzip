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

## Rerun (2026-12-20 14:39–14:41 KST)

Same script, datasets, and method as above, run twice back to back
(`python3 tools/bench.py --runs 5`).

Conditions, again stated plainly:

- Same shared Linux VM class (4 vCPUs visible), kernel
  7.0.0-58-generic, Python 3.12.3, Info-ZIP UnZip 6.00.
- **CPU contention was heavy throughout**: load average rose from
  11.83 to 12.99 (1-minute) on 4 vCPUs while unrelated work ran on
  the same machine. Absolute times are inflated and variance is
  large; this is a relative comparison on a busy machine only.
- JangmunZip binary: Linux release build, 10,252,032 bytes,
  SHA-256 prefix `7eae9a83b14cf8fe`. This is not the Windows EXE.
- `7z` was still not installed, so no 7-Zip numbers are claimed.

### Session 1

| Dataset | JangmunZip median | unzip median |
| --- | ---: | ---: |
| text50 | 0.488s | 1.377s |
| random50 | 0.079s | 0.586s |
| many2000 | 0.324s | 0.551s |

Raw runs (seconds):

```text
text50   jangmunzip runs=[0.488, 0.463, 0.961, 0.396, 0.818]
text50   unzip      runs=[4.39, 2.398, 1.377, 1.118, 0.77]
random50 jangmunzip runs=[0.158, 0.069, 0.079, 0.072, 0.108]
random50 unzip      runs=[0.491, 0.517, 0.945, 0.79, 0.586]
many2000 jangmunzip runs=[0.332, 0.211, 0.268, 0.324, 0.353]
many2000 unzip      runs=[0.351, 0.743, 0.425, 0.677, 0.551]
```

### Session 2 (immediately after, load average 12.46–12.99)

| Dataset | JangmunZip median | unzip median |
| --- | ---: | ---: |
| text50 | 0.202s | 1.526s |
| random50 | 0.220s | 1.308s |
| many2000 | 0.823s | 0.817s |

Raw runs (seconds):

```text
text50   jangmunzip runs=[0.212, 0.17, 0.17, 0.202, 0.265]
text50   unzip      runs=[1.526, 0.785, 1.064, 1.83, 1.957]
random50 jangmunzip runs=[0.22, 0.196, 0.306, 0.442, 0.133]
random50 unzip      runs=[1.233, 1.596, 1.308, 1.032, 1.42]
many2000 jangmunzip runs=[0.738, 0.68, 0.823, 0.853, 1.002]
many2000 unzip      runs=[0.715, 0.837, 0.646, 1.06, 0.817]
```

In this rerun JangmunZip's median was lower on both 50 MiB datasets
in both sessions; on many2000 it was lower in session 1 and
essentially tied (0.823s vs 0.817s) in session 2, so still no
claim is made for many-small-files.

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
