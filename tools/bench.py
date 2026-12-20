#!/usr/bin/env python3
"""Reproducible extraction benchmark: JangmunZip vs system tools.

Stdlib only. Generates deterministic datasets (fixed seed), builds ZIP
archives with Python zipfile (DEFLATE level 6), then times extraction:

  - jangmunzip --smart-extract <archive>   (headless CLI path)
  - unzip -q -o <archive> -d <dir>         (if unzip is on PATH)
  - 7z x -y -o<dir> <archive>              (if 7z/7zz is on PATH)

Each timed run extracts into a fresh directory; extracted file count and
total bytes are verified against the dataset. One warm-up run per tool and
dataset is discarded; the median of the remaining runs is reported.

Usage:
  python3 tools/bench.py [--jangmunzip PATH] [--runs N] [--keep]
                         [--json PATH]

--jangmunzip defaults to target/release/jangmunzip(.exe) relative to the
repository root. Build it first: cargo build --release --locked

--json PATH additionally writes the full result document (schema
version 1: method, environment, tool identity, dataset sizes, and
per-tool median/min/max/mean plus raw runs) to PATH, creating parent
directories as needed. Example, from the repository root:

  python3 tools/bench.py --runs 5 --json docs/benchmarks.json

The same JSON document is always printed to stdout at the end.
See docs/benchmarks-json.md for the schema.
"""

import argparse
import datetime
import hashlib
import json
import os
import platform
import random
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

SEED = 20261220
TEXT_WORDS = (
    "archive extract compress folder file document report data backup "
    "jangmunzip benchmark reproducible measurement median warmup"
).split()


def make_text(rng: random.Random, size: int) -> bytes:
    lines = []
    total = 0
    while total < size:
        line = " ".join(rng.choice(TEXT_WORDS) for _ in range(12)) + "\n"
        lines.append(line)
        total += len(line)
    return "".join(lines).encode()[:size]


def datasets():
    """Yield (name, [(arcname, bytes), ...]). Deterministic via SEED."""
    rng = random.Random(SEED)
    yield "text50", [("text50.txt", make_text(rng, 50 * 1024 * 1024))]
    yield "random50", [("random50.bin", rng.randbytes(50 * 1024 * 1024))]
    many = []
    for i in range(2000):
        many.append((f"dir{i % 20:02d}/file{i:04d}.txt", make_text(rng, 4096)))
    yield "many2000", many


def build_archive(path: Path, entries) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        for name, data in entries:
            z.writestr(name, data)


def tree_stats(root: Path):
    files = 0
    total = 0
    for p in root.rglob("*"):
        if p.is_file():
            files += 1
            total += p.stat().st_size
    return files, total


def time_runs(label, runs, make_cmd, expect_files, expect_bytes, work: Path):
    """make_cmd(run_dir) -> argv list; archive must live inside run_dir."""
    times = []
    for i in range(runs + 1):  # first iteration is the warm-up
        run_dir = work / f"{label}-{i}"
        run_dir.mkdir(parents=True)
        argv, archive_src, out_root = make_cmd(run_dir)
        start = time.perf_counter()
        proc = subprocess.run(argv, capture_output=True, text=True)
        elapsed = time.perf_counter() - start
        if proc.returncode != 0:
            raise RuntimeError(
                f"{label} failed rc={proc.returncode}: {proc.stdout} {proc.stderr}"
            )
        files, total = tree_stats(out_root)
        if out_root == run_dir:
            # jangmunzip smart-extract may unpack a single-root archive
            # directly next to it; exclude the copied archive itself.
            files -= 1
            total -= archive_src.stat().st_size
        if files != expect_files or total != expect_bytes:
            raise RuntimeError(
                f"{label} verify failed: files={files}/{expect_files} "
                f"bytes={total}/{expect_bytes}"
            )
        if i > 0:
            times.append(elapsed)
        shutil.rmtree(run_dir)
    return times


def summarize(times):
    """Median/min/max/mean plus raw runs, rounded to milliseconds."""
    return {
        "median_s": round(statistics.median(times), 3),
        "min_s": round(min(times), 3),
        "max_s": round(max(times), 3),
        "mean_s": round(statistics.fmean(times), 3),
        "runs_s": [round(t, 3) for t in times],
    }


def load_average():
    try:
        return [round(v, 2) for v in os.getloadavg()]
    except (AttributeError, OSError):
        return None


