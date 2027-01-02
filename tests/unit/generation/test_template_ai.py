"""Generated template boundaries for the optional AI feature."""

import http.client
import importlib.util
import json
import os
import queue
import re
import subprocess
import tempfile
import threading
import tomllib
import unittest
from pathlib import Path

from tests.integration.generation.generate_owned import cargo_generate, run_generation
from tests.integration.generation.owned_process import HANG_GUARD, tool_environment

AI_OPS = {"create", "send", "stop", "decide", "events_after", "profiles"}
ROOT = Path(__file__).resolve().parents[3]


def driver():
    spec = importlib.util.spec_from_file_location(
        "new_project", ROOT / "scripts" / "new_project.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class TemplateAiGenerationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="sc-runtime-ai-template-")
        self.addCleanup(temporary.cleanup)
        self.app = Path(temporary.name) / "app"
        target = Path(
            os.environ.get("SC_RUNTIME_GENERATED_TARGET_DIR")
            or ROOT / "target/generated"
        )
        target.mkdir(parents=True, exist_ok=True)
        private = tempfile.TemporaryDirectory(prefix="template-ai-", dir=target)
        self.addCleanup(private.cleanup)
        self.target = Path(private.name).resolve()
        self.env = tool_environment() | {
            "SC_RUNTIME_GENERATED_TARGET_DIR": str(self.target),
            "CARGO_BUILD_JOBS": "4",
            "CARGO_PROFILE_DEV_DEBUG": "0",
        }

    def command(self, *args):
        try:
            result = run_generation(
                list(args),
                cwd=self.app,
                env=self.env,
                timeout=HANG_GUARD,
                stdin=subprocess.DEVNULL,
            )
        except subprocess.TimeoutExpired as error:
            self.fail(f"HANG running {args}: {error.stdout} {error.stderr}")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def render(self, answers):
        values = driver().write_values(answers)
        self.addCleanup(values.unlink, missing_ok=True)
        try:
            cargo_generate(
                ROOT,
                self.app,
                answers["project_name"],
                values,
                env=self.env,
                timeout=HANG_GUARD,
            )
        except subprocess.TimeoutExpired as error:
            self.fail(f"HANG generating {answers}: {error.stderr}")

    def test_hook_rejects_ai_without_db_when_schema_is_bypassed(self):
        # Invoke cargo-generate directly so schema rejection cannot satisfy REQ-RUN-0718.
        answers = json.loads((ROOT / "wizard/fixtures/sqlite-ai.json").read_text())
        with self.assertRaises(subprocess.CalledProcessError) as raised:
            self.render(answers | {"db": "none"})
        message = raised.exception.stdout + raised.exception.stderr
        self.assertIn("ai=true requires a database; db=none is unsupported", message)

    def generate(self, fixture_name, overrides=None):
        generator = driver()
        answers = generator.validate(
            generator.load_schema(ROOT),
            generator.load_json(ROOT / "wizard" / "fixtures" / fixture_name)
            | (overrides or {}),
        )
        self.render(answers)
        # A newly rendered workspace has no lockfile. Resolve once before
        # adding checkout overrides, which also list unused SDK crates.
        if answers["ai"]:
            with (self.app / "Cargo.toml").open("a", encoding="utf-8") as manifest:
                manifest.write(
                    f"\n[patch.crates-io]\nsc-ai = {{ path = {json.dumps(str(ROOT / 'crates/sc-ai'))} }}\n"
                )
        self.command("cargo", "generate-lockfile")
        self.command(
            "cargo", "tree", "--locked", "-p", "widget-app-daemon", "--depth", "0"
        )
        return self.app

    def check_generated_project(self, app, ai):
        driver().apply_checkout_patch(app, ROOT)
        self.command("cargo", "generate-lockfile")
        self.command(
            "cargo",
            "check",
            "--locked",
            "-p",
            "widget-app-daemon",
            "-p",
            "widget-app-cli",
            "--all-targets",
        )
        self.command(
            "cargo",
            "run",
            "--locked",
            "-p",
            "widget-app-daemon",
            "--example",
            "api_bless",
            "--",
            "--if-missing",
        )
        paths = json.loads((app / "api/openapi.json").read_text())["paths"]
        self.assertIn("/ops/widget.create", paths)
        tools = {
            tool["name"]
            for tool in json.loads((app / "api/mcp-tools.json").read_text())
        }
        self.assertIn("widget_create", tools)
        self.assertEqual(
            {name for name in tools if name.startswith("ai_")},
            {f"ai_{op}" for op in AI_OPS} if ai else set(),
        )
        if ai:
            for op in AI_OPS:
                self.assertIn("post", paths[f"/ops/ai.{op}"])
        else:
            self.assertFalse(
                [path for path in paths if path.startswith(("/ai/", "/ops/ai."))]
            )
        self.command("npm", "--prefix", "ui", "install", "--no-audit", "--no-fund")
        packages = json.loads((app / "ui/package-lock.json").read_text())["packages"]
        self.assertIn("node_modules/vue", packages)
        if not ai:
            self.assertFalse(
                [
                    name
                    for name in packages
                    if name.endswith("node_modules/@nuxt/ui") or "chat-ui" in name
                ]
            )
            return
        version = packages["node_modules/@nuxt/ui"]["version"]
        self.assertEqual(
            version,
            json.loads((app / "ui/package.json").read_text())["dependencies"][
                "@nuxt/ui"
            ],
        )
        self.command("npm", "--prefix", "ui", "run", "generate:types")
        self.command("npm", "--prefix", "ui", "run", "build")
        self.command(
            "cargo",
            "build",
            "--locked",
            "-p",
            "widget-app-daemon",
            "--bin",
            "widget-app-daemon",
        )
        self.check_live_panel()
        print(f"sqlite-ai generated panel tested with @nuxt/ui {version}", flush=True)

    def check_live_panel(self):
        app = self.app
        binary = (
            self.target
            / "debug"
            / ("widget-app-daemon.exe" if os.name == "nt" else "widget-app-daemon")
        )
        (app / "config/local.json").write_text(json.dumps({"instance_root": str(app)}))
        ready = queue.Queue()
        with subprocess.Popen(
            [str(binary), "--endpoint", "tcp:127.0.0.1:0"],
            cwd=app,
            env=tool_environment(),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        ) as child:

            def read_bound():
                for line in child.stdout:
                    if line.startswith("listening on http://127.0.0.1:"):
                        ready.put(line.strip().rsplit(":", 1)[1])
                    else:
                        print(line, end="")
                ready.put(None)

            reader = threading.Thread(target=read_bound)
            reader.start()
            try:
                try:
                    port = ready.get(timeout=HANG_GUARD)
                except queue.Empty:
                    self.fail("HANG waiting for generated daemon bound endpoint")
                self.assertIsNotNone(port, "generated daemon exited before binding")

                def get(path):
                    client = http.client.HTTPConnection(
                        "127.0.0.1", int(port), timeout=HANG_GUARD
                    )
                    try:
                        client.request("GET", path)
                        response = client.getresponse()
                        self.assertEqual(response.status, 200, path)
                        return response.read()
                    finally:
                        client.close()

                paths = json.loads(get("/openapi.json"))["paths"]
                for op in AI_OPS:
                    self.assertIn("post", paths[f"/ops/ai.{op}"])
                index = get("/").decode()
                script = re.search(r'src="(/assets/[^"]+\.js)"', index)
                self.assertIsNotNone(script, index)
                self.assertIn(b"sc-ai-panel", get(script.group(1)))
            finally:
                child.kill()
                child.wait(timeout=HANG_GUARD)
                reader.join(timeout=HANG_GUARD)
                self.assertFalse(reader.is_alive(), "HANG draining daemon output")

    def test_ai_disabled_ignore_entries_name_existing_template_files(self):
        config = tomllib.loads((ROOT / "template/cargo-generate.toml").read_text())
        paths = config["conditional"]["ai == false"]["ignore"]
        for path in paths:
            with self.subTest(path=path):
                self.assertTrue((ROOT / "template" / path).is_file())

    def test_schema_snapshots_follow_ai_and_selected_engines(self):
        generator = driver()
        base = generator.load_json(ROOT / "wizard/fixtures/sqlite-ai.json")
        for database, engines in (
            ("sqlite", ("sqlite",)),
            ("postgres", ("postgres",)),
            ("mysql", ("mysql",)),
            ("sqlite-postgres", ("sqlite", "postgres")),
            ("sqlite-mysql", ("sqlite", "mysql")),
        ):
            for enabled in (False, True):
                with (
                    self.subTest(db=database, ai=enabled),
                    tempfile.TemporaryDirectory() as directory,
                ):
                    self.app = Path(directory) / "app"
                    answers = generator.validate(
                        generator.load_schema(ROOT),
                        base | {"db": database, "ai": enabled},
                    )
                    self.render(answers)
                    store = self.app / "crates/daemon/src/ai_store"
                    self.assertEqual(
                        {path.name for path in store.glob("*.rs")},
                        {f"{database}.rs"} if enabled else set(),
                    )
                    snapshots = self.app / "schema/widgets"
                    for engine in ("sqlite", "postgres", "mysql"):
                        actual = snapshots / f"{engine}.tbls.json"
                        self.assertEqual(actual.is_file(), engine in engines)
                        if engine in engines:
                            suffix = "-ai" if enabled else ""
                            expected = (
                                ROOT
                                / f"template/schema/widgets/{engine}{suffix}.tbls.json"
                            )
                            self.assertEqual(actual.read_bytes(), expected.read_bytes())
                    self.assertEqual(list(snapshots.glob("*-ai.tbls.json")), [])

    def test_membership_matches_selected_ai_migrations(self):
        generator = driver()
        base = generator.load_json(ROOT / "wizard/fixtures/sqlite-ai.json")
        expected_ai = [
            "sc_ai_sessions",
            "sc_ai_runs",
            "sc_ai_events",
            "sc_ai_approvals",
        ]
        for enabled in (False, True):
            with self.subTest(ai=enabled), tempfile.TemporaryDirectory() as directory:
                self.app = Path(directory) / "app"
                answers = generator.validate(
                    generator.load_schema(ROOT), base | {"ai": enabled}
                )
                self.render(answers)
                membership = tomllib.loads(
                    (self.app / "crates/schema/membership.toml").read_text()
                )
                self.assertCountEqual(
                    membership["shared"], ["widgets", *(expected_ai if enabled else [])]
                )
                self.assertEqual(
                    (self.app / "crates/store-sqlite/migrations/0002_ai.sql").is_file(),
                    enabled,
                )

    def test_without_ai_has_no_phase_o_ai_surface(self):
        generator = driver()
        self.render(
            generator.validate(
                generator.load_schema(ROOT),
                generator.load_json(ROOT / "wizard/fixtures/sqlite-ui-web.json"),
            )
        )
        tokens = (
            "ClaudeAdapter",
            "PiAdapter",
            "PermissionMode",
            "ai-profile-permission",
            '"backend": "claude"',
            '"backend": "pi"',
            "AI profiles",
        )
        paths = [self.app / "README.md", self.app / "Cargo.toml"]
        for directory in ("crates", "config", "ui/src"):
            paths.extend(
                path for path in (self.app / directory).rglob("*") if path.is_file()
            )
        for path in paths:
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for token in tokens:
                self.assertNotIn(token, text, f"{path.relative_to(self.app)}: {token}")
        config = json.loads((self.app / "config/default.json").read_text())
        self.assertNotIn("ai", config)
        self.assertNotIn("permission", json.dumps(config))

    def test_phase_o_ai_registration_and_readme_render(self):
        generator = driver()
        self.render(
            generator.validate(
                generator.load_schema(ROOT),
                generator.load_json(ROOT / "wizard/fixtures/sqlite-ai.json"),
            )
        )
        source = (self.app / "crates/daemon/src/ai.rs").read_text()
        for token in ("ClaudeAdapter", "PiAdapter", "ai-profile-permission"):
            self.assertIn(token, source)
        readme = (self.app / "README.md").read_text()
        self.assertIn("## AI profiles", readme)
        section = readme.split("## AI profiles", 1)[1].split("\n## ", 1)[0]
        value = json.loads(section.split("```json", 1)[1].split("```", 1)[0])
        self.assertEqual(value["ai"]["profiles"]["claude"]["permission"], "ask")
        self.assertEqual(value["ai"]["profiles"]["pi"]["permission"], "auto")
        config = json.loads((self.app / "config/default.json").read_text())
        self.assertEqual(config["ai"], {"profiles": {}})

    def test_without_ai_has_no_sc_ai_references_in_rust(self):
        generator = driver()
        self.render(
            generator.validate(
                generator.load_schema(ROOT),
                generator.load_json(ROOT / "wizard/fixtures/sqlite-ui-web.json"),
            )
        )
        sources = list((self.app / "crates").rglob("*.rs"))
        self.assertTrue(sources)
        self.assertEqual(
            [
                str(path.relative_to(self.app))
                for path in sources
                if "sc_ai" in path.read_text()
            ],
            [],
        )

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
        app = self.generate("sqlite-ai.json", {"cron": True})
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
        names = (app / "crates/api-types/src/ai.rs").read_text()
        self.assertIn("ai.create", names)
        self.assertIn("AI_EVENTS_AFTER", names)
        daemon = app / "crates/daemon/src"
        self.assertIn("doctors.add_to", (daemon / "ops.rs").read_text())
        self.assertIn(
            "/ai/sessions/{session_id}/events",
            (daemon / "ai.rs").read_text(),
        )
        ai_source = (daemon / "ai.rs").read_text()
        for token in ("ClaudeAdapter", "PiAdapter", "ai-profile-permission"):
            self.assertIn(token, ai_source)
        self.assertIn("## AI profiles", (app / "README.md").read_text())
        self.assertEqual(config["ai"], {"profiles": {}})
        self.check_generated_project(app, ai=True)
        self.command(
            "cargo",
            "test",
            "--locked",
            "-p",
            "widget-app-daemon",
            "--test",
            "api_snapshots",
            "no_empty_descriptions",
            "--",
            "--exact",
        )
        openapi = json.loads((app / "api/openapi.json").read_text())
        components = openapi["components"]["schemas"]
        response_components = []
        for path, item_name in [
            ("/ops/ai.profiles", "ProfileView"),
            ("/ops/system.doctor", "Finding"),
            ("/ops/cron.list", "CronSchedule"),
        ]:
            envelope = openapi["paths"][path]["post"]["responses"]["200"]["content"][
                "application/json"
            ]["schema"]["$ref"].rsplit("/", 1)[-1]
            self.assertIn(item_name, envelope)
            self.assertTrue(envelope.startswith("Envelope_Vec_"), envelope)
            success = envelope.replace("Envelope_", "EnvelopeSuccess_", 1)
            self.assertIn(success, components)
            response_components.append(success)
        self.assertEqual(len(set(response_components)), 3)


if __name__ == "__main__":
    unittest.main()
