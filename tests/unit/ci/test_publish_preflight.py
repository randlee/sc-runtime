"""The consumer manifest retains every publish crate and rejects missing members."""

import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock
from pathlib import Path

from tests.integration.generation.owned_process import tool_environment

ROOT = Path(__file__).resolve().parents[3]


class PublishPreflightTests(unittest.TestCase):
    def test_validator_timeout_fails_clearly(self):
        with mock.patch.object(
            subprocess, "run", side_effect=subprocess.TimeoutExpired("validator", 30)
        ) as run:
            with self.assertRaisesRegex(
                AssertionError, "validator exceeded its 30s deadline"
            ):
                self.validate(ROOT)
        self.assertEqual(run.call_args.kwargs["timeout"], 30)

    def validate(self, root):
        try:
            return subprocess.run(
                [
                    sys.executable,
                    str(ROOT / ".github/scripts/release_artifacts.py"),
                    "validate-manifest",
                    "--manifest",
                    "release/publish-artifacts.toml",
                    "--workspace-toml",
                    "Cargo.toml",
                ],
                cwd=root,
                env=tool_environment(),
                capture_output=True,
                text=True,
                check=False,
                timeout=30,
            )
        except subprocess.TimeoutExpired:
            self.fail("publish manifest validator exceeded its 30s deadline")

    def test_sc_storage_is_held_for_0_5_0_and_has_no_published_dependent(self):
        consumer = json.loads(
            (ROOT / "release/sc-publish-consumer-input.json").read_text()
        )
        self.assertNotIn("sc-storage", [c["package"] for c in consumer["crates"]])
        manifest = tomllib.loads((ROOT / "crates/sc-storage/Cargo.toml").read_text())
        self.assertIs(manifest["package"]["publish"], False)
        published = [c["package"] for c in consumer["crates"] if c["publish"]]
        self.assertEqual(
            published,
            [
                "sc-config",
                "sc-transport",
                "sc-command",
                "sc-runtime",
                "sc-cron",
                "sc-cron-commands",
            ],
        )
        for name in published:
            deps = tomllib.loads((ROOT / "crates" / name / "Cargo.toml").read_text())
            for table in ("dependencies", "build-dependencies", "dev-dependencies"):
                self.assertNotIn("sc-storage", deps.get(table, {}), name)

    def planted_workspace_failures(self, planned):
        """Compare a plan with a workspace of one public and one held crate."""
        spec = importlib.util.spec_from_file_location(
            "release_plan_dry_run", ROOT / "scripts/check_release_plan_dry_run.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["public", "held"]\n'
            )
            for name, extra in (("public", ""), ("held", "publish = false\n")):
                (root / name).mkdir()
                (root / name / "Cargo.toml").write_text(
                    f'[package]\nname = "{name}"\n{extra}'
                )
            return module.compare_publish_plan(root, planned)

    def test_release_plan_matching_the_workspace_passes(self):
        self.assertEqual(self.planted_workspace_failures(["public"]), [])

    def test_release_plan_with_a_held_crate_fails(self):
        (failure,) = self.planted_workspace_failures(["public", "held"])
        self.assertIn("workspace: public\n", failure)
        self.assertIn("publish plan: held, public", failure)

    def test_release_plan_missing_a_public_crate_fails(self):
        (failure,) = self.planted_workspace_failures([])
        self.assertIn("workspace: public\n", failure)
        self.assertTrue(failure.endswith("publish plan: "), failure)

    def test_release_plan_dry_run_passes(self):
        result = subprocess.run(
            [sys.executable, str(ROOT / "scripts/check_release_plan_dry_run.py")],
            env=tool_environment(),
            capture_output=True,
            text=True,
            check=False,
            timeout=120,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_workspace_and_publish_inventory_match(self):
        result = self.validate(ROOT)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
        actual = {
            str(path.parent.relative_to(ROOT))
            for path in (ROOT / "crates").glob("*/Cargo.toml")
        }
        self.assertEqual(set(workspace["members"]), actual)
        consumer = json.loads(
            (ROOT / "release/sc-publish-consumer-input.json").read_text()
        )
        public = {
            tomllib.loads(path.read_text())["package"]["name"]
            for path in (ROOT / "crates").glob("*/Cargo.toml")
            if tomllib.loads(path.read_text())["package"].get("publish", True)
            is not False
        }
        selected = {
            crate["package"] for crate in consumer["crates"] if crate["publish"]
        }
        self.assertEqual(
            selected, public, "every public workspace crate belongs to every release"
        )
        self.assertIn("crates/sc-runtime-db-sqlite", workspace["members"])

    def test_absent_publish_member_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            cargo = (
                (ROOT / "Cargo.toml").read_text().replace('    "crates/sc-cron",\n', "")
            )
            (root / "Cargo.toml").write_text(cargo)
            for relative in [
                Path("release/publish-artifacts.toml"),
                Path("release/publish-channel-contracts.toml"),
                *(
                    path.relative_to(ROOT)
                    for path in (ROOT / "crates").glob("*/Cargo.toml")
                ),
            ]:
                (root / relative).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(ROOT / relative, root / relative)
            result = self.validate(root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(
                "manifest references non-member crates: crates/sc-cron/Cargo.toml",
                result.stderr,
            )
