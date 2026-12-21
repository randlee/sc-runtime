"""Valid fixtures pass the schema. Refused files fail it."""

import importlib.util
import io
import json
import os
import re
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import jsonschema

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

    def test_presentation_fixtures_cover_supported_variants(self):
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

    def test_template_ui_smoke_steps_are_guarded(self):
        workflow = (ROOT / ".github/workflows/template.yml").read_text()
        generate = workflow.split("\n  generate:\n", 1)[1].split(
            "\n  plain-cargo-generate:\n", 1
        )[0]
        steps = re.split(r"\n      - name: ", generate)
        smoke = None
        for name in (
            "Install Playwright browser",
            "Build daemon for UI smoke test",
            "UI smoke test",
        ):
            with self.subTest(step=name):
                matching = [step for step in steps if step.splitlines()[0] == name]
                self.assertEqual(len(matching), 1, name)
                if name == "UI smoke test":
                    smoke = matching[0]
                self.assertRegex(
                    matching[0], r"if:\s*contains\(matrix\.fixture,\s*['\"]ui['\"]\)"
                )
        if smoke is not None:
            self.assertRegex(smoke, r"SC_RUNTIME_EPHEMERAL_CI:\s*['\"]?1['\"]?(?:\s|$)")

    def test_browser_report_counts_skips_without_claiming_success(self):
        spec = importlib.util.spec_from_file_location(
            "run_generation_e2e", ROOT / "scripts/run_generation_e2e.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        with tempfile.TemporaryDirectory() as temporary:
            report = Path(temporary) / "report.json"
            report.write_text(json.dumps({"stats": {"expected": 2, "skipped": 1}}))
            self.assertEqual(
                module.browser_report(report, "ui.json"),
                "ui.json: 2 passed, 1 skipped; skipped tests were not verified",
            )
            report.write_text(json.dumps({"stats": {"expected": 0, "skipped": 1}}))
            self.assertIn(
                "0 passed, 1 skipped", module.browser_report(report, "ui.json")
            )
            report.write_text(json.dumps({"stats": {"expected": 0, "skipped": 0}}))
            with self.assertRaises(ValueError):
                module.browser_report(report, "ui.json")

    def test_browser_runner_uses_json_and_preserves_ci_markers(self):
        spec = importlib.util.spec_from_file_location(
            "run_generation_e2e_controlled", ROOT / "scripts/run_generation_e2e.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fixtures = root / "wizard/fixtures"
            fixtures.mkdir(parents=True)
            (fixtures / "ui.json").write_text(
                json.dumps({"ui": "web", "project_name": "demo"})
            )
            seen = []

            def controlled_run(args, **kwargs):
                if "test:e2e" in args:
                    seen.append((args, kwargs["env"]))
                    if "--reporter=json" in args:
                        report = Path(kwargs["env"]["PLAYWRIGHT_JSON_OUTPUT_NAME"])
                        report.parent.mkdir(parents=True, exist_ok=True)
                        report.write_text(
                            json.dumps({"stats": {"expected": 1, "skipped": 1}})
                        )

            output = io.StringIO()
            markers = {
                "SC_RUNTIME_EPHEMERAL_CI": "0",
                "GITHUB_ACTIONS": "false",
                "RUNNER_ENVIRONMENT": "local",
            }
            with (
                patch.object(module, "ROOT", root),
                patch.object(module, "SMOKE_FIXTURES", {"ui.json"}),
                patch.object(module.shutil, "which", return_value="node"),
                patch.object(module, "unrendered_files", return_value=[]),
                patch.object(module, "run", side_effect=controlled_run),
                patch.dict(os.environ, markers),
                redirect_stdout(output),
            ):
                module.main()
            self.assertEqual(len(seen), 1)
            self.assertIn("--reporter=json", seen[0][0])
            for key, value in markers.items():
                self.assertEqual(seen[0][1][key], value)
            self.assertIn(
                "1 passed, 1 skipped; skipped tests were not verified",
                output.getvalue(),
            )
            self.assertNotIn("both browser smoke commands passed", output.getvalue())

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
