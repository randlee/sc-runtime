"""Reject tool Rust packages/imports in every supported production graph.

The boundary companion resolves package identities, not dependency aliases.
Dev-only dependency/import fixtures are accepted; external transitive edges
are checked by Cargo's normal/build trees rather than workspace-only lint.
"""

import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tests.integration.generation.owned_process import run as run_owned

RELEASE = (
    "sc-storage",
    "sc-config",
    "sc-transport",
    "sc-command",
    "sc-runtime",
    "sc-runtime-db-sqlx",
    "sc-invoke",
)
FEATURES = {
    "sc-storage": (None, "sync", "async,sync"),
    "sc-config": (None,),
    "sc-transport": (None, "server"),
    "sc-command": (None, "server"),
    "sc-runtime": (None,),
    "sc-runtime-db-sqlx": (None, "postgres", "mysql", "postgres,mysql"),
    "sc-invoke": (None,),
}


def tool_package(name):
    return name in {
        "sc-compose",
        "agent-team-mail",
        "agent-team-mail-core",
    } or name.startswith(("sc-compose-", "atm-"))


def production_dependencies(manifest, workspace):
    tables = [manifest]
    tables.extend(manifest.get("target", {}).values())
    for table in tables:
        for kind in ("dependencies", "build-dependencies"):
            for alias, spec in table.get(kind, {}).items():
                if isinstance(spec, dict) and spec.get("workspace"):
                    spec = workspace.get(alias, spec)
                yield spec.get("package", alias) if isinstance(spec, dict) else alias


def cfg_possibilities_without_test(expression):
    """Conservatively evaluate cfg with test=false and other predicates unknown."""
    expression = expression.strip()
    if expression == "test":
        return False, True
    call = re.fullmatch(r"(all|any|not)\s*\((.*)\)", expression, re.S)
    if not call:
        return True, True
    pieces, start, depth = [], 0, 0
    args = call[2]
    for index, char in enumerate(args):
        depth += (char == "(") - (char == ")")
        if char == "," and depth == 0:
            pieces.append(args[start:index])
            start = index + 1
    if args[start:].strip():
        pieces.append(args[start:])
    values = [cfg_possibilities_without_test(piece) for piece in pieces]
    if call[1] == "not":
        return (values[0][1], values[0][0]) if len(values) == 1 else (True, True)
    if call[1] == "all":
        return all(value[0] for value in values), any(value[1] for value in values)
    return any(value[0] for value in values), all(value[1] for value in values)


def rust_code_mask(source):
    """Mask comments and string literals while preserving source offsets."""
    return re.sub(
        r'r(\#*)".*?"\1|"(?:\\.|[^"\\])*"|/\*.*?\*/|//[^\n]*',
        lambda match: " " * len(match[0]),
        source,
        flags=re.S,
    )


def skip_rust_ws_comments(source, index):
    while index < len(source):
        if source[index].isspace():
            index += 1
        elif source.startswith("//", index):
            end = source.find("\n", index)
            index = len(source) if end == -1 else end + 1
        elif source.startswith("/*", index):
            end = source.find("*/", index + 2)
            index = len(source) if end == -1 else end + 2
        else:
            break
    return index


def rust_attribute_end(source, index):
    if not (source.startswith("#[", index) or source.startswith("#![", index)):
        return None
    cursor = source.find("[", index)
    depth = 0
    while cursor < len(source):
        char = source[cursor]
        if char == '"':
            cursor += 1
            while cursor < len(source) and source[cursor] != '"':
                cursor += 2 if source[cursor] == "\\" else 1
            cursor = min(cursor + 1, len(source))
            continue
        if char == "[":
            depth += 1
        elif char == "]":
            depth -= 1
            if depth == 0:
                return cursor + 1
        cursor += 1
    return None


