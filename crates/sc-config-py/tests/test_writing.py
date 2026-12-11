"""Real file writes through the Python binding, decoded by the Rust loaders."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import run_wheel_checks as checks

import sc_config


class ReferenceBuildTests(unittest.TestCase):
    def test_compiler_environment_keeps_sdk_discovery_without_application_flags(self):
        supplied = {
            "PATH": "compiler-bin",
            "ProgramFiles(x86)": "visual-studio-discovery",
            "LIB": "sdk-libraries",
            "INCLUDE": "sdk-headers",
            "VCToolsInstallDir": "vc-tools",
            "WindowsSdkDir": "sdk",
            "GIT_CONFIG_COUNT": "1",
            "APPLICATION_FLAG": "private",
        }
        with mock.patch.dict(checks.os.environ, supplied, clear=True):
            environment = checks.compiler_environment()
        for name in supplied.keys() - {"GIT_CONFIG_COUNT", "APPLICATION_FLAG"}:
            self.assertEqual(environment[name], supplied[name])
        self.assertNotIn("GIT_CONFIG_COUNT", environment)
        self.assertNotIn("APPLICATION_FLAG", environment)

    def test_reference_build_failure_prints_complete_compiler_output(self):
        stdout, stderr = "compiler diagnostic\n" * 100, "linker failure\n" * 100
        result = subprocess.CompletedProcess(["cargo"], 101, stdout, stderr)
        out, err = StringIO(), StringIO()
        with (
            mock.patch.object(subprocess, "run", return_value=result),
            redirect_stdout(out),
            redirect_stderr(err),
            self.assertRaises(subprocess.CalledProcessError),
        ):
            WritingTests.setUpClass()
        self.assertEqual(out.getvalue(), stdout + "\n")
        self.assertEqual(err.getvalue(), stderr + "\n")


class WritingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        built = subprocess.run(
            [
                "cargo",
                "build",
                "--locked",
                "-p",
                "sc-config-py",
                "--example",
                "write_file_reference",
                "--message-format=json",
            ],
            cwd=Path(__file__).resolve().parents[3],
            text=True,
            capture_output=True,
        )
        if built.returncode:
            print(built.stdout, file=sys.stdout, flush=True)
            print(built.stderr, file=sys.stderr, flush=True)
            built.check_returncode()
        artifacts = [json.loads(line) for line in built.stdout.splitlines()]
        executables = [
            artifact["executable"]
            for artifact in artifacts
            if artifact.get("reason") == "compiler-artifact"
            and artifact["target"]["name"] == "write_file_reference"
            and artifact.get("executable") is not None
        ]
        if len(executables) != 1:
            raise AssertionError(
                f"expected one Rust reference writer, got {executables}"
            )
        cls.rust_writer = executables[0]

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="sc-config-write-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def test_write_and_load_keep_dict_keys_and_order(self):
        value = {"b": 2, "a": 1, "nested": {"z": True, "c": "text"}}
        for extension in ("toml", "yaml", "json"):
            with self.subTest(extension=extension):
                path = self.root / f"settings.{extension}"
                self.assertEqual(
                    sc_config.write_file(path, value),
                    {"ok": True, "value": None, "provenance": []},
                )
                loaded = sc_config.load_files([(path, False)], environment={})
                self.assertIs(loaded["ok"], True)
                self.assertEqual(loaded["value"], value)
                self.assertEqual(list(loaded["value"]), list(value))
                self.assertEqual(list(loaded["value"]["nested"]), ["z", "c"])

    def test_python_and_rust_write_byte_identical_files(self):
        value = {"b": 2, "a": 1, "nested": {"z": True, "c": "café"}}
        for extension in ("json", "yaml", "toml"):
            with self.subTest(extension=extension):
                python_path = self.root / f"python.{extension}"
                rust_path = self.root / f"rust.{extension}"
                result = sc_config.write_file(python_path, value)
                self.assertIs(result["ok"], True)
                subprocess.run(
                    [self.rust_writer, str(rust_path)],
                    input=json.dumps(value),
                    text=True,
                    capture_output=True,
                    check=True,
                )
                self.assertEqual(python_path.read_bytes(), rust_path.read_bytes())

    def test_toml_none_returns_write_error_without_raising(self):
        path = self.root / "settings.toml"
        for value in (None, {"x": None}):
            with self.subTest(value=value):
                result = sc_config.write_file(path, value)
                self.assertEqual(set(result), {"ok", "error"})
                self.assertIs(result["ok"], False)
                self.assertEqual(result["error"]["code"], "CFG.WRITE")
                self.assertIn(str(path), result["error"]["message"])
                self.assertTrue(result["error"]["recovery"])
                self.assertFalse(path.exists())


if __name__ == "__main__":
    unittest.main()
