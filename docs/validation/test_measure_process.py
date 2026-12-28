"""只读采样器的数据边界回归。"""

import importlib.util
from pathlib import Path
import unittest
from unittest import mock
import subprocess
import tempfile
import sys
import json
import os

spec = importlib.util.spec_from_file_location("measure_process", Path(__file__).with_name("measure-process.py"))
measure = importlib.util.module_from_spec(spec)
spec.loader.exec_module(measure)


def row(parent=0, rss=100, cpu=1, started="Mon Dec 28 10:00:00 2026"):
    return {"parent": parent, "rss_kib": rss, "cpu_seconds": cpu, "started": started}


class MeasurementTests(unittest.TestCase):
    def test_cpu_time_formats(self):
        for text, expected in [("120:00.41", 7200.41), ("01:02:03", 3723),
                               ("2-01:02:03.50", 176523.5)]:
            self.assertAlmostEqual(measure.cpu_seconds(text), expected)
        for text in ("bad", "1:60", "1:99:00", "-1:00", "0:nan"):
            with self.assertRaises(ValueError):
                measure.cpu_seconds(text)

    def test_snapshot_missing_fields_and_duplicate(self):
        with self.assertRaises(ValueError):
            measure.parse_snapshot("123 1 10 0:01")
        text = "123 1 100 0:01 Mon Dec 28 10:00:00 2026"
        self.assertEqual(measure.parse_snapshot(text)[123]["rss_kib"], 100)
        with self.assertRaises(ValueError):
            measure.parse_snapshot(text + "\n" + text)

    def test_descendants_and_reparented_child_are_included(self):
        s = measure.Sampler(10)
        s.record({10: row(), 11: row(parent=10), 12: row(parent=11), 30: row()}, 0)
        s.record({10: row(cpu=2), 11: row(parent=1, cpu=2), 12: row(parent=11, cpu=2)}, 2)
        self.assertEqual(s.samples[-1]["process_count"], 3)
        self.assertEqual(s.samples[-1]["rss_kib"], 300)
        self.assertEqual(s.samples[-1]["cpu_percent_one_core"], 150)
        self.assertIsNone(s.samples[0]["cpu_percent_one_core"])

    def test_root_exit_and_identity_change_fail(self):
        s = measure.Sampler(10)
        s.record({10: row()}, 0)
        with self.assertRaises(ValueError):
            s.record({}, 1)
        with self.assertRaises(ValueError):
            s.record({10: row(started="Mon Dec 28 10:00:01 2026")}, 1)

    def test_child_pid_reuse_does_not_add_unrelated_process(self):
        s = measure.Sampler(10)
        s.record({10: row(), 11: row(parent=10)}, 0)
        s.record({10: row(cpu=2), 11: row(started="different", cpu=100)}, 1)
        self.assertEqual(s.samples[-1]["process_count"], 1)
        self.assertEqual(s.samples[-1]["cpu_percent_one_core"], 100)

    def test_summary_and_incomplete_report(self):
        s = measure.Sampler(10)
        s.record({10: row(rss=100)}, 0)
        s.record({10: row(rss=200, cpu=2)}, 2)
        report = s.report(2, 1, [])
        self.assertEqual(report["summary"]["rss_median_kib"], 150)
        self.assertEqual(report["summary"]["cpu_peak_percent_one_core"], 50)
        self.assertTrue(report["sampling_complete"])
        self.assertFalse(s.report(2, 1, ["gap"])["sampling_complete"])
        self.assertEqual(report["release_acceptance"], "not_assessed")

    def test_cli_real_read_only_snapshot_and_no_overwrite(self):
        script = Path(__file__).with_name("measure-process.py")
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "report.json"
            command = [sys.executable, str(script), "--pid", str(os.getpid()),
                       "--duration-seconds", "0.1", "--interval-seconds", "0.05",
                       "--output", str(output)]
            result = subprocess.run(command, capture_output=True, text=True)
            report = json.loads(output.read_text())
            # 调度不稳定时允许报告采样缺口，但不可静默标成完整。
            self.assertEqual(result.returncode, 0 if report["sampling_complete"] else 1)
            if report["sampling_complete"]:
                self.assertGreaterEqual(len(report["samples"]), 2)
            else:
                self.assertTrue(report["issues"])
                self.assertEqual(report["release_acceptance"], "not_assessed")
            self.assertNotIn("command", report)
            original = output.read_bytes()
            again = subprocess.run(command, capture_output=True)
            self.assertNotEqual(again.returncode, 0)
            self.assertEqual(output.read_bytes(), original)

    def test_time_weighted_cpu_and_nearest_rank_p95(self):
        s = measure.Sampler(10)
        s.record({10: row(cpu=0)}, 0)
        s.record({10: row(cpu=1)}, 1)
        s.record({10: row(cpu=1)}, 4)
        report = s.report(4, 1, [])
        summary = report["summary"]
        self.assertEqual(report["observed_duration_seconds"], 4)
        self.assertEqual(summary["cpu_time_total_seconds"], 1)
        self.assertEqual(summary["cpu_time_weighted_mean_percent_one_core"], 25)
        self.assertEqual(summary["cpu_p95_percent_one_core"], 100)
        self.assertEqual(summary["cpu_median_percent_one_core"], 50)

    def test_slow_first_snapshot_produces_incomplete_report(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "report.json"
            args = ["measure-process.py", "--pid", "10", "--duration-seconds", "0.1",
                    "--interval-seconds", "0.05", "--output", str(output)]
            with mock.patch.object(sys, "argv", args), \
                    mock.patch.object(measure.platform, "system", return_value="Darwin"), \
                    mock.patch.object(measure, "read_snapshot", return_value={10: row()}), \
                    mock.patch.object(measure.time, "monotonic", side_effect=[0, 0, 0.2]):
                self.assertEqual(measure.main(), 1)
            report = json.loads(output.read_text())
            self.assertEqual(len(report["samples"]), 1)
            self.assertFalse(report["sampling_complete"])
            self.assertTrue(report["issues"])
            self.assertIsNone(report["summary"]["cpu_time_weighted_mean_percent_one_core"])
            self.assertEqual(report["release_acceptance"], "not_assessed")

    def test_cpu_counter_must_not_go_backwards(self):
        s = measure.Sampler(10)
        s.record({10: row(cpu=2)}, 0)
        with self.assertRaises(ValueError):
            s.record({10: row(cpu=1)}, 1)


if __name__ == "__main__":
    unittest.main()
