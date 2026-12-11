"""Real file writes through the Python binding, decoded by the Rust loaders."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import run_wheel_checks as checks

import sc_config


class ReferenceBuildTests(unittest.TestCase):
    def test_test_environment_passes_reference_without_application_flags(self):
        with mock.patch.dict(
            checks.os.environ, {"APPLICATION_FLAG": "private"}, clear=True
        ):
            environment = checks.test_environment("controlled-reference.exe")
        self.assertEqual(
            environment["SC_CONFIG_PY_REFERENCE_WRITER"], "controlled-reference.exe"
        )
        self.assertNotIn("APPLICATION_FLAG", environment)

    def test_supplied_reference_avoids_a_nested_compiler_build(self):
        with (
            mock.patch.dict(
                os.environ, {"SC_CONFIG_PY_REFERENCE_WRITER": "controlled.exe"}
            ),
            mock.patch.object(checks, "build_reference_writer") as build,
        ):
            WritingTests.setUpClass()
        self.assertEqual(WritingTests.rust_writer, "controlled.exe")
        build.assert_not_called()

    def test_reference_build_failure_prints_complete_compiler_output(self):
        stdout, stderr = "compiler diagnostic\n" * 100, "linker failure\n" * 100
        result = subprocess.CompletedProcess(["cargo"], 101, stdout, stderr)
        out, err = StringIO(), StringIO()
        with (
            mock.patch.object(checks._owned, "run", return_value=result),
            redirect_stdout(out),
            redirect_stderr(err),
            self.assertRaises(subprocess.CalledProcessError),
        ):
            checks.build_reference_writer()
        self.assertEqual(out.getvalue(), stdout)
        self.assertEqual(err.getvalue(), stderr)


class WritingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rust_writer = os.environ.get("SC_CONFIG_PY_REFERENCE_WRITER")
        if cls.rust_writer is None:
            cls.rust_writer = checks.build_reference_writer()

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
