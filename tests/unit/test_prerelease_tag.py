"""The sc-publish hook creates an unused tag and keeps versions in lockstep."""

import contextlib
import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[2] / "scripts/prerelease_tag.py"
spec = importlib.util.spec_from_file_location("prerelease_tag", SCRIPT)
tag = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tag)


class PrereleaseTagTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "work"
        self.root.mkdir()
        self.remote = self.root.parent / "remote.git"
        subprocess.run(
            ["git", "init", "-q", "--initial-branch=release/test", str(self.root)],
            check=True,
        )
        subprocess.run(["git", "init", "--bare", "-q", str(self.remote)], check=True)
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "Test")
        self.git("config", "commit.gpgsign", "false")
        self.git("config", "tag.gpgsign", "false")
        for directory in ("release", "crates/sc-config-py", "crates/example"):
            (self.root / directory).mkdir(parents=True)
        (self.root / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "0.5.0"\n'
        )
        (self.root / "crates/sc-config-py/pyproject.toml").write_text(
            '[project]\nversion = "0.5.0"\n'
        )
        (self.root / "crates/example/Cargo.toml").write_text(
            '[dependencies]\nlocal = { path = "../local", version = "0.5.0" }\n'
        )
        (self.root / "Cargo.lock").write_text(
            'version = 4\n\n[[package]]\nname = "example"\nversion = "0.5.0"\n\n[[package]]\nname = "external"\nversion = "0.5.0"\nsource = "registry+example"\n'
        )
        (self.root / "release/publish-artifacts.toml").write_text(
            '[prerelease]\ntag_prefix = "prerelease/v"\nprotected_branches = ["main", "develop"]\n'
        )
        (self.root / "release/publish-preflight.toml").write_text(
            '[[checks]]\nid = "benchmark-pass"\nrun = "python3 -c pass"\n'
        )
        self.git("add", ".")
        self.git("commit", "-qm", "source")
        self.git("remote", "add", "origin", str(self.remote))
        for name, value in (
            ("ROOT", self.root),
            ("MANIFEST", self.root / "release/publish-artifacts.toml"),
            ("PYPROJECT", self.root / "crates/sc-config-py/pyproject.toml"),
        ):
            p = patch.object(tag, name, value)
            p.start()
            self.addCleanup(p.stop)

    def git(self, *args):
        return subprocess.run(
            ["git", "-C", str(self.root), *args],
            check=True,
            text=True,
            capture_output=True,
        ).stdout

    def test_collision_bumps_lockstep_and_pushes_branch_and_tag(self):
        self.git("tag", "prerelease/v0.5.0")
        with (
            patch.object(tag, "published", return_value=False),
            patch.object(sys, "argv", ["tag"]),
        ):
            tag.main()
        self.assertIn('version = "0.5.1"', (self.root / "Cargo.toml").read_text())
        self.assertIn(
            'version = "0.5.1"', (self.root / "crates/example/Cargo.toml").read_text()
        )
        self.assertIn('version = "0.5.1"', tag.PYPROJECT.read_text())
        lock = (self.root / "Cargo.lock").read_text()
        self.assertIn('name = "example"\nversion = "0.5.1"', lock)
        self.assertIn('name = "external"\nversion = "0.5.0"', lock)
        refs = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "show-ref"], text=True
        )
        self.assertIn("refs/tags/prerelease/v0.5.1", refs)
        self.assertIn("refs/heads/release/test", refs)

    def test_failed_benchmark_check_does_not_create_or_push_tag(self):
        (self.root / "release/publish-preflight.toml").write_text(
            '[[checks]]\nid = "benchmark-pass"\nrun = "python3 -c \'raise SystemExit(7)\'"\n'
        )
        self.git("add", "release/publish-preflight.toml")
        self.git("commit", "-qm", "failing benchmark check")
        with (
            patch.object(tag, "published", return_value=False),
            patch.object(sys, "argv", ["tag"]),
        ):
            with self.assertRaises(subprocess.CalledProcessError):
                tag.main()
        self.assertEqual(self.git("tag", "--list"), "")
        self.assertEqual(self.git("ls-remote", "--tags", "origin"), "")

    def test_failed_bump_does_not_write_partial_versions(self):
        lock = self.root / "Cargo.lock"
        lock.write_text("version = 4\n")
        before = (self.root / "Cargo.toml").read_text()
        with self.assertRaisesRegex(ValueError, "no workspace packages"):
            tag.bump_files("0.5.0", "0.5.1")
        self.assertEqual((self.root / "Cargo.toml").read_text(), before)
        self.assertIn('version = "0.5.0"', tag.PYPROJECT.read_text())

    def test_protected_branches_refuse_without_creating_tags(self):
        for branch in ("main", "develop"):
            with self.subTest(branch=branch):
                self.git("branch", "-M", branch)
                with patch.object(sys, "argv", ["tag", "--dry-run"]):
                    with self.assertRaisesRegex(ValueError, "non-protected branch"):
                        tag.main()
                self.assertEqual(self.git("tag", "--list"), "")

    def test_normal_branch_dry_run_does_not_create_or_push_a_tag(self):
        before = self.git("rev-parse", "HEAD")
        output = io.StringIO()
        with (
            patch.object(sys, "argv", ["tag", "--dry-run"]),
            contextlib.redirect_stdout(output),
        ):
            tag.main()
        self.assertIn(
            "would create prerelease/v0.5.0 from release/test", output.getvalue()
        )
        self.assertEqual(self.git("rev-parse", "HEAD"), before)
        self.assertEqual(self.git("tag", "--list"), "")
        self.assertEqual(self.git("ls-remote", "--tags", "origin"), "")


if __name__ == "__main__":
    unittest.main()
