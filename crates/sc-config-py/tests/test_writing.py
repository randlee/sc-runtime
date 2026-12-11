"""Real file writes through the Python binding, decoded by the Rust loaders."""

from pathlib import Path
import tempfile
import unittest

import sc_config


class WritingTests(unittest.TestCase):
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
