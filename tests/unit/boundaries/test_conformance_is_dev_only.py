"""Keep test-only crate features out of every production dependency graph."""

import json
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
PROTECTED_FEATURES = {
    "sc-storage": {
        "manifest": (ROOT / "crates/sc-storage/Cargo.toml").resolve(),
        "feature": "conformance",
    },
    "sc-runtime-db-sqlite": {
        "manifest": (ROOT / "crates/sc-runtime-db-sqlite/Cargo.toml").resolve(),
        "feature": "test-util",
    },
}


def production_enablers(metadata):
    """Find resolved workspace packages that can enable protected features."""
    packages = metadata["packages"]
    protected_dirs = {
        name: {
            Path(package["manifest_path"]).resolve().parent
            for package in packages
            if package["name"] == name
        }
        | {protected["manifest"].parent}
        for name, protected in PROTECTED_FEATURES.items()
    }
    protected_manifests = {
        protected["manifest"] for protected in PROTECTED_FEATURES.values()
    }
    findings = {}

    for package in packages:
        if Path(package["manifest_path"]).resolve() in protected_manifests:
            continue
        aliases = {name: set() for name in PROTECTED_FEATURES}
        direct = []
        for dependency in package.get("dependencies", []):
            if dependency.get("kind") == "dev":
                continue
            for name, protected in PROTECTED_FEATURES.items():
                path = dependency.get("path")
                if dependency["name"] != name and (
                    path is None or Path(path).resolve() not in protected_dirs[name]
                ):
                    continue
                alias = dependency.get("rename") or dependency["name"]
                aliases[name].add(alias)
                feature_name = protected["feature"]
                if feature_name in dependency.get("features", []):
                    direct.append(f"dependency {alias} enables {feature_name}")

        forwarded = []
        for feature, values in package.get("features", {}).items():
            for value in values:
                for name, protected in PROTECTED_FEATURES.items():
                    target = protected["feature"]
                    if any(
                        value in (f"{alias}/{target}", f"{alias}?/{target}")
                        for alias in aliases[name]
                    ):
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


def dependency(name, *, package_name="sc-storage", rename=None, kind=None, features=()):
    manifest = PROTECTED_FEATURES[package_name]["manifest"]
    return {
        "name": package_name,
        "rename": rename or name,
        "path": str(manifest.parent),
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


def sample_metadata(package, *, package_name="sc-storage"):
    protected = PROTECTED_FEATURES[package_name]
    return {
        "packages": [
            {
                "name": package_name,
                "id": f"path+file://{protected['manifest'].parent}#0.4.0",
                "manifest_path": str(protected["manifest"]),
            },
            package,
        ]
    }


class TestFeatureIsDevOnly(unittest.TestCase):
    def test_resolved_workspaces_have_no_production_enabler(self):
        for manifest in (ROOT / "Cargo.toml", ROOT / "template/Cargo.toml"):
            with self.subTest(manifest=manifest):
                self.assertEqual(
                    production_enablers(resolved_workspace_metadata(manifest)), {}
                )

    def test_detects_aliased_production_dependency_feature(self):
        package = workspace_package(
            dependencies=[dependency("storage", features=["conformance"])]
        )
        self.assertIn(
            "dependency storage enables conformance",
            production_enablers(sample_metadata(package))[package["manifest_path"]],
        )

    def test_detects_forwarded_feature_on_aliased_dependency(self):
        package = workspace_package(
            dependencies=[dependency("storage")],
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

    def test_detects_sqlite_test_util_production_dependency_feature(self):
        package = workspace_package(
            dependencies=[
                dependency(
                    "sqlite",
                    package_name="sc-runtime-db-sqlite",
                    features=["test-util"],
                )
            ]
        )
        self.assertIn(
            "dependency sqlite enables test-util",
            production_enablers(
                sample_metadata(package, package_name="sc-runtime-db-sqlite")
            )[package["manifest_path"]],
        )

    def test_detects_forwarded_sqlite_test_util_feature(self):
        package = workspace_package(
            dependencies=[dependency("sqlite", package_name="sc-runtime-db-sqlite")],
            features={"tests": ["sqlite?/test-util"]},
        )
        self.assertEqual(
            production_enablers(
                sample_metadata(package, package_name="sc-runtime-db-sqlite")
            )[package["manifest_path"]],
            ["feature tests forwards sqlite?/test-util"],
        )

    def test_sqlite_dev_dependency_feature_does_not_count_as_production(self):
        package = workspace_package(
            dependencies=[
                dependency(
                    "sqlite",
                    package_name="sc-runtime-db-sqlite",
                    kind="dev",
                    features=["test-util"],
                )
            ],
            features={"tests": ["sqlite/test-util"]},
        )
        self.assertEqual(
            production_enablers(
                sample_metadata(package, package_name="sc-runtime-db-sqlite")
            ),
            {},
        )


if __name__ == "__main__":
    unittest.main()
