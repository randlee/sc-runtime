"""Frozen runtime package identities and executable generic projection proof."""

from __future__ import annotations
import argparse
import importlib.util
import io
import json
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

from tests.integration.generation.generate_owned import cargo_generate

ROOT = Path(__file__).resolve().parents[3]
FROZEN = {
    "rmcp": "3.9.0",
    "utoipa": "6.0.0",
    "utoipa-axum": "0.3.0",
    "schemars": "1.2.3",
}


def load_file(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


OWNED = load_file(
    "ecosystem_owned", ROOT / "tests/integration/generation/owned_process.py"
)


def run_cargo(command, **options):
    try:
        return OWNED.run(command, **options)
    except subprocess.TimeoutExpired as error:
        for stream, data in ((sys.stdout, error.stdout), (sys.stderr, error.stderr)):
            if data:
                stream.write(
                    data.decode(errors="replace") if isinstance(data, bytes) else data
                )
                stream.flush()
        raise


def verify_identities(metadata, roots, expected_versions=FROZEN):
    """Follow resolved normal edges from actual roots; reject a second package identity."""
    packages = {item["id"]: item for item in metadata["packages"]}
    nodes = {item["id"]: item for item in metadata["resolve"]["nodes"]}
    pending = []
    for root in roots:
        candidates = [
            pid for pid, package in packages.items() if package["name"] == root
        ]
        if len(candidates) != 1:
            raise ValueError(
                f"expected one actual root identity for {root}: {candidates}"
            )
        pending.extend(candidates)
    visited = set()
    while pending:
        current = pending.pop()
        if current in visited:
            continue
        visited.add(current)
        for edge in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in edge["dep_kinds"]):
                pending.append(edge["pkg"])
    identities = {}
    for name, expected in expected_versions.items():
        found = {
            (packages[pid]["name"], packages[pid]["version"], packages[pid]["source"])
            for pid in visited
            if packages[pid]["name"] == name
        }
        if len(found) != 1 or next(iter(found))[1] != expected:
            raise ValueError(
                f"{name}: expected exactly one {expected} normal identity, found {found}"
            )
        identities[name] = sorted(found)
    return identities


def metadata(root):
    process = run_cargo(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--all-features"],
        cwd=root,
        timeout=OWNED.FAILURE_GUARD,
        check=True,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
    )
    return json.loads(process.stdout)


def root_version():
    return tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"][
        "version"
    ]


class CargoGuardDiagnosticsTests(unittest.TestCase):
    def test_expiry_retains_captured_output_and_original_error(self):
        for stdout, stderr in (
            (b"partial metadata", b"waiting for cargo lock"),
            ("partial metadata", "waiting for cargo lock"),
        ):
            with self.subTest(stdout_type=type(stdout).__name__):
                error = subprocess.TimeoutExpired(
                    "cargo metadata", OWNED.FAILURE_GUARD, output=stdout, stderr=stderr
                )
                captured_out, captured_err = io.StringIO(), io.StringIO()
                with (
                    mock.patch.object(OWNED, "run", side_effect=error),
                    mock.patch.object(sys, "stdout", captured_out),
                    mock.patch.object(sys, "stderr", captured_err),
                ):
                    with self.assertRaises(subprocess.TimeoutExpired) as caught:
                        metadata(ROOT)
                self.assertIs(caught.exception, error)
                self.assertEqual(captured_out.getvalue(), "partial metadata")
                self.assertEqual(captured_err.getvalue(), "waiting for cargo lock")


