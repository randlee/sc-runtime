"""Liquid in Rust sources stays under the line budget."""

import tomllib
import unittest
from pathlib import Path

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
                '#[cfg(feature = "mcp")] pub mod mcp;',
                (
                    '#[cfg(feature = "mcp-app")] pub mod view; '
                    "// Embedded MCP App View, present only when the presentation is enabled."
                ),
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
                "ui/*.ts",
                "ui/parity.json",
                "ui/tsconfig.json",
                "ui/src/**",
                "ui/test/**",
                "ui/scripts/**",
            ],
        )
        self.assertEqual(
            cargo["template"]["ignore"],
            ["Cargo.lock", "config/cron.schema.json"],
        )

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
