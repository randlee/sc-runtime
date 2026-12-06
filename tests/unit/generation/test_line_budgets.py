"""Enforce production-line budgets on the generated workspace layouts."""

import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

ROOT = Path(__file__).resolve().parents[3]

# ceil(1.2 * the largest sc-lint production count across feature choices),
# measured at wave head 33ef87821019e7577b6f48ee37cead39306621c1.
BUDGETS = {
    "none": {"api-types": 156, "cli": 813, "daemon": 2132, "service": 335},
    "sqlite": {
        "api-types": 156,
        "cli": 813,
        "daemon": 2147,
        "schema": 526,
        "service": 282,
        "store-sqlite": 219,
    },
    "postgres": {
        "api-types": 156,
        "cli": 813,
        "daemon": 2145,
        "schema": 526,
        "service": 284,
        "store-postgres": 226,
    },
    "mysql": {
        "api-types": 156,
        "cli": 813,
        "daemon": 2145,
        "schema": 526,
        "service": 281,
        "store-mysql": 284,
    },
    "sqlite-postgres": {
        "api-types": 156,
        "cli": 813,
        "daemon": 2151,
        "schema": 526,
        "service": 320,
        "store-adaptor": 206,
        "store-postgres": 226,
        "store-sqlite": 219,
    },
    "sqlite-mysql": {
        "api-types": 156,
        "cli": 813,
        "daemon": 2151,
        "schema": 526,
        "service": 320,
        "store-adaptor": 206,
        "store-mysql": 284,
        "store-sqlite": 219,
    },
}


class GeneratedLineBudgets(unittest.TestCase):
    def assert_cron_generation_refused(self, driver, base, db, mcp, commands):
        answers = {
            "project_name": "widget-app",
            "db": db,
            "mcp": mcp,
            "licence": "MIT",
            "cron": True,
            "cron_commands": commands,
        }
        values = driver.write_values(answers)
        destination = base / f"rejected-{db}-{int(mcp)}-{int(commands)}"
        output = io.StringIO()
        try:
            with redirect_stdout(output), redirect_stderr(output):
                with self.assertRaises(SystemExit) as failure:
                    driver.cargo_generate(
                        ROOT, destination, answers["project_name"], values
                    )
        finally:
            values.unlink()
        self.assertEqual(failure.exception.code, 1)
        self.assertIn("GEN.STEP_FAILED step is cargo-generate —", output.getvalue())
        self.assertIn(
            "cron is stored in the application's SQLite database", output.getvalue()
        )

    def test_production_lines_per_crate(self):
        binary = shutil.which("sc-lint")
        self.assertIsNotNone(binary, "sc-lint is required on PATH; run just setup")
        spec = importlib.util.spec_from_file_location(
            "line_budget_generator", ROOT / "scripts/new_project.py"
        )
        driver = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(driver)
        env = os.environ.copy()
        venv_bin = (
            ROOT / ".sc-lint" / "venv" / ("Scripts" if os.name == "nt" else "bin")
        )
        if venv_bin.is_dir():
            env["PATH"] = str(venv_bin) + os.pathsep + env.get("PATH", "")

        with tempfile.TemporaryDirectory(prefix="generated-line-budgets-") as temporary:
            base = Path(temporary)
            for db, budgets in BUDGETS.items():
                for mcp in (False, True):
                    for cron, commands in ((False, False), (True, False), (True, True)):
                        # Cron is rejected for the no-database layout before a
                        # destination is created; test that contract separately.
                        if db == "none" and cron:
                            continue
                        with self.subTest(
                            db=db, mcp=mcp, cron=cron, cron_commands=commands
                        ):
                            answers = {
                                "project_name": "widget-app",
                                "db": db,
                                "mcp": mcp,
                                "licence": "MIT",
                                "cron": cron,
                                "cron_commands": commands,
                            }
                            # The template stores cron in its application
                            # SQLite database. Remote-only and no-database
                            # layouts refuse cron through the typed generator
                            # boundary; verify every supported argument shape.
                            if cron and not db.startswith("sqlite"):
                                self.assert_cron_generation_refused(
                                    driver, base, db, mcp, commands
                                )
                                continue
                            values = driver.write_values(answers)
                            dest = base / f"{db}-{int(mcp)}-{int(cron)}-{int(commands)}"
                            try:
                                driver.cargo_generate(
                                    ROOT, dest, answers["project_name"], values
                                )
                            finally:
                                values.unlink()
                            config = dest / "line-budget-config.toml"
                            config.write_text("[line_counts]\n", encoding="utf-8")
                            result = subprocess.run(
                                [
                                    binary,
                                    "--json",
                                    "lint",
                                    "line-counts",
                                    "--root",
                                    str(dest),
                                    "--config",
                                    str(config),
                                ],
                                capture_output=True,
                                text=True,
                                env=env,
                                check=False,
                            )
                            self.assertEqual(
                                result.returncode,
                                0,
                                f"sc-lint failed; run just setup: {result.stderr}\n{result.stdout}",
                            )
                            totals = json.loads(result.stdout)["data"]["crate_totals"]
                            actuals = {item["crate"]: item["prod"] for item in totals}
                            self.assertEqual(
                                set(actuals),
                                set(budgets),
                                f"unexpected crate inventory: {db}",
                            )
                            for crate, actual in actuals.items():
                                self.assertLessEqual(
                                    actual,
                                    budgets[crate],
                                    f"{db}: {crate} has {actual} production lines; budget {budgets[crate]}",
                                )


if __name__ == "__main__":
    unittest.main()
