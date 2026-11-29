"""Run against the production wheel before installing the separate test-hook wheel."""
import importlib
import importlib.resources
from pathlib import Path
import tempfile
import unittest

import sc_config


class ProductionWheelTests(unittest.TestCase):
    def test_no_native_test_hooks_or_pyyaml(self):
        self.assertFalse(hasattr(sc_config, "_panic_for_test"))
        self.assertFalse(hasattr(sc_config, "_error_for_test"))
        with self.assertRaises(ModuleNotFoundError):
            importlib.import_module("yaml")

    def test_typing_files_are_in_the_installed_wheel(self):
        root = importlib.resources.files(sc_config)
        self.assertTrue(root.joinpath("py.typed").is_file())
        self.assertTrue(any(path.name.endswith(".pyi") for path in root.iterdir()))

    def test_production_yaml_and_toml_loads(self):
        with tempfile.TemporaryDirectory(prefix="sc-config-production-") as temp:
            root = Path(temp)
            (root / "a.yaml").write_text("a: 1\n", encoding="utf-8")
            (root / "b.toml").write_text("b = 2\n", encoding="utf-8")
            result = sc_config.load_files([(root / "a.yaml", False), (root / "b.toml", False)], environment={})
            self.assertEqual(result.unwrap(), {"a": 1, "b": 2})


if __name__ == "__main__":
    unittest.main()
