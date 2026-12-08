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
        for path in (ROOT / "site/benchmarks").glob("*/*.json"):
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
            (ROOT / "site/benchmarks/sqlite/20261208T073701Z-rand-m5.json").read_text()
        )
        expected = [
            (159949.10615251242, 44936.58761481897),
            (25594.73773272268, 20570.413840806847),
        ]
        for metric, values in zip(data["metrics"], expected):
            for side, value in zip(("sc-runtime", "atm-core"), values):
                self.assertEqual(metric["sides"][side]["aggregates"]["median"], value)
                self.assertEqual(len(metric["sides"][side]["runs"]), 10)

    def test_historical_floor_miss_stays_fail(self):
        data = json.loads(
            (ROOT / "site/benchmarks/sqlite/20261206T001158Z-rand-m5.json").read_text()
        )
        self.assertEqual(data["verdict"], "FAIL")
        self.assertEqual(
            data["metrics"][0]["sides"]["sc-runtime"]["aggregates"]["median"],
            122534.33622967565,
        )

    def test_hook_medians_match_integer_first_calculation(self):
        for path in (ROOT / "site/benchmarks/hook").glob("*.json"):
            data = json.loads(path.read_text())
            for metric in data["metrics"]:
                for side in metric["sides"].values():
                    self.assertEqual(
                        side["aggregates"]["median"],
                        statistics.median(side["samples"]) / 1_000_000,
                    )

    def test_schema_supports_another_repository_benchmark(self):
        import jsonschema

        schema = json.loads(
            (ROOT / "schemas/sc-bench-report-1.schema.json").read_text()
        )
        data = json.loads(
            (ROOT / "site/benchmarks/sqlite/20261208T073701Z-rand-m5.json").read_text()
        )
        data["provenance"]["benchmark"] = "compiler-throughput"
        data["provenance"]["repo"] = "https://example.invalid/another-repository"
        jsonschema.validate(data, schema)

    def test_schema(self):
        import jsonschema

        schema = json.loads(
            (ROOT / "schemas/sc-bench-report-1.schema.json").read_text()
        )
        for path in (ROOT / "site/benchmarks").glob("*/*.json"):
            jsonschema.validate(json.loads(path.read_text()), schema)