def cfg_attribute_at(source, index, name):
    match = re.match(r"#\s*\[\s*" + re.escape(name) + r"\s*\(", source[index:])
    if match is None:
        return None
    start = index + match.end()
    cursor = start
    depth = 1
    quoted = False
    while cursor < len(source) and depth:
        char = source[cursor]
        if char == '"' and (cursor == 0 or source[cursor - 1] != "\\"):
            quoted = not quoted
        elif not quoted:
            depth += (char == "(") - (char == ")")
        cursor += 1
    if depth:
        return None
    end = rust_attribute_end(source, index)
    if end is None:
        return None
    return source[start : cursor - 1], end


def split_cfg_args(expression):
    pieces = []
    start = 0
    depth = 0
    quoted = False
    for index, char in enumerate(expression):
        if char == '"' and (index == 0 or expression[index - 1] != "\\"):
            quoted = not quoted
        elif not quoted:
            depth += (char == "(") - (char == ")")
            if char == "," and depth == 0:
                pieces.append(expression[start:index].strip())
                start = index + 1
    pieces.append(expression[start:].strip())
    return [piece for piece in pieces if piece]


def cfg_requires_test_at(source, index):
    parsed = cfg_attribute_at(source, index, "cfg")
    return parsed is not None and not cfg_possibilities_without_test(parsed[0])[0]


def test_module_includes(source):
    code = rust_code_mask(source)
    names = []
    for match in re.finditer(r"#\s*\[\s*cfg\s*\(", code):
        parsed = cfg_attribute_at(code, match.start(), "cfg")
        if parsed is None or cfg_possibilities_without_test(parsed[0])[0]:
            continue
        cursor = skip_rust_ws_comments(code, parsed[1])
        while (end := rust_attribute_end(code, cursor)) is not None:
            cursor = skip_rust_ws_comments(code, end)
        module = re.match(
            r"(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\b",
            code[cursor:],
        )
        if module is None:
            continue
        cursor = skip_rust_ws_comments(code, cursor + module.end())
        if cursor < len(code) and code[cursor] == ";":
            names.append(module.group(1))
    return names


def module_includes(source):
    return re.findall(r"\bmod\s+([A-Za-z_]\w*)\s*;", rust_code_mask(source))


def module_file(owner, name):
    directory = (
        owner.parent
        if owner.name in {"lib.rs", "main.rs", "mod.rs"}
        else owner.with_suffix("")
    )
    for candidate in (directory / f"{name}.rs", directory / name / "mod.rs"):
        if candidate.is_file():
            return candidate.resolve()
    return None


def exempt_test_module_files(files):
    exempt = set()
    queue = []
    for path in files:
        for name in test_module_includes(path.read_text(encoding="utf-8")):
            child = module_file(path, name)
            if child is not None and child not in exempt:
                exempt.add(child)
                queue.append(child)
    while queue:
        parent = queue.pop()
        if parent.is_file():
            for name in module_includes(parent.read_text(encoding="utf-8")):
                child = module_file(parent, name)
                if child is not None and child not in exempt:
                    exempt.add(child)
                    queue.append(child)
    return exempt


def rust_production(source):
    # Remove lexical comments/string literals before recognizing paths. Preserve
    # delimiters elsewhere so test-only modules can be excluded by balanced braces.
    source = rust_code_mask(source)
    marker = re.compile(r"#\s*\[\s*cfg\s*\(")
    offset = 0
    while match := marker.search(source, offset):
        start, end, depth = match.start(), match.end(), 1
        while end < len(source) and depth:
            depth += (source[end] == "(") - (source[end] == ")")
            end += 1
        expression = source[match.end() : end - 1]
        close = re.match(r"\s*\]", source[end:])
        if close is None:
            offset = end
            continue
        end += close.end()
        if cfg_possibilities_without_test(expression)[0]:
            offset = end
            continue
        rest = source[end:]
        item = re.search(r"[;{]", rest)
        if item is None:
            source = source[:start]
            break
        end += item.end()
        if item[0] == "{":
            depth = 1
            while end < len(source) and depth:
                depth += (source[end] == "{") - (source[end] == "}")
                end += 1
        source = source[:start] + " " * (end - start) + source[end:]
        offset = end
    return source


