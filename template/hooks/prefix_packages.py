#!/usr/bin/env python3
"""Prefix generated package names with the project name.

The template workspace keeps role names (`store-sqlite`, `api-types`, …) so
`cargo test -p store-sqlite --manifest-path template/Cargo.toml` still
selects those crates. This hook runs after Liquid, inside the generated
project. It does not change Rust crate names: `[lib] name` stays the role,
and dependency keys stay the role. The package name becomes `<project>-<role>`.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

_NAME = re.compile(r'^(\s*name\s*=\s*)"([^"]+)"(\s*)$')
_PACKAGE = re.compile(r'package\s*=\s*"([^"]+)"')
_DEP_HEADER = re.compile(r"^\[(dev-dependencies|build-dependencies|dependencies)\]$")


def roles_from(dest: Path) -> dict[str, tuple[str, str]]:
    """Map each rendered crate directory to `(package role, rust lib name)`.

    `api-types` becomes the `types` role with lib name `api_types`. Every
    other directory keeps its name as the role. The lib name is `[lib] name`
    when the manifest already has one, otherwise hyphens become underscores.
    """
    crates = dest / "crates"
    found: dict[str, tuple[str, str]] = {}
    if not crates.is_dir():
        return found
    for path in sorted(crates.iterdir()):
        manifest = path / "Cargo.toml"
        if not path.is_dir() or not manifest.is_file():
            continue
        directory = path.name
        if directory == "api-types":
            found[directory] = ("types", "api_types")
            continue
        found[directory] = (directory, _lib_name(manifest, directory))
    return found


def _lib_name(manifest: Path, directory: str) -> str:
    text = manifest.read_text(encoding="utf-8")
    in_lib = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped == "[lib]":
            in_lib = True
            continue
        if in_lib and stripped.startswith("[") and stripped.endswith("]"):
            break
        if in_lib:
            matched = _NAME.match(line)
            if matched:
                return matched.group(2)
    return directory.replace("-", "_")


def mapping(project: str, dest: Path) -> dict[str, str]:
    return {old: f"{project}-{role}" for old, (role, _lib) in roles_from(dest).items()}


def rewrite(
    text: str, project: str, crate_dir: Path, roles: dict[str, tuple[str, str]]
) -> str:
    """Return `text` with this crate's package name and dependency packages prefixed."""
    names = {old: f"{project}-{role}" for old, (role, _lib) in roles.items()}
    lines = text.splitlines()
    section = ""
    renamed_from: str | None = None
    out: list[str] = []
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
            out.append(line)
            continue
        if section == "[package]":
            matched = _NAME.match(line)
            if matched and matched.group(2) in names:
                renamed_from = matched.group(2)
                out.append(
                    f'{matched.group(1)}"{names[renamed_from]}"{matched.group(3)}'
                )
                continue
        if _DEP_HEADER.match(section) and "=" in line and not stripped.startswith("#"):
            out.append(_rewrite_dep(line, names))
            continue
        out.append(line)
    rendered = "\n".join(out)
    if text.endswith("\n"):
        rendered += "\n"
    if renamed_from is None:
        return rendered
    return _ensure_lib_name(rendered, roles[renamed_from][1], crate_dir)


def _rewrite_dep(line: str, names: dict[str, str]) -> str:
    key, rest = line.split("=", 1)
    dep_key = key.strip()
    body = rest.lstrip()
    indent = line[: len(line) - len(line.lstrip())]
    if not body.startswith("{"):
        return line

    def replace_package(match: re.Match[str]) -> str:
        old = match.group(1)
        if old not in names:
            return match.group(0)
        return f'package = "{names[old]}"'

    updated, count = _PACKAGE.subn(replace_package, body, count=1)
    if count == 0 and dep_key in names:
        updated = body.replace("{", '{ package = "%s",' % names[dep_key], 1)
    if updated == body:
        return line
    # Keep a single space around `=`.
    return f"{indent}{dep_key} = {updated.lstrip()}"


def _ensure_lib_name(text: str, lib_name: str, crate_dir: Path) -> str:
    if "[lib]" in text or not (crate_dir / "src" / "lib.rs").is_file():
        return text
    lines = text.splitlines()
    insert_at = 0
    in_package = False
    for index, line in enumerate(lines):
        stripped = line.strip()
        if stripped == "[package]":
            in_package = True
            continue
        if in_package and stripped.startswith("[") and stripped.endswith("]"):
            insert_at = index
            break
    else:
        insert_at = len(lines)
    block = ["[lib]", f'name = "{lib_name}"', ""]
    lines[insert_at:insert_at] = block
    rendered = "\n".join(lines)
    if text.endswith("\n"):
        rendered += "\n"
    return rendered


def prefix_tree(project: str, dest: Path) -> None:
    roles = roles_from(dest)
    for path in sorted(dest.rglob("Cargo.toml")):
        if "target" in path.parts:
            continue
        original = path.read_text(encoding="utf-8")
        updated = rewrite(original, project, path.parent, roles)
        if updated != original:
            path.write_text(updated, encoding="utf-8")


def main(argv: list[str]) -> None:
    if len(argv) != 4:
        print("usage: prefix_packages.py PROJECT DEST DB", file=sys.stderr)
        raise SystemExit(2)
    project, dest, db = argv[1], Path(argv[2]), argv[3]
    if not project or not dest.is_dir():
        print("prefix_packages: project and destination are required", file=sys.stderr)
        raise SystemExit(1)
    _ = db
    prefix_tree(project, dest)


if __name__ == "__main__":
    main(sys.argv)
