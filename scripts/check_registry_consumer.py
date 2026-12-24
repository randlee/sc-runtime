"""Prove a generated project uses the published sc-runtime artifacts.

Usage: check_registry_consumer.py <generated-project> <version>

Every crate named in release/publish-artifacts.toml that the project resolves
must come from crates.io at exactly <version> and must not be yanked; at least
one must resolve. When the project has a UI, its npm lock must resolve
@synaptic-canvas/runtime-ui from the GitHub release asset at exactly <version>.
"""

import json
import subprocess
import sys
import tomllib
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
RELEASES = "https://github.com/randlee/sc-runtime/releases/download"


def published_crates() -> set[str]:
    manifest = tomllib.loads((ROOT / "release/publish-artifacts.toml").read_text())
    return {
        crate["package"] for crate in manifest.get("crates", []) if crate.get("package")
    }


def crate_errors(metadata: dict, crates: set[str], version: str, yanked) -> list[str]:
    resolved = [p for p in metadata.get("packages", []) if p["name"] in crates]
    if not resolved:
        return ["no sc-runtime crate resolved"]
    errors = []
    for package in resolved:
        name = package["name"]
        if package.get("source") != CRATES_IO:
            errors.append(f"{name}: source {package.get('source')} is not crates.io")
        elif package["version"] != version:
            errors.append(f"{name}: resolved {package['version']}, expected {version}")
        elif yanked(name, version):
            errors.append(f"{name}@{version} is yanked")
    return errors


def npm_errors(lock: dict | None, version: str) -> list[str]:
    if lock is None:
        return []
    entry = lock.get("packages", {}).get("node_modules/@synaptic-canvas/runtime-ui")
    if entry is None:
        return ["@synaptic-canvas/runtime-ui: not in ui/package-lock.json"]
    errors = []
    if entry.get("version") != version:
        errors.append(
            f"@synaptic-canvas/runtime-ui: resolved {entry.get('version')}, expected {version}"
        )
    expected = f"{RELEASES}/v{version}/synaptic-canvas-runtime-ui-{version}.tgz"
    if entry.get("resolved") != expected:
        errors.append(
            f"@synaptic-canvas/runtime-ui: resolved from {entry.get('resolved')}, expected {expected}"
        )
    return errors


def crates_io_yanked(name: str, version: str) -> bool:
    request = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{name}/{version}",
        headers={"User-Agent": "sc-runtime-registry-consumer"},
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        return bool(json.load(response)["version"]["yanked"])


def main(argv: list[str]) -> int:
    project, version = Path(argv[0]), argv[1]
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1"],
            cwd=project,
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    lock_path = project / "ui/package-lock.json"
    lock = json.loads(lock_path.read_text()) if lock_path.exists() else None
    errors = crate_errors(metadata, published_crates(), version, crates_io_yanked)
    if lock is None and (project / "ui/package.json").is_file():
        errors.append("missing ui/package-lock.json")
    errors += npm_errors(lock, version)
    for error in errors:
        print(f"RELEASE.REGISTRY_CONSUMER: {error}", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
