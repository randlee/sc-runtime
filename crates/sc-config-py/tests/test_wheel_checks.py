"""Wheel orchestration contracts driven by controlled owner outcomes, not clocks.

These unit controls do not claim native process-tree cleanup proof. The real
installed-wheel workflow exercises the shared owner on each supported platform.
"""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import run_wheel_checks as checks


class WheelCommandTests(unittest.TestCase):
    def setUp(self):
        # A broken adapter must fail immediately, never start a real installer.
        launch = mock.patch.object(
            checks.subprocess,
            "Popen",
            side_effect=AssertionError("unexpected unowned child"),
        )
        launch.start()
        self.addCleanup(launch.stop)

    def test_every_stage_uses_a_captured_bounded_owner_including_venv(self):
        def completed(command, **_options):
            return subprocess.CompletedProcess(command, 0, "", "")

        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(checks, "wheel", return_value=Path("production.whl")),
            mock.patch.object(checks._owned, "run", side_effect=completed) as owner,
            mock.patch.object(checks, "_provision_pyright"),
        ):
            environment = Path(temp) / "venv"
            checks.main(
                [
                    "--production",
                    "production",
                    "--platform",
                    "controlled-platform",
                    "--venv",
                    str(environment),
                ]
            )
            self.assertEqual(owner.call_count, 4)
            self.assertEqual(
                owner.call_args_list[0].args[0],
                [sys.executable, "-m", "venv", str(environment.resolve())],
            )
            for call in owner.call_args_list:
                self.assertTrue(math.isfinite(call.kwargs["timeout"]))
                self.assertGreater(call.kwargs["timeout"], 0)
                self.assertTrue(call.kwargs["capture_output"])
                self.assertTrue(call.kwargs["text"])
                self.assertEqual(call.kwargs["stdin"], subprocess.DEVNULL)

    def test_every_stage_bound_is_the_shared_hang_guard(self):
        def completed(command, **_options):
            return subprocess.CompletedProcess(command, 0, "", "")

        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(checks, "wheel", return_value=Path("production.whl")),
            mock.patch.object(checks, "_provision_pyright"),
            mock.patch.object(checks._owned, "run", side_effect=completed) as owner,
        ):
            checks.main(
                [
                    "--production",
                    "production",
                    "--platform",
                    "controlled-platform",
                    "--venv",
                    str(Path(temp) / "venv"),
                ]
            )
            for call in owner.call_args_list:
                self.assertEqual(call.kwargs["timeout"], checks._owned.FAILURE_GUARD)
            pyright = owner.call_args_list[2]
            self.assertIn("--outputjson", pyright.args[0])
            self.assertEqual(
                pyright.kwargs["env"]["PYRIGHT_PYTHON_FORCE_VERSION"], "1.1.407"
            )
            self.assertEqual(
                pyright.kwargs["env"]["PYRIGHT_PYTHON_USE_BUNDLED_PYRIGHT"], "1"
            )

    def test_provisioning_initializes_pyright_before_checks_with_hang_guard(self):
        result = subprocess.CompletedProcess([], 0, "", "")
        with mock.patch.object(checks._owned, "run", return_value=result) as process:
            checks._provision_pyright(Path("python"))
        self.assertEqual(process.call_count, 2)
        self.assertIn("--require-hashes", process.call_args_list[0].args[0])
        self.assertEqual(
            process.call_args_list[1].args[0][-2:], ["pyright", "--version"]
        )
        for call in process.call_args_list:
            self.assertEqual(call.kwargs["timeout"], checks._owned.FAILURE_GUARD)
            self.assertTrue(call.kwargs["capture_output"])

    def test_failed_command_preserves_stdout_stderr_and_exit_code(self):
        result = subprocess.CompletedProcess(
            ["controlled"], 7, "child output\n", "child error\n"
        )
        out, err = StringIO(), StringIO()
        with (
            mock.patch.object(checks._owned, "run", return_value=result) as owner,
            redirect_stdout(out),
            redirect_stderr(err),
        ):
            with self.assertRaises(subprocess.CalledProcessError) as caught:
                checks.run("controlled", timeout=checks._owned.FAILURE_GUARD)
        self.assertEqual(caught.exception.returncode, 7)
        self.assertEqual(caught.exception.stdout, "child output\n")
        self.assertEqual(caught.exception.stderr, "child error\n")
        self.assertEqual(out.getvalue(), "child output\n")
        self.assertEqual(err.getvalue(), "child error\n")
        owner.assert_called_once()

    def test_injected_expiry_preserves_the_error_and_captured_bytes_without_retry(self):
        failure = subprocess.TimeoutExpired(
            ["controlled"],
            checks._owned.FAILURE_GUARD,
            output=b"ready output\n",
            stderr=b"expiry error\n",
        )
        out, err = StringIO(), StringIO()
        with (
            mock.patch.object(checks._owned, "run", side_effect=failure) as owner,
            redirect_stdout(out),
            redirect_stderr(err),
        ):
            with self.assertRaises(subprocess.TimeoutExpired) as caught:
                checks.run("controlled", timeout=checks._owned.FAILURE_GUARD)
        self.assertIs(caught.exception, failure)
        self.assertEqual(out.getvalue(), "ready output\n")
        self.assertEqual(err.getvalue(), "expiry error\n")
        owner.assert_called_once()

    def test_owner_startup_or_cleanup_failure_is_not_retried(self):
        for failure in [OSError("launch failed"), RuntimeError("cleanup failed")]:
            with (
                self.subTest(failure=failure),
                mock.patch.object(checks._owned, "run", side_effect=failure) as owner,
            ):
                with self.assertRaises(type(failure)) as caught:
                    checks.run("controlled", timeout=checks._owned.FAILURE_GUARD)
                self.assertIs(caught.exception, failure)
                owner.assert_called_once()

    def test_pipeline_stops_before_later_installs_when_a_check_fails(self):
        calls = []

        def completed(command, **_options):
            calls.append(command)
            return subprocess.CompletedProcess(
                command, 9 if len(calls) == 3 else 0, "", ""
            )

        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(checks, "wheel", return_value=Path("production.whl")),
            mock.patch.object(checks._owned, "run", side_effect=completed),
            mock.patch.object(checks, "_provision_pyright"),
        ):
            with self.assertRaises(subprocess.CalledProcessError):
                checks.main(
                    [
                        "--production",
                        "production",
                        "--platform",
                        "controlled-platform",
                        "--venv",
                        str(Path(temp) / "venv"),
                    ]
                )
        self.assertEqual(len(calls), 3)
        self.assertIn("pyright", calls[-1])

    def test_pipeline_stops_if_provisioning_fails(self):
        failure = subprocess.CalledProcessError(9, ["pip", "install"])
        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(checks, "wheel", return_value=Path("production.whl")),
            mock.patch.object(
                checks._owned,
                "run",
                return_value=subprocess.CompletedProcess([], 0, "", ""),
            ) as owner,
            mock.patch.object(checks, "_provision_pyright", side_effect=failure),
        ):
            with self.assertRaises(subprocess.CalledProcessError) as caught:
                checks.main(
                    [
                        "--production",
                        "production",
                        "--platform",
                        "controlled-platform",
                        "--venv",
                        str(Path(temp) / "venv"),
                    ]
                )
        self.assertIs(caught.exception, failure)
        self.assertEqual(owner.call_count, 2)


if __name__ == "__main__":
    unittest.main()
