"""Each leg of the benchmark release gate fails when it alone is broken."""

import importlib.util
import json
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "check_benchmark_tag", ROOT / "scripts/check_benchmark_tag.py"
)
GATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GATE)


class BenchmarkTagGateTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        base = Path(temporary.name)
        self.root = base / "work"
        self.git("init", "--quiet", "--bare", str(base / "origin.git"), cwd=base)
        self.git("init", "--quiet", str(self.root), cwd=base)
        self.git("config", "user.name", "test")
        self.git("config", "user.email", "test@example.invalid")
        self.git("remote", "add", "origin", str(base / "origin.git"))
        self.write("Cargo.toml", '[workspace.package]\nversion = "1.2.3"\n')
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

    def campaign(self, sha):
        self.write(
            f"{GATE.REPORTS}/20260101T000000Z-host.campaign.json",
            json.dumps({"git_sha": sha}),
        )
        self.commit("campaign")

    def refused(self, reason):
        with self.assertRaisesRegex(GATE.GateError, reason):
            GATE.check(self.root)

    def test_all_three_legs_pass_despite_unmeasured_changes(self):
        self.tag()
        self.campaign(self.measured)
        self.write("CHANGELOG.md", "release notes\n")
        self.write("crates/a/pyproject.toml", "[project]\n")
        self.commit("non-source change")
        self.assertIn(self.measured, GATE.check(self.root))

    def test_missing_tag_fails(self):
        self.campaign(self.measured)
        self.refused("benchmark-v1.2.3 is missing on origin")

    def test_unpushed_tag_fails(self):
        self.git("tag", "benchmark-v1.2.3", self.measured)
        self.campaign(self.measured)
        self.refused("missing on origin")

    def test_campaign_naming_another_commit_fails(self):
        self.tag()
        self.campaign("0" * 40)
        self.refused("no committed campaign")

    def test_uncommitted_campaign_fails(self):
        self.tag()
        self.write(
            f"{GATE.REPORTS}/20260101T000000Z-host.campaign.json",
            json.dumps({"git_sha": self.measured}),
        )
        self.refused("no committed campaign")

    def test_changed_measured_path_fails(self):
        for name in (
            "crates/a/src/lib.rs",
            "crates/a/Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            "scripts/benchmark/check_gate.py",
        ):
            with self.subTest(name=name):
                self.setUp()
                self.tag()
                self.campaign(self.measured)
                self.write(name, "changed\n")
                self.commit("measured change")
                self.refused("measured paths changed")


if __name__ == "__main__":
    unittest.main()
