"""Check desktop dependency boundaries in each generated fixture."""

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate

ROOT = Path(__file__).resolve().parents[3]
FIXTURES = ROOT / "wizard/fixtures"
FORBIDDEN = {"sc-config", "sc-transport", "sc-runtime"}


def command(project, *args):
    result = subprocess.run(
        args,
        cwd=project,
        text=True,
        capture_output=True,
        check=False,
        timeout=900,
    )
    if result.returncode:
        raise RuntimeError(f"{args!r} failed ({result.returncode}):\n{result.stderr}")
    return result.stdout


class DesktopEdgesTests(unittest.TestCase):
    def test_every_fixture_obeys_desktop_edges(self):
        fixtures = sorted(FIXTURES.glob("*.json"))
        self.assertTrue(fixtures, "no wizard fixtures found")
        for fixture in fixtures:
            with (
                self.subTest(fixture=fixture.name),
                tempfile.TemporaryDirectory(prefix="desktop-edges-") as temporary,
            ):
                project = Path(temporary) / "app"
                answers = json.loads(fixture.read_text())
                values = driver.write_values(answers)
                try:
                    cargo_generate(ROOT, project, answers["project_name"], values)
                    driver.apply_checkout_patch(project, ROOT)
                finally:
                    values.unlink()
                metadata = json.loads(
                    command(project, "cargo", "metadata", "--format-version", "1")
                )
                members = set(metadata["workspace_members"])
                packages = [
                    package
                    for package in metadata["packages"]
                    if package["id"] in members
                ]
                by_role = {
                    Path(package["manifest_path"]).parent.name: package
                    for package in packages
                }
                self.assertIn("daemon", by_role)
                desktop = by_role.get("desktop")
                self.assertEqual(
                    desktop is not None, answers.get("ui") == "web-desktop"
                )
                daemon_name = by_role["daemon"]["name"]
                for role, package in by_role.items():
                    for dependency in package["dependencies"]:
                        if dependency["kind"] is None:
                            if dependency["name"] == "sc-runtime-desktop":
                                self.assertEqual(role, "desktop", (fixture.name, role))
                            if dependency["name"] == daemon_name:
                                self.assertIn(
                                    role, {"daemon", "desktop"}, (fixture.name, role)
                                )
                    if role == "desktop":
                        self.assertTrue(
                            FORBIDDEN.isdisjoint(
                                dep["name"] for dep in package["dependencies"]
                            ),
                            fixture.name,
                        )
                if desktop is not None:
                    tree = command(
                        project, "cargo", "tree", "-p", desktop["name"], "-e", "normal"
                    )
                    self.assertIn("sc-runtime-desktop", tree)
                    bridge_tree = command(
                        project,
                        "cargo",
                        "tree",
                        "-p",
                        "sc-runtime-desktop",
                        "-e",
                        "normal",
                        "--prefix",
                        "none",
                        "--format",
                        "{p}",
                    )
                    self.assertFalse(
                        any(
                            line.startswith("sc-runtime v")
                            for line in bridge_tree.splitlines()
                        ),
                        bridge_tree,
                    )


if __name__ == "__main__":
    unittest.main()
