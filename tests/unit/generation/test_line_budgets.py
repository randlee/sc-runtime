"""Enforce production-line budgets on the generated workspace layouts."""

import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]

# Exact per-layout ceilings approved in run-0m42.6 R8, measured after the
# store bridge refactor at the current phase-g wave head. Paired layouts retain
# the sum of their selected store ceilings and the relevant daemon/service cap.
BUDGETS = {
    "none": {"api-types": 130, "cli": 700, "daemon": 1789, "service": 335},
    "sqlite": {"api-types": 130, "cli": 700, "daemon": 1789, "schema": 90,
               "service": 235, "store-sqlite": 55},
    "postgres": {"api-types": 130, "cli": 700, "daemon": 1787, "schema": 90,
                 "service": 236, "store-postgres": 30},
    "mysql": {"api-types": 130, "cli": 700, "daemon": 1787, "schema": 90,
              "service": 234, "store-mysql": 26},
    "sqlite-postgres": {"api-types": 130, "cli": 700, "daemon": 1792, "schema": 90,
                        "service": 235, "store-postgres": 30,
                        "store-sqlite": 55},
    "sqlite-mysql": {"api-types": 130, "cli": 700, "daemon": 1792, "schema": 90,
                     "service": 235, "store-mysql": 26,
                     "store-sqlite": 55},
}


class GeneratedLineBudgets(unittest.TestCase):
    def test_production_lines_per_crate(self):
        binary = shutil.which("sc-lint")
        self.assertIsNotNone(binary, "sc-lint is required on PATH; run just setup")
        spec = importlib.util.spec_from_file_location("line_budget_generator", ROOT / "scripts/new_project.py")
        driver = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(driver)
        env = os.environ.copy()
        venv_bin = ROOT / ".sc-lint" / "venv" / ("Scripts" if os.name == "nt" else "bin")
        if venv_bin.is_dir():
            env["PATH"] = str(venv_bin) + os.pathsep + env.get("PATH", "")

        with tempfile.TemporaryDirectory(prefix="generated-line-budgets-") as temporary:
            base = Path(temporary)
            for db, budgets in BUDGETS.items():
                for mcp in (False, True):
                    for cron, commands in ((False, False), (True, False), (True, True)):
                        with self.subTest(db=db, mcp=mcp, cron=cron, cron_commands=commands):
                            answers = {"project_name": "widget-app", "db": db, "mcp": mcp,
                                       "licence": "MIT", "cron": cron, "cron_commands": commands}
                            values = driver.write_values(answers)
                            dest = base / f"{db}-{int(mcp)}-{int(cron)}-{int(commands)}"
                            try:
                                driver.cargo_generate(ROOT, dest, answers["project_name"], values)
                            finally:
                                values.unlink()
                            config = dest / "line-budget-config.toml"
                            config.write_text("[line_counts]\n", encoding="utf-8")
                            result = subprocess.run(
                                [binary, "--json", "lint", "line-counts", "--root", str(dest),
                                 "--config", str(config)], capture_output=True, text=True, env=env,
                                check=False,
                            )
                            self.assertEqual(result.returncode, 0,
                                             f"sc-lint failed; run just setup: {result.stderr}\n{result.stdout}")
                            totals = json.loads(result.stdout)["data"]["crate_totals"]
                            actuals = {item["crate"]: item["prod"] for item in totals}
                            self.assertEqual(set(actuals), set(budgets), f"unexpected crate inventory: {db}")
                            for crate, actual in actuals.items():
                                self.assertLessEqual(actual, budgets[crate],
                                                     f"{db}: {crate} has {actual} production lines; budget {budgets[crate]}")


if __name__ == "__main__":
    unittest.main()
