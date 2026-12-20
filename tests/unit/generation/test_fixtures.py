"""Valid fixtures pass the schema. Refused files fail it."""

import importlib.util
import json
import jsonschema
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def driver():
    spec = importlib.util.spec_from_file_location(
        "new_project", ROOT / "scripts" / "new_project.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class FixtureTests(unittest.TestCase):
    def setUp(self):
        self.driver = driver()
        self.schema = json.loads(
            (ROOT / "wizard" / "answers.schema.json").read_text(encoding="utf-8")
        )

    def test_every_wizard_fixture_is_accepted(self):
        paths = sorted((ROOT / "wizard" / "fixtures").glob("*.json"))
        self.assertGreaterEqual(len(paths), 3)
        for path in paths:
            answers = json.loads(path.read_text(encoding="utf-8"))
            self.assertIn("licence", answers)
            self.assertTrue(self.driver.schema_accepts(self.schema, answers), path.name)
        names = {path.name for path in paths}
        for required in (
            "none.json",
            "postgres.json",
            "mysql.json",
            "sqlite-postgres.json",
            "sqlite-mysql.json",
        ):
            self.assertIn(required, names)

    def test_sqlite_mcp_and_licence_variants(self):
        mcp = json.loads((ROOT / "wizard" / "fixtures" / "sqlite-mcp.json").read_text())
        off = json.loads(
            (ROOT / "wizard" / "fixtures" / "sqlite-no-mcp.json").read_text()
        )
        apache = json.loads(
            (ROOT / "wizard" / "fixtures" / "sqlite-apache.json").read_text()
        )
        self.assertEqual(mcp["db"], "sqlite")
        self.assertIs(mcp["mcp"], True)
        self.assertEqual(off["db"], "sqlite")
        self.assertIs(off["mcp"], False)
        self.assertNotEqual(apache["licence"], "MIT")

    def test_presentation_variants_are_in_dynamic_ci_matrix(self):
        fixtures = {
            path.name: json.loads(path.read_text())
            for path in (ROOT / "wizard/fixtures").glob("*.json")
        }
        variants = {
            (answers.get("ui", "none"), answers.get("mcp_app", False))
            for answers in fixtures.values()
        }
        self.assertTrue(
            {
                ("none", False),
                ("web", False),
                ("web", True),
                ("web-desktop", False),
                ("web-desktop", True),
            }.issubset(variants)
        )
        combined = fixtures["sqlite-ui-desktop-mcp-app.json"]
        self.assertEqual(combined["db"], "sqlite")
        self.assertEqual(combined["ui"], "web-desktop")
        self.assertIs(combined["mcp"], True)
        self.assertIs(combined["mcp_app"], True)
        self.driver.validate_port_map(ROOT, combined)
        workflow = (ROOT / ".github/workflows/template.yml").read_text()
        self.assertIn('pathlib.Path("wizard/fixtures").glob("*.json")', workflow)
        self.assertIn(
            "fixture: ${{ fromJson(needs.fixtures.outputs.names) }}", workflow
        )
        matrix = workflow.split("  generate:", 1)[1].split(
            "  plain-cargo-generate:", 1
        )[0]
        for name in (
            "Install Playwright browser",
            "Build daemon for UI smoke test",
            "UI smoke test",
        ):
            step = matrix.split(f"- name: {name}\n", 1)[1].split("\n      - ", 1)[0]
            self.assertIn("if: contains(matrix.fixture, 'ui')", step)
            self.assertIn("working-directory: ${{ runner.temp }}/app", step)
        self.assertIn('SC_RUNTIME_EPHEMERAL_CI: "1"', matrix)
        self.assertIn("run: npm --prefix ui run test:e2e", matrix)
        self.assertIn("run: bash crates/desktop/tests/native-smoke.sh", matrix)

    def test_schema_invalid_files_are_rejected(self):
        refused = ROOT / "tests" / "fixtures" / "refused"
        for name in (
            "missing-key.json",
            "wrong-type.json",
            "db-outside-enum.json",
            "unknown-key.json",
        ):
            answers = json.loads((refused / name).read_text(encoding="utf-8"))
            self.assertFalse(self.driver.schema_accepts(self.schema, answers), name)

    def test_driver_matches_jsonschema_on_every_fixture(self):
        validator = jsonschema.Draft202012Validator(self.schema)
        paths = sorted((ROOT / "wizard" / "fixtures").glob("*.json"))
        paths += sorted((ROOT / "tests" / "fixtures" / "refused").glob("*.json"))
        self.assertGreaterEqual(len(paths), 7)
        for path in paths:
            answers = json.loads(path.read_text(encoding="utf-8"))
            self.assertEqual(
                self.driver.schema_accepts(self.schema, answers),
                validator.is_valid(answers),
                path.name,
            )


if __name__ == "__main__":
    unittest.main()
