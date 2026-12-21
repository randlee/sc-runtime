"""Exercise the TypeScript budget counter through the budget checker."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[3] / "scripts/check_crate_budgets.py"


class TypeScriptBudgetTests(unittest.TestCase):
    def test_comments_strings_and_generated_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "Cargo.toml").write_text("[workspace]\nmembers = []\n")
            (root / "plan.toml").write_text(
                '[[reduce]]\ncrate = "ui"\nkind = "npm"\npath = "ui/src"\ntarget = 7\n'
            )
            source = root / "ui/src"
            (source / "generated").mkdir(parents=True)
            (source / "generated/types.ts").write_text("const ignored = 1;\n" * 20)
            (source / "index.ts").write_text(
                "\n// comment\n/* opening\n   interior\n*/\n"
                'const url = "https://example"; // comment\n'
                'const marker = "/* not a comment */";\n'
                "const a = 1; /* comment\n"
                "comment */ const b = 2;\n"
                'const quote = "escaped \\" // inside";\n'
                "const literal = `line one\n// template content\nline three`;\n"
            )
            result = subprocess.run(
                [sys.executable, str(SCRIPT), str(root / "plan.toml")],
                input=json.dumps({"data": {"crate_totals": []}}),
                cwd=root,
                text=True,
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "OVER ui 8/7\n")


if __name__ == "__main__":
    unittest.main()
