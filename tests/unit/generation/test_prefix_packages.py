"""Package prefix hook behavior for generated crate names."""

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
                text = (dest / "crates" / role / "Cargo.toml").read_text(encoding="utf-8")
                self.assertIn(f'name = "{package}"', text, role)
                if role != "schema":
                    self.assertIn('package = "acme-schema"', text, role)

class TemplateSourceTests(unittest.TestCase):
    def test_generated_schema_does_not_retain_membership_support(self):
        functions = []
        shapes = []
        for path in (ROOT / "template").rglob("*.rs"):
            text = path.read_text(encoding="utf-8")
            if "fn membership_from_toml" in text:
                functions.append(path)
            if "struct MembershipFile" in text:
                shapes.append(path)
        self.assertEqual(functions, [])
        self.assertEqual(shapes, [])
        self.assertFalse((ROOT / "template/crates/schema/membership.toml").exists())
        self.assertFalse((ROOT / "template/crates/schema/src/membership.rs").exists())

    def test_generated_applications_have_no_store_adaptor_crates(self):
        import tomllib

        cargo = tomllib.loads(
            (ROOT / "template" / "cargo-generate.toml").read_text(encoding="utf-8")
        )
        self.assertFalse(any(path.name.startswith("store-adaptor") for path in (ROOT / "template/crates").iterdir()))
        self.assertNotIn("store-adaptor", str(cargo))

    def test_workspace_check_covers_every_db_value(self):
        import json

        workflow = (ROOT / ".github" / "workflows" / "template.yml").read_text(encoding="utf-8")
        step = (
            workflow.split("      - name: Workspace check\n", 1)[1].split("      - name: Store layout general-db disable", 1)[0]
        )
        self.assertNotIn("SQLX_OFFLINE", step)
        self.assertIn("SC_RUNTIME_GENERATED_DIR: ${{ runner.temp }}/app", step)
        self.assertIn("run: just test generated-workspace", step)
        recipe = (ROOT / "Justfile").read_text(encoding="utf-8")
        command = (
            recipe.split('layer == "generated-workspace"', 1)[1]
            .split('else if layer ==', 1)[0]
        )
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
