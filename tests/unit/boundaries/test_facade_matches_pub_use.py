"""Check source-declared crate-root facades, including feature-gated exports."""

import itertools
import json
from pathlib import Path
import re
import subprocess
import tomllib
import unittest

from tests.unit.generation.store_boundaries import _skip_token

ROOT = Path(__file__).resolve().parents[3]
# Preserve the transport test's explicit exclusions as well as set equality.
FORBIDDEN = {"sc-transport": {"ListenerIo", "ListenerAddr", "instance_root_from_base"}}
IDENTIFIER = re.compile(r"(?:r#)?[A-Za-z_][A-Za-z_0-9]*")


def tokens(source):
    result = []
    index = 0
    while index < len(source):
        if source[index].isspace():
            index += 1
            continue
        end = _skip_token(source, index, sql=False)
        if end is not None:
            if source.startswith("/*", index):
                if "/*" in source[index + 2 : end]:
                    raise ValueError(
                        "nested block comments require explicit parser support"
                    )
            elif not source.startswith("//", index):
                result.append(source[index:end])
            index = end
        elif match := IDENTIFIER.match(source, index):
            result.append(match.group())
            index = match.end()
        elif source.startswith("::", index):
            result.append("::")
            index += 2
        else:
            result.append(source[index])
            index += 1
    return result


def group(items, start):
    pairs = {"(": ")", "[": "]", "{": "}"}
    closing = pairs[items[start]]
    index = start + 1
    while index < len(items):
        if items[index] == closing:
            return items[start + 1 : index], index + 1
        if items[index] in pairs:
            _, index = group(items, index)
        else:
            index += 1
    raise ValueError(f"unclosed {items[start]} in crate root")


def split_arguments(items):
    parts, start, index = [], 0, 0
    while index < len(items):
        if items[index] in {"(", "[", "{"}:
            _, index = group(items, index)
        elif items[index] == ",":
            if index > start:
                parts.append(items[start:index])
            start = index = index + 1
        else:
            index += 1
    if start < len(items):
        parts.append(items[start:])
    return parts


def use_names(items, prefix=()):
    names = set()
    for part in split_arguments(items):
        if "*" in part:
            raise ValueError("wildcard pub use needs explicit facade export names")
        if "{" in part:
            opening = part.index("{")
            contents, end = group(part, opening)
            if end != len(part):
                raise ValueError("unexpected tokens after pub use group")
            path = prefix + tuple(name for name in part[:opening] if name != "::")
            names.update(use_names(contents, path))
        else:
            name = part[-1]
            if name == "self":
                if not prefix:
                    raise ValueError("pub use self has no named path")
                name = prefix[-1]
            if name != "_":
                if not IDENTIFIER.fullmatch(name):
                    raise ValueError(f"unsupported pub use binding: {part}")
                names.add(name.removeprefix("r#"))
    return names


def declarations(source):
    items = tokens(source)
    exports, attributes, crate_attributes = [], [], []
    index = 0
    while index < len(items):
        if items[index] == "#":
            inner = index + 1 < len(items) and items[index + 1] == "!"
            opening = index + (2 if inner else 1)
            if items[opening] != "[":
                raise ValueError("unsupported crate-root attribute")
            attribute, index = group(items, opening)
            if attribute[0] == "macro_export":
                raise ValueError(
                    "exported macros require explicit facade parser support"
                )
            (crate_attributes if inner else attributes).append(attribute)
            continue
        start = index
        # Consume one whole item: nested pub fields, methods and modules are
        # not crate-root exports. Only pub use keeps scanning past its braces.
        semicolon = items[start] in {"use", "const", "static", "type"}
        public = items[start] == "pub" and items[start + 1] != "("
        head = start + 1 if public else start
        semicolon = semicolon or items[head] in {"use", "static", "type"}
        semicolon = semicolon or (items[head] == "const" and items[head + 1] != "fn")
        while index < len(items):
            token = items[index]
            if token == ";":
                index += 1
                break
            if token in {"(", "[", "{"}:
                _, index = group(items, index)
                if token == "{" and not semicolon:
                    break
            else:
                index += 1
        statement = items[head:index]
        if statement and statement[-1] == ";":
            statement = statement[:-1]
        if public:
            if statement[0] == "use":
                names = use_names(statement[1:])
            else:
                cursor = 0
                while statement[cursor] in {"async", "unsafe", "extern", "const"}:
                    if statement[cursor] == "const" and statement[cursor + 1] != "fn":
                        break
                    cursor += 1
                    if statement[cursor].startswith('"'):
                        cursor += 1
                kind = statement[cursor]
                if kind not in {
                    "fn",
                    "mod",
                    "struct",
                    "enum",
                    "union",
                    "trait",
                    "type",
                    "const",
                    "static",
                }:
                    raise ValueError(f"unsupported public root item: {statement[:5]}")
                cursor += 1
                if statement[cursor] == "mut":
                    cursor += 1
                names = {statement[cursor].removeprefix("r#")}
            exports.append((names, crate_attributes + attributes))
        attributes = []
    return exports


