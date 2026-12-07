"""Package prefix for the generated adaptor package."""

import importlib.util
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]

ROLES = {
    "api-types": "acme-types",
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
                if role != "schema":
                    self.assertIn('package = "acme-schema"', text, role)

    def test_two_store_adaptor_prefixes_its_selected_store_packages(self):
        hook = prefix()
        for db in ("sqlite-postgres", "sqlite-mysql"):
            with self.subTest(db=db), tempfile.TemporaryDirectory() as tmp:
                dest = Path(tmp)
                crates = dest / "crates"
                for role in ("schema", "store-sqlite", "store-postgres", "store-mysql"):
                    crate = crates / role
                    (crate / "src").mkdir(parents=True)
                    (crate / "src" / "lib.rs").write_text("\n", encoding="utf-8")
                    (crate / "Cargo.toml").write_text(
                        f'[package]\nname = "{role}"\nversion = "0.1.1"\n',
                        encoding="utf-8",
                    )
                adaptor = crates / "store-adaptor"
                (adaptor / "src").mkdir(parents=True)
                (adaptor / "src" / "lib.rs").write_text("\n", encoding="utf-8")
                remote = "postgres" if db == "sqlite-postgres" else "mysql"
                (adaptor / "Cargo.toml").write_text(
                    textwrap.dedent(
                        f"""\
                        [package]
                        name = "store-adaptor"
                        version = "0.1.1"

                        [dependencies]
                        schema = {{ path = "../schema", version = "0.1.1" }}
                        store-sqlite = {{ path = "../store-sqlite", version = "0.1.1" }}
                        store-{remote} = {{ path = "../store-{remote}", version = "0.1.1" }}
                        """
                    ),
                    encoding="utf-8",
                )
                hook.prefix_tree("acme", dest)
                manifest = (adaptor / "Cargo.toml").read_text(encoding="utf-8")
                self.assertIn('name = "acme-store-adaptor"', manifest)
                self.assertIn('package = "acme-schema"', manifest)
                self.assertIn('package = "acme-store-sqlite"', manifest)
                self.assertIn(f'package = "acme-store-{remote}"', manifest)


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

    def test_two_store_layout_uses_one_conditional_adaptor(self):
        import tomllib

        template = ROOT / "template"
        cargo = tomllib.loads(
            (template / "cargo-generate.toml").read_text(encoding="utf-8")
        )
        adaptor = template / "crates" / "store-adaptor"
        self.assertFalse(
            (template / "crates" / "store-adaptor-sqlite-postgres").exists()
        )
        self.assertFalse((template / "crates" / "store-adaptor-sqlite-mysql").exists())
        self.assertFalse((adaptor / "Cargo.sqlite-postgres.toml").exists())
        self.assertFalse((adaptor / "Cargo.sqlite-mysql.toml").exists())
        self.assertFalse((adaptor / "src" / "engines").exists())
        self.assertIn(
            '{% if db == "sqlite-postgres" %}', (adaptor / "Cargo.toml").read_text()
        )
        self.assertIn(
            '{% elsif db == "sqlite-mysql" %}', (adaptor / "Cargo.toml").read_text()
        )
        engine = (adaptor / "src" / "engine.rs").read_text()
        self.assertIn('{% if db == "sqlite-mysql" %}', engine)
        self.assertIn('{% elsif db == "sqlite-postgres" %}', engine)
        self.assertNotIn(
            "prepare_adaptor", (template / "hooks" / "prefix_packages.py").read_text()
        )
        for key in ('db == "sqlite-postgres"', 'db == "sqlite-mysql"'):
            ignored = cargo["conditional"][key]["ignore"]
            self.assertNotIn("crates/store-adaptor", ignored)
            self.assertNotIn("crates/store-adaptor/Cargo.sqlite-postgres.toml", ignored)
            self.assertNotIn("crates/store-adaptor/Cargo.sqlite-mysql.toml", ignored)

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
