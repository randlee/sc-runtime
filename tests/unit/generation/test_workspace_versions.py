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

        # Standalone benchmark harnesses have their own locks, so discover all
        # script locks and verify every workspace crate version they contain.
        expected_lock_crates = {
            "scripts/benchmark/hook/harness/Cargo.lock": {
                "monty-invoke",
                "sc-command",
                "sc-cron",
                "sc-invoke",
                "sc-record-attr",
                "sc-runtime-db-sqlite",
                "sc-storage",
            },
            "scripts/benchmark/sqlite/runtime/Cargo.lock": {
                "sc-record-attr",
                "sc-runtime-db-sqlite",
                "sc-storage",
            },
        }
        lock_files = {
            path.relative_to(ROOT).as_posix(): path
            for path in (ROOT / "scripts").rglob("Cargo.lock")
        }
        self.assertLessEqual(set(expected_lock_crates), set(lock_files))
        internal_crates = set()
        for manifest_path in (ROOT / "crates").glob("*/Cargo.toml"):
            package = tomllib.loads(manifest_path.read_text()).get("package", {})
            if package.get("version") == {"workspace": True}:
                internal_crates.add(package["name"])
        for lock_name, lock_path in lock_files.items():
            lock = tomllib.loads(lock_path.read_text())
            locked = [
                package
                for package in lock["package"]
                if package["name"] in internal_crates
            ]
            names = {package["name"] for package in locked}
            if lock_name in expected_lock_crates:
                with self.subTest(lock=lock_name):
                    self.assertEqual(names, expected_lock_crates[lock_name])
            for package in locked:
                with self.subTest(lock=lock_name, dependency=package["name"]):
                    self.assertEqual(package["version"], version)
