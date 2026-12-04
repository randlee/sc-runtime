"""Rustfmt reaches Rust modules included outside Cargo's module graph."""

import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
DATABASE_LAYOUTS = ("none", "sqlite", "postgres", "mysql", "sqlite-postgres", "sqlite-mysql")
INCLUDED_RUST_PATHS = (
    "crates/daemon/src/open/**/*.rs",
    "crates/cli/tests/open/**/*.rs",
    "crates/store-sqlite/src/lib-*.rs",
    "crates/daemon/tests/application_storage/**/*.rs",
    "crates/service/src/layouts/**/*.rs",
)


class IncludedRustFormatTests(unittest.TestCase):
    def test_included_rust_files_are_formatted_for_every_database_layout(self):
        rustfmt = shutil.which("rustfmt")
        self.assertIsNotNone(rustfmt, "rustfmt is required on PATH")
        spec = importlib.util.spec_from_file_location(
            "included_rust_format_generator", ROOT / "scripts/new_project.py"
        )
        driver = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(driver)

        with tempfile.TemporaryDirectory(prefix="generated-included-rust-format-") as temporary:
            base = Path(temporary)
            for db in DATABASE_LAYOUTS:
                for mcp in (False, True):
                    with self.subTest(db=db, mcp=mcp):
                        answers = {
                            "project_name": "widget-app",
                            "db": db,
                            "mcp": mcp,
                            "licence": "MIT",
                            "cron": False,
                            "cron_commands": False,
                        }
                        values = driver.write_values(answers)
                        destination = base / f"{db}-{int(mcp)}"
                        try:
                            driver.cargo_generate(
                                ROOT, destination, answers["project_name"], values
                            )
                        finally:
                            values.unlink(missing_ok=True)

                        included = sorted(
                            path
                            for pattern in INCLUDED_RUST_PATHS
                            for path in destination.glob(pattern)
                        )
                        self.assertTrue(included, f"no included Rust files for {db}")
                        result = subprocess.run(
                            [rustfmt, "--check", "--edition", "2024", *map(str, included)],
                            cwd=destination,
                            env=dict(os.environ),
                            check=False,
                            capture_output=True,
                            text=True,
                        )
                        self.assertEqual(
                            result.returncode,
                            0,
                            f"rustfmt failed for {db} mcp={mcp}:\n{result.stdout}{result.stderr}",
                        )


if __name__ == "__main__":
    unittest.main()