def source_violations(source):
    code = rust_production(source)
    names = re.findall(r"\b([A-Za-z_]\w*)\s*::|\bextern\s+crate\s+([A-Za-z_]\w*)", code)
    return sorted(
        {
            name
            for pair in names
            for name in pair
            if name and (tool_package(name.replace("_", "-")) or name == "atm_core")
        }
    )


def production_path_targets(source, production, parent, candidates):
    """Collect possible #[path] targets; unknown targets cannot be exempted."""
    targets = set()
    index = 0
    while index < len(production):
        start = production.find("#", index)
        if start < 0:
            break
        end = rust_attribute_end(production, start)
        if end is None:
            index = start + 1
            continue
        masked = production[start:end]
        path = re.search(r"\bpath\s*=", masked)
        if path:
            # cfg_attr(test, ...) cannot introduce a production path.
            conditional = cfg_attribute_at(masked, 0, "cfg_attr")
            if (
                conditional
                and not cfg_possibilities_without_test(
                    split_cfg_args(conditional[0])[0]
                )[0]
            ):
                index = end
                continue
            following = skip_rust_ws_comments(source, end)
            if cfg_requires_test_at(source, following):
                index = end
                continue
            original = source[start + path.end() : end]
            literal = re.match(r'\s*"([^"\\]*)"', original)
            if literal is None:
                return set(candidates)
            relative = Path(literal[1])
            targets.add((parent.parent / relative).resolve())
            # Inline modules change the base directory. Match possible candidate
            # suffixes conservatively when the enclosing module is unknown.
            prefix = production[:start]
            if prefix.count("{") > prefix.count("}"):
                targets.update(
                    candidate
                    for candidate in candidates
                    if candidate.parts[-len(relative.parts) :] == relative.parts
                )
        index = end
    return targets


def find_test_only_module_files(files):
    """Keep only test-context modules with no production-reachable path."""
    exempt = exempt_test_module_files(files)
    queue = [path.resolve() for path in files if path.resolve() not in exempt]
    seen = set(queue)
    while queue:
        parent = queue.pop()
        source = parent.read_text()
        production = rust_production(source)
        for child in production_path_targets(source, production, parent, exempt):
            if child.is_file() and child not in seen:
                seen.add(child)
                queue.append(child)
        for name in module_includes(production):
            child = module_file(parent, name)
            if child is not None and child not in seen:
                seen.add(child)
                queue.append(child)
    return exempt - seen


def scan(root):
    workspace = (
        tomllib.loads((root / "Cargo.toml").read_text())
        .get("workspace", {})
        .get("dependencies", {})
    )
    violations = []
    for crate in RELEASE:
        folder = root / "crates" / crate
        manifest = tomllib.loads((folder / "Cargo.toml").read_text())
        for package in production_dependencies(manifest, workspace):
            if tool_package(package):
                violations.append(f"{crate}: production dependency {package}")
        files = list((folder / "src").rglob("*.rs"))
        exempt = find_test_only_module_files(files)
        for path in files:
            if path.resolve() in exempt:
                continue
            for name in source_violations(path.read_text()):
                violations.append(
                    f"{path.relative_to(root)}: production Rust tool reference {name}"
                )
    return violations


def tree_violations(text):
    return sorted(
        {
            line.split()[0]
            for line in text.splitlines()
            if line.split() and tool_package(line.split()[0])
        }
    )


def check_trees(root):
    violations = []
    for package, features in FEATURES.items():
        for feature in features:
            cmd = ["cargo"] + (
                ["+1.98.1"] if feature and "monty" in feature.split(",") else []
            )
            cmd += [
                "tree",
                "-p",
                package,
                "-e",
                "normal,build",
                "--prefix",
                "none",
                "--color",
                "never",
            ]
            if feature:
                cmd += ["--features", feature]
            try:
                result = run_owned(
                    cmd,
                    cwd=root,
                    capture_output=True,
                    text=True,
                    stdin=subprocess.DEVNULL,
                    timeout=120,
                )
            except (
                OSError,
                RuntimeError,
                TimeoutError,
                subprocess.SubprocessError,
            ) as error:
                violations.append(
                    f"{package}/{feature or 'default'} tree failed: {error}"
                )
                continue
            if result.returncode:
                violations.append(
                    f"{package}/{feature or 'default'} tree failed: {result.stderr.strip()}"
                )
            violations.extend(
                f"{package}/{feature or 'default'} links {name}"
                for name in tree_violations(result.stdout)
            )
    return violations


