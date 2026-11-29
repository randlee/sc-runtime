"""Error parity: real inputs where reachable, labeled native translation fixtures otherwise."""
import errno
from pathlib import Path
import sys
import tempfile
import unittest

import sc_config


class ErrorTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="sc-config-py-errors-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def error(self, result, kind, code):
        self.assertFalse(result.is_ok())
        self.assertTrue(result.is_err())
        self.assertIsNone(result.value)
        self.assertIsNone(result.provenance)
        error = result.error
        self.assertIsInstance(error, sc_config.Error)
        self.assertEqual(error.kind, kind)
        self.assertEqual(error.code, code)
        self.assertIn(code, str(error))
        with self.assertRaises(sc_config.ConfigError) as caught:
            result.unwrap()
        self.assertIs(caught.exception.error, error)
        self.assertEqual(str(caught.exception), str(error))
        with self.assertRaises(AttributeError):
            error.kind = "changed"
        return error

    def test_kind_MissingDefault(self):
        path = self.root / "missing.json"
        error = self.error(sc_config.load_files([(path, False)], environment={}), "MissingDefault", "CFG.MISSING_DEFAULT")
        self.assertEqual(error.path, str(path))
        self.assertIsNone(error.line)
        self.assertIn(str(path), str(error))

    def test_recovery_is_the_rust_recovery_step(self):
        error = sc_config.load_files([(self.root / "missing.json", False)], environment={}).error
        self.assertEqual(error.recovery, "Create that file and load again.")
        self.assertTrue(str(error).endswith("; " + error.recovery))
        with self.assertRaises(AttributeError):
            error.recovery = "changed"

    def test_kind_Read(self):
        path = self.root / "directory.json"
        path.mkdir()
        error = self.error(sc_config.load_files([(path, False)], environment={}), "Read", "CFG.READ")
        self.assertEqual(error.path, str(path))
        self.assertIsInstance(error.source, OSError)
        self.assertIsNone(error.message)

    def test_read_source_is_the_os_error_python_raises_for_that_failure(self):
        """A real OS read failure on each platform keeps its `OSError` subclass."""
        if sys.platform == "win32":
            import msvcrt

            # Another handle's byte-range lock makes ReadFile fail with
            # ERROR_LOCK_VIOLATION (33), which Python maps to EACCES.
            path = self.root / "locked.json"
            path.write_bytes(b"{}")
            with open(path, "r+b") as holder:
                msvcrt.locking(holder.fileno(), msvcrt.LK_NBLCK, 2)
                try:
                    error = self.error(sc_config.load_files([(path, False)], environment={}), "Read", "CFG.READ")
                finally:
                    holder.seek(0)
                    msvcrt.locking(holder.fileno(), msvcrt.LK_UNLCK, 2)
            self.assertIsInstance(error.source, PermissionError)
            self.assertEqual((error.source.winerror, error.source.errno), (33, errno.EACCES))
        else:
            # A regular file used as a directory fails with ENOTDIR.
            parent = self.root / "file.json"
            parent.write_bytes(b"{}")
            path = parent / "child.json"
            error = self.error(sc_config.load_files([(path, False)], environment={}), "Read", "CFG.READ")
            self.assertIsInstance(error.source, NotADirectoryError)
            self.assertEqual(error.source.errno, errno.ENOTDIR)
        self.assertEqual(error.path, str(path))

    def test_kind_Parse(self):
        path = self.root / "bad.yaml"
        path.write_text("x: [}", encoding="utf-8")
        error = self.error(sc_config.load_files([(path, False)], environment={}), "Parse", "CFG.PARSE")
        self.assertEqual(error.path, str(path))
        self.assertEqual(error.line, 1)
        self.assertGreater(error.column, 0)
        self.assertTrue(error.message)

    def test_kind_Override(self):
        error = self.error(sc_config.load_files([], environment={"SC_": "1"}, env_prefixes=["SC_"]), "Override", "CFG.OVERRIDE")
        self.assertEqual(error.variable, "SC_")
        self.assertIn("SC_", str(error))

    def test_kind_NonUnicode(self):
        error = self.error(sc_config.load_files([], environment={"SC_X": "\udcff"}, env_prefixes=["SC_"]), "NonUnicode", "CFG.NON_UNICODE")
        self.assertEqual(error.variable, "SC_X")

    def test_kind_InvalidName(self):
        error = self.error(sc_config.load_standard("", [], environment={}), "InvalidName", "APP.INVALID_NAME")
        self.assertEqual(error.name, "")
        self.assertIsNone(error.path)

    def test_kind_UnknownKey(self):
        (self.root / "p.yaml").write_text("bad: 1", encoding="utf-8")
        error = self.error(sc_config.load_standard("sc", ["p"], home=self.root, environment={}, accepts={"p": [["allowed"]]}), "UnknownKey", "CFG.UNKNOWN_KEY")
        self.assertEqual(error.path, str(self.root / "p.yaml"))
        self.assertEqual(error.key, "bad")

    def test_kind_AmbiguousFile(self):
        for name in ["p.yaml", "p.yml"]:
            (self.root / name).write_text("x: 1", encoding="utf-8")
        error = self.error(sc_config.load_standard("sc", ["p"], home=self.root, environment={}), "AmbiguousFile", "CFG.AMBIGUOUS_FILE")
        self.assertEqual(error.paths, [str(self.root / "p.yaml"), str(self.root / "p.yml")])
        self.assertTrue(all(path in str(error) for path in error.paths))

    def test_kind_Deserialize(self):
        # Binding translation only: the public API requests Value, not a typed struct.
        error = self.error(sc_config._error_for_test("Deserialize"), "Deserialize", "CFG.DESERIALIZE")
        self.assertEqual(error.message, "fixture type mismatch")
        self.assertEqual(error.files, ["fixture.json"])
        self.assertEqual(error.variables, ["SC_X"])

    def test_kind_SourceFailed(self):
        # Binding translation only: custom Rust LayerSource is not a Python extension point.
        error = self.error(sc_config._error_for_test("SourceFailed"), "SourceFailed", "CFG.SOURCE")
        self.assertEqual(error.origin, {"kind": "fixture", "name": "adapter"})
        self.assertEqual(error.message, "fixture source failed")

    def test_kind_UnsupportedFormat(self):
        # Binding translation only: the wheel deliberately enables both optional parsers.
        error = self.error(sc_config._error_for_test("UnsupportedFormat"), "UnsupportedFormat", "CFG.UNSUPPORTED_FORMAT")
        self.assertEqual((error.path, error.extension, error.feature), ("fixture.yaml", "yaml", "yaml"))

    def test_all_rust_variants_have_a_python_case(self):
        cases = {name.removeprefix("test_kind_") for name in dir(type(self)) if name.startswith("test_kind_")}
        self.assertEqual(set(sc_config.ERROR_VARIANTS), cases)
        self.assertEqual(len(sc_config.ERROR_VARIANTS), len(cases))

    def test_unlisted_rust_variant_keeps_its_recovery_and_display(self):
        error = sc_config._error_for_test("Unlisted").error
        self.assertEqual((error.kind, error.code), ("Internal", "CFGPY.INTERNAL"))
        self.assertEqual(error.recovery, "Use 1 to 64 bytes of ASCII letters, digits, '-', and '_' .")
        self.assertTrue(str(error).startswith("APP.INVALID_NAME: "))
        self.assertIn("fixture name", str(error))
        self.assertTrue(str(error).endswith("; " + error.recovery))
        self.assertEqual(error.message, str(error))

    def test_actual_native_panic_is_an_internal_result(self):
        result = sc_config._panic_for_test()
        self.assertTrue(result.is_err())
        self.assertEqual(result.error.kind, "Internal")
        self.assertEqual(result.error.code, "CFGPY.INTERNAL")
        self.assertIn("injected native test panic", result.error.message)
        self.assertIsNone(result.error.recovery)
        self.assertEqual(str(result.error), result.error.message)
        with self.assertRaises(sc_config.ConfigError) as caught:
            result.unwrap()
        self.assertIs(caught.exception.error, result.error)


if __name__ == "__main__":
    unittest.main()
