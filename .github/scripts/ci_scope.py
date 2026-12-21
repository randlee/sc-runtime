"""Classify whether changed paths require the runtime CI jobs.

Documentation-only pull requests run only the fast documentation check.
"""

from __future__ import annotations

import subprocess
import sys
from collections.abc import Iterable

RUNTIME_PREFIXES = (
    ".github/",
    ".just/",
    ".sc-lint/",
    "boundaries/",
    "crates/",
    "dev/",
    "packages/",
    "release/",
    "scripts/",
    "template/",
    "tests/",
    "tools/",
    "wizard/",
)
RUNTIME_FILES = {
    "Cargo.lock",
    "Cargo.toml",
    "Justfile",
    "deny.toml",
    "install.py",
    "requirements-generation.txt",
    "sc-lint.toml",
}


def requires_runtime(changed_paths: Iterable[str]) -> bool:
    """Return whether any path can change the Rust build, template, or CI."""
    return any(
        path in RUNTIME_FILES
        or path.startswith("rust-toolchain")
        or path.startswith(RUNTIME_PREFIXES)
        for path in changed_paths
        if path
    )


def requires_sc_config(changed_paths: Iterable[str]) -> bool:
    """Return whether the Python wheel's inputs changed."""
    paths = tuple(changed_paths)
    return requires_runtime(paths) and any(
        path.startswith(
            (
                "crates/sc-config/",
                "crates/sc-config-py/",
                ".sc-lint/",
                ".github/actions/",
            )
        )
        or path
        in {
            "Cargo.toml",
            "Cargo.lock",
            "Justfile",
            "scripts/run_sc_config_py_wheel_test.py",
            "tests/unit/ci/test_sc_config_py_wheel_recipe.py",
            ".github/workflows/sc-config-py.yml",
        }
        for path in paths
    )


def requires_public_api(changed_paths: Iterable[str]) -> bool:
    """Return whether a runtime change affects public API verification."""
    paths = tuple(changed_paths)
    return requires_runtime(paths) and any(
        path.startswith(("crates/", "docs/api/", ".github/actions/"))
        or path in {"Cargo.toml", "Cargo.lock", ".github/workflows/public-api.yml"}
        for path in paths
    )


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print("usage: ci_scope.py <range-start> <head>", file=sys.stderr)
        return 2
    changed = subprocess.run(
        ["git", "diff", "--name-only", "--no-renames", "-z", argv[1], argv[2]],
        check=True,
        capture_output=True,
    ).stdout
    paths = changed.decode("utf-8", errors="surrogateescape").split("\0")
    print(f"runtime={str(requires_runtime(paths)).lower()}")
    print(f"sc_config={str(requires_sc_config(paths)).lower()}")
    print(f"public_api={str(requires_public_api(paths)).lower()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
