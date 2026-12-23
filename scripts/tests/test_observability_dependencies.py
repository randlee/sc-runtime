"""Shared types-only dependency check: actual workspace graph and negative fixtures."""

import importlib.util
from pathlib import Path
import unittest
from unittest import mock
import subprocess
import tomllib

SPEC = importlib.util.spec_from_file_location(
    "observability_dependencies",
    Path(__file__).resolve().parents[1] / "check_observability_dependencies.py",
)
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class TestingManifestTests(unittest.TestCase):
    pin = {"version": "0.2", "features": ["tokio"]}

    @staticmethod
    def version():
        return tomllib.loads((CHECK.ROOT / "Cargo.toml").read_text())["workspace"][
            "package"
        ]["version"]

    def manifest(self):
        return {
            "package": {"name": "sc-storage"},
            "dev-dependencies": {"hexide-testing": {"workspace": True}},
        }

    def test_current_testing_manifests_use_the_exact_published_helper_edge(self):
        workspace = tomllib.loads((CHECK.ROOT / "Cargo.toml").read_text())["workspace"]
        for path in CHECK.TESTING_MANIFESTS:
            with self.subTest(path=path):
                CHECK.check_testing_manifest(
                    tomllib.loads((CHECK.ROOT / path).read_text()),
                    workspace["package"]["version"],
                    workspace["dependencies"]["hexide-testing"],
                )

    def test_workspace_helper_pin_and_inherited_edge(self):
        manifest = self.manifest()
        CHECK.check_testing_manifest(
            manifest,
            self.version(),
            self.pin,
        )
        with self.assertRaises(ValueError):
            CHECK.check_testing_manifest(
                manifest, self.version(), {"version": "0.2.0", "features": ["tokio"]}
            )

    def test_workspace_rejects_wrong_version_and_direct_registry_edge(self):
        manifest = self.manifest()
        with self.assertRaises(ValueError):
            CHECK.check_testing_manifest(
                manifest, self.version(), {**self.pin, "version": "0.3"}
            )
        with self.assertRaises(ValueError):
            CHECK.check_testing_manifest(
                manifest,
                self.version(),
                {
                    "git": "https://github.com/randlee/hexide",
                    "rev": "0659ff7",
                    "features": ["tokio"],
                },
            )
        manifest["dev-dependencies"]["hexide-testing"] = "0.2"
        with self.assertRaises(ValueError):
            CHECK.check_testing_manifest(manifest, self.version(), self.pin)

    def test_exclusion_does_not_allow_another_unversioned_or_misaligned_path(self):
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for version in (None, "0.3.0"):
                manifest = self.manifest()
                edge = {"path": "../sc-config"}
                if version is not None:
                    edge["version"] = version
                manifest.setdefault(kind, {})["sc-config"] = edge
                with (
                    self.subTest(kind=kind, version=version),
                    self.assertRaisesRegex(
                        ValueError, "path dependency sc-config must use"
                    ),
                ):
                    CHECK.check_testing_manifest(manifest, self.version(), self.pin)

    def test_helper_cannot_be_aliased_normal_or_target_specific(self):
        for alias, edge in (
            ("alias", {"package": "hexide-testing", "version": "0.1"}),
            ("alias", {"path": "../hexide-testing", "version": self.version()}),
            ("hexide-testing", "0.2"),
        ):
            for target in (False, True):
                manifest = self.manifest()
                table = (
                    manifest.setdefault("target", {}).setdefault("cfg(unix)", {})
                    if target
                    else manifest
                )
                table["dependencies"] = {alias: edge}
                with (
                    self.subTest(edge=edge, target=target),
                    self.assertRaisesRegex(ValueError, "extra hexide-testing edge"),
                ):
                    CHECK.check_testing_manifest(manifest, self.version(), self.pin)

    def test_helper_dev_edge_cannot_gain_version_or_features(self):
        for edge in (
            {"version": "0.3"},
            self.pin,
            {"version": "0.2", "default-features": False},
        ):
            manifest = self.manifest()
            manifest["dev-dependencies"]["hexide-testing"] = edge
            with (
                self.subTest(edge=edge),
                self.assertRaisesRegex(
                    ValueError, "expected the inherited hexide-testing dev edge"
                ),
            ):
                CHECK.check_testing_manifest(manifest, self.version(), self.pin)


