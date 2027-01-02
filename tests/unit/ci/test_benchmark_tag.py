"""Core benchmark release gate checks."""

import copy
import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from panel_data import make_vars
from thresholds import load_thresholds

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
            '[[checks]]\nid = "benchmark-pass"\nrun = "python3 scripts/check_benchmark_tag.py --tag benchmark-v1.2.3"\n',
        )
        for name in (
            "scripts/benchmark/thresholds.py",
            "release/benchmark-thresholds.toml",
            "scripts/benchmark/render.py",
        ):
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, target)
        shutil.copytree(
            ROOT / "scripts/benchmark/report_pack",
            self.root / "scripts/benchmark/report_pack",
        )
        self.thresholds = load_thresholds(self.root)
        self.measured = self.commit("measured source")

    def test_tag_is_read_from_the_configured_run_line(self):
        self.assertEqual(GATE.benchmark_tag(self.root), "benchmark-v1.2.3")

    def test_missing_or_empty_tag_is_rejected(self):
        for run in (
            "python3 scripts/check_benchmark_tag.py",
            "python3 scripts/check_benchmark_tag.py --tag ''",
        ):
            with self.subTest(run=run):
                self.write(
                    "release/publish-preflight.toml",
                    f'[[checks]]\nid = "benchmark-pass"\nrun = "{run}"\n',
                )
                with self.assertRaisesRegex(
                    ValueError, "publish preflight must configure a benchmark tag"
                ):
                    GATE.benchmark_tag(self.root)

    def test_command_line_tag_must_match_configured_tag(self):
        with self.assertRaisesRegex(
            GATE.GateError, "--tag must match the configured benchmark tag"
        ):
            GATE.check(self.root, expected_tag="benchmark-v9.9.9")

    def test_installer_normalization_keeps_the_benchmark_tag_argument(self):
        spec = importlib.util.spec_from_file_location(
            "publish_installer", ROOT / "install.py"
        )
        installer = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(installer)
        values = installer.load_install_values(
            ROOT / "release/sc-publish-consumer-input.json"
        )
        check = next(
            item
            for item in values["preflight_checks"]
            if item["id"] == "benchmark-pass"
        )
        self.assertIn("--tag benchmark-v0.11.0", check["run"])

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
        self.git("tag", "benchmark-v1.2.3", self.measured)
        self.git("push", "--quiet", "origin", "benchmark-v1.2.3")

    def panels(self):
        identity = "20260101T000000Z-rand-m5"
        meta = {
            "benchmark_tag": "benchmark-v1.2.3",
            "git_sha": self.measured,
            "host": "rand-m5",
            "account": "atmbench",
            "cargo_profile": "release",
        }
        hook = [
            (
                name,
                "ms",
                [int(ceiling * 500_000)] * 50,
                ceiling,
                "PASS",
            )
            for name, ceiling in self.thresholds["hook"].items()
            if name.startswith(("monty-", "python3.11-", "python3.15-", "process-"))
        ]
        sqlite = [
            (name, "row writes/s", [floor] * 11, floor, "PASS")
            for name, floor in self.thresholds["sqlite"].items()
        ]
        panels = {}
        for kind, measurements in (("hook", hook), ("sqlite", sqlite)):
            panel = make_vars(
                kind, meta, identity, "2026-01-01T00:00:00Z", "PASS", measurements
            )
            if kind == "sqlite":
                panel["zero_errors"] = {"write": True, "transaction": True}
            panel["what_is_tested"] = "Benchmark test panel."
            panels[kind] = panel
        return panels

    def write_panels(self, panels):
        for kind, panel in panels.items():
            name = f"{kind}-{panel['run']['title']}"
            self.write(f"site/reports/benchmark/data/{name}.json", json.dumps(panel))
        subprocess.run(
            [sys.executable, "scripts/benchmark/render.py"],
            cwd=self.root,
            check=True,
            capture_output=True,
            text=True,
            timeout=180,
        )
        self.commit("record panels")

    def rewrite_panels(self, panels, message):
        for kind, panel in panels.items():
            name = f"{kind}-{panel['run']['title']}"
            self.write(
                f"site/reports/benchmark/data/{name}.json",
                json.dumps(panel),
            )
        subprocess.run(
            [sys.executable, "scripts/benchmark/render.py"],
            cwd=self.root,
            check=True,
            capture_output=True,
            text=True,
            timeout=180,
        )
        self.commit(message)

    def test_tag_passes(self):
        self.tag()
        self.write_panels(self.panels())
        self.assertIn(self.measured, GATE.check(self.root))

    def test_measured_path_change_fails(self):
        self.tag()
        self.write_panels(self.panels())
        self.write("scripts/benchmark/new.py", "# changed\n")
        self.commit("measured path changed")
        with self.assertRaisesRegex(GATE.GateError, "measured paths changed"):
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

    def test_lock_bump_with_registry_version_collision_passes(self):
        self.write("Cargo.toml", '[workspace.package]\nversion = "0.7.0"\n')
        lock = """version = 4

[[package]]
name = "cssparser-macros"
version = "0.7.1"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "radium"
version = "0.7.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "sc-command"
version = "0.7.0"
dependencies = ["cssparser-macros", "radium"]
"""
        self.write("Cargo.lock", lock)
        measured = self.commit("lock with real registry version collisions")
        self.write("Cargo.toml", '[workspace.package]\nversion = "0.7.1"\n')
        self.write(
            "Cargo.lock",
            lock.replace(
                'name = "sc-command"\nversion = "0.7.0"',
                'name = "sc-command"\nversion = "0.7.1"',
            ),
        )
        self.commit("bump only the workspace package")
        self.assertTrue(GATE.version_bump_only(self.root, measured, "Cargo.lock"))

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

    def test_value_outside_floor_or_ceiling_fails(self):
        panels = self.panels()
        for kind, series, value in (
            (
                "sqlite",
                "write",
                self.thresholds["sqlite"]["write"] - 1,
            ),
            (
                "hook",
                "monty-cold",
                self.thresholds["hook"]["monty-cold"] + 1e-6,
            ),
        ):
            with self.subTest(kind=kind, series=series):
                panel = copy.deepcopy(panels[kind])
                point = next(
                    point
                    for chart in panel["charts"]
                    for point in chart["data"]["points"]
                    if point["series"] == series
                )
                point["median"] = value
                path = f"{GATE.PANELS}/{kind}-{panel['run']['title']}.json"
                with self.assertRaisesRegex(ValueError, "violates threshold"):
                    GATE.verify_panel(
                        self.root,
                        self.measured,
                        "benchmark-v1.2.3",
                        kind,
                        path,
                        panel,
                    )

    def test_notes_only_panel_edit_and_renderer_output_pass(self):
        self.tag()
        panels = self.panels()
        self.write_panels(panels)
        panels["sqlite"]["run"]["notes"].append("load context")
        self.rewrite_panels(panels, "add run note and regenerate reports")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_median_edit_fails(self):
        self.tag()
        panels = self.panels()
        self.write_panels(panels)
        point = next(
            point
            for chart in panels["sqlite"]["charts"]
            for point in chart["data"]["points"]
            if point["series"] == "write"
        )
        point["median"] += 1
        self.rewrite_panels(panels, "change median")
        with self.assertRaisesRegex(GATE.GateError, "changed beyond run notes"):
            GATE.check(self.root)

    def test_provenance_edit_fails(self):
        self.tag()
        panels = self.panels()
        self.write_panels(panels)
        panels["sqlite"]["run"]["provenance"]["account"] = "other"
        self.rewrite_panels(panels, "change provenance")
        with self.assertRaisesRegex(GATE.GateError, "changed beyond run notes"):
            GATE.check(self.root)

    def test_hand_edited_xhtml_fails(self):
        self.tag()
        self.write_panels(self.panels())
        page = (
            self.root / "site/reports/benchmark/sqlite-20260101T000000Z-rand-m5.xhtml"
        )
        page.write_text(page.read_text(encoding="utf-8") + "<!-- hand edit -->")
        self.commit("hand edit report")
        with self.assertRaisesRegex(GATE.GateError, "differs from renderer output"):
            GATE.check(self.root)


if __name__ == "__main__":
    unittest.main()
