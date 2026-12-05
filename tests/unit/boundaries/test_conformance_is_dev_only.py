"""Keep sc-storage's conformance feature out of every production dependency graph."""

import json
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
STORAGE_MANIFEST = (ROOT / "crates/sc-storage/Cargo.toml").resolve()


def production_enablers(metadata):
    """Find resolved workspace packages that can enable conformance in production."""
    packages = metadata["packages"]
    storage_dirs = {
        Path(package["manifest_path"]).resolve().parent
        for package in packages
        if package["name"] == "sc-storage"
    }
    storage_dirs.add(STORAGE_MANIFEST.parent)
    findings = {}

    for package in packages:
        if Path(package["manifest_path"]).resolve() == STORAGE_MANIFEST:
            continue
        aliases = set()
        direct = []
        for dependency in package.get("dependencies", []):
            path = dependency.get("path")
            if dependency["name"] != "sc-storage" and (
                path is None or Path(path).resolve() not in storage_dirs
            ):
                continue
            if dependency.get("kind") == "dev":
                continue
            alias = dependency.get("rename") or dependency["name"]
            aliases.add(alias)
            if "conformance" in dependency.get("features", []):
                direct.append(f"dependency {alias} enables conformance")

        forwarded = []
        for feature, values in package.get("features", {}).items():
            for value in values:
                for alias in aliases:
                    if value in (f"{alias}/conformance", f"{alias}?/conformance"):
                        forwarded.append(f"feature {feature} forwards {value}")
        reasons = direct + forwarded
        if reasons:
            findings[package["manifest_path"]] = reasons
    return findings


def resolved_workspace_metadata(manifest):
    result = subprocess.run(
        [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
            str(manifest),
        ],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(result.stdout)


def dependency(name, *, rename=None, kind=None, features=()):
    return {
        "name": name,
        "rename": rename,
        "path": str(STORAGE_MANIFEST.parent),
        "kind": kind,
        "features": list(features),
    }


def workspace_package(*, dependencies=(), features=None):
    return {
        "name": "consumer",
        "id": "path+file:///workspace/crates/consumer#0.1.0",
        "manifest_path": "/workspace/crates/consumer/Cargo.toml",
        "dependencies": list(dependencies),
        "features": features or {},
    }


def sample_metadata(package):
    return {
        "packages": [
            {
                "name": "sc-storage",
                "id": "path+file:///workspace/crates/sc-storage#0.4.0",
                "manifest_path": str(STORAGE_MANIFEST),
            },
            package,
        ]
    }


class ConformanceIsDevOnly(unittest.TestCase):
    def test_resolved_workspaces_have_no_production_enabler(self):
        for manifest in (ROOT / "Cargo.toml", ROOT / "template/Cargo.toml"):
            with self.subTest(manifest=manifest):
                self.assertEqual(
                    production_enablers(resolved_workspace_metadata(manifest)), {}
                )

    def test_detects_aliased_production_dependency_feature(self):
        package = workspace_package(
            dependencies=[
                dependency("storage", rename="storage", features=["conformance"])
            ]
        )
        self.assertIn(
            "dependency storage enables conformance",
            production_enablers(sample_metadata(package))[package["manifest_path"]],
        )

    def test_detects_forwarded_feature_on_aliased_dependency(self):
        package = workspace_package(
            dependencies=[dependency("storage", rename="storage")],
            features={
                "default": ["storage/conformance"],
                "weak": ["storage?/conformance"],
            },
        )
        self.assertEqual(
            production_enablers(sample_metadata(package))[package["manifest_path"]],
            [
                "feature default forwards storage/conformance",
                "feature weak forwards storage?/conformance",
            ],
        )

    def test_dev_dependency_feature_does_not_count_as_production(self):
        package = workspace_package(
            dependencies=[dependency("storage", kind="dev", features=["conformance"])],
            features={"tests": ["storage/conformance"]},
        )
        self.assertEqual(production_enablers(sample_metadata(package)), {})


if __name__ == "__main__":
    unittest.main()
