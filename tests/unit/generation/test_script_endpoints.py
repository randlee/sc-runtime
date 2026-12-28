"""Render each answers fixture and exercise the actual script-tool gates."""

import json
import os
import shlex
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate, run_generation
from tests.integration.generation.owned_process import tool_environment

ROOT = Path(__file__).resolve().parents[3]
PYTHON_CI_STEP = "      - name: Embedded Python\n        run: |\n"


class ScriptEndpointGenerationTests(unittest.TestCase):
    def generate(self, base, fixture):
        answers = driver.validate(
            driver.load_schema(ROOT), json.loads(fixture.read_text())
        )
        values = driver.write_values(answers)
        destination = base / fixture.stem
        try:
            cargo_generate(ROOT, destination, answers["project_name"], values)
            driver.apply_checkout_patch(destination, ROOT)
        finally:
            values.unlink()
        return destination, answers

    def test_each_fixture_has_the_selected_files_features_and_dependencies(self):
        with tempfile.TemporaryDirectory(prefix="script-fixtures-") as temporary:
            for fixture in sorted((ROOT / "wizard/fixtures").glob("*.json")):
                with self.subTest(fixture=fixture.name):
                    root, answers = self.generate(Path(temporary), fixture)
                    enabled = answers["script_endpoints"]
                    workspace = tomllib.loads((root / "Cargo.toml").read_text())
                    manifests = {
                        role: tomllib.loads(
                            (root / f"crates/{role}/Cargo.toml").read_text()
                        )
                        for role in ("service", "daemon", "cli")
                    }
                    for role, manifest in manifests.items():
                        self.assertIn("scripts", manifest["features"])
                        self.assertIn("python", manifest["features"])
                        self.assertNotIn("python", manifest["features"]["default"])
                        self.assertEqual(
                            "scripts" in manifest["features"]["default"], enabled
                        )
                        self.assertEqual(
                            (root / f"crates/{role}/src/scripts.rs").exists(), enabled
                        )
                    for name in (
                        "monty_example.mty",
                        "python_example.py",
                        "pyproject.toml",
                        "requirements-dev.txt",
                    ):
                        self.assertEqual((root / "scripts" / name).exists(), enabled)
                    self.assertEqual(
                        "sc-script" in workspace["workspace"]["dependencies"], enabled
                    )
                    for role in ("service", "daemon"):
                        self.assertEqual(
                            "sc-script" in manifests[role]["dependencies"], enabled
                        )
                    self.assertNotIn("sc-script", manifests["cli"]["dependencies"])
                    self.assertNotIn(
                        "server",
                        manifests["service"]["dependencies"]["sc-command"].get(
                            "features", []
                        ),
                    )
                    if enabled:
                        self.assertNotIn(
                            "features",
                            workspace["workspace"]["dependencies"]["sc-script"],
                        )
                        self.assertIn(
                            "sc-script/python",
                            manifests["service"]["features"]["python"],
                        )
                        self.assertIn(
                            "service/python", manifests["daemon"]["features"]["python"]
                        )
                        self.assertIn(
                            "daemon/python", manifests["cli"]["features"]["python"]
                        )
                        self.assertIn(
                            "sc-observability-types",
                            manifests["service"]["dependencies"],
                        )
                        self.assertNotIn(
                            "sc-config", manifests["service"]["dependencies"]
                        )
                        config = tomllib.loads(
                            (root / "scripts/pyproject.toml").read_text()
                        )
                        self.assertEqual(
                            config["tool"]["pyright"]["typeCheckingMode"], "strict"
                        )
                        self.assertIn(
                            "3.14t", (root / ".github/workflows/ci.yml").read_text()
                        )
                    self.assertFalse((root / "scripts/uv.lock").exists())
                    workflow = (root / ".github/workflows/ci.yml").read_text()
                    self.assertEqual(PYTHON_CI_STEP in workflow, enabled)
                    if enabled:
                        self.assertLess(
                            workflow.index('python-version: "3.14t"'),
                            workflow.index(PYTHON_CI_STEP),
                        )
                        self.assertLess(
                            workflow.index("          just test\n"),
                            workflow.index(PYTHON_CI_STEP),
                        )
                        python_ci = workflow.split(PYTHON_CI_STEP, 1)[1].split(
                            "\n      - name:", 1
                        )[0]
                        for required in (
                            "cargo build --workspace --features python",
                            "cargo clippy --workspace --all-targets --features python -- -D warnings -D clippy::await_holding_lock",
                            f"cargo test -p {manifests['daemon']['package']['name']} --features python --test scripts --test response_schema",
                            f"cargo test -p {manifests['cli']['package']['name']} --features python --lib",
                        ):
                            self.assertIn(required, python_ci)
                        self.assertEqual(
                            "--test widget_mcp" in python_ci, answers["mcp"]
                        )
                    self.assertNotIn("setup-uv", workflow)
                    self.assertNotIn("maturin", workflow)
                    self.assertNotIn("wheel", workflow)
                    policy = tomllib.loads((root / "sc-lint.toml").read_text())["tool"][
                        "sc-lint"
                    ]
                    self.assertEqual(
                        "pyright" in policy["lint_profiles"]["full"], enabled
                    )
                    self.assertEqual(
                        "scripts" in {step["name"] for step in policy["test"]},
                        enabled,
                    )

    def test_default_daemon_has_no_python_runtime_and_python_is_opt_in(self):
        with tempfile.TemporaryDirectory(prefix="script-python-feature-") as temporary:
            root, _ = self.generate(
                Path(temporary), ROOT / "wizard/fixtures/sqlite-mcp.json"
            )
            env = dict(os.environ)
            env["CARGO_TERM_COLOR"] = "never"
            if target := env.get("SC_RUNTIME_GENERATED_TARGET_DIR"):
                env["CARGO_TARGET_DIR"] = target
            packages = {
                role: tomllib.loads((root / f"crates/{role}/Cargo.toml").read_text())[
                    "package"
                ]["name"]
                for role in ("daemon", "cli")
            }

            def command(*args, environment=env):
                result = run_generation(
                    list(args), cwd=root, env=environment, timeout=1800
                )
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                return result.stdout

            tree = command(
                "cargo",
                "tree",
                "-p",
                packages["daemon"],
                "-e",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}",
            )
            self.assertFalse(
                any(line.startswith("pyo3") for line in tree.splitlines()), tree
            )
            built = command(
                "cargo",
                "build",
                "-p",
                packages["daemon"],
                "--bin",
                packages["daemon"],
                "--message-format=json",
            )
            binaries = [
                message["executable"]
                for line in built.splitlines()
                if (message := json.loads(line)).get("reason") == "compiler-artifact"
                and message.get("target", {}).get("name") == packages["daemon"]
                and message.get("executable")
            ]
            self.assertEqual(len(binaries), 1, built)
            # Match the lifecycle job's explicit environment: no libpython loader path.
            help_text = command(binaries[0], "--help", environment=tool_environment())
            self.assertIn("Usage:", help_text)
            command("cargo", "test", "-p", packages["daemon"], "--test", "scripts")
            python_tree = command(
                "cargo",
                "tree",
                "-p",
                packages["daemon"],
                "--features",
                "python",
                "-e",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}",
            )
            self.assertTrue(
                any(line.startswith("pyo3 ") for line in python_tree.splitlines()),
                python_tree,
            )
            cli_tree = command(
                "cargo",
                "tree",
                "-p",
                packages["cli"],
                "--features",
                "python",
                "-e",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}",
            )
            self.assertFalse(
                any(
                    line.startswith(("pyo3", "sc-script "))
                    for line in cli_tree.splitlines()
                ),
                cli_tree,
            )
            self.assertFalse((root / "api/openapi.json").exists())
            command(
                "cargo",
                "run",
                "-p",
                packages["daemon"],
                "--example",
                "api_bless",
                "--",
                "--if-missing",
            )
            self.assertEqual(
                {path.name for path in (root / "api").glob("*.json")},
                {"openapi.json", "mcp-tools.json"},
            )
            snapshots = {
                path: path.read_bytes() for path in (root / "api").glob("*.json")
            }
            workflow = (root / ".github/workflows/ci.yml").read_text()
            python_ci = workflow.split(PYTHON_CI_STEP, 1)[1].split(
                "\n      - name:", 1
            )[0]
            for line in python_ci.splitlines():
                if line.strip():
                    command(*shlex.split(line.strip(), comments=True))
            self.assertEqual({path: path.read_bytes() for path in snapshots}, snapshots)

    def test_type_error_and_failing_pytest_fail_the_public_recipes(self):
        with tempfile.TemporaryDirectory(prefix="script-public-gates-") as temporary:
            root, _ = self.generate(Path(temporary), ROOT / "wizard/fixtures/none.json")
            names = (
                "PATH",
                "HOME",
                "USERPROFILE",
                "RUSTUP_HOME",
                "CARGO_HOME",
                "CARGO_TARGET_DIR",
                "SC_RUNTIME_GENERATED_TARGET_DIR",
                "RUSTC_WRAPPER",
                "PYO3_PYTHON",
                "SYSTEMROOT",
                "COMSPEC",
                "TMPDIR",
                "TEMP",
                "TMP",
                "SSL_CERT_FILE",
                "LD_LIBRARY_PATH",
                "DYLD_LIBRARY_PATH",
            )
            env = {name: os.environ[name] for name in names if name in os.environ}
            env["PYTHONDONTWRITEBYTECODE"] = "1"
            if target := os.environ.get("SC_RUNTIME_GENERATED_TARGET_DIR"):
                env["CARGO_TARGET_DIR"] = target
            for command in (
                ["just", "setup"],
                ["just", "lint", "pyright"],
                ["just", "test", "scripts"],
            ):
                result = run_generation(command, cwd=root, env=env)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            source = root / "scripts/python_example.py"
            original = source.read_text()
            source.write_text(
                original + '\ndeliberate_type_error: int = "not an integer"\n'
            )
            try:
                result = run_generation(["just", "lint", "pyright"], cwd=root, env=env)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn("reportAssignmentType", result.stdout + result.stderr)
            finally:
                source.write_text(original)
            failing = root / "scripts/tests/test_deliberate_failure.py"
            failing.write_text("def test_deliberate_failure():\n    assert False\n")
            result = run_generation(["just", "test", "scripts"], cwd=root, env=env)
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn("test_deliberate_failure", result.stdout + result.stderr)
