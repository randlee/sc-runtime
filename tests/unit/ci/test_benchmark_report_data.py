"""Deterministic conversion and history fidelity checks; no rendered-byte checks."""

import importlib.util
import json
from pathlib import Path
import statistics
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location(
    "report_convert", ROOT / "scripts/reports/benchmark/convert.py"
)
converter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(converter)


class ReportDataTests(unittest.TestCase):
    def test_statistics_use_actual_observations(self):
        result = converter.stats([1, 2, 9, 10])
        self.assertEqual(result["median"], 5.5)
        self.assertEqual(result["p99"], 10)
        self.assertEqual(result["sigma"], statistics.pstdev([1, 2, 9, 10]))

    def test_each_conversion_matches_retained_git_input(self):
        config = tomllib.loads((ROOT / converter.CONFIG).read_text())
        for path in (ROOT / "site/reports/benchmark/data").glob("*/*.json"):
            with self.subTest(path=path.name):
                actual = json.loads(path.read_text())
                original = converter.convert_file(
                    ROOT,
                    actual["source"]["files"][0]["path"],
                    actual["provenance"]["benchmark"],
                    config,
                )
                self.assertEqual(actual, original)

    def test_current_sqlite_values_preserve_full_precision(self):
        data = json.loads(
            (
                ROOT
                / "site/reports/benchmark/data/sqlite/20261208T073701Z-rand-m5-report-2.json"
            ).read_text()
        )
        expected = [159949.10615251242, 25594.73773272268]
        for metric, value in zip(data["metrics"], expected):
            self.assertEqual(
                metric["sides"]["sc-runtime"]["aggregates"]["median"], value
            )
            self.assertEqual(len(metric["sides"]["sc-runtime"]["runs"]), 10)
            self.assertEqual(set(metric["sides"]), {"sc-runtime"})

    def test_historical_floor_miss_stays_fail(self):
        data = json.loads(
            (
                ROOT
                / "site/reports/benchmark/data/sqlite/20261206T001158Z-rand-m5-report-2.json"
            ).read_text()
        )
        self.assertEqual(data["verdict"], "FAIL")
        self.assertEqual(
            data["metrics"][0]["sides"]["sc-runtime"]["aggregates"]["median"],
            122534.33622967565,
        )

    def test_hook_medians_match_integer_first_calculation(self):
        for path in (ROOT / "site/reports/benchmark/data/hook").glob("*.json"):
            data = json.loads(path.read_text())
            for metric in data["metrics"]:
                for side in metric["sides"].values():
                    self.assertEqual(
                        side["aggregates"]["median"],
                        statistics.median(side["samples"]) / 1_000_000,
                    )

    def test_historical_average_recomputes_from_prior_raw_runs(self):
        root = ROOT / "site/reports/benchmark/data/sqlite"
        reports = [json.loads(p.read_text()) for p in sorted(root.glob("*.json"))]
        prior = []
        for report in reports[:-1]:
            entry = report["source"]["files"][0]
            raw = json.loads(
                converter.git(ROOT, "show", entry["commit"] + ":" + entry["path"])
            )
            prior.append(
                statistics.median(
                    [
                        statistics.median(r["interval_rates"])
                        for r in raw["cases"]["write"]["runs"]["sc-runtime"]
                    ]
                )
            )
        record = reports[-1]["metrics"][0]["sides"]["sc-runtime"]
        self.assertEqual(record["historical_average"], statistics.mean(prior))
        self.assertEqual(record["historical_count"], 2)

    def test_release_pages_keep_all_untagged_runs_and_main_uses_final_only(self):
        pages = ROOT / "site/reports/benchmark/pages"
        history = json.loads((pages / "monty-unavailable.json").read_text())
        self.assertEqual(len(history["sections"]), 17)
        times = [run["time"] for run in history["sections"]]
        self.assertEqual(times, sorted(times, reverse=True))
        main = json.loads((pages / "index.json").read_text())
        chart = next(c for c in main["charts"] if c["title"] == "monty / monty")
        self.assertEqual(len(chart["option"]["series"][0]["data"]), 1)
        self.assertEqual(len(chart["option"]["xAxis"]["data"]), 1)

    def test_sqlite_chart_axis_uses_precomputed_k_units(self):
        base = ROOT / "site/reports/benchmark"
        page = json.loads((base / "pages/index.json").read_text())
        chart = next(c for c in page["charts"] if c["title"] == "sqlite / write")
        axis = chart["option"]["yAxis"]
        self.assertEqual(chart["coordinate_scale"], 1000)
        self.assertEqual((axis["min"], axis["max"], axis["interval"]), (80, 180, 20))
        self.assertEqual(axis["axisLabel"]["formatter"], "{value}k")
        data = json.loads(
            (base / "data/sqlite/20261208T073701Z-rand-m5-report-2.json").read_text()
        )
        aggregate = data["metrics"][0]["sides"]["sc-runtime"]["aggregates"]
        point = chart["option"]["series"][0]["data"][-1]
        self.assertEqual(
            point["value"][1], (aggregate["mean"] + aggregate["sigma"]) / 1000
        )
        self.assertEqual(
            chart["option"]["series"][0]["markLine"]["data"][0]["yAxis"], 140
        )

    def test_schema_supports_another_repository_benchmark(self):
        import jsonschema

        schema = json.loads(
            (ROOT / "schemas/sc-bench-report-2.schema.json").read_text()
        )
        data = json.loads(
            (
                ROOT
                / "site/reports/benchmark/data/sqlite/20261208T073701Z-rand-m5-report-2.json"
            ).read_text()
        )
        data["provenance"]["benchmark"] = "compiler-throughput"
        data["provenance"]["repo"] = "https://example.invalid/another-repository"
        jsonschema.validate(data, schema)

    def test_schema(self):
        import jsonschema

        schema = json.loads(
            (ROOT / "schemas/sc-bench-report-2.schema.json").read_text()
        )
        for path in (ROOT / "site/reports/benchmark/data").glob("*/*.json"):
            jsonschema.validate(json.loads(path.read_text()), schema)
