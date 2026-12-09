"""Every unavoidable internal runtime version copy matches Cargo's SSOT."""

from pathlib import Path
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]


class WorkspaceVersionTests(unittest.TestCase):
    def test_version_copies_equal_workspace_package_version(self):
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
        version = workspace["package"]["version"]
        copies = {
            "Cargo.toml": {
                "sc-invoke",
                "sc-config",
                "sc-cron",
                "sc-runtime-db-sqlite",
                "sc-storage",
                "sc-command",
                "sc-transport",
                "sc-lint-attributes",
            },
            "template/Cargo.toml": {
                "sc-config",
                "sc-transport",
                "sc-command",
                "sc-runtime",
                "sc-storage",
                "sc-runtime-db-sqlx",
                "sc-runtime-db-sqlite",
            },
            "template/workspace.template.toml": {
                "sc-config",
                "sc-transport",
                "sc-command",
                "sc-runtime",
                "sc-storage",
                "sc-runtime-db-sqlx",
                "sc-runtime-db-sqlite",
                "sc-invoke",
                "sc-cron",
            },
        }
        self.assertEqual(
            set(workspace["dependencies"]) - {"sc-observability-types"},
            copies["Cargo.toml"],
        )
        for manifest_path, names in copies.items():
            if manifest_path == "Cargo.toml":
                dependencies = workspace["dependencies"]
            else:
                manifest = tomllib.loads((ROOT / manifest_path).read_text())
                dependencies = manifest["workspace"]["dependencies"]
            for name in names:
                with self.subTest(manifest=manifest_path, dependency=name):
                    self.assertEqual(dependencies[name]["version"], version)

        # This standalone compile-fail fixture cannot inherit the root workspace.
        fixture = tomllib.loads(
            (
                ROOT / "crates/sc-runtime/tests/fixtures/utoipa5-router/Cargo.toml"
            ).read_text()
        )
        self.assertEqual(fixture["dependencies"]["sc-transport"]["version"], version)

        # The benchmark hook harness resolves workspace crates from its own lock.
        harness_lock = tomllib.loads(
            (ROOT / "scripts/benchmark/hook/harness/Cargo.lock").read_text()
        )
        harness_crates = {
            "monty-invoke",
            "sc-command",
            "sc-cron",
            "sc-invoke",
            "sc-record-attr",
            "sc-runtime-db-sqlite",
            "sc-storage",
        }
        locked_versions = {
            package["name"]: package["version"]
            for package in harness_lock["package"]
            if package["name"] in harness_crates
        }
        self.assertEqual(set(locked_versions), harness_crates)
        for name, locked_version in locked_versions.items():
            with self.subTest(manifest="hook Cargo.lock", dependency=name):
                self.assertEqual(locked_version, version)