def graph(owner, package, transitive=False, kind=None):
    def edge(package_id):
        return {
            "name": "innocent_alias",
            "pkg": package_id,
            "dep_kinds": [{"kind": kind, "target": "cfg(unix)"}],
        }

    return {
        "packages": [
            {"id": "owner", "name": owner},
            {"id": "bridge", "name": "bridge"},
            {"id": "hidden", "name": package},
        ],
        "resolve": {
            "nodes": [
                {"id": "owner", "deps": [edge("bridge" if transitive else "hidden")]},
                {"id": "bridge", "deps": [edge("hidden")]},
                {"id": "hidden", "deps": []},
            ]
        },
    }


class ObservabilityDependencies(unittest.TestCase):
    def test_actual_workspace_normal_and_build_graph_for_all_libraries(self):
        metadata = CHECK.resolved_metadata()
        for owner in CHECK.OWNERS:
            with self.subTest(owner=owner):
                CHECK.check_graph(metadata, owner)

    def test_rejects_actual_package_identity_through_alias_and_transitive_edges(self):
        for owner in CHECK.OWNERS:
            for forbidden in CHECK.FORBIDDEN:
                for transitive in (False, True):
                    with self.subTest(
                        owner=owner, package=forbidden, transitive=transitive
                    ):
                        with self.assertRaisesRegex(ValueError, forbidden):
                            CHECK.check_graph(
                                graph(owner, forbidden, transitive), owner
                            )

    def test_types_allowed_only_for_contract_sdks(self):
        for owner in CHECK.OWNERS:
            if owner in CHECK.NO_TYPES:
                with self.assertRaisesRegex(ValueError, "sc-observability-types"):
                    CHECK.check_graph(
                        graph(owner, "sc-observability-types", transitive=True), owner
                    )
            else:
                CHECK.check_graph(
                    graph(owner, "sc-observability-types", transitive=True), owner
                )

    def test_build_edges_rejected_and_dev_edges_excluded(self):
        for owner in CHECK.OWNERS:
            for forbidden in CHECK.FORBIDDEN:
                with self.subTest(owner=owner, forbidden=forbidden):
                    with self.assertRaisesRegex(ValueError, forbidden):
                        CHECK.check_graph(graph(owner, forbidden, True, "build"), owner)
                    CHECK.check_graph(graph(owner, forbidden, True, "dev"), owner)

    def test_command_pin_is_exact(self):
        CHECK.check_command_manifest(
            {"dependencies": {"sc-observability-types": "=1.5.0"}}
        )
        for spec in ("1.5.0", "=1.5.1", {"version": "=1.5.0", "path": "local"}):
            with self.subTest(spec=spec), self.assertRaises(ValueError):
                CHECK.check_command_manifest(
                    {"dependencies": {"sc-observability-types": spec}}
                )

    def test_mixed_edge_still_rejects_normal_reachability(self):
        metadata = graph("sc-runtime", "sc-observability")
        metadata["resolve"]["nodes"][0]["deps"][0]["dep_kinds"].append(
            {"kind": "dev", "target": None},
        )
        with self.assertRaisesRegex(ValueError, "sc-observability"):
            CHECK.check_graph(metadata, "sc-runtime")

    def test_metadata_timeout_uses_validated_tree_owner(self):
        with mock.patch.object(
            CHECK._owned, "run", side_effect=subprocess.TimeoutExpired("cargo", 1)
        ) as run:
            with self.assertRaisesRegex(
                RuntimeError, "workspace.*timed out.*leader reaped"
            ):
                CHECK.run_metadata(["cargo"], ".", "workspace", timeout=1)
            self.assertEqual(run.call_args.kwargs["timeout"], 1)
            self.assertEqual(run.call_args.kwargs["stdin"], subprocess.DEVNULL)

    def test_missing_root_fails_closed(self):
        with self.assertRaisesRegex(ValueError, "expected one package identity"):
            CHECK.check_graph(graph("other", "sc-observability-types"), "sc-runtime")


if __name__ == "__main__":
    unittest.main()
