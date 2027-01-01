"""Schema validity and fixture acceptance."""

import importlib.util
import json
import jsonschema
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def driver():
    spec = importlib.util.spec_from_file_location(
        "new_project", ROOT / "scripts" / "new_project.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class SchemaTests(unittest.TestCase):
    def test_schema_matches_its_meta_schema(self):
        schema = load_json(ROOT / "wizard" / "answers.schema.json")
        self.assertEqual(
            schema["$schema"], "https://json-schema.org/draft/2020-12/schema"
        )
        self.assertEqual(schema["x-schema-version"], 4)
        jsonschema.Draft202012Validator.check_schema(schema)
        self.assertEqual(
            schema["properties"]["db"]["enum"],
            ["none", "sqlite", "postgres", "mysql", "sqlite-postgres", "sqlite-mysql"],
        )
        self.assertEqual(
            sorted(schema["properties"]),
            [
                "ai",
                "cron",
                "db",
                "licence",
                "mcp",
                "mcp_app",
                "port",
                "project_name",
                "script_endpoints",
                "ui",
            ],
        )
        self.assertTrue(schema["properties"]["script_endpoints"]["default"])
        self.assertNotIn("x-v01-reserved", json.dumps(schema))

    def test_cron_requires_sqlite_layout(self):
        schema = load_json(ROOT / "wizard" / "answers.schema.json")
        for db in ("none", "postgres", "mysql"):
            with self.subTest(db=db):
                self.assertFalse(
                    jsonschema.Draft202012Validator(schema).is_valid(
                        {"project_name": "example", "db": db, "mcp": True, "cron": True}
                    )
                )

    def test_ai_requires_a_database(self):
        schema = load_json(ROOT / "wizard" / "answers.schema.json")
        validator = jsonschema.Draft202012Validator(schema)
        invalid = {"project_name": "example", "db": "none", "mcp": True, "ai": True}
        valid = {"project_name": "example", "db": "sqlite", "mcp": True, "ai": True}
        self.assertFalse(validator.is_valid(invalid))
        self.assertTrue(validator.is_valid(valid))

    def test_fixtures_match_schema(self):
        schema = load_json(ROOT / "wizard" / "answers.schema.json")
        validator = jsonschema.Draft202012Validator(schema)
        for fixture in (ROOT / "wizard" / "fixtures").glob("*.json"):
            with self.subTest(fixture=fixture.name):
                answers = load_json(fixture)
                validator.validate(answers)
                self.assertIs(
                    answers.get("script_endpoints", True),
                    fixture.name != "sqlite-no-scripts.json",
                )

    def test_driver_has_no_option_list(self):
        source = (ROOT / "scripts" / "new_project.py").read_text(encoding="utf-8")
        self.assertNotIn('["sqlite"', source)
        self.assertNotIn('["postgres"', source)
        self.assertNotIn('["db", "mcp"', source)
        self.assertNotIn("wyvern", source.lower())
        self.assertNotIn("/sc-compose", source)
        self.assertNotIn("sys.stdin", source)


if __name__ == "__main__":
    unittest.main()
