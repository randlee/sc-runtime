"""The sc-config wheel is built and tested through one `just test` arm (REQ-RUN-0004)."""

import importlib.util
import contextlib
import io
import re
import subprocess
import sys
import unittest
from unittest import mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
ARM = "sc-config-py-wheel"
SCRIPT = "scripts/run_sc_config_py_wheel_test.py"


def load_driver():
    spec = importlib.util.spec_from_file_location("sc_config_py_wheel_test", ROOT / SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


driver = load_driver()


class BuildCommandTests(unittest.TestCase):
    def test_host_build_has_no_target_or_compatibility(self):
        command = driver.build_command(["maturin"], Path("out"), {}, hooks=False)
        self.assertEqual(command[:4], ["maturin", "build", "--release", "--locked"])
        self.assertEqual(command[command.index("--manifest-path") + 1],
                         str(ROOT / "crates" / "sc-config-py" / "Cargo.toml"))
        self.assertEqual(command[command.index("--out") + 1], "out")
        self.assertEqual(command[command.index("--interpreter") + 1], sys.executable)
        for absent in ("--target", "--compatibility", "--zig", "--features"):
            self.assertNotIn(absent, command)

    def test_matrix_settings_select_target_and_manylinux(self):
        environ = {"SC_CONFIG_PY_TARGET": "aarch64-unknown-linux-gnu", "SC_CONFIG_PY_MANYLINUX": "2_28"}
        command = driver.build_command(["python", "-m", "maturin"], Path("out"), environ, hooks=False)
        self.assertEqual(command[command.index("--target") + 1], "aarch64-unknown-linux-gnu")
        self.assertEqual(command[command.index("--compatibility") + 1], "manylinux_2_28")
        self.assertIn("--zig", command)
        self.assertNotIn("--features", command)

    def test_empty_settings_are_unset(self):
        environ = {"SC_CONFIG_PY_TARGET": "", "SC_CONFIG_PY_MANYLINUX": ""}
        self.assertEqual(driver.build_command(["maturin"], Path("out"), environ, hooks=False),
                         driver.build_command(["maturin"], Path("out"), {}, hooks=False))

    def test_only_the_hooks_wheel_enables_test_hooks(self):
        command = driver.build_command(["maturin"], Path("out"), {}, hooks=True)
        self.assertEqual(command[command.index("--features") + 1], "test-hooks")

    def test_missing_maturin_is_a_named_fault(self):
        with self.assertRaisesRegex(driver.WheelTestError, "WHEEL.TOOL_MISSING"):
            driver.maturin_command(find_spec=lambda _name: None, which=lambda _name: None)
        self.assertEqual(driver.maturin_command(find_spec=lambda _name: object()),
                         [sys.executable, "-m", "maturin"])
        self.assertEqual(driver.maturin_command(find_spec=lambda _name: None, which=lambda _name: "/bin/maturin"),
                         ["/bin/maturin"])

    def test_check_command_runs_the_wheel_checks_on_both_wheels(self):
        command = driver.check_command(Path("dist"), Path("test-dist"), Path("venv"), "win_amd64")
        self.assertEqual(command[:2], [sys.executable, str(ROOT / "crates/sc-config-py/tests/run_wheel_checks.py")])
        self.assertEqual(command[2:], ["--production", "dist", "--hooks", "test-dist",
                                       "--platform", "win_amd64", "--venv", "venv"])


class RecipeWiringTests(unittest.TestCase):
    def test_expired_step_forwards_captured_output(self):
        error = subprocess.TimeoutExpired(["build"], 1200, output=b"partial out", stderr=b"partial err")
        owner = mock.Mock()
        owner.run.side_effect = error
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            with self.assertRaises(subprocess.TimeoutExpired) as caught:
                driver.run_step(owner, ["build"], driver.BUILD_TIMEOUT)
        self.assertIs(caught.exception, error)
        self.assertEqual(stdout.getvalue(), "partial out")
        self.assertEqual(stderr.getvalue(), "partial err")

    def test_job_budget_contains_stage_backstops_and_setup_upload_allowance(self):
        """The 300 s allowance is not a cumulative timer across CI steps."""
        budget = driver._budget
        budget.validate()
        workflow = (ROOT / ".github/workflows/sc-config-py.yml").read_text()
        job = re.search(r"^    timeout-minutes: (\d+)$", workflow, re.MULTILINE)
        arm_step = re.search(
            r"- name: Install just \(Windows arm64\).*?timeout-minutes: (\d+)",
            workflow, re.DOTALL,
        )
        self.assertIsNotNone(job)
        self.assertIsNotNone(arm_step)
        self.assertEqual(int(job.group(1)), budget.JOB_MINUTES)
        self.assertEqual(int(arm_step.group(1)) * 60, budget.WINDOWS_JUST_SECONDS)
        self.assertLess(budget.CHECK_CHILD_SUM + budget.CLEANUP_SECONDS, budget.CHECK_SECONDS)
        self.assertLess(
            budget.WINDOWS_JUST_SECONDS + 4 * budget.BUILD_SECONDS
            + budget.SDIST_CHECK_SUM + budget.CHECK_SECONDS + budget.OTHER_SETUP_UPLOAD_ALLOWANCE_SECONDS
            + budget.CLEANUP_SECONDS,
            budget.JOB_SECONDS,
        )

    def test_justfile_arm_runs_the_driver(self):
        justfile = (ROOT / "Justfile").read_text()
        self.assertRegex(justfile, rf'layer == "{ARM}" \{{ python \+ " {re.escape(SCRIPT)}" \}}')

    def test_workflow_tests_only_through_the_recipe(self):
        workflow = (ROOT / ".github/workflows/sc-config-py.yml").read_text()
        self.assertIn(f"run: just test {ARM}\n", workflow)
        for direct in ("run_wheel_checks.py", "unittest", "pyright", "maturin build", "check_production.py"):
            self.assertNotIn(direct, workflow, f"{direct} must run inside the just recipe")

    def test_every_platform_installs_the_same_pinned_just(self):
        workflow = (ROOT / ".github/workflows/sc-config-py.yml").read_text()
        steps = workflow.split("      - name: Install just")[1:]
        self.assertEqual(len(steps), 2)
        action, arm64 = (step.split("      - name:")[0].split("      #")[0] for step in steps)
        self.assertIn("if: matrix.platform != 'win_arm64'", action)
        self.assertIn("just-version: '1.58.0'", action)
        self.assertIn("if: matrix.platform == 'win_arm64'", arm64)
        self.assertIn("JUST_ARCHIVE: just-1.58.0-aarch64-pc-windows-msvc.zip", arm64)
        self.assertRegex(arm64, r"JUST_SHA256: [0-9a-f]{64}\n")
        self.assertIn("sha256sum --check --strict", arm64)
        # A stalled download fails with curl's error inside the step limit.
        limits = {name: int(re.search(rf"{name}:? (\d+)\b", arm64).group(1))
                  for name in ("--connect-timeout", "--max-time", "--retry", "timeout-minutes")}
        self.assertLessEqual(limits["--connect-timeout"], limits["--max-time"])
        attempts = limits["--retry"] + 1
        backoff = sum(2 ** n for n in range(limits["--retry"]))
        self.assertLess(attempts * limits["--max-time"] + backoff, limits["timeout-minutes"] * 60)
        for weakened in ("continue-on-error", "|| true"):
            self.assertNotIn(weakened, workflow)


if __name__ == "__main__":
    unittest.main()
