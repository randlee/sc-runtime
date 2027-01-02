"""Generation children find the worktree's installed Python tools."""

import importlib.util
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location(
    "run_generation_tests", ROOT / "scripts/run_generation_tests.py"
)
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)


class GenerationPathTests(unittest.TestCase):
    def test_platform_executable_directory_is_first_and_idempotent(self):
        for platform, executable_dir in (("posix", "bin"), ("nt", "Scripts")):
            with (
                self.subTest(platform=platform),
                tempfile.TemporaryDirectory() as temporary,
            ):
                root = Path(temporary)
                prefix = root / ".sc-lint" / "venv" / executable_dir
                prefix.mkdir(parents=True)
                original = os.pathsep.join(("first", "second"))
                with patch.object(driver.os, "name", platform):
                    result = driver.path_with_venv(root, original)
                    self.assertEqual(
                        result, os.pathsep.join((str(prefix), "first", "second"))
                    )
                    self.assertEqual(driver.path_with_venv(root, result), result)
                    self.assertEqual(
                        driver.path_with_venv(
                            root, original + os.pathsep + str(prefix)
                        ),
                        result,
                    )

    def test_missing_directory_preserves_path(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for original in ("", os.pathsep.join(("first", "", "second"))):
                self.assertEqual(driver.path_with_venv(root, original), original)

    def test_empty_path_preserves_current_directory_entry(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            prefix = (
                root / ".sc-lint" / "venv" / ("Scripts" if os.name == "nt" else "bin")
            )
            prefix.mkdir(parents=True)
            self.assertEqual(driver.path_with_venv(root, ""), str(prefix) + os.pathsep)

    def test_reexec_selects_venv_and_stops_when_active(self):
        for platform, relative in (
            ("posix", "bin/python"),
            ("nt", "Scripts/python.exe"),
        ):
            with (
                self.subTest(platform=platform),
                tempfile.TemporaryDirectory() as temporary,
            ):
                root = Path(temporary)
                venv = root / ".sc-lint" / "venv"
                executable = venv / relative
                executable.parent.mkdir(parents=True)
                executable.touch()
                with patch.object(driver.os, "name", platform):
                    self.assertEqual(
                        driver.venv_python(root, str(root)), str(executable)
                    )
                    self.assertIsNone(driver.venv_python(root, str(venv)))
                    self.assertIsNone(
                        driver.venv_python(root, str(venv / ".." / "venv"))
                    )

    def test_missing_interpreter_fails_even_when_prefix_matches(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            venv = root / ".sc-lint" / "venv"
            venv.mkdir(parents=True)
            for prefix in (root, venv):
                with self.assertRaisesRegex(SystemExit, "GEN.TOOL_MISSING.*just setup"):
                    driver.venv_python(root, str(prefix))


if __name__ == "__main__":
    unittest.main()