def predicate(items, features, platform):
    if len(items) == 1:
        flags = {
            "test": False,
            "doc": False,
            "unix": platform != "windows",
            "windows": platform == "windows",
        }
        if items[0] not in flags:
            raise ValueError(f"unsupported cfg flag: {items[0]}")
        return flags[items[0]]
    if len(items) == 3 and items[1] == "=":
        value = json.loads(items[2])
        if items[0] == "feature":
            return value in features
        if items[0] == "target_os":
            if value not in {"linux", "macos", "windows"}:
                raise ValueError(f"unsupported target_os: {value}")
            return value == platform
        raise ValueError(f"unsupported cfg key: {items[0]}")
    if len(items) > 2 and items[1] == "(" and items[-1] == ")":
        values = [
            predicate(part, features, platform) for part in split_arguments(items[2:-1])
        ]
        if items[0] == "all":
            return all(values)
        if items[0] == "any":
            return any(values)
        if items[0] == "not" and len(values) == 1:
            return not values[0]
    raise ValueError(f"unsupported cfg predicate: {items}")


def visible(attributes, features, platform):
    pending = list(attributes)
    while pending:
        attribute = pending.pop()
        if attribute[0] == "cfg":
            if not predicate(attribute[2:-1], features, platform):
                return False
        elif attribute[0] == "cfg_attr":
            arguments = split_arguments(attribute[2:-1])
            if predicate(arguments[0], features, platform):
                pending.extend(arguments[1:])
        elif attribute[0] == "doc" and "hidden" in attribute[1:]:
            return False
    return True


def exported_names(source, features=None, platform="linux"):
    exports = declarations(source)
    if features is not None:
        return set().union(
            *(names for names, attrs in exports if visible(attrs, features, platform))
        )
    # Facade TOML has no feature field (REQ-RUN-0005 item5). Compare the
    # union over feature combinations, not just the default or all-features.
    gates = sorted(
        {
            json.loads(attr[i + 2])
            for _, attrs in exports
            for attr in attrs
            for i in range(len(attr) - 2)
            if attr[i : i + 2] == ["feature", "="]
        }
    )
    names = set()
    for choices in itertools.product((False, True), repeat=len(gates)):
        enabled = {name for name, choice in zip(gates, choices) if choice}
        for target in ("linux", "macos", "windows"):
            names.update(
                *(item for item, attrs in exports if visible(attrs, enabled, target))
            )
    return names


def facade_names(manifest):
    value = manifest["public"]["facade"]
    if not isinstance(value, str):
        raise ValueError("[public].facade must be a comma-separated string")
    names = [
        part.strip().rsplit("::", 1)[-1] for part in value.split(",") if part.strip()
    ]
    if len(names) != len(set(names)):
        raise ValueError("duplicate facade names")
    return set(names)


def check_facade(source, manifest):
    exports, facade = exported_names(source), facade_names(manifest)
    if exports != facade:
        raise AssertionError(
            f"facade mismatch: missing={sorted(exports - facade)}, extra={sorted(facade - exports)}"
        )
    roots = set(manifest.get("composition", {}).get("roots", []))
    if roots - exports:
        raise AssertionError(
            f"composition roots are not exported: {sorted(roots - exports)}"
        )
    forbidden = FORBIDDEN.get(manifest["owner_package"], set()) & facade
    if forbidden:
        raise AssertionError(f"forbidden facade exports: {sorted(forbidden)}")


class FacadeTests(unittest.TestCase):
    def test_every_boundary_facade_matches_crate_root(self):
        metadata = json.loads(
            subprocess.run(
                ["cargo", "metadata", "--no-deps", "--format-version", "1"],
                cwd=ROOT,
                check=True,
                stdout=subprocess.PIPE,
                text=True,
            ).stdout
        )
        published = {
            package["name"]
            for package in metadata["packages"]
            if package.get("publish") is not False
        }
        manifests = sorted(ROOT.glob("boundaries/*/*.toml"))
        checked = []
        for path in manifests:
            manifest = tomllib.loads(path.read_text(encoding="utf-8"))
            if "facade" not in manifest.get("public", {}):
                continue
            package = manifest["owner_package"]
            if package not in published:
                continue
            cargo_dir = ROOT / "crates" / package
            cargo = tomllib.loads(
                (cargo_dir / "Cargo.toml").read_text(encoding="utf-8")
            )
            source = cargo_dir / cargo.get("lib", {}).get("path", "src/lib.rs")
            with self.subTest(manifest=path.relative_to(ROOT)):
                check_facade(source.read_text(encoding="utf-8"), manifest)
            checked.append(package)
        self.assertTrue(checked, "no boundary facade manifests were discovered")


