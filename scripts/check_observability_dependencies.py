#!/usr/bin/env python3
"""Enforce the public-SDK observability boundary on resolved normal and build package identities."""

import json
import importlib.util
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parent.parent
# Repo-only preflight reuses the shared process-group/taskkill owner. Resolve
# from this file, never the caller's cwd; marker state is set only in children.
_owned_spec = importlib.util.spec_from_file_location(
    "sc_runtime_owned_commands", ROOT / "tests/integration/generation/owned_process.py"
)
_owned = importlib.util.module_from_spec(_owned_spec)
_owned_spec.loader.exec_module(_owned)
OWNERS = (
    "sc-storage",
    "sc-config",
    "sc-transport",
    "sc-command",
    "sc-runtime",
    "sc-runtime-desktop",
    "sc-runtime-db-sqlite",
)
TESTING_MANIFESTS = (
    "crates/sc-config/Cargo.toml",
    "crates/sc-runtime/Cargo.toml",
    "crates/sc-runtime-db-sqlite/Cargo.toml",
    "crates/sc-runtime-desktop/Cargo.toml",
    "crates/sc-transport/Cargo.toml",
)
TESTING_VERSION = "0.1"
NO_TYPES = frozenset({"sc-storage", "sc-config", "sc-transport"})
FORBIDDEN = frozenset(
    {
        "sc-observability",
        "sc-observability-otlp",
        "sc-observability-dev-adapter",
    }
)


def check_graph(metadata, owner):
    """Reject forbidden packages reachable through any resolved normal or build edge.

    Edge aliases never determine identity: deps[].pkg selects packages[].name.
    Target-specific edges are included; dev-only edges are excluded.
    """
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    pending = [pid for pid, package in packages.items() if package["name"] == owner]
    if len(pending) != 1:
        raise ValueError(f"expected one package identity for {owner}")
    visited = set()
    while pending:
        package_id = pending.pop()
        if package_id in visited:
            continue
        visited.add(package_id)
        package = packages[package_id]
        if package["name"] in FORBIDDEN or (
            owner in NO_TYPES and package["name"] == "sc-observability-types"
        ):
            raise ValueError(
                f"{owner} normal/build dependency reaches {package['name']} ({package_id})"
            )
        for edge in nodes[package_id]["deps"]:
            if any(kind["kind"] in (None, "build") for kind in edge["dep_kinds"]):
                pending.append(edge["pkg"])

    return visited


def check_command_manifest(manifest):
    if manifest.get("dependencies", {}).get("sc-observability-types") != "=1.5.0":
        raise ValueError("command must pin registry sc-observability-types to =1.5.0")


