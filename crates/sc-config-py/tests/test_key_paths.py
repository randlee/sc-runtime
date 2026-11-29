"""Deterministic key-path limits through the installed native wheel."""
import unittest

import sc_config


class KeyPathTests(unittest.TestCase):
    def load_path(self, mode, segments):
        path = ["a"] * segments
        if mode == "alias":
            variable = "EXACT"
            result = sc_config.load_standard("sc", [], environment={variable: "7"},
                                            aliases={variable: path})
        else:
            variable = "SC_" + "__".join(["A"] * segments)
            kwargs = {"environment": {variable: "7"}, "env_prefixes": ["SC_"]}
            result = (sc_config.load_files([], **kwargs) if mode == "files-prefix"
                      else sc_config.load_standard("sc", [], **kwargs))
        return result, variable, path

    def test_64_segments_preserve_value_and_provenance(self):
        for mode in ["alias", "files-prefix", "standard-prefix"]:
            with self.subTest(mode=mode):
                result, variable, path = self.load_path(mode, 64)
                self.assertTrue(result.is_ok())
                value = result.unwrap()
                for segment in path:
                    value = value[segment]
                self.assertEqual(value, 7)
                self.assertEqual(result.provenance, [(tuple(path), "env", variable)])

    def test_65_segments_return_override_with_the_variable(self):
        for mode in ["alias", "files-prefix", "standard-prefix"]:
            with self.subTest(mode=mode):
                result, variable, _ = self.load_path(mode, 65)
                self.assertTrue(result.is_err())
                self.assertIsNone(result.value)
                self.assertEqual(result.error.kind, "Override")
                self.assertEqual(result.error.code, "CFG.OVERRIDE")
                self.assertEqual(result.error.variable, variable)
                self.assertIn("64", str(result.error))

    def test_absent_long_alias_is_not_applied(self):
        result = sc_config.load_standard("sc", [], environment={},
                                         aliases={"ABSENT": ["a"] * 50000})
        self.assertEqual(result.unwrap(), {})


if __name__ == "__main__":
    unittest.main()
