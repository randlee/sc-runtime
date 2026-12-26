"""Package prefix and the single rendered adaptor directory."""

import importlib.util
import sys
import tempfile
import textwrap
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]

ROLES = {
    "api-types": "acme-api-types",
    "schema": "acme-schema",
    "store-sqlite": "acme-store-sqlite",
    "store-postgres": "acme-store-postgres",
    "store-mysql": "acme-store-mysql",
    "store-adaptor": "acme-store-adaptor",
    "service": "acme-service",
    "daemon": "acme-daemon",
    "cli": "acme-cli",
}


def prefix():
    path = ROOT / "template" / "hooks" / "prefix_packages.py"
    previous = sys.dont_write_bytecode
    sys.dont_write_bytecode = True
    try:
        spec = importlib.util.spec_from_file_location("prefix_packages", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module
    finally:
        sys.dont_write_bytecode = previous
        cache = path.parent / "__pycache__"
        if cache.is_dir():
            import shutil

            shutil.rmtree(cache)


class PrefixPackageTests(unittest.TestCase):
    def test_acme_package_names(self):
        hook = prefix()
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            for role in ROLES:
                crate = dest / "crates" / role
                crate.mkdir(parents=True)
                (crate / "src").mkdir()
                (crate / "src" / "lib.rs").write_text("\n", encoding="utf-8")
                (crate / "Cargo.toml").write_text(
                    textwrap.dedent(
                        f"""\
                        [package]
                        name = "{role}"
                        version = "0.1.0"

                        [dependencies]
                        schema = {{ path = "../schema" }}
                        """
                    ),
                    encoding="utf-8",
                )
            hook.prefix_tree("acme", dest)
            for role, package in ROLES.items():
                text = (dest / "crates" / role / "Cargo.toml").read_text(
                    encoding="utf-8"
                )
                self.assertIn(f'name = "{package}"', text, role)
                manifest = tomllib.loads(text)
                self.assertEqual(
                    manifest["lib"]["name"], "acme_" + role.replace("-", "_")
                )
                self.assertEqual(
                    manifest["dependencies"]["schema"],
                    {"package": "acme-schema", "path": "../schema"},
                )

    def test_hyphenated_project_updates_existing_libs_and_keeps_role_keys(self):
        hook = prefix()
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            for role in ROLES:
                crate = dest / "crates" / role
                (crate / "src").mkdir(parents=True)
                (crate / "src/lib.rs").write_text("", encoding="utf-8")
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname = "{role}"\nversion = "0.1.0"\n'
                    f'[lib]\nname = "{role.replace("-", "_")}"\npath = "src/lib.rs"\n'
                    '[dependencies]\napi-types = { path = "../api-types" }\n'
                    'schema = { package = "schema", path = "../schema" }\n',
                    encoding="utf-8",
                )
            (dest / "Cargo.toml").write_text(
                '[workspace.dependencies]\nschema = { path = "crates/schema" }\n',
                encoding="utf-8",
            )
            hook.prefix_tree("my-app", dest)
            before = {p: p.read_text() for p in dest.rglob("Cargo.toml")}
            for role in ROLES:
                manifest = tomllib.loads(before[dest / "crates" / role / "Cargo.toml"])
                self.assertEqual(manifest["package"]["name"], f"my-app-{role}")
                self.assertEqual(
                    manifest["lib"]["name"], "my_app_" + role.replace("-", "_")
                )
                self.assertEqual(manifest["lib"]["path"], "src/lib.rs")
                self.assertEqual(set(manifest["dependencies"]), {"api-types", "schema"})
                self.assertEqual(
                    manifest["dependencies"]["schema"]["package"], "my-app-schema"
                )
                self.assertEqual(
                    manifest["dependencies"]["api-types"]["package"], "my-app-api-types"
                )
            workspace = tomllib.loads(before[dest / "Cargo.toml"])
            self.assertEqual(
                workspace["workspace"]["dependencies"],
                {
                    "schema": {"package": "my-app-schema", "path": "crates/schema"},
                },
            )
            hook.prefix_tree("my-app", dest)
            self.assertEqual(before, {p: p.read_text() for p in before})

    def test_raw_sources_are_prefixed_only_in_generated_own_targets(self):
        hook = prefix()
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            for role in ("schema", "store-sqlite"):
                crate = dest / "crates" / role
                (crate / "src").mkdir(parents=True)
                (crate / "tests/common").mkdir(parents=True)
                lib = role.replace("-", "_")
                (crate / "Cargo.toml").write_text(f'[package]\nname = "{role}"\n')
                (crate / "src/lib.rs").write_text(
                    f"//! use {lib}::Store;\nuse schema::Row;\n"
                    'pub const PATH: &str = "widgets.db";\n'
                )
                (crate / "tests/check.rs").write_text(
                    f"use {lib}::Store;\nmod common;\n"
                )
                (crate / "tests/common/mod.rs").write_text("use schema::Row;\n")
            hook.prefix_tree("my-app", dest)
            for role in ("schema", "store-sqlite"):
                crate = dest / "crates" / role
                lib = role.replace("-", "_")
                source = (crate / "src/lib.rs").read_text()
                self.assertIn(f"//! use my_app_{lib}::Store;", source)
                self.assertIn("\nuse schema::Row;", source)
                self.assertIn('"my-app.db"', source)
                test = (crate / "tests/check.rs").read_text()
                self.assertTrue(
                    test.startswith(f"extern crate my_app_{lib} as {lib};\n")
                )
                self.assertIn(f"use {lib}::Store;", test)
                self.assertEqual(
                    (crate / "tests/common/mod.rs").read_text(), "use schema::Row;\n"
                )
            before = {p: p.read_text() for p in dest.rglob("*") if p.is_file()}
            hook.prefix_tree("my-app", dest)
            self.assertEqual(before, {p: p.read_text() for p in before})

    def test_checkout_compiled_rust_is_liquid_free(self):
        for role in (
            "schema",
            "store-sqlite",
            "store-mysql",
            "store-postgres",
            "store-adaptor",
        ):
            for path in (ROOT / "template/crates" / role).rglob("*.rs"):
                with self.subTest(path=path.relative_to(ROOT)):
                    self.assertNotIn("{{", path.read_text(encoding="utf-8"))

    def test_two_store_render_is_one_adaptor_directory(self):
        hook = prefix()
        template = ROOT / "template" / "crates" / "store-adaptor"
        for db in ("sqlite-postgres", "sqlite-mysql"):
            with self.subTest(db=db):
                with tempfile.TemporaryDirectory() as tmp:
                    dest = Path(tmp)
                    crate = dest / "crates" / "store-adaptor"
                    (crate / "src" / "engines").mkdir(parents=True)
                    for name in (
                        "Cargo.toml",
                        "Cargo.sqlite-postgres.toml",
                        "Cargo.sqlite-mysql.toml",
                        "src/lib.rs",
                        "src/shared.rs",
                        "src/membership.rs",
                    ):
                        source = template / name
                        target = crate / name
                        target.parent.mkdir(parents=True, exist_ok=True)
                        target.write_text(
                            source.read_text(encoding="utf-8"), encoding="utf-8"
                        )
                    for engine in ("sqlite-postgres.rs", "sqlite-mysql.rs"):
                        source = template / "src" / "engines" / engine
                        (crate / "src" / "engines" / engine).write_text(
                            source.read_text(encoding="utf-8"),
                            encoding="utf-8",
                        )
                    sidecar = dest / "crates" / f"store-adaptor-{db}" / "src"
                    sidecar.mkdir(parents=True)
                    (sidecar / "lib.rs").write_text("sidecar\n", encoding="utf-8")
                    hook.prepare_adaptor(dest, db)
                    hook.prefix_tree("acme", dest)
                    packages = [
                        path
                        for path in (dest / "crates").iterdir()
                        if path.is_dir() and (path / "Cargo.toml").is_file()
                    ]
                    self.assertEqual(
                        [path.name for path in packages], ["store-adaptor"]
                    )
                    rendered = crate / "src" / "lib.rs"
                    self.assertEqual(
                        rendered.read_text(encoding="utf-8"), hook._RENDERED_LIB
                    )
                    engine = (crate / "src" / "engine.rs").read_text(encoding="utf-8")
                    engine_name = db.removeprefix("sqlite-")
                    self.assertIn(f'REMOTE_ENGINE: &str = "{engine_name}"', engine)
                    self.assertFalse((crate / "src" / "engines").exists())
                    self.assertFalse((crate / "Cargo.sqlite-postgres.toml").exists())
                    self.assertFalse((crate / "Cargo.sqlite-mysql.toml").exists())
                    self.assertFalse((dest / "crates" / f"store-adaptor-{db}").exists())
                    manifest = (crate / "Cargo.toml").read_text(encoding="utf-8")
                    self.assertIn('name = "acme-store-adaptor"', manifest)
                    self.assertIn("[lib]", manifest)
                    self.assertIn('name = "acme_store_adaptor"', manifest)


