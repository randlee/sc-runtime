"""store-boundaries compares only the store crates a layout rendered."""

import contextlib
import importlib.util
import io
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

    def test_store_row_api_is_rejected(self):
        crates = link_stores(self.root, ("store-sqlite",))
        store = crates / "store-sqlite"
        store.unlink()
        lib = store / "src" / "lib.rs"
        lib.parent.mkdir(parents=True)
        manifest = TEMPLATE_CRATES / "store-sqlite" / "Cargo.toml"
        (store / "Cargo.toml").write_text(manifest.read_text(encoding="utf-8"), encoding="utf-8")
        source = TEMPLATE_CRATES / "store-sqlite" / "src"
        for source_file in source.glob("*.rs"):
            (lib.parent / source_file.name).write_text(
                source_file.read_text(encoding="utf-8"), encoding="utf-8"
            )
        self.checks.store_boundaries(crates)
        lib.write_text(lib.read_text(encoding="utf-8") + "\npub async fn get_widget() {}\n", encoding="utf-8")
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn(
            "store-sqlite must contain only setup code; found functions ['get_widget', 'setup', 'setup_error']",
            stderr.getvalue(),
        )

    def test_duplicate_schema_helper_is_rejected(self):
        crates = self.root / "crates"
        crates.mkdir()
        schema = crates / "schema"
        schema.mkdir()
        (schema / "src").mkdir()
        schema_source = TEMPLATE_CRATES / "schema" / "src" / "lib.rs"
        (schema / "src" / "lib.rs").write_text(
            schema_source.read_text(encoding="utf-8")
            + "\nfn redact_url_credentials(message: &str) -> String { message.to_owned() }\n",
            encoding="utf-8",
        )
        store = crates / "store-sqlite"
        store.mkdir()
        (store / "Cargo.toml").write_text(
            (TEMPLATE_CRATES / "store-sqlite" / "Cargo.toml").read_text(encoding="utf-8"),
            encoding="utf-8",
        )
        source = store / "src"
        source.mkdir()
        (source / "lib.rs").write_text(
            (TEMPLATE_CRATES / "store-sqlite" / "src" / "lib.rs").read_text(encoding="utf-8"),
            encoding="utf-8",
        )
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn("schema must own exactly one redact_url_credentials helper", stderr.getvalue())

    def test_second_store_dependency_is_rejected(self):
        crates = link_stores(self.root, ("store-mysql",))
        store = crates / "store-mysql"
        store.unlink()
        store.mkdir()
        manifest = store / "Cargo.toml"
        manifest.write_text(
            (TEMPLATE_CRATES / "store-mysql/Cargo.toml").read_text(encoding="utf-8"),
            encoding="utf-8",
        )
        manifest.write_text(
            manifest.read_text(encoding="utf-8")
            + '\nstore-postgres = { path = "../store-postgres" }\n',
            encoding="utf-8",
        )
        source = store / "src"
        source.mkdir()
        (source / "lib.rs").write_text(
            (TEMPLATE_CRATES / "store-mysql/src/lib.rs").read_text(encoding="utf-8"),
            encoding="utf-8",
        )
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit):
            self.checks.store_boundaries(crates)
        self.assertIn("store-mysql depends on another store", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
