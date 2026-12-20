"""Budget coverage and size enforcement for workspace crates and the UI package."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/check_crate_budgets.py"


class BudgetGateTests(unittest.TestCase):
    def check_budget(self, totals, plan, files=None):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            plan_path = root / "plan.toml"
            plan_path.write_text(plan)
            names = [item["crate"] for item in totals]
            root.joinpath("Cargo.toml").write_text(
                "[workspace]\nmembers = ["
                + ", ".join(repr("crates/" + name) for name in names)
                + "]\n"
            )
            for name in names:
                manifest = root / "crates" / name / "Cargo.toml"
                manifest.parent.mkdir(parents=True, exist_ok=True)
                manifest.write_text('[package]\nname = "' + name + '"\n')
            for name, contents in (files or {}).items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(contents)
            return subprocess.run(
                [sys.executable, str(SCRIPT), str(plan_path)],
                input=json.dumps({"data": {"crate_totals": totals}}),
                cwd=root,
                text=True,
                capture_output=True,
                check=False,
            )

    def test_missing_entry_fails(self):
        result = self.check_budget([{"crate": "example", "prod": 10}], "")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("example: missing budget", result.stdout)

    def test_entry_without_crate_fails(self):
        result = self.check_budget([], '[[reduce]]\ncrate="example"\ntarget=10\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("example: missing from workspace", result.stdout)

    def test_no_hardcoded_crate_lookup(self):
        result = self.check_budget(
            [{"crate": "example", "prod": 10}],
            '[[reduce]]\ncrate="example"\ntarget=10\n',
        )
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)

    def test_exact_limit_passes_and_over_limit_fails(self):
        plan = '[[reduce]]\ncrate="example"\ntarget=10\n'
        self.assertEqual(
            self.check_budget([{"crate": "example", "prod": 10}], plan).returncode, 0
        )
        result = self.check_budget([{"crate": "example", "prod": 11}], plan)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("example: 11 > 10", result.stdout)

    def test_workspace_member_with_no_measurement_fails(self):
        result = self.check_budget(
            [],
            '[[reduce]]\ncrate="example"\ntarget=10\n',
            {
                "Cargo.toml": '[workspace]\nmembers=["crates/example"]\n',
                "crates/example/Cargo.toml": '[package]\nname="example"\n',
            },
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("example: missing from line-count results", result.stdout)

    def test_npm_package_entry_is_counted(self):
        plan = '[[reduce]]\ncrate="sc-runtime-ui"\ntarget=1\nkind="npm"\npath="packages/sc-runtime-ui/src"\n'
        files = {
            "packages/sc-runtime-ui/src/index.ts": "// comment\nconst a = 1;\nconst b = 2;\n",
            "packages/sc-runtime-ui/src/generated/types.ts": "const generated = 0;\n",
        }
        result = self.check_budget([], plan, files)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("sc-runtime-ui: 2 > 1", result.stdout)
        files["packages/sc-runtime-ui/src/index.ts"] = "// comment\nconst a = 1;\n"
        result = self.check_budget([], plan, files)
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)


if __name__ == "__main__":
    unittest.main()
