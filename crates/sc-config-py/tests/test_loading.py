"""Real filesystem and environment behavior through the installed native wheel."""
import importlib
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import sc_config


class LoadingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="sc-config-py-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def test_no_pyyaml_dependency(self):
        with self.assertRaises(ModuleNotFoundError):
            importlib.import_module("yaml")

    def test_standard_local_env_and_provenance(self):
        folder = self.root / ".sc"
        folder.mkdir()
        project = folder / "plan-anchor.yaml"
        local = folder / "plan-anchor.local.yaml"
        project.write_text("x: 0\nproject: true\nlocal: false\n", encoding="utf-8")
        local.write_text("x: 2\nlocal: true\n", encoding="utf-8")
        result = sc_config.load_standard("sc", ["plan-anchor"], project_root=self.root,
            environment={"PLAN_ANCHOR_X": "1"}, env_prefixes=["PLAN_ANCHOR_"])
        self.assertIsInstance(result, sc_config.Result)
        self.assertTrue(result.is_ok())
        self.assertFalse(result.is_err())
        self.assertIsNone(result.error)
        self.assertEqual(result.value, {"x": 1, "project": True, "local": True})
        self.assertIs(result.unwrap(), result.value)
        self.assertEqual(result.provenance, [
            (("local",), "file", str(local)), (("project",), "file", str(project)),
            (("x",), "env", "PLAN_ANCHOR_X"),
        ])

    def test_file_order_formats_aliases_accepts_and_slots(self):
        (self.root / "p.json").write_text('{"x":1,"keep":true}', encoding="utf-8")
        (self.root / "p.toml").write_text("x = 2\n", encoding="utf-8")
        result = sc_config.load_files([(self.root / "p.json", False), (self.root / "p.toml", False),
            (self.root / "absent.yaml", True)], environment={"APP_X": "3"}, env_prefixes=["APP_"], defaults={"other": []})
        self.assertEqual(result.unwrap(), {"x": 3, "keep": True, "other": []})
        result = sc_config.load_standard("sc", ["p"], home=self.root, environment={"EXACT": "4"},
            aliases={"EXACT": ["x"]}, accepts={"p": [["x"], ["keep"]]}, flags={"x": 5})
        # The two competing home stems are intentionally refused, not silently ordered.
        self.assertEqual(result.error.kind, "AmbiguousFile")
        (self.root / "p.toml").unlink()
        result = sc_config.load_standard("sc", ["p"], home=self.root, environment={"EXACT": "4"},
            aliases={"EXACT": ["x"]}, accepts={"p": [["x"], ["keep"]]})
        self.assertEqual(result.unwrap(), {"x": 4, "keep": True})
        result = sc_config.load_standard("sc", ["p"], home=self.root, environment={"EXACT": "4"},
            aliases={"EXACT": ["x"]}, accepts={"p": [["x"], ["keep"]]}, flags={"x": 5})
        self.assertEqual(result.unwrap(), {"x": 5, "keep": True})

    def test_environment_none_is_a_call_time_snapshot(self):
        with patch.dict(os.environ, {"SC_CONFIG_PY_TEST_X": "1"}):
            result = sc_config.load_files([], env_prefixes=["SC_CONFIG_PY_TEST_"])
            os.environ["SC_CONFIG_PY_TEST_X"] = "2"
            self.assertEqual(result.unwrap(), {"x": 1})
            self.assertEqual(sc_config.load_files([], env_prefixes=["SC_CONFIG_PY_TEST_"]).unwrap(), {"x": 2})
            self.assertEqual(sc_config.load_files([], environment={}, env_prefixes=["SC_CONFIG_PY_TEST_"]).unwrap(), {})

    def test_json_inputs_are_copied_and_precise(self):
        supplied = {"large": 18446744073709551615, "nested": [True, None, 1.5]}
        result = sc_config.load_files([], defaults=supplied, environment={})
        supplied["nested"].append("later")
        self.assertEqual(result.unwrap(), {"large": 18446744073709551615, "nested": [True, None, 1.5]})
        path = self.root / "null.yaml"
        path.write_text("null", encoding="utf-8")
        result = sc_config.load_files([(path, False)], environment={})
        self.assertTrue(result.is_ok())
        self.assertIsNone(result.value)
        self.assertIsNone(result.unwrap())

    def test_bad_argument_types_and_shapes_raise_before_loading(self):
        with self.assertRaises(TypeError):
            sc_config.load_standard(1, [], environment={})
        for kwargs in [{"environment": {"X": 1}}, {"defaults": {1: "bad key"}},
            {"defaults": object()}, {"unknown": True}, {"env_prefixes": 1},
            {"defaults": {"bad": float("nan")}}, {"defaults": 2**100}]:
            with self.subTest(kwargs=kwargs), self.assertRaises((TypeError, ValueError)):
                sc_config.load_files([(self.root / "missing.json", False)], **kwargs)
        for files in [[("bad.json",)], [(1, False)], [("bad.json", "false")]]:
            with self.subTest(files=files), self.assertRaises((TypeError, ValueError)):
                sc_config.load_files(files, environment={})
        cyclic = []
        cyclic.append(cyclic)
        with self.assertRaises(ValueError):
            sc_config.load_files([], defaults=cyclic, environment={})


if __name__ == "__main__":
    unittest.main()
