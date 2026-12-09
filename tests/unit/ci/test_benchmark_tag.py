"""Both benchmark campaigns must describe a tagged, unchanged build."""

import copy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import tomllib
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
        for name in (
            "scripts/benchmark/report_data.py",
            "scripts/reports/benchmark/pages.py",
            "release/benchmark-report.toml",
            "release/benchmark-provenance/rand-m5-20261208.json",
            "scripts/benchmark/check_gate.py",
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
    ):
        sha = sha or self.measured
        name = "20260101T000000Z-rand-m5"
        if hook:
            module = GATE.module_at(
                self.root, "test_hook", "scripts/benchmark/hook/campaign.py"
            )
            cases = []
            for kind in ("monty", "python", "process"):
                samples = [100_000 if kind == "monty" else 1_000_000] * 50
                cases.append(
                    dict(
                        kind=kind,
                        input={"n": 41},
                        output=[{"n": 42}],
                        cold_ns=samples,
                        warm_ns=samples,
                        cold_median_ms=statistics.median(samples) / 1_000_000,
                        cold_p99_ms=samples[-1] / 1_000_000,
                        warm_median_ms=statistics.median(samples) / 1_000_000,
                        warm_p99_ms=samples[-1] / 1_000_000,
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
                        for i in range(10)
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
                rustc="rustc 1.98.1 test",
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
            if bad:
                raw = {
                    k: v
                    for k, v in payload.items()
                    if k
                    not in {
                        "git_sha",
                        "raw_campaign",
                        "raw_samples",
                        "status",
                        "report_html",
                        "benchmark_tag",
                        "error",
                    }
                }
                self.write(raw_path, json.dumps(raw))
                rows = [
                    r
                    for c in raw["cases"].values()
                    for side in c["runs"].values()
                    for r in side
                ]
                self.write(sample_path, "".join(json.dumps(r) + "\n" for r in rows))
            self.write(
                f"{GATE.SQLITE_REPORTS}/{name}.campaign.json", json.dumps(payload)
            )
            try:
                rendered = mod.render(payload, mod.validate(payload, sha))
            except ValueError:
                rendered = "invalid test fixture"
            self.write(f"{GATE.SQLITE_REPORTS}/{name}.html", rendered)
        self.commit("benchmark evidence")
        self.publish_data()

    def publish_data(self):
        converter = GATE.module_at(
            self.root, "test_converter", "scripts/benchmark/report_data.py"
        )
        config = tomllib.loads(
            (self.root / "release/benchmark-report.toml").read_text()
        )
        commit = self.git("rev-parse", "HEAD")
        for benchmark, directory in (
            ("hook", GATE.REPORTS),
            ("sqlite", GATE.SQLITE_REPORTS),
        ):
            for path in (self.root / directory).glob("*.campaign.json"):
                name = path.name.removesuffix(".campaign.json")
                target = f"site/reports/benchmark/data/{benchmark}/{name}.json"
                if (self.root / target).exists():
                    continue
                raw = json.loads(path.read_text())
                raw["format"] = 1 if benchmark == "sqlite" else None
                result = converter.build_report(raw, benchmark, name, config)
                result["revision"] = 3
                paths = [str(path.relative_to(self.root))]
                if raw.get("raw_campaign"):
                    paths += [raw["raw_campaign"], raw["raw_samples"]]
                result["source"] = {
                    "files": [
                        {
                            "commit": commit,
                            "path": item,
                            "blob": self.git("rev-parse", f"{commit}:{item}"),
                            "sha256": hashlib.sha256(
                                subprocess.check_output(
                                    ["git", "show", f"{commit}:{item}"], cwd=self.root
                                )
                            ).hexdigest(),
                        }
                        for item in paths
                    ]
                }
                self.write(target, json.dumps(result))
        self.commit("report data")

    def refused(self, reason):
        with self.assertRaisesRegex(GATE.GateError, reason):
            GATE.check(self.root)

    def test_pass_with_non_material_changes(self):
        self.tag()
        self.reports()
        self.write(".github/workflows/release.yml", "changed")
        self.commit("workflow")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_archived_source_deletion_keeps_recorded_report_valid(self):
        self.tag()
        self.reports()
        source = f"{GATE.REPORTS}/20260101T000000Z-rand-m5.campaign.json"
        self.git("rm", "--", source)
        self.commit("archive raw source")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_published_report_deletion_is_refused(self):
        self.tag()
        self.reports()
        report = "site/reports/benchmark/data/hook/20260101T000000Z-rand-m5.json"
        self.git("rm", "--", report)
        self.commit("delete published report")
        with self.assertRaisesRegex(GATE.GateError, "changed after publication"):
            GATE.require_added_after(self.root, self.measured, report)
        self.refused("no committed campaign")

    def test_tag_selector_precedence_and_validation(self):
        with patch.dict("os.environ", {"SC_BENCHMARK_TAG": "benchmark-v1.2.3-rc.2"}):
            self.assertEqual(GATE.benchmark_tag(self.root), "benchmark-v1.2.3-rc.2")
            self.assertEqual(
                GATE.benchmark_tag(self.root, "benchmark-v1.2.3"), "benchmark-v1.2.3"
            )
            self.assertEqual(
                GATE.benchmark_tag(self.root, use_env=False), "benchmark-v1.2.3"
            )
        for value in (
            "",
            "benchmark-v1.2.4-rc.2",
            "benchmark-v1.2.3-rc.foo",
            "benchmark-v1.2.3-extra",
        ):
            with (
                self.subTest(value=value),
                patch.dict("os.environ", {"SC_BENCHMARK_TAG": value}),
            ):
                with self.assertRaises(ValueError):
                    GATE.benchmark_tag(self.root)
                with self.assertRaises(GATE.GateError):
                    GATE.check(self.root, value)

    def test_selected_tag_requires_its_own_matching_evidence(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.tag(selected)
        self.reports(tag=selected)
        with patch.dict("os.environ", {"SC_BENCHMARK_TAG": "benchmark-v1.2.3"}):
            self.assertIn(self.measured, GATE.check(self.root, selected))
            self.refused("missing on origin")

    def test_cli_selects_tag_without_trusting_environment(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.tag(selected)
        self.reports(tag=selected)
        script = self.root / "scripts/check_benchmark_tag.py"
        shutil.copyfile(ROOT / "scripts/check_benchmark_tag.py", script)
        env = {**os.environ, "SC_BENCHMARK_TAG": selected}
        explicit = subprocess.run(
            ["python3", str(script), "--tag", selected],
            check=False,
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertEqual(explicit.returncode, 0, explicit.stderr)
        default = subprocess.run(
            ["python3", str(script)],
            check=False,
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertNotEqual(default.returncode, 0)
        self.assertIn("benchmark-v1.2.3 is missing on origin", default.stderr)

    def test_selected_tag_rejects_default_tagged_evidence(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.tag(selected)
        self.reports()
        with self.assertRaisesRegex(GATE.GateError, "wrong provenance or profile"):
            GATE.check(self.root, selected)

    def test_selected_tag_rejects_default_sqlite_metadata(self):
        selected = "benchmark-v1.2.3-rc.2"
        self.tag(selected)
        self.reports(
            tag=selected, bad=lambda p: p.update(benchmark_tag="benchmark-v1.2.3")
        )
        with self.assertRaisesRegex(
            GATE.GateError, "sqlite campaign has wrong provenance or profile"
        ):
            GATE.check(self.root, selected)

    def test_recorders_write_selected_tag(self):
        selected = "benchmark-v1.2.3-rc.2"
        hook = GATE.module_at(
            self.root, "selected_hook", "scripts/benchmark/hook/campaign.py"
        )
        cases = []
        for kind, interpreter in (
            ("monty", None),
            ("python", "/python3.11"),
            ("python", "/python3.15"),
            ("process", None),
        ):
            samples = [100_000 if kind == "monty" else 1_000_000] * 50
            cases.append(
                {
                    "kind": kind,
                    "interpreter": interpreter,
                    "input": {"n": 41},
                    "output": [{"n": 42}],
                    "cold_ns": samples,
                    "warm_ns": samples,
                }
            )
        with (
            patch.dict("os.environ", {"SC_BENCHMARK_TAG": selected}),
            patch.object(hook, "ROOT", self.root),
            patch.object(hook, "REPORT_DIR", self.root / GATE.REPORTS),
            patch.object(hook, "assert_gate_host", return_value="rand-m5"),
            patch.object(hook, "require_clean_source"),
            patch.object(
                hook,
                "python_interpreter",
                side_effect=[
                    {"interpreter": "/python3.11", "version": "Python 3.11.0"},
                    {"interpreter": "/python3.15", "version": "Python 3.15.0"},
                ],
            ),
            patch.object(
                hook, "command", side_effect=[self.measured, "rustc 1.98.1 test"]
            ),
            patch.object(
                hook.subprocess,
                "run",
                return_value=SimpleNamespace(
                    returncode=0, stdout=json.dumps({"cases": cases})
                ),
            ),
        ):
            payload = hook.run_campaign()
        written = next(
            (self.root / "site/reports/benchmark/data/hook").glob("*-report-4.json")
        )
        self.assertEqual(
            json.loads(written.read_text())["provenance"]["benchmark_tag"], selected
        )
        self.assertEqual(payload["benchmark_tag"], selected)

        self.reports(hook=False, tag=selected)
        raw = (
            self.root
            / "docs/benchmarks/phase-h/sqlite-write-results/20260101T000000Z-rand-m5/campaign.json"
        )
        reports = self.root / GATE.SQLITE_REPORTS
        for path in reports.glob("20260101T000000Z-rand-m5.*"):
            path.unlink()
        result = subprocess.run(
            [
                "python3",
                str(self.root / "scripts/benchmark/sqlite/publish.py"),
                str(raw),
            ],
            check=False,
            env={**os.environ, "SC_BENCHMARK_TAG": selected},
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        twin = json.loads(
            (reports / "20260101T000000Z-rand-m5.campaign.json").read_text()
        )
        self.assertEqual(twin["benchmark_tag"], selected)

    def test_selected_tag_rejects_missing_wrong_source_and_stale(self):
        selected = "benchmark-v1.2.3-rc.2"
        for case in ("missing", "wrong_source", "stale"):
            with self.subTest(case=case):
                self.setUp()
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
                    GATE.check(self.root, selected)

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
        subprocess.run(
            [
                "python3",
                str(self.root / "scripts/benchmark/sqlite/publish.py"),
                str(failed),
            ],
            check=True,
            capture_output=True,
            text=True,
            timeout=60,
        )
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
        self.publish_data()
        self.assertIn(self.measured, GATE.check(self.root))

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

    def test_hook_gate_checks_each_median_but_not_p99(self):
        module = GATE.module_at(
            self.root, "test_hook_medians", "scripts/benchmark/hook/campaign.py"
        )
        self.reports(sqlite=False)
        path = self.root / GATE.REPORTS / "20260101T000000Z-rand-m5.campaign.json"
        baseline = json.loads(path.read_text())
        python_case = next(c for c in baseline["cases"] if c["kind"] == "python")
        baseline["format"] = 2
        baseline["python"] = [
            {"interpreter": name, "version": "Python " + version}
            for name, version in (("python3.11", "3.11.0"), ("python3.15", "3.15.0"))
        ]
        baseline["cases"] = [c for c in baseline["cases"] if c["kind"] != "python"] + [
            dict(python_case, interpreter=name) for name in ("python3.11", "python3.15")
        ]
        module.validate_gate(baseline)
        for index, case in enumerate(baseline["cases"]):
            for state, ceiling in module.CEILINGS_MS[case["kind"]].items():
                with self.subTest(case=index, state=state):
                    payload = copy.deepcopy(baseline)
                    changed = payload["cases"][index]
                    sample = int(ceiling * 1_000_000) + 1
                    changed[state + "_ns"] = [sample] * module.SAMPLES
                    changed[state + "_median_ms"] = sample / 1_000_000
                    changed[state + "_p99_ms"] = sample / 1_000_000
                    with self.assertRaisesRegex(module.CampaignError, "median exceeds"):
                        module.validate_gate(payload)
        payload = copy.deepcopy(baseline)
        monty = next(c for c in payload["cases"] if c["kind"] == "monty")
        monty["warm_ns"][-1] = 1_000_000
        monty["warm_p99_ms"] = 1.0
        module.validate_gate(payload)

    def test_release_gate_checks_hook_medians_not_p99(self):
        for kind, state, median_ns in (
            ("monty", "warm", 250_001),
            ("python3.15", "cold", 60_000_001),
            ("process", "cold", 8_000_001),
            ("monty", "p99-only", 1_000_000),
        ):
            with self.subTest(kind=kind, state=state):
                fixture = type(self)()
                fixture.setUp()
                self.addCleanup(fixture.doCleanups)
                fixture.tag()
                fixture.reports()
                path = next(
                    (fixture.root / "site/reports/benchmark/data/hook").glob("*.json")
                )
                report = json.loads(path.read_text())
                report["format"] = 2
                report["revision"] = 4
                report["source"] = {"files": []}
                metrics = []
                for metric in report["metrics"]:
                    if not metric["id"].startswith("python-"):
                        metrics.append(metric)
                        continue
                    for version in ("3.11", "3.15"):
                        copied = copy.deepcopy(metric)
                        copied["id"] = "python" + version + metric["id"][6:]
                        copied["sides"] = {
                            "python" + version: copied["sides"]["python"]
                        }
                        metrics.append(copied)
                report["metrics"] = metrics
                target = next(
                    m
                    for m in metrics
                    if m["id"]
                    == kind + "-" + ("warm" if state == "p99-only" else state)
                )
                side = next(iter(target["sides"].values()))
                if state == "p99-only":
                    side["aggregates"]["p99"] = median_ns / 1_000_000
                else:
                    side["aggregates"]["median"] = median_ns / 1_000_000
                    side["aggregates"]["p99"] = median_ns / 1_000_000
                correction = "site/reports/benchmark/data/hook/20260101T000000Z-rand-m5-report-4.json"
                fixture.write(correction, json.dumps(report))
                fixture.commit("new hook report format")
                if state == "p99-only":
                    self.assertIn(fixture.measured, GATE.check(fixture.root))
                else:
                    with self.assertRaisesRegex(GATE.GateError, "median exceeds"):
                        GATE.check(fixture.root)

    def test_sqlite_raw_samples_cannot_be_changed(self):
        self.tag()
        self.reports()
        path = (
            self.root
            / "docs/benchmarks/phase-h/sqlite-write-results/20260101T000000Z-rand-m5/samples.jsonl"
        )
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        rows[0]["rows_found"] -= 1
        path.write_text("".join(json.dumps(row) + "\n" for row in rows))
        self.commit("tamper samples")
        self.refused("changed after publication")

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

    def test_sqlite_floor_reference_and_errors_fail(self):
        def below_write_floor(p):
            for x in p["cases"]["write"]["runs"]["sc-runtime"]:
                x["interval_rates"] = [139_999] * 10

        def below_transaction_floor(p):
            for x in p["cases"]["transaction"]["runs"]["sc-runtime"]:
                x["interval_rates"] = [23_999] * 10

        def below_write_reference(p):
            for x in p["cases"]["write"]["runs"]["atm-core"]:
                x["interval_rates"] = [140_001] * 10

        def below_transaction_reference(p):
            for x in p["cases"]["transaction"]["runs"]["atm-core"]:
                x["interval_rates"] = [24_001] * 10

        def errors(p):
            p["cases"]["write"]["runs"]["sc-runtime"][0]["errors"] = 1

        def mismatch(p):
            p["cases"]["write"]["runs"]["sc-runtime"][0]["rows_found"] = 99

        for change, reason in (
            (below_write_floor, "below 140000"),
            (below_transaction_floor, "below 24000"),
            (errors, "errors or row accounting"),
            (mismatch, "errors or row accounting"),
        ):
            with self.subTest(reason=reason):
                self.setUp()
                self.tag()
                self.reports(bad=change)
                self.refused(reason)


if __name__ == "__main__":
    unittest.main()
