"""The budget gate requires the JSON report from sc-lint."""

import subprocess
import sys
import unittest
from pathlib import Path


class CrateBudgetTests(unittest.TestCase):
    def test_empty_input_fails_with_pipeline_usage(self):
        result = subprocess.run(
            [
                sys.executable,
                "scripts/check_crate_budgets.py",
                "docs/plans/phase-j/plan.toml",
            ],
            cwd=Path(__file__).resolve().parents[2],
            check=False,
            input="",
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("sc-lint lint line-counts", result.stderr)
        self.assertIn("--json |", result.stderr)
        self.assertNotIn("Traceback", result.stderr)