def check_testing_manifest(manifest, version, workspace_helper=None):
    """Validate the published helper edges and other path dependency versions."""
    owner = manifest["package"]["name"]
    workspace_expected = {
        "git": "https://github.com/randlee/hexide",
        "rev": "0659ff7",
        "features": ["tokio"],
    }
    if workspace_helper is not None and workspace_helper != workspace_expected:
        raise ValueError("workspace: expected the exact hexide-testing dependency")

    def resolve(spec):
        if isinstance(spec, dict) and spec.get("workspace") is True:
            if workspace_helper is None or set(spec) - {"workspace", "optional"}:
                raise ValueError(f"{owner}: invalid inherited hexide-testing edge")
            return {
                **workspace_helper,
                **({"optional": spec["optional"]} if "optional" in spec else {}),
            }
        return spec

    expected = TESTING_VERSION
    if owner in {"sc-runtime-db-sqlite", "sc-runtime-desktop"}:
        expected = {"version": TESTING_VERSION, "features": ["tokio"]}
    dev_spec = manifest.get("dev-dependencies", {}).get("hexide-testing")
    if workspace_helper is not None and dev_spec != {"workspace": True}:
        raise ValueError(f"{owner}: expected the inherited hexide-testing dev edge")
    if resolve(dev_spec) != (
        workspace_expected if dev_spec == {"workspace": True} else expected
    ):
        raise ValueError(f"{owner}: expected the exact hexide-testing dev edge")

    if owner in {"sc-runtime", "sc-runtime-db-sqlite"}:
        fixture_spec = manifest.get("dependencies", {}).get("hexide-testing")
        resolved_fixture = {**workspace_expected, "optional": True}
        if resolve(fixture_spec) != resolved_fixture:
            raise ValueError(
                f"{owner}: expected the optional hexide-testing fixture edge"
            )
        features = manifest.get("features", {})
        if "dep:hexide-testing" not in features.get("test-util", ()) or any(
            enabled.split("/", 1)[0].removesuffix("?")
            in {"dep:hexide-testing", "hexide-testing", "test-util"}
            for feature, enables in features.items()
            if feature != "test-util"
            for enabled in enables
        ):
            raise ValueError(
                f"{owner}: hexide-testing must be enabled only by test-util"
            )

    def check(table, global_table=False):
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for alias, spec in table.get(kind, {}).items():
                # Cargo omits a versionless checkout self edge from published metadata.
                if (
                    owner == "sc-runtime-db-sqlite"
                    and global_table
                    and kind == "dev-dependencies"
                    and alias == owner
                    and spec
                    == {
                        "path": ".",
                        "default-features": False,
                        "features": ["test-util"],
                    }
                ):
                    continue
                helper = alias == "hexide-testing" or (
                    isinstance(spec, dict)
                    and (
                        spec.get("package") == "hexide-testing"
                        or spec.get("path") == "../hexide-testing"
                    )
                )
                if helper:
                    dev_edge = kind == "dev-dependencies" and resolve(spec) == resolve(
                        dev_spec
                    )
                    fixture_edge = (
                        owner in {"sc-runtime", "sc-runtime-db-sqlite"}
                        and kind == "dependencies"
                        and resolve(spec) == resolved_fixture
                    )
                    if not (
                        global_table
                        and alias == "hexide-testing"
                        and (dev_edge or fixture_edge)
                    ):
                        raise ValueError(f"{owner}: extra hexide-testing edge")
                elif (
                    isinstance(spec, dict)
                    and "path" in spec
                    and spec.get("version") != version
                ):
                    raise ValueError(
                        f"{owner}: path dependency {alias} must use {version}"
                    )

    check(manifest, True)
    for table in manifest.get("target", {}).values():
        check(table)


def run_metadata(command, cwd, context, timeout=_owned.FAILURE_GUARD):
    """Bound Cargo and all owned descendants using the shared validated helper."""
    try:
        result = _owned.run(
            command,
            cwd=cwd,
            timeout=timeout,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError(
            f"{context}: Cargo metadata timed out after {timeout}s; owned leader reaped"
        ) from exc
    except (OSError, RuntimeError, TimeoutError, subprocess.SubprocessError) as exc:
        raise RuntimeError(
            f"{context}: owned Cargo metadata execution or cleanup failed: {exc}"
        ) from exc
    if result.returncode:
        raise RuntimeError(
            f"{context}: Cargo metadata failed ({result.returncode}): {result.stderr.strip()}"
        )
    return json.loads(result.stdout)


def resolved_metadata():
    # Resolve all supported workspace features without compiling them.
    return run_metadata(
        ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"],
        ROOT,
        "workspace observability graph",
    )


def main():
    check_command_manifest(
        tomllib.loads((ROOT / "crates/sc-command/Cargo.toml").read_text())
    )
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
    version = workspace["package"]["version"]
    for path in TESTING_MANIFESTS:
        check_testing_manifest(
            tomllib.loads((ROOT / path).read_text()),
            version,
            workspace["dependencies"]["hexide-testing"],
        )
    metadata = resolved_metadata()
    for owner in OWNERS:
        check_graph(metadata, owner)
    print("observability normal/build dependency boundary: PASS (seven SDKs)")


if __name__ == "__main__":
    main()
