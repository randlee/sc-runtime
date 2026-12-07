"""store-boundaries compares only the store crates a layout rendered."""

import contextlib
import importlib.util
import io
import json
import runpy
import shutil
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TEMPLATE_CRATES = ROOT / "template" / "crates"
STORES = ("store-sqlite", "store-postgres", "store-mysql")


def scanner():
    path = Path(__file__).with_name("store_boundaries.py")
    spec = importlib.util.spec_from_file_location("store_boundaries", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def link_stores(dest: Path, names: tuple[str, ...]) -> Path:
    crates = dest / "crates"
    crates.mkdir(parents=True)
    (crates / "schema").symlink_to(TEMPLATE_CRATES / "schema", target_is_directory=True)
    for name in names:
        (crates / name).symlink_to(TEMPLATE_CRATES / name, target_is_directory=True)
    return crates


class StoreBoundaryLayoutTests(unittest.TestCase):
    def setUp(self):
        self.checks = scanner()
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def test_template_workspace_still_compares_every_store(self):
        self.checks.store_boundaries(TEMPLATE_CRATES)

    def test_none_layout_requires_no_store_crate(self):
        crates = self.root / "crates"
        crates.mkdir()
        (crates / "api-types").mkdir()
        self.assertFalse((crates / "store-sqlite").exists())
        self.checks.store_boundaries(crates)

    def test_sqlite_mysql_omits_store_postgres(self):
        crates = link_stores(self.root, ("store-sqlite", "store-mysql"))
        self.assertFalse((crates / "store-postgres").exists())
        self.checks.store_boundaries(crates)

    def test_one_store_layouts_omit_the_other_stores(self):
        for name in STORES:
            with self.subTest(name=name):
                crates = link_stores(self.root / name, (name,))
                self.checks.store_boundaries(crates)

    def test_sqlite_postgres_omits_store_mysql(self):
        crates = link_stores(self.root, ("store-sqlite", "store-postgres"))
        self.assertFalse((crates / "store-mysql").exists())
        self.checks.store_boundaries(crates)

    def test_only_paired_generated_layouts_expose_scheduled_sync(self):
        if shutil.which("cargo") is None:
            self.skipTest("cargo is not installed")
        driver = runpy.run_path(str(ROOT / "scripts" / "new_project.py"))
        with tempfile.TemporaryDirectory(prefix="sync-layouts-") as temporary:
            root = Path(temporary)
            for db, fixture_name, layout, paired in (
                ("none", "none.json", "none/none.rs", False),
                ("sqlite", "sqlite-no-mcp.json", "sqlite/sqlite.rs", False),
                (
                    "sqlite-postgres",
                    "sqlite-postgres.json",
                    "sqlite-remote/sqlite-postgres.rs",
                    True,
                ),
            ):
                with self.subTest(db=db):
                    fixture = json.loads(
                        (ROOT / "wizard" / "fixtures" / fixture_name).read_text(
                            encoding="utf-8"
                        )
                    )
                    values = driver["write_values"](fixture)
                    self.addCleanup(values.unlink, missing_ok=True)
                    destination = root / db
                    driver["cargo_generate"](
                        ROOT, destination, fixture["project_name"], values
                    )
                    source = destination / "crates/service/src/layouts" / layout
                    self.assertEqual(
                        "sync_shared_widgets" in source.read_text(encoding="utf-8"),
                        paired,
                    )

    def test_lifetime_does_not_hide_comments_or_sql(self):
        source = self.root / "crates/store-postgres/src/lib.rs"
        source.parent.mkdir(parents=True)
        source.write_text(
            "fn example<'a>(s: &str) {}\n"
            "// A comment containing `backticks` is not SQL.\n",
            encoding="utf-8",
        )
        self.checks.scan_store_tokens(self.root / "crates")
        source.write_text(
            source.read_text(encoding="utf-8") + 'const SQL: &str = "SELECT `id`";\n',
            encoding="utf-8",
        )
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.checks.scan_store_tokens(self.root / "crates")

    def test_store_local_copy_is_rejected(self):
        crates = link_stores(self.root, ("store-sqlite",))
        store = crates / "store-sqlite"
        store.unlink()
        lib = store / "src" / "lib.rs"
        lib.parent.mkdir(parents=True)
        lib.write_text("fn known_table() {}", encoding="utf-8")
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn("store-sqlite defines local known_table", stderr.getvalue())

    def test_missing_schema_call_is_rejected(self):
        crates = link_stores(self.root, ("store-mysql",))
        store = crates / "store-mysql"
        source = (store / "src" / "lib.rs").read_text(encoding="utf-8")
        store.unlink()
        lib = store / "src" / "lib.rs"
        lib.parent.mkdir(parents=True)
        lib.write_text(
            source.replace("async fn write_rows(", "async fn write_batch(", 1),
            encoding="utf-8",
        )
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn(
            "store-mysql missing local write_rows implementation", stderr.getvalue()
        )

    def test_shared_widget_guard_is_required(self):
        crates = link_stores(self.root, ("store-sqlite",))
        store = crates / "store-sqlite"
        source = (store / "src" / "lib.rs").read_text(encoding="utf-8")
        store.unlink()
        lib = store / "src" / "lib.rs"
        lib.parent.mkdir(parents=True)
        lib.write_text(
            source.replace("table.require_widgets()?;", "", 2),
            encoding="utf-8",
        )
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn("store-sqlite missing table.require_widgets()", stderr.getvalue())

    def test_generic_store_operation_is_rejected_from_schema(self):
        crates = link_stores(self.root, ("store-sqlite",))
        schema = crates / "schema"
        source = (schema / "src" / "lib.rs").read_text(encoding="utf-8")
        schema.unlink()
        lib = schema / "src" / "lib.rs"
        lib.parent.mkdir(parents=True)
        lib.write_text(source + "\npub async fn read_rows() {}\n", encoding="utf-8")
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn("schema still defines generic read_rows", stderr.getvalue())

    def test_duplicate_schema_helper_is_rejected(self):
        crates = link_stores(self.root, ("store-sqlite",))
        schema = crates / "schema"
        source = (schema / "src" / "lib.rs").read_text(encoding="utf-8")
        schema.unlink()
        lib = schema / "src" / "lib.rs"
        lib.parent.mkdir(parents=True)
        lib.write_text(source + "\nfn widget_record() {}\n", encoding="utf-8")
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn("fn widget_record is defined 2 times", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
