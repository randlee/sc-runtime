"""Check version selection and the sc-runtime lockstep bump without publishing."""

import importlib.util
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location(
    "prerelease_tag", ROOT / "scripts/prerelease_tag.py"
)
tag = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tag)


class PrereleaseTag(unittest.TestCase):
    def test_tracked_changes_refused_and_push_is_atomic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            work, remote = root / "work", root / "remote.git"
            work.mkdir()
            subprocess.run(
                ["git", "init", "-q", "--initial-branch=feature/test", str(work)],
                check=True,
            )
            subprocess.run(["git", "init", "--bare", "-q", str(remote)], check=True)

            def git(*args):
                return subprocess.run(
                    [
                        "git",
                        "-C",
                        str(work),
                        "-c",
                        "user.name=Test",
                        "-c",
                        "user.email=test@example.test",
                        *args,
                    ],
                    capture_output=True,
                    text=True,
                    check=True,
                ).stdout

            (work / "release").mkdir()
            (work / "Cargo.toml").write_text('[workspace.package]\nversion = "0.5.0"\n')
            (work / "release/publish-artifacts.toml").write_text(
                '[prerelease]\ntag_prefix = "prerelease/v"\nprotected_branches = ["develop", "main"]\n'
            )
            git("config", "user.name", "Test")
            git("config", "user.email", "test@example.invalid")
            git("config", "commit.gpgsign", "false")
            git("config", "tag.gpgsign", "false")
            git("add", ".")
            git("commit", "-m", "source")
            git("remote", "add", "origin", str(remote))
            untracked = work / "untracked.rs"
            untracked.write_text("code")
            self.assertEqual(
                tag.check_branch(work, ["develop", "main"]), "feature/test"
            )
            (work / "Cargo.toml").write_text("changed\n")
            with self.assertRaisesRegex(tag.TagError, "DIRTY_TREE"):
                tag.check_branch(work, ["develop", "main"])
            git("checkout", "--", "Cargo.toml")
            untracked.unlink()
            self.assertEqual(
                tag.main(
                    [],
                    root=work,
                    registry_published=lambda _: False,
                    remote_tag_lister=lambda _: set(),
                ),
                0,
            )
            remote_refs = subprocess.check_output(
                ["git", "--git-dir", str(remote), "show-ref"], text=True
            )
            self.assertIn("refs/tags/prerelease/v0.5.0", remote_refs)
            self.assertIn("refs/heads/", remote_refs)

    def test_collision_selects_next_patch(self):
        self.assertEqual(
            tag.select_version(
                "0.5.0", "prerelease/v", {"prerelease/v0.5.0"}, lambda version: False
            ),
            "0.5.1",
        )
        self.assertEqual(
            tag.select_version(
                "0.5.0", "prerelease/v", set(), lambda version: version == "0.5.0"
            ),
            "0.5.1",
        )

    def test_bump_updates_runtime_manifests_and_lock(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for path in [
                Path("Cargo.toml"),
                Path("Cargo.lock"),
                Path("crates/sc-config-py/pyproject.toml"),
                *Path("crates").glob("*/Cargo.toml"),
            ]:
                path = Path(path)
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(ROOT / path, root / path)
            changed = tag.apply_patch_bump(root, "0.5.0", "0.5.1")
            self.assertEqual(tag.workspace_version(root), "0.5.1")
            self.assertIn(
                'version = "0.5.1"',
                (root / "crates/sc-config-py/pyproject.toml").read_text(),
            )
            self.assertIn(Path("crates/sc-cron/Cargo.toml"), changed)
            self.assertNotIn(
                'version = "0.5.0"', (root / "crates/sc-cron/Cargo.toml").read_text()
            )
            self.assertIn(
                'name = "sc-cron"\nversion = "0.5.1"', (root / "Cargo.lock").read_text()
            )


if __name__ == "__main__":
    unittest.main()
