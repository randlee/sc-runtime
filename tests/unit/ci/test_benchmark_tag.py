"""Release gate and recorder checks for values-only benchmark panels."""

import copy
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from panel_data import make_vars  # noqa: E402

SPEC = importlib.util.spec_from_file_location(
    "benchmark_gate", ROOT / "scripts/check_benchmark_tag.py"
)
GATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GATE)


class BenchmarkTagGateTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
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
        ):
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, target)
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

    def tag(self, push=True):
        self.git("tag", "benchmark-v1.2.3", self.measured)
        if push:
            self.git("push", "--quiet", "origin", "benchmark-v1.2.3")

    def panels(self):
        result = {}
        ident = "20260101T000000Z-rand-m5"
        meta = {
            "benchmark_tag": "benchmark-v1.2.3",
            "git_sha": self.measured,
            "host": "rand-m5",
            "account": "atmbench",
            "cargo_profile": "release",
        }
        hook = [
            (f"{kind}-{state}", "ms", [100_000] * 50, ceiling, "PASS")
            for kind, ceilings in (
                ("monty", (0.5, 0.25)),
                ("python3.11", (60, 60)),
                ("python3.15", (60, 60)),
                ("process", (8, 8)),
            )
            for state, ceiling in zip(("cold", "warm"), ceilings)
        ]
        sqlite = [
            (name, "row writes/s", [floor] * 11, floor, "PASS")
            for name, floor in (("write", 140_000), ("transaction", 24_000))
        ]
        for kind, measurements in (("hook", hook), ("sqlite", sqlite)):
            panel = make_vars(
                kind, meta, ident, "2026-01-01T00:00:00Z", "PASS", measurements
            )
            if kind == "sqlite":
                panel["zero_errors"] = {"write": True, "transaction": True}
            result[kind] = panel
        return result

    def write_panels(self, panels, *, commit=True):
        for kind, panel in panels.items():
            name = f"{kind}-{panel['run']['title']}"
            self.write(f"site/reports/benchmark/data/{name}.json", json.dumps(panel))
            self.write(f"site/reports/benchmark/{name}.xhtml", "<html>panel</html>")
        if commit:
            self.commit("record panels")

    def test_pass_and_non_material_change(self):
        self.tag()
        self.write_panels(self.panels())
        self.write(".github/workflows/example.yml", "change")
        self.commit("non-material change")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_missing_and_unpushed_tag_fail(self):
        with self.assertRaisesRegex(GATE.GateError, "missing on origin"):
            GATE.check(self.root)
        self.tag(push=False)
        with self.assertRaisesRegex(GATE.GateError, "missing on origin"):
            GATE.check(self.root)

    def test_missing_each_panel_or_wrong_source_fails(self):
        self.tag()
        for kind in ("hook", "sqlite"):
            with self.subTest(kind=kind):
                panels = self.panels()
                path = f"site/reports/benchmark/data/{kind}-{panels[kind]['run']['title']}.json"
                self.write_panels(panels, commit=False)
                panels[kind]["run"]["provenance"]["commit"] = "0" * 40
                self.write(path, json.dumps(panels[kind]))
                self.commit("wrong source")
                with self.assertRaisesRegex(
                    GATE.GateError, f"no committed {kind} panel"
                ):
                    GATE.check(self.root)
                self.git("reset", "--hard", self.measured)

    def test_uncommitted_or_mutated_evidence_fails(self):
        self.tag()
        panels = self.panels()
        self.write_panels(panels, commit=False)
        with self.assertRaisesRegex(GATE.GateError, "must be committed"):
            GATE.check(self.root)
        self.commit("record panels")
        path = (
            self.root
            / f"site/reports/benchmark/data/hook-{panels['hook']['run']['title']}.json"
        )
        path.write_text(path.read_text() + " ")
        self.commit("alter evidence")
        with self.assertRaisesRegex(GATE.GateError, "changed after publication"):
            GATE.check(self.root)

    def test_version_bump_alone_passes(self):
        self.write("crates/a/Cargo.toml", 'b = { path = "../b", version = "1.2.3" }\n')
        self.measured = self.commit("measured with crate")
        self.tag()
        self.write_panels(self.panels())
        self.write("Cargo.toml", '[workspace.package]\nversion = "1.2.4"\n')
        self.write("crates/a/Cargo.toml", 'b = { path = "../b", version = "1.2.4" }\n')
        self.commit("bump version")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_version_bump_with_other_change_fails(self):
        self.write("crates/a/Cargo.toml", 'b = { path = "../b", version = "1.2.3" }\n')
        self.measured = self.commit("measured with crate")
        self.tag()
        self.write_panels(self.panels())
        self.write("Cargo.toml", '[workspace.package]\nversion = "1.2.4"\n')
        self.write(
            "crates/a/Cargo.toml",
            'b = { path = "../b", version = "1.2.4", features = ["x"] }\n',
        )
        self.commit("bump and change")
        with self.assertRaisesRegex(GATE.GateError, "crates/a/Cargo.toml"):
            GATE.check(self.root)

    def test_material_changes_fail(self):
        self.tag()
        self.write_panels(self.panels())
        self.write("scripts/benchmark/new.py", "# changed\n")
        self.commit("material change")
        with self.assertRaisesRegex(GATE.GateError, "measured paths changed"):
            GATE.check(self.root)

    def test_panel_provenance_and_verdict(self):
        self.tag()
        for kind in ("hook", "sqlite"):
            for field, value in (
                ("commit", "bad"),
                ("tag", "wrong"),
                ("machine", "other"),
                ("account", "other"),
                ("profile", "debug"),
            ):
                with self.subTest(kind=kind, field=field):
                    panel = self.panels()[kind]
                    panel["run"]["provenance"][field] = value
                    with self.assertRaises(ValueError):
                        GATE.verify_panel(
                            self.root,
                            self.measured,
                            "benchmark-v1.2.3",
                            kind,
                            f"{GATE.PANELS}/{kind}-{panel['run']['title']}.json",
                            panel,
                        )
            panel = self.panels()[kind]
            panel["run"]["verdict"] = "FAIL"
            with self.assertRaisesRegex(ValueError, "did not pass"):
                GATE.verify_panel(
                    self.root,
                    self.measured,
                    "benchmark-v1.2.3",
                    kind,
                    f"{GATE.PANELS}/{kind}-{panel['run']['title']}.json",
                    panel,
                )

    def test_thresholds_counts_and_zero_errors(self):
        self.tag()
        panels = self.panels()
        self.write_panels(panels)
        for kind, series, limit, violates in (
            ("sqlite", "write", 140_000, 139_999),
            ("sqlite", "transaction", 24_000, 23_999),
            ("hook", "monty-cold", 0.5, 0.500001),
            ("hook", "monty-warm", 0.25, 0.250001),
            ("hook", "python3.11-cold", 60, 60.000001),
            ("hook", "python3.11-warm", 60, 60.000001),
            ("hook", "python3.15-cold", 60, 60.000001),
            ("hook", "python3.15-warm", 60, 60.000001),
            ("hook", "process-cold", 8, 8.000001),
            ("hook", "process-warm", 8, 8.000001),
        ):
            with self.subTest(series=series):
                panel = copy.deepcopy(panels[kind])
                point = next(
                    p
                    for c in panel["charts"]
                    for p in c["data"]["points"]
                    if p["series"] == series
                )
                path = f"{GATE.PANELS}/{kind}-{panel['run']['title']}.json"
                point["median"] = limit
                GATE.verify_panel(
                    self.root, self.measured, "benchmark-v1.2.3", kind, path, panel
                )
                point["median"] = violates
                with self.assertRaisesRegex(ValueError, "violates threshold"):
                    GATE.verify_panel(
                        self.root, self.measured, "benchmark-v1.2.3", kind, path, panel
                    )
        for kind in ("hook", "sqlite"):
            panel = copy.deepcopy(panels[kind])
            panel["run"]["rows"][0]["cells"][7] = "1"
            with self.assertRaisesRegex(ValueError, "sample count"):
                GATE.verify_panel(
                    self.root,
                    self.measured,
                    "benchmark-v1.2.3",
                    kind,
                    f"{GATE.PANELS}/{kind}-{panel['run']['title']}.json",
                    panel,
                )
        panel = copy.deepcopy(panels["sqlite"])
        panel["zero_errors"]["write"] = False
        with self.assertRaisesRegex(ValueError, "zero-errors"):
            GATE.verify_panel(
                self.root,
                self.measured,
                "benchmark-v1.2.3",
                "sqlite",
                f"{GATE.PANELS}/sqlite-{panel['run']['title']}.json",
                panel,
            )

    def test_tag_ignores_environment(self):
        with patch.dict(os.environ, {"SC_BENCHMARK_TAG": "benchmark-v9.9.9"}):
            self.assertEqual(GATE.benchmark_tag(self.root), "benchmark-v1.2.3")


class RecorderTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        target = self.root / "release/benchmark-thresholds.toml"
        target.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / "release/benchmark-thresholds.toml", target)

    def test_sqlite_aggregate_panel_without_raw_samples(self):
        module = GATE.module_at(
            ROOT, "sqlite_campaign_unit", "scripts/benchmark/sqlite/campaign.py"
        )
        runtime = self.root / "target/release/phase-h-runtime-probe"
        runtime.parent.mkdir(parents=True)
        runtime.touch()
        stats = lambda value: dict(
            sample_count=11,
            min=value,
            p1=value,
            p10=value,
            median=value,
            mean=value,
            p90=value,
            p99=value,
            max=value,
            sigma=0,
        )
        report = {
            "host": "rand-m5",
            "account": "atmbench",
            "controlled_host": True,
            "rustc": "rustc 1.98.1 test",
            "passed": True,
            "commits": {"sc-runtime": "a" * 40},
            "cases": {
                name: {
                    "passed": True,
                    "run_count": 11,
                    "errors": 0,
                    "medians": {"sc-runtime": value},
                    "stats": stats(value),
                }
                for name, value in (("write", 140000), ("transaction", 24000))
            },
        }
        calls = []

        def execute(args, **kwargs):
            calls.append(args)
            if "--output" in args:
                Path(args[args.index("--output") + 1]).write_text(json.dumps(report))
            return SimpleNamespace(returncode=0, stdout="", stderr="")

        with (
            patch.object(module, "ROOT", self.root),
            patch.object(module, "MANIFEST", self.root / "harness/Cargo.toml"),
            patch.object(module, "RUNNER", self.root / "measured.py"),
            patch.object(module, "on_controlled_host", return_value=True),
            patch.object(module, "require_clean_source"),
            patch.object(module, "benchmark_tag", return_value="benchmark-v1.2.3"),
            patch.object(module, "git", side_effect=["a" * 40, "branch"]),
            patch.object(module.subprocess, "run", side_effect=execute),
            patch.dict(os.environ, {"CARGO_TARGET_DIR": str(self.root / "target")}),
        ):
            path = module.run_campaign()
        panel = json.loads(path.read_text())
        self.assertEqual(panel["run"]["verdict"], "PASS")
        self.assertEqual(panel["zero_errors"], {"write": True, "transaction": True})
        self.assertEqual(
            [row["cells"][7] for row in panel["run"]["rows"]], ["11", "11"]
        )
        self.assertEqual(
            [p["median"] for c in panel["charts"] for p in c["data"]["points"]],
            [140000, 24000],
        )
        self.assertNotIn("interval_rates", path.read_text())
        self.assertTrue(any("render.py" in str(arg) for call in calls for arg in call))
        self.assertFalse((self.root / "site/reports/benchmark-sqlite").exists())
        runner = next(call for call in calls if "--output" in call)
        self.assertFalse(Path(runner[runner.index("--output") + 1]).exists())
        self.assertNotIn("--reference", runner)
        self.assertNotIn("--reference-source", runner)
        self.assertIn("--runtime-source", runner)

    def test_sqlite_measured_self_test(self):
        result = subprocess.run(
            [
                sys.executable,
                str(ROOT / "scripts/benchmark/sqlite/measured.py"),
                "--self-test",
            ],
            check=False,
            text=True,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("OK", result.stderr)

    def test_hook_rejects_invalid_measurements_and_missing_interpreter(self):
        module = GATE.module_at(
            ROOT, "hook_validate_unit", "scripts/benchmark/hook/campaign.py"
        )
        cases = []
        for kind in ("monty", "python3.11", "python3.15", "process"):
            cases.append(
                {
                    "kind": kind,
                    "input": {"n": 41},
                    "output": [{"n": 42}],
                    "cold_ns": [100_000] * 50,
                    "warm_ns": [100_000] * 50,
                    "cold_median_ms": 0.1,
                    "warm_median_ms": 0.1,
                    "cold_p99_ms": 0.1,
                    "warm_p99_ms": 0.1,
                }
            )
        payload = {"status": "MEASURED", "cases": cases}
        module.validate_gate(payload)
        for mutation in (
            "wrong_output",
            "missing_sample",
            "wrong_summary",
            "missing_case",
        ):
            candidate = copy.deepcopy(payload)
            if mutation == "wrong_output":
                candidate["cases"][0]["output"] = []
            elif mutation == "missing_sample":
                candidate["cases"][0]["cold_ns"].pop()
            elif mutation == "wrong_summary":
                candidate["cases"][0]["cold_median_ms"] = 0.2
            else:
                candidate["cases"].pop()
            with (
                self.subTest(mutation=mutation),
                self.assertRaises(module.CampaignError),
            ):
                module.validate_gate(candidate)
        with (
            patch.dict(os.environ, {"SC_BENCH_PYTHON_3_11": "/missing/python"}),
            patch.object(module.shutil, "which", return_value=None),
        ):
            with self.assertRaisesRegex(module.CampaignError, "python3.11 not found"):
                module.python_interpreters()
        with (
            patch.object(module.shutil, "which", return_value="/wrong/python"),
            patch.object(
                module.subprocess,
                "run",
                return_value=SimpleNamespace(stdout="Python 3.9.0", stderr=""),
            ),
        ):
            with self.assertRaisesRegex(module.CampaignError, "expected Python 3.11"):
                module.python_interpreters()

    def test_hook_recorder_writes_panel_only(self):
        module = GATE.module_at(
            ROOT, "hook_campaign_unit", "scripts/benchmark/hook/campaign.py"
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
        calls = []

        def execute(args, **kwargs):
            calls.append(args)
            if args[0] == "cargo":
                return SimpleNamespace(
                    returncode=0, stdout=json.dumps({"cases": cases}), stderr=""
                )
            return SimpleNamespace(returncode=0, stdout="", stderr="")

        with (
            patch.object(module, "ROOT", self.root),
            patch.object(module, "REPORT_DIR", self.root / "site/reports/benchmark"),
            patch.object(module, "assert_gate_host", return_value="rand-m5"),
            patch.object(module, "on_controlled_host", return_value=True),
            patch.object(module, "require_clean_source"),
            patch.object(module, "benchmark_tag", return_value="benchmark-v1.2.3"),
            patch.object(module, "python_interpreters", return_value={}),
            patch.object(
                module, "command", side_effect=["a" * 40, "rustc 1.98.1 test", "branch"]
            ),
            patch.object(module.subprocess, "run", side_effect=execute),
        ):
            result = module.run_campaign()
        path = next((self.root / "site/reports/benchmark/data").glob("hook-*.json"))
        panel = json.loads(path.read_text())
        self.assertEqual(result["status"], "PASS")
        self.assertEqual(len(panel["run"]["rows"]), 8)
        self.assertNotIn("cold_ns", path.read_text())
        self.assertFalse((self.root / "site/reports/benchmark-hook").exists())
        self.assertTrue(any("render.py" in str(arg) for call in calls for arg in call))


if __name__ == "__main__":
    unittest.main()