class RuntimeIdentityTests(unittest.TestCase):
    def test_actual_locked_workspace_uses_frozen_identities(self):
        verify_identities(metadata(ROOT), ["sc-runtime"])

    def test_rusqlite_resolves_one_libsqlite3_sys_with_sqlx_0_9_sqlite(self):
        # The existing portable owner bounds Cargo lock/fetch waits and reaps
        # the complete process tree, including descendants holding output open.
        manifest = (
            ROOT / "crates/sc-runtime-db-sqlite/tests/fixtures/sqlx-resolve/Cargo.toml"
        )
        process = run_cargo(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--locked",
                "--manifest-path",
                str(manifest),
            ],
            cwd=ROOT,
            timeout=OWNED.FAILURE_GUARD,
            check=True,
            capture_output=True,
            text=True,
            stdin=subprocess.DEVNULL,
        )
        document = json.loads(process.stdout)
        expected = {}
        for name, family in (
            ("libsqlite3-sys", "0.40."),
            ("rusqlite", "0.43."),
            ("sqlx", "0.9."),
        ):
            versions = {
                package["version"]
                for package in document["packages"]
                if package["name"] == name
            }
            self.assertEqual(len(versions), 1, f"expected one {name}, found {versions}")
            version = next(iter(versions))
            self.assertTrue(
                version.startswith(family),
                f"{name}: expected {family}x, found {version}",
            )
            expected[name] = version
        # Retain the real version-family checks and additionally require those
        # exact identities to be unique and reachable through normal edges.
        verify_identities(document, ["sc-runtime-db-sqlite-sqlx-resolve"], expected)

    def test_second_reachable_identity_fails_even_in_same_major(self):
        document = {
            "packages": [
                {"id": "root", "name": "sc-runtime", "version": "0.2.0", "source": None}
            ],
            "resolve": {"nodes": [{"id": "root", "deps": []}]},
        }
        for name, version in FROZEN.items():
            document["packages"].append(
                {"id": name, "name": name, "version": version, "source": "registry+one"}
            )
            document["resolve"]["nodes"].append({"id": name, "deps": []})
            document["resolve"]["nodes"][0]["deps"].append(
                {"name": "alias_" + name, "pkg": name, "dep_kinds": [{"kind": None}]}
            )
        verify_identities(document, ["sc-runtime"])
        document["packages"].append(
            {
                "id": "second",
                "name": "rmcp",
                "version": "3.8.0",
                "source": "git+different",
            }
        )
        document["resolve"]["nodes"].append({"id": "second", "deps": []})
        edge = {"name": "hidden_alias", "pkg": "second", "dep_kinds": [{"kind": "dev"}]}
        document["resolve"]["nodes"][0]["deps"].append(edge)
        verify_identities(
            document, ["sc-runtime"]
        )  # Unrelated/dev-only identities cannot waive or invent normal conflicts.
        edge["dep_kinds"] = [{"kind": None}]
        with self.assertRaisesRegex(ValueError, "exactly one"):
            verify_identities(document, ["sc-runtime"])
        document["packages"][-1]["version"] = "3.9.0"
        with self.assertRaisesRegex(ValueError, "exactly one"):
            verify_identities(document, ["sc-runtime"])

    def test_invoke_monty_and_cron_inherit_workspace_version_and_publish(self):
        for name in ("sc-invoke", "monty-invoke", "sc-cron"):
            package = tomllib.loads(
                (ROOT / "crates" / name / "Cargo.toml").read_text()
            )["package"]
            self.assertEqual(package["version"], {"workspace": True}, name)
            self.assertNotIn("publish", package, name)

    def test_fresh_checkout_resolves_local_invoke_monty_and_cron(self):
        driver = load_file("local_checkout_driver", ROOT / "scripts/new_project.py")
        with tempfile.TemporaryDirectory(prefix="runtime-local-checkout-") as directory:
            base = Path(directory)
            values = base / "values.toml"
            values.write_text(
                '[values]\ndb="sqlite"\nmcp=true\ncron=true\nlicence="MIT"\nruntime_version="0.0.0"\n'
            )
            app = base / "app"
            cargo_generate(ROOT, app, "local-checkout-probe", values)
            driver.apply_checkout_patch(app, ROOT)
            # Resolve the fresh consumer once to create its own lock, then
            # require locked metadata to prove the actual package identities.
            run_cargo(
                ["cargo", "metadata", "--format-version", "1", "--all-features"],
                cwd=app,
                timeout=OWNED.FAILURE_GUARD,
                check=True,
                capture_output=True,
                text=True,
                stdin=subprocess.DEVNULL,
            )
            document = metadata(app)
            names = ("sc-invoke", "monty-invoke", "sc-cron")
            identities = verify_identities(
                document,
                ["local-checkout-probe-daemon"],
                {name: root_version() for name in names},
            )
            for name in names:
                self.assertIsNone(identities[name][0][2], name)
                package = next(
                    item for item in document["packages"] if item["name"] == name
                )
                self.assertEqual(
                    Path(package["manifest_path"]).resolve(),
                    (ROOT / "crates" / name / "Cargo.toml").resolve(),
                )

    def test_affected_versions_and_template_requirements_are_atomic(self):
        for name in [
            "sc-storage",
            "sc-runtime-db-sqlite",
            "sc-config",
            "sc-transport",
            "sc-command",
            "sc-runtime",
        ]:
            manifest = tomllib.loads(
                (ROOT / "crates" / name / "Cargo.toml").read_text()
            )
            version = manifest["package"]["version"]
            self.assertEqual(
                root_version() if isinstance(version, dict) else version, root_version()
            )
        for name in [
            "sc-config",
            "sc-transport",
            "sc-command",
            "sc-runtime",
            "sc-storage",
            "sc-runtime-db-sqlite",
        ]:
            for template in ["Cargo.toml", "workspace.template.toml"]:
                spec = tomllib.loads((ROOT / "template" / template).read_text())
                self.assertEqual(
                    spec["workspace"]["dependencies"][name]["version"], "0.0.0"
                )
        root = tomllib.loads((ROOT / "Cargo.toml").read_text())
        self.assertEqual(root["workspace"]["package"]["version"], root_version())

    def test_former_utoipa5_router_is_rejected_at_public_composition_seam(self):
        fixture = ROOT / "crates/sc-runtime/tests/fixtures/utoipa5-router/Cargo.toml"
        process = run_cargo(
            ["cargo", "check", "--manifest-path", str(fixture), "--locked"],
            cwd=ROOT,
            timeout=OWNED.FAILURE_GUARD,
            capture_output=True,
            text=True,
            stdin=subprocess.DEVNULL,
        )
        self.assertNotEqual(process.returncode, 0)
        diagnostic = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", process.stderr)
        self.assertIn("error[E0308]: mismatched types", diagnostic)
        self.assertIn("different versions of crate `utoipa_axum`", diagnostic)
        self.assertEqual(diagnostic.count("error[E"), 1, diagnostic)

    def test_sqlite_manifest_ranges_retain_compatible_native_family(self):
        store = tomllib.loads(
            (ROOT / "template/crates/store-sqlite/Cargo.toml").read_text()
        )
        self.assertNotIn("sqlx", store["dependencies"])
        self.assertTrue(store["dependencies"]["sc-runtime-db-sqlite"]["workspace"])
        self.assertTrue(store["dev-dependencies"]["rusqlite"].startswith("0.43"))
        native = tomllib.loads(
            (ROOT / "crates/sc-runtime-db-sqlite/Cargo.toml").read_text()
        )
        self.assertTrue(
            native["dependencies"]["rusqlite"]["version"].startswith("0.43")
        )


