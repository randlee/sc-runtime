"""The boundary inventory supports generated desktop applications."""

import json
import runpy
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = ROOT / "wizard/fixtures/sqlite-ui-desktop.json"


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

    def test_rendered_desktop_has_boundary_and_no_forbidden_direct_dependencies(self):
        answers = json.loads(FIXTURE.read_text())
        with tempfile.TemporaryDirectory(prefix="desktop-boundaries-") as temporary:
            project = Path(temporary) / "app"
            values = driver.write_values(answers)
            try:
                cargo_generate(ROOT, project, answers["project_name"], values)
            finally:
                values.unlink()
            manifest = tomllib.loads(
                (project / "crates/desktop/Cargo.toml").read_text()
            )
            package = manifest["package"]["name"]
            inventory = project / "boundaries" / package / f"{package}.toml"
            boundary = tomllib.loads(inventory.read_text())
            self.assertEqual(boundary["composition"]["roots"], ["main"])
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                dependencies = manifest.get(section, {})
                names = {
                    spec.get("package", name) if isinstance(spec, dict) else name
                    for name, spec in dependencies.items()
                }
                self.assertTrue(
                    {"sc-config", "sc-transport", "sc-runtime"}.isdisjoint(names)
                )


if __name__ == "__main__":
    unittest.main()
