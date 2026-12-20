#!/usr/bin/env python3
"""Tests for the bench.py JSON document (schema version 1).

Run: python3 -m unittest tools.test_bench_json
 or: python3 tools/test_bench_json.py
"""

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench  # noqa: E402


class SummarizeTest(unittest.TestCase):
    def test_median_min_max_mean_and_runs(self):
        s = bench.summarize([0.3, 0.1, 0.2])
        self.assertEqual(s["median_s"], 0.2)
        self.assertEqual(s["min_s"], 0.1)
        self.assertEqual(s["max_s"], 0.3)
        self.assertEqual(s["mean_s"], 0.2)
        self.assertEqual(s["runs_s"], [0.3, 0.1, 0.2])


class BuildDocumentTest(unittest.TestCase):
    def test_schema_shape_and_no_absolute_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            jz = Path(tmp) / "jangmunzip"
            jz.write_bytes(b"fake-binary")
            doc = bench.build_document(
                runs=3,
                jz=jz,
                tools=[("jangmunzip", jz), ("unzip", Path("/usr/bin/unzip"))],
                dataset_info={
                    "text50": {"files": 1, "raw_bytes": 10, "zip_bytes": 5}
                },
                results={"text50": {"jangmunzip": bench.summarize([0.2, 0.1])}},
            )
        self.assertEqual(doc["schema_version"], 1)
        self.assertEqual(doc["kind"], "jangmunzip-extraction-benchmark")
        self.assertTrue(doc["generated_at"].endswith("Z"))
        self.assertEqual(doc["method"]["seed"], bench.SEED)
        self.assertEqual(doc["method"]["runs"], 3)
        self.assertEqual(doc["tools"]["jangmunzip"]["size_bytes"], 11)
        self.assertEqual(
            doc["tools"]["jangmunzip"]["sha256"],
            hashlib.sha256(b"fake-binary").hexdigest(),
        )
        self.assertTrue(doc["tools"]["unzip"]["measured"])
        self.assertFalse(doc["tools"]["7z"]["available"])
        self.assertFalse(doc["tools"]["7z"]["measured"])
        self.assertEqual(doc["datasets"]["text50"]["zip_bytes"], 5)
        self.assertEqual(
            doc["results"]["text50"]["jangmunzip"]["median_s"], 0.15
        )
        # Publishable: no absolute local paths anywhere in the document.
        text = json.dumps(doc)
        self.assertNotIn("/usr/bin", text)
        self.assertNotIn(tmp, text)
        json.loads(text)  # round-trips as JSON


if __name__ == "__main__":
    unittest.main()
