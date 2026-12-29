"""Periksa ringkasan sesi presentasi GPUI tanpa membuka jendela."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import tempfile
import unittest

from benchmark import frame_stats, summary


class Frames(unittest.TestCase):
    def setUp(self):
        self.gui = dict(version="0.2.1", viewport="900x540", refresh_ns=16_666_667,
                        sample_ns=1_000_000_000, palette_ns=[1_000_000] * 9 + [4_000_000],
                        fetch_intervals_ns=[[10_000_000, 95], [20_000_000, 5]])

    def test_weighted_intervals_and_nearest_rank(self):
        stats = frame_stats(self.gui)
        self.assertEqual(stats["intervals"], 100)
        self.assertEqual(stats["p95_ms"], 10)
        self.assertEqual(stats["median_ms"], 1)
        self.assertEqual(stats["maximum_ms"], 4)
        self.assertAlmostEqual(stats["fps"], 100 / 1.05)

    def test_incomplete_or_invalid_samples(self):
        for field, values in {
            "palette_ns": [[], [1] * 9, [True] * 10],
            "fetch_intervals_ns": [[], [[1, 0]], [[0, 1]], [[2, 1], [1, 1]], [[1, 1], [1, 1]]],
            "refresh_ns": [-1, 0], "sample_ns": [None, 0],
        }.items():
            for value in values:
                with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                    frame_stats({**self.gui, field: value})

    def test_distinct_displays_cannot_be_pooled(self):
        report = dict(scenario="frames", profile="release", base="abc", platform="macOS",
                      gui=self.gui)
        with tempfile.TemporaryDirectory() as folder, redirect_stdout(StringIO()) as out:
            a, b = Path(folder) / "a.json", Path(folder) / "b.json"
            a.write_text(json.dumps(report))
            summary([a])
            self.assertIn("95,238", out.getvalue())
            self.gui["refresh_ns"] = None
            b.write_text(json.dumps(report))
            with self.assertRaises(ValueError):
                summary([a, b])
