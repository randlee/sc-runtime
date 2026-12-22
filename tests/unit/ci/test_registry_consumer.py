"""The registry consumer check refuses every non-registry or inexact resolution."""

import importlib.util
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def load_check():
    spec = importlib.util.spec_from_file_location(
        "check_registry_consumer", ROOT / "scripts/check_registry_consumer.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


check = load_check()
CRATES = {"sc-runtime", "sc-transport"}


def package(name, version="0.7.0", source=check.CRATES_IO):
    return {"name": name, "version": version, "source": source}


def never_yanked(name, version):
    return False


def lock(version="0.7.0", resolved=None):
    resolved = (
        resolved
        or f"https://registry.npmjs.org/@synaptic-canvas/runtime-ui/-/runtime-ui-{version}.tgz"
    )
    return {
        "packages": {
            "node_modules/@synaptic-canvas/runtime-ui": {
                "version": version,
                "resolved": resolved,
            }
        }
    }


class CrateResolutionTests(unittest.TestCase):
    def test_exact_registry_versions_pass(self):
        metadata = {
            "packages": [
                package("sc-runtime"),
                package("sc-transport"),
                package("serde", "1.0.0"),
            ]
        }
        self.assertEqual(
            check.crate_errors(metadata, CRATES, "0.7.0", never_yanked), []
        )

    def test_no_resolved_crate_fails(self):
        metadata = {"packages": [package("serde", "1.0.0")]}
        self.assertEqual(
            check.crate_errors(metadata, CRATES, "0.7.0", never_yanked),
            ["no sc-runtime crate resolved"],
        )

    def test_checkout_path_source_fails(self):
        metadata = {"packages": [package("sc-runtime", source=None)]}
        self.assertIn(
            "not crates.io",
            check.crate_errors(metadata, CRATES, "0.7.0", never_yanked)[0],
        )

    def test_newer_caret_compatible_version_fails(self):
        metadata = {"packages": [package("sc-runtime", "0.7.1")]}
        self.assertIn(
            "expected 0.7.0",
            check.crate_errors(metadata, CRATES, "0.7.0", never_yanked)[0],
        )

    def test_yanked_version_fails(self):
        metadata = {"packages": [package("sc-runtime")]}
        errors = check.crate_errors(
            metadata, CRATES, "0.7.0", lambda name, version: True
        )
        self.assertEqual(errors, ["sc-runtime@0.7.0 is yanked"])


class NpmResolutionTests(unittest.TestCase):
    def test_registry_tarball_at_exact_version_passes(self):
        self.assertEqual(check.npm_errors(lock(), "0.7.0"), [])

    def test_project_without_ui_has_nothing_to_check(self):
        self.assertEqual(check.npm_errors(None, "0.7.0"), [])

    def test_missing_entry_fails(self):
        self.assertEqual(
            check.npm_errors({"packages": {}}, "0.7.0"),
            ["@synaptic-canvas/runtime-ui: not in ui/package-lock.json"],
        )

    def test_file_dependency_fails(self):
        errors = check.npm_errors(
            lock(resolved="file:../packages/sc-runtime-ui"), "0.7.0"
        )
        self.assertIn("not the npm registry", errors[0])

    def test_other_version_fails(self):
        errors = check.npm_errors(lock("0.7.1"), "0.7.0")
        self.assertIn("expected 0.7.0", errors[0])


if __name__ == "__main__":
    unittest.main()
