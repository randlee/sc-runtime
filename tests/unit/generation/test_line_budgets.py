"""Report production-line budgets on the generated workspace layouts."""

import importlib.util
import io
import json
import os
import shutil
import subprocess
import tempfile
import unittest
import warnings
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]

# ceil(1.2 * the largest sc-lint production count across feature choices),
# measured at wave head 33ef87821019e7577b6f48ee37cead39306621c1;
# api-types is the 300-line Q17 architectural ruling, not a 1.2x measurement.
BUDGETS = {
    "none": {"api-types": 300, "cli": 813, "daemon": 2132, "service": 335},
    "sqlite": {
        "api-types": 300,
        "cli": 813,
        "daemon": 2147,
        "schema": 526,
        "service": 282,
        "store-sqlite": 219,
    },
    "postgres": {
        "api-types": 300,
        "cli": 813,
        "daemon": 2145,
        "schema": 526,
        "service": 284,
        "store-postgres": 226,
    },
    "mysql": {
        "api-types": 300,
        "cli": 813,
        "daemon": 2145,
        "schema": 526,
        "service": 281,
        "store-mysql": 284,
    },
    "sqlite-postgres": {
        "api-types": 300,
        "cli": 813,
        "daemon": 2151,
        "schema": 526,
        "service": 320,
        "store-adaptor": 206,
        "store-postgres": 226,
        "store-sqlite": 219,
    },
    "sqlite-mysql": {
        "api-types": 300,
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
    def test_overage_reports_and_passes(self):
        output = io.StringIO()
        with redirect_stdout(output), warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            self.report_budgets(
                "example",
                {"crate-a": 11, "crate-b": 22},
                {"crate-a": 10, "crate-b": 20},
            )
        expected = ["OVER example/crate-a 11/10", "OVER example/crate-b 22/20"]
        self.assertEqual(output.getvalue().splitlines(), expected)
        self.assertEqual([str(w.message) for w in caught], expected)

    def test_overage_warning_has_exact_message(self):
        with redirect_stdout(io.StringIO()), self.assertWarns(UserWarning) as caught:
            self.report_budgets("example", {"crate-a": 11}, {"crate-a": 10})
        self.assertEqual(str(caught.warning), "OVER example/crate-a 11/10")

    def test_unbudgeted_crate_fails(self):
        with self.assertRaisesRegex(AssertionError, "unexpected crate inventory"):
            self.report_budgets("example", {"new-crate": 1}, {})

    def test_budgeted_crate_missing_from_render_fails(self):
        with self.assertRaisesRegex(AssertionError, "unexpected crate inventory"):
            self.report_budgets("example", {}, {"missing-crate": 10})

    def report_budgets(self, layout, actuals, budgets):
        self.assertEqual(
            set(actuals), set(budgets), f"unexpected crate inventory: {layout}"
        )
        for crate, actual in actuals.items():
            if actual > budgets[crate]:
                message = f"OVER {layout}/{crate} {actual}/{budgets[crate]}"
                print(message)
                warnings.warn(message, stacklevel=2)

    def assert_cron_generation_refused(self, driver, base, db, mcp):
        answers = {
            "project_name": "widget-app",
            "db": db,
            "mcp": mcp,
            "licence": "MIT",
            "cron": True,
        }
        values = driver.write_values(answers)
        destination = base / f"rejected-{db}-{int(mcp)}"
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
                    for cron in (False, True):
                        # Cron is rejected for the no-database layout before a
                        # destination is created; test that contract separately.
                        if db == "none" and cron:
                            continue
                        with self.subTest(db=db, mcp=mcp, cron=cron):
                            answers = {
                                "project_name": "widget-app",
                                "db": db,
                                "mcp": mcp,
                                "licence": "MIT",
                                "cron": cron,
                            }
                            # The template stores cron in its application
                            # SQLite database. Remote-only and no-database
                            # layouts refuse cron through the typed generator
                            # boundary; verify every supported argument shape.
                            if cron and not db.startswith("sqlite"):
                                self.assert_cron_generation_refused(
                                    driver, base, db, mcp
                                )
                                continue
                            values = driver.write_values(answers)
                            dest = base / f"{db}-{int(mcp)}-{int(cron)}"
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
                            self.report_budgets(db, actuals, budgets)


if __name__ == "__main__":
    unittest.main()
