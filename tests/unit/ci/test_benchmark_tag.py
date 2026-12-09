"""Both benchmark campaigns must describe a tagged, unchanged build."""

import copy
import importlib.util
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "check_benchmark_tag", ROOT / "scripts/check_benchmark_tag.py"
)
GATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GATE)


class BenchmarkTagGateTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        self.root = base / "work"
        self.git("init", "--quiet", "--bare", str(base / "origin.git"), cwd=base)
        self.git("init", "--quiet", str(self.root), cwd=base)
        self.git("config", "user.name", "test")
        self.git("config", "user.email", "test@example.invalid")
        self.git("remote", "add", "origin", str(base / "origin.git"))
        self.write(".gitignore", "__pycache__/\n")
        self.write("Cargo.toml", '[workspace.package]\nversion = "1.2.3"\n')
        self.write(
            "release/publish-preflight.toml",
            '[[checks]]\nid = "benchmark-pass"\ntag = "benchmark-v1.2.3"\n',
        )
        for name in (
            "scripts/benchmark/thresholds.py",
            "release/benchmark-thresholds.toml",
            "scripts/benchmark/panel_data.py",
            "scripts/benchmark/source_state.py",
            "scripts/benchmark/hook/campaign.py",
            "scripts/benchmark/sqlite/evidence.py",
            "scripts/benchmark/sqlite/publish.py",
        ):
            dest = self.root / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, dest)
        self.measured = self.commit("measured source")

    def git(self, *args, cwd=None):
        return subprocess.run(
            ["git", *args],
            cwd=cwd or self.root,
            check=True,
            capture_output=True,
            text=True,
            timeout=60,
        ).stdout.strip()

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "--quiet", "-m", message)
        return self.git("rev-parse", "HEAD")

    def configure_tag(self, tag):
        self.write(
            "release/publish-preflight.toml",
            f'[[checks]]\nid = "benchmark-pass"\ntag = "{tag}"\n',
        )
        self.commit("configure benchmark tag")

    def tag(self, name="benchmark-v1.2.3"):
        self.git("tag", "-a", name, "-m", "measured", self.measured)
        self.git("push", "--quiet", "origin", name)

    def reports(
        self,
        sha=None,
        *,
        hook=True,
        sqlite=True,
        bad=None,
        hook_bad=None,
        tag="benchmark-v1.2.3",
        repetitions=11,
        commit=True,
    ):
        sha = sha or self.measured
        name = "20260101T000000Z-rand-m5"
        if hook:
            module = GATE.module_at(
                self.root, "test_hook", "scripts/benchmark/hook/campaign.py"
            )
            cases = []
            for kind in ("monty", "python", "process"):
                samples = [100_000] * 50
                cases.append(
                    dict(
                        kind=kind,
                        input={"n": 41},
                        output=[{"n": 42}],
                        cold_ns=samples,
                        warm_ns=samples,
                        cold_median_ms=0.1,
                        cold_p99_ms=0.1,
                        warm_median_ms=0.1,
                        warm_p99_ms=0.1,
                    )
                )
            payload = dict(
                schema=module.CAMPAIGN_SCHEMA,
                campaign_id=name,
                utc="2026-01-01T00:00:00Z",
                host="rand-m5",
                account="atmbench",
                controlled_host=True,
                git_sha=sha,
                benchmark_tag=tag,
                rustc="rustc 1.98.1 test",
                cargo_profile="release",
                harness="scripts/benchmark/hook/harness",
                status="MEASURED",
                report_html=name + ".html",
                cases=cases,
            )
            if hook_bad:
                hook_bad(payload)
            self.write(f"{GATE.REPORTS}/{name}.campaign.json", json.dumps(payload))
            self.write(
                f"{GATE.REPORTS}/{name}.html", module.render_campaign_html(payload)
            )
        if sqlite:
            mod = GATE.module_at(
                self.root, "test_sqlite", "scripts/benchmark/sqlite/evidence.py"
            )
            cases = {}
            samples = []
            for case in ("write", "transaction"):
                runs = {}
                for side in ("sc-runtime", "atm-core"):
                    rate = 140_000 if case == "write" else 24_000
                    if side == "atm-core":
                        rate -= 1_000
                    runs[side] = [
                        dict(
                            case=case,
                            side=side,
                            repetition=i,
                            execution_index=2 * i
                            + (
                                int(side == "atm-core")
                                if i % 2 == 0
                                else int(side == "sc-runtime")
                            ),
                            admitted=100,
                            completed=100,
                            rows_found=100,
                            errors=0,
                            seconds=20.0,
                            interval_count=10,
                            interval_rates=[rate] * 10,
                        )
                        for i in range(repetitions)
                    ]
                    samples.extend(runs[side])
                rates = {
                    side: [statistics.median(x["interval_rates"]) for x in runs[side]]
                    for side in runs
                }
                cases[case] = {
                    "runs": runs,
                    "rates": rates,
                    "medians": {side: statistics.median(rates[side]) for side in rates},
                }
            raw = dict(
                host="rand-m5",
                account="atmbench",
                controlled_host=True,
                commits={"sc-runtime": sha, "atm-core": mod.REFERENCE},
                passed=True,
                cases=cases,
            )
            raw_path = "docs/benchmarks/phase-h/sqlite-write-results/20260101T000000Z-rand-m5/campaign.json"
            sample_path = str(Path(raw_path).with_name("samples.jsonl"))
            self.write(raw_path, json.dumps(raw))
            self.write(sample_path, "".join(json.dumps(row) + "\n" for row in samples))
            payload = {
                **copy.deepcopy(raw),
                "git_sha": sha,
                "benchmark_tag": tag,
                "raw_campaign": raw_path,
                "raw_samples": sample_path,
                "status": "PASS",
                "report_html": name + ".html",
            }
            if bad:
                bad(payload)
                for case in payload["cases"].values():
                    for side in case["runs"]:
                        case["rates"][side] = [
                            statistics.median(x["interval_rates"])
                            for x in case["runs"][side]
                        ]
                        case["medians"][side] = statistics.median(case["rates"][side])
            report = {
                key: value
                for key, value in payload.items()
                if key not in ("cases", "raw_campaign", "raw_samples")
            }
            report["cases"] = {
                case: {
                    "medians": data["medians"],
                    "sample_count": {
                        side: len(data["runs"][side])
                        for side in ("sc-runtime", "atm-core")
                    },
                    "zero_errors": all(
                        row["errors"] == 0 for row in data["runs"]["sc-runtime"]
                    ),
                    "equal_rows": all(
                        row["admitted"] == row["completed"] == row["rows_found"]
                        for row in data["runs"]["sc-runtime"]
                    ),
                }
                for case, data in payload["cases"].items()
            }
            self.write(
                f"{GATE.SQLITE_REPORTS}/{name}.campaign.json", json.dumps(report)
            )
            medians = {
                case: data["medians"]["sc-runtime"]
                for case, data in report["cases"].items()
            }
            panel = {
                "kind": "sqlite",
                "release": tag,
                "run": {
                    "title": name,
                    "verdict": "PASS",
                    "provenance": {
                        "commit": sha,
                        "tag": tag,
                        "machine": "rand-m5",
                        "account": "atmbench",
                        "profile": "release",
                    },
                    "rows": [
                        {
                            "cells": [
                                series + " / test",
                                "",
                                "",
                                "",
                                "",
                                "",
                                "",
                                str(repetitions),
                            ]
                        }
                        for series in medians
                    ],
                },
                "charts": [
                    {
                        "data": {
                            "points": [
                                {"series": series, "median": median}
                                for series, median in medians.items()
                            ]
                        }
                    }
                ],
            }
            self.write(
                f"site/reports/benchmark/data/sqlite-{name}.json", json.dumps(panel)
            )
            try:
                rendered = mod.render(report, mod.validate_report(report, sha))
            except ValueError:
                rendered = "invalid test fixture"
            self.write(f"{GATE.SQLITE_REPORTS}/{name}.html", rendered)
        if commit:
            self.commit("benchmark evidence")

    def test_summary_reports_pass_without_committed_raw_measurements(self):
        self.tag()
        self.reports(repetitions=11, commit=False)
        name = "20260101T000000Z-rand-m5"
        hook_path = self.root / GATE.REPORTS / f"{name}.campaign.json"
        hook = json.loads(hook_path.read_text())
        for case in hook["cases"]:
            for state in ("cold", "warm"):
                case[f"{state}_count"] = len(case.pop(f"{state}_ns"))
        hook["status"] = "PASS"
        hook_path.write_text(json.dumps(hook))
        hook_module = GATE.module_at(
            self.root, "summary_hook", "scripts/benchmark/hook/campaign.py"
        )
        (hook_path.with_name(name + ".html")).write_text(
            hook_module.render_campaign_html(hook)
        )
        sqlite_path = self.root / GATE.SQLITE_REPORTS / f"{name}.campaign.json"
        sqlite = json.loads(sqlite_path.read_text())
        raw = self.root / "docs/benchmarks/phase-h/sqlite-write-results" / name
        shutil.rmtree(raw)
        for kind, report, medians in (
            (
                "hook",
                hook,
                {
                    f"{case['kind']}-{state}": case[f"{state}_median_ms"]
                    for case in hook["cases"]
                    for state in ("cold", "warm")
                },
            ),
            (
                "sqlite",
                sqlite,
                {
                    case: data["medians"]["sc-runtime"]
                    for case, data in sqlite["cases"].items()
                },
            ),
        ):
            count = 50 if kind == "hook" else 11
            panel = {
                "kind": kind,
                "release": "benchmark-v1.2.3",
                "run": {
                    "title": name,
                    "verdict": "PASS",
                    "provenance": {
                        "commit": self.measured,
                        "tag": "benchmark-v1.2.3",
                        "machine": "rand-m5",
                        "account": "atmbench",
                        "profile": "release",
                    },
                    "rows": [
                        {
                            "cells": [
                                series + " / test",
                                "",
                                "",
                                "",
                                "",
                                "",
                                "",
                                str(count),
                            ]
                        }
                        for series in medians
                    ],
                },
                "charts": [
                    {
                        "data": {
                            "points": [
                                {"series": series, "median": median}
                                for series, median in medians.items()
                            ]
                        }
                    }
                ],
            }
            self.write(
                f"site/reports/benchmark/data/{kind}-{name}.json", json.dumps(panel)
            )
        self.commit("summary-only benchmark evidence")
        self.assertIn(self.measured, GATE.check(self.root))
        self.assertFalse(raw.exists())

    def test_panel_values_must_match_retained_sqlite_report(self):
        for field, reason in (
            ("median", "panel median differs from report"),
            ("count", "panel sample count differs from report"),
        ):
            with self.subTest(field=field):
                self.setUp()
                self.tag()
                self.reports(commit=False)
                path = (
                    self.root
                    / "site/reports/benchmark/data/sqlite-20260101T000000Z-rand-m5.json"
                )
                panel = json.loads(path.read_text())
                if field == "median":
                    panel["charts"][0]["data"]["points"][0]["median"] += 1
                else:
                    panel["run"]["rows"][0]["cells"][7] = "10"
                path.write_text(json.dumps(panel))
                self.commit("benchmark evidence with mismatched panel")
                self.refused(reason)

    def refused(self, reason):
        with self.assertRaisesRegex(GATE.GateError, reason):
            GATE.check(self.root)

    def publish_from_temp(self, raw: Path, *, tag: str | None = None):
        target = self.root.parent / "sc-runtime-benchmarks/sqlite" / raw.parent.name
        target.mkdir(parents=True)
        shutil.copyfile(raw, target / "campaign.json")
        shutil.copyfile(raw.with_name("samples.jsonl"), target / "samples.jsonl")
        env = {**os.environ, "TMPDIR": str(self.root.parent)}
        if tag is not None:
            env["SC_BENCHMARK_TAG"] = tag
        return subprocess.run(
            [
                "python3",
                str(self.root / "scripts/benchmark/sqlite/publish.py"),
                str(target / "campaign.json"),
            ],
            check=False,
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )

    def test_pass_with_non_material_changes(self):
        self.tag()
        self.reports()
        self.write(".github/workflows/release.yml", "changed")
        self.commit("workflow")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_tag_comes_only_from_config(self):
        with patch.dict("os.environ", {"SC_BENCHMARK_TAG": "benchmark-v9.8.7"}):
            self.assertEqual(GATE.benchmark_tag(self.root), "benchmark-v1.2.3")
        self.configure_tag("any-immutable-tag")
        self.assertEqual(GATE.benchmark_tag(self.root), "any-immutable-tag")

    def test_selected_tag_requires_its_own_matching_evidence(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.tag(selected)
        self.reports(tag=selected)
        self.write(
            "release/publish-preflight.toml",
            f'[[checks]]\nid = "benchmark-pass"\ntag = "{selected}"\n',
        )
        self.commit("configure benchmark tag")
        with patch.dict("os.environ", {"SC_BENCHMARK_TAG": "benchmark-v1.2.3"}):
            self.assertIn(self.measured, GATE.check(self.root))
            self.assertIn(self.measured, GATE.check(self.root))

    def test_cli_selects_tag_without_trusting_environment(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.write(
            "release/publish-preflight.toml",
            f'[[checks]]\nid = "benchmark-pass"\ntag = "{selected}"\n',
        )
        self.commit("configure benchmark tag")
        self.tag(selected)
        self.reports(tag=selected)
        script = self.root / "scripts/check_benchmark_tag.py"
        shutil.copyfile(ROOT / "scripts/check_benchmark_tag.py", script)
        env = {**os.environ, "SC_BENCHMARK_TAG": selected}
        explicit = subprocess.run(
            ["python3", str(script)],
            check=False,
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertEqual(explicit.returncode, 0, explicit.stderr)
        configured = subprocess.run(
            ["python3", str(script)],
            check=False,
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertEqual(configured.returncode, 0, configured.stderr)

    def test_selected_tag_rejects_default_tagged_evidence(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.configure_tag(selected)
        self.tag(selected)
        self.reports()
        with self.assertRaisesRegex(GATE.GateError, "wrong provenance or profile"):
            GATE.check(self.root)

    def test_selected_tag_rejects_default_sqlite_metadata(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.configure_tag(selected)
        self.tag(selected)
        self.reports(
            tag=selected, bad=lambda p: p.update(benchmark_tag="benchmark-v1.2.3")
        )
        with self.assertRaisesRegex(
            GATE.GateError, "SQLite report has wrong benchmark tag"
        ):
            GATE.check(self.root)

    def test_recorders_write_configured_tag(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.configure_tag(selected)
        hook = GATE.module_at(
            self.root, "selected_hook", "scripts/benchmark/hook/campaign.py"
        )
        cases = [
            {
                "kind": kind,
                "input": {"n": 41},
                "output": [{"n": 42}],
                "cold_ns": [100_000] * 50,
                "warm_ns": [100_000] * 50,
            }
            for kind in ("monty", "python3.11", "python3.15", "process")
        ]
        with (
            patch.dict("os.environ", {"SC_BENCHMARK_TAG": "benchmark-v1.2.3"}),
            patch.object(hook, "ROOT", self.root),
            patch.object(hook, "REPORT_DIR", self.root / GATE.REPORTS),
            patch.object(hook, "assert_gate_host", return_value="rand-m5"),
            patch.object(hook, "require_clean_source"),
            patch.object(
                hook.shutil, "which", side_effect=lambda name: "/mock/" + name
            ),
            patch.object(
                hook,
                "command",
                side_effect=[self.measured, "rustc 1.98.1 test", "test-branch"],
            ),
            patch.object(
                hook.subprocess,
                "run",
                side_effect=[
                    SimpleNamespace(returncode=0, stdout="Python 3.11.0", stderr=""),
                    SimpleNamespace(returncode=0, stdout="Python 3.15.0", stderr=""),
                    SimpleNamespace(
                        returncode=0, stdout=json.dumps({"cases": cases}), stderr=""
                    ),
                ],
            ),
        ):
            payload = hook.run_campaign()
        written = next((self.root / GATE.REPORTS).glob("*.campaign.json"))
        retained = json.loads(written.read_text())
        self.assertEqual(retained["benchmark_tag"], selected)
        for case in retained["cases"]:
            self.assertNotIn("cold_ns", case)
            self.assertNotIn("warm_ns", case)
            self.assertEqual((case["cold_count"], case["warm_count"]), (50, 50))
        self.assertEqual(payload["benchmark_tag"], selected)
        self.assertEqual(payload["status"], "PASS")
        panel_path = next(
            (self.root / "site/reports/benchmark/data").glob("hook-*.json")
        )
        panel = json.loads(panel_path.read_text())
        points = [
            point for chart in panel["charts"] for point in chart["data"]["points"]
        ]
        self.assertEqual(
            {point["series"]: point["ceiling"] for point in points},
            {
                "monty-cold": 0.5,
                "monty-warm": 0.25,
                "python3.11-cold": 60.0,
                "python3.11-warm": 60.0,
                "python3.15-cold": 60.0,
                "python3.15-warm": 60.0,
                "process-cold": 8.0,
                "process-warm": 8.0,
            },
        )
        self.assertTrue(all(point["status"] == "PASS" for point in points))

        self.reports(hook=False, tag=selected)
        raw = (
            self.root
            / "docs/benchmarks/phase-h/sqlite-write-results/20260101T000000Z-rand-m5/campaign.json"
        )
        reports = self.root / GATE.SQLITE_REPORTS
        for path in reports.glob("20260101T000000Z-rand-m5.*"):
            path.unlink()
        result = self.publish_from_temp(raw, tag=selected)
        self.assertEqual(result.returncode, 0, result.stderr)
        twin = json.loads(
            (reports / "20260101T000000Z-rand-m5.campaign.json").read_text()
        )
        self.assertEqual(twin["benchmark_tag"], selected)
        self.assertNotIn("raw_campaign", twin)
        self.assertNotIn("raw_samples", twin)
        for case in twin["cases"].values():
            self.assertNotIn("runs", case)
            self.assertNotIn("rates", case)

    def test_publish_rejects_repository_raw_path(self):
        self.reports(hook=False)
        raw = (
            self.root
            / "docs/benchmarks/phase-h/sqlite-write-results/20260101T000000Z-rand-m5/campaign.json"
        )
        result = subprocess.run(
            [
                "python3",
                str(self.root / "scripts/benchmark/sqlite/publish.py"),
                str(raw),
            ],
            check=False,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("outside benchmark measurement locations", result.stderr)

    def test_selected_tag_rejects_missing_wrong_source_and_stale(self):
        selected = "benchmark-v1.2.3-rc.2"
        for case in ("missing", "wrong_source", "stale"):
            with self.subTest(case=case):
                self.setUp()
                self.configure_tag(selected)
                self.tag(selected)
                if case != "missing":
                    self.reports(
                        "0" * 40 if case == "wrong_source" else None, tag=selected
                    )
                if case == "stale":
                    self.write("crates/a/src/lib.rs", "changed")
                    self.commit("material change")
                reason = (
                    "measured paths changed"
                    if case == "stale"
                    else "no committed campaign"
                )
                with self.assertRaisesRegex(GATE.GateError, reason):
                    GATE.check(self.root)

    def test_missing_and_unpushed_tag_fail(self):
        self.reports()
        self.refused("missing on origin")
        self.git("tag", "benchmark-v1.2.3", self.measured)
        self.refused("missing on origin")

    def test_missing_each_campaign_fails(self):
        for hook, sqlite, missing in (
            (False, True, "benchmark-hook"),
            (True, False, "benchmark-sqlite"),
        ):
            with self.subTest(missing=missing):
                self.setUp()
                self.tag()
                self.reports(hook=hook, sqlite=sqlite)
                self.refused(missing)

    def test_wrong_source_and_uncommitted_campaign_fail(self):
        self.tag()
        self.reports("0" * 40)
        self.refused("no committed campaign")

    def test_published_failed_sqlite_campaign_fails_the_gate(self):
        self.tag()
        self.reports()
        prefix = "docs/benchmarks/phase-h/sqlite-write-results"
        raw = json.loads(
            (self.root / prefix / "20260101T000000Z-rand-m5/campaign.json").read_text()
        )
        raw["passed"] = False
        failed = self.root / prefix / "20260102T000000Z-rand-m5/campaign.json"
        self.write(str(failed.relative_to(self.root)), json.dumps(raw))
        shutil.copyfile(
            self.root / prefix / "20260101T000000Z-rand-m5/samples.jsonl",
            failed.with_name("samples.jsonl"),
        )
        result = self.publish_from_temp(failed)
        self.assertEqual(result.returncode, 0, result.stderr)
        twin = json.loads(
            (
                self.root
                / GATE.SQLITE_REPORTS
                / "20260102T000000Z-rand-m5.campaign.json"
            ).read_text()
        )
        self.assertEqual(
            (twin["status"], twin["error"]), ("FAIL", "SQLite campaign did not pass")
        )
        page = (
            self.root / GATE.SQLITE_REPORTS / "20260102T000000Z-rand-m5.html"
        ).read_text()
        self.assertIn("<strong>FAIL</strong>: SQLite campaign did not pass", page)
        self.assertNotIn("zero errors", page)
        self.commit("failed campaign")
        self.refused("did not pass")

    def test_uncommitted_campaign_is_not_accepted(self):
        self.tag()
        self.write(
            f"{GATE.REPORTS}/20260101T000000Z-rand-m5.campaign.json",
            json.dumps({"git_sha": self.measured}),
        )
        self.refused("evidence must be committed")

    def test_hook_missing_measurement_or_wrong_output_fails(self):
        def missing(p):
            p["cases"][0]["cold_ns"].pop()

        def output(p):
            p["cases"][0]["output"] = [{"n": 43}]

        for mutation, reason in (
            (missing, "invalid cold samples"),
            (output, "input/output mismatch"),
        ):
            with self.subTest(reason=reason):
                self.setUp()
                self.tag()
                self.reports(hook_bad=mutation)
                self.refused(reason)

    def test_changed_material_path_fails(self):
        for name in (
            "crates/a/src/lib.rs",
            "crates/a/Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            "scripts/benchmark/change.py",
        ):
            with self.subTest(name=name):
                self.setUp()
                self.tag()
                self.reports()
                self.write(name, "changed")
                self.commit("material change")
                self.refused("measured paths changed")

    def test_non_ancestor_tag_fails(self):
        self.git("checkout", "--orphan", "other")
        self.git("rm", "-rf", "--quiet", ".")
        self.write("Cargo.toml", '[workspace.package]\nversion = "1.2.3"\n')
        self.write(
            "release/publish-preflight.toml",
            '[[checks]]\nid = "benchmark-pass"\ntag = "benchmark-v1.2.3"\n',
        )
        self.commit("unrelated")
        self.tag()
        self.refused("not an ancestor")

    def test_sqlite_exact_median_floors_pass(self):
        self.tag()
        self.reports()
        payload = json.loads(
            (
                self.root
                / GATE.SQLITE_REPORTS
                / "20260101T000000Z-rand-m5.campaign.json"
            ).read_text()
        )
        for case, floor in (("write", 140_000), ("transaction", 24_000)):
            self.assertEqual(payload["cases"][case]["medians"]["sc-runtime"], floor)
        self.assertIn(self.measured, GATE.check(self.root))

    def test_eleven_repetitions_pass_the_evidence_gate(self):
        self.tag()
        self.reports(repetitions=11)
        self.assertIn(self.measured, GATE.check(self.root))

    def test_sqlite_floor_reference_and_errors_fail(self):
        def below_write_floor(p):
            for x in p["cases"]["write"]["runs"]["sc-runtime"]:
                x["interval_rates"] = [139_999] * 10

        def below_transaction_floor(p):
            for x in p["cases"]["transaction"]["runs"]["sc-runtime"]:
                x["interval_rates"] = [23_999] * 10

        def errors(p):
            p["cases"]["write"]["runs"]["sc-runtime"][0]["errors"] = 1

        def mismatch(p):
            p["cases"]["write"]["runs"]["sc-runtime"][0]["rows_found"] = 99

        for change, reason in (
            (below_write_floor, "below 140000"),
            (below_transaction_floor, "below 24000"),
            (errors, "lacks eleven valid paired runs"),
            (mismatch, "lacks eleven valid paired runs"),
        ):
            with self.subTest(reason=reason):
                self.setUp()
                self.tag()
                self.reports(bad=change)
                self.refused(reason)

    def test_reference_results_do_not_decide_sqlite_verdict(self):
        self.tag()
        self.reports()
        payload = json.loads(
            (
                self.root
                / GATE.SQLITE_REPORTS
                / "20260101T000000Z-rand-m5.campaign.json"
            ).read_text()
        )
        for case in ("write", "transaction"):
            payload["cases"][case]["medians"]["atm-core"] = 200_000
        module = GATE.module_at(
            self.root, "sqlite_reference_check", "scripts/benchmark/sqlite/evidence.py"
        )
        self.assertEqual(
            module.validate_report(payload, self.measured)["write"]["sc-runtime"],
            140_000,
        )

    def test_hook_ceilings_are_inclusive_and_apply_only_to_median(self):
        self.tag()
        self.reports()
        payload = json.loads(
            (
                self.root / GATE.REPORTS / "20260101T000000Z-rand-m5.campaign.json"
            ).read_text()
        )
        hook = GATE.module_at(
            self.root, "hook_threshold_check", "scripts/benchmark/hook/campaign.py"
        )
        for kind, state, ceiling_ns in (
            ("monty", "cold", 500_000),
            ("monty", "warm", 250_000),
            ("python", "cold", 60_000_000),
            ("python", "warm", 60_000_000),
            ("process", "cold", 8_000_000),
            ("process", "warm", 8_000_000),
        ):
            with self.subTest(kind=kind, state=state):
                at_limit = copy.deepcopy(payload)
                case = next(item for item in at_limit["cases"] if item["kind"] == kind)
                case[f"{state}_ns"] = [ceiling_ns] * 49 + [ceiling_ns * 2]
                case[f"{state}_median_ms"], case[f"{state}_p99_ms"] = hook.percentiles(
                    case[f"{state}_ns"]
                )
                hook.validate_gate(at_limit)
                case[f"{state}_ns"] = [ceiling_ns + 1] * 50
                case[f"{state}_median_ms"], case[f"{state}_p99_ms"] = hook.percentiles(
                    case[f"{state}_ns"]
                )
                with self.assertRaisesRegex(hook.CampaignError, "median exceeds"):
                    hook.validate_gate(at_limit)

    def test_versioned_hook_cases_have_independent_ceilings(self):
        self.tag()
        self.reports()
        payload = json.loads(
            (
                self.root / GATE.REPORTS / "20260101T000000Z-rand-m5.campaign.json"
            ).read_text()
        )
        legacy = next(case for case in payload["cases"] if case["kind"] == "python")
        payload["cases"].remove(legacy)
        for version in ("3.11", "3.15"):
            case = copy.deepcopy(legacy)
            case["kind"] = "python" + version
            payload["cases"].append(case)
        hook = GATE.module_at(
            self.root, "versioned_hook", "scripts/benchmark/hook/campaign.py"
        )
        hook.validate_gate(payload)
        for version in ("3.11", "3.15"):
            for state in ("cold", "warm"):
                with self.subTest(version=version, state=state):
                    candidate = copy.deepcopy(payload)
                    case = next(
                        c for c in candidate["cases"] if c["kind"] == "python" + version
                    )
                    case[f"{state}_ns"] = [60_000_000] * 50
                    case[f"{state}_median_ms"], case[f"{state}_p99_ms"] = (
                        hook.percentiles(case[f"{state}_ns"])
                    )
                    hook.validate_gate(candidate)
                    case[f"{state}_ns"] = [60_000_001] * 50
                    case[f"{state}_median_ms"], case[f"{state}_p99_ms"] = (
                        hook.percentiles(case[f"{state}_ns"])
                    )
                    with self.assertRaisesRegex(hook.CampaignError, "median exceeds"):
                        hook.validate_gate(candidate)

    def test_required_interpreter_missing_or_wrong_version(self):
        hook = GATE.module_at(
            self.root, "hook_pythons", "scripts/benchmark/hook/campaign.py"
        )
        with (
            patch.dict("os.environ", {"SC_BENCH_PYTHON_3_11": "/missing/python"}),
            patch.object(hook.shutil, "which", return_value=None),
        ):
            with self.assertRaisesRegex(hook.CampaignError, "python3.11 not found"):
                hook.python_interpreters()
        with (
            patch.object(hook.shutil, "which", return_value="/wrong/python"),
            patch.object(
                hook.subprocess,
                "run",
                return_value=SimpleNamespace(stdout="Python 3.9.0", stderr=""),
            ),
        ):
            with self.assertRaisesRegex(hook.CampaignError, "expected Python 3.11"):
                hook.python_interpreters()

    def test_hook_host_validation_keeps_the_local_override(self):
        hook = GATE.module_at(
            self.root, "hook_host_check", "scripts/benchmark/hook/campaign.py"
        )
        with patch.dict("os.environ", {"SC_BENCH_GATE_ALLOW_ANY_HOST": "0"}):
            self.assertEqual(hook.assert_gate_host("rand-m5"), "rand-m5")
            with self.assertRaises(hook.GateHostError):
                hook.assert_gate_host("other-host")
        with patch.dict("os.environ", {"SC_BENCH_GATE_ALLOW_ANY_HOST": "1"}):
            self.assertEqual(hook.assert_gate_host("other-host"), "other-host")


if __name__ == "__main__":
    unittest.main()
