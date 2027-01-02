"""The consumer manifest retains every publish crate and rejects missing members."""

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

    def test_storage_and_sqlite_are_published_before_their_dependents(self):
        consumer = json.loads(
            (ROOT / "release/sc-publish-consumer-input.json").read_text()
        )
        published = [
            crate["package"] for crate in consumer["crates"] if crate["publish"]
        ]
        self.assertEqual(
            published,
            [
                "sc-config",
                "sc-transport",
                "sc-command",
                "sc-runtime",
                "sc-record-attr",
                "sc-storage",
                "sc-runtime-db-sqlite",
                "sc-runtime-db-sqlx",
                "sc-invoke",
                "monty-invoke",
                "sc-cron",
                "sc-runtime-desktop",
                "sc-script",
                "sc-ai",
            ],
        )
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
        for name in ("sc-storage", "sc-runtime-db-sqlite", "sc-runtime-db-sqlx"):
            manifest = tomllib.loads(
                (ROOT / "crates" / name / "Cargo.toml").read_text()
            )
            self.assertIs(manifest["package"]["publish"], True)
        for name in ("sc-runtime-db-sqlite", "sc-runtime-db-sqlx"):
            manifest = tomllib.loads(
                (ROOT / "crates" / name / "Cargo.toml").read_text()
            )
            self.assertEqual(
                manifest["dependencies"]["sc-storage"]["workspace"],
                True,
            )
            self.assertEqual(
                workspace["dependencies"]["sc-storage"]["version"],
                workspace["package"]["version"],
            )

    def test_declared_publish_list_check_passes(self):
        result = subprocess.run(
            [
                sys.executable,
                str(ROOT / ".github/scripts/check_publish_plan.py"),
                "--manifest",
                str(ROOT / "release/publish-artifacts.toml"),
                "--workspace-toml",
                str(ROOT / "Cargo.toml"),
            ],
            cwd=ROOT,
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
                (ROOT / "Cargo.toml")
                .read_text()
                .replace('    "crates/sc-runtime-db-sqlite",\n', "")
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
                "manifest references non-member crates: crates/sc-runtime-db-sqlite/Cargo.toml",
                result.stderr,
            )
