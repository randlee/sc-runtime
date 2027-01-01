"""Template conditionals stay small and generated files render completely."""

import fnmatch
import json
import shutil
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate
from tests.integration.generation.liquid import remaining_liquid, unrendered_files

ROOT = Path(__file__).resolve().parents[3]


def conditional_lines(text: str) -> list[str]:
    inside = False
    chosen = []
    for line in text.splitlines():
        if "{%" in line or inside:
            chosen.append(line)
        if "{% if" in line or "{% else" in line:
            inside = True
        if "{% endif" in line:
            inside = False
    return chosen


class LiquidTests(unittest.TestCase):
    def test_widget_vue_hint_is_allowed_but_unknown_liquid_is_not(self):
        with tempfile.TemporaryDirectory() as tmp:
            widget = Path(tmp) / "WidgetForm.vue"
            widget.write_text("<li>{{ hint }}</li>")
            self.assertEqual(remaining_liquid(widget, "ui/src/WidgetForm.vue"), [])
            widget.write_text("<li>{{ hint }}</li>{{ unexpected }}")
            self.assertEqual(remaining_liquid(widget, "ui/src/WidgetForm.vue"), ["{{"])

    def test_rust_conditionals_are_small_and_do_not_vary_bodies(self):
        lines = []
        for path in sorted((ROOT / "template").rglob("*.rs")):
            lines.extend(conditional_lines(path.read_text(encoding="utf-8")))
        self.assertLess(len(lines), 10)
        bodies = []
        for line in lines:
            text = line
            while "{%" in text and "%}" in text:
                start = text.index("{%")
                end = text.index("%}", start) + 2
                text = text[:start] + text[end:]
            if text.strip():
                bodies.append(text.strip())
        self.assertEqual(
            bodies,
            [
                "pub mod ai;",
                '#[cfg(feature = "ai")] mod ai;',
                '#[cfg(feature = "ai")] let extensions = ai::extend(extensions);',
                '#[cfg(feature = "mcp")] pub mod mcp;',
                '#[cfg(feature = "ai")] { ai::extend(Vec::new()) } #[cfg(not(feature = "ai"))] { Vec::new() }Vec::new()',
                '#[cfg(feature = "mcp-app")] pub mod view;',
                '#[cfg(feature = "ai")] pub mod ai;',
            ],
        )

    def test_whole_file_differences_are_ignored(self):
        cargo = tomllib.loads(
            (ROOT / "template" / "cargo-generate.toml").read_text(encoding="utf-8")
        )
        ignored = cargo["conditional"]["mcp == false"]["ignore"]
        self.assertIn("crates/daemon/src/mcp.rs", ignored)
        self.assertIn("crates/cli/tests/widget_mcp.rs", ignored)
        icons = [
            f"crates/desktop/icons/icon.{extension}"
            for extension in ("png", "ico")
            if (ROOT / "template" / f"crates/desktop/icons/icon.{extension}").is_file()
        ]
        self.assertEqual(
            cargo["template"]["exclude"],
            [
                "AGENTS.md.j2",
                "CLAUDE.md.j2",
                *icons,
                "ui/vite.view.config.ts",
                "ui/vitest.config.ts",
                "ui/parity.json",
                "ui/tsconfig.json",
                "ui/src/WidgetForm.vue",
                "ui/test/**",
                "ui/scripts/**",
            ],
        )
        self.assertEqual(
            cargo["template"]["ignore"],
            [
                "Cargo.lock",
                "api/openapi.json",
                "api/mcp-tools.json",
                "config/cron.schema.json",
                "tools/bin",
            ],
        )

    def test_exclusions_do_not_copy_liquid_without_rendering(self):
        template = ROOT / "template"
        cargo = tomllib.loads((template / "cargo-generate.toml").read_text())
        files = [path for path in template.rglob("*") if path.is_file()]
        for pattern in cargo["template"]["exclude"]:
            matches = [
                path
                for path in files
                if fnmatch.fnmatchcase(path.relative_to(template).as_posix(), pattern)
            ]
            self.assertTrue(matches, pattern)
            for path in matches:
                relative = path.relative_to(template).as_posix()
                with self.subTest(pattern=pattern, path=relative):
                    self.assertEqual(remaining_liquid(path, relative), [])

    def test_installed_binary_in_template_tools_bin_is_not_rendered(self):
        with tempfile.TemporaryDirectory(prefix="runtime-tools-bin-ignore-") as tmp:
            base = Path(tmp)
            source = base / "source"
            source.mkdir()
            shutil.copytree(
                ROOT / "template",
                source / "template",
                ignore=shutil.ignore_patterns(
                    "target", "node_modules", "__pycache__", "dist"
                ),
            )
            binary = source / "template" / "tools" / "bin" / "tbls"
            binary.parent.mkdir(parents=True, exist_ok=True)
            binary.write_bytes(b"\x00\xff{{invalid-liquid-bytes}}")

            fixture = ROOT / "wizard" / "fixtures" / "sqlite-no-mcp.json"
            answers = driver.validate(
                driver.load_schema(ROOT),
                json.loads(fixture.read_text(encoding="utf-8")),
            )
            values = driver.write_values(answers)
            destination = base / "generated"
            try:
                cargo_generate(source, destination, "tools-bin-ignore-probe", values)
            finally:
                values.unlink()

            self.assertFalse((destination / "tools" / "bin").exists())

    def test_all_fixture_outputs_render_liquid_outside_deliberately_raw_files(self):
        schema = driver.load_schema(ROOT)
        for fixture in sorted((ROOT / "wizard/fixtures").glob("*.json")):
            with (
                self.subTest(fixture=fixture.name),
                tempfile.TemporaryDirectory() as tmp,
            ):
                answers = driver.validate(schema, json.loads(fixture.read_text()))
                values = driver.write_values(answers)
                dest = Path(tmp) / answers["project_name"]
                try:
                    cargo_generate(ROOT, dest, answers["project_name"], values)
                finally:
                    values.unlink()
                self.assertEqual(unrendered_files(dest), [])
                config = dest / "ui/playwright.config.ts"
                if config.is_file():
                    expected = (
                        "['smoke.spec.ts', 'view.spec.ts']"
                        if answers.get("mcp_app")
                        else "['smoke.spec.ts']"
                    )
                    self.assertIn(f"testMatch: {expected}", config.read_text())

    def test_ui_entry_html_only_renders_project_name(self):
        entries = sorted((ROOT / "template/ui").glob("*.html"))
        self.assertTrue(entries)
        for path in entries:
            with self.subTest(path=path.name):
                text = path.read_text()
                self.assertLessEqual(text.count("{{project-name}}"), 1)
                remainder = text.replace("{{project-name}}", "")
                for delimiter in ("{{", "}}", "{%", "%}"):
                    self.assertNotIn(delimiter, remainder)


if __name__ == "__main__":
    unittest.main()
