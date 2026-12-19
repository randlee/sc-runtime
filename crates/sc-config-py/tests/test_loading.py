"""Real file and environment inputs through the installed production wheel."""

from collections import UserDict
import importlib
import importlib.resources
import json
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

    def standard(self, **kwargs):
        context = {
            "project_root": self.root / "project",
            "home": self.root / "user",
            "system_dir": self.root / "system",
            "environment": {},
        }
        context.update(kwargs)
        return sc_config.load_standard("sc", ["p"], **context)

    def file(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def test_production_exports_and_installed_typing_without_pyyaml(self):
        self.assertEqual(
            {name for name in dir(sc_config) if not name.startswith("_")},
            {"load_standard", "load_files", "write_file"},
        )
        self.assertEqual(
            set(sc_config.__all__), {"load_standard", "load_files", "write_file"}
        )
        for old in [
            "Result",
            "Error",
            "ConfigError",
            "ERROR_VARIANTS",
            "_panic_for_test",
            "_error_for_test",
        ]:
            self.assertFalse(hasattr(sc_config, old), old)
        with self.assertRaises(ModuleNotFoundError):
            importlib.import_module("yaml")
        root = importlib.resources.files(sc_config)
        self.assertTrue(root.joinpath("py.typed").is_file())
        self.assertTrue(any(path.name.endswith(".pyi") for path in root.iterdir()))

    def test_project_root_and_local_yaml_with_environment_provenance(self):
        project = self.file(
            ".sc/plan-anchor.yaml", "x: 0\nproject: true\nlocal: false\n"
        )
        local = self.file(".sc/plan-anchor.local.yaml", "x: 2\nlocal: true\n")
        result = sc_config.load_standard(
            "sc",
            ["plan-anchor"],
            project_root=self.root,
            home=self.root / "no-user",
            system_dir=self.root / "no-system",
            environment={"PLAN_ANCHOR_X": "1"},
            env_prefixes=["PLAN_ANCHOR_"],
        )
        self.assertIs(type(result), dict)
        self.assertIs(result["ok"], True)
        self.assertEqual(result["value"], {"x": 1, "project": True, "local": True})
        self.assertEqual(
            result["provenance"],
            [
                [["local"], "file", str(local)],
                [["project"], "file", str(project)],
                [["x"], "env", "PLAN_ANCHOR_X"],
            ],
        )
        for row in result["provenance"]:
            self.assertIs(type(row), list)
            self.assertIs(type(row[0]), list)
            self.assertTrue(all(isinstance(segment, str) for segment in row[0]))

    def test_home_selects_user_folder(self):
        path = self.file("user/p.json", '{"home":true}')
        result = self.standard(home=path.parent)
        self.assertEqual(result["value"], {"home": True})
        self.assertEqual(result["provenance"], [[["home"], "file", str(path)]])

    def test_system_dir_selects_system_folder(self):
        path = self.file("system/p.toml", "system = true")
        self.assertEqual(
            self.standard(system_dir=path.parent)["value"], {"system": True}
        )

    def test_products_select_requested_stems_in_order(self):
        self.file("user/first.json", '{"x":1}')
        path = self.file("user/second.json", '{"x":2}')
        result = sc_config.load_standard(
            "sc",
            ["first", "second"],
            home=path.parent,
            project_root=self.root / "project",
            system_dir=self.root / "system",
            environment={},
        )
        self.assertEqual(result["value"], {"x": 2})

    def test_family_selects_project_folder(self):
        self.file(".other/p.json", '{"family":true}')
        result = sc_config.load_standard(
            "other",
            ["p"],
            project_root=self.root,
            home=self.root / "user",
            system_dir=self.root / "system",
            environment={},
        )
        self.assertEqual(result["value"], {"family": True})

    def test_standard_environment_is_explicit(self):
        result = sc_config.load_standard(
            "sc", [], environment={"EXACT": "7"}, aliases={"EXACT": ["x"]}
        )
        self.assertEqual(result["value"], {"x": 7})

    def test_standard_env_prefixes_select_and_order_overrides(self):
        result = sc_config.load_standard(
            "sc", [], environment={"A_X": "1", "B_X": "2"}, env_prefixes=["A_", "B_"]
        )
        self.assertEqual(result["value"], {"x": 2})

    def test_aliases_apply_after_prefixes(self):
        result = sc_config.load_standard(
            "sc",
            [],
            environment={"SC_X": "1", "EXACT": "2"},
            env_prefixes=["SC_"],
            aliases={"EXACT": ["x"]},
        )
        self.assertEqual(result["value"], {"x": 2})
        self.assertEqual(result["provenance"], [[["x"], "env", "EXACT"]])

    def test_accepts_rejects_unknown_file_keys(self):
        path = self.file("user/p.yaml", "bad: true")
        result = self.standard(home=path.parent, accepts={"p": [["allowed"]]})
        self.assertIs(result["ok"], False)
        self.assertEqual(result["error"]["code"], "CFG.UNKNOWN_KEY")
        self.assertIn("bad", result["error"]["message"])

    def test_standard_defaults_supply_values_below_files(self):
        path = self.file("user/p.json", '{"x":2}')
        result = self.standard(home=path.parent, defaults={"x": 1, "retained": True})
        self.assertEqual(result["value"], {"x": 2, "retained": True})
        explicit = sc_config.load_files([], defaults={"retained": True}, environment={})
        self.assertEqual(
            [row for row in result["provenance"] if row[0] == ["retained"]],
            explicit["provenance"],
        )

    def test_flags_win_over_files_and_environment(self):
        path = self.file("user/p.json", '{"x":1}')
        result = sc_config.load_standard(
            "sc",
            ["p"],
            home=path.parent,
            project_root=self.root / "project",
            system_dir=self.root / "system",
            environment={"SC_X": "2"},
            env_prefixes=["SC_"],
            flags={"x": 3},
        )
        self.assertEqual(result["value"], {"x": 3})
        self.assertEqual(result["provenance"], [[["x"], "flag", "flags"]])

    def test_files_order_includes_toml_and_yaml(self):
        first = self.file("a.yaml", "x: 1\nkeep: true")
        second = self.file("b.toml", "x = 2")
        result = sc_config.load_files([(first, False), (second, False)], environment={})
        self.assertEqual(result["value"], {"x": 2, "keep": True})

    def test_files_environment_is_explicit(self):
        result = sc_config.load_files(
            [], environment={"SC_X": "3"}, env_prefixes=["SC_"]
        )
        self.assertEqual(result["value"], {"x": 3})

    def test_files_env_prefixes_select_and_order_overrides(self):
        result = sc_config.load_files(
            [], environment={"A_X": "1", "B_X": "2"}, env_prefixes=["A_", "B_"]
        )
        self.assertEqual(result["value"], {"x": 2})

    def test_environment_none_snapshots_each_function_at_call_time(self):
        for load in [
            lambda: sc_config.load_files([], env_prefixes=["SC_CONFIG_PY_TEST_"]),
            lambda: sc_config.load_standard(
                "sc", [], environment=None, env_prefixes=["SC_CONFIG_PY_TEST_"]
            ),
        ]:
            with (
                self.subTest(load=load),
                patch.dict(os.environ, {"SC_CONFIG_PY_TEST_X": "1"}),
            ):
                result = load()
                os.environ["SC_CONFIG_PY_TEST_X"] = "2"
                self.assertEqual(result["value"], {"x": 1})
                self.assertEqual(load()["value"], {"x": 2})
        with patch.dict(os.environ, {"SC_CONFIG_PY_TEST_X": "9"}):
            for result in [
                sc_config.load_files(
                    [], environment={}, env_prefixes=["SC_CONFIG_PY_TEST_"]
                ),
                sc_config.load_standard(
                    "sc", [], environment={}, env_prefixes=["SC_CONFIG_PY_TEST_"]
                ),
            ]:
                self.assertEqual(result["value"], {})

    @unittest.skipUnless(os.name == "posix", "Unix filesystem surrogate escapes")
    def test_explicit_non_unicode_matching_value_returns_error(self):
        invalid = os.fsdecode(b"\xff")
        for load in (
            lambda env: sc_config.load_files(
                [], environment=env, env_prefixes=["SC_TEST_"]
            ),
            lambda env: self.standard(environment=env, env_prefixes=["SC_TEST_"]),
        ):
            with self.subTest(load=load):
                result = load({"SC_TEST_VALUE": invalid})
                self.assertIs(result["ok"], False)
                self.assertEqual(result["error"]["code"], "CFG.NON_UNICODE")

    @unittest.skipUnless(os.name == "posix", "Unix filesystem surrogate escapes")
    def test_explicit_non_unicode_nonmatching_value_is_ignored(self):
        invalid = os.fsdecode(b"\xff")
        for load in (
            lambda env: sc_config.load_files(
                [], environment=env, env_prefixes=["SC_TEST_"]
            ),
            lambda env: self.standard(environment=env, env_prefixes=["SC_TEST_"]),
        ):
            with self.subTest(load=load):
                result = load({"OTHER_VALUE": invalid, "SC_TEST_VALUE": "7"})
                self.assertIs(result["ok"], True)
                self.assertEqual(result["value"], {"value": 7})

    @unittest.skipUnless(os.name == "posix", "Unix filesystem surrogate escapes")
    def test_environment_none_preserves_non_unicode_snapshot(self):
        invalid = os.fsdecode(b"\xff")
        with patch.dict(os.environ, {"SC_TEST_VALUE": invalid}, clear=True):
            for result in (
                sc_config.load_files([], env_prefixes=["SC_TEST_"]),
                self.standard(environment=None, env_prefixes=["SC_TEST_"]),
            ):
                self.assertIs(result["ok"], False)
                self.assertEqual(result["error"]["code"], "CFG.NON_UNICODE")

    def test_files_defaults_round_trip_stdlib_json_and_copy_inputs(self):
        supplied = {
            "large": 18446744073709551615,
            "nested": [True, None, 1.5, {"x": "y"}],
        }
        result = sc_config.load_files([], defaults=supplied, environment={})
        expected = json.loads(json.dumps(supplied))
        supplied["nested"].append("later")
        self.assertEqual(result["value"], expected)
        self.assertEqual(
            result["provenance"],
            [
                [["large"], "default", "defaults"],
                [["nested"], "default", "defaults"],
            ],
        )
        for row in result["provenance"]:
            self.assertIs(type(row), list)
            self.assertIs(type(row[0]), list)
            self.assertTrue(all(isinstance(segment, str) for segment in row[0]))
        # stdlib JSON accepts tuples and converts integer object keys to strings.
        result = sc_config.load_files([], defaults={1: (True, None)}, environment={})
        self.assertEqual(result["value"], {"1": [True, None]})
        path = self.file("null.yaml", "null")
        self.assertEqual(
            sc_config.load_files([(path, False)], environment={})["value"], None
        )

    def test_sequence_inputs_and_concrete_dict_maps(self):
        path = self.file("user/p.json", '{"x":0}')
        for sequence in (list, tuple):
            with self.subTest(sequence=sequence.__name__):
                result = sc_config.load_standard(
                    "sc",
                    sequence(["p"]),
                    home=path.parent,
                    project_root=self.root / "project",
                    system_dir=self.root / "system",
                    environment={"SC_X": "1", "EXACT": "2"},
                    env_prefixes=sequence(["SC_"]),
                    aliases={"EXACT": sequence(["x"])},
                    accepts={"p": sequence([sequence(["x"])])},
                )
                self.assertEqual(result["value"], {"x": 2})
                result = sc_config.load_files(
                    sequence([(path, False)]),
                    environment={"SC_X": "3"},
                    env_prefixes=sequence(["SC_"]),
                )
                self.assertEqual(result["value"], {"x": 3})
        for keyword in ("environment", "aliases", "accepts"):
            with self.subTest(keyword=keyword), self.assertRaises(TypeError):
                self.standard(**{keyword: UserDict()})
        with self.assertRaises(TypeError):
            sc_config.load_files([], environment=UserDict())

    def test_bad_argument_types_and_shapes_raise_before_loading(self):
        with self.assertRaises(TypeError):
            sc_config.load_standard(1, [], environment={})
        for kwargs in [
            {"environment": {"X": 1}},
            {"defaults": object()},
            {"unknown": True},
            {"env_prefixes": 1},
            {"defaults": {"bad": float("nan")}},
        ]:
            with (
                self.subTest(kwargs=kwargs),
                self.assertRaises((TypeError, ValueError)),
            ):
                sc_config.load_files([(self.root / "missing.json", False)], **kwargs)
        for files in [[("bad.json",)], [(1, False)], [("bad.json", "false")]]:
            with self.subTest(files=files), self.assertRaises((TypeError, ValueError)):
                sc_config.load_files(files, environment={})
        cyclic = []
        cyclic.append(cyclic)
        for keyword in ["defaults", "flags"]:
            for value in [object(), cyclic]:
                with (
                    self.subTest(keyword=keyword, value=type(value)),
                    self.assertRaises((TypeError, ValueError)),
                ):
                    # Invalid family would return a config dictionary if loading ran first.
                    sc_config.load_standard("", [], environment={}, **{keyword: value})


if __name__ == "__main__":
    unittest.main()
