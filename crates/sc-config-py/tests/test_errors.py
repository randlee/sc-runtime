"""Configuration failures use generic core code, Display and recovery strings."""

import json
from pathlib import Path
import tempfile
import unittest

import sc_config


class ErrorTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="sc-config-errors-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def error(self, result, code, fault):
        self.assertIs(type(result), dict)
        self.assertIs(result["ok"], False)
        error = result["error"]
        # REQ-CFGPY-0001, REQ-CFGPY-0002
        self.assertEqual(type(error).__name__, "ScError")
        document = json.loads(error.to_json())
        for key in ("code", "class", "severity", "message", "details", "hints"):
            self.assertEqual(
                getattr(error, "class_" if key == "class" else key), document[key]
            )
        with self.assertRaises(AttributeError):
            error.code = "OTHER"
        self.assertEqual(error.code, code)
        self.assertIn(fault, error.message)
        self.assertIsInstance(error.hints, list)
        self.assertTrue(error.hints)
        self.assertFalse(hasattr(error, "kind"))
        return error

    def test_missing_required_file_and_optional_file(self):
        path = self.root / "missing.json"
        error = self.error(
            sc_config.load_files([(path, False)], environment={}),
            "CFG.MISSING_DEFAULT",
            str(path),
        )
        self.assertEqual(error.hints, ["Create that file and load again."])
        self.assertEqual(
            sc_config.load_files([(path, True)], environment={})["value"], {}
        )

    def test_parse_failure_does_not_raise(self):
        path = self.root / "bad.yaml"
        path.write_text("x: [}", encoding="utf-8")
        self.error(
            sc_config.load_files([(path, False)], environment={}),
            "CFG.PARSE",
            str(path),
        )

    def test_ambiguous_stem_names_both_files(self):
        paths = [self.root / "p.yaml", self.root / "p.yml"]
        for path in paths:
            path.write_text("x: 1", encoding="utf-8")
        error = self.error(
            sc_config.load_standard(
                "sc",
                ["p"],
                home=self.root,
                project_root=self.root / "project",
                system_dir=self.root / "system",
                environment={},
            ),
            "CFG.AMBIGUOUS_FILE",
            str(paths[0]),
        )
        self.assertIn(str(paths[1]), error.message)

    def test_invalid_family_is_a_configuration_failure(self):
        self.error(
            sc_config.load_standard("bad/name", [], environment={}),
            "CONFIG.INVALID_NAME",
            "bad/name",
        )

    def test_real_read_failure_keeps_path_in_display(self):
        path = self.root / "directory.json"
        path.mkdir()
        self.error(
            sc_config.load_files([(path, False)], environment={}), "CFG.READ", str(path)
        )


if __name__ == "__main__":
    unittest.main()
