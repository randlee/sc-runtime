"""Generated UI answers retain their required defaults and boundaries."""

import json
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate

ROOT = Path(__file__).resolve().parents[3]


class UiAnswersTests(unittest.TestCase):
    def test_web_ui_source_is_copied_without_liquid_substitution(self):
        answers = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        with tempfile.TemporaryDirectory(prefix="ui-copy-") as temporary:
            project = Path(temporary) / "app"
            values = driver.write_values(answers)
            try:
                cargo_generate(ROOT, project, answers["project_name"], values)
            finally:
                values.unlink()
            template_ui = ROOT / "template/ui"
            for source in template_ui.rglob("*"):
                if not source.is_file() or source.name == "package.json":
                    continue
                relative = source.relative_to(template_ui)
                if len(relative.parts) == 1 and relative.suffix == ".html":
                    continue
                generated = project / "ui" / relative
                if generated.exists():
                    self.assertEqual(
                        generated.read_bytes(), source.read_bytes(), str(relative)
                    )
            self.assertIn(
                "{{ widget.id }}", (project / "ui/src/WidgetForm.vue").read_text()
            )
            self.assertIn(
                "<title>widget-app</title>", (project / "ui/index.html").read_text()
            )
            package = json.loads((project / "ui/package.json").read_text())
            self.assertNotIn("@tauri-apps/api", package["dependencies"])

    def test_parity_is_selected_only_for_ui_with_mcp(self):
        base = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        for ui, mcp in (("none", True), ("web", False), ("web", True)):
            with (
                self.subTest(ui=ui, mcp=mcp),
                tempfile.TemporaryDirectory(prefix="parity-selection-") as temporary,
            ):
                answers = base | {"ui": ui, "mcp": mcp}
                if ui == "none":
                    del answers["port"]
                project = Path(temporary) / "app"
                values = driver.write_values(answers)
                try:
                    cargo_generate(ROOT, project, answers["project_name"], values)
                finally:
                    values.unlink()
                selected = ui != "none" and mcp
                self.assertEqual(
                    (project / "crates/daemon/tests/parity.rs").exists(), selected
                )
                lint = tomllib.loads((project / "sc-lint.toml").read_text())
                steps = {step["name"]: step for step in lint["tool"]["sc-lint"]["test"]}
                self.assertEqual("parity" in steps, selected)
                if selected:
                    self.assertEqual(
                        steps["parity"]["command"],
                        [
                            "cargo",
                            "test",
                            "-p",
                            "widget-app-daemon",
                            "--test",
                            "parity",
                        ],
                    )

    def compare_variants(self, first, second):
        with tempfile.TemporaryDirectory(prefix="ui-variants-") as temporary:
            root = Path(temporary)
            projects = []
            for index, answers in enumerate((first, second)):
                project = root / str(index)
                values = driver.write_values(answers)
                try:
                    cargo_generate(ROOT, project, answers["project_name"], values)
                finally:
                    values.unlink()
                projects.append(project)
                self.assertEqual(
                    (project / "ui").is_dir(), answers.get("ui", "none") != "none"
                )
                self.assertEqual(
                    (project / "crates/daemon/src/view.rs").is_file(),
                    answers.get("mcp_app", False),
                )
            files = [
                {
                    path.relative_to(project)
                    for path in project.rglob("*")
                    if path.is_file()
                }
                for project in projects
            ]
            exceptions = {
                Path("Cargo.toml"),
                Path("Cargo.lock"),
                Path("crates/daemon/Cargo.toml"),
                Path("config/default.json"),
                Path("Justfile"),
                Path("sc-lint.toml"),
            }
            for relative in sorted(files[0] & files[1] - exceptions):
                if relative.parts[0] == "ui":
                    continue
                with self.subTest(path=str(relative)):
                    self.assertEqual(
                        (projects[0] / relative).read_bytes(),
                        (projects[1] / relative).read_bytes(),
                    )

    def test_common_files_do_not_change_with_ui(self):
        answers = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        no_ui = {key: value for key, value in answers.items() if key != "port"}
        self.compare_variants(no_ui | {"ui": "none"}, answers)

    def test_common_files_do_not_change_with_mcp_app(self):
        answers = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        self.compare_variants(answers, answers | {"mcp_app": True})

    def test_schema_rejects_invalid_ui_mcp_app_and_port(self):
        schema = json.loads((ROOT / "wizard/answers.schema.json").read_text())
        valid = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        self.assertTrue(driver.schema_accepts(schema, valid))
        for update in (
            {"ui": "mobile"},
            {"ui": 1},
            {"mcp_app": "true"},
            {"mcp_app": True, "mcp": False},
            {"mcp_app": True, "ui": "none"},
            {"ui": "none"},
            {"port": 1023},
            {"port": 65536},
            {"port": "45871"},
        ):
            with self.subTest(update=update):
                self.assertFalse(driver.schema_accepts(schema, valid | update))
        missing_port = {key: value for key, value in valid.items() if key != "port"}
        self.assertFalse(driver.schema_accepts(schema, missing_port))
        missing_ui = {key: value for key, value in valid.items() if key != "ui"}
        self.assertFalse(driver.schema_accepts(schema, missing_ui))

    def test_none_and_mcp_fixtures_have_no_ui_or_desktop(self):
        for name in ("none.json", "sqlite-mcp.json", "sqlite-no-mcp.json"):
            with (
                self.subTest(fixture=name),
                tempfile.TemporaryDirectory(prefix="ui-absent-") as temporary,
            ):
                answers = json.loads((ROOT / "wizard/fixtures" / name).read_text())
                project = Path(temporary) / "app"
                values = driver.write_values(answers)
                try:
                    cargo_generate(ROOT, project, answers["project_name"], values)
                finally:
                    values.unlink()
                self.assertFalse((project / "ui").exists())
                self.assertFalse((project / "crates/desktop").exists())
                self.assertFalse((project / "crates/daemon/src/view.rs").exists())

    def test_web_default_config_contains_endpoint_and_loopback_hosts(self):
        answers = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        with tempfile.TemporaryDirectory(prefix="ui-defaults-") as temporary:
            project = Path(temporary) / "app"
            values = driver.write_values(answers)
            try:
                cargo_generate(ROOT, project, answers["project_name"], values)
            finally:
                values.unlink()
            config = json.loads((project / "config/default.json").read_text())
            self.assertEqual(config["endpoint"], f"tcp:127.0.0.1:{answers['port']}")
            self.assertEqual(
                config["allowed_hosts"], ["localhost", "127.0.0.1", "[::1]"]
            )


if __name__ == "__main__":
    unittest.main()