class GenericProjectionTests(unittest.TestCase):
    def test_real_generated_projections_use_canonical_double_and_schema(self):
        driver = load_file("ecosystem_new_project", ROOT / "scripts/new_project.py")
        with tempfile.TemporaryDirectory(prefix="runtime-projections-") as directory:
            base = Path(directory)
            values = base / "values.toml"
            values.write_text(
                '[values]\ndb="sqlite"\nmcp=true\ncron=true\nlicence="MIT"\nruntime_version="0.0.0"\n'
            )
            app = base / "app"
            cargo_generate(ROOT, app, "cron-projection-probe", values)
            driver.apply_checkout_patch(app, ROOT)
            cli = "cron-projection-probe-cli"
            forbidden = {
                "axum",
                "rmcp",
                "sqlx",
                "sc-runtime",
                "sc-cron",
                "rusqlite",
                "monty",
                "utoipa",
                "utoipa-axum",
                "schemars",
            }
            for options in ([], ["--no-default-features"]):
                tree = run_cargo(
                    [
                        "cargo",
                        "tree",
                        "-p",
                        cli,
                        *options,
                        "-e",
                        "normal",
                        "--prefix",
                        "none",
                    ],
                    cwd=app,
                    timeout=OWNED.FAILURE_GUARD,
                    check=True,
                    capture_output=True,
                    text=True,
                    stdin=subprocess.DEVNULL,
                )
                names = {
                    line.split()[0] for line in tree.stdout.splitlines() if line.split()
                }
                self.assertFalse(names & forbidden, tree.stdout)
            verify_identities(
                metadata(app), ["sc-runtime", "cron-projection-probe-daemon"]
            )
            mcp_test = run_cargo(
                ["cargo", "test", "-p", cli, "--test", "widget_mcp"],
                cwd=app,
                timeout=OWNED.FAILURE_GUARD,
                capture_output=True,
                text=True,
                stdin=subprocess.DEVNULL,
            )
            self.assertEqual(mcp_test.returncode, 0, mcp_test.stdout + mcp_test.stderr)
            self.assertIn("test result: ok.", mcp_test.stdout)

            cron_tests = run_cargo(
                [
                    "cargo",
                    "test",
                    "-p",
                    "cron-projection-probe-daemon",
                    "--lib",
                    "cron::tests",
                ],
                cwd=app,
                timeout=OWNED.FAILURE_GUARD,
                capture_output=True,
                text=True,
                stdin=subprocess.DEVNULL,
            )
            self.assertEqual(
                cron_tests.returncode, 0, cron_tests.stdout + cron_tests.stderr
            )
            self.assertIn(
                "default_generated_cron_runs_process_and_monty", cron_tests.stdout
            )
            self.assertIn(
                "app_env_filters_process_environment_in_isolated_child",
                cron_tests.stdout,
            )


if __name__ == "__main__":
    if sys.argv[1:2] == ["--metadata"]:
        parser = argparse.ArgumentParser()
        parser.add_argument("--metadata", type=Path, required=True)
        parser.add_argument("--root", action="append", required=True)
        arguments = parser.parse_args()
        print(
            json.dumps(
                verify_identities(
                    json.loads(arguments.metadata.read_text()), arguments.root
                ),
                indent=2,
            )
        )
    else:
        unittest.main()
