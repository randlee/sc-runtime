import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "new_project_port_map", ROOT / "scripts" / "new_project.py"
)
new_project = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(new_project)


class PortMapTests(unittest.TestCase):
    def test_reserved_port_is_refused_and_unmapped_port_is_accepted(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "docs").mkdir()
            (root / "docs" / "port-map.md").write_text(
                "| Port | App |\n| 43100 | example |\n"
            )
            with self.assertRaises(SystemExit), self.assertLogs():
                new_project.validate_port_map(root, {"port": 43100})
            new_project.validate_port_map(root, {"port": 43101})


if __name__ == "__main__":
    unittest.main()
