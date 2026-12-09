"""Deterministic conversion and history fidelity checks; no rendered-byte checks."""

import importlib.util
import json
from pathlib import Path
import statistics
import subprocess
import hashlib
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location(
    "report_convert", ROOT / "scripts/benchmark/report_data.py"
)
converter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(converter)


class ReportDataTests(unittest.TestCase):
    def test_statistics_use_actual_observations(self):
        result = converter.stats([1, 2, 9, 10])
        self.assertEqual(result["median"], 5.5)
        self.assertEqual(result["p99"], 10)
        self.assertEqual(result["sigma"], statistics.pstdev([1, 2, 9, 10]))

    def test_each_migrated_campaign_matches_retained_git_input(self):
        for path in (ROOT / "site/reports/benchmark/data").glob("*/*-report-4.json"):
            with self.subTest(path=path.name):
                actual = json.loads(path.read_text())
                for source in actual["source"]["files"]:
                    raw = subprocess.check_output(
                        ["git", "show", source["commit"] + ":" + source["path"]],
                        cwd=ROOT,
                    )
                    self.assertEqual(hashlib.sha256(raw).hexdigest(), source["sha256"])
                    self.assertEqual(
                        subprocess.check_output(
                            [
                                "git",
                                "rev-parse",
                                source["commit"] + ":" + source["path"],
                            ],
                            cwd=ROOT,
                            text=True,
                        ).strip(),
                        source["blob"],
                    )
                first = actual["source"]["files"][0]
                raw = json.loads(
                    subprocess.check_output(
                        ["git", "show", first["commit"] + ":" + first["path"]], cwd=ROOT
                    )
                )
                if actual["provenance"]["benchmark"] == "sqlite":
                    for metric in actual["metrics"]:
                        stored = metric["sides"]["sc-runtime"]["runs"]
                        measured = raw["cases"][metric["id"]]["runs"]["sc-runtime"]
                        self.assertEqual(len(stored), len(measured))
                        for observed, sample in zip(stored, measured):
                            self.assertNotIn("interval_rates", observed)
                            self.assertEqual(
                                observed["value"],
                                statistics.median(sample["interval_rates"]),
                            )
                            for key in (
                                "repetition",
                                "execution_index",
                                "seconds",
                                "admitted",
                                "completed",
                                "rows_found",
                                "errors",
                                "interval_count",
                            ):
                                self.assertEqual(observed[key], sample[key])
                else:
                    cases = {case["kind"]: case for case in raw["cases"]}
                    for metric in actual["metrics"]:
                        kind, state = metric["id"].rsplit("-", 1)
                        self.assertEqual(
                            metric["sides"][kind]["samples"], cases[kind][state + "_ns"]
                        )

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
                subprocess.check_output(
                    ["git", "show", entry["commit"] + ":" + entry["path"]], cwd=ROOT
                )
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

    def test_only_sqlite_and_hook_are_reported(self):
        base = ROOT / "site/reports/benchmark"
        self.assertEqual(
            sorted(p.name for p in (base / "data").iterdir()), ["hook", "sqlite"]
        )
        self.assertEqual(
            sorted(p.name for p in (base / "pages").glob("*.json")),
            [
                "hook-benchmark-v0.5.0-rc.2.json",
                "hook-benchmark-v0.5.0.json",
                "index.json",
                "sqlite-benchmark-v0.5.0-rc.2.json",
                "sqlite-benchmark-v0.5.0.json",
            ],
        )
        main = json.loads((base / "pages/index.json").read_text())
        self.assertNotIn("monty-unavailable", json.dumps(main))
        self.assertEqual(
            {c["title"].split(" / ")[0] for c in main["charts"]}, {"sqlite", "hook"}
        )
        self.assertTrue((ROOT / "site/reports/benchmark-monty/README.md").is_file())

    def test_main_page_hook_is_warm_only_and_run_pages_keep_cold(self):
        base = ROOT / "site/reports/benchmark/pages"
        main = json.loads((base / "index.json").read_text())
        hook = [c for c in main["charts"] if c["title"].startswith("hook / ")]
        self.assertEqual(
            [c["title"] for c in hook],
            ["hook / monty-warm", "hook / python-warm", "hook / process-warm"],
        )
        for chart in hook:
            names = {s["name"] for s in chart["option"]["series"]}
            self.assertFalse(any("cold" in n for n in names))
        self.assertTrue(
            all(
                r["cells"][2].endswith("-warm")
                for r in main["recent"]
                if r["cells"][0] == "hook"
            )
        )
        run = json.loads((base / "hook-benchmark-v0.5.0-rc.2.json").read_text())
        for chart in run["charts"]:
            names = [
                s["name"]
                for s in chart["option"]["series"]
                if s["type"] == "candlestick"
            ]
            self.assertEqual([n.rsplit("-", 1)[1] for n in names], ["cold", "warm"])

    def test_what_is_tested_comes_from_config_on_every_page_and_chart(self):
        config = tomllib.loads((ROOT / "release/benchmark-report.toml").read_text())
        base = ROOT / "site/reports/benchmark"
        paths = [base / "pages/index.json", *(base / "data").glob("*/*-report-4.json")]
        for path in paths:
            page = json.loads(path.read_text())
            if "ui" not in page:
                continue
            with self.subTest(page=path.name):
                benchmarks = (
                    ["sqlite", "hook"]
                    if path.name == "index.json"
                    else [page["provenance"]["benchmark"]]
                )
                self.assertEqual(
                    [b["title"] for b in page["tested"]],
                    ["What is tested: " + b for b in benchmarks],
                )
                for block, name in zip(page["tested"], benchmarks):
                    self.assertEqual(
                        [r["value"] for r in block["rows"]],
                        [
                            config[name]["tested"][k]
                            for k in (
                                "operation",
                                "inputs",
                                "samples",
                                "metric",
                                "statistic",
                                "pass",
                                "host",
                            )
                        ],
                    )
                for chart in page["charts"]:
                    name = chart["title"].split(" / ")[0]
                    self.assertIn(config[name]["tested"]["statistic"], chart["tested"])
                    self.assertIn(
                        "Pass condition: " + config[name]["tested"]["pass"],
                        chart["tested"],
                    )
        self.assertIn("140,000", config["sqlite"]["tested"]["pass"])
        self.assertIn("24,000", config["sqlite"]["tested"]["pass"])
        self.assertIn("Reported only", config["hook"]["tested"]["pass"])

    def test_html_pages_are_self_contained(self):
        base = ROOT / "site/reports/benchmark"
        for path in [*base.glob("*.html"), *base.glob("preview/*/*.html")]:
            text = path.read_text()
            with self.subTest(page=str(path.relative_to(base))):
                self.assertNotIn("@@", text)
                self.assertNotRegex(text, r"<script[^>]+src=|<link[^>]+href=")
                self.assertNotIn("monty-unavailable", text)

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
                [i for i, p in enumerate(s["data"]) if p != "-"] for s in candles
            ]
            self.assertEqual(positions, [[0], [2]])
            dots = [s for s in chart["option"]["series"] if s["type"] == "scatter"]
            self.assertEqual(
                [[i for i, p in enumerate(s["data"]) if p != "-"] for s in dots],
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

    def test_python_provenance_distinguishes_recorded_and_attested(self):
        base = ROOT / "site/reports/benchmark"
        for campaign, release, recorded in (
            ("20261207T163836Z", "v0.5.0", True),
            ("20261208T073656Z", "v0.5.0-rc.2", False),
        ):
            data = json.loads(
                (base / f"data/hook/{campaign}-rand-m5-report-3.json").read_text()
            )
            python = data["provenance"]["python"]
            self.assertEqual(python["value"], "Python 3.9.6")
            self.assertEqual(python["classification"] == "recorded at run", recorded)
            page = json.loads(
                (base / f"pages/hook-benchmark-{release}.json").read_text()
            )
            fields = {
                row["label"]: row["value"] for row in page["sections"][0]["provenance"]
            }
            self.assertEqual(
                "attested at conversion (rand-m5)" in fields["Python"], not recorded
            )
            for label in page["ui"]["machine_labels"].values():
                self.assertIn("attested at conversion (rand-m5)", fields[label])

    def test_hook_recipes_route_to_internal_hook_campaign(self):
        import subprocess

        for recipe, flag in (
            ("benchmark", ""),
            ("benchmark-show", "--show"),
            ("benchmark-publish", "--publish"),
        ):
            result = subprocess.run(
                [
                    "just",
                    "--justfile",
                    "scripts/benchmark/justfile",
                    "--dry-run",
                    recipe,
                    "hook",
                ],
                cwd=ROOT,
                text=True,
                capture_output=True,
                check=True,
            )
            self.assertIn(
                "scripts/benchmark/hook/campaign.py" + (" " + flag if flag else ""),
                result.stderr,
            )
            root = subprocess.run(
                ["just", "--dry-run", recipe, "hook"],
                cwd=ROOT,
                text=True,
                capture_output=True,
                check=True,
            )
            self.assertIn(recipe + " hook", root.stderr)

    def test_public_pages_exclude_phase_b_render_benchmark(self):
        pages = list((ROOT / "site/reports/benchmark/pages").glob("*.json"))
        self.assertTrue(pages)
        for path in pages:
            data = json.loads(path.read_text())
            self.assertNotIn("monty · monty", data["title"].lower())
            self.assertFalse(
                any(link["href"].startswith("monty-") for link in data["links"])
            )
        hook = json.loads(
            (
                ROOT / "site/reports/benchmark/pages/hook-benchmark-v0.5.0.json"
            ).read_text()
        )
        self.assertTrue(
            any("monty" in chart["title"].lower() for chart in hook["charts"])
        )

    def test_untagged_campaign_stays_in_summary_without_run_page(self):
        base = ROOT / "site/reports/benchmark"
        summary = json.loads((base / "pages/index.json").read_text())
        self.assertFalse(
            any("unavailable" in link["href"] for link in summary["links"])
        )
        self.assertFalse(any(base.rglob("sqlite-unavailable.*")))
        points = [
            p
            for chart in summary["charts"]
            for series in chart["option"]["series"]
            for p in series.get("data", [])
            if isinstance(p, dict)
        ]
        self.assertTrue(
            any("20261206T001158Z-rand-m5" in p.get("tooltip", "") for p in points)
        )
