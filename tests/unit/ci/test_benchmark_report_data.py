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
        for path in (ROOT / "site/reports/benchmark/data").glob("*/*-report-3.json"):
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
                / "site/reports/benchmark/data/sqlite/20261208T073701Z-rand-m5-report-3.json"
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
                / "site/reports/benchmark/data/sqlite/20261206T001158Z-rand-m5-report-3.json"
            ).read_text()
        )
        self.assertEqual(data["verdict"], "FAIL")
        self.assertEqual(
            data["metrics"][0]["sides"]["sc-runtime"]["aggregates"]["median"],
            122534.33622967565,
        )

    def test_hook_medians_match_integer_first_calculation(self):
        for path in (ROOT / "site/reports/benchmark/data/hook").glob("*-report-3.json"):
            data = json.loads(path.read_text())
            for metric in data["metrics"]:
                for side in metric["sides"].values():
                    self.assertEqual(
                        side["aggregates"]["median"],
                        statistics.median(side["samples"]) / 1_000_000,
                    )

    def test_historical_average_recomputes_from_prior_raw_runs(self):
        root = ROOT / "site/reports/benchmark/data/sqlite"
        reports = [
            json.loads(p.read_text()) for p in sorted(root.glob("*-report-3.json"))
        ]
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

    def test_release_pages_keep_all_runs_and_main_plots_untagged_individually(self):
        pages = ROOT / "site/reports/benchmark/pages"
        history = json.loads((pages / "monty-unavailable.json").read_text())
        self.assertEqual(len(history["sections"]), 17)
        times = [run["time"] for run in history["sections"]]
        self.assertEqual(times, sorted(times, reverse=True))
        main = json.loads((pages / "index.json").read_text())
        chart = next(c for c in main["charts"] if c["title"] == "monty / monty")
        self.assertEqual(len(chart["option"]["series"][0]["data"]), 17)
        self.assertEqual(len(chart["option"]["xAxis"]["data"]), 17)

    def test_sqlite_chart_axis_uses_precomputed_k_units(self):
        base = ROOT / "site/reports/benchmark"
        page = json.loads((base / "pages/index.json").read_text())
        chart = next(c for c in page["charts"] if c["title"] == "sqlite / write")
        axis = chart["option"]["yAxis"]
        self.assertEqual(chart["coordinate_scale"], 1000)
        self.assertEqual((axis["min"], axis["max"], axis["interval"]), (80, 180, 20))
        self.assertEqual(axis["axisLabel"]["formatter"], "{value}k")
        data = json.loads(
            (base / "data/sqlite/20261208T073701Z-rand-m5-report-3.json").read_text()
        )
        aggregate = data["metrics"][0]["sides"]["sc-runtime"]["aggregates"]
        point = chart["option"]["series"][0]["data"][-1]
        self.assertEqual(
            point["value"][1],
            data["metrics"][0]["sides"]["sc-runtime"]["chart_percentiles"]["p90"]
            / 1000,
        )
        self.assertEqual(
            chart["option"]["series"][0]["markLine"]["data"][0]["yAxis"], 140
        )

    def test_chart_percentiles_are_type_7_and_do_not_replace_recorded_p99(self):
        values = list(range(1, 51))
        result = converter.chart_percentiles(values)
        for key, expected in (
            ("p01", 1.49),
            ("p10", 5.9),
            ("p90", 45.1),
            ("p99", 49.51),
        ):
            self.assertAlmostEqual(result[key], expected, places=12)
        self.assertEqual(converter.stats(values)["p99"], 50)

    def test_report_3_preserves_published_report_2_fields(self):
        def old_fields(current, old):
            if isinstance(old, dict):
                return {k: old_fields(current[k], v) for k, v in old.items()}
            if isinstance(old, list):
                return [old_fields(n, o) for n, o in zip(current, old)]
            return current

        for path in (ROOT / "site/reports/benchmark/data").glob("*/*-report-2.json"):
            old = json.loads(path.read_text())
            new = json.loads(
                path.with_name(path.name.replace("report-2", "report-3")).read_text()
            )
            old["revision"] = 3
            old["source"]["version"] = "3"
            self.assertEqual(old_fields(new, old), old, path.name)

    def test_combined_run_charts_and_recorded_python(self):
        base = ROOT / "site/reports/benchmark"
        sqlite = json.loads(
            (base / "pages/sqlite-benchmark-v0.5.0-rc.2.json").read_text()
        )
        self.assertEqual(len(sqlite["charts"]), 1)
        candles = [
            s
            for s in sqlite["charts"][0]["option"]["series"]
            if s["type"] == "candlestick"
        ]
        self.assertEqual([s["name"] for s in candles], ["write", "transaction"])
        self.assertEqual(
            [s["markLine"]["label"]["formatter"] for s in candles], ["floor", "floor"]
        )
        axes = sqlite["charts"][0]["option"]["yAxis"]
        self.assertEqual(len(axes), 2)
        self.assertEqual([s["yAxisIndex"] for s in candles], [0, 1])
        self.assertLess(axes[1]["max"], axes[0]["min"])
        hook = json.loads((base / "pages/hook-benchmark-v0.5.0-rc.2.json").read_text())
        self.assertEqual(len(hook["charts"]), 3)
        for c in hook["charts"]:
            self.assertEqual(
                len([s for s in c["option"]["series"] if s["type"] == "candlestick"]), 2
            )
        for chart in hook["charts"]:
            candles = [
                s for s in chart["option"]["series"] if s["type"] == "candlestick"
            ]
            positions = [
                [i for i, p in enumerate(s["data"]) if p is not None] for s in candles
            ]
            self.assertEqual(positions, [[0], [2]])
            dots = [s for s in chart["option"]["series"] if s["type"] == "scatter"]
            self.assertEqual(
                [[i for i, p in enumerate(s["data"]) if p is not None] for s in dots],
                positions,
            )
            self.assertEqual([s["symbolOffset"] for s in dots], [[0, 0], [0, 0]])
        old = json.loads(
            (base / "data/hook/20261207T163836Z-rand-m5-report-3.json").read_text()
        )
        self.assertEqual(
            old["provenance"]["python"]["classification"], "recorded at run"
        )
        self.assertEqual(old["provenance"]["python"]["value"], "Python 3.9.6")

    def test_schema_supports_another_repository_benchmark(self):
        import jsonschema

        schema = json.loads(
            (ROOT / "schemas/sc-bench-report-2.schema.json").read_text()
        )
        data = json.loads(
            (
                ROOT
                / "site/reports/benchmark/data/sqlite/20261208T073701Z-rand-m5-report-3.json"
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
        for path in (ROOT / "site/reports/benchmark/data").glob("*/*-report-3.json"):
            jsonschema.validate(json.loads(path.read_text()), schema)
