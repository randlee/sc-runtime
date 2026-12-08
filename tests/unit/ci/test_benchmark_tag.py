"""Both benchmark campaigns must describe a tagged, unchanged build."""

import copy
import importlib.util
import json
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import unittest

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

    def tag(self):
        self.git("tag", "-a", "benchmark-v1.2.3", "-m", "measured", self.measured)
        self.git("push", "--quiet", "origin", "benchmark-v1.2.3")

    def reports(self, sha=None, *, hook=True, sqlite=True, bad=None, hook_bad=None):
        sha = sha or self.measured
        name = "20260101T000000Z-rand-m5"
        if hook:
            module = GATE.module_at(
                self.root, "test_hook", "scripts/benchmark/hook/campaign.py"
            )
            cases = []
            for kind in ("monty", "python", "process"):
                samples = [1_000_000] * 50
                cases.append(
                    dict(
                        kind=kind,
                        input={"n": 41},
                        output=[{"n": 42}],
                        cold_ns=samples,
                        warm_ns=samples,
                        cold_median_ms=1.0,
                        cold_p99_ms=1.0,
                        warm_median_ms=1.0,
                        warm_p99_ms=1.0,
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
                benchmark_tag="benchmark-v1.2.3",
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
                "benchmark_tag": "benchmark-v1.2.3",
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
            self.write(
                f"{GATE.SQLITE_REPORTS}/{name}.campaign.json", json.dumps(payload)
            )
            try:
                rendered = mod.render(payload, mod.validate(payload, sha))
            except ValueError:
                rendered = "invalid test fixture"
            self.write(f"{GATE.SQLITE_REPORTS}/{name}.html", rendered)
        self.commit("benchmark evidence")

    def refused(self, reason):
        with self.assertRaisesRegex(GATE.GateError, reason):
            GATE.check(self.root)

    def test_pass_with_non_material_changes(self):
        self.tag()
        self.reports()
        self.write(".github/workflows/release.yml", "changed")
        self.commit("workflow")
        self.assertIn(self.measured, GATE.check(self.root))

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
            (below_write_reference, "below reference"),
            (below_transaction_reference, "below reference"),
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