class ProductionToolBoundaryTests(unittest.TestCase):
    def test_production_manifest_package_identities(self):
        for kind in ("dependencies", "build-dependencies"):
            for name in (
                "sc-compose",
                "sc-compose-render",
                "agent-team-mail",
                "agent-team-mail-core",
                "atm-client",
            ):
                manifest = {
                    kind: {
                        "innocent_alias": {
                            "package": name,
                            "version": "1",
                            "optional": True,
                        }
                    }
                }
                self.assertTrue(
                    any(tool_package(p) for p in production_dependencies(manifest, {}))
                )
        target = {
            "target": {
                "cfg(unix)": {
                    "build-dependencies": {"alias": {"package": "atm-client"}}
                }
            }
        }
        self.assertIn("atm-client", list(production_dependencies(target, {})))
        inherited = {"dependencies": {"alias": {"workspace": True}}}
        self.assertIn(
            "sc-compose",
            list(
                production_dependencies(inherited, {"alias": {"package": "sc-compose"}})
            ),
        )

    def test_dev_only_manifest_and_imports_are_accepted(self):
        manifest = {"dev-dependencies": {"alias": {"package": "agent-team-mail-core"}}}
        self.assertEqual(list(production_dependencies(manifest, {})), [])
        self.assertEqual(
            source_violations(
                "#[cfg(test)] mod tests { use atm_core::X; fn nested() { sc_compose::run(); } }\npub fn x() {}"
            ),
            [],
        )
        self.assertEqual(
            source_violations("#[cfg(test)] use atm_core::X;\npub fn x() {}"), []
        )
        self.assertEqual(
            source_violations('let program = "sc-compose"; // use atm_core::X;\n'), []
        )

    def test_nested_cfg_test_only_allowance_does_not_allow_production_branches(self):
        for cfg in (
            "all(test, unix)",
            "any(all(test, unix), all(test, windows))",
            "not(not(test))",
        ):
            self.assertEqual(
                source_violations(f"#[cfg({cfg})] mod tests {{ use atm_core::X; }}"),
                [],
                cfg,
            )
        for cfg in ("not(test)", "any(test, unix)", "all(unix, not(test))"):
            self.assertEqual(
                source_violations(f"#[cfg({cfg})] use atm_core::X;"), ["atm_core"], cfg
            )

    def test_production_rust_imports_and_fully_qualified_paths_rejected(self):
        for source in (
            "use atm_core::X;",
            "extern crate atm_core;",
            "fn x() { sc_compose::run(); }",
            "use agent_team_mail_core::X;",
        ):
            self.assertTrue(source_violations(source), source)

    def test_transitive_tree_checks_package_names(self):
        self.assertEqual(
            tree_violations(
                "sc-runtime v0.1.1\ninnocent v1.0\nagent-team-mail-core v1.0\n"
            ),
            ["agent-team-mail-core"],
        )
        self.assertEqual(tree_violations("hook-consumer v0.1.1\nmonty v1.6.0\n"), [])

    def test_real_fixture_manifests_reject_production_and_allow_dev_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/*"]\n')
            for name in RELEASE:
                crate = root / "crates" / name
                (crate / "src").mkdir(parents=True)
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname = "{name}"\nversion = "0.1.1"\n'
                )
                (crate / "src/lib.rs").write_text("pub fn ok() {}\n")
            manifest = root / "crates/sc-config/Cargo.toml"
            base = manifest.read_text()
            manifest.write_text(
                base
                + '[dependencies]\ninnocent = { package = "sc-compose-render", version = "1", optional = true }\n'
            )
            self.assertTrue(any("sc-compose-render" in error for error in scan(root)))
            manifest.write_text(
                base
                + '[build-dependencies]\ninnocent = { package = "agent-team-mail-core", version = "1" }\n'
            )
            self.assertTrue(
                any("agent-team-mail-core" in error for error in scan(root))
            )
            manifest.write_text(
                base
                + '[dev-dependencies]\ninnocent = { package = "agent-team-mail-core", version = "1" }\n'
            )
            source = root / "crates/sc-config/src/lib.rs"
            source.write_text(
                "#[cfg(test)] mod tests { use atm_core::X; }\npub fn ok() {}\n"
            )
            self.assertEqual(scan(root), [])
            source.write_text("use atm_core::X;\n")
            self.assertTrue(
                any(
                    "production Rust tool reference atm_core" in error
                    for error in scan(root)
                )
            )

    def test_adapter_real_graph_rejects_transitive_tools_but_allows_dev_only(self):
        with tempfile.TemporaryDirectory(prefix="adapter-tool-guard-") as tmp:
            root = Path(tmp)
            (root / "Cargo.toml").write_text(
                '[workspace]\nmembers=["crates/sc-runtime-db-sqlx", "bridge", "forbidden"]\nresolver="2"\n'
            )
            for path, name in (
                ("crates/sc-runtime-db-sqlx", "sc-runtime-db-sqlx"),
                ("bridge", "bridge"),
                ("forbidden", "sc-compose-render"),
            ):
                crate = root / path
                (crate / "src").mkdir(parents=True)
                (crate / "src/lib.rs").write_text("pub fn marker() {}\n")
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname="{name}"\nversion="0.0.0"\nedition="2021"\n'
                )
            bridge = root / "bridge/Cargo.toml"
            bridge.write_text(
                bridge.read_text()
                + '[dependencies]\ninnocent={package="sc-compose-render", path="../forbidden"}\n'
            )
            manifest = root / "crates/sc-runtime-db-sqlx/Cargo.toml"
            base = manifest.read_text()
            feature_table = "[features]\ndefault=[]\npostgres=[]\n"
            manifest.write_text(
                base + feature_table + 'mysql=["dep:bridge"]\n'
                '[dependencies]\nbridge={path="../../bridge", optional=true}\n'
            )
            profiles = {"sc-runtime-db-sqlx": FEATURES["sc-runtime-db-sqlx"]}
            with mock.patch.dict(FEATURES, profiles, clear=True):
                errors = check_trees(root)
                self.assertTrue(
                    any("/mysql links sc-compose-render" in error for error in errors),
                    errors,
                )
                self.assertFalse(
                    any(
                        "/default " in error or "/postgres " in error
                        for error in errors
                    ),
                    errors,
                )
                self.assertTrue(
                    any(
                        "/postgres,mysql links sc-compose-render" in error
                        for error in errors
                    ),
                    errors,
                )
                manifest.write_text(
                    base + feature_table + "mysql=[]\n"
                    '[dev-dependencies]\nbridge={path="../../bridge"}\n'
                )
                self.assertEqual(check_trees(root), [])

    def test_adapter_scan_rejects_aliased_normal_edges_and_allows_test_only(self):
        with tempfile.TemporaryDirectory(prefix="adapter-source-guard-") as tmp:
            root = Path(tmp)
            (root / "Cargo.toml").write_text('[workspace]\nmembers=["crates/*"]\n')
            for name in sorted(set(RELEASE) | {"sc-runtime-db-sqlx"}):
                crate = root / "crates" / name
                (crate / "src").mkdir(parents=True)
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname="{name}"\nversion="0.0.0"\n'
                )
                (crate / "src/lib.rs").write_text("pub fn marker() {}\n")
            adapter = root / "crates/sc-runtime-db-sqlx"
            manifest = adapter / "Cargo.toml"
            base = manifest.read_text()
            for kind in ("dependencies", "build-dependencies"):
                manifest.write_text(
                    base + f"[{kind}]\n"
                    'innocent={package="agent-team-mail-core", version="1"}\n'
                )
                self.assertTrue(
                    any(
                        "sc-runtime-db-sqlx: production dependency" in error
                        for error in scan(root)
                    )
                )
            manifest.write_text(
                base + "[dev-dependencies]\n"
                'innocent={package="agent-team-mail-core", version="1"}\n'
            )
            (adapter / "src/lib.rs").write_text(
                "#[cfg(test)] mod test { use atm_core::X; }\n"
            )
            self.assertEqual(scan(root), [])

    def test_out_of_line_test_module_and_production_reachability(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "Cargo.toml").write_text(
                '[workspace]\nmembers=["crates/*"]\nexclude=["tool/atm-core"]\n'
            )
            for name in RELEASE:
                crate = root / "crates" / name
                (crate / "src").mkdir(parents=True)
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname="{name}"\nversion="0.1.1"\n'
                )
                (crate / "src/lib.rs").write_text("pub fn ok() {}\n")
            crate = root / "crates/sc-config"
            with (crate / "Cargo.toml").open("a") as manifest:
                manifest.write(
                    '[dev-dependencies]\natm_core = {package="agent-team-mail-core", path="../../tool/atm-core"}\n'
                )
            tool = root / "tool/atm-core"
            (tool / "src").mkdir(parents=True)
            (tool / "Cargo.toml").write_text(
                '[package]\nname="agent-team-mail-core"\nversion="1.0.0"\n[lib]\nname="atm_core"\n'
            )
            (tool / "src/lib.rs").write_text("pub struct X;\n")
            source = crate / "src/lib.rs"
            (crate / "src/test_support.rs").write_text(
                "use atm_core::X;\n#[test]\nfn test_only() { let _ = X; }\n"
            )
            source.write_text("#[cfg(test)]\nmod test_support;\npub fn ok() {}\n")
            self.assertEqual(scan(root), [])
            for declarations in (
                "mod test_support;",
                "#[cfg(test)] mod test_support;\nmod test_support;",
            ):
                source.write_text(declarations + "\n")
                self.assertTrue(
                    any(
                        "test_support.rs: production Rust tool reference atm_core"
                        in error
                        for error in scan(root)
                    )
                )
            test_decl = "#[cfg(test)] mod test_support;\n"
            (crate / "src/production.rs").write_text("pub fn production() {}\n")
            for declaration in (
                '#[path="test_support.rs"] mod production_support;',
                '#[cfg_attr(unix, path="test_support.rs")] mod production_support;',
                'mod nested { #[path="test_support.rs"] mod production_support; }',
                '#[path=concat!("test", "_support.rs")] mod production_support;',
            ):
                source.write_text(test_decl + declaration + "\n")
                self.assertTrue(
                    any(
                        "test_support.rs: production Rust tool reference atm_core"
                        in error
                        for error in scan(root)
                    ),
                    declaration,
                )
            for declaration in (
                '#[path="production.rs"] mod production;',
                '#[cfg_attr(unix, path="production.rs")] mod production;',
                '#[cfg_attr(test, path="test_support.rs")] mod production;',
                '#[cfg_attr(all(test, unix), path="test_support.rs")] mod production;',
                '#[path="test_support.rs"] #[cfg(test)] mod other_test;',
            ):
                source.write_text(test_decl + declaration + "\n")
                self.assertEqual(scan(root), [], declaration)

    def test_actual_release_crates(self):
        self.assertEqual(scan(ROOT), [])


if __name__ == "__main__":
    if "--check" in sys.argv:
        parser = argparse.ArgumentParser()
        parser.add_argument("--check", action="store_true")
        parser.add_argument("--tree", action="store_true")
        args = parser.parse_args()
        errors = scan(ROOT) + (check_trees(ROOT) if args.tree else [])
        if errors:
            print("\n".join(errors), file=sys.stderr)
            raise SystemExit(1)
        print(f"production tool boundary: PASS ({len(RELEASE)} production crates)")
    else:
        unittest.main()
