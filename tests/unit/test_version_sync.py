"""Release versions agree without compiling or contacting a registry."""

import importlib.util
import json
import re
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]


def mismatch(path, text, offset, actual, expected, fix):
    if actual == expected:
        return []
    line = text.count("\n", 0, offset) + 1
    return [f"{path}:{line}: version {actual!r}, expected {expected!r}; {fix}"]


def lock_errors(path, members, expected):
    text = path.read_text()
    errors = []
    for match in re.finditer(r"(?ms)^\[\[package\]\].*?(?=^\[\[package\]\]|\Z)", text):
        package = tomllib.loads(match[0])["package"][0]
        if package["name"] in members and "source" not in package:
            version = re.search(r'(?m)^version = "([^"]+)"', match[0])
            errors += mismatch(
                path,
                text,
                match.start() + version.start(),
                package["version"],
                expected,
                f"run cargo update -p {package['name']} --offline --manifest-path {path.with_name('Cargo.toml')}",
            )
    return errors


class VersionSyncTests(unittest.TestCase):
    def test_release_versions_match_workspace(self):
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
        expected = workspace["package"]["version"]
        manifests = {
            path
            for pattern in workspace["members"]
            for path in ROOT.glob(f"{pattern}/Cargo.toml")
            if not any(
                path.parent.match(excluded) for excluded in workspace.get("exclude", [])
            )
        }
        members = {
            tomllib.loads(path.read_text())["package"]["name"] for path in manifests
        }
        tracked = (
            subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT)
            .decode()
            .split("\0")
        )
        covered = set()
        errors = []

        def check(path, actual, marker):
            covered.add(path)
            text = path.read_text()
            errors.extend(
                mismatch(
                    path,
                    text,
                    text.index(marker),
                    actual,
                    expected,
                    f"set this version to {expected} from workspace Cargo.toml",
                )
            )

        for path in manifests:
            value = tomllib.loads(path.read_text())["package"]["version"]
            actual = expected if value == {"workspace": True} else value
            check(path, actual, "version")
        for name in tracked:
            if name.endswith("Cargo.lock"):
                path = ROOT / name
                covered.add(path)
                errors.extend(lock_errors(path, members, expected))
        for path in (
            ROOT / "Cargo.toml",
            ROOT / "template/Cargo.toml",
            ROOT / "template/workspace.template.toml",
        ):
            covered.add(path)
            for match in re.finditer(
                r'(?m)^([\w-]+)\s*=\s*("[^"\n]+"|\{[^\n]+\})', path.read_text()
            ):
                key = match[1]
                value = tomllib.loads(match[0])[key]
                package = value.get("package", key) if isinstance(value, dict) else key
                if package in members:
                    actual = value.get("version") if isinstance(value, dict) else value
                    check(path, actual, match[0])
        for relative in (
            "packages/sc-runtime-ui/package.json",
            "packages/sc-runtime-ui/package-lock.json",
        ):
            path = ROOT / relative
            package = json.loads(path.read_text())
            check(path, package["version"], '"version"')
            if "packages" in package:
                check(path, package["packages"][""]["version"], '"version"')
        path = ROOT / "template/ui/package.json"
        pin = re.search(
            r'"@synaptic-canvas/runtime-ui"\s*:\s*"([^"]+)"', path.read_text()
        )
        self.assertIsNotNone(pin, f"{path}:1: missing scoped UI dependency")
        covered.add(path)
        self.assertEqual(
            pin[1],
            f"https://github.com/randlee/sc-runtime/releases/download/v{expected}/"
            f"synaptic-canvas-runtime-ui-{expected}.tgz",
            f"{path}: UI release asset must match workspace version {expected}",
        )
        release = tomllib.loads((ROOT / "release/publish-artifacts.toml").read_text())
        for entry in release["python_packages"]:
            path = ROOT / entry["manifest"]
            project = tomllib.loads(path.read_text())["project"]
            actual = project.get(
                "version", expected if "version" in project.get("dynamic", []) else None
            )
            check(path, actual, "[project]")
        # Observe the bump script's actual writes without modifying the checkout.
        spec = importlib.util.spec_from_file_location(
            "version_bump", ROOT / "scripts/prerelease_tag.py"
        )
        bump = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(bump)
        writes = []
        with (
            patch.object(
                Path,
                "write_text",
                autospec=True,
                side_effect=lambda path, *a, **k: writes.append(path),
            ),
            patch.object(
                Path,
                "write_bytes",
                autospec=True,
                side_effect=lambda path, *a, **k: writes.append(path),
            ),
        ):
            writes.extend(bump.bump_files(expected, expected))
        for path in writes:
            self.assertIn(
                path,
                covered,
                f"{path}:1: bump writes an unchecked version; extend this version-sync test",
            )
        self.assertFalse(errors, "\n".join(errors))

    def test_stale_lock_reports_file_line_and_fix(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "Cargo.lock"
            path.write_text('[[package]]\nname = "sc-runtime"\nversion = "0.7.0"\n')
            self.assertEqual(
                lock_errors(path, {"sc-runtime"}, "0.7.1"),
                [
                    f"{path}:3: version '0.7.0', expected '0.7.1'; run cargo update -p sc-runtime --offline --manifest-path {path.with_name('Cargo.toml')}"
                ],
            )


if __name__ == "__main__":
    unittest.main()
