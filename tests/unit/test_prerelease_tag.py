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

ROOT = Path(__file__).resolve().parents[2]
WORKSPACE_VERSION = __import__("tomllib").loads((ROOT / "Cargo.toml").read_text())[
    "workspace"
]["package"]["version"]
PARTS = [int(part) for part in WORKSPACE_VERSION.split(".")]
NEXT_VERSION = f"{PARTS[0]}.{PARTS[1]}.{PARTS[2] + 1}"
SCRIPT = ROOT / "scripts/prerelease_tag.py"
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
            f'[workspace.package]\nversion = "{WORKSPACE_VERSION}"\n'
            f'[workspace.dependencies]\nsc-storage = {{ default-features = false, path = "crates/sc-storage", version = "{WORKSPACE_VERSION}" }}\n'
        )
        (self.root / "crates/sc-config-py/pyproject.toml").write_text(
            '[project]\ndynamic = ["version"]\n'
        )
        (self.root / "crates/example/Cargo.toml").write_text(
            '[dependencies]\nlocal = { path = "../local", version = "0.1.0" }\n'
        )
        (self.root / "Cargo.lock").write_text(
            f'version = 4\n\n[[package]]\nname = "example"\nversion = "{WORKSPACE_VERSION}"\n\n[[package]]\nname = "external"\nversion = "7.7.7"\nsource = "registry+example"\n'
        )
        (self.root / "release/publish-artifacts.toml").write_text(
            '[prerelease]\ntag_prefix = "prerelease/v"\nprotected_branches = ["main", "develop"]\n'
        )
        self.git("add", ".")
        self.git("commit", "-qm", "source")
        self.git("remote", "add", "origin", str(self.remote))
        for name, value in (
            ("ROOT", self.root),
            ("MANIFEST", self.root / "release/publish-artifacts.toml"),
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
        self.git("tag", f"prerelease/v{WORKSPACE_VERSION}")
        with (
            patch.object(tag, "published", return_value=False),
            patch.object(sys, "argv", ["tag"]),
        ):
            tag.main()
        cargo = (self.root / "Cargo.toml").read_text()
        self.assertIn(f'version = "{NEXT_VERSION}"', cargo)
        self.assertIn(f'version = "{NEXT_VERSION}" }}', cargo)
        self.assertIn(
            'version = "0.1.0"', (self.root / "crates/example/Cargo.toml").read_text()
        )
        self.assertIn(
            'dynamic = ["version"]',
            (self.root / "crates/sc-config-py/pyproject.toml").read_text(),
        )
        lock = (self.root / "Cargo.lock").read_text()
        self.assertIn(f'name = "example"\nversion = "{NEXT_VERSION}"', lock)
        self.assertIn('name = "external"\nversion = "7.7.7"', lock)
        refs = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "show-ref"], text=True
        )
        self.assertIn(f"refs/tags/prerelease/v{NEXT_VERSION}", refs)
        self.assertIn("refs/heads/release/test", refs)

    def test_failed_bump_does_not_write_partial_versions(self):
        lock = self.root / "Cargo.lock"
        lock.write_text("version = 4\n")
        before = (self.root / "Cargo.toml").read_text()
        with self.assertRaisesRegex(ValueError, "no workspace packages"):
            tag.bump_files(WORKSPACE_VERSION, NEXT_VERSION)
        self.assertEqual((self.root / "Cargo.toml").read_text(), before)
        self.assertIn(
            'dynamic = ["version"]',
            (self.root / "crates/sc-config-py/pyproject.toml").read_text(),
        )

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
            f"would create prerelease/v{WORKSPACE_VERSION} from release/test",
            output.getvalue(),
        )
        self.assertEqual(self.git("rev-parse", "HEAD"), before)
        self.assertEqual(self.git("tag", "--list"), "")
        self.assertEqual(self.git("ls-remote", "--tags", "origin"), "")


if __name__ == "__main__":
    unittest.main()
