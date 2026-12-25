#!/usr/bin/env python3
"""Prefix generated package names with the project name.

The template workspace keeps role names (`store-sqlite`, `api-types`, …) so
raw checkout tests and doctests compile against those short library names. This hook runs after Liquid, inside the generated
project. Packages become `<project>-<role>` and libraries become
`<project>_<role>` with hyphens replaced by underscores. Dependency keys
stay the role, so imports of other workspace crates keep their short names.
The hook also prefixes own-library doctest imports and adds own-library aliases
to integration-test roots after rendering, leaving checkout sources valid Rust.
"""

from __future__ import annotations

import re
import shutil
import sys
from pathlib import Path

_NAME = re.compile(r'^(\s*name\s*=\s*)"([^"]+)"(\s*)$')
_PACKAGE = re.compile(r'package\s*=\s*"([^"]+)"')
_DEP_HEADER = re.compile(
    r"^\[(workspace\.)?(dev-dependencies|build-dependencies|dependencies)\]$"
)


def roles_from(dest: Path) -> dict[str, tuple[str, str]]:
    """Map each rendered crate directory to `(package role, rust lib name)`.

    Package roles follow directory names, except adaptor sidecars which
    collapse to `store-adaptor`. Library roles replace hyphens with underscores.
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
            found[directory] = (directory, "api_types")
            continue
        if directory.startswith("store-adaptor-"):
            found[directory] = ("store-adaptor", "store_adaptor")
            continue
        found[directory] = (directory, directory.replace("-", "_"))
    return found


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
            if matched and matched.group(2) == names.get(crate_dir.name):
                renamed_from = crate_dir.name
        if _DEP_HEADER.match(section) and "=" in line and not stripped.startswith("#"):
            out.append(_rewrite_dep(line, names))
            continue
        out.append(line)
    rendered = "\n".join(out)
    if text.endswith("\n"):
        rendered += "\n"
    if renamed_from is None:
        return rendered
    lib_name = f"{project}_{roles[renamed_from][0]}".replace("-", "_")
    return _ensure_lib_name(rendered, lib_name, crate_dir)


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
    if not (crate_dir / "src" / "lib.rs").is_file():
        return text
    lines = text.splitlines()
    if "[lib]" in lines:
        start = lines.index("[lib]") + 1
        for index in range(start, len(lines)):
            if lines[index].strip().startswith("["):
                break
            if _NAME.match(lines[index]):
                lines[index] = f'name = "{lib_name}"'
                return "\n".join(lines) + ("\n" if text.endswith("\n") else "")
        lines.insert(start, f'name = "{lib_name}"')
        return "\n".join(lines) + ("\n" if text.endswith("\n") else "")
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


def _prefix_sources(
    project: str, dest: Path, roles: dict[str, tuple[str, str]]
) -> None:
    for directory, (role, lib) in roles.items():
        crate = dest / "crates" / directory
        own_path = re.compile(r"(?<![\w:])" + re.escape(lib) + r"::")
        prefixed = f"{project}_{role}".replace("-", "_")
        for path in crate.rglob("*.rs"):
            original = path.read_text(encoding="utf-8")
            text = original.replace("widgets.db", f"{project}.db")
            text = "".join(
                own_path.sub(prefixed + "::", line)
                if line.lstrip().startswith(("///", "//!"))
                else line
                for line in text.splitlines(keepends=True)
            )
            # Shared test modules retain dependency aliases when other crates include them.
            # An alias in the integration-test root also reaches its child modules.
            if path.parent == crate / "tests" and own_path.search(text):
                alias = f"extern crate {prefixed} as {lib};\n\n"
                if not text.startswith(alias):
                    text = alias + text
            if text != original:
                path.write_text(text, encoding="utf-8")


def prefix_tree(project: str, dest: Path) -> None:
    roles = roles_from(dest)
    for path in sorted(dest.rglob("Cargo.toml")):
        if "target" in path.parts:
            continue
        original = path.read_text(encoding="utf-8")
        updated = rewrite(original, project, path.parent, roles)
        if updated != original:
            path.write_text(updated, encoding="utf-8")
    _prefix_sources(project, dest, roles)


_LAYOUT_MANIFESTS = {
    "sqlite-postgres": "Cargo.sqlite-postgres.toml",
    "sqlite-mysql": "Cargo.sqlite-mysql.toml",
}

_RENDERED_LIB = """#[path = "../../schema/tests/common/membership_toml.rs"]
mod membership_toml;

include!("shared.rs");
include!("membership.rs");
include!("engine.rs");
include!("layout_tests.rs");
"""


def prepare_adaptor(dest: Path, db: str) -> None:
    """Install one `crates/store-adaptor` for a two-store layout.

    One-store and no-database layouts ignore that directory, so this returns
    without looking for it. A two-store layout replaces the checkout manifest
    with the engine manifest, writes `engine.rs` from the selected engine
    file, and deletes the other engine file. The rendered `lib.rs` is the
    same text for Postgres and MySQL.
    """
    manifest_name = _LAYOUT_MANIFESTS.get(db)
    if manifest_name is None:
        return
    crate = dest / "crates" / "store-adaptor"
    if not crate.is_dir():
        print("prefix_packages: missing crates/store-adaptor", file=sys.stderr)
        raise SystemExit(1)
    source = crate / manifest_name
    engine_src = crate / "src" / "engines" / f"{db}.rs"
    if not source.is_file() or not engine_src.is_file():
        print("prefix_packages: adaptor layout files are missing", file=sys.stderr)
        raise SystemExit(1)
    (crate / "Cargo.toml").write_text(
        source.read_text(encoding="utf-8"), encoding="utf-8"
    )
    for name in _LAYOUT_MANIFESTS.values():
        (crate / name).unlink(missing_ok=True)
    (crate / "src" / "engine.rs").write_text(
        engine_src.read_text(encoding="utf-8"),
        encoding="utf-8",
    )
    engines = crate / "src" / "engines"
    if engines.is_dir():
        shutil.rmtree(engines)
    (crate / "src" / "lib.rs").write_text(_RENDERED_LIB, encoding="utf-8")
    for sidecar in ("store-adaptor-sqlite-postgres", "store-adaptor-sqlite-mysql"):
        path = dest / "crates" / sidecar
        if path.exists():
            shutil.rmtree(path)


def main(argv: list[str]) -> None:
    if len(argv) != 4:
        print("usage: prefix_packages.py PROJECT DEST DB", file=sys.stderr)
        raise SystemExit(2)
    project, dest, db = argv[1], Path(argv[2]), argv[3]
    if not project or not dest.is_dir():
        print("prefix_packages: project and destination are required", file=sys.stderr)
        raise SystemExit(1)
    prepare_adaptor(dest, db)
    prefix_tree(project, dest)


if __name__ == "__main__":
    main(sys.argv)
