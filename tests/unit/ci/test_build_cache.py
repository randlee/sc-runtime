"""CI build reuse keeps independent proofs and cleans its shared fixture."""

import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tests.integration.generation.generate_owned import cargo_generate
from tests.integration.generation.owned_process import (
    FAILURE_GUARD,
    generated_environment,
    run_generated,
    tool_environment,
)

ROOT = Path(__file__).resolve().parents[3]


def load(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class BuildReuseTests(unittest.TestCase):
    def test_generation_child_uses_selected_target_or_bounded_local_default(self):
        runner = load("generation_runner_cache_test", "scripts/run_generation_tests.py")
        observed = []

        class ChildEnvironment(unittest.TestCase):
            def runTest(self):
                observed.append(
                    subprocess.check_output(
                        [
                            sys.executable,
                            "-c",
                            "import os; print(os.environ.get('CARGO_TARGET_DIR', 'unset'))",
                        ],
                        text=True,
                        timeout=10,
                        env={
                            **tool_environment(),
                            **(
                                {"CARGO_TARGET_DIR": os.environ["CARGO_TARGET_DIR"]}
                                if "CARGO_TARGET_DIR" in os.environ
                                else {}
                            ),
                        },
                    ).strip()
                )

        for selected, expected in (
            ("./chosen-cache", str(Path("chosen-cache").resolve())),
            (None, str(ROOT / "target/generated")),
        ):
            with (
                self.subTest(selected=selected),
                patch.dict(os.environ, {"CARGO_TARGET_DIR": "local-target"}),
            ):
                os.environ.pop("SC_RUNTIME_GENERATED_TARGET_DIR", None)
                if selected:
                    os.environ["SC_RUNTIME_GENERATED_TARGET_DIR"] = selected
                # Exercise main's real child environment without running the full suite.
                with (
                    patch.object(runner, "SUITES", ()),
                    patch.object(
                        runner.unittest.TestLoader,
                        "discover",
                        return_value=unittest.TestSuite([ChildEnvironment()]),
                    ),
                    self.assertRaisesRegex(SystemExit, "0"),
                ):
                    runner.main()
            self.assertEqual(observed[-1], expected)

    def test_generated_project_default_target_is_bounded(self):
        scratch = ROOT / "target" / "generation-test-sources"
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(
            prefix="target-placement-", dir=scratch
        ) as temporary:
            base = Path(temporary)
            app = base / "app"
            values = base / "values.toml"
            values.write_text(
                '[values]\ndb="none"\nmcp=false\ncron=false\nlicence="MIT"\n'
            )
            environment = tool_environment()
            environment.pop("SC_RUNTIME_GENERATED_TARGET_DIR", None)
            environment.pop("CARGO_TARGET_DIR", None)
            cargo_generate(ROOT, app, "cache-placement-probe", values, env=environment)
            driver = load("cache_placement_driver", "scripts/new_project.py")
            driver.apply_checkout_patch(app, ROOT)
            result = run_generated(
                [
                    "cargo",
                    "build",
                    "-p",
                    "cache-placement-probe-api-types",
                    "--no-default-features",
                    "--message-format=json",
                ],
                cwd=app,
                env=environment,
                timeout=FAILURE_GUARD,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            artifacts = [
                Path(filename)
                for line in result.stdout.splitlines()
                for message in [json.loads(line)]
                if message.get("reason") == "compiler-artifact"
                and message["target"]["name"] == "cache_placement_probe_api_types"
                for filename in message["filenames"]
            ]
            self.assertTrue(artifacts, result.stdout)
            for artifact in artifacts:
                self.assertTrue(
                    artifact.resolve().is_relative_to(
                        (ROOT / "target/generated").resolve()
                    ),
                    artifact,
                )
                self.assertTrue(artifact.is_file(), artifact)
            self.assertFalse((app / "target").exists())

    def test_direct_wizard_command_receives_bounded_target_without_suite_entry(self):
        module = load(
            "wizard_cache_test", "tests/integration/wizard/test_output_equivalence.py"
        )
        scratch = ROOT / "target" / "generation-test-sources"
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(
            prefix="wizard-environment-", dir=scratch
        ) as temporary:
            base = Path(temporary)
            driver = base / "environment.py"
            driver.write_text(
                'import json, os; print(json.dumps({key: os.environ[key] for key in ("CARGO_TARGET_DIR", "SC_RUNTIME_GENERATED_TARGET_DIR")}))'
            )
            with patch.object(module, "DRIVER", driver), patch.dict(os.environ):
                os.environ.pop("SC_RUNTIME_GENERATED_TARGET_DIR", None)
                os.environ.pop("CARGO_TARGET_DIR", None)
                result = module.OutputEquivalenceTests().generate(
                    [], base / "wyvern", base, pipeline_stub=None
                )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            expected = str(ROOT / "target/generated")
            self.assertEqual(
                json.loads(result.stdout),
                {
                    "CARGO_TARGET_DIR": expected,
                    "SC_RUNTIME_GENERATED_TARGET_DIR": expected,
                },
            )

    def test_generated_environment_keeps_override_and_does_not_mutate_input(self):
        environment = {
            "SC_RUNTIME_GENERATED_TARGET_DIR": "./chosen-cache",
            "CARGO_TARGET_DIR": "old",
        }
        selected = generated_environment(environment)
        expected = str(Path("chosen-cache").resolve())
        self.assertEqual(selected["CARGO_TARGET_DIR"], expected)
        self.assertEqual(selected["SC_RUNTIME_GENERATED_TARGET_DIR"], expected)
        self.assertEqual(environment["CARGO_TARGET_DIR"], "old")

    def test_consumer_tool_caches_are_isolated_but_rust_target_is_bounded(self):
        module = load(
            "consumer_cache_test",
            "tests/unit/generation/test_consumer_sc_lint_profile.py",
        )
        scratch = ROOT / "target" / "generation-test-sources"
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(
            prefix="consumer-environment-", dir=scratch
        ) as temporary:
            state = Path(temporary)
            with patch.dict(os.environ):
                os.environ.pop("SC_RUNTIME_GENERATED_TARGET_DIR", None)
                environment = module.ConsumerProfileTests().environment(state)
            self.assertEqual(
                environment["CARGO_TARGET_DIR"], str(ROOT / "target/generated")
            )
            self.assertEqual(
                environment["SC_RUNTIME_GENERATED_TARGET_DIR"],
                str(ROOT / "target/generated"),
            )
            self.assertTrue(Path(environment["CARGO_HOME"]).is_relative_to(state))
            self.assertTrue(
                Path(environment["SC_LINT_INSTALL_DIR"]).is_relative_to(state)
            )

    def test_identical_fixture_is_generated_once_and_cleaned_after_class(self):
        sys.path.insert(0, str(ROOT))
        module = load(
            "observability_cache_test",
            "tests/integration/generation/test_observability.py",
        )
        generated = []
        seen = []

        def generate(command, **kwargs):
            app = Path(command[2])
            manifest = app / "crates/daemon/Cargo.toml"
            manifest.parent.mkdir(parents=True)
            manifest.write_text('[package]\nname = "widget-app-daemon"\n')
            generated.append(app)

        class TwoAssertions(module.GeneratedObservabilityIntegration):
            def test_first(self):
                seen.append(self.generated_app())

            def test_second(self):
                seen.append(self.generated_app())

        suite = unittest.TestSuite(
            TwoAssertions(name) for name in ("test_first", "test_second")
        )
        with patch.object(module, "run_owned", side_effect=generate):
            result = unittest.TestResult()
            suite.run(result)
        self.assertTrue(result.wasSuccessful(), result.errors + result.failures)
        self.assertEqual(len(generated), 1)
        self.assertEqual(seen[0], seen[1])
        self.assertFalse(
            generated[0].exists(), "class cleanup must remove the temporary app"
        )
        self.assertIsNone(TwoAssertions._generated_fixture)

    def test_workflows_keep_independent_coverage_commands(self):
        template = (ROOT / ".github/workflows/template.yml").read_text()
        crates = (ROOT / ".github/workflows/crates.yml").read_text()
        for command in (
            "just setup",
            "just lint",
            "just test",
            "just build-cli",
            "just build-daemon",
        ):
            self.assertIn(command, template.split("- name: Consumer recipes", 1)[1])
        for selector in (
            "generated-workspace",
            "generated-general-db-off",
            "lifecycle-signal",
        ):
            self.assertIn("run: just test " + selector, template)
        for selector in ("owned-process-windows",):
            self.assertIn("run: just test " + selector, crates)
        self.assertIn("name: just lint and just test", crates)
        self.assertIn("template-${{ matrix.fixture }}-", template)
        self.assertIn("target: workspace", crates)


if __name__ == "__main__":
    unittest.main()
