"""The budget gate must not treat an absent crate as an empty crate."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/check_crate_budgets.py"


class BudgetGateTests(unittest.TestCase):
    def check_budget(self, totals):
        plan = """[[reduce]]
crate = "example"
target = 10
[budget.sc-runtime-db-sqlite]
target = 20
"""
        with tempfile.TemporaryDirectory() as directory:
            plan_path = Path(directory) / "plan.toml"
            plan_path.write_text(plan)
            return subprocess.run(
                [sys.executable, str(SCRIPT), str(plan_path)],
                input=json.dumps({"data": {"crate_totals": totals}}),
                text=True,
                capture_output=True,
                check=False,
            )

    def test_missing_budgeted_crate_fails_closed(self):
        result = self.check_budget([{"crate": "example", "prod": 10}])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("sc-runtime-db-sqlite: missing", result.stdout)

    def test_exact_limit_passes_and_over_limit_fails(self):
        totals = [
            {"crate": "example", "prod": 10},
            {"crate": "sc-runtime-db-sqlite", "prod": 20},
        ]
        self.assertEqual(self.check_budget(totals).returncode, 0)
        totals[0]["prod"] = 11
        result = self.check_budget(totals)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("example: 11 > 10", result.stdout)


if __name__ == "__main__":
    unittest.main()
