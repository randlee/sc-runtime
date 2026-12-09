"""Runner output is directly consumable by sc-compose."""

import importlib.util
import json
from pathlib import Path
import subprocess
import statistics
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from report_data import build_report, finish_report


class RunnerReportTest(unittest.TestCase):
    def test_runner_json_renders_with_sc_compose(self):
        raw = {
            "campaign_id": "20261209T000000Z-rand-m5",
            "benchmark_tag": "benchmark-v9.9.9",
            "utc": "2026-12-09T00:00:00Z",
            "format": 2,
            "python": [
                {"interpreter": "/usr/bin/python3.11", "version": "Python 3.11.0"},
                {"interpreter": "/usr/bin/python3.15", "version": "Python 3.15.0"},
            ],
            "cases": [
                {
                    "kind": kind,
                    "interpreter": interpreter,
                    "input": {"n": 41},
                    "output": [{"n": 42}],
                    "cold_ns": [100_000] * 50,
                    "warm_ns": [100_000] * 50,
                }
                for kind, interpreter in (
                    ("monty", None),
                    ("python", "/usr/bin/python3.11"),
                    ("python", "/usr/bin/python3.15"),
                    ("process", None),
                )
            ],
        }
        config = tomllib.loads((ROOT / "release/benchmark-report.toml").read_text())
        report = finish_report(
            ROOT, build_report(raw, "hook", raw["campaign_id"], config), config
        )
        with tempfile.TemporaryDirectory() as tmp:
            data, html = Path(tmp) / "report.json", Path(tmp) / "report.html"
            data.write_text(json.dumps(report))
            subprocess.run(
                [
                    "sc-compose",
                    "render",
                    "--root",
                    str(ROOT),
                    "--file",
                    str(ROOT / "scripts/reports/benchmark/templates/c.html.j2"),
                    "--var-file",
                    str(data),
                    "--output",
                    str(html),
                ],
                check=True,
            )
            self.assertIn("20261209T000000Z-rand-m5", html.read_text())
            self.assertIn("python3.11-cold", {m["id"] for m in report["metrics"]})
            self.assertIn("python3.15-cold", {m["id"] for m in report["metrics"]})


class SQLiteFormatTest(unittest.TestCase):
    def test_format_requires_exact_repetition_count(self):
        import copy

        spec = importlib.util.spec_from_file_location(
            "gate", ROOT / "scripts/check_benchmark_tag.py"
        )
        gate = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(gate)
        config = tomllib.loads((ROOT / "release/benchmark-report.toml").read_text())
        original = json.loads(
            (
                ROOT
                / "site/reports/benchmark/data/sqlite/20261208T073701Z-rand-m5-report-4.json"
            ).read_text()
        )
        commit, tag = (
            original["provenance"]["measured_commit"],
            original["provenance"]["benchmark_tag"],
        )
        for fmt, count in ((1, 10), (2, 11)):
            with self.subTest(fmt=fmt):
                report = copy.deepcopy(original)
                report["format"] = fmt
                for metric in report["metrics"]:
                    side = metric["sides"]["sc-runtime"]
                    runs = side["runs"]
                    if count == 11:
                        runs.append(dict(runs[-1], repetition=10, execution_index=20))
                    side["aggregates"]["median"] = statistics.median(
                        run["value"] for run in runs
                    )
                gate.verify_report(ROOT, commit, tag, "sqlite", report, config)
                report["metrics"][0]["sides"]["sc-runtime"]["runs"].pop()
                with self.assertRaises(gate.GateError):
                    gate.verify_report(ROOT, commit, tag, "sqlite", report, config)