class ParserTests(unittest.TestCase):
    def manifest(self, *names, package="example", roots=()):
        return {
            "owner_package": package,
            "public": {"facade": ", ".join(names)},
            "composition": {"roots": list(roots)},
        }

    def test_extra_and_missing_names_fail(self):
        for facade in (self.manifest("Visible", "Extra"), self.manifest()):
            with (
                self.subTest(facade=facade),
                self.assertRaisesRegex(AssertionError, "facade mismatch"),
            ):
                check_facade("pub use values::Visible;", facade)

    def test_hidden_name_mismatch_fails_in_both_directions(self):
        hidden = "#[doc(hidden)] pub use inner::Hidden;"
        with self.assertRaisesRegex(AssertionError, "extra=.*Hidden"):
            check_facade(hidden, self.manifest("Hidden"))
        with self.assertRaisesRegex(AssertionError, "missing=.*Hidden"):
            check_facade(hidden.replace("#[doc(hidden)]", ""), self.manifest())

    def test_hidden_attribute_is_attached_not_a_preceding_window(self):
        source = "#[doc(hidden)] pub use inner::Hidden; pub use inner::Visible;"
        self.assertEqual(exported_names(source), {"Visible"})
        check_facade(source, self.manifest("Visible"))

    def test_multiline_nested_use_and_aliases(self):
        source = """pub use crate::{one::First, two::{Second as Renamed, Third}, one::{self}};
                    pub use rusqlite::types::Value as SqlValue;"""
        self.assertEqual(
            exported_names(source), {"First", "Renamed", "Third", "one", "SqlValue"}
        )

    def test_public_items_and_nested_private_scope(self):
        source = """pub struct Struct { pub field: u32 } pub enum Enum { A }
            pub trait Trait {} pub union Union { pub field: u32 }
            pub type Alias = u32; pub const LIMIT: usize = 1;
            pub static mut STATE: usize = 0; pub const fn build() {}
            pub async fn work() {} pub mod module { pub struct Nested; }
            mod private { pub struct NotRoot; } pub(crate) struct Internal;"""
        self.assertEqual(
            exported_names(source),
            {
                "Struct",
                "Enum",
                "Trait",
                "Union",
                "Alias",
                "LIMIT",
                "STATE",
                "build",
                "work",
                "module",
            },
        )

    def test_comments_strings_and_function_bodies_do_not_export(self):
        source = """// pub use fake::Comment;
            /* pub struct Comment; */
            const TEXT: &str = "pub use fake::String;";
            fn private() { let _ = r#"} pub struct Raw;"#; }
            /// doc(hidden) in a comment is not an attribute.
            pub use inner::Visible;"""
        self.assertEqual(exported_names(source), {"Visible"})

    def test_feature_gates_test_only_and_conditional_hidden(self):
        source = """pub use base::Always;
            #[cfg(feature = "server")] pub use server::Listener;
            #[cfg(not(feature = "server"))] pub use base::Fallback;
            #[cfg(all(feature = "server", not(feature = "extra")))] pub use server::Only;
            #[cfg(test)] pub use testing::Probe;
            #[cfg_attr(feature = "extra", doc(hidden))] pub use base::Conditional;"""
        self.assertEqual(
            exported_names(source, set()), {"Always", "Fallback", "Conditional"}
        )
        self.assertEqual(
            exported_names(source, {"server"}),
            {"Always", "Listener", "Only", "Conditional"},
        )
        self.assertEqual(
            exported_names(source, {"server", "extra"}), {"Always", "Listener"}
        )
        self.assertEqual(
            exported_names(source),
            {"Always", "Fallback", "Conditional", "Listener", "Only"},
        )

    def test_unsupported_syntax_fails_closed(self):
        for source in (
            "#[cfg(made_up)] pub use inner::Visible;",
            '#[cfg(target_os = "freebsd")] pub use inner::BsdOnly;',
            "/* outer /* nested */ */\npub use inner::Visible;",
            "#[macro_export] macro_rules! Exported { () => {} }",
            "pub use inner::*;",
        ):
            with self.subTest(source=source), self.assertRaises(ValueError):
                exported_names(source)

    def test_missing_root_and_transport_exclusions_fail(self):
        with self.assertRaisesRegex(AssertionError, "composition roots"):
            check_facade(
                "pub use x::Visible;", self.manifest("Visible", roots=("Missing",))
            )
        with self.assertRaisesRegex(AssertionError, "forbidden facade"):
            check_facade(
                "pub use x::ListenerAddr;",
                self.manifest("ListenerAddr", package="sc-transport"),
            )


if __name__ == "__main__":
    unittest.main()
