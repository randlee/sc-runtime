"""Generated shared hook policy, administrator defaults and checked example."""

import io
import json
import runpy
import tempfile
import tomllib
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

import jsonschema

from tests.integration.generation.generate_owned import cargo_generate, run_generation

ROOT = Path(__file__).resolve().parents[3]
# Discovery imports these suites as top-level modules. Resolve the sibling by
# file so an installed package named `tests` cannot shadow this checkout.
render_default = runpy.run_path(str(Path(__file__).with_name("test_cron_schema.py")))[
    "render_default"
]


class CronEnvironmentTests(unittest.TestCase):
    def test_production_mcp_composition_with_cron_enabled(self):
        driver = runpy.run_path(str(ROOT / "scripts/new_project.py"))
        with tempfile.TemporaryDirectory(prefix="cron-mcp-service-") as temporary:
            base = Path(temporary)
            values = base / "values.toml"
            values.write_text(
                '[values]\ndb="sqlite"\nmcp=true\ncron=true\nlicence="MIT"\n',
                encoding="utf-8",
            )
            app = base / "app"
            cargo_generate(ROOT, app, "cron-mcp-service", values)
            driver["apply_checkout_patch"](app, ROOT)
            result = run_generation(
                [
                    "cargo",
                    "test",
                    "-p",
                    "cron-mcp-service-cli",
                    "--test",
                    "widget_mcp",
                    "--all-features",
                    "--features",
                    "daemon/cron",
                ],
                cwd=app,
                timeout=900,
                check=False,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertRegex(result.stdout, r"test result: ok\. [1-9][0-9]* passed")
            daemon = run_generation(
                ["cargo", "test", "-p", "cron-mcp-service-daemon", "--lib"],
                cwd=app,
                timeout=900,
                check=False,
                text=True,
                capture_output=True,
            )
            self.assertEqual(daemon.returncode, 0, daemon.stdout + daemon.stderr)
            self.assertRegex(daemon.stdout, r"test result: ok\. [1-9][0-9]* passed")

    def test_cron_requires_sqlite_layout_in_answers_schema(self):
        driver = runpy.run_path(str(ROOT / "scripts/new_project.py"))
        schema = json.loads((ROOT / "wizard/answers.schema.json").read_text())
        accepted_dbs = ("sqlite", "sqlite-postgres", "sqlite-mysql")
        for db in accepted_dbs:
            with self.subTest(db=db):
                answers = {
                    "project_name": "cron_app",
                    "db": db,
                    "mcp": False,
                    "cron": True,
                    "ui": "none",
                    "mcp_app": False,
                }
                self.assertEqual(
                    driver["validate"](schema, answers),
                    # Phase N 4.1 / D17: enabling cron does not opt into AI.
                    {
                        **answers,
                        "licence": "MIT",
                        "script_endpoints": True,
                        "ai": False,
                    },
                )

        rejected = ("none", "postgres", "mysql", None)
        for index, db in enumerate(rejected):
            with self.subTest(db=db):
                answers = {
                    "project_name": f"no_sqlite_{index}",
                    "mcp": False,
                    "cron": True,
                    "ui": "none",
                    "mcp_app": False,
                }
                if db is not None:
                    answers["db"] = db
                with tempfile.TemporaryDirectory(
                    prefix="cron-needs-sqlite-"
                ) as directory:
                    root = Path(directory)
                    answers_file = root / "answers.json"
                    answers_file.write_text(json.dumps(answers), encoding="utf-8")
                    destination = root / "app"
                    stderr = io.StringIO()
                    with (
                        redirect_stderr(stderr),
                        self.assertRaises(SystemExit) as caught,
                    ):
                        driver["generate"](destination, answers_file, release=False)
                    self.assertEqual(caught.exception.code, 1)
                    self.assertIn("GEN.SCHEMA_INVALID", stderr.getvalue())
                    self.assertFalse(destination.exists())

    def test_cron_defaults_limit_environment_and_log_level(self):
        schema = json.loads((ROOT / "template/config/cron.schema.json").read_text())
        validator = jsonschema.Draft202012Validator(schema)
        default_environment = {"allow_process": ["PATH", "HOME"]}
        for db in (
            "none",
            "sqlite",
            "postgres",
            "mysql",
            "sqlite-postgres",
            "sqlite-mysql",
        ):
            config = render_default(db)
            validator.validate(config)
            self.assertEqual(config["cron"]["environment"], default_environment)
            self.assertEqual(config["cron"]["log_level"], "all")
            self.assertEqual(config["cron"]["max_schedule_rows"], 10)
        for level in ("all", "errors", "off"):
            validator.validate({"cron": {"log_level": level}})
        with self.assertRaises(jsonschema.ValidationError):
            validator.validate({"cron": {"log_level": "debug"}})
        with self.assertRaises(jsonschema.ValidationError):
            validator.validate(
                {"cron": {"environment": {"allow_process": ["bad-name"]}}}
            )

    def test_scheduler_database_schema_rejects_separate_database_paths(self):
        schema = json.loads((ROOT / "template/config/cron.schema.json").read_text())
        validator = jsonschema.Draft202012Validator(schema)
        for path in (
            "cron.db",
            "schedules/cron.db",
            "/outside.db",
            "../outside.db",
            "nested/../../outside.db",
            r"C:\outside.db",
            r"\\server\share\outside.db",
        ):
            with self.subTest(path=path), self.assertRaises(jsonschema.ValidationError):
                validator.validate({"cron": {"database_path": path}})

    def test_cron_wiring_is_optional_until_enabled(self):
        self.assertTrue((ROOT / "template/crates/daemon/src/cron.rs").exists())
        manifest = (ROOT / "template/crates/daemon/Cargo.toml").read_text()
        self.assertIn('cron = ["dep:sc-cron",', manifest)
        self.assertIn("sc-cron = { workspace = true, optional = true }", manifest)
        self.assertIn("\ntokio-util.workspace = true\n", manifest)
        self.assertNotIn('"dep:tokio-util"', manifest)
        self.assertIn(
            'default = [{% if script_endpoints %}"scripts", {% endif %}'
            '"general-db"{% if cron %}, "cron"{% endif %}'
            '{% if mcp %}, "mcp"{% endif %}'
            '{% if ai %}, "ai"{% endif %}'
            '{% if ui == "web-desktop" %}, "ui-desktop"{% endif %}'
            '{% if mcp_app %}, "mcp-app"{% endif %}]',
            manifest,
        )
        source = (ROOT / "template/crates/daemon/src/cron.rs").read_text()
        self.assertIn('"PATH".to_owned()', source)
        self.assertIn('"HOME".to_owned()', source)
        self.assertNotIn("std::env::vars()", source)

    def test_rendered_cron_and_ai_defaults_are_independent(self):
        driver = runpy.run_path(str(ROOT / "scripts/new_project.py"))
        fixture = json.loads((ROOT / "wizard/fixtures/sqlite-ai.json").read_text())
        for cron, ai, defaults in (
            (False, False, ["scripts", "general-db", "mcp"]),
            (False, True, ["scripts", "general-db", "mcp", "ai"]),
            (True, False, ["scripts", "general-db", "cron", "mcp"]),
            (True, True, ["scripts", "general-db", "cron", "mcp", "ai"]),
        ):
            with self.subTest(cron=cron, ai=ai), tempfile.TemporaryDirectory() as tmp:
                answers = driver["validate"](
                    driver["load_schema"](ROOT), fixture | {"cron": cron, "ai": ai}
                )
                values = driver["write_values"](answers)
                self.addCleanup(values.unlink, missing_ok=True)
                app = Path(tmp) / "app"
                cargo_generate(ROOT, app, answers["project_name"], values)
                manifest = tomllib.loads((app / "crates/daemon/Cargo.toml").read_text())
                self.assertEqual(manifest["features"]["default"], defaults)

    def test_checked_example_receives_identity_team_clear_reference_dotenv_without_render_helper(
        self,
    ):
        calls = []

        def cli(command, args):
            calls.append((command, args))
            return {"stdout": "recorded", "stderr": "", "exit_code": 0}

        # This fixture contains no real secret. Runtime integration tests execute
        # the same source through Monty with typed policy and a recording resolver.
        with patch.dict(
            "os.environ",
            {
                "ATM_IDENTITY": "planner-7",
                "ATM_TEAM": "runtime",
                "OTHER_API_KEY": "recording-reference",
                "AGENT_MODE": "recording",
            },
            clear=True,
        ):
            namespace = runpy.run_path(
                str(ROOT / "template/examples/monty/cron.py"),
                init_globals={"sc_compose_run": cli, "atm_run": cli},
            )
            hook = {
                "protocol": "sc-cron.hook.v1",
                "event": "cron.tick",
                "schedule": "example",
                "payload": {
                    "identity": "planner-7",
                    "team": "runtime",
                    "compose_args": ["--root", "/templates", "--file", "note.j2"],
                },
                "deadline": "2026-11-01T00:00:00Z",
            }
            self.assertEqual(namespace["INITIAL_IDENTITY"], "planner-7")
            self.assertEqual(namespace["cron_stop"](hook)["action"], "continue")
            self.assertIsNone(namespace["cron_tick"](hook))
        self.assertEqual(
            calls, [("render", hook["payload"]["compose_args"]), ("agent", ["list"])]
        )
        source = (ROOT / "template/examples/monty/cron.py").read_text()
        self.assertNotIn("render_template", source)
        doc = (ROOT / "docs/sc-cron/monty-generated-example.md").read_text()
        for token in (
            "RecordingResolver",
            ".with_environment(",
            '.set("ATM_IDENTITY"',
            '.set("ATM_TEAM"',
            '.clear("OPENAI_API_KEY"',
            '.reference("OTHER_API_KEY"',
            ".dotenv(",
            "CronServices",
            "open_scheduler",
            "[REDACTED_ENV]",
        ):
            self.assertIn(token, doc)


if __name__ == "__main__":
    unittest.main()