class AdaptorSourceTests(unittest.TestCase):
    def test_membership_decoder_is_one_file(self):
        functions = []
        shapes = []
        for path in (ROOT / "template").rglob("*.rs"):
            text = path.read_text(encoding="utf-8")
            if "fn membership_from_toml" in text:
                functions.append(path)
            if "struct MembershipFile" in text:
                shapes.append(path)
        self.assertEqual(
            functions,
            [ROOT / "template/crates/schema/tests/common/membership_toml.rs"],
        )
        self.assertEqual(shapes, functions)

    def test_two_store_ignores_do_not_keep_an_adaptor_sidecar(self):
        import tomllib

        cargo = tomllib.loads(
            (ROOT / "template" / "cargo-generate.toml").read_text(encoding="utf-8")
        )
        for key in ('db == "sqlite-postgres"', 'db == "sqlite-mysql"'):
            ignored = cargo["conditional"][key]["ignore"]
            self.assertIn("crates/store-adaptor-sqlite-postgres", ignored)
            self.assertIn("crates/store-adaptor-sqlite-mysql", ignored)
            self.assertNotIn("crates/store-adaptor", ignored)
            self.assertNotIn("crates/store-adaptor/src", ignored)
            self.assertNotIn("crates/store-adaptor/Cargo.toml", ignored)

    def test_workspace_check_covers_every_db_value(self):
        import json

        workflow = (ROOT / ".github" / "workflows" / "template.yml").read_text(
            encoding="utf-8"
        )
        step = workflow.split("      - name: Workspace check\n", 1)[1].split(
            "      - name: Store layout general-db disable", 1
        )[0]
        self.assertIn("SQLX_OFFLINE: 'true'", step)
        self.assertIn("SC_RUNTIME_GENERATED_DIR: ${{ runner.temp }}/app", step)
        self.assertIn("run: just test generated-workspace", step)
        recipe = (ROOT / "Justfile").read_text(encoding="utf-8")
        command = recipe.split('layer == "generated-workspace"', 1)[1].split(
            "else if layer ==", 1
        )[0]
        self.assertIn("cargo check --workspace", command)
        values = set()
        for path in (ROOT / "wizard" / "fixtures").glob("*.json"):
            values.add(json.loads(path.read_text(encoding="utf-8"))["db"])
        self.assertEqual(
            values,
            {"none", "sqlite", "postgres", "mysql", "sqlite-postgres", "sqlite-mysql"},
        )


if __name__ == "__main__":
    unittest.main()