def build_document(*, runs, jz, tools, dataset_info, results):
    """Assemble the schema-version-1 JSON document (pure; testable).

    tools: [(name, Path), ...] actually measured, jangmunzip first.
    dataset_info: {name: {"files": int, "raw_bytes": int, "zip_bytes": int}}
    results: {dataset: {tool: summarize(...) dict}}
    Only file names, never absolute paths, are recorded for tools so the
    document can be published without leaking local directory layout.
    """
    measured = {name for name, _ in tools}
    tool_info = {}
    for name in ("jangmunzip", "unzip", "7z"):
        entry = {"available": name in measured, "measured": name in measured}
        for tool_name, tool_path in tools:
            if tool_name == name:
                entry["file_name"] = Path(tool_path).name
        tool_info[name] = entry
    tool_info["jangmunzip"]["size_bytes"] = jz.stat().st_size
    tool_info["jangmunzip"]["sha256"] = hashlib.sha256(jz.read_bytes()).hexdigest()
    return {
        "schema_version": 1,
        "kind": "jangmunzip-extraction-benchmark",
        "generated_at": datetime.datetime.now(datetime.timezone.utc)
        .replace(microsecond=0)
        .isoformat()
        .replace("+00:00", "Z"),
        "method": {
            "script": "tools/bench.py",
            "seed": SEED,
            "runs": runs,
            "warmup_runs_discarded": 1,
            "statistic": "median",
            "archive_format": "ZIP, DEFLATE level 6 (Python zipfile)",
            "verification": "extracted file count and total bytes checked "
            "after every run",
            "scope": "ZIP extraction only; compression, other formats, "
            "and GUI interaction are not measured",
        },
        "environment": {
            "platform": platform.platform(),
            "system": platform.system(),
            "release": platform.release(),
            "machine": platform.machine(),
            "python": platform.python_version(),
            "cpu_count": os.cpu_count(),
            "load_average_1m_5m_15m_at_finish": load_average(),
        },
        "tools": tool_info,
        "datasets": dataset_info,
        "results": results,
        "notes": [
            "Times are process start to exit into a fresh directory.",
            "A tool with measured=false was not on PATH; no numbers are "
            "claimed for it.",
            "Check load_average and environment before comparing with "
            "other documents; a busy machine inflates absolute times.",
        ],
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--jangmunzip", default=None, help="path to jangmunzip binary")
    ap.add_argument("--runs", type=int, default=5, help="timed runs (default 5)")
    ap.add_argument("--keep", action="store_true", help="keep temp work dir")
    ap.add_argument("--json", default=None, metavar="PATH",
                    help="also write the JSON result document to PATH "
                         "(e.g. docs/benchmarks.json)")
    args = ap.parse_args()
    if args.runs < 1:
        ap.error("--runs must be at least 1")

    repo = Path(__file__).resolve().parent.parent
    if args.jangmunzip:
        jz = Path(args.jangmunzip).resolve()
    else:
        exe = "jangmunzip.exe" if os.name == "nt" else "jangmunzip"
        jz = repo / "target" / "release" / exe
    if not jz.is_file():
        print(f"jangmunzip binary not found: {jz}", file=sys.stderr)
        print("build first: cargo build --release --locked", file=sys.stderr)
        return 2

    tools = [("jangmunzip", jz)]
    unzip = shutil.which("unzip")
    if unzip:
        tools.append(("unzip", Path(unzip)))
    seven = shutil.which("7z") or shutil.which("7zz")
    if seven:
        tools.append(("7z", Path(seven)))

    print(f"platform: {platform.platform()}")
    print(f"python: {platform.python_version()}")
    print(f"cpu_count: {os.cpu_count()}")
    print(f"jangmunzip: {jz} ({jz.stat().st_size} bytes, "
          f"sha256={hashlib.sha256(jz.read_bytes()).hexdigest()[:16]}...)")
    for name, path in tools[1:]:
        print(f"{name}: {path}")
    if not unzip:
        print("unzip: not found, skipped")
    if not seven:
        print("7z: not found, skipped")
    print(f"seed: {SEED}, runs: {args.runs} (+1 warm-up discarded), median reported")
    print()

    work = Path(tempfile.mkdtemp(prefix="jangmunzip-bench-"))
    results = {}
    dataset_info = {}
    try:
        for ds_name, entries in datasets():
            archive = work / f"{ds_name}.zip"
            build_archive(archive, entries)
            expect_files = len(entries)
            expect_bytes = sum(len(d) for _, d in entries)
            print(f"[{ds_name}] files={expect_files} raw={expect_bytes} "
                  f"zip={archive.stat().st_size}")
            dataset_info[ds_name] = {
                "files": expect_files,
                "raw_bytes": expect_bytes,
                "zip_bytes": archive.stat().st_size,
            }
            results[ds_name] = {}
            for tool_name, tool_path in tools:
                def make_cmd(run_dir, tool_name=tool_name, tool_path=tool_path,
                             archive=archive, ds_name=ds_name):
                    local = run_dir / archive.name
                    shutil.copy2(archive, local)
                    if tool_name == "jangmunzip":
                        # smart-extract unpacks next to the archive, into
                        # <stem>/ or directly for single-root archives;
                        # verify the whole run dir minus the archive copy.
                        return ([str(tool_path), "--smart-extract", str(local)],
                                local, run_dir)
                    out = run_dir / "out"
                    out.mkdir()
                    if tool_name == "unzip":
                        return ([str(tool_path), "-q", "-o", str(local),
                                 "-d", str(out)], local, out)
                    return ([str(tool_path), "x", "-y", f"-o{out}", str(local)],
                            local, out)

                times = time_runs(tool_name, args.runs, make_cmd,
                                  expect_files, expect_bytes, work)
                summary = summarize(times)
                results[ds_name][tool_name] = summary
                print(f"  {tool_name:12s} median={summary['median_s']:.3f}s "
                      f"runs={summary['runs_s']}")
            print()
    finally:
        if args.keep:
            print(f"work dir kept: {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)

    document = build_document(runs=args.runs, jz=jz, tools=tools,
                              dataset_info=dataset_info, results=results)
    text = json.dumps(document, indent=2, ensure_ascii=False) + "\n"
    if args.json:
        out = Path(args.json)
        if not out.is_absolute():
            out = Path.cwd() / out
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(text, encoding="utf-8")
        print(f"json written: {out} ({len(text.encode('utf-8'))} bytes)")
    print(text, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
