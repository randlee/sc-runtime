"""The boundary inventory supports generated desktop applications."""

import runpy
import tempfile
import tomllib
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]


class DesktopBoundaryTests(unittest.TestCase):
    def test_desktop_manifest_has_main_facade(self):
        render = runpy.run_path(str(ROOT / "template/boundaries/render.py"))["render"]
        with tempfile.TemporaryDirectory(prefix="desktop-boundary-unit-") as temporary:
            project = Path(temporary)
            desktop = project / "crates/desktop"
            desktop.mkdir(parents=True)
            (desktop / "Cargo.toml").write_text('[package]\nname = "widget-desktop"\n')
            (project / "boundaries").mkdir()
            render(project)
            inventory = project / "boundaries/widget-desktop/widget-desktop.toml"
            boundary = tomllib.loads(inventory.read_text())
            self.assertEqual(boundary["composition"]["roots"], ["main"])


if __name__ == "__main__":
    unittest.main()
