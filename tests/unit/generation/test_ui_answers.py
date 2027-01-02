"""Generated UI answers retain their required defaults and boundaries."""

import fnmatch
import json
import re
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate

ROOT = Path(__file__).resolve().parents[3]


class UiAnswersTests(unittest.TestCase):
    def test_direct_generation_rejects_invalid_mcp_app_combinations(self):
        base = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        for ui, mcp in (("web", False), ("none", True)):
            with (
                self.subTest(ui=ui, mcp=mcp),
                tempfile.TemporaryDirectory() as temporary,
            ):
                answers = base | {"ui": ui, "mcp": mcp, "mcp_app": True}
                if ui == "none":
                    answers.pop("port", None)
                values = driver.write_values(answers)
                try:
                    with self.assertRaises(subprocess.CalledProcessError) as failure:
                        cargo_generate(
                            ROOT,
                            Path(temporary) / "app",
                            answers["project_name"],
                            values,
                        )
                finally:
                    values.unlink()
                self.assertIn(
                    "mcp_app requires mcp and a UI",
                    failure.exception.stdout + failure.exception.stderr,
                )

    def test_setup_owns_required_ui_prebuild(self):
        fixture = ROOT / "wizard/fixtures/sqlite-ui-desktop.json"
        base = json.loads(fixture.read_text())
        for ui, mcp_app, expected in (
            ("web-desktop", False, "just ui-build"),
            ("web-desktop", True, "just ui-build"),
            ("web", True, "just build-view"),
        ):
            with (
                self.subTest(ui=ui, mcp_app=mcp_app),
                tempfile.TemporaryDirectory() as temporary,
            ):
                answers = base | {"ui": ui, "mcp_app": mcp_app}
                project = Path(temporary) / "app"
                values = driver.write_values(answers)
                try:
                    cargo_generate(ROOT, project, answers["project_name"], values)
                finally:
                    values.unlink()
                setup = subprocess.run(
                    ["just", "--dry-run", "setup"],
                    cwd=project,
                    text=True,
                    capture_output=True,
                    check=True,
                )
                self.assertIn("just ui-install", setup.stdout + setup.stderr)
                self.assertIn(expected, setup.stdout + setup.stderr)
                commands = setup.stdout + setup.stderr
                if mcp_app:
                    self.assertLess(
                        commands.index("just build-view"), commands.index("api_bless")
                    )
                if ui == "web-desktop":
                    self.assertLess(
                        commands.index("api_bless"), commands.index("just ui-build")
                    )

    def test_web_ui_raw_source_is_copied_and_templates_are_rendered(self):
        raw_patterns = [
            "vite.view.config.ts",
            "vitest.config.ts",
            "parity.json",
            "tsconfig.json",
            "src/WidgetForm.vue",
            "test/**",
            "scripts/**",
        ]
        cargo = tomllib.loads((ROOT / "template/cargo-generate.toml").read_text())
        self.assertEqual(
            [
                pattern.removeprefix("ui/")
                for pattern in cargo["template"]["exclude"]
                if pattern.startswith("ui/")
            ],
            raw_patterns,
        )
        base = json.loads((ROOT / "wizard/fixtures/sqlite-ui-web.json").read_text())
        for mcp_app, ai in ((False, False), (False, True), (True, False), (True, True)):
            answers = base | {"mcp_app": mcp_app, "ai": ai}
            with (
                self.subTest(mcp_app=mcp_app, ai=ai),
                tempfile.TemporaryDirectory(prefix="ui-copy-") as temporary,
            ):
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
                    if not generated.exists():
                        continue
                    with self.subTest(path=relative.as_posix()):
                        if any(
                            fnmatch.fnmatchcase(relative.as_posix(), pattern)
                            for pattern in raw_patterns
                        ):
                            self.assertEqual(
                                generated.read_bytes(), source.read_bytes()
                            )
                        else:
                            expected = source.read_bytes().replace(
                                b"{{project-name}}", answers["project_name"].encode()
                            )
                            if relative in (
                                Path("src/App.vue"),
                                Path("vite.config.ts"),
                            ):
                                # Render the AI panel and its Vite plugin together.
                                expected = re.sub(
                                    rb"\{% if ai %\}(.*?)\{% endif %\}",
                                    rb"\1" if ai else b"",
                                    expected,
                                    flags=re.DOTALL,
                                )
                            if relative == Path("playwright.config.ts"):
                                expected = expected.replace(
                                    b"{% if mcp_app %}, 'view.spec.ts'{% endif %}",
                                    b", 'view.spec.ts'" if mcp_app else b"",
                                )
                            self.assertEqual(generated.read_bytes(), expected)
                            for delimiter in (b"{{", b"{%", b"{#"):
                                self.assertNotIn(delimiter, generated.read_bytes())
                config = (project / "ui/playwright.config.ts").read_text()
                vite = (project / "ui/vite.config.ts").read_text()
                self.assertEqual("import ui from '@nuxt/ui/vite'" in vite, ai)
                self.assertEqual("ui({ router: false })" in vite, ai)
                self.assertEqual("dedupe: ['vue', '@nuxt/ui']" in vite, ai)
                app = (project / "ui/src/App.vue").read_text()
                self.assertEqual("import { AiPanel }" in app, ai)
                self.assertEqual("<AiPanel" in app, ai)
                selected = (
                    "['smoke.spec.ts', 'view.spec.ts']"
                    if mcp_app
                    else "['smoke.spec.ts']"
                )
                self.assertIn(f"testMatch: {selected}", config)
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
                    contents = [
                        (project / relative).read_bytes() for project in projects
                    ]
                    if relative == Path("crates/daemon/src/lib.rs"):
                        # Only the feature-gated View declaration may vary.
                        for index, answers in enumerate((first, second)):
                            newline = b"\r\n" if b"\r\n" in contents[index] else b"\n"
                            declaration = newline.join(
                                (b'#[cfg(feature = "mcp-app")]', b"pub mod view;", b"")
                            )
                            self.assertEqual(
                                contents[index].count(declaration),
                                int(answers.get("mcp_app", False)),
                            )
                            contents[index] = contents[index].replace(
                                declaration, b"", 1
                            )
                    self.assertEqual(contents[0], contents[1])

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
