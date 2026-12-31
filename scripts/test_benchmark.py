"""Periksa ringkasan sesi presentasi GPUI tanpa membuka jendela."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from benchmark import frame_stats, idle, summary


class Idle(unittest.TestCase):
    def measure(self, times, counters):
        readings = [(cpu, 100_000_000 + i) for i, cpu in enumerate(counters)]
        with patch("benchmark.time.sleep"), patch("benchmark.time.monotonic", side_effect=times), \
                patch("benchmark.sample", side_effect=readings):
            return idle(1234)

    def test_spike_preserves_duration_weighted_total(self):
        result = self.measure([1, 3, 5, 8], [10, 10, 10.2, 10.2])
        self.assertEqual(result["cpu_percent"], 2.857)
        self.assertEqual([i["cpu_percent"] for i in result["intervals"]], [0, 10, 0])
        self.assertEqual([i["seconds"] for i in result["intervals"]], [2, 2, 3])
        self.assertEqual(len(result["rss_bytes"]), 4)

    def test_invalid_counters_or_samples_outside_idle_window_are_rejected(self):
        for times, counters in [([0, 2, 4, 9], [1, 1, 1, 1]),
                                ([0, 2, 2, 6], [1, 1, 1, 1]),
                                ([0, 2, 4, 6], [1, 1, 0, 1])]:
            with self.subTest(times=times, counters=counters), self.assertRaises(RuntimeError):
                self.measure(times, counters)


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

    def test_callback_rate_uses_observed_time(self):
        self.gui.pop("palette_ns")
        self.gui.update(callbacks=dict(duration_ns=1_020_000_000,
                                       offsets_ns=list(range(1, 1_020_000_000, 10_000_000))),
                        redraw=dict(duration_ns=1_020_000_000, offsets_ns=[]))
        rates = frame_stats(self.gui, pacing=True)
        self.assertEqual(rates["callbacks"], 100)
        self.assertEqual(rates["redraw"], 0)
        for invalid in ([0], [1, 1], [5, 4], [1_020_000_001], [True]):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                self.gui["callbacks"]["offsets_ns"] = invalid
                frame_stats(self.gui, pacing=True)

    def test_distinct_displays_cannot_be_pooled(self):
        report = dict(scenario="frames", profile="release", base="abc", platform="macOS",
                      gui=self.gui)
        with tempfile.TemporaryDirectory() as folder, redirect_stdout(StringIO()) as out:
            a, b = Path(folder) / "a.json", Path(folder) / "b.json"
            a.write_text(json.dumps(report))
            summary([a])
            self.assertIn("95,238", out.getvalue())
            for field, value in [("refresh_ns", None), ("thermal", "Fair"), ("power", "Balanced")]:
                with self.subTest(field=field), self.assertRaises(ValueError):
                    b.write_text(json.dumps({**report, "gui": {**self.gui, field: value}}))
                    summary([a, b])


class LoadPhases(unittest.TestCase):
    def test_workflow_is_counted_separately(self):
        from benchmark import load_phases

        def event(kind, sid, timestamp):
            return (json.dumps(dict(event=kind, sid=sid, time=timestamp)) + "\n").encode()

        phase = event("start", 1, 1) + event("atexit", 1, 2)
        workflow = event("start", 2, 3) + event("start", 3, 4)
        workflow += event("atexit", 3, 5) + event("atexit", 2, 6)
        with tempfile.TemporaryDirectory() as folder:
            trace = Path(folder) / "trace.json"
            trace.write_bytes(phase * 2 + workflow)
            end = trace.stat().st_size
            offsets = [0, len(phase), 2 * len(phase), 2 * len(phase), end]
            results = load_phases(trace, offsets)
            self.assertEqual(results["open"]["processes"], 1)
            self.assertEqual(results["interaction"]["processes"], 0)
            self.assertEqual(results["workflow"], dict(processes=2, peak_active=2))
            for invalid in (offsets[:-1], offsets[:-1] + [end + 1], offsets[:-1] + [0]):
                with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                    load_phases(trace, invalid)

    def test_operation_counts_exclude_test_verification(self):
        from benchmark import operation_phases

        def session(sid):
            return b"".join((json.dumps(dict(event=kind, sid=sid, time=i)) + "\n").encode()
                            for i, kind in enumerate(("start", "atexit")))

        with tempfile.TemporaryDirectory() as folder:
            trace = Path(folder) / "trace.json"
            trace.write_bytes(b"".join(session(i) for i in range(8)))
            size = len(session(0))
            # One read, two stage commands, one verification, three commit commands.
            offsets = [n * size for n in (1, 2, 4, 5, 8)]
            result = operation_phases(trace, offsets, 0, 8 * size)
            self.assertEqual({k: v["processes"] for k, v in result.items()},
                             dict(read=1, stage=2, commit=3))
            for invalid in (offsets[1:], list(reversed(offsets)), [size] * 5,
                            offsets[:-1] + [9 * size]):
                with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                    operation_phases(trace, invalid, 0, 8 * size)
