"""Check version selection and the sc-runtime lockstep bump without publishing."""

import importlib.util
import shutil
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
