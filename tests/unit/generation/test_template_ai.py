"""Generated template boundaries for the optional AI feature."""

import importlib.util
import json
import os
import subprocess
import tempfile
import tomllib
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


class TemplateAiGenerationTests(unittest.TestCase):
    def generate(self, fixture_name):
        generator = driver()
        answers = generator.validate(
            generator.load_schema(ROOT),
            generator.load_json(ROOT / "wizard" / "fixtures" / fixture_name),
        )
        temp = tempfile.TemporaryDirectory(prefix="sc-runtime-ai-template-")
        self.addCleanup(temp.cleanup)
        destination = Path(temp.name) / "app"
        values = generator.write_values(answers)
        self.addCleanup(values.unlink, missing_ok=True)
        generator.cargo_generate(ROOT, destination, answers["project_name"], values)
        if answers.get("ai"):
            manifest = destination / "Cargo.toml"
            manifest.write_text(
                manifest.read_text()
                + f'\n[patch.crates-io]\nsc-ai = {{ path = "{ROOT / "crates/sc-ai"}" }}\n',
                encoding="utf-8",
            )
        package = f"{answers['project_name']}-daemon"
        result = subprocess.run(
            ["cargo", "tree", "-p", package, "--depth", "0"],
            cwd=destination,
            env={
                **os.environ,
                "SC_RUNTIME_GENERATED_TARGET_DIR": str(ROOT / "target" / "generated"),
                "CARGO_TARGET_DIR": str(
                    ROOT / "target" / "generated" / "compile-cache"
                ),
                "CARGO_BUILD_JOBS": "4",
            },
            check=False,
            stdin=subprocess.DEVNULL,
        )
        self.assertEqual(result.returncode, 0)
        return destination

    def check_generated_project(self, app, ai):
        generator = driver()
        generator.apply_checkout_patch(app, ROOT)
        target_root = Path(
            os.environ.get(
                "SC_RUNTIME_GENERATED_TARGET_DIR", ROOT / "target" / "generated"
            )
        )
        result = subprocess.run(
            [
                "cargo",
                "check",
                "-p",
                "widget-app-daemon",
                "-p",
                "widget-app-cli",
                "--all-targets",
            ],
            cwd=app,
            env={
                **os.environ,
                "SC_RUNTIME_GENERATED_TARGET_DIR": str(target_root),
                "CARGO_TARGET_DIR": str(
                    target_root
                    / (
                        "compile-cache-template-ai"
                        if ai
                        else "compile-cache-template-noai"
                    )
                ),
                "CARGO_BUILD_JOBS": "4",
            },
            check=False,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_ai_disabled_ignore_entries_name_existing_template_files(self):
        config = tomllib.loads((ROOT / "template/cargo-generate.toml").read_text())
        paths = config["conditional"]["ai == false"]["ignore"]
        for path in paths:
            with self.subTest(path=path):
                self.assertTrue((ROOT / "template" / path).is_file())

    def test_without_ai_excludes_the_dependency_routes_config_and_ui(self):
        app = self.generate("sqlite-ui-web.json")
        daemon_manifest = (app / "crates/daemon/Cargo.toml").read_text()
        workspace_manifest = (app / "Cargo.toml").read_text()
        package = json.loads((app / "ui/package.json").read_text())
        config = json.loads((app / "config/default.json").read_text())

        self.assertNotIn("sc-ai", daemon_manifest + workspace_manifest)
        self.assertNotIn('name = "sc-ai"', (app / "Cargo.lock").read_text())
        self.assertFalse((app / "crates/daemon/src/ai.rs").exists())
        self.assertFalse((app / "crates/api-types/src/ai.rs").exists())
        self.assertNotIn("ai", config)
        self.assertNotIn("@nuxt/ui", package.get("dependencies", {}))
        self.assertNotIn("/ai/", (app / "crates/daemon/src/routes.rs").read_text())
        self.check_generated_project(app, ai=False)

    def test_with_ai_includes_the_panel_store_and_operation_routes(self):
        app = self.generate("sqlite-ai.json")
        daemon_manifest = (app / "crates/daemon/Cargo.toml").read_text()
        workspace_manifest = (app / "Cargo.toml").read_text()
        package = json.loads((app / "ui/package.json").read_text())
        config = json.loads((app / "config/default.json").read_text())

        self.assertIn("sc-ai", daemon_manifest + workspace_manifest)
        self.assertIn('name = "sc-ai"', (app / "Cargo.lock").read_text())
        self.assertIn('features = ["ollama"]', workspace_manifest)
        self.assertIn("@nuxt/ui", package["dependencies"])
        app_source = (app / "ui/src/App.vue").read_text()
        self.assertIn("AiPanel", app_source)
        self.assertIn("@synaptic-canvas/runtime-ui/ai", app_source)
        self.assertIn("ai", config)
        self.assertTrue((app / "crates/store-sqlite/migrations/0002_ai.sql").is_file())
        ops = (app / "crates/daemon/src/ops.rs").read_text()
        self.assertIn("ai.create", ops)
        self.assertIn("AI_EVENTS_AFTER", ops)
        self.assertIn("doctors.add_to", ops)
        self.assertIn(
            "/ai/sessions/{session_id}/events",
            (app / "crates/daemon/src/ai.rs").read_text(),
        )
        self.check_generated_project(app, ai=True)


if __name__ == "__main__":
    unittest.main()
