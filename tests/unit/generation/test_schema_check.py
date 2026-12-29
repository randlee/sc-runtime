"""A check must never bless a stale generated schema through inherited state."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate
from tests.integration.generation.owned_process import generated_environment

ROOT = Path(__file__).resolve().parents[3]


class SchemaCheckTests(unittest.TestCase):
    def test_check_does_not_bless_when_mode_is_inherited(self):
        with tempfile.TemporaryDirectory(prefix="schema-check-") as temporary:
            project = Path(temporary) / "app"
            values = driver.write_values(
                {
                    "project_name": "widget-app",
                    "db": "sqlite",
                    "mcp": True,
                    "cron": False,
                    "licence": "MIT",
                }
            )
            try:
                cargo_generate(ROOT, project, "widget-app", values)
                driver.apply_checkout_patch(project, ROOT)
            finally:
                values.unlink()
            subprocess.run(
                ["just", "tbls-install"],
                cwd=project,
                env=generated_environment(),
                check=True,
                timeout=900,
            )
            snapshot = project / "schema/widgets/sqlite.tbls.json"
            stale = snapshot.read_bytes() + b" "
            snapshot.write_bytes(stale)
            env = generated_environment(os.environ)
            env["SC_SCHEMA_MODE"] = "bless"
            result = subprocess.run(
                ["just", "schema-check"],
                cwd=project,
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                check=False,
                timeout=900,
            )
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("SCHEMA.STALE: sqlite schema differs", result.stdout)
            self.assertEqual(snapshot.read_bytes(), stale)


if __name__ == "__main__":
    unittest.main()
