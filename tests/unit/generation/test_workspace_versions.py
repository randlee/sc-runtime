"""Workspace dependency version copies stay aligned with the package source."""

from pathlib import Path
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]


class WorkspaceVersionTests(unittest.TestCase):
    def test_workspace_dependency_versions_equal_package_version(self):
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
        version = workspace["package"]["version"]
        copies = {
            "sc-invoke",
            "sc-config",
            "sc-cron",
            "sc-runtime-db-sqlite",
            "sc-storage",
            "sc-command",
            "sc-transport",
            "sc-lint-attributes",
        }
        self.assertEqual(
            set(workspace["dependencies"]) - {"sc-observability-types"}, copies
        )
        for name in copies:
            with self.subTest(name=name):
                self.assertEqual(workspace["dependencies"][name]["version"], version)
        # This standalone compile-fail fixture cannot inherit the root workspace.
        fixture = tomllib.loads(
            (
                ROOT / "crates/sc-runtime/tests/fixtures/utoipa5-router/Cargo.toml"
            ).read_text()
        )
        self.assertEqual(fixture["dependencies"]["sc-transport"]["version"], version)

    def test_generator_injects_runtime_version_from_workspace(self):
        import importlib.util
        import tempfile

        spec = importlib.util.spec_from_file_location(
            "new_project", ROOT / "scripts/new_project.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"][
            "package"
        ]["version"]
        with tempfile.TemporaryDirectory() as directory:
            manifest = Path(directory) / "Cargo.toml"
            manifest.write_text(
                '[workspace.dependencies]\nsc-config = { version = "0.0.0" }\n'
            )
            module.render_workspace_runtime_version(Path(directory), version)
            parsed = tomllib.loads(manifest.read_text())
        self.assertEqual(
            parsed["workspace"]["dependencies"]["sc-config"]["version"], version
        )
