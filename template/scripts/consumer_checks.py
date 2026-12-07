#!/usr/bin/env python3
"""Consumer-owned checks invoked by the generated Justfile.

The sc-observability pin lives in the workspace manifest. Consumers may bump
that version; this script reads it instead of embedding a version literal.
The durable check is the absence of sc-observability-otlp.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

# Store crates are derived from crates/store-* in build_cli. Do not list them
# here; a later engine would otherwise need another manual edit.
SERVER_ONLY = (
    "axum",
    "rmcp",
    "sqlx",
    "sc-runtime",
    "sc-observability",
    "service",
    "daemon",
    "utoipa",
    "utoipa-axum",
    "schemars",
    "fd-lock",
)


def fail(message: str) -> None:
    print(message, file=sys.stderr)
    raise SystemExit(1)


def manifest_package_name(crate: Path) -> str:
    """`[package] name` from a crate manifest."""
    section = ""
    for line in (crate / "Cargo.toml").read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
            continue
        if section != "[package]":
            continue
        if stripped.startswith("name") and "=" in stripped:
            return stripped.split("=", 1)[1].strip().strip('"')
    fail(f"{crate / 'Cargo.toml'} has no package name")
    return ""


def cli_package() -> str:
    return manifest_package_name(Path("crates/cli"))


def daemon_package() -> str:
    return manifest_package_name(Path("crates/daemon"))


def cargo_tree(package: str) -> str:
    completed = subprocess.run(
        ["cargo", "tree", "-p", package, "-e", "normal", "--prefix", "none"],
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if completed.returncode != 0:
        fail(completed.stderr.strip() or f"cargo tree -p {package} failed")
    return completed.stdout


def package_names(tree: str) -> list[str]:
    names = []
    for line in tree.splitlines():
        token = line.split(" ", 1)[0]
        if token:
            names.append(token)
    return names


def workspace_dep_version(text: str, name: str) -> str | None:
    in_section = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            in_section = stripped == "[workspace.dependencies]"
            continue
        if not in_section or stripped.split("=", 1)[0].strip() != name:
            continue
        matched = re.search(r'version\s*=\s*"([^"]+)"', stripped) or re.search(
            r'=\s*"([^"]+)"', stripped
        )
        if matched:
            return matched.group(1)
    return None


def server_only_names(crates: Path = Path("crates")) -> set[str]:
    """Fixed server crates plus the package name of every server directory."""
    names = set(SERVER_ONLY)
    if not crates.is_dir():
        return names
    for path in crates.iterdir():
        if not path.is_dir() or not (path / "Cargo.toml").is_file():
            continue
        if path.name in {"daemon", "service"} or path.name.startswith("store-"):
            names.add(manifest_package_name(path))
    return names


def observability() -> None:
    root = Path("Cargo.toml").read_text(encoding="utf-8")
    daemon = Path("crates/daemon/Cargo.toml").read_text(encoding="utf-8")
    service = Path("crates/service/Cargo.toml").read_text(encoding="utf-8")
    combined = root + daemon + service
    if "sc-observability-otlp" in combined:
        fail("sc-observability-otlp is present")
    if not workspace_dep_version(root, "sc-observability"):
        fail("workspace.dependencies must declare sc-observability")
    if not workspace_dep_version(root, "sc-observability-types"):
        fail("workspace.dependencies must declare sc-observability-types")
    if re.search(r"(?m)^sc-observability(?:\.workspace)?\s*=", daemon) is None:
        fail("crates/daemon must require sc-observability")


def build_cli() -> None:
    print(
        "cargo build --workspace is the exemption; it is not the shipped agent binary",
        file=sys.stderr,
    )
    names = package_names(cargo_tree(cli_package()))
    found = [name for name in names if name in server_only_names()]
    if found:
        fail("server-only crates in the cli normal tree: " + ", ".join(found))


def build_daemon() -> None:
    previous_bytecode_setting = sys.dont_write_bytecode
    try:
        sys.dont_write_bytecode = True
        from dependency_policy import daemon_scratch_errors
    finally:
        sys.dont_write_bytecode = previous_bytecode_setting

    completed = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if completed.returncode != 0:
        fail(completed.stderr.strip() or "cargo metadata failed")
    # CI may force ANSI colors on repeated nodes; this output is a data format.
    tree = subprocess.run(
        [
            "cargo",
            "tree",
            "--color",
            "never",
            "-p",
            daemon_package(),
            "-e",
            "normal",
            "--locked",
            "--prefix",
            "depth",
            "--format",
            "|{p}",
        ],
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if tree.returncode != 0:
        fail(tree.stderr.strip() or "cargo tree failed")
    try:
        errors = daemon_scratch_errors(
            json.loads(completed.stdout), Path("crates/daemon/Cargo.toml"), tree.stdout
        )
    except (KeyError, TypeError, ValueError) as error:
        fail(f"invalid daemon dependency metadata: {error}")
    if errors:
        fail("; ".join(errors))


def main() -> None:
    command = sys.argv[1] if len(sys.argv) > 1 else ""
    if command == "observability":
        observability()
    elif command == "build-cli":
        build_cli()
    elif command == "build-daemon":
        build_daemon()
    else:
        fail("usage: consumer_checks.py observability|build-cli|build-daemon")


if __name__ == "__main__":
    main()
